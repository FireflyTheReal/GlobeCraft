//! The solar system seen from a point in it: where things are on the screen, and the
//! globes of the Sun's worlds drawn near, lit by it.
//!
//! Places are in au on the axes of the ecliptic (`globecraft_core::orbits`), the Sun in
//! the middle.
use emath::{Pos2, Rect, Vec2};
use glam::{DMat3, DVec3};
use globecraft_core::rings;

pub const KM_PER_AU: f64 = 149_597_870.7;
/// The view's height, degrees.
const FIELD_DEG: f64 = 42.0;
/// Rings and spokes of a globe's half that is seen, for each so many points of its size.
const POINTS_PER_RING: f64 = 9.0;
const RINGS: std::ops::RangeInclusive<usize> = 8..=44;

/// Where the eye is and how it looks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SpaceView {
    pub eye: DVec3,
    right: DVec3,
    up: DVec3,
    forward: DVec3,
    /// Points a tangent of 1 takes on the screen.
    pub focal: f64,
    middle: Pos2,
    rect: Rect,
}

impl SpaceView {
    /// Looks at `target` from `distance` au: from `along` degrees round the ecliptic and
    /// `over` degrees above it.
    pub fn new(target: DVec3, distance: f64, along: f64, over: f64, rect: Rect) -> Self {
        let (sin, cos) = along.to_radians().sin_cos();
        let (up_sin, up_cos) = over.to_radians().sin_cos();
        let out = DVec3::new(cos * up_cos, sin * up_cos, up_sin);
        let right = DVec3::new(-sin, cos, 0.0);
        Self {
            eye: target + out * distance,
            right,
            up: out.cross(right),
            forward: -out,
            focal: f64::from(rect.height()) / 2.0 / (FIELD_DEG / 2.0).to_radians().tan(),
            middle: rect.center(),
            rect,
        }
    }

    pub(crate) fn middle(&self) -> Pos2 {
        self.middle
    }

    /// The view on the screen, points.
    pub fn rect(&self) -> Rect {
        self.rect
    }

    /// Where a direction (a star's) is on the screen.
    pub fn direction(&self, to: DVec3) -> Option<Pos2> {
        let depth = to.dot(self.forward);
        (depth > 1e-3).then(|| self.on_screen(to, depth))
    }

    /// Where a place is on the screen and how far it is, au; none behind the eye.
    pub fn find(&self, place: DVec3) -> Option<(Pos2, f64)> {
        let to = place - self.eye;
        let depth = to.dot(self.forward);
        (depth > to.length() * 0.02 && depth > 0.0)
            .then(|| (self.on_screen(to, depth), to.length()))
    }

    fn on_screen(&self, to: DVec3, depth: f64) -> Pos2 {
        // Far outside the screen f32 is too coarse for lines: they are held near it.
        const FARTHEST: f64 = 60_000.0;
        let x = (to.dot(self.right) / depth * self.focal).clamp(-FARTHEST, FARTHEST);
        let y = (to.dot(self.up) / depth * self.focal).clamp(-FARTHEST, FARTHEST);
        self.middle + Vec2::new(x as f32, -y as f32)
    }

    /// Half as wide as a ball of `radius` au looks from `distance`, points.
    pub fn half_width(&self, radius: f64, distance: f64) -> f32 {
        let sin = (radius / distance).min(0.999_9);
        (sin / (1.0 - sin * sin).sqrt() * self.focal) as f32
    }

    /// The direction from the eye through a point of the screen.
    pub fn through(&self, at: Pos2) -> DVec3 {
        let off = at - self.middle;
        (self.forward * self.focal + self.right * f64::from(off.x) - self.up * f64::from(off.y))
            .normalize()
    }
}

/// A corner of a triangle to paint; three make one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Corner {
    pub at: Pos2,
    /// Its place on the globe's map: 0 to 1 across (going on past the date line) and down.
    pub on_map: [f32; 2],
    /// Red, green, blue and how much it covers.
    pub colour: [u8; 4],
}

