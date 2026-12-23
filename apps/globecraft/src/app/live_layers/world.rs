//! Cache styled AIS/orbital meshes without changing polygon/label ordering.
use super::shapes::{Symbol, add_symbol_mesh, parse_symbol};
use eframe::egui::{self, Align2, Color32, Pos2, Shape, Stroke, Vec2};
use globecraft_core::language::Lang;
use globecraft_core::units::{DistanceUnits, KMH_PER_KNOT};
use globecraft_data::{
    satellites::{Satellite, SatelliteGroup},
    vessels::Vessel,
};
use globecraft_render::live_layers::{LiveGeometry, ProjectedSatellite, ProjectedVessel};
use std::sync::{Arc, OnceLock};

const VESSEL_LABEL_ALTITUDE_KM: f64 = 75.0;
const VESSEL_LABEL_LIMIT: usize = 75;
const SATELLITE_LABEL_ALTITUDE_KM: f64 = 900.0;
const SATELLITE_LABEL_LIMIT: usize = 60;
const LABEL_FONT_POINTS: f32 = 10.0;
const LABEL_OFFSET_POINTS: f32 = 8.0;
const SATELLITE_ICON_POINTS: f32 = 5.0;
/// Ships are drawn larger the longer they are, between these sizes (a 120 m ship is
/// drawn at the usual size).
const VESSEL_REFERENCE_LENGTH_M: f32 = 120.0;
const VESSEL_SIZE_RANGE: (f32, f32) = (0.7, 1.6);
/// The symbols are this much longer than the triangle they replace, being slimmer.
const VESSEL_SYMBOL_LENGTH: f32 = 1.3;
/// Half a usual ship's length, as `globecraft_render` projects it.
const SELECTED_SHIP_POINTS: f32 = 8.0;
/// The line from a satellite down to the point below it, when that is this long and
/// the satellite in a low orbit (from the navigation satellites' 20,000 km, the lines
/// only crossed the screen).
const LEASH_MIN_POINTS: f32 = 6.0;
const LEASH_MAX_ALTITUDE_KM: f64 = 2_000.0;
const LEASH_ALPHA: f32 = 0.3;

/// What kind of ship it is, from its AIS ship-and-cargo type: each kind its colour.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::app) enum VesselClass {
    Cargo,
    Tanker,
    Passenger,
    Fishing,
    HighSpeed,
    Tug,
    Service,
    Military,
    Pleasure,
    Other,
    Unknown,
}

impl VesselClass {
    pub const ALL: [Self; 11] = [
        Self::Cargo,
        Self::Tanker,
        Self::Passenger,
        Self::Fishing,
        Self::HighSpeed,
        Self::Tug,
        Self::Service,
        Self::Military,
        Self::Pleasure,
        Self::Other,
        Self::Unknown,
    ];

    /// The AIS ship-and-cargo groups (ITU-R M.1371, table 53).
    pub fn from_code(code: Option<u16>) -> Self {
        match code {
            Some(30) => Self::Fishing,
            Some(31 | 32 | 52) => Self::Tug,
            Some(35 | 55) => Self::Military,
            Some(36 | 37) => Self::Pleasure,
            Some(40..=49) => Self::HighSpeed,
            Some(50 | 51 | 53 | 54 | 58 | 59) => Self::Service,
            Some(60..=69) => Self::Passenger,
            Some(70..=79) => Self::Cargo,
            Some(80..=89) => Self::Tanker,
            Some(90..=99) => Self::Other,
            _ => Self::Unknown,
        }
    }

