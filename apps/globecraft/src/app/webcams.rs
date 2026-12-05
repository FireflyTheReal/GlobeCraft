//! Live webcams (Julien 2026-12-05): cameras as markers with the way they look, the
//! picked camera's current picture in the side pane with its service's credit, and
//! the picture large over the globe (a panorama to look along).
use super::App;
use super::here::Card;
use eframe::egui::{self, Color32, Pos2, Rect, Stroke};
use globecraft_core::commands::WebcamCommand;
use globecraft_core::commands::params::SelectWebcam;
use globecraft_core::held::Held;
use globecraft_core::language::Lang;
use globecraft_core::layers::MapLayer;
use globecraft_data::webcams::{LiveWebcams, Webcam, WebcamPick, WebcamSource};
use globecraft_render::webcams::{WebcamMarker, marker_at, markers};
use serde_json::{Value, json};
use std::time::Instant;

mod card;
mod large;

/// A marker's radius, and how far from it a click still picks it (points).
const MARKER_RADIUS_POINTS: f32 = 4.0;
const PICK_RADIUS_POINTS: f32 = 10.0;
/// How far the lines showing the way a camera looks reach (points).
const HEADING_POINTS: f32 = 11.0;
const CONE_POINTS: f32 = 16.0;
/// How much of its colour a camera's view fills.
const CONE_FILL_OPACITY: f32 = 0.25;
/// The picked camera's ring (points).
const PICKED_RING_POINTS: f32 = 8.0;
const OUTLINE: Color32 = Color32::from_rgb(30, 30, 30);
/// Panoramas, road cameras and volcano cameras each in their colour.
const PANORAMA_COLOUR: Color32 = Color32::from_rgb(64, 196, 255);
const ROAD_COLOUR: Color32 = Color32::from_rgb(255, 200, 40);
const VOLCANO_COLOUR: Color32 = Color32::from_rgb(255, 90, 60);
/// A minute, for "loaded N minutes ago".
const SECONDS_PER_MINUTE: u64 = 60;

/// The cameras, the markers last placed, and the picked camera.
#[derive(Default)]
pub(super) struct WebcamState {
    pub(super) feed: LiveWebcams,
    markers: Vec<WebcamMarker>,
    /// What the markers were placed for: placed again only when it changes. Its
    /// cameras are the list the markers' indexes point into.
    placed_for: Option<Placed>,
    pub(super) selected: Option<SelectedWebcam>,
}

/// The view, the cameras and the relief the markers were placed for.
#[derive(PartialEq)]
struct Placed {
    basis: globecraft_core::camera::Basis,
    rect: Rect,
    cameras: Held<[Webcam]>,
    ground: Option<globecraft_render::overlays::OverlayGround>,
    depth: Option<Held<globecraft_render::overlays::DepthMap>>,
}

/// The camera shown in the side pane.
pub(super) struct SelectedWebcam {
    camera: Webcam,
    view: usize,
    pick: WebcamPick,
    shown: Option<Result<Shown, String>>,
    /// The large view is open, and where it looks.
    large: bool,
    look: large::LargeView,
}

/// A picture that arrived, on the GPU.
struct Shown {
    texture: egui::TextureHandle,
    at: Instant,
}

fn colour(source: WebcamSource) -> Color32 {
    match source {
        WebcamSource::Panomax | WebcamSource::FotoWebcam => PANORAMA_COLOUR,
        WebcamSource::Digitraffic | WebcamSource::Dgt | WebcamSource::Nzta | WebcamSource::Tfl => {
            ROAD_COLOUR
        }
        WebcamSource::UsgsAshCam | WebcamSource::GeoNet => VOLCANO_COLOUR,
    }
}

impl App {
    /// Whether the camera markers show now.
    fn webcams_shown(&self) -> bool {
        self.layer(MapLayer::Webcams)
            && self.cam.alt <= globecraft_data::webcams::MAX_ALTITUDE_KM
            && self.explorer.on_earth()
            && !self.flat_earth.open
    }

