//! The Sun's newest picture large, in its full 4,096 pixels: zoomed by scrolling, moved by
//! dragging, in any of its lights.
use super::App;
use crate::app::articles::Job;
use crate::app::ui::surface::{Surface, Width};
use eframe::egui::{
    self, Color32, ColorImage, Pos2, Rect, Sense, TextureHandle, TextureOptions, pos2, vec2,
};
use globecraft_data::solar::{self, Light};
use serde_json::{Value, json};
use std::time::Instant;

const HEIGHT: f32 = 640.0;
const LEAST: egui::Vec2 = vec2(420.0, 360.0);
/// The rows over and under the picture.
const ROWS: f32 = 66.0;
const ZOOM_PER_POINT: f32 = 0.003;
const MOST_ZOOM: f32 = 24.0;
/// Some graphics cards take no wider picture.
const PIECE: usize = 2_048;

type Fetched = (Light, Result<image::RgbImage, globecraft_data::Error>);

/// The picture in its pieces: each with its place in the whole, 0 to 1.
type Pieces = Vec<(Rect, TextureHandle)>;

pub(super) struct Large {
    pub(super) open: bool,
    fills: bool,
    zoom: f32,
    centre: Pos2,
    picture: Option<(Light, Instant, Pieces)>,
    job: Job<Fetched>,
    failed: Option<Instant>,
}

impl Default for Large {
    fn default() -> Self {
        Self {
            open: false,
            fills: false,
            zoom: 1.0,
            centre: pos2(0.5, 0.5),
            picture: None,
            job: Job::default(),
            failed: None,
        }
    }
}

fn pieces(ctx: &egui::Context, picture: &image::RgbImage) -> Pieces {
    let (wide, high) = (picture.width() as usize, picture.height() as usize);
    let mut pieces = Vec::new();
    for top in (0..high).step_by(PIECE) {
        for left in (0..wide).step_by(PIECE) {
            let (right, below) = ((left + PIECE).min(wide), (top + PIECE).min(high));
            let mut bytes = Vec::with_capacity((right - left) * (below - top) * 3);
            for row in top..below {
                let start = (row * wide + left) * 3;
                bytes.extend_from_slice(&picture.as_raw()[start..start + (right - left) * 3]);
            }
            let colours = ColorImage::from_rgb([right - left, below - top], &bytes);
            let name = format!("large-sun-{left}-{top}");
            let texture = ctx.load_texture(name, colours, TextureOptions::LINEAR);
            let share = |x: usize, y: usize| pos2(x as f32 / wide as f32, y as f32 / high as f32);
            pieces.push((
                Rect::from_min_max(share(left, top), share(right, below)),
                texture,
            ));
        }
    }
    pieces
}

impl super::SunState {
    pub(in crate::app) fn large_is_open(&self) -> bool {
        self.large.open
    }
}

