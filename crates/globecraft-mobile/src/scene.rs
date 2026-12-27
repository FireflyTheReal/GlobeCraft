//! Everything over the globe: borders, lines, dots, the symbols of aircraft, ships and
//! satellites, and the names of all of them. The host's thread gathers it a few times a
//! second (`Globe::gather`, in places on the Earth); the render worker then draws it for
//! each frame's own camera, so a frame and what lies over it reach the host as one.
use crate::flights::{AirPath, At};
use crate::layers::{Mark, Path};
use crate::mesh::{Mesh, Rgba, faded, grown};
use emath::{Pos2, Rect, Vec2, pos2, vec2};
use globecraft_core::{
    camera::Basis,
    language::Lang,
    math::{haversine_km, now_unix},
};
use globecraft_data::{
    aircraft::{Aircraft, AircraftClass},
    satellites::{Satellite, SatelliteGroup},
    tiles::TileCache,
    vessels::{Vessel, class::VesselClass, voyage::sailed_on},
};
use globecraft_render::{
    aircraft::reckoned,
    overlays::{BorderKind, Ground, GroundHeights, OverlayGeometry, OverlayGround},
    symbols,
};
use std::sync::Arc;

pub(crate) mod world;

pub(crate) const KM_PER_FOOT: f64 = crate::flights::KM_PER_FOOT;
/// Farther out than this the relief moves nothing by a point.
pub(crate) const RELIEF_MATTERS_BELOW_KM: f64 = 2_000.0;
/// The relief moves nothing by more than this, points.
const RELIEF_REACH_POINTS: f32 = 400.0;
/// A step ahead that gives a craft its direction on screen.
const PROBE_KM: f64 = 2.0;
/// Symbols shrink from their full size at the first height to this share at the
/// second: from far up they would cover the map.
const SHRINK_KM: (f64, f64) = (400.0, 4_000.0);
const SMALLEST_SYMBOL: f32 = 0.55;
/// Ships and aircraft are named below these heights, so many at most.
const SHIP_NAMES_BELOW_KM: f64 = 40.0;
const PLANE_NAMES_BELOW_KM: f64 = 150.0;
const SATELLITE_NAMES_BELOW_KM: f64 = 900.0;
const MAX_CRAFT_NAMES: usize = 40;
/// The others' strength while one is picked.
const OTHERS_OPACITY: f32 = 0.55;
/// The line from a satellite down to the ground below it (the desktop's limits).
const LEASH_MIN_POINTS: f32 = 6.0;
const LEASH_MAX_KM: f64 = 2_000.0;
const LEASH_ALPHA: f32 = 0.3;
/// The dark edge round a symbol, points.
const EDGE_POINTS: f32 = 1.0;
const PICKED_SATELLITE_SCALE: f32 = 1.8;
/// A finger picks within this many points.
const REACH_POINTS: f32 = 24.0;

const COUNTRY: (f32, Rgba) = (1.4, [255, 255, 255, 220]);
const STATE: (f32, Rgba) = (1.0, [255, 236, 180, 150]);
const CITY: (f32, Rgba) = (0.8, [255, 255, 255, 110]);
const DISPUTED: (f32, Rgba) = (1.2, [255, 170, 120, 200]);
const ZONE: (f32, Rgba) = (1.0, [255, 200, 120, 200]);
const AMBER: Rgba = [255, 190, 60, 255];
const INK: Rgba = [18, 33, 43, 255];
const SHADE: Rgba = [0, 0, 0, 160];
const WHITE: Rgba = [255, 255, 255, 255];
const BLUE: [u8; 3] = [66, 133, 244];
const PLACE: Rgba = [251, 188, 4, 255];

/// Time zones: whole-hour names stand in a row this far over the view's bottom...
const HOURS_INSET_POINTS: f32 = 190.0;
/// ...or this share of its height above the globe's rim, north of Antarctica's sectors.
const HOURS_ABOVE_RIM: f32 = 0.1;
const HOURS_MAX_LAT_DEG: f64 = 58.0;

/// The ship or aircraft picked.
pub(crate) struct Picked<C> {
    pub(crate) id: String,
    pub(crate) name: String,
    pub(crate) at: At,
    pub(crate) class: C,
    pub(crate) length_m: Option<f64>,
}

/// The lines where the standard time changes, and the names of the odd ones.
pub(crate) struct ZoneLines {
    lines: Vec<ZoneLine>,
    labels: Vec<(f64, f64, Box<str>)>,
}

