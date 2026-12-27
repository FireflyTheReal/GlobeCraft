//! The naked-eye stars: the Yale Bright Star Catalogue (`assets/stars`), placed in
//! the sky for a moment by the same celestial frame as the Milky Way. Until
//! 2026-11-18 the stars were made up (one in 1,400 cells of a grid) and fixed to the
//! Earth, so they turned with it instead of with the sky (user: "are the stars
//! accurate?").
//!
//! Stars are drawn as dots behind the frame, at the picture's full resolution: the
//! app's sky layer draws them on screen, `paint_behind` into screenshots. The sun is
//! drawn in the frame itself, through the air (`sun`).
mod bodies;
use emath::{Pos2, Rect, Vec2};
use glam::{DVec3, Vec3};
use globecraft_core::{camera::Basis, celestial::CelestialFrame};
use std::sync::LazyLock;

/// One star of the catalogue.
struct Star {
    /// J2000 (ICRS) unit direction.
    direction: DVec3,
    /// Visual magnitude.
    magnitude: f32,
    /// Its colour (0 to 1), from the spectral class.
    colour: Vec3,
}

/// Bytes per star in `bsc5.bin` (see `assets/stars/convert_bsc5.py`).
const STAR_BYTES: usize = 8;

static CATALOGUE: LazyLock<Vec<Star>> = LazyLock::new(|| {
    include_bytes!("../assets/stars/bsc5.bin")
        .chunks_exact(STAR_BYTES)
        .map(|entry| {
            let ra = f64::from(u16::from_le_bytes([entry[0], entry[1]])) / 65_536.0
                * std::f64::consts::TAU;
            let dec = f64::from(i16::from_le_bytes([entry[2], entry[3]])) / 32_767.0
                * std::f64::consts::FRAC_PI_2;
            Star {
                direction: DVec3::new(dec.cos() * ra.cos(), dec.cos() * ra.sin(), dec.sin()),
                magnitude: f32::from(i16::from_le_bytes([entry[4], entry[5]])) / 100.0,
                colour: class_colour(entry[6]),
            }
        })
        .collect()
});

/// Stars' colours by spectral class, hot blue to cool red (approximate sRGB of
/// black bodies at each class's typical temperature, scaled to the brightest
/// channel).
fn class_colour(class: u8) -> Vec3 {
    match class {
        b'O' => Vec3::new(0.66, 0.75, 1.0),
        b'B' => Vec3::new(0.74, 0.82, 1.0),
        b'A' => Vec3::new(0.93, 0.95, 1.0),
        b'F' => Vec3::new(1.0, 0.98, 0.93),
        b'G' => Vec3::new(1.0, 0.93, 0.82),
        b'K' => Vec3::new(1.0, 0.83, 0.64),
        b'M' | b'C' | b'S' | b'N' => Vec3::new(1.0, 0.74, 0.52),
        _ => Vec3::ONE,
    }
}

/// Stars this bright (magnitude) or brighter show at full light; fainter ones dim
/// with their flux to the power `LIGHT_GAMMA` (roughly as the eye sees it), down to
/// `MIN_LIGHT` at the catalogue's end (about 6.5).
const FULL_LIGHT_MAGNITUDE: f32 = 1.0;
const LIGHT_GAMMA: f32 = 0.45;
const MIN_LIGHT: f32 = 0.08;
/// Stars brighter than these magnitudes are drawn half again and twice as wide.
const BRIGHT_MAGNITUDE: f32 = 1.5;
const BRIGHTEST_MAGNITUDE: f32 = 0.0;

/// The drawn light of the sky (0 to 1, its brightest channel) up to which stars and
/// planets show whole, and from which they are gone: a clear day's sky is 0.4 to 0.7.
/// Behind the frame their light adds to the air's as drawn, so faint ones still stood
/// in the blue (Julien, 24 Dec 2026: "you can see faint stars in daylight").
const SKY_HIDES_STARS: [f32; 2] = [0.08, 0.35];