/// A globe to draw.
#[derive(Clone, Copy, Debug)]
pub struct Globe {
    pub middle: DVec3,
    /// At its equator, au.
    pub radius: f64,
    /// How much shorter it is from pole to pole, as a share.
    pub flattening: f64,
    /// From the ecliptic's axes to its own (x through longitude 0, z the north pole).
    pub fixed_from_ecliptic: DMat3,
    /// Where its light comes from; none for the Sun, which is bright all over.
    pub sun: Option<DVec3>,
    /// The colour its map is drawn in.
    pub tone: [f32; 3],
    /// How much of its brightness its night side keeps.
    pub night: f32,
}

/// The half of a globe that is seen, with its map (longitude 0 in the middle, north up,
/// repeating sideways).
pub fn globe_corners(view: &SpaceView, globe: &Globe) -> Vec<Corner> {
    let mut corners = Vec::new();
    // Drawn out along its axis it is a ball: worked out there, and pressed again.
    let pole = globe.fixed_from_ecliptic.transpose().z_axis;
    let round = 1.0 - globe.flattening;
    let along = |to: DVec3, times: f64| to + pole * (to.dot(pole) * (times - 1.0));
    let to_eye = along(view.eye - globe.middle, 1.0 / round);
    let distance = to_eye.length();
    if distance <= globe.radius * 1.000_1 {
        return corners;
    }
    let out = to_eye / distance;
    let size = f64::from(view.half_width(globe.radius, distance));
    let rings = ((size / POINTS_PER_RING) as usize).clamp(*RINGS.start(), *RINGS.end());
    let spokes = rings * 3;
    // From the middle of what is seen to its edge.
    let edge = (globe.radius / distance).acos();
    let side = out.any_orthonormal_pair();
    let light = |normal: DVec3| match globe.sun {
        Some(sun) => {
            let lit = normal.dot(sun).max(0.0).powf(0.75) as f32;
            globe.night + (1.0 - globe.night) * lit
        }
        // The Sun's edge is darker than its middle.
        None => 0.62 + 0.38 * (normal.dot(out).max(0.0)) as f32,
    };
    let corner = |ring: usize, spoke: usize| -> Option<Corner> {
        let angle = edge * ring as f64 / rings as f64;
        let turn = spoke as f64 / spokes as f64 * std::f64::consts::TAU;
        let ball = out * angle.cos() + (side.0 * turn.cos() + side.1 * turn.sin()) * angle.sin();
        let (at, _) = view.find(globe.middle + along(ball, round) * globe.radius)?;
        let normal = along(ball, 1.0 / round).normalize();
        // The maps count latitude from the planet's middle.
        let own = globe.fixed_from_ecliptic * along(ball, round).normalize();
        let u = own.y.atan2(own.x) / std::f64::consts::TAU + 0.5;
        let v = 0.5 - own.z.clamp(-1.0, 1.0).asin() / std::f64::consts::PI;
        let light = light(normal);
        let [red, green, blue] = globe
            .tone
            .map(|tone| (tone * light * 255.0).clamp(0.0, 255.0) as u8);
        Some(Corner {
            at,
            on_map: [u as f32, v as f32],
            colour: [red, green, blue, 255],
        })
    };
    let mut triangle = |three: [Option<Corner>; 3]| {
        let [Some(a), Some(mut b), Some(mut c)] = three else {
            return;
        };
        // Across the date line the map goes on.
        for other in [&mut b, &mut c] {
            other.on_map[0] += (a.on_map[0] - other.on_map[0]).round();
        }
        corners.extend([a, b, c]);
    };
    for ring in 0..rings {
        for spoke in 0..spokes {
            let (a, b) = (corner(ring, spoke), corner(ring, spoke + 1));
            let (c, d) = (corner(ring + 1, spoke), corner(ring + 1, spoke + 1));
            triangle([a, c, d]);
            if ring > 0 {
                triangle([a, d, b]);
            }
        }
    }
    corners
}