/// A line, a place in its middle and how far from that it reaches (radians).
struct ZoneLine {
    points: Vec<(f64, f64)>,
    middle: (f64, f64),
    reach: f64,
}

/// The angle at the Earth's middle between two places.
fn angle(a: (f64, f64), b: (f64, f64)) -> f64 {
    haversine_km(a, b) / globecraft_core::EARTH_RADIUS_KM
}

impl ZoneLines {
    /// The published zones' lines, with a point at least every degree: they keep only
    /// their corners, and a long straight one would cut through the globe.
    pub(crate) fn of(zones: &globecraft_data::timezones::TimeZones) -> Self {
        let lines = zones
            .lines
            .iter()
            .filter(|line| line.len() > 1)
            .map(|line| {
                let points = densified(line);
                let middle = points[points.len() / 2];
                let reach = points
                    .iter()
                    .map(|at| angle(middle, *at))
                    .fold(0.0, f64::max);
                ZoneLine {
                    points,
                    middle,
                    reach,
                }
            })
            .collect();
        Self {
            lines,
            labels: zones.labels.clone(),
        }
    }
}

fn densified(line: &[(f64, f64)]) -> Vec<(f64, f64)> {
    let mut points = Vec::with_capacity(line.len());
    for pair in line.windows(2) {
        let ((lat_a, lon_a), (lat_b, lon_b)) = (pair[0], pair[1]);
        let longest = (lat_b - lat_a).abs().max((lon_b - lon_a).abs());
        let steps = longest.ceil().max(1.0);
        for i in 0..steps as usize {
            let share = i as f64 / steps;
            points.push((
                lat_a + (lat_b - lat_a) * share,
                lon_a + (lon_b - lon_a) * share,
            ));
        }
    }
    points.extend(line.last().copied());
    points
}

/// A place to mark by its name.
pub(crate) struct Named {
    pub(crate) name: String,
    pub(crate) about: String,
    pub(crate) lat: f64,
    pub(crate) lon: f64,
    /// Which of the user's own places it is.
    pub(crate) mine: Option<usize>,
}

/// What is on the globe, by its place on the Earth.
#[derive(Default)]
pub(crate) struct Scene {
    /// The view in points, and pixels a point.
    pub(crate) view: Option<Rect>,
    pub(crate) scale: f32,
    pub(crate) lang: Option<Lang>,
    /// The time shown, seconds from now.
    pub(crate) offset_secs: f64,
    /// The raised relief's exaggeration.
    pub(crate) relief: Option<f32>,
    /// Aircraft and satellites on the ground below them, not at their height.
    pub(crate) flat: bool,
    pub(crate) marks: Vec<Mark>,
    pub(crate) paths: Vec<Path>,
    pub(crate) air: Vec<AirPath>,
    pub(crate) zones: Option<Arc<ZoneLines>>,
    pub(crate) planes: Option<(Arc<[Aircraft]>, Vec<u32>)>,
    pub(crate) picked_plane: Option<Picked<AircraftClass>>,
    pub(crate) ships: Option<(Arc<[Vessel]>, Vec<u32>)>,
    pub(crate) picked_ship: Option<Picked<VesselClass>>,
    pub(crate) satellites: Option<Arc<[Satellite]>>,
    pub(crate) picked_satellite: Option<String>,
    /// The space station's own layer.
    pub(crate) station: Option<Satellite>,
    /// The user: latitude, longitude and the accuracy in metres.
    pub(crate) me: Option<(f64, f64, f64)>,
    pub(crate) pin: Option<(f64, f64)>,
    pub(crate) places: Vec<Named>,
    pub(crate) ruler: Vec<(f64, f64)>,
    pub(crate) profile_mark: Option<(f64, f64)>,
    /// Another world instead of the Earth: then nothing else is drawn.
    pub(crate) world: Option<world::Seen>,
}

/// What stands at a point of the frame, by its index in the scene's list.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Hit {
    Plane(usize),
    PickedPlane,
    Ship(usize),
    PickedShip,
    Satellite(usize),
    Station,
    Mark(usize),
    Place(usize),
    /// A place of another world.
    There(usize),
    /// A globe, an asteroid or a comet of the solar system.
    Thing(usize),
    Pin,
    Me,
}

