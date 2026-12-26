//! Galaxies, nebulae and star clusters (OpenNGC, CC BY-SA 4.0), and the stars that only
//! a glass shows (AT-HYG, CC BY-SA 4.0): what appears as the night sky is drawn nearer.
//! `assets/stars/README.md` tells how the tables are made.
use crate::night_sky::{direction, in_language, table};
use glam::DVec3;
use globecraft_core::language::Lang;
use std::collections::HashMap;
use std::sync::LazyLock;

/// What an object is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ObjectKind {
    Galaxy,
    /// An open star cluster.
    Cluster,
    /// A globular star cluster.
    Globular,
    /// The shell of a dying star.
    Planetary,
    Nebula,
    /// What is left of a supernova.
    Remnant,
    /// Dust before the stars.
    Dark,
}

impl ObjectKind {
    fn read(code: &str) -> Option<Self> {
        Some(match code {
            "galaxy" => Self::Galaxy,
            "cluster" => Self::Cluster,
            "globular" => Self::Globular,
            "planetary" => Self::Planetary,
            "nebula" => Self::Nebula,
            "remnant" => Self::Remnant,
            "dark" => Self::Dark,
            _ => return None,
        })
    }

    pub fn code(self) -> &'static str {
        match self {
            Self::Galaxy => "galaxy",
            Self::Cluster => "cluster",
            Self::Globular => "globular",
            Self::Planetary => "planetary",
            Self::Nebula => "nebula",
            Self::Remnant => "remnant",
            Self::Dark => "dark",
        }
    }
}

/// A galaxy, nebula or cluster.
#[derive(Debug)]
pub struct DeepObject {
    /// As OpenNGC calls it, `NGC0224`: also its picture's name.
    pub key: &'static str,
    /// "M31", "NGC 7000".
    pub designation: &'static str,
    pub kind: ObjectKind,
    /// Its place on the stars' axes.
    pub direction: DVec3,
    /// All its light together, if known.
    pub magnitude: Option<f32>,
    /// Its length and breadth, minutes of arc.
    pub size: (f32, f32),
    /// Which way its length lies, degrees from north to east.
    pub turned: f32,
    pub light_years: Option<f64>,
    common: &'static str,
    articles: &'static str,
}

impl DeepObject {
    /// Its name in `lang` ("Andromedagalaxie"), or its designation if it has none there.
    pub fn name(&self, lang: Lang) -> &'static str {
        let title = in_language(self.articles, lang).unwrap_or_default();
        let title = title.split(" (").next().unwrap_or_default();
        if !title.is_empty() && !is_number(title) {
            return title;
        }
        if lang == Lang::En && !self.common.is_empty() {
            self.common
        } else {
            self.designation
        }
    }

    /// Its common English name, may be empty: it is found by that, too.
    pub fn common(&self) -> &'static str {
        self.common
    }

    /// Its picture, if it has one.
    pub fn picture(&self) -> Option<&'static Picture> {
        PICTURES.get(self.key)
    }

    /// The title of its Wikipedia article in `lang`, if it has one.
    pub fn article(&self, lang: Lang) -> Option<&'static str> {
        in_language(self.articles, lang)
    }
}

/// Whether a title is only a catalogue's number: "NGC 224", "Messier 13", "M81".
fn is_number(title: &str) -> bool {
    let catalogues = [
        "NGC",
        "IC",
        "Messier",
        "M",
        "Melotte",
        "Mel",
        "Collinder",
        "コリンダー",
        "PGC",
        "UGC",
        "ESO",
        "HCG",
        "Arp",
        "Caldwell",
    ];
    let head = title.trim_end_matches(|c: char| c.is_ascii_digit() || matches!(c, ' ' | '-' | '/'));
    head.len() < title.len() && catalogues.contains(&head)
}

/// The objects, the brightest first.
pub static OBJECTS: LazyLock<Vec<DeepObject>> = LazyLock::new(|| {
    let read = |line: &'static str| {
        let fields: Vec<&'static str> = line.split('\t').collect();
        let [
            designation,
            kind,
            ascension,
            declination,
            magnitude,
            wide,
            narrow,
            turned,
            light_years,
            common,
            articles,
            key,
        ] = fields[..]
        else {
            return None;
        };
        Some(DeepObject {
            key,
            designation,
            kind: ObjectKind::read(kind)?,
            direction: direction(ascension.parse().ok()?, declination.parse().ok()?),
            magnitude: magnitude.parse().ok(),
            size: (
                wide.parse().unwrap_or_default(),
                narrow.parse().unwrap_or_default(),
            ),
            turned: turned.parse().unwrap_or_default(),
            light_years: light_years.parse().ok(),
            common,
            articles,
        })
    };
    let table = table(include_bytes!("../assets/stars/deep-sky.tsv.gz"));
    table.lines().filter_map(read).collect()
});

