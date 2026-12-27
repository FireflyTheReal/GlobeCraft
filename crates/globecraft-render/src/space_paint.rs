//! The globes of the solar system painted pixel by pixel, for hosts without textures (the
//! phone): lit by the Sun, with their maps, Saturn with its rings and their shadows.
use crate::space_view::{Globe, KM_PER_AU, SpaceView, ring_picture};
use emath::{Rect, pos2};
use glam::DVec3;
use globecraft_core::rings;
use image::RgbImage;
use rayon::prelude::*;

/// A map and its halves, down to a small one: a globe far away is drawn from a small map,
/// or it would glitter.
pub struct GlobeMap(Vec<RgbImage>);

impl GlobeMap {
    const LEAST_WIDTH: u32 = 64;

    pub fn new(map: RgbImage) -> Self {
        let mut sizes = vec![map];
        while let Some(last) = sizes.last()
            && last.width() / 2 >= Self::LEAST_WIDTH
        {
            let half = image::imageops::thumbnail(last, last.width() / 2, last.height() / 2);
            sizes.push(half);
        }
        Self(sizes)
    }

    /// The smallest that is still as fine as a globe half as wide as `pixels`.
    fn fitting(&self, pixels: f64) -> &RgbImage {
        let wanted = 0.9 * std::f64::consts::TAU * pixels;
        let fine = |map: &&RgbImage| f64::from(map.width()) >= wanted;
        self.0.iter().rev().find(fine).unwrap_or(&self.0[0])
    }
}

/// A globe to paint.
pub struct Painted<'a> {
    pub globe: Globe,
    pub map: Option<&'a GlobeMap>,
    /// Saturn's.
    pub has_rings: bool,
}

const RING_PIXELS: usize = 1_024;

/// A globe made ready: drawn out along its axis it is a ball.
struct Ready<'a> {
    globe: &'a Globe,
    map: Option<&'a RgbImage>,
    rings: Option<Vec<[u8; 4]>>,
    pole: DVec3,
    round: f64,
    /// From its middle to the eye, drawn out.
    eye: DVec3,
    /// How much of a radian a pixel takes.
    pixel: f64,
    place: Rect,
}

/// `to` drawn out along `pole` so many times.
fn along(to: DVec3, pole: DVec3, times: f64) -> DVec3 {
    to + pole * (to.dot(pole) * (times - 1.0))
}

impl<'a> Ready<'a> {
    fn new(view: &SpaceView, painted: &'a Painted<'a>, pixels_per_point: f32) -> Option<Self> {
        let globe = &painted.globe;
        let far = view.eye - globe.middle;
        if far.length() <= globe.radius * 1.000_1 {
            return None;
        }
        let (at, _) = view.find(globe.middle)?;
        let half = view.half_width(globe.radius, far.length());
        let pole = globe.fixed_from_ecliptic.transpose().z_axis;
        let round = 1.0 - globe.flattening;
        let rings = painted.has_rings.then(|| {
            let over = |to: DVec3| to.normalize().dot(pole);
            let sun = globe.sun.map_or(1.0, over);
            ring_picture(over(far), sun, RING_PIXELS)
        });
        // Seen at the edge of the view a ball is drawn long.
        let long = 1.0 + ((at - view.middle()).length() / view.focal as f32).powi(2);
        let across = if rings.is_some() {
            view.half_width(rings::TO_KM / KM_PER_AU, far.length())
        } else {
            half
        };
        Some(Self {
            globe,
            map: (painted.map).map(|map| map.fitting(f64::from(half * pixels_per_point))),
            rings,
            pole,
            round,
            eye: along(far, pole, 1.0 / round),
            pixel: 1.0 / (view.focal * f64::from(pixels_per_point)),
            place: Rect::from_center_size(at, emath::Vec2::splat(2.0 * across * long + 4.0)),
        })
    }

    /// The colour of the ball where it is seen in the direction `to`, how much of the
    /// pixel it covers, and how far away that is.
    fn ball(&self, to: DVec3) -> Option<([f32; 3], f32, f64)> {
        let (globe, pole) = (self.globe, self.pole);
        let to = along(to, pole, 1.0 / self.round);
        let long = to.length();
        let nearest = -self.eye.dot(to) / (long * long);
        if nearest <= 0.0 {
            return None;
        }
        let beside = (self.eye + to * nearest).length();
        let covers = (globe.radius - beside) / (self.pixel * nearest * long) + 0.5;
        if covers <= 0.0 {
            return None;
        }
        let inside = (globe.radius * globe.radius - beside * beside).max(0.0);
        let away = nearest - inside.sqrt() / long;
        let ball = (self.eye + to * away).normalize();
        let normal = along(ball, pole, 1.0 / self.round).normalize();
        let light = match globe.sun {
            Some(sun) => {
                let lit = normal.dot(sun).max(0.0).powf(0.75) as f32;
                globe.night + (1.0 - globe.night) * lit
            }
            // The Sun's edge is darker than its middle.
            None => 0.62 + 0.38 * ball.dot(self.eye.normalize()).max(0.0) as f32,
        };
        let map = self.map.map_or([255.0; 3], |map| {
            let own = globe.fixed_from_ecliptic * along(ball, pole, self.round).normalize();
            sample(map, own)
        });
        let colour = std::array::from_fn(|channel| map[channel] * globe.tone[channel] * light);
        Some((colour, covers.min(1.0) as f32, away))
    }