/// The air's light the stars are seen against: how the frame's air is lit.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AirLight {
    sun: Option<DVec3>,
    night: bool,
}

impl AirLight {
    /// The air of a frame drawn with `cfg`, when it has any.
    pub fn of(cfg: &crate::RenderCfg) -> Option<Self> {
        cfg.atmo.then(|| Self {
            sun: cfg.sun,
            night: cfg.night_everywhere(),
        })
    }

    /// The share of a star's or planet's light that shows, by its direction from the
    /// camera at `basis`.
    fn showing(self, basis: &Basis) -> impl Fn(DVec3) -> f32 {
        let radius = crate::rays::RayCaster::new(1, 1, basis)
            .camera_len_squared
            .sqrt();
        let air = crate::atmosphere::Frame::shown(basis.c, radius, self.sun, self.night);
        let up = basis.c.normalize();
        move |direction| {
            let seen =
                |air: &crate::atmosphere::Frame| air.sky(direction, direction.dot(up) as f32);
            let Some(air) = air.as_ref().and_then(seen) else {
                return 1.0;
            };
            let [from, to] = SKY_HIDES_STARS;
            let light = air.behind().truncate().max_element();
            1.0 - crate::atmosphere::smoothstep((light - from) / (to - from))
        }
    }
}

/// A star where it shows in a picture.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StarDot {
    /// Its centre, in pixels from the picture's top left.
    pub centre: Pos2,
    /// Its width, in pixels.
    pub size: f32,
    /// The light it adds (0 to 1 per channel, as drawn).
    pub light: [f32; 3],
    /// For the Moon: the part the sun lights (F4).
    pub lit: Option<Lit>,
}

/// The sunlit part of a disc with phases.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lit {
    /// Towards the sun, a unit direction in the picture.
    pub towards: Vec2,
    /// The cosine of the phase angle: 1 full, 0 half, −1 new.
    pub cos_phase: f32,
}

impl StarDot {
    /// Whether picture point `at` (pixels) is lit by the dot: within its disc and, for
    /// the Moon, on the sunlit side of the terminator (an ellipse, as seen).
    fn lights(&self, at: Pos2) -> bool {
        let offset = at - self.centre;
        let radius = self.size * 0.5;
        if offset.length_sq() > radius * radius {
            return false;
        }
        let Some(lit) = self.lit else {
            return true;
        };
        let along = offset.dot(lit.towards);
        let across = offset.dot(lit.towards.rot90());
        along >= -lit.cos_phase * (radius * radius - across * across).max(0.0).sqrt()
    }

    /// How much of pixel `(x, y)` it lights, 0 to 1 (sampled 4 × 4).
    pub fn coverage(&self, x: usize, y: usize) -> f32 {
        const SAMPLES: usize = 4;
        let covered = (0..SAMPLES * SAMPLES)
            .filter(|s| {
                self.lights(Pos2::new(
                    x as f32 + ((s % SAMPLES) as f32 + 0.5) / SAMPLES as f32,
                    y as f32 + ((s / SAMPLES) as f32 + 0.5) / SAMPLES as f32,
                ))
            })
            .count();
        covered as f32 / (SAMPLES * SAMPLES) as f32
    }
}

