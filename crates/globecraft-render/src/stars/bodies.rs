//! The Moon and the bright planets among the stars (F4): where SOFA's ephemerides put
//! them at the frame's moment, seen from the camera (the Moon's place shifts with it:
//! from far out in space it is a different direction than from the ground). The Moon
//! is drawn at its true size, with its phase; the planets as bright dots.
use super::{Lit, StarDot, light, project};
use emath::Vec2;
use glam::Vec3;
use globecraft_core::celestial::{CelestialFrame, Elsewhere, MOON_RADIUS_KM, SkyBodyKind};
use globecraft_core::{EARTH_RADIUS_KM, camera::Basis};

/// The Moon at least this wide (screen points), so it shows from anywhere.
const MIN_MOON_POINTS: f32 = 3.0;
/// The Moon's lit side, a little short of white (its albedo is that of old asphalt;
/// against black space it still looks bright).
const MOON_LIGHT: Vec3 = Vec3::new(0.95, 0.93, 0.88);
/// The Earth's: its seas and clouds.
const EARTH_LIGHT: Vec3 = Vec3::new(0.66, 0.80, 1.0);
/// The planets drawn this wide (points), as the brightest stars are.
const PLANET_POINTS: f32 = 2.0;
/// How far towards the sun the Moon's lit side is found (a share of its distance).
const SUN_STEP_SHARE: f64 = 0.01;

/// The planets' colours (approximate, as the eye sees them).
fn colour(kind: SkyBodyKind) -> Vec3 {
    match kind {
        SkyBodyKind::Moon => MOON_LIGHT,
        SkyBodyKind::Mercury => Vec3::new(0.92, 0.9, 0.86),
        SkyBodyKind::Venus => Vec3::new(1.0, 0.99, 0.94),
        SkyBodyKind::Mars => Vec3::new(1.0, 0.72, 0.52),
        SkyBodyKind::Jupiter => Vec3::new(1.0, 0.96, 0.88),
        SkyBodyKind::Saturn => Vec3::new(1.0, 0.92, 0.74),
        SkyBodyKind::Uranus => Vec3::new(0.76, 0.93, 0.96),
        SkyBodyKind::Neptune => Vec3::new(0.62, 0.77, 1.0),
    }
}

/// The Moon and planets a camera at `basis` sees, in a `width` × `height` picture of
/// `base` pixels a point; `showing` tells the share of a planet's light that shows in
/// a direction.
pub(super) fn seen(
    basis: &Basis,
    frame: CelestialFrame,
    width: f64,
    height: f64,
    base: f32,
    showing: impl Fn(glam::DVec3) -> f32,
) -> Vec<StarDot> {
    let view_from_world = basis.rotation_from_view().transpose();
    if let Some(elsewhere) = frame.elsewhere() {
        return earth_from(elsewhere, basis, width, height, base, showing);
    }
    let eye_km = basis.c * EARTH_RADIUS_KM;
    let sun_km = frame.sun_km().map(|sun| frame.earth_fixed(sun));
    let in_picture = |at: emath::Pos2, reach: f32| {
        (-reach..width as f32 + reach).contains(&at.x)
            && (-reach..height as f32 + reach).contains(&at.y)
    };
    frame
        .sky_bodies()
        .into_iter()
        .filter_map(|body| {
            let place = frame.earth_fixed(body.position_km);
            let to = place - eye_km;
            let direction = to.normalize();
            let at = project(basis, view_from_world * direction, width, height)?;
            if body.kind != SkyBodyKind::Moon {
                let size = PLANET_POINTS * base;
                let share = showing(direction);
                return (in_picture(at, size) && share > 0.0).then(|| StarDot {
                    centre: at,
                    size,
                    light: (colour(body.kind) * light(body.magnitude as f32) * share).to_array(),
                    lit: None,
                });
            }
            // Its true width: the picture is `height` pixels over the view's height.
            let true_size =
                (2.0 * MOON_RADIUS_KM / to.length() * height / (2.0 * basis.half_tan())) as f32;
            let size = true_size.max(MIN_MOON_POINTS * base);
            if !in_picture(at, size) {
                return None;
            }
            let lit = sun_km.and_then(|sun| {
                let to_sun = (sun - place).normalize();
                let ahead = place + to_sun * (to.length() * SUN_STEP_SHARE);
                let there = project(
                    basis,
                    view_from_world * (ahead - eye_km).normalize(),
                    width,
                    height,
                )?;
                let towards = Vec2::new(there.x - at.x, there.y - at.y);
                let towards = towards.normalized();
                towards.is_finite().then(|| Lit {
                    towards,
                    cos_phase: to_sun.dot((eye_km - place).normalize()) as f32,
                })
            });
            Some(StarDot {
                centre: at,
                size,
                light: MOON_LIGHT.to_array(),
                lit,
            })
        })
        .collect()
}