/// How a name is written; the host has the typefaces.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Hand {
    /// Beside a dot, `r` points from its middle.
    Beside(f32),
    /// The same for what is picked.
    Picked(f32),
    /// Centred on its place.
    Centred,
    /// A place of another world, over its middle: seas and plains slanted, `larger` from 0
    /// to 1 with its size on the screen.
    There {
        plain: bool,
        larger: f32,
        picked: bool,
    },
}

pub struct Name {
    pub x: f32,
    pub y: f32,
    pub text: String,
    pub hand: Hand,
}

/// The scene drawn for one frame.
#[derive(Default)]
pub(crate) struct Drawn {
    pub(crate) mesh: Mesh,
    pub(crate) names: Vec<Name>,
    /// Boxes no name may cover.
    pub(crate) taken: Vec<Rect>,
    pub(crate) hits: Vec<(Pos2, Hit)>,
    pub(crate) scene: Arc<Scene>,
}

impl Drawn {
    /// What is nearest to (`x`, `y`) within a finger's reach.
    pub(crate) fn at(&self, x: f32, y: f32) -> Option<Hit> {
        let far = |at: Pos2| (at - pos2(x, y)).length();
        self.hits
            .iter()
            .filter(|(at, hit)| far(*at) <= REACH_POINTS && !matches!(hit, Hit::Pin | Hit::Me))
            .min_by(|a, b| far(a.0).total_cmp(&far(b.0)))
            .map(|(_, hit)| *hit)
    }
}

fn opaque([r, g, b]: [u8; 3]) -> Rgba {
    [r, g, b, 255]
}

/// Puts places on a frame.
struct Projector<'a> {
    basis: &'a Basis,
    view: Rect,
    ground: Option<GroundHeights<'a>>,
    flat: bool,
}

impl Projector<'_> {
    /// Where a place is on the ground (on the relief), also off the view.
    fn on_ground(&self, lat: f64, lon: f64) -> Option<Pos2> {
        let sea = self.basis.surface_position(lat, lon);
        let at = self.basis.project(sea, self.view);
        let Some(ground) = &self.ground else {
            return at;
        };
        // Far off the view the relief is not asked: it could not bring it in.
        if at.is_some_and(|at| !self.view.expand(RELIEF_REACH_POINTS).contains(at)) {
            return at;
        }
        let up = globecraft_core::math::ll_to_v3(lat, lon) * ground.height(lat, lon);
        self.basis.project(sea + up, self.view)
    }

    /// Where a craft `km` over the sea is; hidden only behind the Earth.
    fn craft(&self, lat: f64, lon: f64, km: f64) -> Option<Pos2> {
        if self.flat || km <= 0.0 {
            return self.on_ground(lat, lon);
        }
        self.basis
            .project_above(self.basis.raised_position(lat, lon, km), self.view)
    }

    fn seen(&self, at: Option<Pos2>) -> Option<Pos2> {
        at.filter(|at| self.view.contains(*at))
    }

    /// Which way on screen a craft at `at` heads (a unit vector).
    fn forward(&self, at: Pos2, (lat, lon, km): (f64, f64, f64), heading_deg: f64) -> Vec2 {
        let (lat, lon) = self
            .basis
            .model
            .destination((lat, lon), heading_deg, PROBE_KM);
        let ahead = if km < 0.0 {
            // A ship: the sea is flat enough beside it.
            self.basis
                .project(self.basis.surface_position(lat, lon), self.view)
        } else {
            self.craft(lat, lon, km)
        };
        ahead
            .map(|ahead| (ahead - at).normalized())
            .filter(|forward| forward.length_sq() > 0.5)
            .unwrap_or(vec2(0.0, -1.0))
    }

    /// A line's visible parts; `place` puts one of its points on the frame.
    fn runs<P: Copy>(points: &[P], place: impl Fn(P) -> Option<Pos2>) -> Vec<Vec<Pos2>> {
        let mut runs: Vec<Vec<Pos2>> = vec![Vec::with_capacity(points.len())];
        for &point in points {
            match place(point) {
                Some(at) => runs.last_mut().expect("never empty").push(at),
                None if runs.last().is_some_and(|run| !run.is_empty()) => runs.push(Vec::new()),
                None => {}
            }
        }
        runs.retain(|run| run.len() > 1);
        runs
    }
}