/// The stars a camera at `basis` sees at `frame`'s moment, in a `width` × `height`
/// pixel picture, then the planets and the Moon (F4). `pixel_scale` is how many of its
/// pixels make a screen point: the dots grow with it. All but the Moon go out where
/// `air` is bright.
pub fn seen(
    basis: &Basis,
    frame: CelestialFrame,
    width: f64,
    height: f64,
    pixel_scale: f64,
    air: Option<AirLight>,
) -> Vec<StarDot> {
    let view_from_world = basis.rotation_from_view().transpose();
    let showing = air.map(|air| air.showing(basis));
    let showing = |direction| showing.as_ref().map_or(1.0, |share| share(direction));
    let base = pixel_scale.max(1.0) as f32;
    let margin = 2.0 * base as f64;
    CATALOGUE
        .iter()
        .filter_map(|star| {
            let direction = frame.earth_fixed(star.direction);
            let at = project(basis, view_from_world * direction, width, height)?;
            let (x, y) = (f64::from(at.x), f64::from(at.y));
            if !(-margin..width + margin).contains(&x) || !(-margin..height + margin).contains(&y) {
                return None;
            }
            let share = showing(direction);
            if share <= 0.0 {
                return None;
            }
            let size = base
                * if star.magnitude < BRIGHTEST_MAGNITUDE {
                    2.0
                } else if star.magnitude < BRIGHT_MAGNITUDE {
                    1.5
                } else {
                    1.0
                };
            Some(StarDot {
                centre: at,
                size,
                light: (star.colour * light(star.magnitude) * share).to_array(),
                lit: None,
            })
        })
        .chain(bodies::seen(basis, frame, width, height, base, showing))
        .collect()
}

/// Where a direction `local` in the camera's frame lands in a `width` × `height`
/// pixel picture; `None` behind the camera.
fn project(basis: &Basis, local: DVec3, width: f64, height: f64) -> Option<Pos2> {
    if local.z >= 0.0 {
        return None;
    }
    let (tan_x, tan_y) = (basis.half_tan() * basis.aspect_ratio(), basis.half_tan());
    Some(Pos2::new(
        ((1.0 + local.x / -local.z / tan_x) * 0.5 * width) as f32,
        ((1.0 - local.y / -local.z / tan_y) * 0.5 * height) as f32,
    ))
}

/// How bright a star of `magnitude` is drawn, 0 to 1.
fn light(magnitude: f32) -> f32 {
    let flux = 10f32.powf(-0.4 * (magnitude - FULL_LIGHT_MAGNITUDE));
    flux.powf(LIGHT_GAMMA).clamp(MIN_LIGHT, 1.0)
}

/// Paints the sky behind rows `rows` of a `width` × `height` picture rendered with
/// `RenderCfg::sky_behind` (premultiplied RGBA, the strip's rows only): the Milky
/// Way or empty space, and the stars, under what the frame left open. Screenshots
/// and the phone apps use it; on the desktop's screen its sky layer does the same.
pub fn paint_behind(
    pixels: &mut [u8],
    width: usize,
    height: usize,
    rows: std::ops::Range<usize>,
    basis: &Basis,
    cfg: &crate::RenderCfg,
) {
    paint_behind_sized(pixels, width, height, rows, basis, cfg, 1.0);
}

/// [`paint_behind`] with the stars' dots `dot_scale` times their usual size (the
/// phones, held close, show them larger).
#[allow(clippy::too_many_arguments)]
pub fn paint_behind_sized(
    pixels: &mut [u8],
    width: usize,
    height: usize,
    rows: std::ops::Range<usize>,
    basis: &Basis,
    cfg: &crate::RenderCfg,
    dot_scale: f64,
) {
    let picture = Rect::from_min_size(Pos2::ZERO, emath::vec2(width as f32, height as f32));
    let space = Vec3::from(crate::space_color());
    // The stars' light over the strip, then the sky under each open pixel.
    let mut light = vec![Vec3::ZERO; width * rows.len()];
    if let Some(frame) = cfg.stars {
        let scale = height as f64 / STILL_POINTS_HIGH * dot_scale;
        for dot in seen(
            basis,
            frame,
            width as f64,
            height as f64,
            scale,
            AirLight::of(cfg),
        ) {
            add_dot(&mut light, width, rows.clone(), dot);
        }
    }
    for (index, pixel) in pixels.chunks_exact_mut(crate::RGBA_CHANNELS).enumerate() {
        let open = 1.0 - f32::from(pixel[3]) / 255.0;
        if open <= 0.0 {
            continue;
        }
        let (x, y) = (index % width, rows.start + index / width);
        let ray = basis.ray(picture, Pos2::new(x as f32 + 0.5, y as f32 + 0.5));
        let behind = match &cfg.sky {
            Some(sky) => sky.sample(ray).truncate(),
            None => space,
        } + light[index];
        for (channel, value) in pixel[..3].iter_mut().zip(behind.to_array()) {
            let under = value.clamp(0.0, 1.0) * open * 255.0;
            *channel = (f32::from(*channel) + under).min(255.0) as u8;
        }
        pixel[3] = 255;
    }
}

