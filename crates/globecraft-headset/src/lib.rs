//! Pictures around the wearer of a virtual reality headset on the computer.
//!
//! The app says what stands around ([`Headset::show`], [`Headset::add`]) and where one may
//! go ([`Headset::set_marks`]); a thread of its own draws it for both eyes as often as the
//! headset asks, through the OpenXR runtime that came with the headset, and tells where
//! the wearer looks and goes.
//!
//! Coordinates are metres from where the pictures were taken: x east, y up, z south.
#![deny(unsafe_code)]

pub mod paint;
pub mod view;

#[cfg(any(windows, target_os = "linux"))]
#[allow(unsafe_code)]
mod runtime;
#[cfg(any(windows, target_os = "linux"))]
#[allow(unsafe_code)]
mod session;
#[cfg(any(windows, target_os = "linux"))]
#[allow(unsafe_code)]
mod vulkan;

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

/// Why a headset shows nothing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Trouble {
    /// No runtime is installed, or this system has none.
    NoRuntime,
    /// The runtime runs, but no headset is connected to it.
    NoHeadset,
    /// Something else, in the runtime's words.
    Other(String),
}

impl std::fmt::Display for Trouble {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoRuntime => f.write_str("no OpenXR runtime is installed"),
            Self::NoHeadset => f.write_str("no headset is connected"),
            Self::Other(why) => f.write_str(why),
        }
    }
}

/// How far it is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum State {
    Starting,
    /// The wearer sees it.
    Shown,
    /// It is over: told to, taken off by its menu, or for a reason.
    Ended(Option<Trouble>),
}

/// A picture: its pixels, row after row from the top, 4 bytes each (red, green, blue,
/// opacity), in sRGB.
#[derive(Clone)]
pub struct Picture {
    pub width: u32,
    pub height: u32,
    pub rgba: Arc<Vec<u8>>,
}

/// A corner of a picture's surface: where it stands, and its place in the picture (0 to 1
/// across and down).
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Corner {
    pub at: [f32; 3],
    pub place: [f32; 2],
}

/// A picture on its surface.
#[derive(Clone)]
pub struct Surface {
    pub picture: Picture,
    pub corners: Vec<Corner>,
    /// Three corners each.
    pub triangles: Vec<u32>,
    /// It is (a part of) a photo of everything around, whose places follow from the
    /// directions; the corners' own places do not count then.
    pub round: Option<Round>,
}

/// A part of an equirectangular photo of everything around.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Round {
    /// Where the whole photo's middle looks, degrees clockwise from north.
    pub middle_deg: f64,
    /// The part's left and top, its width and height (0 to 1 of the whole photo).
    pub part: [f32; 4],
}

/// A mark on the ground one can go to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mark {
    /// Where it leads, degrees clockwise from north.
    pub bearing_deg: f64,
    /// How far away it lies, and how deep under the eyes (metres).
    pub metres: f64,
    pub below_m: f64,
}

/// Which way the wearer looks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Head {
    /// Degrees clockwise from north, and up from the horizon.
    pub bearing_deg: f64,
    pub pitch_deg: f64,
}

/// What the app put there and the headset's thread has not taken yet, and the other way.
struct Shared {
    /// Begins with a new picture; sharper ones over it follow.
    surfaces: Vec<Surface>,
    renewed: bool,
    marks: Vec<Mark>,
    marks_renewed: bool,
    /// Which way is to be straight ahead once the next picture shows; else it stays.
    ahead_deg: Option<f64>,
    stop: bool,
    state: State,
    head: Option<Head>,
    /// The way chosen by a button or a long look.
    went: Option<f64>,
}

type Link = Arc<Mutex<Shared>>;

fn lock(link: &Link) -> MutexGuard<'_, Shared> {
    link.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A headset that shows what it is told until it is dropped.
pub struct Headset {
    link: Link,
}

impl Headset {
    /// Begins in the background; [`Self::state`] tells how it goes. `ahead_deg` is the
    /// bearing that is to be straight ahead of the wearer; `wake` is called when there is
    /// something new to ask for.
    pub fn start(ahead_deg: f64, wake: impl Fn() + Send + 'static) -> Self {
        let link = Arc::new(Mutex::new(Shared {
            surfaces: Vec::new(),
            renewed: false,
            marks: Vec::new(),
            marks_renewed: false,
            ahead_deg: Some(ahead_deg),
            stop: false,
            state: State::Starting,
            head: None,
            went: None,
        }));
        let theirs = Arc::clone(&link);
        let thread = std::thread::Builder::new()
            .name("headset".into())
            .spawn(move || {
                let trouble = run(&theirs, &wake).err();
                if let Some(trouble) = &trouble {
                    globecraft_data::log_line!("The headset shows nothing: {trouble}");
                }
                lock(&theirs).state = State::Ended(trouble);
                wake();
            });
        if let Err(error) = thread {
            lock(&link).state = State::Ended(Some(Trouble::Other(error.to_string())));
        }
        Self { link }
    }

    /// A new picture around the wearer, in place of all before it. With `ahead_deg` it is
    /// turned until that bearing is straight ahead.
    pub fn show(&self, surface: Surface, ahead_deg: Option<f64>) {
        let mut shared = lock(&self.link);
        shared.ahead_deg = ahead_deg.or(shared.ahead_deg);
        shared.surfaces = vec![surface];
        shared.renewed = true;
    }

    /// A sharper part over the picture shown.
    pub fn add(&self, surface: Surface) {
        lock(&self.link).surfaces.push(surface);
    }

    /// Where one can go from here.
    pub fn set_marks(&self, marks: Vec<Mark>) {
        let mut shared = lock(&self.link);
        shared.marks = marks;
        shared.marks_renewed = true;
    }

    pub fn state(&self) -> State {
        lock(&self.link).state.clone()
    }

    /// Which way the wearer looks, once that is known.
    pub fn head(&self) -> Option<Head> {
        lock(&self.link).head
    }

    /// The bearing of the way the wearer chose since this was asked last.
    pub fn went(&self) -> Option<f64> {
        lock(&self.link).went.take()
    }

    /// Ends it, and waits up to `limit` until the headset is let go: before the program
    /// ends, as its thread uses the graphics chip.
    pub fn close(self, limit: Duration) {
        lock(&self.link).stop = true;
        let began = Instant::now();
        while began.elapsed() < limit && !matches!(self.state(), State::Ended(_)) {
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}

impl Drop for Headset {
    fn drop(&mut self) {
        lock(&self.link).stop = true;
    }
}

/// Whether this system can have a headset at all.
pub const POSSIBLE: bool = cfg!(any(windows, target_os = "linux"));

#[cfg(any(windows, target_os = "linux"))]
fn run(link: &Link, wake: &dyn Fn()) -> Result<(), Trouble> {
    /// One at a time: the next begins when the one before has let the runtime go.
    static ONE: Mutex<()> = Mutex::new(());
    let _one = ONE.lock().unwrap_or_else(PoisonError::into_inner);
    if lock(link).stop {
        return Ok(());
    }
    session::run(link, wake)
}

#[cfg(not(any(windows, target_os = "linux")))]
fn run(_: &Link, _: &dyn Fn()) -> Result<(), Trouble> {
    Err(Trouble::NoRuntime)
}