    /// The markers of the cameras in view; the picked one ringed.
    pub(super) fn paint_webcams(
        &mut self,
        painter: &egui::Painter,
        basis: &globecraft_core::camera::Basis,
        rect: Rect,
    ) {
        if !self.webcams_shown() {
            self.live.webcams.markers.clear();
            self.live.webcams.placed_for = None;
            return;
        }
        let source = self.ground_source();
        let depth = self.frame.renderer.depth_for(basis, rect);
        let (scale, dim) = (self.settings.map_scale, self.time_dim(MapLayer::Webcams));
        let webcams = &mut self.live.webcams;
        let placed = Placed {
            basis: *basis,
            rect,
            cameras: Held(webcams.feed.shared_snapshot()),
            ground: source.ground(),
            depth: depth.as_ref().map(Held::of),
        };
        if webcams.placed_for.as_ref() != Some(&placed) {
            let heights = source.heights();
            let ground = heights
                .as_ref()
                .map(|heights| heights as &dyn globecraft_render::overlays::Ground);
            let visibility = globecraft_render::overlays::TerrainVisibility::new(basis, ground)
                .map(|visibility| visibility.with_depth(depth.as_deref(), rect));
            webcams.markers = markers(basis, rect, ground, visibility.as_ref(), &placed.cameras.0);
            webcams.placed_for = Some(placed);
        }
        let Some(placed) = &webcams.placed_for else {
            return;
        };
        let mut painter = painter.clone();
        // Cameras show only the present: dimmed while another time is shown.
        painter.multiply_opacity(dim);
        let picked = webcams.selected.as_ref().map(|selected| &selected.camera);
        for marker in &webcams.markers {
            let camera = &placed.cameras.0[marker.index];
            let fill = colour(camera.source);
            if let Some([left, right]) = marker.cone {
                let reach = CONE_POINTS * scale;
                painter.add(egui::Shape::convex_polygon(
                    vec![
                        marker.at,
                        marker.at + left * reach,
                        marker.at + right * reach,
                    ],
                    fill.gamma_multiply(CONE_FILL_OPACITY),
                    Stroke::NONE,
                ));
            } else if let Some(heading) = marker.heading
                && !camera.panorama()
            {
                painter.line_segment(
                    [marker.at, marker.at + heading * HEADING_POINTS * scale],
                    Stroke::new(2.0 * scale, fill),
                );
            }
            painter.circle(
                marker.at,
                MARKER_RADIUS_POINTS * scale,
                fill,
                Stroke::new(1.0 * scale, OUTLINE),
            );
            if camera.panorama() {
                // A 360° panorama: a ring around it.
                painter.circle_stroke(
                    marker.at,
                    (MARKER_RADIUS_POINTS + 2.0) * scale,
                    Stroke::new(1.2 * scale, fill),
                );
            }
            if picked.is_some_and(|picked| picked.source == camera.source && picked.id == camera.id)
            {
                painter.circle_stroke(
                    marker.at,
                    PICKED_RING_POINTS * scale,
                    Stroke::new(2.0 * scale, Color32::WHITE),
                );
            }
        }
    }

    /// The camera marker under `pointer`, when the markers show.
    pub(super) fn webcam_at(&self, pointer: Pos2) -> Option<&Webcam> {
        if !self.webcams_shown() {
            return None;
        }
        let webcams = &self.live.webcams;
        let placed = webcams.placed_for.as_ref()?;
        marker_at(
            &webcams.markers,
            pointer,
            PICK_RADIUS_POINTS * self.settings.map_scale,
        )
        .map(|marker| &placed.cameras.0[marker.index])
    }