/// A screenshot's star dots are sized as on a screen this many points high.
const STILL_POINTS_HIGH: f64 = 900.0;

/// Adds `dot`'s light to the strip's light buffer: a disc (the Moon's lit part), its
/// edge pixels by how much of them it covers.
fn add_dot(light: &mut [Vec3], width: usize, rows: std::ops::Range<usize>, dot: StarDot) {
    let radius = dot.size * 0.5;
    let colour = Vec3::from(dot.light);
    let x0 = (dot.centre.x - radius).floor().max(0.0) as usize;
    let x1 = ((dot.centre.x + radius).ceil() as usize).min(width);
    let y0 = ((dot.centre.y - radius).floor().max(0.0) as usize).max(rows.start);
    let y1 = ((dot.centre.y + radius).ceil() as usize).min(rows.end);
    for y in y0..y1 {
        for x in x0..x1 {
            light[(y - rows.start) * width + x] += colour * dot.coverage(x, y);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use globecraft_core::camera::Cam;

    #[test]
    fn the_catalogue_holds_the_naked_eye_sky() {
        assert_eq!(CATALOGUE.len(), 9_096);
        // Sirius: RA 6h45m09s, Dec −16°42′58″, V −1.46, class A.
        let sirius = CATALOGUE
            .iter()
            .min_by(|a, b| a.magnitude.total_cmp(&b.magnitude))
            .unwrap();
        assert_eq!(sirius.magnitude, -1.46);
        let (ra, dec) = (6.7525f64 * 15.0, -16.7161f64);
        let expected = globecraft_core::math::ll_to_v3(dec, ra);
        assert!(sirius.direction.angle_between(expected).to_degrees() < 0.02);
        assert_eq!(light(-1.46), 1.0);
        assert!(light(6.5) < 0.11);
    }

    #[test]
    fn polaris_stands_over_the_north_pole_at_any_hour() {
        let polaris = CATALOGUE
            .iter()
            .filter(|star| star.magnitude < 2.1)
            .max_by(|a, b| a.direction.z.total_cmp(&b.direction.z))
            .unwrap();
        for hour in 0..4 {
            let frame =
                CelestialFrame::at_unix(1_763_000_000.0 + f64::from(hour) * 21_600.0).unwrap();
            // Within a degree of the Earth's axis, whatever the Earth's turn.
            assert!(frame.earth_fixed(polaris.direction).z > 0.9998);
        }
    }

    #[test]
    fn screenshots_paint_space_and_stars_only_where_the_frame_is_open() {
        let cam = Cam {
            lat: 0.0,
            lon: 0.0,
            heading: 0.0,
            alt: 30_000.0,
            tilt: 0.0,
            look_up: 0.0,
        };
        let (width, height) = (300, 200);
        let basis = cam.basis(1.5);
        let mut cfg =
            crate::tests::batch_reference_config(globecraft_data::tiles::Provider::Satellite);
        cfg.stars = Some(CelestialFrame::at_unix(1_763_000_000.0).unwrap());
        // The top half open, the bottom half covered by the frame.
        let mut pixels = vec![0u8; width * height * crate::RGBA_CHANNELS];
        for pixel in pixels[width * height * 2..].chunks_exact_mut(crate::RGBA_CHANNELS) {
            pixel.copy_from_slice(&[10, 20, 30, 255]);
        }
        let covered = pixels[width * height * 2..].to_vec();
        for rows in [0..120, 120..200] {
            let range = rows.start * width * 4..rows.end * width * 4;
            paint_behind(&mut pixels[range], width, height, rows, &basis, &cfg);
        }
        assert_eq!(&pixels[width * height * 2..], &covered[..]);
        let top = &pixels[..width * height * 2];
        assert!(top.chunks_exact(4).all(|pixel| pixel[3] == 255));
        // Space is near black; a few pixels carry stars.
        let lit = top.chunks_exact(4).filter(|pixel| pixel[0] > 40).count();
        assert!((1..500).contains(&lit), "{lit}");
    }

    #[test]
    fn stars_go_out_in_a_daylit_sky_and_the_moon_stays() {
        let frame = CelestialFrame::at_unix(1_763_000_000.0).unwrap();
        let moon = frame.earth_fixed(frame.sky_bodies()[0].position_km);
        // Looking level toward the Moon from 3 km up, where it stands 20° high.
        let to = |degrees: f64| moon.normalize().rotate_z(degrees.to_radians());
        let (lat, lon) = globecraft_core::math::v3_to_ll(to(-70.0));
        let up = globecraft_core::math::ll_to_v3(lat, lon);
        let height = moon.normalize().dot(up).asin().to_degrees();
        assert!(height > 5.0, "the Moon is up: {height}");
        let cam = Cam {
            lat,
            lon,
            heading: 90.0,
            alt: 6.0,
            tilt: 60.0,
            look_up: 45.0,
        };
        let basis = cam.basis(1.5);
        let dots = |sun: Option<DVec3>, night| {
            let air = Some(AirLight { sun, night });
            seen(&basis, frame, 1500.0, 1000.0, 1.0, air)
        };
        let all = seen(&basis, frame, 1500.0, 1000.0, 1.0, None);
        assert!(all.len() > 100 && all.iter().any(|dot| dot.lit.is_some()));
        // Under a high sun, or evenly lit without one: the Moon alone.
        for sun in [Some(up), None] {
            let day = dots(sun, false);
            assert!(day.len() == 1 && day[0].lit.is_some(), "{}", day.len());
        }
        // By night, and in the dark without a sun, every one as before.
        assert_eq!(dots(Some(-up), false), all);
        assert_eq!(dots(None, true), all);
        // With the sun setting some are left.
        let east = DVec3::Z.cross(up).normalize();
        let dusk = |below: f64| (up * -below.to_radians().sin() - east).normalize();
        let light = |dots: &[StarDot]| dots.iter().map(|dot| dot.light[1]).sum::<f32>();
        let falling: Vec<f32> = [0.0, 6.0, 12.0, 18.0]
            .map(|below| light(&dots(Some(dusk(below)), false)))
            .to_vec();
        assert!(falling.is_sorted(), "{falling:?}");
        assert!(falling[0] < 0.2 * falling[3], "{falling:?}");
    }

    #[test]
    fn stars_land_on_the_picture_where_the_camera_looks() {
        // From space looking straight at the north celestial pole region.
        let cam = Cam {
            lat: 0.0,
            lon: 0.0,
            heading: 0.0,
            alt: 30_000.0,
            tilt: 0.0,
            look_up: 0.0,
        };
        let basis = cam.basis(1.5);
        let frame = CelestialFrame::at_unix(1_763_000_000.0).unwrap();
        let (width, height) = (1500.0, 1000.0);
        let dots = seen(&basis, frame, width, height, 1.0, None);
        // Looking down at the Earth from 30,000 km, the sky around it fills the
        // edges: some hundreds of stars, every one on its ray.
        assert!(dots.len() > 50, "{}", dots.len());
        let picture = Rect::from_min_size(Pos2::ZERO, emath::vec2(width as f32, height as f32));
        for dot in dots.iter().take(40) {
            let ray = basis.ray(picture, dot.centre);
            let nearest = CATALOGUE
                .iter()
                .map(|star| frame.earth_fixed(star.direction).angle_between(ray))
                .fold(f64::MAX, f64::min);
            assert!(nearest < 2e-3, "{nearest}");
        }
    }
}
