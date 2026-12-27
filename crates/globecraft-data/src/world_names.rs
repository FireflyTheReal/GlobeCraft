//! The names of the places on the Moon, Mars and the other worlds (IAU, Gazetteer of
//! Planetary Nomenclature) and where spacecraft landed there. `scripts/world_names.py`
//! makes the table.
use globecraft_core::body::Body;
use globecraft_core::language::{Lang, fold_name};
use std::collections::HashMap;
use std::sync::LazyLock;

/// Whose names they are.
pub const CREDIT: &str = "Names: IAU/USGS Gazetteer of Planetary Nomenclature";
/// The table unpacked is smaller than this.
const MAX_TABLE_BYTES: u64 = 8 << 20;

/// What a place is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Where a spacecraft landed, with people or without.
    Landing {
        crewed: bool,
    },
    Crater,
    /// A small crater named after the large one beside it ("Tycho A").
    LetteredCrater,
    /// A dark plain: a sea, an ocean, a bay, a lake or a marsh by its name.
    Sea,
    Plain,
    Mountains,
    Volcano,
    Valley,
    /// A long narrow trench.
    Rille,
    Canyon,
    Ridge,
    Cliff,
    Highland,
    Region,
    /// A round uplift of Venus.
    Corona,
    Hills,
    Flow,
    Dunes,
    /// Lakes and seas of liquid methane on Titan.
    Lake,
    Bright,
    Dark,
    Chaos,
    /// A plain name for a rock, a small hill or a crater, given by astronauts.
    ByAstronauts,
    Other,
}

impl Kind {
    fn read(code: &str, body: Body) -> Self {
        let titan = body == Body::Titan;
        match code {
            "@" => Self::Landing { crewed: false },
            "@P" => Self::Landing { crewed: true },
            "AA" | "LG" => Self::Crater,
            "SF" => Self::LetteredCrater,
            "ME" | "LC" | "SI" | "FT" | "LU" if titan => Self::Lake,
            "ME" | "OC" | "SI" | "LC" | "PA" => Self::Sea,
            "PL" | "VS" => Self::Plain,
            "MO" => Self::Mountains,
            "TH" | "PE" | "ER" => Self::Volcano,
            "VA" | "FM" => Self::Valley,
            "RI" | "FO" | "LI" | "SU" | "CA" => Self::Rille,
            "CM" | "LB" => Self::Canyon,
            "DO" => Self::Ridge,
            "RU" | "SC" => Self::Cliff,
            "PM" | "MN" => Self::Highland,
            "TA" | "RE" | "TE" => Self::Region,
            "CR" => Self::Corona,
            "CO" => Self::Hills,
            "FL" => Self::Flow,
            "UN" => Self::Dunes,
            "FA" | "VI" => Self::Bright,
            "MA" | "AL" => Self::Dark,
            "CH" | "CB" => Self::Chaos,
            "LF" | "ST" => Self::ByAstronauts,
            _ => Self::Other,
        }
    }

    /// Its text's key ends so (`world-kind-…`).
    pub fn code(self) -> &'static str {
        match self {
            Self::Landing { crewed: true } => "crewed-landing",
            Self::Landing { crewed: false } => "landing",
            Self::Crater => "crater",
            Self::LetteredCrater => "lettered-crater",
            Self::Sea => "sea",
            Self::Plain => "plain",
            Self::Mountains => "mountains",
            Self::Volcano => "volcano",
            Self::Valley => "valley",
            Self::Rille => "rille",
            Self::Canyon => "canyon",
            Self::Ridge => "ridge",
            Self::Cliff => "cliff",
            Self::Highland => "highland",
            Self::Region => "region",
            Self::Corona => "corona",
            Self::Hills => "hills",
            Self::Flow => "flow",
            Self::Dunes => "dunes",
            Self::Lake => "lake",
            Self::Bright => "bright",
            Self::Dark => "dark",
            Self::Chaos => "chaos",
            Self::ByAstronauts => "by-astronauts",
            Self::Other => "other",
        }
    }

    pub fn is_landing(self) -> bool {
        matches!(self, Self::Landing { .. })
    }

    #[cfg(test)]
    const ALL: [Self; 25] = [
        Self::Landing { crewed: true },
        Self::Landing { crewed: false },
        Self::Crater,
        Self::LetteredCrater,
        Self::Sea,
        Self::Plain,
        Self::Mountains,
        Self::Volcano,
        Self::Valley,
        Self::Rille,
        Self::Canyon,
        Self::Ridge,
        Self::Cliff,
        Self::Highland,
        Self::Region,
        Self::Corona,
        Self::Hills,
        Self::Flow,
        Self::Dunes,
        Self::Lake,
        Self::Bright,
        Self::Dark,
        Self::Chaos,
        Self::ByAstronauts,
        Self::Other,
    ];
}

