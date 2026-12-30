//! Live webcams (Julien 2026-12-05): cameras as markers with the way they look, the
//! picked camera's current picture in the side pane with its service's credit, and
//! the picture large over the globe (a panorama to look along).
use super::App;
use super::here::Card;
use eframe::egui::{self, Color32, Pos2, Rect, Stroke};
use globecraft_core::commands::WebcamCommand;
use globecraft_core::commands::params::{SelectWebcam, SwitchWebcamSource};
use globecraft_core::held::Held;
use globecraft_core::language::Lang;
use globecraft_core::layers::MapLayer;
use globecraft_data::webcams::{LiveWebcams, PictureAsk, Webcam, WebcamSource, WebcamVideo};
use globecraft_render::webcams::{WebcamGroup, WebcamMarker, groups, markers};
use serde_json::{Value, json};
use std::sync::Arc;

mod card;
mod large;
mod look;
mod shown;
mod timeline;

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
const RIVER_COLOUR: Color32 = Color32::from_rgb(40, 200, 170);
const OTHER_COLOUR: Color32 = Color32::from_rgb(180, 130, 255);
/// Groups are drawn as the hazards' clusters are: markers within this of a leader
/// join it (points: twice the largest badge), and a badge grows with its count from
/// the first radius to the second, reached at [`GROUP_FULL_COUNT`].
const GROUP_RADIUS_POINTS: f32 = 2.0 * GROUP_MAX_POINTS;
const GROUP_MIN_POINTS: f32 = 8.0;
const GROUP_MAX_POINTS: f32 = 13.0;
const GROUP_FULL_COUNT: f64 = 1000.0;
const GROUP_TEXT_POINTS: f32 = 10.0;
/// A group of cameras of more than one kind.
const MIXED_COLOUR: Color32 = Color32::from_rgb(140, 140, 150);
/// The pointer still finds a badge this far outside it (points).
const HOVER_SLACK_POINTS: f32 = 3.0;
/// Names listed on a group's hover card.
const GROUP_HOVER_NAMES: usize = 3;
/// Cameras closer than this to each other stand in one place: no zoom parts them, so
/// a click on their group opens one and the card lists the others (metres).
const SAME_PLACE_M: f64 = 50.0;
/// Above this altitude a camera's view is not drawn: its cone would cover a region.
const MAX_CONE_ALTITUDE_KM: f64 = 1_500.0;
/// A click on a group flies this many times closer, but not below this altitude;
/// from there, a click opens its leading camera.
const GROUP_ZOOM_FACTOR: f64 = 4.0;
const MIN_GROUP_FLIGHT_KM: f64 = 1.0;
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
    /// How close markers join a group (points).
    group_points: f32,
    ground: Option<globecraft_render::overlays::OverlayGround>,
    depth: Option<Held<globecraft_render::overlays::DepthMap>>,
}

/// The camera shown in the side pane.
pub(super) struct SelectedWebcam {
    camera: Webcam,
    /// The cameras standing in the same place, one marker with it on the globe.
    beside: Vec<Webcam>,
    view: usize,
    /// Its current picture, fetched again as often as the camera takes one.
    current: shown::PictureSlot,
    /// The sharpest picture its service offers, for the large view.
    sharper: shown::PictureSlot,
    /// Its past pictures, on the large view's timeline.
    archive: timeline::ArchiveView,
    /// The large view is open, and where it looks.
    large: bool,
    look: large::LargeView,
    /// Its live video, while it plays.
    video: Option<shown::PlayingVideo>,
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

/// What a camera shows, for its colour and the legend.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum WebcamKind {
    Panorama,
    Road,
    Volcano,
    River,
    Other,
}

impl WebcamKind {
    pub(super) const ALL: [Self; 5] = [
        Self::Panorama,
        Self::Road,
        Self::Volcano,
        Self::River,
        Self::Other,
    ];