    /// The selector the tooltip's message chooses its wording by.
    fn selector(self) -> &'static str {
        match self {
            Self::Cargo => "cargo",
            Self::Tanker => "tanker",
            Self::Passenger => "passenger",
            Self::Fishing => "fishing",
            Self::HighSpeed => "high_speed",
            Self::Tug => "tug",
            Self::Service => "service",
            Self::Military => "military",
            Self::Pleasure => "pleasure",
            Self::Other => "other",
            Self::Unknown => "unknown",
        }
    }

    pub fn label_key(self) -> &'static str {
        match self {
            Self::Cargo => "vessel-class-cargo",
            Self::Tanker => "vessel-class-tanker",
            Self::Passenger => "vessel-class-passenger",
            Self::Fishing => "vessel-class-fishing",
            Self::HighSpeed => "vessel-class-high-speed",
            Self::Tug => "vessel-class-tug",
            Self::Service => "vessel-class-service",
            Self::Military => "vessel-class-military",
            Self::Pleasure => "vessel-class-pleasure",
            Self::Other => "vessel-class-other",
            Self::Unknown => "vessel-class-unknown",
        }
    }

    /// Its symbol: a hull for most ships, and its own for passenger ships, fishing
    /// boats with their booms, sailing boats, tugs, catamarans and warships.
    fn symbol(self) -> &'static Symbol {
        static SYMBOLS: OnceLock<[Symbol; 7]> = OnceLock::new();
        let symbols = SYMBOLS.get_or_init(|| {
            [
                include_str!("../../../assets/ships/ship.svg"),
                include_str!("../../../assets/ships/passenger.svg"),
                include_str!("../../../assets/ships/fishing.svg"),
                include_str!("../../../assets/ships/sailing.svg"),
                include_str!("../../../assets/ships/tug.svg"),
                include_str!("../../../assets/ships/fast.svg"),
                include_str!("../../../assets/ships/military.svg"),
            ]
            .map(|svg| parse_symbol(svg, 1.0))
        });
        &symbols[match self {
            Self::Passenger => 1,
            Self::Fishing => 2,
            Self::Pleasure => 3,
            Self::Tug => 4,
            Self::HighSpeed => 5,
            Self::Military => 6,
            Self::Cargo | Self::Tanker | Self::Service | Self::Other | Self::Unknown => 0,
        }]
    }

    pub fn colour(self) -> Color32 {
        match self {
            Self::Cargo => Color32::from_rgb(112, 216, 96),
            Self::Tanker => Color32::from_rgb(240, 92, 92),
            Self::Passenger => Color32::from_rgb(84, 154, 255),
            Self::Fishing => Color32::from_rgb(255, 162, 92),
            Self::HighSpeed => Color32::from_rgb(255, 224, 72),
            Self::Tug => Color32::from_rgb(52, 224, 229),
            Self::Service => Color32::from_rgb(40, 178, 150),
            Self::Military => Color32::from_rgb(176, 136, 255),
            Self::Pleasure => Color32::from_rgb(255, 112, 204),
            Self::Other => Color32::from_rgb(222, 222, 222),
            Self::Unknown => Color32::from_rgb(160, 168, 178),
        }
    }
}

/// A ship's symbol, bow up, `size` points long, for the legend.
pub(in crate::app) fn vessel_symbol(class: VesselClass, center: Pos2, size: f32) -> Shape {
    let mut mesh = egui::Mesh::default();
    let colour = class.colour();
    add_symbol_mesh(
        &mut mesh,
        (center, Vec2::new(0.0, -1.0)),
        size / 24.0,
        class.symbol(),
        (colour, edge(colour)),
        1.0,
    );
    Shape::mesh(mesh)
}

/// The selected ship: as the others, `bow` its direction on screen, but amber and larger,
/// as the selected plane is.
pub(in crate::app) fn selected_ship(
    class: VesselClass,
    (centre, bow): (Pos2, Vec2),
    length_m: Option<f64>,
    scale: f32,
) -> Shape {
    let mut mesh = egui::Mesh::default();
    let bow = if bow.length_sq() > 1e-6 {
        bow.normalized()
    } else {
        Vec2::new(0.0, -1.0)
    };
    add_symbol_mesh(
        &mut mesh,
        (centre, bow),
        SELECTED_SHIP_POINTS * super::shapes::SELECTED_SCALE * scale / 12.0
            * VESSEL_SYMBOL_LENGTH
            * size_of(length_m),
        class.symbol(),
        (
            super::shapes::SELECTED_FILL,
            super::shapes::SELECTED_OUTLINE,
        ),
        1.0,
    );
    Shape::mesh(mesh)
}

/// A ship's size on the map against the usual one, from its length.
fn size_of(length_m: Option<f64>) -> f32 {
    length_m.map_or(1.0, |length| {
        (length as f32 / VESSEL_REFERENCE_LENGTH_M)
            .sqrt()
            .clamp(VESSEL_SIZE_RANGE.0, VESSEL_SIZE_RANGE.1)
    })
}

