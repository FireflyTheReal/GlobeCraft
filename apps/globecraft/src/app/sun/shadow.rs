//! An eclipse on the globe: the path of the full shadow with the time along it, the
//! shadow itself where it falls at the time shown, or from where the Moon's is seen.
use super::App;
use crate::app::night::draw::SHADE;
use eframe::egui::epaint::Mesh;
use eframe::egui::{self, Align2, Color32, Pos2, Rect, Shape, Stroke, vec2};
use globecraft_core::camera::Basis;
use globecraft_core::eclipses::{Kind, Stand};
use globecraft_core::math::destination;

pub(super) const FULL: Color32 = Color32::from_rgb(255, 196, 84);
pub(super) const RING: Color32 = Color32::from_rgb(255, 140, 92);
pub(super) const MOON_UP: Color32 = Color32::from_rgb(176, 200, 255);
const CASING: Color32 = Color32::from_rgba_premultiplied(8, 10, 14, 190);
/// The half shadow reaches this far from the full one, km.
const REACH_KM: f64 = 4_300.0;
const RINGS: usize = 26;
const SPOKES: usize = 60;
/// The darkest the shade gets under the whole shadow.
const DARKEST: f64 = 0.86;
/// A time is written along the path when the last one is this far away, points.
const TIMES_APART: f32 = 74.0;

/// How much of the Sun is hidden round the shadow, for a moment.
#[derive(Default)]
pub(super) struct Shade {
    of: f64,
    /// Places and how dark each is, ring by ring from the middle.
    net: Vec<((f64, f64), f64)>,
}

impl Shade {
    /// Worked out anew when the shadow has moved by more than a point or so.
    fn update(&mut self, unix: f64) {
        const FOR_SECS: f64 = 8.0;
        if !self.net.is_empty() && (self.of - unix).abs() < FOR_SECS {
            return;
        }
        self.of = unix;
        self.net.clear();
        let Some(stand) = Stand::at(unix) else {
            return;
        };
        let middle = stand.nearest_ground();
        for ring in 0..=RINGS {
            // Closer together near the middle, where the light goes fast.
            let out = (ring as f64 / RINGS as f64).powf(1.6) * REACH_KM;
            for spoke in 0..SPOKES {
                let bearing = spoke as f64 * 360.0 / SPOKES as f64;
                let at = destination(middle.0, middle.1, bearing, out);
                let seen = stand.seen_from(at.0, at.1);
                // It does not get dark in proportion: half the Sun is still bright day.
                let dark = if seen.total {
                    1.0
                } else {
                    seen.hidden.powi(3) * 0.78
                };
                self.net
                    .push((at, if seen.sun_up > 0.0 { dark } else { 0.0 }));
            }
        }
    }
}

/// Runs of a line on the ground that are in front of the globe.
fn runs(basis: &Basis, rect: Rect, points: impl Iterator<Item = (f64, f64)>) -> Vec<Vec<Pos2>> {
    let on_screen: Vec<Option<Pos2>> = points
        .map(|(lat, lon)| basis.project(basis.surface_position(lat, lon), rect))
        .collect();
    (on_screen.split(Option::is_none))
        .map(|run| run.iter().copied().flatten().collect::<Vec<_>>())
        .filter(|run| run.len() > 1)
        .collect()
}

fn line(painter: &egui::Painter, runs: Vec<Vec<Pos2>>, width: f32, colour: Color32) {
    for run in runs {
        painter.add(Shape::line(run.clone(), Stroke::new(width + 2.0, CASING)));
        painter.add(Shape::line(run, Stroke::new(width, colour)));
    }
}

impl App {
    pub(in crate::app) fn paint_eclipse(
        &mut self,
        painter: &egui::Painter,
        basis: &Basis,
        rect: Rect,
    ) {
        let Some(shown) = &self.sun.shown else {
            return;
        };
        let unix = self.scene_unix();
        let eclipse = shown.eclipse;
        if eclipse.lunar {
            self.paint_moon_up(painter, basis, rect, unix);
            return;
        }
        let on = (eclipse.lasts.0..eclipse.lasts.1).contains(&unix);
        if on {
            let mut shade = std::mem::take(&mut self.sun.shade);
            shade.update(unix);
            painter.add(shade_mesh(&shade, basis, rect));
            self.sun.shade = shade;
        }
        let Some(path) = self
            .sun
            .shown
            .as_ref()
            .and_then(|shown| shown.path.as_ref())
        else {
            return;
        };
        let colour = if eclipse.kind == Kind::Annular {
            RING
        } else {
            FULL
        };
        for edge in &path.edges {
            let runs = runs(basis, rect, edge.iter().map(|(_, at)| *at));
            line(painter, runs, 1.3, colour.gamma_multiply(0.85));
        }
        let middle = path.middle.iter().map(|(_, at)| *at);
        line(painter, runs(basis, rect, middle), 2.0, colour);
        // The full shadow where it is now.
        if on && let Some(stand) = Stand::at(unix) {
            let mut spot = stand.umbra(48);
            spot.extend(spot.first().copied());
            line(
                painter,
                runs(basis, rect, spot.into_iter()),
                1.8,
                Color32::WHITE,
            );
        }
        self.write_times(painter, basis, rect, &path.middle);
    }

