//! How a face is coloured and lit: the imagery's tones and the sun.
use super::*;

/// What the ground gives back of the sky's light to a face over it.
const FROM_THE_GROUND: f32 = 0.35;

/// Whether a ring of (latitude, longitude) runs anticlockwise seen from above.
pub(in crate::live_layers) fn anticlockwise(ring: &[(f64, f64)]) -> bool {
    let mut sum = 0.0;
    for (index, &(lat0, lon0)) in ring.iter().enumerate() {
        let (lat1, lon1) = ring[(index + 1) % ring.len()];
        sum += lon0 * lat1 - lon1 * lat0;
    }
    sum > 0.0
}

/// A mapped colour taken `MAPPED_COLOUR_SHARE` of the way from `default`, and
/// lightened to `MIN_LUMINANCE`.
pub(in crate::live_layers) fn toned(default: [f32; 3], mapped: [u8; 3]) -> [f32; 3] {
    let colour: [f32; 3] = std::array::from_fn(|channel| {
        let mapped = f32::from(mapped[channel]) / 255.0;
        default[channel] + (mapped - default[channel]) * MAPPED_COLOUR_SHARE
    });
    lifted(colour, MIN_LUMINANCE)
}

/// `colour` lightened to at least `min_luminance`.
pub(in crate::live_layers) fn lifted(colour: [f32; 3], min_luminance: f32) -> [f32; 3] {
    let luminance = 0.2126 * colour[0] + 0.7152 * colour[1] + 0.0722 * colour[2];
    let lift = (min_luminance - luminance).max(0.0);
    colour.map(|channel| (channel + lift).min(1.0))
}

pub(in crate::live_layers) fn colour(base: [f32; 3], light: [f32; 3], alpha: u8) -> [u8; 4] {
    let [r, g, b] = std::array::from_fn(|i| (base[i] * light[i] * 255.0).clamp(0.0, 255.0) as u8);
    [r, g, b, alpha]
}

/// How a block is lit: with the sun as the ground is (`pixel::Daylight`, the sky's
/// light and the sun's apart, so walls facing a low sun glow and the others go
/// blue), without it from a fixed light.
pub(in crate::live_layers) struct Light {
    direction: DVec3,
    sun: Option<(crate::pixel::Daylight, glam::Vec4)>,
}

impl Light {
    /// The light on a block whose top stands `top` (Earth radii) over the sea: the top
    /// sees the sun a little before the ground does (`Daylight::raised`).
    pub(in crate::live_layers) fn at(sun: Option<DVec3>, up: DVec3, top: f64) -> Self {
        match sun {
            Some(sun) => {
                let cosine = up.dot(sun);
                Self {
                    direction: sun,
                    sun: Some((
                        // Blocks are drawn only close to the ground: the eye is
                        // adapted as it is there.
                        crate::pixel::Daylight::at(cosine, 1.0).raised((2.0 * top.max(0.0)).sqrt()),
                        crate::atmosphere::ground_sunlight(cosine as f32),
                    )),
                }
            }
            None => {
                let east = DVec3::Z.cross(up).normalize_or(DVec3::X);
                let north = up.cross(east);
                let [e, n, u] = UNLIT_LIGHT;
                Self {
                    direction: (east * e + north * n + up * u).normalize(),
                    sun: None,
                }
            }
        }
    }
    /// Whether the sun's own light comes in (not only the sky's).
    pub(in crate::live_layers) fn has_sun(&self) -> bool {
        self.sun.is_some_and(|(daylight, _)| daylight.direct > 0.0)
    }
    /// The light on a face with this outward normal (`up` for a roof), `seen` the
    /// share of the sun other blocks leave it.
    pub(in crate::live_layers) fn on(&self, normal: DVec3, up: DVec3, seen: f32) -> [f32; 3] {
        let cosine = normal.dot(self.direction);
        match self.sun {
            Some((daylight, tint)) => {
                // A wall sees half the sky; the sky's light is mostly from above.
                // What looks down (a tree's crown over one who walks) has the ground's
                // back: black, it was a hole in the sky.
                let sky = ((0.5 + 0.5 * normal.dot(up)) as f32).max(FROM_THE_GROUND);
                daylight
                    .light(tint, cosine as f32, seen, sky)
                    .truncate()
                    .to_array()
            }
            None => [AMBIENT + DIRECT * cosine.max(0.0) as f32; 3],
        }
    }
    /// The light on imagery of a roof, which shows the sun of its own day already: the
    /// ground's under the same sun (none without it).
    pub(in crate::live_layers) fn on_imagery(&self, seen: f32) -> [f32; 3] {
        self.sun.map_or([1.0; 3], |(daylight, tint)| {
            daylight
                .light(tint, daylight.flat_cosine, seen, 1.0)
                .truncate()
                .to_array()
        })
    }
}