/// The dark edge around a symbol of this colour.
fn edge(colour: Color32) -> Color32 {
    Color32::from_rgb(colour.r() / 5, colour.g() / 5, colour.b() / 5)
}

/// Each group of satellites its colour…
pub(in crate::app) fn satellite_colour(group: SatelliteGroup) -> Color32 {
    match group {
        SatelliteGroup::Station => Color32::from_rgb(255, 212, 92),
        SatelliteGroup::Navigation => Color32::from_rgb(118, 232, 140),
        SatelliteGroup::Weather => Color32::from_rgb(112, 200, 255),
        SatelliteGroup::Bright => Color32::from_rgb(207, 159, 255),
    }
}

/// …and its symbol: a station with its solar panels, a navigation satellite's
/// diamond, a weather satellite's disc, and a bright satellite's four-pointed star.
pub(in crate::app) fn satellite_symbol(
    group: SatelliteGroup,
    at: Pos2,
    size: f32,
    scale: f32,
) -> Vec<Shape> {
    lit_satellite_symbol(group, at, size, scale, true)
}

/// A satellite in the Earth's shadow is drawn this much fainter (F2), so the sunlit
/// ones (the ones seen at dusk) stand out.
pub(in crate::app) const SHADOWED_SATELLITE_ALPHA: f32 = 0.3;

