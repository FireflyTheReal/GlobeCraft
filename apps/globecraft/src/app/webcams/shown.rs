//! A webcam picture on the GPU, and the fetch that brings the next one. A sharp
//! panorama is wider than one texture may be, so a picture is kept as columns; and
//! as smaller copies, for drawing it small without shimmer.
use eframe::egui::{self, Color32, Pos2, Rect, Vec2};
use globecraft_data::street_photos::Picture;
use globecraft_data::webcams::{PictureAsk, Webcam, WebcamPick, WebcamVideo};
use std::time::Instant;

/// The widest texture made: GPUs take 8192 pixels at least.
const MAX_TEXTURE_SIDE: usize = 8192;

/// One size of a picture on the GPU: its columns, each with the part of the picture's
/// width it holds (0 to 1).
struct Level {
    columns: Vec<(egui::TextureHandle, f32, f32)>,
}

impl Level {
    fn upload(ctx: &egui::Context, name: &str, picture: &Picture) -> Self {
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
                    format!("{name}-{width}-{left}"),
                    image,
                    egui::TextureOptions::LINEAR,
                ),
                left as f32 / width as f32,
                right as f32 / width as f32,
            ));
            left = right;
        }
        Self { columns }
    }
}

/// A picture on the GPU at its size and at its halvings (the GPU here cannot shrink a
/// texture smoothly, so a picture shown much smaller is drawn from a smaller copy).
pub(super) struct Shown {
    /// The picture first, then each half as large.
    levels: Vec<Level>,
    pub(super) size: Vec2,
    pub(super) at: Instant,
}

impl Shown {
    /// Uploads a picture and its halvings (`levels`, the picture first).
    pub(super) fn upload(ctx: &egui::Context, name: &str, levels: &[Picture]) -> Self {
        let size = levels.first().map_or(Vec2::ZERO, |picture| {
            Vec2::new(picture.width as f32, picture.height as f32)
        });
        Self {
            levels: levels
                .iter()
                .map(|picture| Level::upload(ctx, name, picture))
                .collect(),
            size,
            at: Instant::now(),
        }
    }

    /// Puts `picture` in place of this one: into the same texture when it is the same
    /// size and fits one (a video's next picture), else into new ones.
    pub(super) fn replace(&mut self, ctx: &egui::Context, name: &str, picture: &Picture) {
        let size = Vec2::new(picture.width as f32, picture.height as f32);
        match self.levels.as_mut_slice() {
            [level] if size == self.size && level.columns.len() == 1 => {
                let image = egui::ColorImage::from_rgba_unmultiplied(
                    [picture.width as usize, picture.height as usize],
                    &picture.rgba,
                );
                level.columns[0].0.set(image, egui::TextureOptions::LINEAR);
                self.at = Instant::now();
            }
            _ => *self = Self::upload(ctx, name, std::slice::from_ref(picture)),
        }
    }

    /// The bytes its textures take (about).
    pub(super) fn bytes(&self) -> usize {
        // Each halving adds a quarter of the one before.
        (self.size.x * self.size.y * 4.0 * 4.0 / 3.0) as usize
    }

    /// The texture holding the column at `u` (0 to 1 across) of the picture at its
    /// size, with the part of the picture's width it holds.
    pub(super) fn column_at(&self, u: f32) -> Option<(egui::TextureId, f32, f32)> {
        self.levels
            .first()?
            .columns
            .iter()
            .find(|(_, from, to)| (*from..=*to).contains(&u))
            .map(|(texture, from, to)| (texture.id(), *from, *to))
    }

    /// Draws the part `part` of the picture (fractions of it, 0 to 1) into `into`,
    /// from the copy closest to the size it is drawn at (but not smaller).
    pub(super) fn paint(&self, painter: &egui::Painter, into: Rect, part: Rect) {
        let across = part.width().max(f32::EPSILON);
        let drawn_pixels = into.width() * painter.pixels_per_point();
        let shrink = across * self.size.x / drawn_pixels.max(1.0);
        let wanted = if shrink >= 2.0 {
            shrink.log2().floor() as usize
        } else {
            0
        };
        let Some(level) = self
            .levels
            .get(wanted.min(self.levels.len().saturating_sub(1)))
        else {
            return;
        };
        for (texture, from, to) in &level.columns {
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
                .map(|picture| Shown::upload(ctx, name, &picture.levels))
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
            None => {
                self.shown = Some(Shown::upload(
                    ctx,
                    "webcam-video",
                    std::slice::from_ref(&picture),
                ))
            }
        }
    }

    /// Why it stopped, when it did.
    pub(super) fn error(&self) -> Option<String> {
        self.video.error()
    }
}
