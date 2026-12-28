//! What the air of each world is made of.
//!
//! Every world is drawn as a globe of the Earth's size (`globecraft_core::body`), so all
//! lengths here are on that globe: a world's own kilometres divided by `Body::scale`,
//! and what is given per kilometre times it. How much light the air takes away along a
//! ray, and so its colours, are those of the world's true size.
use super::{Body, EARTH_RADIUS_KM};

/// An air: molecules, haze or dust, and an absorbing layer.
pub(crate) struct Medium {
    /// Its last traces, this high over the ground.
    pub(super) height_km: f32,
    /// Up to the first height (km) the air before the ground is integrated along the
    /// view (`aerial`), from the second on read from the tables, a mix between.
    pub(super) aerial_fade_km: [f32; 2],
    /// Mountains still show this far past the camera's sea-level horizon.
    pub(super) beyond_horizon_km: f32,
    /// Scattering by molecules per kilometre at the ground for red, green and blue light
    /// (680, 550 and 440 nm); none in the dusty airs.
    pub(super) air: [f32; 3],
    /// Scattering by haze or dust per kilometre at the ground, and what it takes away in
    /// all (scattered and absorbed).
    pub(super) haze: [f32; 3],
    pub(super) haze_extinction: [f32; 3],
    /// What the absorbing layer (the Earth's ozone) takes away at its centre.
    pub(super) layer: [f32; 3],
    /// Molecules and haze (against the ground) and the layer (against its centre) at a
    /// height.
    pub(super) densities: fn(f32) -> (f32, f32, f32),
    /// Dust that scatters each colour its own way: red, green and blue. Without it the
    /// haze scatters all alike, as the Earth's.
    pub(crate) dust: Option<[Lobes; 3]>,
    /// The share of light its ground sends back.
    pub(super) ground: [f32; 3],
    /// How bright its light is drawn against the Earth's: the sunlight that reaches the
    /// world, and how far a camera there opens.
    pub(super) light: f32,
    /// The tint of the light for an eye adapted to twilight.
    pub(super) twilight: [f32; 3],
    /// The colour of the sky's light on the ground, at dusk and by day.
    pub(super) sky_light: [[f32; 3]; 2],
    /// How much of the air is drawn over the ground straight below, seen from space.
    pub(crate) nadir_share: f32,
}

/// `Medium::aerial_fade_km` for another world, whose air ends at `height_km`: nearly all
/// of it. Mars' volcanoes stand 40 km high in the globe's measure and hide the horizon
/// from a camera far above the Earth's heights; there the tables drew a hatched band over
/// them (Ascraeus Mons, Julien, 28 Dec 2026).
const fn high_fade(height_km: f32) -> [f32; 2] {
    [height_km * 0.7, height_km * 0.95]
}

/// `Medium::beyond_horizon_km` for another world: 40 km high ground's own horizon.
const HIGH_BEYOND_KM: f32 = 720.0;

/// Where dust scatters light to: `near` of it in a lobe of `near_forward` round the
/// light's own direction, `wide` in one of `wide_forward` (Henyey-Greenstein each), the
/// rest evenly.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Lobes {
    pub(crate) near: f32,
    pub(crate) wide: f32,
    pub(crate) near_forward: f32,
    pub(crate) wide_forward: f32,
}

impl Lobes {
    /// The share of the light scattered into a direction, per steradian, by the cosine
    /// `nu` between it and the light's (`lobes` in the shader).
    pub(super) fn at(self, nu: f32) -> f32 {
        const SPHERE: f32 = 4.0 * std::f32::consts::PI;
        let lobe = |forward: f32| {
            let spread = (1.0 + forward * forward - 2.0 * forward * nu).max(1e-6);
            (1.0 - forward * forward) / (spread * spread.sqrt())
        };
        (self.near * lobe(self.near_forward)
            + self.wide * lobe(self.wide_forward)
            + (1.0 - self.near - self.wide))
            / SPHERE
    }
}

pub(crate) static EARTH: Medium = Medium {
    height_km: super::HEIGHT_KM,
    aerial_fade_km: super::AERIAL_FADE_KM,
    beyond_horizon_km: 250.0,
    air: super::RAYLEIGH_SCATTERING_PER_KM,
    haze: [super::MIE_SCATTERING_PER_KM; 3],
    haze_extinction: [super::MIE_EXTINCTION_PER_KM; 3],
    layer: super::OZONE_ABSORPTION_PER_KM,
    densities: super::densities,
    dust: None,
    ground: [super::GROUND_ALBEDO; 3],
    light: 1.0,
    twilight: super::BLUE_HOUR,
    sky_light: [crate::tuning::TWILIGHT_SKY, crate::tuning::DAY_SKY],
    nadir_share: super::NADIR_HAZE_SHARE,
};

