//! What is in the sky, by its names.
use glam::DVec3;
use globecraft_core::celestial::SkyBodyKind;
use globecraft_core::language::Lang;
use globecraft_core::planets::MOONS;
use globecraft_data::deep_sky::{DeepObject, OBJECTS};
use globecraft_data::night_sky::{CONSTELLATIONS, STARS};
use globecraft_data::satellites::Satellite;
use globecraft_data::small_bodies;

/// The Sun, the Moon and the planets outwards: their texts' key and their kind.
pub(super) const BODIES: [(&str, Option<SkyBodyKind>); 9] = [
    ("sun", None),
    ("moon", Some(SkyBodyKind::Moon)),
    ("mercury", Some(SkyBodyKind::Mercury)),
    ("venus", Some(SkyBodyKind::Venus)),
    ("mars", Some(SkyBodyKind::Mars)),
    ("jupiter", Some(SkyBodyKind::Jupiter)),
    ("saturn", Some(SkyBodyKind::Saturn)),
    ("uranus", Some(SkyBodyKind::Uranus)),
    ("neptune", Some(SkyBodyKind::Neptune)),
];
pub(super) const SUN: usize = 0;
pub(super) const MOON: usize = 1;

/// Space stations and the telescope known by a name in every language, by number.
const CRAFT_NAMES: [(&str, &str); 3] =
    [("25544", "ISS"), ("48274", "Tiangong"), ("20580", "Hubble")];

pub(super) fn body_index(kind: Option<SkyBodyKind>) -> usize {
    let index = BODIES.iter().position(|(_, one)| *one == kind);
    index.unwrap_or_default()
}

pub(super) fn planet_of(moon: usize) -> SkyBodyKind {
    MOONS[moon].planet
}

/// Something in the sky, by its place in its table.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum InSky {
    Star(usize),
    /// In [`BODIES`].
    Body(usize),
    /// In `planets::MOONS`.
    Moon(usize),
    Figure(usize),
    Object(usize),
    /// By its catalogue number.
    Craft(String),
    /// An asteroid or a comet, by its designation.
    Small(String),
}

impl InSky {
    /// A name for commands that no other thing in the sky has and that stays.
    pub(super) fn id(&self) -> String {
        match self {
            Self::Star(star) => match STARS[*star].hipparcos {
                // The few without a number, by their place.
                0 => format!("star:#{star}"),
                number => format!("star:{number}"),
            },
            Self::Body(body) => format!("body:{}", BODIES[*body].0),
            Self::Moon(moon) => format!("moon:{}", MOONS[*moon].name.to_lowercase()),
            Self::Figure(figure) => format!("constellation:{}", CONSTELLATIONS[*figure].code),
            Self::Object(object) => format!("object:{}", OBJECTS[*object].key),
            Self::Craft(norad) => format!("satellite:{norad}"),
            Self::Small(designation) => format!("small:{designation}"),
        }
    }

    pub(super) fn from_id(id: &str) -> Option<Self> {
        let (kind, name) = id.split_once(':')?;
        Some(match kind {
            "star" => Self::Star(match name.strip_prefix('#') {
                Some(index) => index.parse().ok().filter(|index| *index < STARS.len())?,
                None => {
                    let number: u32 = name.parse().ok().filter(|number| *number > 0)?;
                    STARS.iter().position(|star| star.hipparcos == number)?
                }
            }),
            "body" => Self::Body(BODIES.iter().position(|(key, _)| *key == name)?),
            "moon" => {
                Self::Moon((MOONS.iter()).position(|moon| moon.name.eq_ignore_ascii_case(name))?)
            }
            "constellation" => {
                Self::Figure(CONSTELLATIONS.iter().position(|one| one.code == name)?)
            }
            "object" => Self::Object(OBJECTS.iter().position(|one| one.key == name)?),
            "satellite" => Self::Craft(name.to_owned()),
            "small" => Self::Small(small_bodies::known(name)?.designation),
            _ => return None,
        })
    }

