//! What there is to see in the night sky: the stars the naked eye sees with what is
//! known of them, the constellations' figures and names, and the Milky Way's glow
//! (`assets/stars`). Where they stand and what of them shows is worked out in
//! `globecraft_render::night_sky`.
use glam::DVec3;
use globecraft_core::language::Lang;
use std::sync::LazyLock;

/// The tables unpacked are smaller than this.
const MAX_TABLE_BYTES: u64 = 4 << 20;

/// A star of the table.
#[derive(Debug, Default)]
pub struct Star {
    /// Its number in the Hipparcos catalogue; 0 without one.
    pub hipparcos: u32,
    /// Where it stands, a unit direction on the J2000 axes.
    pub direction: DVec3,
    pub magnitude: f32,
    /// The colour index B−V: −0.3 for the bluest, over 1.5 for the reddest.
    pub colour_index: Option<f32>,
    pub light_years: Option<f32>,
    /// How many times as bright as the Sun it is.
    pub suns: Option<f32>,
    pub spectrum: &'static str,
    /// Its constellation's code ("Ori").
    pub constellation: &'static str,
    /// Its letter or number there ("α", "61"); may be empty.
    pub letter: &'static str,
    /// Its own name, if it has one.
    pub name: &'static str,
    articles: &'static str,
}

/// How large a star is for its kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// It burns hydrogen, as the Sun does.
    MainSequence,
    Subgiant,
    Giant,
    Supergiant,
}

/// A star gives this much light only as a supergiant, and a cool one this much only as
/// a giant (suns).
const SUPERGIANT_SUNS: f32 = 15_000.0;
const GIANT_SUNS: f32 = 12.0;
/// Cooler (redder) than this a main-sequence star is fainter than the Sun.
const COOL_COLOUR_INDEX: f32 = 0.75;

/// The colour index from which a star is bluish white, white, yellow, orange and red.
const COLOUR_INDICES: [f32; 5] = [-0.25, -0.02, 0.58, 0.81, 1.4];

/// Stars brighter than this have their names in each language.
const LOCAL_NAMES_TO: f32 = 3.0;

impl Star {
    /// By its spectrum's luminosity class, else by its light and colour.
    pub fn kind(&self) -> Kind {
        let class = self
            .spectrum
            .find(['I', 'V'])
            .map(|at| &self.spectrum[at..]);
        let (suns, colour) = (
            self.suns.unwrap_or_default(),
            self.colour_index.unwrap_or_default(),
        );
        match class {
            Some(class) if class.starts_with("IV") => Kind::Subgiant,
            Some(class) if class.starts_with("II") => Kind::Giant,
            Some(class) if class.starts_with('I') => Kind::Supergiant,
            Some(_) => Kind::MainSequence,
            None if suns > SUPERGIANT_SUNS => Kind::Supergiant,
            None if suns > GIANT_SUNS && colour > COOL_COLOUR_INDEX => Kind::Giant,
            None => Kind::MainSequence,
        }
    }

    /// Its surface's temperature by its colour, kelvins (Ballesteros 2012).
    pub fn kelvins(&self) -> Option<f32> {
        let colour = 0.92 * self.colour_index?;
        Some(4_600.0 * (1.0 / (colour + 1.7) + 1.0 / (colour + 0.62)))
    }

    /// How astronomers name its colour: from 0 blue over bluish white, white, yellow and
    /// orange to 5 red. By its spectrum, unless its light is of quite another colour: the
    /// table has some a faint companion's.
    pub fn colour_name(&self) -> Option<usize> {
        let class = self.spectrum.bytes().find(u8::is_ascii_uppercase);
        let by_spectrum: Option<usize> = class.and_then(|class| {
            Some(match class {
                b'O' | b'W' => 0,
                b'B' => 1,
                b'A' | b'F' => 2,
                b'G' => 3,
                b'K' => 4,
                b'M' | b'C' | b'S' | b'R' | b'N' => 5,
                _ => return None,
            })
        });
        let by_light = self.colour_index.map(|index| {
            let redder = COLOUR_INDICES.iter().filter(|limit| index >= **limit);
            redder.count()
        });
        match (by_spectrum, by_light) {
            (Some(spectrum), Some(light)) if spectrum.abs_diff(light) > 1 => Some(light),
            _ => by_spectrum.or(by_light),
        }
    }