/// Places people know or look for: they are named from farther away than others as large.
const KNOWN: [&str; 61] = [
    // The Moon.
    "Tycho",
    "Copernicus",
    "Kepler",
    "Aristarchus",
    "Plato",
    "Archimedes",
    "Ptolemaeus",
    "Theophilus",
    "Langrenus",
    "Grimaldi",
    "Gassendi",
    "Tsiolkovskiy",
    "Shackleton",
    "Daedalus",
    "Montes Apenninus",
    "Mare Orientale",
    "Vallis Alpes",
    "Rima Hadley",
    // Mars.
    "Olympus Mons",
    "Arsia Mons",
    "Pavonis Mons",
    "Ascraeus Mons",
    "Elysium Mons",
    "Alba Mons",
    "Valles Marineris",
    "Gale",
    "Jezero",
    "Gusev",
    "Endeavour",
    "Victoria",
    "Hellas Planitia",
    "Argyre Planitia",
    "Utopia Planitia",
    "Syrtis Major Planum",
    "Noctis Labyrinthus",
    "Cydonia Mensae",
    "Korolev",
    "Olympia Undae",
    // Mercury and Venus.
    "Caloris Planitia",
    "Raditladi",
    "Hokusai",
    "Maxwell Montes",
    "Maat Mons",
    "Ishtar Terra",
    "Aphrodite Terra",
    // The others.
    "Occator",
    "Ahuna Mons",
    "Rheasilvia",
    "Loki Patera",
    "Pele",
    "Prometheus",
    "Conamara Chaos",
    "Galileo Regio",
    "Valhalla",
    "Asgard",
    "Herschel",
    "Baghdad Sulcus",
    "Odysseus",
    "Ithaca Chasma",
    "Kraken Mare",
    "Xanadu",
];

/// A named place of another world.
#[derive(Debug)]
pub struct Place {
    pub name: &'static str,
    pub kind: Kind,
    pub lat: f64,
    pub lon: f64,
    /// How large it is across, km; 0 for a landing site.
    pub across_km: f32,
    /// How large it counts when names are chosen, km: a long trench less than its
    /// length, a place people know more than its width.
    pub counts_km: f32,
    /// What it is named after, in English; for a landing its day ("1969-07-20").
    pub origin: &'static str,
    articles: &'static str,
}

impl Place {
    /// The title of its Wikipedia article in `lang`, if it has one.
    pub fn article(&self, lang: Lang) -> Option<&'static str> {
        let index = match lang {
            Lang::En => 0,
            Lang::De => 1,
            Lang::Es => 2,
            Lang::Fr => 3,
            Lang::Ja => 4,
            Lang::PtBr => 5,
        };
        let mut titles = self.articles.split('\t');
        let title = titles.nth(index)?;
        let title = if title == "=" {
            self.articles.split('\t').next()?
        } else {
            title
        };
        (!title.is_empty()).then_some(title)
    }
}

static PLACES: LazyLock<HashMap<Body, Vec<Place>>> = LazyLock::new(|| {
    let packed: &[u8] = include_bytes!("world-names.bin");
    let mut text = String::new();
    let mut plain = std::io::Read::take(flate2::read::DeflateDecoder::new(packed), MAX_TABLE_BYTES);
    if let Err(error) = std::io::Read::read_to_string(&mut plain, &mut text) {
        crate::log_line!("names of the other worlds: {error}");
        return HashMap::new();
    }
    let text: &'static str = Box::leak(text.into_boxed_str());
    let mut places: HashMap<Body, Vec<Place>> = HashMap::new();
    let mut body = Body::Earth;
    for line in text.lines() {
        if let Some(code) = line.strip_prefix('#') {
            body = Body::from_code(code).unwrap_or_default();
        } else if let Some(place) = read(line, body) {
            places.entry(body).or_default().push(place);
        }
    }
    for places in places.values_mut() {
        let first = |place: &Place| if place.kind.is_landing() { 0 } else { 1 };
        places.sort_by(|a, b| {
            let by_kind = first(a).cmp(&first(b));
            by_kind.then(b.counts_km.total_cmp(&a.counts_km))
        });
    }
    places
});