/// A picture of an object, north up, the object in its middle; the phone has it by the
/// object's key.
#[derive(Clone, Copy, Debug)]
pub struct Picture {
    /// How wide and high it is, minutes of arc.
    pub side: f32,
    pub credit: &'static str,
    /// Its page in the archive it is from (CC BY 4.0).
    pub page: &'static str,
}

const PICTURE_TABLE: &str = include_str!("../assets/stars/sky-pictures.tsv");

/// The pictures by their objects' keys (`build_sky_pictures.py`).
pub static PICTURES: LazyLock<HashMap<&'static str, Picture>> = LazyLock::new(|| {
    let read = |line: &'static str| {
        let fields: Vec<&'static str> = line.split('\t').collect();
        let [key, _, side, credit, page] = fields[..] else {
            return None;
        };
        let side = side.parse().ok()?;
        Some((key, Picture { side, credit, page }))
    };
    PICTURE_TABLE.lines().filter_map(read).collect()
});

/// The pictures themselves, on black (WebP), by the same keys. On their own, so that the
/// phone, which has them as files, does not carry them twice.
pub static IMAGES: LazyLock<HashMap<&'static str, &'static [u8]>> = LazyLock::new(|| {
    let all: &'static [u8] = include_bytes!("../assets/stars/sky-pictures.bin");
    let (lengths, mut rest) = all.split_at(PICTURE_TABLE.lines().count() * 4);
    let mut images = HashMap::new();
    for (line, length) in PICTURE_TABLE.lines().zip(lengths.as_chunks::<4>().0) {
        let length = u32::from_le_bytes(*length) as usize;
        let Some((image, after)) = rest.split_at_checked(length) else {
            break;
        };
        rest = after;
        images.insert(line.split('\t').next().unwrap_or_default(), image);
    }
    images
});

/// A star too faint for the eye.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FaintStar {
    pub direction: DVec3,
    pub magnitude: f32,
    pub colour_index: f32,
}

/// `build_deep_stars.py`: how the sky is cut into cells, and what a star's bytes mean.
const CELL_DEG: f64 = 4.0;
const BANDS: usize = 45;
const STAR_BYTES: usize = 6;
const BRIGHTEST: f32 = 6.5;
const MAGNITUDE_STEP: f32 = 0.02;
const BLUEST: f32 = -0.5;
const COLOUR_STEP: f32 = 0.015;
/// Within a cell places are told in this many steps.
const PLACES: f64 = 65_536.0;
/// The faintest star of the table.
pub const FAINTEST: f32 = 10.5;
const MAX_STARS_BYTES: u64 = 8 << 20;

struct FaintStars {
    bytes: Vec<u8>,
    /// Where each cell's stars begin, and after the last where they end.
    starts: Vec<usize>,
}

fn cells_in(band: usize) -> usize {
    let middle = -90.0 + (band as f64 + 0.5) * CELL_DEG;
    ((360.0 / CELL_DEG * middle.to_radians().cos()).round() as usize).max(1)
}

static FAINT: LazyLock<FaintStars> = LazyLock::new(|| {
    let packed = include_bytes!("../assets/stars/deep-stars.bin.gz");
    let bytes = crate::bounded::gunzip(packed, MAX_STARS_BYTES).unwrap_or_default();
    let cells: usize = (0..BANDS).map(cells_in).sum();
    let mut start = cells * 2;
    let mut starts = vec![start];
    for count in bytes.chunks_exact(2).take(cells) {
        start += usize::from(u16::from_le_bytes([count[0], count[1]])) * STAR_BYTES;
        starts.push(start);
    }
    FaintStars { bytes, starts }
});