    fn of(source: WebcamSource) -> Self {
        match source {
            WebcamSource::Panomax | WebcamSource::FotoWebcam | WebcamSource::Roundshot => {
                Self::Panorama
            }
            WebcamSource::Digitraffic
            | WebcamSource::Dgt
            | WebcamSource::Nzta
            | WebcamSource::Tfl
            | WebcamSource::Caltrans
            | WebcamSource::Vdot
            | WebcamSource::Deldot
            | WebcamSource::Lithuania
            | WebcamSource::Maryland
            | WebcamSource::NycDot
            | WebcamSource::Toronto
            | WebcamSource::Calgary
            | WebcamSource::DriveBc
            | WebcamSource::HongKong
            | WebcamSource::Singapore
            | WebcamSource::Wsdot
            | WebcamSource::Ohgo
            | WebcamSource::TripCheck
            | WebcamSource::Nsw
            | WebcamSource::Qld
            | WebcamSource::KoreaIts
            | WebcamSource::Ibi(_)
            | WebcamSource::Cars(_)
            | WebcamSource::Iteris(_)
            | WebcamSource::TxDot
            | WebcamSource::Vegagerdin
            | WebcamSource::Trafikverket
            | WebcamSource::Vegvesen
            | WebcamSource::IowaDot
            | WebcamSource::Illinois
            | WebcamSource::NorthDakota
            | WebcamSource::MoDot
            | WebcamSource::Austin
            | WebcamSource::Seattle
            | WebcamSource::Vancouver
            | WebcamSource::Ottawa
            | WebcamSource::Montenegro
            | WebcamSource::Kentucky
            | WebcamSource::NmRoads => Self::Road,
            WebcamSource::UsgsAshCam | WebcamSource::GeoNet | WebcamSource::JmaVolcano => {
                Self::Volcano
            }
            WebcamSource::UsgsRivers => Self::River,
            WebcamSource::OpenDataHub
            | WebcamSource::Arso
            | WebcamSource::MetNorway
            | WebcamSource::AviationWx
            | WebcamSource::Faa
            | WebcamSource::Nps
            | WebcamSource::NdbcBuoys
            | WebcamSource::NoaaGml
            | WebcamSource::OnTheSnow
            | WebcamSource::Usap
            | WebcamSource::Bas
            | WebcamSource::Aad
            | WebcamSource::Amrdc
            | WebcamSource::Windy => Self::Other,
        }
    }

    pub(super) fn colour(self) -> Color32 {
        match self {
            Self::Panorama => PANORAMA_COLOUR,
            Self::Road => ROAD_COLOUR,
            Self::Volcano => VOLCANO_COLOUR,
            Self::River => RIVER_COLOUR,
            Self::Other => OTHER_COLOUR,
        }
    }

    pub(super) fn label_key(self) -> &'static str {
        match self {
            Self::Panorama => "legend-webcams-panorama",
            Self::Road => "legend-webcams-road",
            Self::Volcano => "legend-webcams-volcano",
            Self::River => "legend-webcams-river",
            Self::Other => "legend-webcams-other",
        }
    }
}

fn colour(source: WebcamSource) -> Color32 {
    WebcamKind::of(source).colour()
}

/// A legend's marker for `kind` at `at` (a panorama with its ring).
pub(super) fn legend_symbol(kind: WebcamKind, at: Pos2, radius: f32) -> Vec<egui::Shape> {
    let mut shapes = vec![egui::Shape::circle_filled(at, radius, kind.colour())];
    shapes.push(egui::Shape::circle_stroke(
        at,
        radius,
        Stroke::new(1.0, OUTLINE),
    ));
    if kind == WebcamKind::Panorama {
        shapes.push(egui::Shape::circle_stroke(
            at,
            radius + 2.0,
            Stroke::new(1.2, kind.colour()),
        ));
    }
    shapes
}

/// A group's badge for the legend.
pub(super) fn legend_badge(at: Pos2) -> Vec<egui::Shape> {
    vec![
        egui::Shape::circle_filled(at, GROUP_MIN_POINTS, MIXED_COLOUR),
        egui::Shape::circle_stroke(at, GROUP_MIN_POINTS, Stroke::new(1.5, Color32::WHITE)),
    ]
}