/// Saturn's rings, the half behind the planet and the half before it: `on_map` goes along
/// [`ring_picture`], the colours only darken what is in the planet's shadow.
pub fn ring_corners(view: &SpaceView, globe: &Globe) -> [Vec<Corner>; 2] {
    let ecliptic_from_fixed = globe.fixed_from_ecliptic.transpose();
    let angle = |to: DVec3| {
        let own = globe.fixed_from_ecliptic * to;
        (own.y.atan2(own.x), (own.z / own.length()).asin())
    };
    let (eye, _) = angle(view.eye - globe.middle);
    rings::pieces(eye, globe.sun.map(angle)).map(|pieces| {
        let mut corners = Vec::with_capacity(pieces.len() * 6);
        for piece in pieces {
            let on_screen = piece.map(|spot| {
                let out = DVec3::new(spot.angle.cos(), spot.angle.sin(), 0.0) * spot.km;
                let (at, _) = view.find(globe.middle + ecliptic_from_fixed * out / KM_PER_AU)?;
                Some(ring_corner(at, spot))
            });
            if let [Some(a), Some(b), Some(c), Some(d)] = on_screen {
                corners.extend([a, b, c, a, c, d]);
            }
        }
        corners
    })
}

/// A corner of the rings on the screen.
pub fn ring_corner(at: Pos2, spot: rings::Spot) -> Corner {
    let light = (spot.light * 255.0) as u8;
    let along = (spot.km - rings::FROM_KM) / (rings::TO_KM - rings::FROM_KM);
    Corner {
        at,
        on_map: [along as f32, 0.5],
        colour: [light, light, light, 255],
    }
}

/// The rings from the inside out as they look with the eye and the Sun so high over their
/// plane (sines): `pixels` premultiplied colours.
pub fn ring_picture(eye: f64, sun: f64, pixels: usize) -> Vec<[u8; 4]> {
    const LOOKS: usize = 2_048;
    let looks = LOOKS.div_ceil(pixels).max(1);
    (0..pixels)
        .map(|pixel| {
            let mut sum = [0.0; 4];
            for look in 0..looks {
                let at = pixel as f64 + (look as f64 + 0.5) / looks as f64;
                let share = at / pixels as f64;
                let km = rings::FROM_KM + (rings::TO_KM - rings::FROM_KM) * share;
                let ([red, green, blue], stops) = rings::look(km, eye, sun);
                for (sum, value) in sum.iter_mut().zip([red, green, blue, stops * 255.0]) {
                    *sum += value / looks as f64;
                }
            }
            sum.map(|value| value.round() as u8)
        })
        .collect()
}

/// The Sun's map from a picture of its disc whose half width is `share` of its side: its
/// own longitude 0 is the middle of the disc then, `tilt` the latitude there (radians).
/// The far side, which nobody saw, has the colour of the near one.
pub fn sun_map(disc: &image::RgbImage, share: f64, tilt: f64) -> image::RgbImage {
    const SIDE: u32 = 512;
    let side = f64::from(disc.width().min(disc.height()));
    let (sin, cos) = tilt.sin_cos();
    let at = |x: f64, y: f64| {
        let pixel = |at: f64| ((0.5 + at * share) * side).clamp(0.0, side - 1.0) as u32;
        disc.get_pixel(pixel(x), pixel(-y)).0
    };
    // Between the middle and the darker edge.
    let plain = at(0.55, 0.0);
    image::RgbImage::from_fn(2 * SIDE, SIDE, |i, j| {
        let lon = (f64::from(i) + 0.5) / f64::from(2 * SIDE) * std::f64::consts::TAU
            - std::f64::consts::PI;
        let lat = std::f64::consts::FRAC_PI_2
            - (f64::from(j) + 0.5) / f64::from(SIDE) * std::f64::consts::PI;
        let (up, flat) = lat.sin_cos();
        // Towards the Earth, right and up as it saw the disc.
        let ahead = flat * lon.cos();
        let towards = ahead * cos + up * sin;
        let y = up * cos - ahead * sin;
        // The outermost edge has black in it.
        let near = ((towards - 0.12) / 0.2).clamp(0.0, 1.0);
        let seen = if near > 0.0 {
            at(flat * lon.sin(), y)
        } else {
            plain
        };
        // The globe is drawn darker towards its edge: the picture's own darkening goes.
        let lighter = 1.0 / (0.62 + 0.38 * towards.clamp(0.0, 1.0));
        image::Rgb(std::array::from_fn(|channel| {
            let seen = f64::from(seen[channel]) * lighter;
            (seen * near + f64::from(plain[channel]) * (1.0 - near)).min(255.0) as u8
        }))
    })
}