    /// The rings' colour (times how much it covers) in the direction `to`, and how far.
    fn ring(&self, to: DVec3) -> Option<([f32; 4], f64)> {
        let picture = self.rings.as_ref()?;
        let far = along(self.eye, self.pole, self.round);
        let away = -far.dot(self.pole) / to.dot(self.pole);
        if !(away.is_finite() && away > 0.0) {
            return None;
        }
        let spot = far + to * away;
        let km = spot.length() * KM_PER_AU;
        let share = (km - rings::FROM_KM) / (rings::TO_KM - rings::FROM_KM);
        if !(0.0..1.0).contains(&share) {
            return None;
        }
        // In the planet's shadow the way to the Sun runs through it.
        let light = self.globe.sun.map_or(1.0, |sun| {
            let from = along(spot, self.pole, 1.0 / self.round);
            let sun = along(sun, self.pole, 1.0 / self.round);
            let nearest = -from.dot(sun) / sun.length_squared();
            let beside = (from + sun * nearest).length();
            if nearest > 0.0 && beside < self.globe.radius {
                0.04
            } else {
                1.0
            }
        });
        let at = share * (picture.len() - 1) as f64;
        let (low, part) = (at as usize, at.fract() as f32);
        let high = (low + 1).min(picture.len() - 1);
        let mix = |channel: usize| {
            let (low, high) = (picture[low][channel], picture[high][channel]);
            f32::from(low) * (1.0 - part) + f32::from(high) * part
        };
        let colour = [mix(0) * light, mix(1) * light, mix(2) * light, mix(3)];
        Some((colour, away))
    }

    fn paint(&self, to: DVec3, pixel: &mut [u8]) {
        let ball = self.ball(to);
        let ring = self.ring(to);
        let behind = match (&ball, &ring) {
            (Some((.., ball)), Some((_, ring))) => ring > ball,
            _ => false,
        };
        let mut over = |colour: [f32; 3], covers: f32| {
            for (channel, colour) in pixel.iter_mut().zip(colour) {
                *channel = (colour + f32::from(*channel) * (1.0 - covers)).clamp(0.0, 255.0) as u8;
            }
        };
        let lay_ring = |over: &mut dyn FnMut([f32; 3], f32)| {
            if let Some(([red, green, blue, covers], _)) = ring {
                over([red, green, blue], covers / 255.0);
            }
        };
        if behind {
            lay_ring(&mut over);
        }
        if let Some((colour, covers, _)) = ball {
            over(colour.map(|channel| channel * covers), covers);
        }
        if !behind {
            lay_ring(&mut over);
        }
    }
}

/// The colour of a map (longitude 0 in its middle, north up) in a direction on its globe.
fn sample(map: &RgbImage, own: DVec3) -> [f32; 3] {
    let (width, height) = map.dimensions();
    let u = (own.y.atan2(own.x) / std::f64::consts::TAU + 0.5) * f64::from(width) - 0.5;
    let v = (0.5 - own.z.clamp(-1.0, 1.0).asin() / std::f64::consts::PI) * f64::from(height) - 0.5;
    let (left, top) = (u.floor(), v.floor());
    let (right_part, low_part) = ((u - left) as f32, (v - top) as f32);
    let column = |x: f64| (x as i64).rem_euclid(i64::from(width)) as u32;
    let row = |y: f64| y.clamp(0.0, f64::from(height - 1)) as u32;
    let at = |x: f64, y: f64| map.get_pixel(column(x), row(y)).0;
    let corners = [
        at(left, top),
        at(left + 1.0, top),
        at(left, top + 1.0),
        at(left + 1.0, top + 1.0),
    ];
    std::array::from_fn(|channel| {
        let of = |corner: usize| f32::from(corners[corner][channel]);
        let mix = |a: f32, b: f32, part: f32| a + (b - a) * part;
        let high = mix(of(0), of(1), right_part);
        mix(high, mix(of(2), of(3), right_part), low_part)
    })
}