/// Draws `scene` for the camera `basis` at `alt_km`, over the borders of the same frame.
pub(crate) fn draw(
    scene: &Arc<Scene>,
    basis: &Basis,
    alt_km: f64,
    cache: &TileCache,
    borders: Option<&OverlayGeometry>,
) -> Drawn {
    let Some(view) = scene.view else {
        return Drawn::default();
    };
    let relief = scene.relief.filter(|_| alt_km < RELIEF_MATTERS_BELOW_KM);
    let ground = relief.map(|exaggeration| OverlayGround {
        exaggeration,
        generation: cache.elevation_generation(),
    });
    let mut painter = Painter {
        on: Projector {
            basis,
            view,
            ground: GroundHeights::new(Some(cache), ground, alt_km),
            flat: scene.flat,
        },
        scene,
        alt_km,
        shrink: shrink(alt_km),
        unix: now_unix() + scene.offset_secs,
        out: Drawn {
            mesh: Mesh::new(scene.scale),
            scene: scene.clone(),
            ..Drawn::default()
        },
    };
    if let Some(world) = &scene.world {
        painter.world(world);
        return painter.out;
    }
    painter.zones();
    if let Some(borders) = borders {
        painter.borders(borders);
    }
    painter.lines();
    painter.marks();
    painter.ships();
    painter.planes();
    painter.satellites();
    painter.places();
    painter.out
}

/// The symbols' size for a camera at `alt_km`.
fn shrink(alt_km: f64) -> f32 {
    let (near, far) = SHRINK_KM;
    let share = ((alt_km.max(near) / near).ln() / (far / near).ln()).min(1.0) as f32;
    1.0 - (1.0 - SMALLEST_SYMBOL) * share
}

struct Painter<'a> {
    on: Projector<'a>,
    scene: &'a Scene,
    alt_km: f64,
    shrink: f32,
    /// The time shown.
    unix: f64,
    out: Drawn,
}

