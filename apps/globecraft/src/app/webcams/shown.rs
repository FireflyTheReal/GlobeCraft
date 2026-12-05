//! A webcam picture on the GPU, and the fetch that brings the next one. A sharp
//! panorama is wider than one texture may be, so a picture is kept as columns.
use eframe::egui::{self, Color32, Pos2, Rect, Vec2};
use globecraft_data::street_photos::Picture;
use globecraft_data::webcams::{PictureAsk, Webcam, WebcamPick, WebcamVideo};
use std::time::Instant;

/// The widest texture made: GPUs take 8192 pixels at least.
const MAX_TEXTURE_SIDE: usize = 8192;

/// A picture's columns on the GPU, each with the part of the picture's width it holds
/// (0 to 1).
pub(super) struct Shown {
    columns: Vec<(egui::TextureHandle, f32, f32)>,
    pub(super) size: Vec2,
    pub(super) at: Instant,
}

impl Shown {
    pub(super) fn upload(ctx: &egui::Context, name: &str, picture: &Picture) -> Self {
        let (width, height) = (picture.width as usize, picture.height as usize);
        let mut columns = Vec::new();
        let mut left = 0;
        while left < width {
            let right = (left + MAX_TEXTURE_SIDE).min(width);
            let mut rgba = Vec::with_capacity((right - left) * height * 4);
            for row in 0..height {
                let start = (row * width + left) * 4;
                rgba.extend_from_slice(&picture.rgba[start..start + (right - left) * 4]);
            }
            let image = egui::ColorImage::from_rgba_unmultiplied([right - left, height], &rgba);
            columns.push((
                ctx.load_texture(
                    format!("{name}-{left}"),
                    image,
                    egui::TextureOptions::LINEAR,
                ),
                left as f32 / width as f32,
                right as f32 / width as f32,
            ));
            left = right;
        }
        Self {
            columns,
            size: Vec2::new(width as f32, height as f32),
            at: Instant::now(),
        }
    }

    /// Puts `picture` in place of this one: into the same texture when it is the same
    /// size and fits one (a video's next picture), else into new ones.
    pub(super) fn replace(&mut self, ctx: &egui::Context, name: &str, picture: &Picture) {
        let size = Vec2::new(picture.width as f32, picture.height as f32);
        match self.columns.as_mut_slice() {
            [(texture, _, _)] if size == self.size => {
                let image = egui::ColorImage::from_rgba_unmultiplied(
                    [picture.width as usize, picture.height as usize],
                    &picture.rgba,
                );
                texture.set(image, egui::TextureOptions::LINEAR);
                self.at = Instant::now();
            }
            _ => *self = Self::upload(ctx, name, picture),
        }
    }

    /// The texture holding the column at `u` (0 to 1 across), with the part of the
    /// picture's width it holds.
    pub(super) fn column_at(&self, u: f32) -> Option<(egui::TextureId, f32, f32)> {
        self.columns
            .iter()
            .find(|(_, from, to)| (*from..=*to).contains(&u))
            .map(|(texture, from, to)| (texture.id(), *from, *to))
    }

    /// Draws the part `part` of the picture (fractions of it, 0 to 1) into `into`.
    pub(super) fn paint(&self, painter: &egui::Painter, into: Rect, part: Rect) {
        let across = part.width().max(f32::EPSILON);
        for (texture, from, to) in &self.columns {
            let (left, right) = (part.min.x.max(*from), part.max.x.min(*to));
            if left >= right {
                continue;
            }
            let x = |u: f32| into.min.x + (u - part.min.x) / across * into.width();
            let width = (to - from).max(f32::EPSILON);
            painter.image(
                texture.id(),
                Rect::from_min_max(
                    Pos2::new(x(left), into.min.y),
                    Pos2::new(x(right), into.max.y),
                ),
                Rect::from_min_max(
                    Pos2::new((left - from) / width, part.min.y),
                    Pos2::new((right - from) / width, part.max.y),
                ),
                Color32::WHITE,
            );
        }
    }
}

/// One picture of a camera: the one shown, and the fetch of its next one.
#[derive(Default)]
pub(super) struct PictureSlot {
    pick: Option<WebcamPick>,
    pub(super) shown: Option<Result<Shown, String>>,
    /// When the fetch under way, or the last one, started.
    pub(super) asked: Option<Instant>,
}

impl PictureSlot {
    /// Starts fetching `ask`, keeping the picture shown until the new one arrives.
    pub(super) fn ask(
        &mut self,
        runtime: &globecraft_data::runtime::ServiceRuntime,
        ctx: &egui::Context,
        camera: &Webcam,
        ask: PictureAsk,
    ) {
        let ctx = ctx.clone();
        self.pick = Some(WebcamPick::start(runtime, camera, ask, move || {
            ctx.request_repaint()
        }));
        self.asked = Some(Instant::now());
    }

    /// Uploads a picture that arrived; whether one did.
    pub(super) fn receive(&mut self, ctx: &egui::Context, name: &str) -> bool {
        let Some(arrived) = self.pick.as_ref().and_then(WebcamPick::take) else {
            return false;
        };
        self.pick = None;
        self.shown = Some(
            arrived
                .map(|picture| Shown::upload(ctx, name, &picture))
                .map_err(|error| error.to_string()),
        );
        true
    }

    pub(super) fn loading(&self) -> bool {
        self.pick.is_some()
    }

    /// The picture, when one arrived.
    pub(super) fn picture(&self) -> Option<&Shown> {
        self.shown.as_ref()?.as_ref().ok()
    }
}

/// A camera's live video playing: its newest picture on the GPU.
pub(super) struct PlayingVideo {
    video: WebcamVideo,
    pub(super) shown: Option<Shown>,
}

impl PlayingVideo {
    pub(super) fn new(video: WebcamVideo) -> Self {
        Self { video, shown: None }
    }

    /// Uploads the newest picture, when one came.
    pub(super) fn receive(&mut self, ctx: &egui::Context) {
        let Some(picture) = self.video.take_frame() else {
            return;
        };
        match &mut self.shown {
            Some(shown) => shown.replace(ctx, "webcam-video", &picture),
            None => self.shown = Some(Shown::upload(ctx, "webcam-video", &picture)),
        }
    }

    /// Why it stopped, when it did.
    pub(super) fn error(&self) -> Option<String> {
        self.video.error()
    }
}
