//! What lies over another world: the names of its places with the flags of what landed
//! there, the ring round what is picked, Saturn's rings; and small worlds themselves, in
//! their true shapes (the desktop's `worlds/names.rs` and `space/painter.rs`).
use super::{AMBER, EDGE_POINTS, Hand, Hit, INK, Painter, WHITE};
use crate::mesh::{Rgba, faded};
use emath::{Pos2, Rect, Vec2, pos2, vec2};
use glam::DVec3;
use globecraft_core::EARTH_RADIUS_KM;
use globecraft_core::body::Body;
use globecraft_core::math::{destination, ll_to_v3};
use globecraft_core::rings;
use globecraft_data::shapes;
use globecraft_data::world_names::{self, Kind, Place};
use globecraft_render::shape_view;

/// What is shown instead of the Earth.
pub(crate) enum Seen {
    Globe {
        body: Body,
        names: bool,
        landings: bool,
        /// The place picked, by its index in `world_names::places`.
        picked: Option<usize>,
        /// Where the Sun is, on its own axes; none: all of it is light.
        sun: Option<DVec3>,
        pin: Option<(f64, f64)>,
    },
    Shape {
        name: &'static str,
        sun: Option<DVec3>,
    },
}

const MOST_NAMES: usize = 45;
/// A place is named from this wide on the screen, and no more when it is this many times
/// as large as the view, points.
const NAMED_FROM: f32 = 26.0;
const LETTERED_FROM: f32 = 46.0;
const NAMED_TO_VIEWS: f32 = 1.6;
/// Where there are more landing sites than this, those without people are shown only from
/// this low, km over a globe of the Earth's size.
const MANY: usize = 12;
const LANDINGS_BELOW_KM: f64 = 7_000.0;
/// About how wide a letter of a name is and how high the name, points, to keep them apart.
const LETTER_POINTS: f32 = 6.4;
const NAME_HIGH_POINTS: f32 = 16.0;
const FLAG_POINTS: f32 = 14.0;
const FLAG_REACH: f32 = 11.0;
const RING_POINTS: usize = 72;
/// How much of its brightness a small world's night side keeps.
const SHAPE_NIGHT: f32 = 0.035;
/// Without the Sun's light it comes from the eye, from a little above and beside it.
const LAMP: (f64, f64) = (0.35, 0.45);
/// Pieces of Saturn's rings across are drawn in so many strips, each in its mean colour.
const STRIPS: usize = 3;
const STRIP_SAMPLES: usize = 5;
/// A piece of them half behind the globe is halved so many times both ways.
const CUTS_AT_THE_LIMB: u8 = 4;

