//! A thread that works on the latest input it was given: an input not yet started is
//! replaced by a newer one, and a result not yet taken by a newer result. The views'
//! projections use it, as only the newest view matters.
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};

struct Mailbox<I, O> {
    pending: Option<I>,
    completed: Option<O>,
    stopped: bool,
}

struct Shared<I, O> {
    mailbox: Mutex<Mailbox<I, O>>,
    wake: Condvar,
}

impl<I, O> Shared<I, O> {
    fn lock(&self) -> MutexGuard<'_, Mailbox<I, O>> {
        self.mailbox.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

pub struct LatestWorker<I, O> {
    shared: Arc<Shared<I, O>>,
}

impl<I: Send + 'static, O: Send + 'static> LatestWorker<I, O> {
    /// A thread called `name` running `work` on each input, calling `done` after
    /// each result.
    pub fn new(
        name: &str,
        mut work: impl FnMut(I) -> O + Send + 'static,
        done: impl Fn() + Send + 'static,
    ) -> std::io::Result<Self> {
        let shared = Arc::new(Shared {
            mailbox: Mutex::new(Mailbox {
                pending: None,
                completed: None,
                stopped: false,
            }),
            wake: Condvar::new(),
        });
        let worker = shared.clone();
        std::thread::Builder::new()
            .name(name.into())
            .spawn(move || {
                loop {
                    let input = {
                        let mut state = worker.lock();
                        while state.pending.is_none() && !state.stopped {
                            state = worker
                                .wake
                                .wait(state)
                                .unwrap_or_else(PoisonError::into_inner);
                        }
                        match state.pending.take() {
                            Some(input) if !state.stopped => input,
                            _ => return,
                        }
                    };
                    let output = work(input);
                    let mut state = worker.lock();
                    if state.stopped {
                        return;
                    }
                    let previous = state.completed.replace(output);
                    drop(state);
                    drop(previous);
                    done();
                }
            })?;
        Ok(Self { shared })
    }

    /// Works on `input` next, in place of an input not yet started.
    pub fn submit(&self, input: I) {
        let previous = self.shared.lock().pending.replace(input);
        drop(previous);
        self.shared.wake.notify_one();
    }

    /// The newest result not yet taken.
    pub fn take_completed(&self) -> Option<O> {
        self.shared.lock().completed.take()
    }
}

impl<I, O> Drop for LatestWorker<I, O> {
    fn drop(&mut self) {
        let mut state = self.shared.lock();
        state.stopped = true;
        let pending = state.pending.take();
        let completed = state.completed.take();
        drop(state);
        self.shared.wake.notify_one();
        drop((pending, completed));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;
    use std::time::Duration;

    #[test]
    fn a_newer_input_replaces_one_not_started() {
        let (started, wait) = mpsc::channel();
        let (release, gate) = mpsc::channel::<()>();
        let gate = Mutex::new(gate);
        let (finished, results) = mpsc::channel();
        let worker = LatestWorker::new(
            "test-latest",
            move |input: u32| {
                started.send(input).unwrap();
                gate.lock().unwrap().recv().unwrap();
                input * 10
            },
            move || finished.send(()).unwrap(),
        )
        .unwrap();
        worker.submit(1);
        assert_eq!(wait.recv_timeout(Duration::from_secs(5)), Ok(1));
        // While 1 runs, 2 is replaced by 3.
        worker.submit(2);
        worker.submit(3);
        release.send(()).unwrap();
        results.recv_timeout(Duration::from_secs(5)).unwrap();
        assert_eq!(wait.recv_timeout(Duration::from_secs(5)), Ok(3));
        release.send(()).unwrap();
        results.recv_timeout(Duration::from_secs(5)).unwrap();
        assert_eq!(worker.take_completed(), Some(30));
        assert_eq!(worker.take_completed(), None);
    }
}