/// `satellite_symbol`, faint while in the Earth's shadow (`lit` false).
pub(in crate::app) fn lit_satellite_symbol(
    group: SatelliteGroup,
    at: Pos2,
    size: f32,
    scale: f32,
    lit: bool,
) -> Vec<Shape> {
    let fill =
        satellite_colour(group).gamma_multiply(if lit { 1.0 } else { SHADOWED_SATELLITE_ALPHA });
    let stroke = Stroke::new(scale, edge(fill));
    let s = size;
    let polygon = |points: Vec<Vec2>| {
        Shape::convex_polygon(points.into_iter().map(|p| at + p).collect(), fill, stroke)
    };
    match group {
        SatelliteGroup::Station => {
            let panel = |side: f32| {
                polygon(vec![
                    Vec2::new(side * 0.55 * s, -0.45 * s),
                    Vec2::new(side * 1.7 * s, -0.45 * s),
                    Vec2::new(side * 1.7 * s, 0.45 * s),
                    Vec2::new(side * 0.55 * s, 0.45 * s),
                ])
            };
            vec![
                panel(-1.0),
                panel(1.0),
                polygon(vec![
                    Vec2::new(-0.55 * s, -0.7 * s),
                    Vec2::new(0.55 * s, -0.7 * s),
                    Vec2::new(0.55 * s, 0.7 * s),
                    Vec2::new(-0.55 * s, 0.7 * s),
                ]),
            ]
        }
        SatelliteGroup::Navigation => vec![polygon(vec![
            Vec2::new(0.0, -s),
            Vec2::new(s, 0.0),
            Vec2::new(0.0, s),
            Vec2::new(-s, 0.0),
        ])],
        SatelliteGroup::Weather => vec![
            Shape::circle_filled(at, 0.8 * s, fill),
            Shape::circle_stroke(at, 0.8 * s, stroke),
        ],
        SatelliteGroup::Bright => {
            let star: Vec<Vec2> = (0..8)
                .map(|i| {
                    let angle = i as f32 * std::f32::consts::FRAC_PI_4;
                    let radius = if i % 2 == 0 { 1.1 * s } else { 0.4 * s };
                    Vec2::new(angle.sin(), -angle.cos()) * radius
                })
                .collect();
            // Not convex, but every point sees the centre: a triangle fan from it.
            let mut mesh = egui::Mesh::default();
            mesh.colored_vertex(at, fill);
            for point in &star {
                mesh.colored_vertex(at + *point, fill);
            }
            for i in 0..star.len() as u32 {
                mesh.indices
                    .extend_from_slice(&[0, 1 + i, 1 + (i + 1) % star.len() as u32]);
            }
            vec![
                Shape::mesh(mesh),
                Shape::closed_line(star.into_iter().map(|p| at + p).collect(), stroke),
            ]
        }
    }
}
struct Cached<T> {
    geometry: Arc<Vec<T>>,
    shapes: Vec<Shape>,
}
#[derive(Default)]
pub(in crate::app) struct WorldShapes {
    vessels: Option<Cached<ProjectedVessel>>,
    satellites: Option<Cached<ProjectedSatellite>>,
}
impl WorldShapes {
    pub fn vessels(&mut self, painter: &egui::Painter, geometry: &LiveGeometry) -> &[Shape] {
        let stale = self
            .vessels
            .as_ref()
            .is_none_or(|old| !Arc::ptr_eq(&old.geometry, &geometry.vessels));
        if stale {
            let shapes = build_vessels(painter, geometry);
            self.vessels = Some(Cached {
                geometry: geometry.vessels.clone(),
                shapes: super::super::live_geometry::mesh_shapes(painter, shapes),
            });
        }
        self.vessels.as_ref().map_or(&[], |cached| &cached.shapes)
    }
    pub fn satellites(&mut self, painter: &egui::Painter, geometry: &LiveGeometry) -> &[Shape] {
        let stale = self
            .satellites
            .as_ref()
            .is_none_or(|old| !Arc::ptr_eq(&old.geometry, &geometry.satellites));
        if stale {
            let shapes = build_satellites(painter, geometry);
            self.satellites = Some(Cached {
                geometry: geometry.satellites.clone(),
                shapes: super::super::live_geometry::mesh_shapes(painter, shapes),
            });
        }
        self.satellites
            .as_ref()
            .map_or(&[], |cached| &cached.shapes)
    }
}
fn label(painter: &egui::Painter, at: Pos2, text: &str, scale: f32, color: Color32) -> Shape {
    let galley = painter.layout_no_wrap(
        text.to_owned(),
        crate::app::fonts::map_font(painter.ctx(), LABEL_FONT_POINTS * scale),
        color,
    );
    let position = Align2::LEFT_CENTER
        .anchor_size(
            at + Vec2::new(LABEL_OFFSET_POINTS * scale, 0.0),
            galley.size(),
        )
        .min;
    Shape::galley(position, galley, color)
}
fn build_vessels(painter: &egui::Painter, geometry: &LiveGeometry) -> Vec<Shape> {
    let Some(vessels) = &geometry.input.vessels else {
        return Vec::new();
    };
    let scale = geometry.input.view.map_scale;
    let mut shapes = Vec::with_capacity(geometry.vessels.len() + VESSEL_LABEL_LIMIT);
    for (index, projected) in geometry.vessels.iter().enumerate() {
        let vessel = &vessels[projected.source_index];
        let class = VesselClass::from_code(vessel.ship_type);
        let size = size_of(vessel.length_m);
        // The projection gives the bow's direction and the usual half length.
        let bow = projected.icon[0] - projected.position;
        let mut mesh = egui::Mesh::default();
        add_symbol_mesh(
            &mut mesh,
            (projected.position, bow.normalized()),
            bow.length() * VESSEL_SYMBOL_LENGTH / 12.0 * size,
            class.symbol(),
            (class.colour(), edge(class.colour())),
            projected.opacity,
        );
        shapes.push(Shape::mesh(mesh));
        if geometry.input.view.altitude_km < VESSEL_LABEL_ALTITUDE_KM && index < VESSEL_LABEL_LIMIT
        {
            let text = if vessel.name.is_empty() {
                &vessel.mmsi
            } else {
                &vessel.name
            };
            shapes.push(label(
                painter,
                projected.position,
                text,
                scale,
                Color32::from_rgb(120, 245, 245),
            ));
        }
    }
    shapes
}
pub(in crate::app) fn vessel_tooltip(lang: Lang, ship: &Vessel, units: DistanceUnits) -> String {
    let name = if ship.name.is_empty() {
        lang.text("vessels-unnamed")
    } else {
        &ship.name
    };
    let destination = ship.destination.as_deref().unwrap_or("—");
    let dimensions = match (ship.length_m, ship.beam_m) {
        (Some(length), Some(beam)) => {
            // "200 × 32 m": the unit once, after both.
            let beam = units.length(beam, 0);
            let (number, unit) = beam.split_once(' ').unwrap_or((&beam, ""));
            let length = units.length(length, 0);
            let length = length.split_once(' ').map_or(length.as_str(), |(n, _)| n);
            format!("{length} × {number} {unit}")
        }
        (Some(length), None) => units.length(length, 0),
        (None, Some(beam)) => units.length(beam, 0),
        (None, None) => "—".to_owned(),
    };
    let draught = ship
        .draught_m
        .map_or_else(|| "—".to_owned(), |draught| units.length(draught, 1));
    lang.format(
        "vessels-hover-tooltip",
        &[
            ("name", name.into()),
            ("mmsi", ship.mmsi.as_str().into()),
            (
                "ship_type",
                VesselClass::from_code(ship.ship_type).selector().into(),
            ),
            ("destination", destination.into()),
            ("dimensions", dimensions.into()),
            ("draught", draught.into()),
            ("latitude", format!("{:.3}", ship.lat).into()),
            ("longitude", format!("{:.3}", ship.lon).into()),
            (
                "course",
                globecraft_core::compass::heading_text(ship.course, lang).into(),
            ),
            (
                "speed",
                ship.speed_knots
                    .map_or_else(|| "?".to_owned(), |knots| units.speed(knots * KMH_PER_KNOT))
                    .into(),
            ),
            (
                "minutes",
                format!(
                    "{:.0}",
                    ((globecraft_core::math::now_unix() - ship.observed_unix).max(0.0) / 60.0)
                        .round()
                )
                .into(),
            ),
        ],
    )
}