impl Painter<'_> {
    fn line(&mut self, runs: &[Vec<Pos2>], width: f32, colour: Rgba, dashed: bool) {
        for run in runs {
            self.out.mesh.line(run, self.on.view, width, colour, dashed);
        }
    }

    fn name(&mut self, at: Pos2, text: &str, hand: Hand) {
        if !text.is_empty() {
            self.out.names.push(Name {
                x: at.x,
                y: at.y,
                text: text.to_owned(),
                hand,
            });
        }
    }

    fn borders(&mut self, geometry: &OverlayGeometry) {
        // The segments of one border follow each other: joined into lines.
        let mut run: Vec<Pos2> = Vec::new();
        let mut look = COUNTRY;
        for (kind, [a, b]) in &geometry.borders {
            let next = match kind {
                BorderKind::Country => COUNTRY,
                BorderKind::StateBig | BorderKind::State => STATE,
                BorderKind::City => CITY,
                BorderKind::Disputed => DISPUTED,
            };
            if next != look || run.last() != Some(a) {
                self.line(&[std::mem::take(&mut run)], look.0, look.1, false);
                run.push(*a);
            }
            look = next;
            run.push(*b);
        }
        self.line(&[run], look.0, look.1, false);
    }

    fn zones(&mut self) {
        let Some(zones) = &self.scene.zones else {
            return;
        };
        // Beyond the horizon (and somewhat more, for a tilted view) nothing is asked.
        let radius = globecraft_core::EARTH_RADIUS_KM;
        let seen = (radius / (radius + self.alt_km)).acos() * 1.5 + 0.03;
        let here = self.on.basis.geographic_center();
        for line in &zones.lines {
            if angle(here, line.middle) > seen + line.reach {
                continue;
            }
            let runs = Projector::runs(&line.points, |(lat, lon)| self.on.on_ground(lat, lon));
            self.line(&runs, ZONE.0, ZONE.1, true);
        }
        let hours = self.hours_latitude().into_iter().flat_map(|lat| {
            (-11..=12).map(move |hour: i32| {
                let text = match hour {
                    0 => "0".to_owned(),
                    12 => "±12".to_owned(),
                    1.. => format!("+{hour}"),
                    _ => format!("\u{2212}{}", -hour),
                };
                (lat, f64::from(hour) * 15.0, text)
            })
        });
        let odd = zones
            .labels
            .iter()
            .map(|(lat, lon, text)| (*lat, *lon, text.to_string()));
        for (lat, lon, text) in odd.chain(hours) {
            if let Some(at) = self.on.seen(self.on.on_ground(lat, lon)) {
                self.name(at, &text, Hand::Centred);
            }
        }
    }

    /// Where the row of whole hours runs: low on the globe, over the controls.
    fn hours_latitude(&self) -> Option<f64> {
        let view = self.on.view;
        let mut at = pos2(view.center().x, view.bottom() - HOURS_INSET_POINTS);
        while at.y > view.top() {
            if let Some((lat, _)) = self.on.basis.pick(view, at) {
                let higher = pos2(at.x, at.y - HOURS_ABOVE_RIM * view.height());
                let lat = self.on.basis.pick(view, higher).map_or(lat, |(lat, _)| lat);
                return Some(lat.clamp(-HOURS_MAX_LAT_DEG, HOURS_MAX_LAT_DEG));
            }
            at.y -= 10.0;
        }
        None
    }

    fn lines(&mut self) {
        for path in &self.scene.paths {
            let runs = Projector::runs(&path.points, |(lat, lon)| self.on.on_ground(lat, lon));
            self.line(&runs, path.width, opaque(path.colour), path.dashed);
        }
        for path in &self.scene.air {
            let runs = Projector::runs(&path.points, |(lat, lon, km)| self.on.craft(lat, lon, km));
            self.line(&runs, path.width, opaque(path.colour), path.dashed);
        }
    }

    fn dot(&mut self, at: Pos2, radius: f32, colour: Rgba) {
        self.out.mesh.disc(at, radius + 1.0, SHADE);
        self.out.mesh.disc(at, radius, colour);
    }

    fn marks(&mut self) {
        for (index, mark) in self.scene.marks.iter().enumerate() {
            let Some(at) = self.on.seen(self.on.on_ground(mark.lat, mark.lon)) else {
                continue;
            };
            if mark.size > 0.0 {
                self.dot(at, mark.size, opaque(mark.colour));
            }
            if let Some(label) = &mark.label {
                let hand = if mark.size > 0.0 {
                    Hand::Beside(mark.size)
                } else {
                    Hand::Centred
                };
                self.name(at, label, hand);
            }
            self.out.hits.push((at, Hit::Mark(index)));
        }
    }

    /// A symbol with its dark edge, its top towards `forward`; `unit` points to each of
    /// its box's units.
    fn symbol(
        &mut self,
        symbol: &symbols::Symbol,
        (at, forward): (Pos2, Vec2),
        unit: f32,
        (fill, edge): (Rgba, Rgba),
    ) {
        let right = vec2(-forward.y, forward.x);
        let unit = unit * symbol.scale;
        for (grow, colour) in [(EDGE_POINTS, edge), (0.0, fill)] {
            for polygon in &symbol.polygons {
                let outline: Vec<Pos2> = polygon
                    .iter()
                    .map(|p| {
                        at + right * ((p.x - symbols::CENTER) * unit)
                            + forward * ((symbols::CENTER - p.y) * unit)
                    })
                    .collect();
                self.out.mesh.fill(&grown(&outline, grow), colour);
            }
        }
    }

    fn plane(&mut self, class: AircraftClass, place: (Pos2, Vec2), size: f32, opacity: f32) {
        let picked = size > 1.0;
        let (fill, edge) = if picked {
            (symbols::SELECTED_FILL, symbols::SELECTED_OUTLINE)
        } else {
            (symbols::AIRCRAFT_FILL, symbols::AIRCRAFT_OUTLINE)
        };
        let upright = class == AircraftClass::Balloon;
        let forward = if upright { vec2(0.0, -1.0) } else { place.1 };
        self.symbol(
            symbols::aircraft(class),
            (place.0, forward),
            symbols::AIRCRAFT_UNIT_POINTS * size,
            (faded(opaque(fill), opacity), faded(opaque(edge), opacity)),
        );
    }

    fn planes(&mut self) {
        let scene = self.scene;
        let picked = scene.picked_plane.as_ref();
        if let Some((planes, chosen)) = &scene.planes {
            let others = if picked.is_some() {
                OTHERS_OPACITY
            } else {
                1.0
            };
            let now = self.unix - scene.offset_secs;
            let mut named = 0;
            for &index in chosen {
                let plane = &planes[index as usize];
                if picked.is_some_and(|picked| *picked.id == *plane.hex) {
                    continue;
                }
                let is = reckoned(self.on.basis.model, plane, now);
                let km = plane.altitude_feet.unwrap_or(0.0).max(0.0) * KM_PER_FOOT;
                let Some(at) = self.on.seen(self.on.craft(is.lat, is.lon, km)) else {
                    continue;
                };
                let forward = self.on.forward(at, (is.lat, is.lon, km), is.heading_deg);
                self.plane(
                    plane.class,
                    (at, forward),
                    self.shrink.min(1.0),
                    is.opacity * others,
                );
                self.out.hits.push((at, Hit::Plane(index as usize)));
                if self.alt_km < PLANE_NAMES_BELOW_KM && named < MAX_CRAFT_NAMES {
                    named += 1;
                    self.name(at, plane.callsign.trim(), Hand::Beside(9.0 * self.shrink));
                }
            }
        }
        if let Some(plane) = picked {
            let is = &plane.at;
            let Some(at) = self.on.seen(self.on.craft(is.lat, is.lon, is.height_km)) else {
                return;
            };
            let forward = self
                .on
                .forward(at, (is.lat, is.lon, is.height_km), is.heading_deg);
            self.plane(plane.class, (at, forward), symbols::SELECTED_SCALE, 1.0);
            self.name(at, &plane.name, Hand::Picked(13.0));
            self.out.hits.push((at, Hit::PickedPlane));
        }
    }

    fn ship(&mut self, class: VesselClass, place: (Pos2, Vec2), size: f32, colours: (Rgba, Rgba)) {
        let unit = symbols::SHIP_HALF_POINTS / symbols::CENTER * size;
        self.symbol(symbols::ship(class), place, unit, colours);
    }

    fn ships(&mut self) {
        let scene = self.scene;
        let picked = scene.picked_ship.as_ref();
        if let Some((ships, chosen)) = &scene.ships {
            // Ships have only the present: fainter at another time and beside a picked one.
            let others = if picked.is_some() || scene.offset_secs != 0.0 {
                OTHERS_OPACITY
            } else {
                1.0
            };
            let now = self.unix - scene.offset_secs;
            let mut named = 0;
            for &index in chosen {
                let ship = &ships[index as usize];
                if picked.is_some_and(|picked| picked.id == ship.mmsi) {
                    continue;
                }
                let (lat, lon) = sailed_on(ship, now);
                let Some(at) = self.on.seen(self.on.on_ground(lat, lon)) else {
                    continue;
                };
                let class = VesselClass::from_code(ship.ship_type);
                let colour = class.rgb();
                let forward = self.on.forward(at, (lat, lon, -1.0), ship.course);
                self.ship(
                    class,
                    (at, forward),
                    self.shrink * symbols::ship_size(ship.length_m),
                    (
                        faded(opaque(colour), others),
                        faded(opaque(symbols::edge(colour)), others),
                    ),
                );
                self.out.hits.push((at, Hit::Ship(index as usize)));
                if self.alt_km < SHIP_NAMES_BELOW_KM && named < MAX_CRAFT_NAMES {
                    named += 1;
                    self.name(at, &ship.name, Hand::Beside(9.0));
                }
            }
        }
        if let Some(ship) = picked {
            let is = &ship.at;
            let Some(at) = self.on.seen(self.on.on_ground(is.lat, is.lon)) else {
                return;
            };
            let forward = self.on.forward(at, (is.lat, is.lon, -1.0), is.heading_deg);
            self.ship(
                ship.class,
                (at, forward),
                symbols::SELECTED_SCALE * symbols::ship_size(ship.length_m),
                (
                    opaque(symbols::SELECTED_FILL),
                    opaque(symbols::SELECTED_OUTLINE),
                ),
            );
            self.name(at, &ship.name, Hand::Picked(13.0));
            self.out.hits.push((at, Hit::PickedShip));
        }
    }

    /// A satellite's symbol where it is, and the line down to the ground below it.
    fn satellite(&mut self, sat: &Satellite, size: f32, named: bool) -> Option<Pos2> {
        let is = sat.position(self.unix)?;
        let (lat, lon) = (is.lat, is.lon);
        let at = self.on.craft(lat, lon, is.altitude_km)?;
        let colour = symbols::satellite_rgb(sat.group);
        if !self.on.flat
            && is.altitude_km < LEASH_MAX_KM
            && let Some(ground) = self.on.on_ground(lat, lon)
            && (ground - at).length() > LEASH_MIN_POINTS
        {
            let faint = faded(opaque(colour), LEASH_ALPHA);
            self.line(&[vec![at, ground]], 1.0, faint, false);
        }
        let at = self.on.seen(Some(at))?;
        let dark = globecraft_core::math::in_earths_shadow(lat, lon, is.altitude_km, self.unix);
        let fill = faded(
            opaque(colour),
            if dark { symbols::SHADOWED_ALPHA } else { 1.0 },
        );
        let edge = faded(opaque(symbols::edge(colour)), f32::from(fill[3]) / 255.0);
        let size = symbols::SATELLITE_POINTS * size;
        for (grow, colour) in [(EDGE_POINTS, edge), (0.0, fill)] {
            for outline in symbols::satellite(sat.group) {
                let points: Vec<Pos2> = outline.iter().map(|p| at + *p * size).collect();
                self.out.mesh.fill(&grown(&points, grow), colour);
            }
        }
        if named {
            self.name(at, &sat.name, Hand::Beside(size + 2.0));
        }
        Some(at)
    }

    fn satellites(&mut self) {
        let scene = self.scene;
        for (index, sat) in scene
            .satellites
            .iter()
            .flat_map(|sats| sats.iter().enumerate())
        {
            if scene.picked_satellite.as_deref() == Some(sat.norad.as_str()) {
                continue;
            }
            let named = self.alt_km < SATELLITE_NAMES_BELOW_KM
                || (sat.group == SatelliteGroup::Station && self.alt_km < LEASH_MAX_KM);
            if let Some(at) = self.satellite(sat, 1.0, named) {
                self.out.hits.push((at, Hit::Satellite(index)));
            }
        }
        if let Some(station) = &scene.station
            && let Some(at) = self.satellite(station, 1.4, false)
        {
            self.name(at, "ISS", Hand::Beside(10.0));
            self.out.hits.push((at, Hit::Station));
        }
        let picked = scene.satellites.as_deref().and_then(|sats| {
            let picked = scene.picked_satellite.as_deref()?;
            sats.iter().position(|sat| sat.norad == picked)
        });
        if let (Some(index), Some(sats)) = (picked, &scene.satellites)
            && let Some(at) = self.satellite(&sats[index], PICKED_SATELLITE_SCALE, false)
        {
            self.name(at, &sats[index].name, Hand::Picked(12.0));
            self.out.hits.push((at, Hit::Satellite(index)));
        }
    }

    fn places(&mut self) {
        let scene = self.scene;
        for &(lat, lon) in &scene.ruler {
            if let Some(at) = self.on.seen(self.on.on_ground(lat, lon)) {
                self.dot(at, 4.0, WHITE);
            }
        }
        if let Some((lat, lon)) = scene.profile_mark
            && let Some(at) = self.on.seen(self.on.on_ground(lat, lon))
        {
            self.dot(at, 7.0, AMBER);
        }
        for (index, place) in scene.places.iter().enumerate() {
            if let Some(at) = self.on.seen(self.on.on_ground(place.lat, place.lon)) {
                self.dot(at, 4.5, PLACE);
                self.name(at, &place.name, Hand::Picked(5.0));
                self.out.hits.push((at, Hit::Place(index)));
            }
        }
        if let Some((lat, lon, metres)) = scene.me
            && let Some(at) = self.on.seen(self.on.on_ground(lat, lon))
        {
            let points_per_km = f64::from(self.on.view.height()) / (self.alt_km.max(0.01) * 1.15);
            let radius = (metres / 1_000.0 * points_per_km) as f32;
            let [r, g, b] = BLUE;
            if radius > 8.0 {
                self.out.mesh.disc(at, radius.min(2_000.0), [r, g, b, 50]);
            }
            self.out.mesh.disc(at, 9.0, WHITE);
            self.out.mesh.disc(at, 6.5, opaque(BLUE));
            self.out.hits.push((at, Hit::Me));
        }
        if let Some((lat, lon)) = scene.pin {
            self.pin(lat, lon);
        }
    }

    fn pin(&mut self, lat: f64, lon: f64) {
        if let Some(at) = self.on.seen(self.on.on_ground(lat, lon)) {
            for (grow, colour) in [(1.0, INK), (0.0, AMBER)] {
                self.out.mesh.fill(&pin(at, grow), colour);
            }
            self.out.mesh.disc(at - vec2(0.0, 25.0), 5.0, INK);
            self.out.taken.push(Rect::from_two_pos(
                at - vec2(14.0, 39.0),
                at + vec2(14.0, 0.0),
            ));
            self.out.hits.push((at, Hit::Pin));
        }
    }
}

