//! How the Moon and the planets are turned, how large they are, and where the planets'
//! larger moons stand: what their discs show drawn near.
//!
//! The rotations are those of the IAU (Archinal et al. 2018), the short terms left out for
//! all but the Moon. The moons' orbits are ellipses that turn, fitted to JPL Horizons over
//! 2005 to 2045 (`scripts/moon_orbits.py`): within 0.2 degrees of their way round.
use crate::celestial::SkyBodyKind;
use glam::{DMat3, DVec3};
use std::f64::consts::FRAC_PI_2;

const DAYS_A_CENTURY: f64 = 36_525.0;

/// Its radii at the equator and to the poles, km.
pub fn radii_km(body: SkyBodyKind) -> (f64, f64) {
    match body {
        SkyBodyKind::Moon => (1_737.4, 1_737.4),
        SkyBodyKind::Mercury => (2_440.5, 2_438.3),
        SkyBodyKind::Venus => (6_051.8, 6_051.8),
        SkyBodyKind::Mars => (3_396.2, 3_376.2),
        SkyBodyKind::Jupiter => (71_492.0, 66_854.0),
        SkyBodyKind::Saturn => (60_268.0, 54_364.0),
        SkyBodyKind::Uranus => (25_559.0, 24_973.0),
        SkyBodyKind::Neptune => (24_764.0, 24_341.0),
    }
}

/// The turn from the celestial (J2000) axes to a body's own, `days` (TT) after J2000: x
/// through its prime meridian on the equator, z through its north pole. Jupiter's prime
/// meridian is that of System II, with which its clouds and the Great Red Spot turn.
pub fn body_from_celestial(body: SkyBodyKind, days: f64) -> DMat3 {
    let t = days / DAYS_A_CENTURY;
    // The pole's right ascension and declination, and how far it has turned.
    let (ascension, declination, turned) = match body {
        SkyBodyKind::Moon => moon_turned(days),
        SkyBodyKind::Mercury => (
            281.0103 - 0.0328 * t,
            61.4155 - 0.0049 * t,
            329.5988 + 6.138_510_8 * days,
        ),
        SkyBodyKind::Venus => (272.76, 67.16, 160.20 - 1.481_368_8 * days),
        SkyBodyKind::Mars => (
            317.681_43 - 0.1061 * t,
            52.886_50 - 0.0609 * t,
            176.630 + 350.891_982_26 * days,
        ),
        SkyBodyKind::Jupiter => (
            268.056_595 - 0.006_499 * t,
            64.495_303 + 0.002_413 * t,
            43.3 + 870.270 * days,
        ),
        SkyBodyKind::Saturn => (
            40.589 - 0.036 * t,
            83.537 - 0.004 * t,
            38.90 + 810.793_902_4 * days,
        ),
        SkyBodyKind::Uranus => (257.311, -15.175, 203.81 - 501.160_092_8 * days),
        SkyBodyKind::Neptune => {
            let (sin, cos) = (357.85 + 52.316 * t).to_radians().sin_cos();
            (
                299.36 + 0.70 * sin,
                43.46 - 0.51 * cos,
                249.978 + 541.139_775_7 * days - 0.48 * sin,
            )
        }
    };
    DMat3::from_rotation_z(-turned.to_radians())
        * DMat3::from_rotation_x(-(FRAC_PI_2 - declination.to_radians()))
        * DMat3::from_rotation_z(-(FRAC_PI_2 + ascension.to_radians()))
}