    /// Its direction among the stars, if it keeps one.
    pub(super) fn fixed(&self) -> Option<DVec3> {
        match self {
            Self::Star(star) => Some(STARS.get(*star)?.direction),
            Self::Figure(figure) => Some(CONSTELLATIONS.get(*figure)?.middle),
            Self::Object(object) => Some(OBJECTS.get(*object)?.direction),
            _ => None,
        }
    }

    /// Whether it is found by looking closer, too.
    pub(super) fn is_small(&self) -> bool {
        matches!(self, Self::Object(_) | Self::Moon(_))
    }

    pub(super) fn name(&self, lang: Lang, satellites: &[Satellite]) -> String {
        match self {
            Self::Star(index) => {
                let star = &STARS[*index];
                let name = star.name_in(lang);
                if !name.is_empty() {
                    return name.to_owned();
                }
                if star.letter.is_empty() {
                    return format!("HIP {}", star.hipparcos);
                }
                format!("{} {}", star.letter, star.constellation)
            }
            Self::Body(body) => (lang.text(&format!("night-body-{}", BODIES[*body].0))).to_owned(),
            Self::Moon(moon) => lang.text(&format!("night-moon-name-{moon}")).to_owned(),
            Self::Figure(figure) => CONSTELLATIONS[*figure].name(lang).to_owned(),
            Self::Object(object) => OBJECTS[*object].name(lang).to_owned(),
            Self::Craft(norad) => {
                let known = CRAFT_NAMES.iter().find(|(number, _)| number == norad);
                if let Some((_, name)) = known {
                    return (*name).to_owned();
                }
                let satellite = satellites.iter().find(|one| one.norad == *norad);
                match satellite {
                    Some(one) if one.train.is_some() => "Starlink".into(),
                    Some(one) => one.name.clone(),
                    None => norad.clone(),
                }
            }
            Self::Small(designation) => small_bodies::known(designation)
                .map_or_else(|| designation.clone(), |body| body.title().to_owned()),
        }
    }

    /// The other names it is found by: "Vega", "M31", "Andromeda Galaxy".
    fn others(&self) -> Vec<&'static str> {
        match self {
            Self::Star(star) => vec![STARS[*star].name],
            Self::Object(object) => {
                let one = &OBJECTS[*object];
                vec![one.designation, one.common()]
            }
            Self::Body(body) => vec![BODIES[*body].0],
            Self::Moon(moon) => vec![MOONS[*moon].name],
            Self::Figure(figure) => vec![CONSTELLATIONS[*figure].name(Lang::En)],
            Self::Craft(_) | Self::Small(_) => Vec::new(),
        }
    }
}

/// How well an object is known: named, and found, before those with a higher rank. Its
/// magnitude; Messier's and those with a name or a picture come sooner.
pub(super) fn object_rank(one: &DeepObject) -> f32 {
    let messier = (one.designation.strip_prefix('M'))
        .is_some_and(|number| number.chars().all(|digit| digit.is_ascii_digit()));
    let known = if messier {
        -0.8
    } else if one.common().is_empty() || one.common() == one.designation {
        1.4
    } else {
        0.6
    };
    let pictured = if one.picture().is_some() { 0.4 } else { 0.0 };
    // The few of Messier's without a magnitude are bright ones, as the Orion Nebula.
    let unknown = if messier { 4.0 } else { 10.5 };
    one.magnitude.unwrap_or(unknown) + known - pictured
}

/// A name as it is compared: small letters without gaps.
fn plain(name: &str) -> String {
    (name.chars().filter(|letter| !letter.is_whitespace()))
        .flat_map(char::to_lowercase)
        .collect()
}

/// How well `name` answers what was typed; `None` not at all.
fn answers(name: &str, typed: &str) -> Option<u8> {
    let whole = plain(name);
    if whole.is_empty() {
        return None;
    }
    if whole == typed {
        return Some(3);
    }
    if whole.starts_with(typed) {
        return Some(2);
    }
    if name
        .split([' ', '-'])
        .any(|word| plain(word).starts_with(typed))
    {
        return Some(1);
    }
    // "nebel" finds the Orionnebel, too.
    (typed.chars().count() > 3 && whole.contains(typed)).then_some(0)
}