/// The Earth in another world's sky: from the Moon four times as wide as the Moon is from
/// here, from the planets a bright dot.
fn earth_from(
    elsewhere: Elsewhere,
    basis: &Basis,
    width: f64,
    height: f64,
    base: f32,
    showing: impl Fn(glam::DVec3) -> f32,
) -> Vec<StarDot> {
    let view_from_world = basis.rotation_from_view().transpose();
    let Some(place) = elsewhere.earth_km else {
        return Vec::new();
    };
    let to = place - basis.c * globecraft_core::body::shown().radius_km();
    let direction = to.normalize();
    let across = 2.0 * EARTH_RADIUS_KM / to.length();
    let true_size = (across * height / (2.0 * basis.half_tan())) as f32;
    let share = showing(direction);
    let Some(centre) = project(basis, view_from_world * direction, width, height) else {
        return Vec::new();
    };
    if true_size < MIN_MOON_POINTS * base {
        let light = (EARTH_LIGHT * share).to_array();
        return vec![StarDot {
            centre,
            size: PLANET_POINTS * base,
            light,
            lit: None,
        }];
    }
    // Which way its lit side lies: a step towards the Sun beside it.
    let beside = (direction + elsewhere.sun * SUN_STEP_SHARE).normalize();
    let lit = project(basis, view_from_world * beside, width, height).and_then(|there| {
        let towards = Vec2::new(there.x - centre.x, there.y - centre.y).normalized();
        towards.is_finite().then(|| Lit {
            towards,
            cos_phase: elsewhere.sun.dot(-direction) as f32,
        })
    });
    vec![StarDot {
        centre,
        size: true_size,
        light: EARTH_LIGHT.to_array(),
        lit,
    }]
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::DVec3;
    use globecraft_core::camera::Cam;

    /// A camera `alt` km over the far side of the Earth from `target`, looking straight
    /// down: through the Earth (which `seen` leaves to the frame) at `target`.
    fn looking_at(target: DVec3, alt: f64) -> Basis {
        let lat = target.z.atan2(target.x.hypot(target.y)).to_degrees();
        let lon = target.y.atan2(target.x).to_degrees();
        Cam {
            lat: -lat,
            lon: lon + 180.0,
            alt,
            heading: 0.0,
            tilt: 0.0,
            look_up: 0.0,
        }
        .basis(1.6)
    }

    #[test]
    fn the_full_moon_is_round_and_the_quarter_moon_half_lit() {
        // Full moon (2026-03-03 11:38 UTC) and first quarter (2026-03-25 19:18 UTC).
        for (unix, lit_share) in [(1_772_537_880.0, 1.0), (1_774_466_280.0, 0.5)] {
            let frame = CelestialFrame::at_unix(unix).unwrap();
            let moon = frame.earth_fixed(frame.sky_bodies()[0].position_km);
            let basis = looking_at(moon, 1_000.0);
            let dots = seen(&basis, frame, 1600.0, 1000.0, 1.0, |_| 1.0);
            let dot = dots.iter().find(|dot| dot.lit.is_some()).expect("the Moon");
            // Half a degree wide, in the middle of the view.
            let expected =
                1000.0 * (0.5f64.to_radians() / 2.0 / globecraft_core::VERTICAL_FOV_HALF_TAN);
            assert!(
                (f64::from(dot.size) / expected - 1.0).abs() < 0.1,
                "{}",
                dot.size
            );
            assert!((dot.centre - emath::pos2(800.0, 500.0)).length() < 2.0);
            let (mut lit, mut disc) = (0.0, 0.0);
            let r = dot.size / 2.0;
            let (x0, y0) = ((dot.centre.x - r) as usize, (dot.centre.y - r) as usize);
            for y in y0..y0 + dot.size as usize + 2 {
                for x in x0..x0 + dot.size as usize + 2 {
                    lit += dot.coverage(x, y);
                    disc += StarDot { lit: None, ..*dot }.coverage(x, y);
                }
            }
            assert!(
                (lit / disc - lit_share).abs() < 0.12,
                "{unix}: {}",
                lit / disc
            );
        }
    }
}