/// A satellite's name, group, orbit and height: `altitude_km` where it is now, or
/// its orbit's mean height when that is not known.
pub(super) fn satellite_tooltip(
    lang: Lang,
    satellite: &Satellite,
    altitude_km: Option<f64>,
    together: &[&str],
    units: DistanceUnits,
) -> String {
    let period = satellite
        .orbit
        .period_minutes()
        .map_or_else(|| "—".to_owned(), |minutes| format!("{minutes:.1} min"));
    let altitude = altitude_km
        .or_else(|| satellite.orbit.altitude_km())
        .map_or_else(|| "—".to_owned(), |km| units.altitude(km));
    let inclination = format!("{:.1}°", satellite.orbit.inclination_deg);
    let text = lang.format(
        "satellites-hover-tooltip",
        &[
            ("name", satellite.name.as_str().into()),
            ("norad", satellite.norad.as_str().into()),
            ("group", lang.text(satellite.group.label_key()).into()),
            ("period", period.into()),
            ("altitude", altitude.into()),
            ("inclination", inclination.into()),
            (
                "model",
                if satellite.sgp4.is_some() {
                    "sgp4"
                } else {
                    "simple"
                }
                .into(),
            ),
        ],
    );
    if together.is_empty() {
        return text;
    }
    format!("{text}\n{}", together_with(lang, together))
}

/// The craft flying with a satellite: a line break every few names, so a station with
/// many visitors does not make one long line (user 2026-11-19).
const TOGETHER_LINE_CHARS: usize = 36;

pub(in crate::app) fn together_with(lang: Lang, names: &[&str]) -> String {
    let mut wrapped = String::new();
    let mut line = 0;
    for (i, name) in names.iter().enumerate() {
        if i > 0 {
            if line + name.len() > TOGETHER_LINE_CHARS {
                wrapped.push_str(",\n");
                line = 0;
            } else {
                wrapped.push_str(", ");
                line += 2;
            }
        }
        wrapped.push_str(name);
        line += name.len();
    }
    lang.format("satellites-together", &[("names", wrapped.into())])
}