/// The Moon's pole and turn with its nodding, by thirteen angles of its orbit.
fn moon_turned(days: f64) -> (f64, f64, f64) {
    const ANGLES: [(f64, f64); 13] = [
        (125.045, -0.052_992_1),
        (250.089, -0.105_984_2),
        (260.008, 13.012_000_9),
        (176.625, 13.340_715_4),
        (357.529, 0.985_600_3),
        (311.589, 26.405_708_4),
        (134.963, 13.064_993_0),
        (276.617, 0.328_714_6),
        (34.226, 1.748_487_7),
        (15.134, -0.158_976_3),
        (119.743, 0.003_609_6),
        (239.961, 0.164_357_3),
        (25.053, 12.959_008_8),
    ];
    const ASCENSION: [f64; 13] = [
        -3.8787, -0.1204, 0.0700, -0.0172, 0.0, 0.0072, 0.0, 0.0, 0.0, -0.0052, 0.0, 0.0, 0.0043,
    ];
    const DECLINATION: [f64; 13] = [
        1.5419, 0.0239, -0.0278, 0.0068, 0.0, -0.0029, 0.0009, 0.0, 0.0, 0.0008, 0.0, 0.0, -0.0009,
    ];
    const TURNED: [f64; 13] = [
        3.5610, 0.1208, -0.0642, 0.0158, 0.0252, -0.0066, -0.0047, -0.0046, 0.0028, 0.0052, 0.0040,
        0.0019, -0.0044,
    ];
    let t = days / DAYS_A_CENTURY;
    let mut turned = (
        269.9949 + 0.0031 * t,
        66.5392 + 0.0130 * t,
        38.3213 + 13.176_358_15 * days - 1.4e-12 * days * days,
    );
    for (n, (start, a_day)) in ANGLES.into_iter().enumerate() {
        let (sin, cos) = (start + a_day * days).to_radians().sin_cos();
        turned.0 += ASCENSION[n] * sin;
        turned.1 += DECLINATION[n] * cos;
        turned.2 += TURNED[n] * sin;
    }
    turned
}

/// The Great Red Spot's place in System II, degrees west: 91 on 1 June 2026, drifting 1.75
/// a month (Sky & Telescope); some years off it is a guess.
pub fn great_red_spot_west_deg(days: f64) -> f64 {
    const TOLD_ON: f64 = 9_647.5;
    91.0 + 1.75 * 12.0 / 365.25 * (days - TOLD_ON)
}

/// A planet's moon.
#[derive(Clone, Copy, Debug)]
pub struct Moon {
    /// Its international name.
    pub name: &'static str,
    pub planet: SkyBodyKind,
    pub radius_km: f64,
    /// Its magnitude at 1 au from the Sun and from the Earth.
    pub brightness: f64,
    orbit: Orbit,
}

/// An ellipse round a planet that turns; angles in radians, times in days from J2000.
#[derive(Clone, Copy, Debug)]
struct Orbit {
    wide_km: f64,
    /// The mean longitude, how it grows, and how it sways: by how much, how fast, from where.
    longitude: f64,
    motion: f64,
    sways: &'static [(f64, f64, f64)],
    periapsis: f64,
    periapsis_moves: f64,
    eccentricity: f64,
    tilt: f64,
    node: f64,
    node_moves: f64,
    /// Right ascension and declination of the pole its plane turns about.
    pole: (f64, f64),
}

impl Moon {
    /// How long it goes round its planet, days.
    pub fn period_days(&self) -> f64 {
        std::f64::consts::TAU / self.orbit.motion.abs()
    }

    /// Its place from its planet's middle on the celestial (J2000) axes, km, `days` (TT)
    /// after J2000.
    pub fn position_km(&self, days: f64) -> DVec3 {
        let orbit = &self.orbit;
        let sway: f64 = (orbit.sways.iter())
            .map(|(far, fast, from)| far * (fast * days + from).sin())
            .sum();
        let longitude = orbit.longitude + orbit.motion * days + sway;
        let periapsis = orbit.periapsis + orbit.periapsis_moves * days;
        let mean = longitude - periapsis;
        let e = orbit.eccentricity;
        let mut eccentric = mean + e * mean.sin();
        for _ in 0..4 {
            eccentric -= (eccentric - e * eccentric.sin() - mean) / (1.0 - e * eccentric.cos());
        }
        let (sin, cos) = (eccentric / 2.0).sin_cos();
        let round = 2.0 * ((1.0 + e).sqrt() * sin).atan2((1.0 - e).sqrt() * cos);
        let far = orbit.wide_km * (1.0 - e * eccentric.cos());
        let node = orbit.node + orbit.node_moves * days;
        let in_plane = DVec3::new(far, 0.0, 0.0);
        let (ascension, declination) = orbit.pole;
        DMat3::from_rotation_z(FRAC_PI_2 + ascension)
            * DMat3::from_rotation_x(FRAC_PI_2 - declination)
            * DMat3::from_rotation_z(node)
            * DMat3::from_rotation_x(orbit.tilt)
            * DMat3::from_rotation_z(round + periapsis - node)
            * in_plane
    }
}