/// Mars' radius against the Earth's (`Body::scale`).
const MARS: f32 = (3_389.5 / EARTH_RADIUS_KM) as f32;
/// The dust of a clear season against the table's 0.16 of optical depth: 0.32.
const MARS_DUST: f32 = 2.0;
/// 1.52 times as far from the Sun as the Earth it has 0.43 of its light, for a camera
/// opened a little more.
const MARS_LIGHT: f32 = 0.5;

/// Mars: dust alone (its thin carbon dioxide scatters a hundredth as much). Round the
/// sun the grains, a few wavelengths large, bend blue light into a narrow glow while
/// red spreads wide, and they swallow blue: a butter-coloured sky with a blue sunset.
///
/// From the German Aerospace Center's Mie tables for CosmoScout VR (Schneegans et al.
/// 2024, "Physically Based Real-Time Rendering of Atmospheres using Mie Theory", CC0):
/// `mars_cosmoscout_aerosols_cinematic`, its phase function fitted to within 7 %.
static MARS_AIR: Medium = Medium {
    height_km: 80.0 / MARS,
    aerial_fade_km: high_fade(80.0 / MARS),
    beyond_horizon_km: HIGH_BEYOND_KM,
    air: [0.0; 3],
    haze: [
        3.136e-2 * MARS_DUST * MARS,
        2.561e-2 * MARS_DUST * MARS,
        1.993e-2 * MARS_DUST * MARS,
    ],
    haze_extinction: [
        3.280e-2 * MARS_DUST * MARS,
        3.180e-2 * MARS_DUST * MARS,
        3.051e-2 * MARS_DUST * MARS,
    ],
    layer: [0.0; 3],
    densities: |height_km| {
        // Dust well mixed low down that ends quickly above (after Conrath).
        let mixed = |scale_km: f32| (1.0 - (height_km * MARS / scale_km).exp()).exp();
        (0.0, 0.75 * mixed(4.0) + 0.25 * mixed(20.0), 0.0)
    },
    dust: Some([
        Lobes {
            near: 0.0976,
            wide: 0.0962,
            near_forward: 0.9165,
            wide_forward: 0.7018,
        },
        Lobes {
            near: 0.1332,
            wide: 0.0673,
            near_forward: 0.9249,
            wide_forward: 0.5780,
        },
        Lobes {
            near: 0.1595,
            wide: 0.0457,
            near_forward: 0.9395,
            wide_forward: 0.4063,
        },
    ]),
    // Bright, rusty plains (Bell et al. 2004, Pancam).
    ground: [0.32, 0.15, 0.07],
    light: MARS_LIGHT,
    twilight: [1.0; 3],
    sky_light: [[1.08, 1.0, 0.86], [1.12, 1.0, 0.80]],
    nadir_share: 0.15,
};

/// What dust or haze scatters or takes away per kilometre of the drawn globe, from its
/// optical depth straight down, the kilometres of air that hold it at the ground's
/// density, and the world's scale.
const fn per_km(depth: [f32; 3], column_km: f32, scale: f32) -> [f32; 3] {
    let each = scale / column_km;
    [depth[0] * each, depth[1] * each, depth[2] * each]
}
const fn both(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] * b[0], a[1] * b[1], a[2] * b[2]]
}