fn read(line: &'static str, body: Body) -> Option<Place> {
    let mut cells = line.splitn(7, '\t');
    let name = cells.next()?;
    let kind = Kind::read(cells.next()?, body);
    let mut number = || cells.next()?.parse::<f64>().ok();
    let (lat, lon, across) = (number()?, number()?, number()?);
    let across_km = (across / 10.0) as f32;
    // The table has the length of what is long and narrow.
    let narrow = matches!(
        kind,
        Kind::Rille | Kind::Ridge | Kind::Valley | Kind::Cliff | Kind::Canyon | Kind::Bright
    );
    let known = KNOWN.contains(&name);
    let counts = if narrow { 0.3 } else { 1.0 } * if known { 6.0 } else { 1.0 };
    Some(Place {
        name,
        kind,
        lat: lat / 1_000.0,
        lon: lon / 1_000.0,
        across_km,
        counts_km: across_km * counts,
        origin: cells.next().unwrap_or_default(),
        articles: cells.next().unwrap_or_default(),
    })
}

/// The places of a world: its landing sites first, then from the one that
/// counts most to the least.
pub fn places(body: Body) -> &'static [Place] {
    PLACES.get(&body).map(Vec::as_slice).unwrap_or_default()
}

/// The places of a world whose names begin with what is typed, then those with a word
/// that does, the largest of each first: their indices in [`places`].
pub fn search(body: Body, typed: &str) -> Vec<usize> {
    let typed = fold_name(typed.trim());
    if typed.is_empty() {
        return Vec::new();
    }
    let rank = |name: &str| {
        // Folded, a name is one word: "mareimbrium".
        let whole = fold_name(name);
        if whole == typed {
            Some(0)
        } else if whole.starts_with(&typed) {
            Some(1)
        } else {
            let mut words = name.split([' ', '-', '(']).skip(1);
            let found = words.any(|word| fold_name(word).starts_with(&typed));
            found.then_some(2)
        }
    };
    let mut found: Vec<(u8, usize)> = (places(body).iter().enumerate())
        .filter_map(|(index, place)| Some((rank(place.name)?, index)))
        .collect();
    found.sort_unstable();
    found.into_iter().map(|(_, index)| index).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn named(body: Body, name: &str) -> &'static Place {
        let found = search(body, name);
        &places(body)[found[0]]
    }

    #[test]
    fn known_places_are_where_they_are() {
        let tycho = named(Body::Moon, "tycho");
        assert_eq!(tycho.kind, Kind::Crater);
        assert!((tycho.lat + 43.3).abs() < 0.1 && (tycho.lon + 11.2).abs() < 0.3);
        assert!((tycho.across_km - 85.0).abs() < 2.0, "{}", tycho.across_km);
        assert_eq!(tycho.article(Lang::De), Some("Tycho (Mondkrater)"));
        let gale = named(Body::Mars, "Gale");
        assert!((gale.lat + 5.4).abs() < 0.2 && (gale.lon - 137.8).abs() < 0.3);
        let eagle = named(Body::Moon, "Apollo 11");
        assert_eq!(eagle.kind, Kind::Landing { crewed: true });
        assert_eq!(eagle.origin, "1969-07-20");
        assert_eq!(eagle.article(Lang::Ja), Some("アポロ11号"));
        // Curiosity came down in Gale.
        let rover = named(Body::Mars, "curiosity");
        assert!((rover.lat - gale.lat).abs() < 1.5 && (rover.lon - gale.lon).abs() < 1.5);
        assert_eq!(named(Body::Moon, "chang'e 4").name, "Chang’e 4");
        assert_eq!(named(Body::Titan, "kraken").kind, Kind::Lake);
        assert_eq!(named(Body::Moon, "tranquil").name, "Mare Tranquillitatis");
        assert_eq!(named(Body::Moon, "mare imb").name, "Mare Imbrium");
    }

    #[test]
    fn every_world_with_a_map_of_its_ground_has_names() {
        for body in Body::WORLDS {
            use Body::{Earth, Jupiter, Neptune, Saturn, Uranus};
            let gas = [Earth, Jupiter, Saturn, Uranus, Neptune].contains(&body);
            assert_eq!(places(body).is_empty(), gas, "{}", body.code());
            for place in places(body) {
                assert!(place.lat.abs() <= 90.0 && place.lon.abs() <= 180.0);
                assert!(!place.name.is_empty());
            }
        }
        let all = Body::WORLDS.iter().flat_map(|body| places(*body));
        let names: std::collections::HashSet<_> = all.map(|place| place.name).collect();
        for known in KNOWN {
            assert!(names.contains(known), "{known}");
        }
        let codes: std::collections::HashSet<_> =
            Kind::ALL.iter().map(|kind| kind.code()).collect();
        assert_eq!(codes.len(), Kind::ALL.len());
    }
}
