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
use globecraft_render::webcams::{WebcamGroup, WebcamMarker, group_at, groups, markers};
use serde_json::{Value, json};
use std::sync::Arc;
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
/// Markers closer than this on screen are drawn as one group with their count
/// (points), and a group's circle grows with its count from its smallest radius.
const GROUP_CELL_POINTS: f32 = 18.0;
const GROUP_RADIUS_POINTS: f32 = 7.0;
const GROUP_RADIUS_PER_DECADE_POINTS: f32 = 3.0;
const GROUP_TEXT_POINTS: f32 = 10.0;
/// A group of cameras of more than one kind.
const MIXED_COLOUR: Color32 = Color32::from_rgb(235, 235, 235);
const GROUP_TEXT_COLOUR: Color32 = Color32::from_rgb(20, 20, 20);
/// Above this altitude a camera's view is not drawn: its cone would cover a region.
const MAX_CONE_ALTITUDE_KM: f64 = 1_500.0;
/// A click on a group flies this many times closer, but not below this altitude.
const GROUP_ZOOM_FACTOR: f64 = 4.0;
const MIN_GROUP_FLIGHT_KM: f64 = 2.0;
/// A minute, for "loaded N minutes ago".
const SECONDS_PER_MINUTE: u64 = 60;

/// The cameras, the markers last placed, and the picked camera.
#[derive(Default)]
pub(super) struct WebcamState {
    pub(super) feed: LiveWebcams,
    markers: Vec<WebcamMarker>,
    /// The markers close together on screen gathered: what is drawn.
    groups: Vec<WebcamGroup>,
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
    /// The width of the squares markers are grouped in (points).
    cell_points: f32,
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

/// What a click on the cameras' markers picks.
pub(super) enum WebcamClick {
    /// One camera: its service's code and its id.
    Camera(&'static str, Arc<str>),
    /// A group: fly there, closer.
    Group {
        lat: f64,
        lon: f64,
        altitude_km: f64,
    },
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
        self.layer(MapLayer::Webcams) && self.explorer.on_earth() && !self.flat_earth.open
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
            self.live.webcams.groups.clear();
            self.live.webcams.placed_for = None;
            return;
        }
        let source = self.ground_source();
        let depth = self.frame.renderer.depth_for(basis, rect);
        let (scale, dim) = (self.settings.map_scale, self.time_dim(MapLayer::Webcams));
        let cones = self.cam.alt <= MAX_CONE_ALTITUDE_KM;
        let webcams = &mut self.live.webcams;
        let placed = Placed {
            basis: *basis,
            rect,
            cameras: Held(webcams.feed.shared_snapshot()),
            cell_points: GROUP_CELL_POINTS * scale,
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
            webcams.groups = groups(&webcams.markers, placed.cell_points);
            webcams.placed_for = Some(placed);
        }
        let Some(placed) = &webcams.placed_for else {
            return;
        };
        let mut painter = painter.clone();
        // Cameras show only the present: dimmed while another time is shown.
        painter.multiply_opacity(dim);
        let picked = webcams.selected.as_ref().map(|selected| &selected.camera);
        let is_picked = |camera: &Webcam| {
            picked.is_some_and(|picked| picked.source == camera.source && picked.id == camera.id)
        };
        for group in &webcams.groups {
            let members = || {
                group
                    .members
                    .iter()
                    .map(|&member| &placed.cameras.0[webcams.markers[member].index])
            };
            if let [only] = group.members[..] {
                let marker = &webcams.markers[only];
                let camera = &placed.cameras.0[marker.index];
                paint_marker(&painter, marker, camera, scale, cones, is_picked(camera));
                continue;
            }
            // Several cameras close together: one circle with their count, in their
            // kind's colour when they are all of one kind.
            let first = colour(members().next().map_or(WebcamSource::Panomax, |c| c.source));
            let fill = if members().all(|camera| colour(camera.source) == first) {
                first
            } else {
                MIXED_COLOUR
            };
            let count = group.members.len();
            let radius = (GROUP_RADIUS_POINTS
                + GROUP_RADIUS_PER_DECADE_POINTS * (count as f32).log10())
                * scale;
            painter.circle(group.at, radius, fill, Stroke::new(1.0 * scale, OUTLINE));
            painter.text(
                group.at,
                egui::Align2::CENTER_CENTER,
                count.to_string(),
                egui::FontId::proportional(GROUP_TEXT_POINTS * scale),
                GROUP_TEXT_COLOUR,
            );
            if members().any(is_picked) {
                painter.circle_stroke(
                    group.at,
                    radius + 3.0 * scale,
                    Stroke::new(2.0 * scale, Color32::WHITE),
                );
            }
        }
    }

    /// What a click at `pointer` picks among the cameras' markers: a camera, or a
    /// group to fly closer to.
    pub(super) fn webcam_click(&self, pointer: Pos2) -> Option<WebcamClick> {
        if !self.webcams_shown() {
            return None;
        }
        let webcams = &self.live.webcams;
        let placed = webcams.placed_for.as_ref()?;
        let group = group_at(
            &webcams.groups,
            pointer,
            PICK_RADIUS_POINTS * self.settings.map_scale,
        )?;
        let cameras = group
            .members
            .iter()
            .map(|&member| &placed.cameras.0[webcams.markers[member].index]);
        if let [only] = group.members[..] {
            let camera = &placed.cameras.0[webcams.markers[only].index];
            return Some(WebcamClick::Camera(
                camera.source.code(),
                Arc::clone(&camera.id),
            ));
        }
        // Their middle, as the mean of their directions from the Earth's centre (right
        // across the antimeridian too).
        let sum = cameras.fold(glam::DVec3::ZERO, |sum, camera| {
            let (lat, lon) = (camera.lat.to_radians(), camera.lon.to_radians());
            sum + glam::DVec3::new(lat.cos() * lon.cos(), lat.cos() * lon.sin(), lat.sin())
        });
        Some(WebcamClick::Group {
            lat: sum.z.atan2(sum.x.hypot(sum.y)).to_degrees(),
            lon: sum.y.atan2(sum.x).to_degrees(),
            altitude_km: (self.cam.alt / GROUP_ZOOM_FACTOR).max(MIN_GROUP_FLIGHT_KM),
        })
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

/// One camera's marker: its view (a cone, or a line its way) while `cones`, a ring
/// for a 360° panorama, and a white ring when it is the one shown.
fn paint_marker(
    painter: &egui::Painter,
    marker: &WebcamMarker,
    camera: &Webcam,
    scale: f32,
    cones: bool,
    picked: bool,
) {
    let fill = colour(camera.source);
    if cones {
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
    if picked {
        painter.circle_stroke(
            marker.at,
            PICKED_RING_POINTS * scale,
            Stroke::new(2.0 * scale, Color32::WHITE),
        );
    }
}
