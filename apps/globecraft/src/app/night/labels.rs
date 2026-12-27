//! The names in the night sky, where there is room for them, and the mark on what is
//! picked.
use super::draw::SHADE;
use super::facts::{long_arcmin, radius_arcmin, way};
use super::names::{BODIES, InSky, MOON, object_rank};
use super::reckon::{LAND_STEPS, Reckoner};
use super::sky_painter::{CRAFT, NAME, OBJECT, PICKED, Scene, SkyPainter, WANDERER, named_to};
use eframe::egui::{Color32, Pos2, Shape, Stroke, Vec2, vec2};
use glam::DVec3;
use globecraft_data::deep_sky::OBJECTS;
use globecraft_data::night_sky::{CONSTELLATIONS, STARS};
use globecraft_render::night_sky::Direction;
use globecraft_render::sky_view::{angles, vector};

const FIGURE_NAME: Color32 = Color32::from_rgba_premultiplied(0x76, 0x8B, 0x9B, 0xC0);
const QUIET: Color32 = Color32::from_rgb(0xA9, 0xB6, 0xC2);

impl Scene<'_> {
    /// The names, the more important ones first: those that find no room are left out.
    pub(super) fn names(&self, on: &mut SkyPainter, reckoner: &Reckoner) {
        let painter = self.painter;
        let sky = self.sky;
        let turned = self.then;
        let land = &reckoner.land;
        // Over the land, by the direction the place on the screen shows.
        let clear = |at: Pos2| {
            if self.sky.of.through_ground {
                return true;
            }
            let (bearing, up) = angles(self.view.direction(at));
            let step = (bearing * LAND_STEPS as f64 / 360.0) as usize % LAND_STEPS;
            up > f64::from(land.get(step).copied().unwrap_or_default())
        };
        // The directions along the horizon.
        for eighth in 0..8_u8 {
            let at = Direction {
                bearing: f32::from(eighth) * 45.0,
                up: -2.5,
            };
            if let Some(at) = self.view.see(vector(at), 20.0) {
                let style = if eighth % 2 == 0 {
                    (18.0, NAME)
                } else {
                    (14.0, QUIET)
                };
                let way = way(self.lang, f32::from(eighth) * 45.0);
                on.write(painter, &way, at, style, true);
            }
        }
        for one in &sky.bodies {
            if one.index > MOON && one.body.over_faintest <= 0.0 {
                continue;
            }
            let Some(at) = turned.see(one.at, 0.0).filter(|at| clear(*at)) else {
                continue;
            };
            let real = (radius_arcmin(&one.body) / 60.0 * self.view.points_per_degree()) as f32;
            let rings = if one.index == 6 { real * 2.27 } else { real };
            let key = format!("night-body-{}", BODIES[one.index].0);
            let name = self.lang.text(&key);
            let colour = if self.is_picked(&InSky::Body(one.index)) {
                PICKED
            } else {
                NAME
            };
            // Beside the disc, however large it is; larger than there is room beside,
            // under it.
            if real > 70.0 {
                on.write(
                    painter,
                    name,
                    at + vec2(0.0, real + 20.0),
                    (15.0, colour),
                    true,
                );
            } else {
                let aside = if one.index <= MOON {
                    (rings + 8.0).max(20.0)
                } else {
                    (rings + 6.0).max(9.0)
                };
                on.write(painter, name, at + vec2(aside, 0.0), (15.0, colour), false);
            }
        }
        for (index, at, radius) in on.moons.clone() {
            let picked = self.is_picked(&InSky::Moon(index));
            let (below, colour) = if picked {
                (20.0, PICKED)
            } else {
                (12.0, QUIET)
            };
            let key = format!("night-moon-name-{index}");
            let at = at + vec2(0.0, radius + below);
            on.write(painter, self.lang.text(&key), at, (12.5, colour), true);
        }
        for one in &reckoner.craft {
            // A train has its name at its middle.
            if one.picked_as() != one.norad {
                continue;
            }
            let picked = self.is_picked(&InSky::Craft(one.norad.clone()));
            // The stations always, others looked at closer.
            if !picked
                && !(one.shows() && (one.is_station || one.train.is_some() || self.larger > 1.6))
            {
                continue;
            }
            let at = self.view.see(vector(one.seen.at), 0.0);
            if let Some(at) = at.filter(|at| one.seen.at.up > 0.0 && clear(*at)) {
                let colour = if picked { PICKED } else { CRAFT };
                on.write(
                    painter,
                    if one.train.is_some() {
                        "Starlink"
                    } else {
                        &one.name
                    },
                    at + vec2(if picked { 14.0 } else { 9.0 }, 0.0),
                    (14.0, colour),
                    false,
                );
            }
        }
        for one in &sky.wanderers {
            let picked = self.is_picked(&InSky::Small(one.designation.clone()));
            // An asteroid only where it is one of the brighter dots; a comet always.
            if !picked && !(self.figures && (one.over > 0.0 && one.comet || one.over > 0.8)) {
                continue;
            }
            if let Some(at) = turned.see(one.at, 0.0).filter(|at| clear(*at)) {
                let style = (13.0, if picked { PICKED } else { WANDERER });
                on.write(painter, &one.name, at + vec2(9.0, 0.0), style, false);
            }
        }
        let per_arcmin = (self.view.points_per_degree() / 60.0) as f32;
        let named = named_to(self.larger);
        // The best known first: M42 before the cluster beside it.
        let mut known: Vec<_> = (sky.objects.iter())
            .map(|seen| (object_rank(&OBJECTS[seen.index]), seen))
            .filter(|(rank, seen)| {
                self.is_picked(&InSky::Object(seen.index)) || self.figures && *rank <= named
            })
            .collect();
        known.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (_, seen) in known {
            let one = &OBJECTS[seen.index];
            let picked = self.is_picked(&InSky::Object(seen.index));
            let Some(at) = turned.see(seen.at, 0.0).filter(|at| clear(*at)) else {
                continue;
            };
            let half = (long_arcmin(one).0 / 2.0 * per_arcmin).max(5.5);
            let style = (13.0, if picked { PICKED } else { OBJECT });
            // Beside a small one, under a large one.
            if half < 14.0 {
                on.write(
                    painter,
                    one.name(self.lang),
                    at + vec2(half + 5.0, 0.0),
                    style,
                    false,
                );
            } else {
                let below = vec2(0.0, half.min(150.0) + 13.0);
                on.write(painter, one.name(self.lang), at + below, style, true);
            }
        }
        // Looked at closer, the names of fainter ones.
        let faintest_named = 1.7 + 2.2 * self.larger.max(1.0).ln();
        let limit = (sky.faintest + sky.of.gain) as f32;
        for one in &sky.stars {
            let Some(index) = one.index.filter(|index| !STARS[*index].name.is_empty()) else {
                continue;
            };
            let picked = self.is_picked(&InSky::Star(index));
            // The brighter the star, the more it stands over the faintest.
            if !picked && (one.over < 0.5 || limit - one.over > faintest_named) {
                continue;
            }
            if let Some(at) = turned.see(one.at, 0.0).filter(|at| clear(*at)) {
                let style = (13.0, if picked { PICKED } else { QUIET });
                let name = STARS[index].name_in(self.lang);
                on.write(painter, name, at + vec2(8.0, 0.0), style, false);
            }
        }
        if !self.figures {
            return;
        }
        for (index, at) in sky.names.iter().enumerate() {
            let one = &CONSTELLATIONS[index];
            let what = InSky::Figure(index);
            let picked = self.is_picked(&what);
            if !picked && one.rank > if self.larger > 1.6 { 3 } else { 2 } {
                continue;
            }
            if let Some(at) = turned.see(*at, 0.0).filter(|at| clear(*at)) {
                let style = (14.0, if picked { PICKED } else { FIGURE_NAME });
                if let Some(place) = on.write(painter, one.name(self.lang), at, style, true) {
                    on.note(what, place.center(), 4.0);
                }
            }
        }
    }

    /// A ring about what is picked, or the way to it.
    pub(super) fn mark(&self, on: &SkyPainter, stands: DVec3) {
        let Some(picked) = self.picked else {
            return;
        };
        if stands.z < 0.0 {
            return;
        }
        let at = match picked {
            InSky::Moon(moon) => (on.moons.iter())
                .find(|(index, ..)| index == moon)
                .map(|(_, at, _)| *at),
            _ => self.view.see(stands, 0.0),
        };
        let inside = self.rect.shrink(24.0);
        let place = self.view.see(stands, 0.0);
        if !place.is_some_and(|at| inside.contains(at)) {
            return self.arrow(place.map_or_else(
                || self.view.towards(stands),
                |at| (at - self.rect.center()).normalized(),
            ));
        }
        let per_arcmin = (self.view.points_per_degree() / 60.0) as f32;
        let wide: f32 = match picked {
            InSky::Figure(_) => return,
            InSky::Object(object) => {
                let half = long_arcmin(&OBJECTS[*object]).0 / 2.0 * per_arcmin;
                // Once it is large its outline tells enough.
                if half > 11.0 {
                    return;
                }
                10.0
            }
            InSky::Body(index) => {
                let real = self
                    .sky
                    .body(*index)
                    .map_or(0.0, |one| radius_arcmin(&one.body) as f32 * per_arcmin);
                // A disc this large needs no ring.
                if real > 20.0 {
                    return;
                }
                let least: f32 = if *index <= MOON { 17.0 } else { 10.0 };
                least.max(real + 5.0)
            }
            InSky::Moon(_) => 9.0,
            InSky::Star(_) | InSky::Craft(_) | InSky::Small(_) => 10.0,
        };
        if let Some(at) = at {
            self.painter
                .circle_stroke(at, wide, Stroke::new(1.6, PICKED));
        }
    }

    /// The way to what stands beside the view.
    fn arrow(&self, way: Vec2) {
        let out = self.rect.size().min_elem() / 2.0 - 44.0;
        let at = self.rect.center() + way * out;
        self.painter.circle_filled(at, 21.0, SHADE);
        let aside = vec2(-way.y, way.x);
        let points = [
            at + way * 14.0,
            at - way * 8.0 + aside * 11.0,
            at - way * 3.0,
            at - way * 8.0 - aside * 11.0,
        ];
        // The head is not convex: two halves.
        for half in [[0, 1, 2], [0, 2, 3]] {
            let half = half.map(|n| points[n]).to_vec();
            let shape = Shape::convex_polygon(half, PICKED, Stroke::NONE);
            self.painter.add(shape);
        }
    }
}