/// Everything in the sky that `typed` names, the best answer first.
pub(super) fn search(typed: &str, lang: Lang, satellites: &[Satellite]) -> Vec<(InSky, String)> {
    /// So many asteroids and comets are found.
    const SMALL_FOUND: usize = 6;
    let whole = typed;
    let typed = plain(typed);
    if typed.is_empty() {
        return Vec::new();
    }
    // The famous ones are found before their orbits are loaded, too.
    let famous = (CRAFT_NAMES.iter())
        .filter(|(norad, _)| satellites.iter().all(|one| one.norad != *norad))
        .map(|(norad, _)| InSky::Craft((*norad).to_owned()));
    let craft = (satellites.iter())
        .filter(|one| globecraft_render::sky_craft::is_bright(one) && one.stands_alone())
        .map(|one| InSky::Craft(one.norad.clone()))
        .chain(famous);
    let named_stars = (0..STARS.len()).filter(|star| !STARS[*star].name.is_empty());
    let all = (0..BODIES.len())
        .map(InSky::Body)
        .chain((0..CONSTELLATIONS.len()).map(InSky::Figure))
        .chain(craft)
        .chain(named_stars.map(InSky::Star))
        .chain((0..MOONS.len()).map(InSky::Moon))
        .chain((0..OBJECTS.len()).map(InSky::Object));
    let mut found: Vec<(u8, f32, InSky, String)> = all
        .filter_map(|what| {
            let name = what.name(lang, satellites);
            let others = what.others();
            let names = std::iter::once(name.as_str()).chain(others);
            let answer = names.filter_map(|name| answers(name, &typed)).max()?;
            let rank = match &what {
                InSky::Object(object) => object_rank(&OBJECTS[*object]),
                _ => -99.0,
            };
            Some((answer, rank, what, name))
        })
        .collect();
    found.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.total_cmp(&b.1)));
    let mut found: Vec<_> = (found.into_iter())
        .map(|(_, _, what, name)| (what, name))
        .collect();
    // Of the thousands of asteroids and the comets the best answers, the comets JPL told
    // of last before the ones that came with the app.
    let last = small_bodies::last_comets();
    for among in [&last[..], small_bodies::bodies()] {
        for index in (small_bodies::search(among, whole).into_iter()).take(SMALL_FOUND) {
            let what = InSky::Small(among[index].designation.clone());
            if found.iter().all(|(known, _)| *known != what) {
                found.push((what, among[index].title().to_owned()));
            }
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everything_is_found_by_its_names_and_told_by_its_id() {
        let found = |typed: &str, lang| search(typed, lang, &[]).into_iter().next();
        for (typed, lang, id) in [
            ("vega", Lang::En, "star:91262"),
            ("Wega", Lang::De, "star:91262"),
            ("Vega", Lang::De, "star:91262"),
            ("jupiter", Lang::En, "body:jupiter"),
            ("Europa", Lang::En, "moon:europa"),
            ("m 31", Lang::En, "object:NGC0224"),
            ("Andromeda Galaxy", Lang::De, "object:NGC0224"),
            ("Orion", Lang::En, "constellation:Ori"),
            ("iss", Lang::Ja, "satellite:25544"),
            ("Vesta", Lang::Fr, "small:4"),
        ] {
            let (what, name) = found(typed, lang).unwrap_or_else(|| panic!("{typed}"));
            assert_eq!(what.id(), id, "{typed} finds {name}");
        }
        assert_eq!(found("no such thing", Lang::En), None);
        assert_eq!(found("  ", Lang::En), None);
        let all = (0..STARS.len()).map(InSky::Star);
        let all = all.chain((0..OBJECTS.len()).map(InSky::Object));
        for what in all.chain((0..MOONS.len()).map(InSky::Moon)) {
            assert_eq!(InSky::from_id(&what.id()), Some(what));
        }
        assert_eq!(InSky::from_id("star:0"), None);
        assert_eq!(InSky::from_id("star:#999999"), None);
        assert_eq!(InSky::from_id("Vega"), None);
    }
}
