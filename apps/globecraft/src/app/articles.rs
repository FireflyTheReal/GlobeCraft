//! The beginnings of Wikipedia's articles on what is picked in the sky or on another
//! world, read in the background; and work done away from the interface.
use super::App;
use eframe::egui;
use globecraft_core::language::Lang;
use globecraft_data::encyclopedia::{self, Beginning};
use globecraft_data::runtime::ServiceRuntime;
use std::sync::mpsc;

/// One piece of work at a time, away from the interface.
pub(super) struct Job<T>(Option<mpsc::Receiver<T>>);

impl<T> Default for Job<T> {
    fn default() -> Self {
        Self(None)
    }
}

impl<T: Send + 'static> Job<T> {
    pub(super) fn idle(&self) -> bool {
        self.0.is_none()
    }

    /// Where the work puts its answer, which wakes the interface.
    pub(super) fn begin(&mut self, ctx: &egui::Context) -> impl FnOnce(T) + Send + use<T> {
        let (answer, waits) = mpsc::channel();
        self.0 = Some(waits);
        let ctx = ctx.clone();
        move |value| {
            // Shut meanwhile, nobody waits for it.
            let _ = answer.send(value);
            ctx.request_repaint();
        }
    }

    pub(super) fn take(&mut self) -> Option<T> {
        match self.0.as_ref()?.try_recv() {
            Ok(value) => {
                self.0 = None;
                Some(value)
            }
            Err(mpsc::TryRecvError::Empty) => None,
            Err(mpsc::TryRecvError::Disconnected) => {
                self.0 = None;
                None
            }
        }
    }
}

/// The article read last.
#[derive(Default)]
pub(super) struct Articles {
    read: Option<(String, Option<Beginning>)>,
    job: Job<(String, Option<Beginning>)>,
}

impl Articles {
    /// The beginning of an article: `None` while it is read, `Some(None)` without one.
    fn article(
        &mut self,
        ctx: &egui::Context,
        runtime: &ServiceRuntime,
        lang: Lang,
        title: &str,
    ) -> Option<Option<&Beginning>> {
        if let Some(read) = self.job.take() {
            self.read = Some(read);
        }
        let key = format!("{}:{title}", lang.code());
        let known = self.read.as_ref().is_some_and(|(of, _)| *of == key);
        if !known && self.job.idle() {
            let done = self.job.begin(ctx);
            let title = title.to_owned();
            runtime.spawn(async move {
                let read = encyclopedia::beginning(lang, &title).await;
                if let Err(error) = &read {
                    globecraft_data::log_line!("article {title}: {error}");
                }
                done((key, read.ok().flatten()));
            });
        }
        known.then(|| self.read.as_ref().and_then(|(_, read)| read.as_ref()))
    }
}

impl App {
    /// The beginning of an article, or a spinner until it is there.
    pub(super) fn article_view(&mut self, ui: &mut egui::Ui, title: &str) {
        let ctx = ui.ctx().clone();
        match (self.articles).article(&ctx, &self.runtime, self.lang, title) {
            Some(Some(article)) => {
                ui.add_space(4.0);
                ui.label(&article.text);
                // The words are Wikipedia's: its name leads to the article.
                ui.hyperlink_to("Wikipedia, CC BY-SA 4.0", &article.url);
            }
            Some(None) => {}
            None => {
                ui.spinner();
            }
        }
    }
}