impl Painter<'_> {
    pub(super) fn world(&mut self, seen: &Seen) {
        match seen {
            Seen::Globe {
                body,
                names,
                landings,
                picked,
                sun,
                pin,
            } => {
                if *body == Body::Saturn {
                    self.rings(*sun);
                }
                if let Some(place) = picked.and_then(|at| world_names::places(*body).get(at)) {
                    self.ring(place, body.scale());
                }
                if let Some((lat, lon)) = *pin {
                    self.pin(lat, lon);
                }
                self.places_there(*body, (*names, *landings), *picked);
            }
            Seen::Shape { name, sun } => self.shape(name, *sun),
        }
    }

    /// How wide `across_km` of a place is on the screen, points; none behind the globe.
    fn wide_there(&self, place: &Place, across_km: f32, scale: f64) -> Option<f32> {
        let at = ll_to_v3(place.lat, place.lon);
        let to = self.on.basis.c - at;
        if to.dot(at) <= 0.0 {
            return None;
        }
        let across = f64::from(across_km) / scale / EARTH_RADIUS_KM;
        let view = 2.0 * self.on.basis.half_tan() * to.length();
        Some((across / view * f64::from(self.on.view.height())) as f32)
    }

    fn places_there(&mut self, body: Body, (names, landings): (bool, bool), picked: Option<usize>) {
        let places = world_names::places(body);
        // On the Moon seen whole the landings without people would hide the seas.
        let landed = places.iter().filter(|place| place.kind.is_landing());
        let near = landed.count() <= MANY || self.alt_km < LANDINGS_BELOW_KM;
        let view = self.on.view;
        let mut taken: Vec<Rect> = Vec::new();
        let order =
            (picked.into_iter()).chain((0..places.len()).filter(|index| Some(*index) != picked));
        for index in order {
            if taken.len() >= MOST_NAMES {
                break;
            }
            let place = &places[index];
            let is_picked = Some(index) == picked;
            let Some(wide) = self.wide_there(place, place.counts_km, body.scale()) else {
                continue;
            };
            let landed = place.kind.is_landing();
            let from = if place.kind == Kind::LetteredCrater {
                LETTERED_FROM
            } else {
                NAMED_FROM
            };
            let fits = if landed {
                landings && (near || place.kind == Kind::Landing { crewed: true })
            } else {
                names && (from..view.height() * NAMED_TO_VIEWS).contains(&wide)
            };
            if !fits && !is_picked {
                continue;
            }
            let Some(at) = self.on.seen(self.on.on_ground(place.lat, place.lon)) else {
                continue;
            };
            let long = LETTER_POINTS * place.name.chars().count() as f32;
            let size = vec2(long, NAME_HIGH_POINTS);
            let room = if landed {
                let beside = at + vec2(FLAG_REACH + long / 2.0, -FLAG_POINTS / 2.0);
                Rect::from_center_size(beside, size).union(Rect::from_center_size(at, Vec2::ZERO))
            } else {
                Rect::from_center_size(at, size)
            };
            if taken.iter().any(|other| other.intersects(room)) {
                continue;
            }
            taken.push(room);
            self.out.hits.push((room.center(), Hit::There(index)));
            if landed {
                self.out.hits.push((at, Hit::There(index)));
                self.flag(at, if is_picked { AMBER } else { WHITE });
            }
            let (at, hand) = match (landed, is_picked) {
                (true, false) => (at - vec2(0.0, FLAG_POINTS / 2.0), Hand::Beside(FLAG_REACH)),
                (true, true) => (at - vec2(0.0, FLAG_POINTS / 2.0), Hand::Picked(FLAG_REACH)),
                (false, picked) => {
                    let plain = matches!(place.kind, Kind::Sea | Kind::Plain | Kind::Lake);
                    let larger = (wide / 300.0).clamp(0.0, 1.0);
                    (
                        at,
                        Hand::There {
                            plain,
                            larger,
                            picked,
                        },
                    )
                }
            };
            self.name(at, place.name, hand);
        }
    }

    /// A flag on its pole, its foot at `at`.
    fn flag(&mut self, at: Pos2, colour: Rgba) {
        let top = at - vec2(0.0, FLAG_POINTS);
        let cloth = |out: f32| {
            [
                top + vec2(-out * 0.3, -out),
                top + vec2(FLAG_POINTS * 0.72 + out * 1.6, FLAG_POINTS * 0.27),
                top + vec2(-out * 0.3, FLAG_POINTS * 0.54 + out),
            ]
        };
        let view = self.on.view;
        let mesh = &mut self.out.mesh;
        mesh.line(&[at, top], view, 1.5 + 2.0 * EDGE_POINTS, INK, false);
        mesh.fill(&cloth(1.3), INK);
        mesh.line(&[at, top], view, 1.5, colour, false);
        mesh.fill(&cloth(0.0), colour);
    }

    /// The ring round a place, on the ground.
    fn ring(&mut self, place: &Place, scale: f64) {
        let radius_km = f64::from(place.across_km) / 2.0 / scale;
        if radius_km <= 0.0 {
            return;
        }
        let points: Vec<(f64, f64)> = (0..=RING_POINTS)
            .map(|index| {
                let bearing = index as f64 * 360.0 / RING_POINTS as f64;
                destination(place.lat, place.lon, bearing, radius_km)
            })
            .collect();
        let runs = super::Projector::runs(&points, |(lat, lon)| self.on.on_ground(lat, lon));
        self.line(&runs, 3.4, faded(INK, 0.7), false);
        self.line(&runs, 1.6, AMBER, false);
    }

    /// Saturn's rings round its globe, without what the globe hides.
    fn rings(&mut self, sun: Option<DVec3>) {
        let basis = self.on.basis;
        let up = basis.c.normalize().z;
        // Without the Sun's light they are as bright from either side.
        let lit_from = sun.map_or(up, |sun| sun.z);
        let eye = basis.c.y.atan2(basis.c.x);
        let sun = sun.map(|sun| (sun.y.atan2(sun.x), sun.z.asin()));
        let colour = |from_km: f64, to_km: f64| -> Rgba {
            let mut sum = [0.0; 4];
            for sample in 0..STRIP_SAMPLES {
                let share = (sample as f64 + 0.5) / STRIP_SAMPLES as f64;
                let (rgb, stops) = rings::look(from_km + (to_km - from_km) * share, up, lit_from);
                for (sum, value) in sum.iter_mut().zip(rgb.into_iter().chain([stops * 255.0])) {
                    *sum += value / STRIP_SAMPLES as f64;
                }
            }
            // The host's colours are not multiplied with their alpha.
            let whole = (sum[3] / 255.0).max(1e-3);
            let channel = |at: usize| (sum[at] / whole).clamp(0.0, 255.0) as u8;
            [channel(0), channel(1), channel(2), sum[3] as u8]
        };
        let mut strips: std::collections::HashMap<(u64, usize), Rgba> = Default::default();
        for piece in rings::pieces(eye, sun).iter().flatten() {
            for strip in 0..STRIPS {
                let share = |at: usize| at as f64 / STRIPS as f64;
                let km = |share: f64| piece[0].km + (piece[3].km - piece[0].km) * share;
                let (from, to) = (share(strip), share(strip + 1));
                let look = *strips
                    .entry((km(from).to_bits(), strip))
                    .or_insert_with(|| colour(km(from), km(to)));
                self.ring_part(piece, look, ((0.0, 1.0), (from, to)), CUTS_AT_THE_LIMB);
            }
        }
    }

    /// The part of a piece of the rings between two shares along and two across it; cut
    /// smaller where the globe hides some of its corners.
    fn ring_part(
        &mut self,
        piece: &[rings::Spot; 4],
        look: Rgba,
        (along, across): ((f64, f64), (f64, f64)),
        cuts: u8,
    ) {
        let between = |a: f64, b: f64, share: f64| a + (b - a) * share;
        let corner = |u: f64, v: f64| {
            let mix = |of: fn(&rings::Spot) -> f64| {
                let [a, b, c, d] = piece.each_ref().map(of);
                between(between(a, b, u), between(d, c, u), v)
            };
            let (km, angle) = (mix(|spot| spot.km), mix(|spot| spot.angle));
            let light = mix(|spot| f64::from(spot.light)) as f32;
            let out = DVec3::new(angle.cos(), angle.sin(), 0.0);
            let place = out * km / Body::Saturn.radius_km();
            let at = self.on.basis.project_above(place, self.on.view)?;
            let [r, g, b, stops] = look;
            let dim = |channel: u8| (f32::from(channel) * light) as u8;
            Some((at, [dim(r), dim(g), dim(b), stops]))
        };
        let corners = [
            corner(along.0, across.0),
            corner(along.1, across.0),
            corner(along.1, across.1),
            corner(along.0, across.1),
        ];
        if let [Some(a), Some(b), Some(c), Some(d)] = corners {
            self.out.mesh.shaded(&[a, b, c, d], &[[0, 1, 2], [0, 2, 3]]);
        } else if cuts > 0 && corners.iter().any(Option::is_some) {
            let halves = |(from, to): (f64, f64)| {
                let middle = (from + to) / 2.0;
                [(from, middle), (middle, to)]
            };
            for along in halves(along) {
                for across in halves(across) {
                    self.ring_part(piece, look, (along, across), cuts - 1);
                }
            }
        }
    }

    /// A small world in its true shape, inside a ball of the Earth's size.
    fn shape(&mut self, name: &str, sun: Option<DVec3>) {
        let Some(shape) = shapes::of(name) else {
            return;
        };
        let (basis, view) = (self.on.basis, self.on.view);
        let eye = basis.c;
        let lit_from = sun.unwrap_or_else(|| {
            let ahead = eye.normalize();
            let right = DVec3::Z.cross(ahead).normalize_or_zero();
            let above = ahead.cross(right);
            (ahead + above * LAMP.0 - right * LAMP.1).normalize()
        });
        let tone = shape_view::tone(name).unwrap_or([190, 186, 178]);
        let mut behind = false;
        let corners: Vec<(Pos2, Rgba)> = shape
            .points
            .iter()
            .map(|point| {
                let seen = basis.view_share_homogeneous(point.at.as_dvec3());
                behind |= seen.z <= 0.0;
                let depth = seen.z.max(1e-6);
                let at = pos2(
                    view.left() + (seen.x / depth) as f32 * view.width(),
                    view.top() + (seen.y / depth) as f32 * view.height(),
                );
                let light = shape_view::light(point, lit_from.as_vec3(), SHAPE_NIGHT);
                let [r, g, b] = tone.map(|tone| (f32::from(tone) * light).min(255.0) as u8);
                (at, [r, g, b, 255])
            })
            .collect();
        if !behind {
            let facing = shape_view::facing(shape, eye.as_vec3());
            self.out.mesh.shaded(&corners, &facing);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rings_are_denser_in_the_middle_than_in_the_gap() {
        // The B ring and the Cassini Division.
        assert!(rings::look(105_000.0, 0.4, 0.4).1 > 0.8);
        assert!(rings::look(119_000.0, 0.4, 0.4).1 < 0.5);
    }
}