    /// Its name as `lang` has it ("Wega"), by the title of its article there. Only the
    /// bright ones: a faint one's title is often a designation.
    pub fn name_in(&self, lang: Lang) -> &'static str {
        let title = self.article(lang).unwrap_or_default();
        // "Mira (Stern)", "シリウスA".
        let title = title.split(" (").next().unwrap_or_default();
        let title = title.strip_suffix('A').unwrap_or(title).trim_end();
        let is_name = !title.is_empty() && !title.contains([' ', '座']);
        if is_name && !self.name.is_empty() && self.magnitude < LOCAL_NAMES_TO {
            title
        } else {
            self.name
        }
    }

    /// The title of its Wikipedia article in `lang`, if it has one.
    pub fn article(&self, lang: Lang) -> Option<&'static str> {
        in_language(self.articles, lang)
    }
}

/// A constellation (the Serpent is two).
#[derive(Debug)]
pub struct Constellation {
    pub code: &'static str,
    /// Where its name stands.
    pub middle: DVec3,
    /// 1 for the great ones, 3 for those few know.
    pub rank: u8,
    names: &'static str,
    /// The lines of its figure, each from star to star.
    pub lines: Vec<Vec<DVec3>>,
    articles: &'static str,
}

/// The entry of `lang` in a list of titles or names, if it has one.
pub(crate) fn in_language(list: &'static str, lang: Lang) -> Option<&'static str> {
    let order = ["en", "de", "es", "fr", "ja", "pt"];
    let place = order
        .iter()
        .position(|code| lang.code().starts_with(code))?;
    list.split('|').nth(place).filter(|entry| !entry.is_empty())
}

impl Constellation {
    /// Its name in `lang` (Latin in English).
    pub fn name(&self, lang: Lang) -> &'static str {
        in_language(self.names, lang).unwrap_or(self.code)
    }

    /// The title of its Wikipedia article in `lang`, if it has one.
    pub fn article(&self, lang: Lang) -> Option<&'static str> {
        in_language(self.articles, lang)
    }
}

pub(crate) fn direction(ascension_deg: f64, declination_deg: f64) -> DVec3 {
    let (sin_dec, cos_dec) = declination_deg.to_radians().sin_cos();
    let (sin_ra, cos_ra) = ascension_deg.to_radians().sin_cos();
    DVec3::new(cos_dec * cos_ra, cos_dec * sin_ra, sin_dec)
}

pub(crate) fn table(packed: &[u8]) -> &'static str {
    // Our own tables, tested to unpack; kept for the app's life.
    let text = crate::bounded::gunzip(packed, MAX_TABLE_BYTES).unwrap_or_default();
    Box::leak(String::from_utf8(text).unwrap_or_default().into_boxed_str())
}

/// The stars, the brightest first.
pub static STARS: LazyLock<Vec<Star>> = LazyLock::new(|| {
    table(include_bytes!("../assets/stars/stars.tsv.gz"))
        .lines()
        .filter_map(|line| {
            let fields: Vec<&'static str> = line.split('\t').collect();
            let number = |n: usize| fields.get(n)?.parse::<f64>().ok();
            let text = |n: usize| fields.get(n).copied().unwrap_or_default();
            let small = |n: usize| number(n).map(|value| value as f32);
            Some(Star {
                hipparcos: text(0).parse().unwrap_or_default(),
                direction: direction(number(1)?, number(2)?),
                magnitude: small(3)?,
                colour_index: small(4),
                light_years: small(5),
                suns: small(6),
                spectrum: text(7),
                constellation: text(8),
                letter: if text(9).is_empty() {
                    text(10)
                } else {
                    text(9)
                },
                name: text(11),
                articles: text(12),
            })
        })
        .collect()
});