    /// The time along the path, at full tens of minutes.
    fn write_times(
        &self,
        painter: &egui::Painter,
        basis: &Basis,
        rect: Rect,
        middle: &[(f64, (f64, f64))],
    ) {
        let scale = self.settings.map_scale;
        let font = crate::app::fonts::map_font(painter.ctx(), 12.0 * scale);
        let mut last: Option<Pos2> = None;
        for pair in middle.windows(2) {
            let [(from, a), (to, b)] = pair else { continue };
            const EVERY_SECS: f64 = 600.0;
            let tick = (to / EVERY_SECS).floor() * EVERY_SECS;
            if tick < *from {
                continue;
            }
            let share = (tick - from) / (to - from).max(1e-9);
            let mix = |a: f64, b: f64| a + (b - a) * share;
            // Across the date line the middle is as good.
            let lon = if (a.1 - b.1).abs() > 180.0 {
                a.1
            } else {
                mix(a.1, b.1)
            };
            let place = basis.surface_position(mix(a.0, b.0), lon);
            let Some(at) = basis.project(place, rect).filter(|at| rect.contains(*at)) else {
                continue;
            };
            painter.circle_filled(at, 3.4, CASING);
            painter.circle_filled(at, 2.2, Color32::WHITE);
            if last.is_some_and(|last| last.distance(at) < TIMES_APART * scale) {
                continue;
            }
            last = Some(at);
            let zoned = crate::app::time::format_zoned(tick, self.time_zone_secs(tick));
            let words: String = zoned.chars().skip(11).take(5).collect();
            let galley = painter.layout_no_wrap(words.clone(), font.clone(), Color32::WHITE);
            let place = Align2::LEFT_BOTTOM.anchor_size(at + vec2(6.0, -4.0), galley.size());
            let shade = painter.layout_no_wrap(words, font.clone(), SHADE);
            for (x, y) in [(1.0, 1.0), (-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0)] {
                painter.galley(place.min + vec2(x, y), shade.clone(), SHADE);
            }
            painter.galley(place.min, galley, Color32::WHITE);
        }
    }

    /// Where the Moon is up at a time: within this line.
    fn paint_moon_up(&self, painter: &egui::Painter, basis: &Basis, rect: Rect, unix: f64) {
        const QUARTER_KM: f64 = std::f64::consts::FRAC_PI_2 * globecraft_core::EARTH_RADIUS_KM;
        let Some(stand) = Stand::at(unix) else {
            return;
        };
        let over = stand.moon.normalize();
        let (lat, lon) = (
            over.z.asin().to_degrees(),
            over.y.atan2(over.x).to_degrees(),
        );
        let edge = (0..=180).map(|step| destination(lat, lon, f64::from(step) * 2.0, QUARTER_KM));
        line(painter, runs(basis, rect, edge), 2.0, MOON_UP);
        if let Some(at) = basis.project(basis.surface_position(lat, lon), rect) {
            painter.circle_filled(at, 7.5, CASING);
            painter.circle_filled(at, 6.0, MOON_UP);
        }
    }
}

fn shade_mesh(shade: &Shade, basis: &Basis, rect: Rect) -> Shape {
    let mut mesh = Mesh::default();
    let corner = |ring: usize, spoke: usize| {
        let (at, dark) = shade.net[ring * SPOKES + spoke % SPOKES];
        let place = basis.project(basis.surface_position(at.0, at.1), rect)?;
        Some((
            place,
            Color32::from_black_alpha((dark * DARKEST * 255.0) as u8),
        ))
    };
    if shade.net.is_empty() {
        return Shape::Noop;
    }
    for ring in 0..RINGS {
        for spoke in 0..SPOKES {
            let corners = [
                corner(ring, spoke),
                corner(ring, spoke + 1),
                corner(ring + 1, spoke + 1),
                corner(ring + 1, spoke),
            ];
            let [Some(a), Some(b), Some(c), Some(d)] = corners else {
                continue;
            };
            let first = mesh.vertices.len() as u32;
            for (at, colour) in [a, b, c, d] {
                mesh.colored_vertex(at, colour);
            }
            mesh.add_triangle(first, first + 1, first + 2);
            mesh.add_triangle(first, first + 2, first + 3);
        }
    }
    Shape::mesh(mesh)
}