/// The faint stars down to `faintest` within `radius_deg` of a unit `towards` on the
/// stars' axes; a few beyond it, too.
pub fn faint_stars(towards: DVec3, radius_deg: f64, faintest: f32) -> Vec<FaintStar> {
    let stars = &*FAINT;
    // Half a cell's diagonal further, a cell may still reach in.
    let near = (radius_deg + CELL_DEG * 0.75).min(180.0).to_radians().cos();
    let mut found = Vec::new();
    let mut cell = 0;
    for band in 0..BANDS {
        let round = cells_in(band);
        let bottom = -90.0 + band as f64 * CELL_DEG;
        for column in 0..round {
            let (from, to) = match stars.starts.get(cell..cell + 2) {
                Some(ends) => (ends[0], ends[1]),
                None => return found,
            };
            cell += 1;
            let wide = 360.0 / round as f64;
            let left = column as f64 * wide;
            let middle = direction(left + wide / 2.0, bottom + CELL_DEG / 2.0);
            if middle.dot(towards) < near {
                continue;
            }
            for star in stars.bytes[from..to].chunks_exact(STAR_BYTES) {
                let magnitude = BRIGHTEST + f32::from(star[4]) * MAGNITUDE_STEP;
                // The brightest come first.
                if magnitude > faintest {
                    break;
                }
                let share =
                    |low: u8, high: u8| (f64::from(u16::from_le_bytes([low, high])) + 0.5) / PLACES;
                found.push(FaintStar {
                    direction: direction(
                        left + share(star[0], star[1]) * wide,
                        bottom + share(star[2], star[3]) * CELL_DEG,
                    ),
                    magnitude,
                    colour_index: BLUEST + f32::from(star[5]) * COLOUR_STEP,
                });
            }
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn object(key: &str) -> &'static DeepObject {
        OBJECTS.iter().find(|one| one.key == key).unwrap()
    }

    #[test]
    fn the_objects_have_names_kinds_sizes_and_distances() {
        assert_eq!(OBJECTS.len(), 1_581);
        let andromeda = object("NGC0224");
        assert_eq!(
            (andromeda.designation, andromeda.kind),
            ("M31", ObjectKind::Galaxy)
        );
        assert_eq!(andromeda.name(Lang::De), "Andromedagalaxie");
        assert_eq!(andromeda.name(Lang::Ja), "アンドロメダ銀河");
        assert_eq!((andromeda.size, andromeda.turned), ((177.8, 69.7), 35.0));
        assert!((2.4e6..2.8e6).contains(&andromeda.light_years.unwrap()));
        // A number is no name: the designation is shorter.
        let cluster = object("NGC6205");
        assert_eq!(cluster.name(Lang::De), "M13");
        assert_eq!(cluster.name(Lang::Es), "Cúmulo de Hércules");
        assert_eq!(cluster.article(Lang::De), Some("Messier 13"));
        assert_eq!(
            object("ESO056-115").name(Lang::De),
            "Große Magellansche Wolke"
        );
        assert_eq!(object("ESO056-115").turned, 170.0);
        assert!(OBJECTS.iter().all(|one| !one.name(Lang::Fr).is_empty()));
        assert!(is_number("NGC 224") && is_number("M81") && !is_number("47 Tucanae"));
    }

    #[test]
    fn faint_stars_are_found_where_they_are() {
        // Barnard's star, magnitude 9.5, the nearest of the north: 17h 57m 48s, +4° 42′.
        let at = direction(269.452, 4.693);
        let near = faint_stars(at, 1.0, FAINTEST);
        let nearest = near
            .iter()
            .max_by(|a, b| a.direction.dot(at).total_cmp(&b.direction.dot(at)))
            .unwrap();
        assert!(
            nearest.direction.angle_between(at).to_degrees() < 0.02,
            "{nearest:?}"
        );
        assert!((9.3..9.8).contains(&nearest.magnitude) && nearest.colour_index > 1.4);
        // The whole sky, once; and over the pole and the seam of the ascensions.
        let all = faint_stars(DVec3::Z, 180.0, FAINTEST);
        assert_eq!(all.len(), 527_354);
        for place in [DVec3::Z, DVec3::X, direction(359.9, 40.0)] {
            let close = |star: &&FaintStar| star.direction.angle_between(place).to_degrees() < 2.0;
            let some = faint_stars(place, 2.0, 9.0);
            let within = some.iter().filter(close).count();
            let counted = all
                .iter()
                .filter(|star| star.magnitude <= 9.0)
                .filter(close);
            assert!(within > 10, "{within}");
            assert_eq!(within, counted.count());
        }
    }

    #[test]
    fn every_picture_has_its_object_a_size_and_a_credit() {
        assert!(PICTURES.len() > 170, "{}", PICTURES.len());
        for (key, picture) in PICTURES.iter() {
            assert!(OBJECTS.iter().any(|one| one.key == *key), "{key}");
            assert!((0.3..601.0).contains(&picture.side), "{key}");
            assert!(picture.page.starts_with("https://") && !picture.credit.is_empty());
            let image = IMAGES[key];
            assert_eq!((&image[..4], &image[8..12]), (&b"RIFF"[..], &b"WEBP"[..]));
        }
    }
}