pub static CONSTELLATIONS: LazyLock<Vec<Constellation>> = LazyLock::new(|| {
    let place = |text: &str| {
        let (ascension, declination) = text.split_once(',')?;
        Some(direction(
            ascension.parse().ok()?,
            declination.parse().ok()?,
        ))
    };
    table(include_bytes!("../assets/stars/constellations.tsv.gz"))
        .lines()
        .filter_map(|line| {
            let fields: Vec<&'static str> = line.split('\t').collect();
            let [code, ascension, declination, rank, names, lines, articles] = fields[..] else {
                return None;
            };
            Some(Constellation {
                code,
                middle: direction(ascension.parse().ok()?, declination.parse().ok()?),
                rank: rank.parse().ok()?,
                names,
                lines: (lines.split(';'))
                    .map(|line| line.split(' ').filter_map(place).collect())
                    .collect(),
                articles,
            })
        })
        .collect()
});

/// The constellation of this code.
pub fn constellation(code: &str) -> Option<&'static Constellation> {
    CONSTELLATIONS.iter().find(|one| one.code == code)
}

/// The Milky Way's brightness, 0 to 255: rows from the north celestial pole down,
/// columns from right ascension 180° falling to −180°.
pub static MILKY_WAY: &[u8] = include_bytes!("../assets/stars/milky-way-180x90.gray");

#[cfg(test)]
mod tests {
    use super::*;

    fn named(name: &str) -> &'static Star {
        STARS.iter().find(|star| star.name == name).unwrap()
    }

    #[test]
    fn the_stars_are_known_by_name_kind_and_distance() {
        assert_eq!(STARS.len(), 9_936);
        assert!(STARS.is_sorted_by_key(|star| star.magnitude));
        assert_eq!(STARS[0].name, "Sirius");
        let betelgeuse = named("Betelgeuse");
        assert_eq!((betelgeuse.constellation, betelgeuse.letter), ("Ori", "α"));
        assert_eq!(betelgeuse.kind(), Kind::Supergiant);
        assert!((3_000.0..4_200.0).contains(&betelgeuse.kelvins().unwrap()));
        assert_eq!(betelgeuse.article(Lang::De), Some("Beteigeuze"));
        let local = |name: &str, lang| named(name).name_in(lang);
        assert_eq!(local("Vega", Lang::De), "Wega");
        assert_eq!(local("Polaris", Lang::De), "Polarstern");
        assert_eq!(local("Sirius", Lang::Ja), "シリウス");
        assert_eq!(local("Hadar", Lang::De), "Hadar");
        assert_eq!(local("Spica", Lang::En), "Spica");
        assert_eq!(named("Arcturus").kind(), Kind::Giant);
        let colours = ["Rigel", "Sirius", "Capella", "Aldebaran", "Betelgeuse"];
        assert_eq!(
            colours.map(|name| named(name).colour_name()),
            [1, 2, 3, 4, 5].map(Some)
        );
        let vega = named("Vega");
        assert_eq!(vega.kind(), Kind::MainSequence);
        assert!((vega.light_years.unwrap() - 25.0).abs() < 0.5);
        assert!(vega.kelvins().unwrap() > 9_000.0);
    }

    #[test]
    fn the_constellations_have_figures_that_run_from_star_to_star() {
        assert_eq!(CONSTELLATIONS.len(), 89);
        let bear = constellation("UMa").unwrap();
        assert_eq!(
            (bear.name(Lang::En), bear.name(Lang::De)),
            ("Ursa Major", "Großer Bär")
        );
        assert_eq!(bear.name(Lang::PtBr), "Ursa Maior");
        assert_eq!(
            constellation("Ori").unwrap().article(Lang::De),
            Some("Orion (Sternbild)")
        );
        assert!(
            CONSTELLATIONS
                .iter()
                .all(|one| one.article(Lang::En).is_some())
        );
        let on_star = |place: &DVec3| {
            STARS
                .iter()
                .any(|star| star.direction.dot(*place) > 0.99998)
        };
        let places: Vec<&DVec3> = CONSTELLATIONS
            .iter()
            .flat_map(|c| c.lines.iter().flatten())
            .collect();
        let near = places.iter().filter(|place| on_star(place)).count();
        assert!(near * 100 > places.len() * 97, "{near} of {}", places.len());
        assert_eq!(MILKY_WAY.len(), 180 * 90);
    }
}