/// Venus' radius against the Earth's.
const VENUS: f32 = (6_051.8 / EARTH_RADIUS_KM) as f32;
/// Its clouds, a twentieth as deep as they are: at their true depth of about 25 no sunlight
/// would be left in this model, which follows light a few bounces at full strength.
const VENUS_DEPTH: [f32; 3] = [1.3, 1.6, 2.1];
const VENUS_ALBEDO: [f32; 3] = [0.99, 0.93, 0.72];
/// Venus, an approximation: a deck of cloud from 48 to 70 km that swallows blue, and
/// thin haze below, for the orange light that Venera saw on the ground. From space only
/// the limb shows it, so the radar map stays in sight.
static VENUS_AIR: Medium = Medium {
    height_km: 95.0 / VENUS,
    aerial_fade_km: high_fade(95.0 / VENUS),
    beyond_horizon_km: HIGH_BEYOND_KM,
    air: [0.0; 3],
    haze: both(per_km(VENUS_DEPTH, 32.0, VENUS), VENUS_ALBEDO),
    haze_extinction: per_km(VENUS_DEPTH, 32.0, VENUS),
    layer: [0.0; 3],
    densities: |height_km| {
        let height = height_km * VENUS;
        let deck = if height > 65.0 {
            ((65.0 - height) / 5.0).exp()
        } else {
            0.1 + 0.9 * super::smoothstep((height - 42.0) / 8.0)
        };
        (0.0, deck, 0.0)
    },
    dust: Some([EVEN_HAZE; 3]),
    ground: [0.2, 0.12, 0.06],
    light: 1.0,
    twilight: [0.4; 3],
    sky_light: [[1.2, 1.0, 0.6], [1.2, 1.0, 0.65]],
    nadir_share: 0.02,
};
/// Fine haze and cloud drops: most light goes on ahead.
const EVEN_HAZE: Lobes = Lobes {
    near: 0.1,
    wide: 0.6,
    near_forward: 0.85,
    wide_forward: 0.55,
};

/// Titan's radius against the Earth's.
const TITAN: f32 = (2_574.7 / EARTH_RADIUS_KM) as f32;
const TITAN_DEPTH: [f32; 3] = [1.3, 2.0, 3.2];
const TITAN_ALBEDO: [f32; 3] = [0.97, 0.89, 0.66];
/// Titan: orange haze, even below 80 km and thinning above with a scale height of 65 km,
/// after the Huygens probe (Tomasko et al. 2008); half as deep as measured, so that a low
/// sun still lights it, and its colours rounded. The map (infrared) stays in sight from
/// space.
static TITAN_AIR: Medium = Medium {
    height_km: 450.0 / TITAN,
    aerial_fade_km: high_fade(450.0 / TITAN),
    beyond_horizon_km: HIGH_BEYOND_KM,
    air: [0.0; 3],
    haze: both(per_km(TITAN_DEPTH, 145.0, TITAN), TITAN_ALBEDO),
    haze_extinction: per_km(TITAN_DEPTH, 145.0, TITAN),
    layer: [0.0; 3],
    densities: |height_km| {
        let above = (height_km * TITAN - 80.0).max(0.0);
        (0.0, (-above / 65.0).exp(), 0.0)
    },
    dust: Some([EVEN_HAZE; 3]),
    ground: [0.2, 0.13, 0.08],
    light: 0.6,
    twilight: [0.5; 3],
    sky_light: [[1.4, 0.95, 0.45], [1.35, 0.97, 0.5]],
    nadir_share: 0.02,
};

/// Pluto's radius against the Earth's.
const PLUTO: f32 = (1_188.3 / EARTH_RADIUS_KM) as f32;
const PLUTO_DEPTH: [f32; 3] = [0.007, 0.010, 0.014];
/// Pluto: a thin blue haze, 0.013 deep with a scale height of 50 km, that sends most
/// light ahead (New Horizons; Gladstone et al. 2016). The eye adapts little to its dusk,
/// so the stars stay out.
static PLUTO_AIR: Medium = Medium {
    height_km: 260.0 / PLUTO,
    aerial_fade_km: high_fade(260.0 / PLUTO),
    beyond_horizon_km: HIGH_BEYOND_KM,
    air: [0.0; 3],
    haze: per_km(PLUTO_DEPTH, 50.0, PLUTO),
    haze_extinction: per_km(PLUTO_DEPTH, 50.0, PLUTO),
    layer: [0.0; 3],
    densities: |height_km| (0.0, (-height_km * PLUTO / 50.0).exp(), 0.0),
    dust: Some([EVEN_HAZE; 3]),
    ground: [0.5, 0.45, 0.4],
    light: 0.6,
    twilight: [0.12; 3],
    sky_light: [[0.97, 1.0, 1.05]; 2],
    nadir_share: 1.0,
};

/// The air of `body`, if it has one that shows.
pub(super) fn of(body: Body) -> Option<&'static Medium> {
    match body {
        Body::Earth => Some(&EARTH),
        Body::Venus => Some(&VENUS_AIR),
        Body::Mars => Some(&MARS_AIR),
        Body::Titan => Some(&TITAN_AIR),
        Body::Pluto => Some(&PLUTO_AIR),
        _ => None,
    }
}