fn build_satellites(painter: &egui::Painter, geometry: &LiveGeometry) -> Vec<Shape> {
    let Some(satellites) = &geometry.input.satellites else {
        return Vec::new();
    };
    let scale = geometry.input.view.map_scale;
    let size = SATELLITE_ICON_POINTS * scale;
    let mut shapes = Vec::with_capacity(3 * geometry.satellites.len() + SATELLITE_LABEL_LIMIT);
    // The lines down to the ground first, under every symbol.
    for projected in geometry.satellites.iter() {
        let Some(ground) = projected.ground else {
            continue;
        };
        if projected.altitude_km > LEASH_MAX_ALTITUDE_KM {
            continue;
        }
        if (ground - projected.position).length() < LEASH_MIN_POINTS * scale {
            continue;
        }
        // Drawn whenever the ground below is in view, the satellite in it or not.
        let clip = geometry
            .input
            .view
            .rect
            .expand(globecraft_render::overlays::SEGMENT_CLIP_MARGIN_POINTS);
        let ends = [ground, projected.position].map(|p| glam::DVec2::new(p.x.into(), p.y.into()));
        if let Some(segment) = globecraft_render::overlays::clip_segment(ends, clip) {
            let colour = satellite_colour(satellites[projected.source_index].group);
            shapes.push(Shape::line_segment(
                segment,
                Stroke::new(scale, colour.gamma_multiply(LEASH_ALPHA)),
            ));
        }
    }
    let in_view = geometry
        .satellites
        .iter()
        .filter(|projected| projected.in_view);
    for (index, projected) in in_view.enumerate() {
        let satellite = &satellites[projected.source_index];
        shapes.extend(lit_satellite_symbol(
            satellite.group,
            projected.position,
            size,
            scale,
            projected.sunlit,
        ));
        if geometry.input.view.altitude_km < SATELLITE_LABEL_ALTITUDE_KM
            && index < SATELLITE_LABEL_LIMIT
        {
            // Docked craft are drawn as the station: "+2" says how many.
            let name = if projected.together.is_empty() {
                satellite.name.clone()
            } else {
                format!("{} +{}", satellite.name, projected.together.len())
            };
            let alpha = if projected.sunlit {
                1.0
            } else {
                SHADOWED_SATELLITE_ALPHA
            };
            shapes.push(label(
                painter,
                projected.position,
                &name,
                scale,
                satellite_colour(satellite.group).gamma_multiply(alpha),
            ));
        }
    }
    shapes
}

#[cfg(test)]
mod tests {
    use super::*;
    use globecraft_core::camera::Cam;
    use globecraft_core::orbit::OrbitalElements;
    use globecraft_render::live_layers::{LiveInput, LivePreparer, LiveView};

    /// Every kind of ship has a symbol, its polygons convex and inside the box.
    #[test]
    fn ship_symbols_are_convex() {
        for class in VesselClass::ALL {
            for polygon in &class.symbol().polygons {
                assert!(polygon.len() >= 3, "{class:?}");
                assert!(
                    polygon
                        .iter()
                        .all(|p| (0.0..=24.0).contains(&p.x) && (0.0..=24.0).contains(&p.y))
                );
                let turns: Vec<f32> = (0..polygon.len())
                    .map(|i| {
                        let [a, b, c] = [0, 1, 2].map(|k| polygon[(i + k) % polygon.len()]);
                        (b - a).x * (c - b).y - (b - a).y * (c - b).x
                    })
                    .filter(|turn| turn.abs() > 1e-4)
                    .collect();
                assert!(
                    turns.iter().all(|t| *t > 0.0) || turns.iter().all(|t| *t < 0.0),
                    "{class:?}"
                );
            }
        }
    }

    fn ship() -> Vessel {
        Vessel {
            mmsi: "123456789".into(),
            name: "Ship".into(),
            lat: 0.0,
            lon: 0.0,
            course: 45.0,
            speed_knots: None,
            ship_type: Some(70),
            destination: Some("RIO".into()),
            eta: None,
            draught_m: Some(8.4),
            length_m: Some(200.0),
            beam_m: Some(32.0),
            observed_unix: 1_700_000_000.0,
        }
    }

    #[test]
    fn vessel_tooltip_surfaces_type_destination_and_dimensions() {
        let text = vessel_tooltip(Lang::En, &ship(), DistanceUnits::Metric);
        assert!(text.contains("Cargo ship"), "{text}");
        assert!(text.contains("Destination: RIO"), "{text}");
        assert!(text.contains("200 × 32 m"), "{text}");
        assert!(text.contains("Draught: 8.4 m"), "{text}");
        // In feet and miles an hour with the imperial units.
        let text = vessel_tooltip(Lang::En, &ship(), DistanceUnits::Imperial);
        assert!(text.contains("656 × 105 ft"), "{text}");
        assert!(text.contains("Draught: 27.6 ft"), "{text}");
        assert!(text.contains("MMSI 123456789"), "{text}");
        let unnamed = Vessel {
            name: String::new(),
            destination: None,
            eta: None,
            length_m: None,
            beam_m: None,
            draught_m: None,
            ship_type: None,
            ..ship()
        };
        let metric = DistanceUnits::Metric;
        assert!(vessel_tooltip(Lang::En, &unnamed, metric).contains("Unidentified vessel"));
        assert!(vessel_tooltip(Lang::PtBr, &unnamed, metric).contains("Navio não identificado"));
        assert!(vessel_tooltip(Lang::En, &unnamed, metric).contains("Vessel type not reported"));
    }