/// A pin's outline, its tip at `at`, `grow` points larger all round.
fn pin(at: Pos2, grow: f32) -> Vec<Pos2> {
    const HEAD_POINTS: f32 = 14.0;
    const HEAD_ABOVE: f32 = 25.0;
    let head = at - vec2(0.0, HEAD_ABOVE);
    // Round the head from one shoulder to the other; the sides run straight to the tip.
    let shoulder = (HEAD_POINTS / HEAD_ABOVE).asin();
    std::iter::once(at + vec2(0.0, grow * 1.6))
        .chain((0..=24).map(|i| {
            let angle = std::f32::consts::PI - shoulder
                + i as f32 / 24.0 * (std::f32::consts::PI + 2.0 * shoulder);
            head + Vec2::angled(angle) * (HEAD_POINTS + grow)
        }))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use globecraft_core::camera::Cam;

    fn plane(hex: &str, lat: f64, feet: f64) -> Aircraft {
        Aircraft {
            hex: hex.into(),
            callsign: "DLH400".into(),
            latitude: lat,
            longitude: 8.0,
            heading_deg: 90.0,
            speed_knots: Some(0.0),
            altitude_feet: Some(feet),
            vertical_rate_fpm: None,
            turn_rate_deg_s: None,
            observed_unix: now_unix(),
            details: None,
            class: AircraftClass::Heavy,
        }
    }

    fn drawn(scene: Scene) -> Drawn {
        let globe = crate::tests::globe();
        let cam = Cam {
            lat: 46.6,
            lon: 8.0,
            heading: 0.0,
            alt: 30.0,
            tilt: 70.0,
            look_up: 0.0,
        };
        let scene = Arc::new(Scene {
            view: Some(Rect::from_min_size(Pos2::ZERO, vec2(400.0, 800.0))),
            scale: 2.0,
            ..scene
        });
        draw(&scene, &cam.basis(0.5), cam.alt, &globe.cache, None)
    }

    fn place_of(drawn: &Drawn, hit: Hit) -> Pos2 {
        let found = drawn.hits.iter().find(|(_, is)| *is == hit);
        found.unwrap_or_else(|| panic!("{hit:?} is not drawn")).0
    }

    #[test]
    fn aircraft_stand_at_their_height_or_on_the_ground_below() {
        let scene = |flat: bool, feet: f64| Scene {
            flat,
            planes: Some(([plane("abc123", 46.9, feet)].into(), vec![0])),
            ..Scene::default()
        };
        let ground = place_of(&drawn(scene(false, 0.0)), Hit::Plane(0));
        let high = drawn(scene(false, 36_000.0));
        let up = place_of(&high, Hit::Plane(0));
        assert!(up.y < ground.y - 20.0, "{up:?} above {ground:?}");
        let flat = place_of(&drawn(scene(true, 36_000.0)), Hit::Plane(0));
        assert!((flat - ground).length() < 0.01);
        // Its symbol and its name are there, and a finger on it picks it.
        assert!(!high.mesh.parts.is_empty());
        assert_eq!(high.names[0].text, "DLH400");
        assert_eq!(high.at(up.x + 5.0, up.y), Some(Hit::Plane(0)));
        assert_eq!(high.at(up.x + 60.0, up.y), None);
    }

    #[test]
    fn the_picked_aircraft_is_drawn_once() {
        let scene = Scene {
            planes: Some(([plane("abc123", 46.9, 0.0)].into(), vec![0])),
            picked_plane: Some(Picked {
                id: "abc123".into(),
                name: "DLH400".into(),
                at: At {
                    lat: 46.9,
                    lon: 8.0,
                    height_km: 0.0,
                    heading_deg: 0.0,
                },
                class: AircraftClass::Heavy,
                length_m: None,
            }),
            ..Scene::default()
        };
        let hits: Vec<Hit> = drawn(scene).hits.iter().map(|(_, hit)| *hit).collect();
        assert_eq!(hits, [Hit::PickedPlane]);
    }

    #[test]
    fn symbols_shrink_from_far_up() {
        assert_eq!(shrink(10.0), 1.0);
        assert_eq!(shrink(400.0), 1.0);
        assert!((shrink(20_000.0) - SMALLEST_SYMBOL).abs() < 1e-6);
        assert!(shrink(1_000.0) < 1.0 && shrink(1_000.0) > SMALLEST_SYMBOL);
    }

    #[test]
    fn a_pin_points_down_to_its_place() {
        let outline = pin(pos2(100.0, 100.0), 0.0);
        let lowest = outline.iter().map(|p| p.y).fold(f32::MIN, f32::max);
        let highest = outline.iter().map(|p| p.y).fold(f32::MAX, f32::min);
        assert_eq!(lowest, 100.0);
        assert!((highest - 61.0).abs() < 0.2, "{highest}");
    }
}