/// Whether the service offers a sharper picture than the current one.
fn has_sharper(camera: &Webcam) -> bool {
    matches!(
        camera.source,
        WebcamSource::Panomax | WebcamSource::FotoWebcam | WebcamSource::Roundshot
    )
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
            group_points: GROUP_RADIUS_POINTS * scale,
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
            webcams.groups = groups(&webcams.markers, &placed.cameras.0, placed.group_points);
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
            // Several cameras close together: a badge with their count on the leading
            // camera, in their kind's colour when they are all of one kind.
            let leader = colour(members().next().map_or(WebcamSource::Panomax, |c| c.source));
            let fill = if members().all(|camera| colour(camera.source) == leader) {
                leader
            } else {
                MIXED_COLOUR
            };
            let radius = badge_radius(group.members.len()) * scale;
            painter.circle(
                group.at,
                radius,
                fill,
                Stroke::new(1.5 * scale, Color32::WHITE),
            );
            let galley = painter.layout_no_wrap(
                count_text(group.members.len()),
                super::fonts::map_font(painter.ctx(), GROUP_TEXT_POINTS * scale),
                Color32::WHITE,
            );
            painter.galley(group.at - galley.size() / 2.0, galley, Color32::WHITE);
            if members().any(is_picked) {
                painter.circle_stroke(
                    group.at,
                    radius + 3.0 * scale,
                    Stroke::new(2.0 * scale, Color32::WHITE),
                );
            }
        }
        self.hover_webcams(&painter, rect);
    }

    /// The group or camera under `pointer`, with the room a click still finds it in.
    fn webcam_group_at(&self, pointer: Pos2) -> Option<&WebcamGroup> {
        let scale = self.settings.map_scale;
        self.live
            .webcams
            .groups
            .iter()
            .filter(|group| {
                let radius = if group.members.len() == 1 {
                    PICK_RADIUS_POINTS
                } else {
                    badge_radius(group.members.len()) + HOVER_SLACK_POINTS
                };
                group.at.distance(pointer) <= radius * scale
            })
            .min_by(|a, b| {
                a.at.distance_sq(pointer)
                    .total_cmp(&b.at.distance_sq(pointer))
            })
    }

    /// The hover card of the camera or group under the pointer: its name, or the count
    /// and the first names.
    fn hover_webcams(&self, painter: &egui::Painter, rect: Rect) {
        let Some(pointer) = painter
            .ctx()
            .pointer_hover_pos()
            .filter(|p| rect.contains(*p))
        else {
            return;
        };
        let webcams = &self.live.webcams;
        let (Some(placed), Some(group)) = (&webcams.placed_for, self.webcam_group_at(pointer))
        else {
            return;
        };
        let names = group
            .members
            .iter()
            .map(|&member| &*placed.cameras.0[webcams.markers[member].index].name);
        let text = if group.members.len() == 1 {
            names.collect::<Vec<_>>().join("")
        } else {
            let mut lines = vec![self.lang.format(
                "webcams-group-hover",
                &[("count", group.members.len().into())],
            )];
            lines.extend(
                names
                    .take(GROUP_HOVER_NAMES)
                    .map(|name| format!("• {name}")),
            );
            lines.join("\n")
        };
        super::live_layers::hover_label(painter, rect, group.at, &text, self.settings.map_scale);
    }

    /// What a click at `pointer` picks among the cameras' markers: a camera; a group
    /// to fly closer to; or, for a group that no zoom parts (its cameras in one place,
    /// or already as close as a click flies), its leading camera, whose card lists the
    /// others.
    pub(super) fn webcam_click(&self, pointer: Pos2) -> Option<WebcamClick> {
        if !self.webcams_shown() {
            return None;
        }
        let webcams = &self.live.webcams;
        let placed = webcams.placed_for.as_ref()?;
        let group = self.webcam_group_at(pointer)?;
        let camera = |member: usize| &placed.cameras.0[webcams.markers[member].index];
        let leader = camera(group.leader());
        let together = group
            .members
            .iter()
            .all(|&member| ground_metres(leader, camera(member)) < SAME_PLACE_M);
        if group.members.len() == 1 || together || self.cam.alt <= MIN_GROUP_FLIGHT_KM * 1.01 {
            return Some(WebcamClick::Camera(
                leader.source.code(),
                Arc::clone(&leader.id),
            ));
        }
        // Their middle, as the mean of their directions from the Earth's centre (right
        // across the antimeridian too).
        let sum = group
            .members
            .iter()
            .fold(glam::DVec3::ZERO, |sum, &member| {
                sum + direction(camera(member))
            });
        Some(WebcamClick::Group {
            lat: sum.z.atan2(sum.x.hypot(sum.y)).to_degrees(),
            lon: sum.y.atan2(sum.x).to_degrees(),
            altitude_km: (self.cam.alt / GROUP_ZOOM_FACTOR).max(MIN_GROUP_FLIGHT_KM),
        })
    }

    /// The cameras standing where `camera` does (within [`SAME_PLACE_M`]), itself left
    /// out: on the globe they are one marker.
    pub(super) fn webcams_beside(&self, camera: &Webcam) -> Vec<Webcam> {
        self.live
            .webcams
            .feed
            .shared_snapshot()
            .iter()
            .filter(|other| !(other.source == camera.source && other.id == camera.id))
            .filter(|other| ground_metres(camera, other) < SAME_PLACE_M)
            .cloned()
            .collect()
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
                let mut current = shown::PictureSlot::default();
                current.ask(&self.runtime, &self.ctx, &camera, PictureAsk::Current(view));
                // The same camera again keeps the large view open, where it looks and
                // its video playing.
                let (large, look, video) = match self.live.webcams.selected.take() {
                    Some(held) if held.camera.source == source && held.camera.id == camera.id => {
                        (held.large, held.look, held.video)
                    }
                    _ => (false, large::LargeView::default(), None),
                };
                let reply = json!({
                    "source": source.code(),
                    "id": id,
                    "name": &*camera.name,
                    "view": view,
                    "views": camera.views.len(),
                    "page": camera.page.as_deref(),
                    "stream": camera.stream.as_deref(),
                });
                let beside = self.webcams_beside(&camera);
                self.live.webcams.selected = Some(SelectedWebcam {
                    camera,
                    beside,
                    view,
                    current,
                    sharper: shown::PictureSlot::default(),
                    archive: timeline::ArchiveView::default(),
                    large,
                    look,
                    video,
                });
                Ok(reply)
            }
            WebcamCommand::Clear => {
                self.live.webcams.selected = None;
                Ok(Value::Null)
            }
            WebcamCommand::Source(SwitchWebcamSource { source, on }) => {
                let source = WebcamSource::from_code(&source.to_ascii_lowercase())
                    .ok_or("source: one of the webcam services (see the command's schema)")?;
                let switches = &mut self.settings.layers.webcams_switched;
                let on = on.unwrap_or(!switches.on(source));
                switches.set(source, on);
                if on
                    && let Some(service) = source.key().and_then(globecraft_data::keys::service)
                    && globecraft_data::keys::get(service.id).is_none()
                {
                    self.ask_for_key(service);
                }
                Ok(json!({"source": source.code(), "on": on}))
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
            WebcamCommand::Video(switch) => {
                let selected = self
                    .live
                    .webcams
                    .selected
                    .as_mut()
                    .ok_or("no webcam is shown (webcam.select)")?;
                let on = switch.on.unwrap_or(selected.video.is_none());
                if !on {
                    selected.video = None;
                } else if selected.video.is_none() {
                    let ctx = self.ctx.clone();
                    let video = WebcamVideo::start(&self.runtime, &selected.camera, move || {
                        ctx.request_repaint()
                    })
                    .map_err(|error| error.to_string())?;
                    selected.video = Some(shown::PlayingVideo::new(video));
                }
                Ok(json!({"on": selected.video.is_some()}))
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

/// A camera's place as a unit direction from the Earth's centre.
fn direction(camera: &Webcam) -> glam::DVec3 {
    let (lat, lon) = (camera.lat.to_radians(), camera.lon.to_radians());
    glam::DVec3::new(lat.cos() * lon.cos(), lat.cos() * lon.sin(), lat.sin())
}

/// How far apart two cameras stand on the ground (metres).
fn ground_metres(a: &Webcam, b: &Webcam) -> f64 {
    direction(a).angle_between(direction(b)) * globecraft_core::EARTH_RADIUS_M
}

/// A badge's radius for `count` cameras (points before the map scale), as the
/// hazards' clusters.
fn badge_radius(count: usize) -> f32 {
    let t = ((count as f64).log10() / GROUP_FULL_COUNT.log10()).clamp(0.0, 1.0) as f32;
    GROUP_MIN_POINTS + (GROUP_MAX_POINTS - GROUP_MIN_POINTS) * t
}

/// A count as a badge shows it: `1k` from a thousand.
fn count_text(count: usize) -> String {
    if count < 1000 {
        count.to_string()
    } else {
        format!("{}k", count / 1000)
    }
}