/// The planets' larger moons, each planet's from the inside out; new ones come last, for
/// their texts are named by their places.
#[allow(clippy::excessive_precision, clippy::unreadable_literal)]
pub const MOONS: [Moon; 21] = [
    Moon {
        name: "Io",
        planet: SkyBodyKind::Jupiter,
        radius_km: 1821.6,
        brightness: -1.68,
        orbit: Orbit {
            wide_km: 421765.7,
            longitude: 0.3480690984,
            motion: 3.551552312502017,
            periapsis: 0.8559583438,
            eccentricity: 0.004127162137,
            periapsis_moves: -0.01290684783,
            tilt: 0.0006247847705,
            node: -1.760746481,
            node_moves: -0.002314982757,
            pole: (-1.604608555, 1.125660746),
            sways: &[(0.000196898484, 0.01360085055, -1.520782492)],
        },
    },
    Moon {
        name: "Europa",
        planet: SkyBodyKind::Jupiter,
        radius_km: 1560.8,
        brightness: -1.41,
        orbit: Orbit {
            wide_km: 671060.9,
            longitude: -2.539518172,
            motion: 1.769322719420595,
            periapsis: -2.28489832,
            eccentricity: 0.009304522265,
            periapsis_moves: -0.0129069269,
            tilt: 0.008099528586,
            node: -3.050558054,
            node_moves: -0.0005708599582,
            pole: (-1.604550659, 1.125487072),
            sways: &[
                (0.001166523581, 0.01299468511, -2.054260735),
                (0.0002913886118, 0.01353151115, -0.9738468789),
                (0.0001764482794, 0.00142534858, -2.552085102),
            ],
        },
    },
    Moon {
        name: "Ganymede",
        planet: SkyBodyKind::Jupiter,
        radius_km: 2631.2,
        brightness: -2.09,
        orbit: Orbit {
            wide_km: 1070429.7,
            longitude: -2.413188019,
            motion: 0.8782079232330583,
            periapsis: -1.271115682,
            eccentricity: 0.001959636538,
            periapsis_moves: 9.613819277e-05,
            tilt: 0.003046419737,
            node: 1.200699434,
            node_moves: -0.0001419943533,
            pole: (-1.603787038, 1.126415794),
            sways: &[
                (0.0002315372798, 0.001455502274, -2.841309282),
                (0.0002222149518, 0.01302139168, 0.862989354),
            ],
        },
    },
    Moon {
        name: "Callisto",
        planet: SkyBodyKind::Jupiter,
        radius_km: 2410.3,
        brightness: -1.05,
        orbit: Orbit {
            wide_km: 1882744.1,
            longitude: 1.402625272,
            motion: 0.37648623933003555,
            periapsis: -0.09780829442,
            eccentricity: 0.007259443221,
            periapsis_moves: 3.090045861e-05,
            tilt: 0.00394075871,
            node: -1.342389794,
            node_moves: -2.960274016e-05,
            pole: (-1.592995796, 1.129963683),
            sways: &[(0.0005611293037, 0.001454628403, -2.835295431)],
        },
    },
    Moon {
        name: "Mimas",
        planet: SkyBodyKind::Saturn,
        radius_km: 198.2,
        brightness: 3.3,
        orbit: Orbit {
            wide_km: 185535.6,
            longitude: 2.718352081,
            motion: 6.667061826380157,
            periapsis: 2.540068489,
            eccentricity: 0.01966067398,
            periapsis_moves: 0.0174693236,
            tilt: 0.02745556619,
            node: 3.020622098,
            node_moves: -0.01744441158,
            pole: (0.7081486582, 1.457983538),
            sways: &[
                (0.6936073081, 0.0002650918628, 2.253163442),
                (0.02655331248, 0.0006155267524, 2.158930515),
                (0.002649334516, 0.02791367382, -1.67254085),
                (0.0006010803021, 0.02745246982, 1.036561389),
            ],
        },
    },
    Moon {
        name: "Enceladus",
        planet: SkyBodyKind::Saturn,
        radius_km: 252.1,
        brightness: 2.2,
        orbit: Orbit {
            wide_km: 238035.8,
            longitude: -3.101779469,
            motion: 4.585536665348626,
            periapsis: 2.991524026,
            eccentricity: 0.004746741189,
            periapsis_moves: 0.005898876661,
            tilt: 0.0001433316382,
            node: -0.2631697604,
            node_moves: -0.007279542994,
            pole: (0.7080965616, 1.45798736),
            sways: &[
                (0.004560270368, 0.001555013248, 1.303753001),
                (0.003282737577, 0.00442906843, -0.7637447988),
            ],
        },
    },
    Moon {
        name: "Tethys",
        planet: SkyBodyKind::Saturn,
        radius_km: 531.1,
        brightness: 0.7,
        orbit: Orbit {
            wide_km: 294673.3,
            longitude: -3.00749072,
            motion: 3.328306317770414,
            periapsis: -0.9140646283,
            eccentricity: 0.0001407792051,
            periapsis_moves: 0.003450169655,
            tilt: 0.01904581791,
            node: -1.74784212,
            node_moves: -0.003453102114,
            pole: (0.7079466862, 1.45799532),
            sways: &[(0.05001922854, 0.0001994221433, -0.2901653376)],
        },
    },
    Moon {
        name: "Dione",
        planet: SkyBodyKind::Saturn,
        radius_km: 561.4,
        brightness: 0.88,
        orbit: Orbit {
            wide_km: 377415.3,
            longitude: 3.088839142,
            motion: 2.295717617537628,
            periapsis: -2.526392349,
            eccentricity: 0.002188523942,
            periapsis_moves: 0.00146994379,
            tilt: 0.0004795382251,
            node: -1.272080987,
            node_moves: -0.001463914203,
            pole: (0.7073237889, 1.45802713),
            sways: &[
                (0.0003542722875, 0.001571619008, -1.953883093),
                (0.0002573104417, 0.004427314364, 2.399353486),
            ],
        },
    },
    Moon {
        name: "Rhea",
        planet: SkyBodyKind::Saturn,
        radius_km: 763.5,
        brightness: 0.16,
        orbit: Orbit {
            wide_km: 527067.7,
            longitude: 0.9155019756,
            motion: 1.3908536784454562,
            periapsis: -2.714202096,
            eccentricity: 0.0009644129047,
            periapsis_moves: 2.52832922e-05,
            tilt: 0.005831914245,
            node: -0.1523201967,
            node_moves: -0.0004806959961,
            pole: (0.7035574993, 1.458209101),
            sways: &[],
        },
    },
    Moon {
        name: "Titan",
        planet: SkyBodyKind::Saturn,
        radius_km: 2574.7,
        brightness: -1.28,
        orbit: Orbit {
            wide_km: 1221865.1,
            longitude: 0.1814188404,
            motion: 0.3940425702875184,
            periapsis: -2.673630266,
            eccentricity: 0.02869798804,
            periapsis_moves: 2.479600043e-05,
            tilt: 0.006399001624,
            node: -3.110481571,
            node_moves: 2.041069271e-05,
            pole: (0.6586668393, 1.453903364),
            sways: &[
                (0.0002153930981, 0.001165353319, -1.082604362),
                (0.000186767786, 0.0005906429659, 2.361668866),
            ],
        },
    },
    Moon {
        name: "Iapetus",
        planet: SkyBodyKind::Saturn,
        radius_km: 734.3,
        brightness: 1.6,
        orbit: Orbit {
            wide_km: 3560843.8,
            longitude: 2.904252741,
            motion: 0.0792021708674507,
            periapsis: -0.7406727261,
            eccentricity: 0.02844197337,
            periapsis_moves: 4.830105741e-06,
            tilt: 0.04636636282,
            node: -2.615598326,
            node_moves: 1.584778223e-05,
            pole: (-0.6375876668, 1.270107813),
            sways: &[
                (0.001147841281, 0.0005419172586, 2.795091728),
                (0.00077837505, 0.0780395021, 2.150035527),
                (0.0003054237082, 0.001239506115, -0.6215386038),
            ],
        },
    },
    Moon {
        name: "Miranda",
        planet: SkyBodyKind::Uranus,
        radius_km: 235.8,
        brightness: 3.6,
        orbit: Orbit {
            wide_km: 129848.1,
            longitude: -0.5461886888,
            motion: 4.445190566637363,
            periapsis: -1.830947009,
            eccentricity: 0.001367226602,
            periapsis_moves: 0.0009587650288,
            tilt: 0.07726625334,
            node: 1.760185185,
            node_moves: -0.0009671311018,
            pole: (1.349366925, 0.2647976449),
            sways: &[
                (0.02503241838, 0.001370391796, -0.7257328938),
                (0.003099558782, 0.002741928191, -1.462268733),
                (0.0003159470755, 0.00410634474, 1.026210602),
                (0.0002975902513, 0.1548777685, 1.194420371),
            ],
        },
    },
    Moon {
        name: "Ariel",
        planet: SkyBodyKind::Uranus,
        radius_km: 578.9,
        brightness: 1.45,
        orbit: Orbit {
            wide_km: 190929.4,
            longitude: -2.737947932,
            motion: 2.49295235510683,
            periapsis: 0.2746740589,
            eccentricity: 0.0007426432245,
            periapsis_moves: 0.0004221389119,
            tilt: 0.0002232503568,
            node: -1.186162323,
            node_moves: -0.001004724234,
            pole: (1.349530831, 0.2648430031),
            sways: &[
                (0.001723766887, 0.001371228517, 2.403148753),
                (0.0002031005403, 0.002742897464, 1.652459615),
            ],
        },
    },
    Moon {
        name: "Umbriel",
        planet: SkyBodyKind::Uranus,
        radius_km: 584.7,
        brightness: 2.1,
        orbit: Orbit {
            wide_km: 265981.4,
            longitude: -1.89820839,
            motion: 1.5161478765596434,
            periapsis: -0.2722876262,
            eccentricity: 0.003813857876,
            periapsis_moves: 0.00015047694,
            tilt: 0.001270617367,
            node: -2.882465285,
            node_moves: -0.0001413907594,
            pole: (1.349510387, 0.2645375793),
            sways: &[
                (0.0005702210333, 0.001386548682, -0.885418811),
                (0.0001555313199, 0.07285531456, 0.6654291591),
            ],
        },
    },
    Moon {
        name: "Titania",
        planet: SkyBodyKind::Uranus,
        radius_km: 788.4,
        brightness: 1.02,
        orbit: Orbit {
            wide_km: 436281.2,
            longitude: -1.369174684,
            motion: 0.7217183487713524,
            periapsis: -2.35533797,
            eccentricity: 0.001606524211,
            periapsis_moves: 6.692759503e-05,
            tilt: 0.0007800060618,
            node: -0.9916742008,
            node_moves: -0.0001524567042,
            pole: (1.34981753, 0.2634954628),
            sways: &[
                (0.0003900852223, 0.2550263192, 1.901276269),
                (0.0001819018383, 0.04346204364, 2.345723277),
                (0.0001768835269, 0.0004392407037, 1.423188279),
            ],
        },
    },
    Moon {
        name: "Oberon",
        planet: SkyBodyKind::Uranus,
        radius_km: 761.4,
        brightness: 1.23,
        orbit: Orbit {
            wide_km: 583448.6,
            longitude: -0.1308271832,
            motion: 0.46669201435153795,
            periapsis: 3.002122765,
            eccentricity: 0.001534608169,
            periapsis_moves: 3.982720716e-05,
            tilt: 0.004682381809,
            node: -2.921761138,
            node_moves: 2.172324181e-05,
            pole: (1.352735327, 0.257454582),
            sways: &[
                (0.0004468370978, 0.2550273605, -1.25144095),
                (0.0002959653081, 0.0004162466067, 1.665658351),
                (0.0001629788006, 0.04345845289, -0.759934112),
            ],
        },
    },
    Moon {
        name: "Triton",
        planet: SkyBodyKind::Neptune,
        radius_km: 1353.4,
        brightness: -1.24,
        orbit: Orbit {
            wide_km: 354759.1,
            longitude: 1.060230145,
            motion: 1.0691408923068109,
            periapsis: 1.383942547,
            eccentricity: 0.0001265267489,
            periapsis_moves: 1.945790018e-05,
            tilt: 0.4029578874,
            node: -3.102964148,
            node_moves: -2.511495994e-05,
            pole: (2.083782308, -0.7570234333),
            sways: &[],
        },
    },
    Moon {
        name: "Phobos",
        planet: SkyBodyKind::Mars,
        radius_km: 11.1,
        brightness: 11.8,
        orbit: Orbit {
            wide_km: 9374.9,
            longitude: -2.486664066,
            motion: 19.702060680627397,
            periapsis: 0.447072559,
            eccentricity: 0.01512259339,
            periapsis_moves: 0.007595427485,
            tilt: 0.01876617796,
            node: 2.953386809,
            node_moves: -0.007606050451,
            pole: (-0.7392539011, 0.9228883867),
            sways: &[(0.05352084115, 7.932316287e-05, -2.278574962)],
        },
    },
    Moon {
        name: "Deimos",
        planet: SkyBodyKind::Mars,
        radius_km: 6.2,
        brightness: 12.89,
        orbit: Orbit {
            wide_km: 23457.5,
            longitude: -1.754937152,
            motion: 4.977013813758182,
            periapsis: -1.875960511,
            eccentricity: 0.0002703932537,
            periapsis_moves: 0.0003087571702,
            tilt: 0.03116528064,
            node: 0.9653662445,
            node_moves: -0.0003168772938,
            pole: (-0.7572266392, 0.9341009858),
            sways: &[
                (0.004643262708, 0.0003189030854, -0.2172950432),
                (0.0004111047706, 0.009145356073, -2.827148947),
                (0.0001983052865, 0.01825782482, 0.2756617521),
            ],
        },
    },
    // Titan drives it to and fro: 1.1 degrees off on average from 2005 to 2045, at most 2.
    Moon {
        name: "Hyperion",
        planet: SkyBodyKind::Saturn,
        radius_km: 135.0,
        brightness: 4.63,
        orbit: Orbit {
            wide_km: 1481462.6,
            longitude: -1.153435428,
            motion: 0.29530883909203726,
            periapsis: -2.114139339,
            eccentricity: 0.1024540893,
            periapsis_moves: -0.0008923285172,
            tilt: 0.008168599623,
            node: -1.468382987,
            node_moves: -0.0001310908246,
            pole: (0.6252081783, 1.462997109),
            sways: &[
                (0.158703594, 0.009809538552, 1.791066021),
                (0.04841993462, 0.2952839724, 1.487177526),
                (0.005341646575, 0.0009058774948, -0.3924705225),
                (0.005557282858, 0.2863924204, 2.2668405),
            ],
        },
    },
    // Far out, where the Sun pulls at it: 0.6 degrees off, at most 0.9. It goes backwards.
    Moon {
        name: "Phoebe",
        planet: SkyBodyKind::Saturn,
        radius_km: 106.5,
        brightness: 6.89,
        orbit: Orbit {
            wide_km: 12947368.7,
            longitude: -0.6302362425,
            motion: 0.011417621547498032,
            periapsis: -1.556158704,
            eccentricity: 0.1633996397,
            periapsis_moves: 1.312267326e-05,
            tilt: 0.1609252536,
            node: 1.768651045,
            node_moves: -1.20269533e-05,
            pole: (1.475205975, -1.190248798),
            sways: &[
                (0.02545962307, 0.01259794168, 2.905487009),
                (0.00762882177, 0.0005809648584, 2.436727941),
                (0.003019108248, 0.01316087591, 2.40442635),
                (0.00294833056, 0.02399839836, 0.7526896392),
            ],
        },
    },
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::celestial::CelestialFrame;

    /// 26 December 2026, 10:30 UTC.
    const THEN: f64 = 1_798_281_000.0;

    /// From the Earth's middle, what JPL Horizons says: the longitude (degrees east) and
    /// latitude in the disc's middle, and those under the Sun.
    #[test]
    fn the_discs_are_turned_as_horizons_says() {
        use SkyBodyKind as Kind;
        let frame = CelestialFrame::at_unix(THEN).unwrap();
        let sun = frame.sun_km().unwrap();
        for (body, middle, lit) in [
            (Kind::Moon, (4.26, -1.55), (330.67, -1.13)),
            (Kind::Mars, (-88.96, 23.03), (-123.01, 16.40)),
            (Kind::Mercury, (-269.65, -3.47), (-276.97, -0.03)),
            (Kind::Venus, (85.20, -2.13), (350.02, -2.55)),
            (Kind::Saturn, (-152.72, -7.67), (-147.32, -10.92)),
            (Kind::Uranus, (145.62, 73.48), (148.15, 74.80)),
            (Kind::Neptune, (-36.93, -20.02), (-35.07, -19.35)),
        ] {
            let place = frame.sky_bodies().into_iter().find(|one| one.kind == body);
            let place = place.unwrap().position_km;
            let light_days = place.length() / 299_792.458 / 86_400.0;
            let turn = body_from_celestial(body, frame.days() - light_days);
            let (equator, pole) = radii_km(body);
            for (to, (east, north)) in [(-place, middle), (sun - place, lit)] {
                let at = (turn * to).normalize();
                let flat = (equator / pole).powi(2);
                let is_north = (at.z * flat).atan2(at.x.hypot(at.y)).to_degrees();
                let is_east = at.y.atan2(at.x).to_degrees();
                let off = (is_east - east + 540.0).rem_euclid(360.0) - 180.0;
                assert!(
                    off.abs() < 0.35 && (is_north - north).abs() < 0.1,
                    "{body:?}: {is_east} {is_north}, not {east} {north}"
                );
            }
        }
    }

    /// The Great Red Spot crossed Jupiter's middle about 23 December 2026, 15:33 UTC.
    #[test]
    fn the_great_red_spot_crosses_when_it_is_seen_to() {
        let frame = CelestialFrame::at_unix(1_798_040_009.0).unwrap();
        let mut bodies = frame.sky_bodies().into_iter();
        let place = bodies.find(|one| one.kind == SkyBodyKind::Jupiter);
        let place = place.unwrap().position_km;
        let then = frame.days() - place.length() / 299_792.458 / 86_400.0;
        let to_us = body_from_celestial(SkyBodyKind::Jupiter, then) * -place;
        let middle_west = (-to_us.y.atan2(to_us.x).to_degrees()).rem_euclid(360.0);
        let off = middle_west - great_red_spot_west_deg(then);
        assert!(off.abs() < 10.0, "{middle_west}, {off} off");
    }

    /// Against JPL Horizons at 1 January 2005, 0:00 TDB.
    #[test]
    fn the_moons_stand_where_horizons_says() {
        for (name, x, y, z) in [
            ("Io", -415_140.2, 61_705.5, 22_910.1),
            ("Europa", 597_876.7, -265_141.4, -120_185.7),
            ("Ganymede", 878_631.2, -554_938.8, -254_073.3),
            ("Callisto", -1_000_351.8, -1_443_290.1, -696_839.9),
            ("Mimas", 166_313.1, -74_705.2, -4_564.4),
            ("Enceladus", 162_891.1, -174_195.6, -1_228.1),
            ("Tethys", -249_599.3, 155_847.5, 14_926.7),
            ("Dione", 90_691.6, 364_359.0, -34_593.8),
            ("Rhea", 235_838.0, -470_836.0, 11_927.8),
            ("Titan", 1_071_774.3, -506_114.1, -60_348.1),
            ("Iapetus", -2_511_499.7, -2_636_497.9, 29_051.6),
            ("Miranda", -96_647.7, 5_003.0, 86_382.2),
            ("Ariel", -3_141.0, -50_451.9, 183_885.0),
            ("Umbriel", 234_529.9, -80_385.3, 98_945.6),
            ("Titania", 381_052.8, -28_205.2, -208_957.7),
            ("Oberon", 373_751.9, 39_308.6, -446_212.7),
            ("Triton", -287_482.7, -194_382.8, -73_657.9),
            ("Hyperion", 1_358_605.8, 587_173.5, -157_434.2),
            ("Phoebe", -429_320.2, 13_548_252.6, 6_141_380.1),
        ] {
            let moon = MOONS.iter().find(|moon| moon.name == name).unwrap();
            let true_place = DVec3::new(x, y, z);
            let off = (moon.position_km(1_826.5) - true_place).length() / true_place.length();
            // The orbits of these two change more than an ellipse that turns can follow.
            let pulled = ["Hyperion", "Phoebe"].contains(&name);
            let most = if pulled { 0.035 } else { 0.004 };
            assert!(off < most, "{name}: {off}");
        }
    }
}