/// The turn from the ecliptic's axes to the Sun's own as it was `days` after its picture
/// was taken: x through the middle of the disc seen from the Earth then.
pub fn sun_turned(earth_then: DVec3, days: f64) -> DMat3 {
    const TURN_DEG_A_DAY: f64 = 14.184_4;
    let pole = sun_pole();
    let first = (earth_then - pole * earth_then.dot(pole)).normalize();
    let fixed = DMat3::from_cols(first, pole.cross(first), pole).transpose();
    DMat3::from_rotation_z(-(TURN_DEG_A_DAY * days).to_radians()) * fixed
}

/// The Sun's north pole on the ecliptic's axes (IAU: 286.13°, 63.87°).
fn sun_pole() -> DVec3 {
    let (sin, cos) = 63.87_f64.to_radians().sin_cos();
    let (east, first) = 286.13_f64.to_radians().sin_cos();
    globecraft_core::orbits::ecliptic_from_celestial() * DVec3::new(cos * first, cos * east, sin)
}

/// The latitude on the Sun that faces the Earth, radians.
pub fn sun_tilt(earth: DVec3) -> f64 {
    earth.normalize().dot(sun_pole()).asin()
}

/// The maps of the worlds as they come with the app (`scripts/world_pictures.py`,
/// `scripts/planet_maps.py`), by the code of the world.
pub fn world_picture(code: &str) -> Option<&'static [u8]> {
    macro_rules! globe {
        ($name:literal) => {
            include_bytes!(concat!("../assets/planets/globes/", $name, ".webp"))
        };
    }
    Some(match code {
        "moon" => include_bytes!("../assets/planets/moon.webp"),
        "mars" => include_bytes!("../assets/planets/mars.webp"),
        "jupiter" => include_bytes!("../assets/planets/jupiter.webp"),
        "saturn" => include_bytes!("../assets/planets/saturn.webp"),
        "earth" => globe!("earth"),
        "mercury" => globe!("mercury"),
        "ceres" => globe!("ceres"),
        "vesta" => globe!("vesta"),
        "io" => globe!("io"),
        "europa" => globe!("europa"),
        "ganymede" => globe!("ganymede"),
        "callisto" => globe!("callisto"),
        "mimas" => globe!("mimas"),
        "enceladus" => globe!("enceladus"),
        "tethys" => globe!("tethys"),
        "dione" => globe!("dione"),
        "rhea" => globe!("rhea"),
        "titan" => globe!("titan"),
        "iapetus" => globe!("iapetus"),
        "uranus" => globe!("uranus"),
        "miranda" => globe!("miranda"),
        "ariel" => globe!("ariel"),
        "umbriel" => globe!("umbriel"),
        "titania" => globe!("titania"),
        "oberon" => globe!("oberon"),
        "neptune" => globe!("neptune"),
        "triton" => globe!("triton"),
        "pluto" => globe!("pluto"),
        "charon" => globe!("charon"),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect() -> Rect {
        Rect::from_min_size(Pos2::ZERO, Vec2::new(1_200.0, 800.0))
    }

    #[test]
    fn the_target_is_in_the_middle_and_the_north_up() {
        let target = DVec3::new(1.0, 0.5, 0.0);
        let view = SpaceView::new(target, 0.1, 30.0, 25.0, rect());
        let (at, far) = view.find(target).unwrap();
        assert!((at - rect().center()).length() < 0.1 && (far - 0.1).abs() < 1e-12);
        let (north, _) = view.find(target + DVec3::Z * 0.01).unwrap();
        assert!(north.y < at.y - 10.0 && (north.x - at.x).abs() < 0.1);
        // Counted round the ecliptic from the first point of Aries, seen from above.
        let above = SpaceView::new(DVec3::ZERO, 5.0, -90.0, 89.9, rect());
        let east = above.find(DVec3::X).unwrap().0;
        assert!(east.x > rect().center().x + 100.0, "{east:?}");
        let through = view.through(at);
        assert!(through.angle_between(target - view.eye) < 1e-6);
        assert!(view.find(view.eye + (view.eye - target)).is_none());
    }

    #[test]
    fn the_suns_spots_stand_where_the_picture_has_them() {
        // A disc with a dark spot right of the middle and above it.
        let disc = image::RgbImage::from_fn(200, 200, |i, j| {
            let spot = (i as i32 - 140).abs() < 6 && (j as i32 - 80).abs() < 6;
            image::Rgb(if spot { [0; 3] } else { [200; 3] })
        });
        let map = sun_map(&disc, 0.471, 0.0);
        let (x, y): (f64, f64) = (40.0 / 94.2, 20.0 / 94.2);
        let (lat, lon) = (y.asin(), (x / y.asin().cos()).asin());
        let i = ((lon / std::f64::consts::TAU + 0.5) * 1_024.0) as u32;
        let j = ((0.5 - lat / std::f64::consts::PI) * 512.0) as u32;
        assert!(map.get_pixel(i, j).0[0] < 40);
        assert!(map.get_pixel(1_024 - i, j).0[0] > 180 && map.get_pixel(0, 256).0[0] > 180);
        // The Sun's pole leans 7.25 degrees from the ecliptic's.
        let most = (0..360).map(|deg| {
            let (sin, cos) = f64::from(deg).to_radians().sin_cos();
            sun_tilt(DVec3::new(cos, sin, 0.0)).to_degrees()
        });
        assert!((most.fold(0.0, f64::max) - 7.25).abs() < 0.1);
        let earth = DVec3::new(0.3, 0.9, 0.0);
        let own = sun_turned(earth, 0.0) * earth;
        assert!(own.x > 0.9 && own.y.abs() < 1e-9);
    }

    #[test]
    fn a_globe_is_as_wide_as_it_looks_and_light_where_the_sun_stands() {
        let globe = Globe {
            middle: DVec3::new(1.0, 0.0, 0.0),
            radius: 1e-4,
            flattening: 0.0,
            fixed_from_ecliptic: DMat3::IDENTITY,
            sun: Some(-DVec3::X),
            tone: [1.0; 3],
            night: 0.0,
        };
        // From the Sun's side.
        let view = SpaceView::new(globe.middle, 5e-4, 180.0, 0.0, rect());
        let mesh = globe_corners(&view, &globe);
        let widest = (mesh.iter())
            .map(|corner| (corner.at - rect().center()).length())
            .fold(0.0, f32::max);
        assert!(
            (widest - view.half_width(1e-4, 5e-4)).abs() < 1.0,
            "{widest}"
        );
        assert!(mesh[0].colour[0] > 250);
        // Longitude 180 faces the Sun here: the map's edge.
        let u = mesh[0].on_map[0].rem_euclid(1.0);
        assert!(!(0.01..=0.99).contains(&u), "{u}");
        let behind = SpaceView::new(globe.middle, 5e-4, 0.0, 0.0, rect());
        let mesh = globe_corners(&behind, &globe);
        assert!(mesh[0].colour[0] < 5);
    }
}