    #[test]
    fn satellite_tooltip_reports_period_altitude_and_inclination() {
        let satellite = Satellite {
            name: "ISS".into(),
            norad: "25544".into(),
            orbit: OrbitalElements {
                inclination_deg: 51.6,
                raan_deg: 0.0,
                eccentricity: 0.001,
                argument_perigee_deg: 0.0,
                mean_anomaly_deg: 0.0,
                mean_motion_rev_per_day: 15.0,
                epoch_unix_secs: 1_700_000_000.0,
            },
            group: SatelliteGroup::Station,
            sgp4: None,
        };
        let text = satellite_tooltip(Lang::En, &satellite, None, &[], DistanceUnits::Metric);
        assert!(text.contains("Period 96.0 min"), "{text}");
        assert!(text.contains("Altitude 574 km"), "{text}");
        let text = satellite_tooltip(Lang::En, &satellite, None, &[], DistanceUnits::Imperial);
        assert!(text.contains("Altitude 357 mi"), "{text}");
        assert!(text.contains("Inclination 51.6°"), "{text}");
    }

    #[test]
    fn vessel_label_order_limits_and_cached_meshes_survive_unchanged_frames() {
        let ctx = egui::Context::default();
        let ship = Vessel {
            mmsi: "123456789".into(),
            name: "Ship".into(),
            lat: 0.0,
            lon: 0.0,
            course: 45.0,
            speed_knots: None,
            ship_type: None,
            destination: None,
            eta: None,
            draught_m: None,
            length_m: None,
            beam_m: None,
            observed_unix: 1_700_000_000.0,
        };
        let input = LiveInput {
            view: LiveView {
                basis: Cam {
                    lat: 0.0,
                    lon: 0.0,
                    heading: 0.0,
                    alt: 10.0,
                    tilt: 0.0,
                    look_up: 0.0,
                }
                .basis(1.0),
                rect: egui::Rect::from_min_size(Pos2::ZERO, Vec2::splat(300.0)),
                altitude_km: 10.0,
                map_scale: 1.0,
                pixels_per_point: 1.0,
                traffic_width_px: 16,
                traffic_height_px: 16,
                ground: None,
            },
            roads: None,
            buildings: None,
            models: None,
            point_cloud: None,
            trees: None,
            sun: None,
            imagery: None,
            vessels: Some(vec![ship; 100].into()),
            satellites: None,
            traffic: None,
            transport: None,
            transport_layers: Default::default(),
            poi: None,
            poi_layers: Default::default(),
            poi_shown: None,
            depth: None,
            unix_secs: 1_700_000_000.0,
            scene_offset_secs: 0.0,
            now: std::time::Instant::now(),
            satellite_heights: true,
        };
        let geometry = LivePreparer::default().prepare(input);
        crate::app::test_ui::run(&ctx, egui::RawInput::default(), |ui| {
            let painter = ui.painter();
            let raw = build_vessels(painter, &geometry);
            assert_eq!(raw.len(), 100 + VESSEL_LABEL_LIMIT);
            assert!(matches!(&raw[0], Shape::Mesh(_)));
            assert!(matches!(&raw[1], Shape::Text(_)));
            assert!(matches!(&raw[2], Shape::Mesh(_)));
            let mut cache = WorldShapes::default();
            let first = cache.vessels(painter, &geometry)[0].clone();
            let repeated = &cache.vessels(painter, &geometry)[0];
            assert!(
                matches!((&first,repeated),(Shape::Mesh(a),Shape::Mesh(b)) if Arc::ptr_eq(a,b))
            );
        });
    }
}

#[cfg(test)]
mod together_tests {
    use super::*;

    #[test]
    fn many_craft_together_wrap_onto_lines() {
        let names = [
            "SOYUZ-MS 28",
            "PROGRESS-MS 31",
            "PROGRESS-MS 32",
            "CREW DRAGON 11",
        ];
        let text = together_with(Lang::En, &names);
        assert!(text.lines().count() >= 2, "{text}");
        assert!(
            text.lines().all(|line| line.chars().count() <= 60),
            "{text}"
        );
        assert_eq!(together_with(Lang::En, &["SOYUZ"]).lines().count(), 1);
    }
}