/// Paints `globes`, the farthest first, over a picture `width` pixels wide (four bytes
/// each, the last left as it is) of the view, with so many pixels a point.
pub fn paint_globes(
    view: &SpaceView,
    globes: &[Painted<'_>],
    width: usize,
    pixels_per_point: f32,
    picture: &mut [u8],
) {
    let ready: Vec<Ready<'_>> = (globes.iter())
        .filter_map(|painted| Ready::new(view, painted, pixels_per_point))
        .collect();
    if ready.is_empty() || width == 0 {
        return;
    }
    let corner = view.rect().min;
    let rows = picture.par_chunks_exact_mut(width * 4).enumerate();
    rows.for_each(|(row, pixels)| {
        let y = corner.y + (row as f32 + 0.5) / pixels_per_point;
        for one in ready.iter().filter(|one| one.place.y_range().contains(y)) {
            let column = |x: f32| ((x - corner.x) * pixels_per_point).clamp(0.0, width as f32);
            let (from, to) = (column(one.place.left()), column(one.place.right()));
            for column in from as usize..to as usize {
                let x = corner.x + (column as f32 + 0.5) / pixels_per_point;
                let pixel = &mut pixels[column * 4..][..3];
                one.paint(view.through(pos2(x, y)), pixel);
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use emath::Vec2;
    use glam::DMat3;

    const SIDE: usize = 200;

    fn painted(globe: Globe, has_rings: bool, distance: f64, over: f64) -> Vec<u8> {
        let rect = Rect::from_min_size(pos2(0.0, 0.0), Vec2::splat(SIDE as f32 / 2.0));
        let view = SpaceView::new(globe.middle, distance, 180.0, over, rect);
        let map = GlobeMap::new(RgbImage::from_fn(256, 128, |x, _| {
            // The half round longitude 180 is red.
            image::Rgb(if (64..192).contains(&x) {
                [0, 0, 255]
            } else {
                [255, 0, 0]
            })
        }));
        let globes = [Painted {
            globe,
            map: Some(&map),
            has_rings,
        }];
        let mut picture = [0, 0, 0, 255].repeat(SIDE * SIDE);
        paint_globes(&view, &globes, SIDE, 2.0, &mut picture);
        picture
    }

    fn globe(radius: f64) -> Globe {
        Globe {
            middle: DVec3::new(1.0, 0.0, 0.0),
            radius,
            flattening: 0.0,
            fixed_from_ecliptic: DMat3::IDENTITY,
            sun: Some(-DVec3::X),
            tone: [1.0; 3],
            night: 0.0,
        }
    }

    fn at(picture: &[u8], x: usize, y: usize) -> [u8; 3] {
        let from = (y * SIDE + x) * 4;
        [picture[from], picture[from + 1], picture[from + 2]]
    }

    #[test]
    fn a_globe_is_as_wide_as_it_looks_with_its_map_the_right_way_round() {
        let picture = painted(globe(1e-4), false, 5e-4, 0.0);
        let rect = Rect::from_min_size(pos2(0.0, 0.0), Vec2::splat(100.0));
        let view = SpaceView::new(DVec3::X, 5e-4, 180.0, 0.0, rect);
        let half = 2.0 * view.half_width(1e-4, 5e-4);
        let row = |x: usize| at(&picture, x, SIDE / 2) != [0; 3];
        let wide = (0..SIDE).filter(|x| row(*x)).count() as f32;
        assert!((wide - 2.0 * half).abs() < 2.5, "{wide} {half}");
        // The Sun's side, seen from the Sun: bright, longitude 180 in the middle.
        let [red, _, blue] = at(&picture, SIDE / 2, SIDE / 2);
        assert!(red > 240 && blue < 10, "{red} {blue}");
    }

    #[test]
    fn saturns_rings_reach_round_it_and_before_it() {
        let radius = 60_268.0 / KM_PER_AU;
        let distance = radius * 9.0;
        let globe = Globe {
            // Over the rings' plane, or they would be dark.
            sun: Some(DVec3::new(-1.0, 0.0, 0.4).normalize()),
            ..globe(radius)
        };
        let bare = painted(globe, false, distance, 30.0);
        let ringed = painted(globe, true, distance, 30.0);
        let light = |picture: &[u8], x: usize, y: usize| {
            at(picture, x, y).iter().map(|c| u32::from(*c)).sum::<u32>()
        };
        let middle = SIDE / 2;
        // Beside the globe there is only the ring.
        let beside = middle + (SIDE as f64 * 0.27) as usize;
        assert!(light(&bare, beside, middle) == 0 && light(&ringed, beside, middle) > 150);
        // Before it they hide the red ground; its north they leave free.
        let changed = (middle..SIDE)
            .any(|y| light(&bare, middle, y) > 0 && at(&bare, middle, y) != at(&ringed, middle, y));
        assert!(changed);
        let north = (0..SIDE).find(|y| light(&bare, middle, *y) > 100).unwrap() + 3;
        assert_eq!(at(&bare, middle, north), at(&ringed, middle, north));
    }
}