    /// The credits of the services whose cameras are on screen.
    pub(super) fn webcam_credits(&self) -> Vec<String> {
        let Some(placed) = &self.live.webcams.placed_for else {
            return Vec::new();
        };
        let mut sources: Vec<WebcamSource> = Vec::new();
        for marker in &self.live.webcams.markers {
            let source = placed.cameras.0[marker.index].source;
            if !sources.contains(&source) {
                sources.push(source);
            }
        }
        sources.sort_by_key(|source| WebcamSource::ALL.iter().position(|s| s == source));
        sources
            .into_iter()
            .map(|source| source.credit().to_owned())
            .collect()
    }

    /// The layer's state for the Layers pane: how many cameras, from how many
    /// services, and each failed service's error.
    pub(super) fn webcam_status(&self, lang: Lang) -> Vec<String> {
        let sources = self.live.webcams.feed.sources();
        let count: usize = sources.iter().map(|status| status.cameras).sum();
        let mut lines = Vec::new();
        if count == 0 && sources.iter().all(|status| status.error.is_none()) {
            lines.push(lang.text("webcams-loading-status").to_owned());
        } else {
            let answered = sources.iter().filter(|status| status.cameras > 0).count();
            lines.push(lang.format(
                "webcams-status",
                &[("count", count.into()), ("sources", answered.into())],
            ));
        }
        if self.cam.alt > globecraft_data::webcams::MAX_ALTITUDE_KM {
            lines.push(lang.format(
                "webcams-hidden-status",
                &[(
                    "altitude",
                    (globecraft_data::webcams::MAX_ALTITUDE_KM as u64).into(),
                )],
            ));
        }
        for status in sources {
            if let Some(error) = status.error {
                lines.push(lang.format(
                    "webcams-source-error",
                    &[
                        ("source", status.source.name().into()),
                        ("error", error.into()),
                    ],
                ));
            }
        }
        lines
    }

    pub(super) fn run_webcam(&mut self, command: WebcamCommand) -> Result<Value, String> {
        match command {
            WebcamCommand::Select(SelectWebcam { source, id, view }) => {
                let source = WebcamSource::from_code(&source.to_ascii_lowercase())
                    .ok_or("source: one of the webcam services (see the command's schema)")?;
                let camera = self
                    .live
                    .webcams
                    .feed
                    .shared_snapshot()
                    .iter()
                    .find(|camera| camera.source == source && *camera.id == *id)
                    .cloned()
                    .ok_or("no such camera loaded (Layers → Live webcams)")?;
                let view = usize::try_from(view.unwrap_or(0)).unwrap_or(usize::MAX);
                if view >= camera.views.len() {
                    return Err(format!("view: 0 to {}", camera.views.len() - 1));
                }
                self.close_other_cards(Card::Webcam);
                let ctx = self.ctx.clone();
                let pick =
                    WebcamPick::start(&self.runtime, &camera, view, move || ctx.request_repaint());
                // The same camera again keeps the large view open and where it looks.
                let (large, look) = match self.live.webcams.selected.take() {
                    Some(held) if held.camera.source == source && held.camera.id == camera.id => {
                        (held.large, held.look)
                    }
                    _ => (false, large::LargeView::default()),
                };
                let reply = json!({
                    "source": source.code(),
                    "id": id,
                    "name": &*camera.name,
                    "view": view,
                    "views": camera.views.len(),
                    "page": camera.page.as_deref(),
                });
                self.live.webcams.selected = Some(SelectedWebcam {
                    camera,
                    view,
                    pick,
                    shown: None,
                    large,
                    look,
                });
                Ok(reply)
            }
            WebcamCommand::Clear => {
                self.live.webcams.selected = None;
                Ok(Value::Null)
            }
            WebcamCommand::Large(switch) => {
                let selected = self
                    .live
                    .webcams
                    .selected
                    .as_mut()
                    .ok_or("no webcam is shown (webcam.select)")?;
                selected.large = switch.on.unwrap_or(!selected.large);
                Ok(json!({"on": selected.large}))
            }
        }
    }
}