impl App {
    /// The large picture over the globe, while it is open.
    pub(super) fn large_sun(&mut self, ctx: &egui::Context) {
        if !self.sun.large.open {
            return;
        }
        let light = self.sun.light;
        let large = &mut self.sun.large;
        if let Some((of, picture)) = large.job.take() {
            match picture {
                Ok(picture) => {
                    large.picture = Some((of, Instant::now(), pieces(ctx, &picture)));
                    large.failed = None;
                }
                Err(error) => {
                    globecraft_data::log_line!("the Sun's large picture: {error}");
                    large.failed = Some(Instant::now());
                }
            }
        }
        let old =
            |of: &(Light, Instant, Pieces)| of.0 != light || of.1.elapsed() > super::PICTURE_AGAIN;
        let rests = large
            .failed
            .is_some_and(|failed| failed.elapsed() < super::RETRY);
        if large.picture.as_ref().is_none_or(old) && !rests && large.job.idle() {
            let done = large.job.begin(ctx);
            (self.runtime).spawn(async move { done((light, solar::large_picture(light).await)) });
        }
        let lang = self.lang;
        let mut run: Vec<(&'static str, Value)> = Vec::new();
        // The small one until the large one is here.
        let small = (self.sun.picture.as_ref())
            .filter(|(of, ..)| *of == light)
            .map(|(_, _, texture)| texture.id());
        let mut lights = Vec::new();
        let large = &mut self.sun.large;
        let (open, _) = Surface::dialog("large_sun", lang.text("sun-now"), Width::Large)
            .height(HEIGHT)
            .resizable(LEAST)
            .filling_globe(large.fills)
            .show(ctx, lang, |ui| {
                ui.horizontal_wrapped(|ui| {
                    super::pane::light_choice(ui, lang, light, &mut lights);
                });
                let size = (ui.available_size() - vec2(0.0, ROWS / 2.0)).max(vec2(1.0, 1.0));
                let (place, response) = ui.allocate_exact_size(size, Sense::click_and_drag());
                large.paint(ui, place, &response, light, small);
                ui.horizontal(|ui| {
                    let key = if large.fills {
                        "webcam-restore"
                    } else {
                        "webcam-maximize"
                    };
                    if ui.button(lang.text(key)).clicked() {
                        large.fills = !large.fills;
                    }
                    ui.weak(lang.text("photo-zoom-help"));
                    ui.weak("NASA/SDO, AIA, HMI");
                });
            });
        run.extend(lights);
        if !open {
            run.push(("sun.large", json!({"on": false})));
        }
        for (id, params) in run {
            self.run_reporting(id, params);
        }
    }
}

impl Large {
    fn paint(
        &mut self,
        ui: &egui::Ui,
        place: Rect,
        response: &egui::Response,
        light: Light,
        small: Option<egui::TextureId>,
    ) {
        let painter = ui.painter_at(place);
        painter.rect_filled(place, 0.0, Color32::BLACK);
        if response.double_clicked() {
            (self.zoom, self.centre) = (1.0, pos2(0.5, 0.5));
        }
        let fit = place.width().min(place.height());
        let scroll = ui.input(|input| input.smooth_scroll_delta.y * f32::from(response.hovered()));
        let zoom = (self.zoom * (scroll * ZOOM_PER_POINT).exp()).clamp(1.0, MOST_ZOOM);
        if zoom != self.zoom
            && let Some(at) = response.hover_pos()
        {
            // What is under the pointer stays there.
            let off = at - place.center();
            self.centre += off / (fit * self.zoom) - off / (fit * zoom);
        }
        self.zoom = zoom;
        let drawn = fit * zoom;
        self.centre -= response.drag_delta() / drawn;
        let within = |centre: f32, view: f32| {
            let half = (view / drawn / 2.0).min(0.5);
            centre.clamp(half, 1.0 - half)
        };
        self.centre = pos2(
            within(self.centre.x, place.width()),
            within(self.centre.y, place.height()),
        );
        let whole = Rect::from_min_size(
            place.center() - self.centre.to_vec2() * drawn,
            vec2(drawn, drawn),
        );
        let uv = Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0));
        match &self.picture {
            Some((of, _, pieces)) if *of == light => {
                for (share, texture) in pieces {
                    let at = Rect::from_min_max(
                        whole.min + share.min.to_vec2() * drawn,
                        whole.min + share.max.to_vec2() * drawn,
                    );
                    if at.intersects(place) {
                        painter.image(texture.id(), at, uv, Color32::WHITE);
                    }
                }
            }
            _ => {
                if let Some(small) = small {
                    painter.image(small, whole, uv, Color32::WHITE);
                }
                if self.failed.is_none() {
                    let at = place.right_top() + vec2(-24.0, 24.0);
                    let spinner = Rect::from_center_size(at, vec2(20.0, 20.0));
                    egui::Spinner::new().paint_at(ui, spinner);
                }
            }
        }
    }
}
