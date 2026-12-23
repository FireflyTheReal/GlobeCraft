//! The world's ports by their UN/LOCODE and names (`ports.tsv.gz`, from Wikidata, CC0;
//! built by `scripts/build_ship_routes.py`): what a ship's destination, typed by its crew
//! ("NLRTM", "SG SIN", "BEANR>FRLEH", "FALMOUTH FOR ORDERS"), means, and the port a ship
//! lay in.
use globecraft_core::{language::Lang, math::haversine_km};
use std::collections::HashMap;
use std::sync::OnceLock;

static PORTS: &[u8] = include_bytes!("ports.tsv.gz");
const MAX_BYTES: u64 = 4_000_000;
/// A ship lies in a port this near, or in another place by the sea this near.
const PORT_KM: f64 = 25.0;
const PLACE_KM: f64 = 8.0;
/// Codes crews use for ports whose code is another.
const OTHER_CODES: [(&str, &str); 4] = [
    ("BEANT", "BEANR"),
    ("NLROT", "NLRTM"),
    ("DEHBG", "DEHAM"),
    ("PLSWI", "PLSWN"),
];
/// Words after a port's name, or in its place, that say nothing about where.
const NOT_NAMES: [&str; 14] = [
    "FOR",
    "ORDER",
    "ORDERS",
    "ANCH",
    "ANCHORAGE",
    "ANC",
    "PORT OF",
    "ROADS",
    "VIA",
    "PILOT",
    "OFF",
    "BERTH",
    "TERMINAL",
    "EOSP",
];

/// A port, or a place by the sea.
#[derive(Debug, PartialEq)]
pub struct Port {
    pub code: String,
    /// Known for its port, not only as a place with a code.
    port: bool,
    /// How many wikis tell of it: how well known it is.
    known: f64,
    pub lat: f64,
    pub lon: f64,
    /// In English, German, Spanish, French, Portuguese, Japanese; empty as in English.
    names: [String; 6],
}

impl Port {
    pub fn name(&self, lang: Lang) -> &str {
        let index = match lang {
            Lang::En => 0,
            Lang::De => 1,
            Lang::Es => 2,
            Lang::Fr => 3,
            Lang::PtBr => 4,
            Lang::Ja => 5,
        };
        match self.names[index].as_str() {
            "" => &self.names[0],
            name => name,
        }
    }

    pub fn at(&self) -> (f64, f64) {
        (self.lat, self.lon)
    }
}

struct Ports {
    all: Vec<Port>,
    by_code: HashMap<&'static str, usize>,
    by_name: HashMap<String, Vec<usize>>,
}

fn ports() -> &'static Ports {
    static LOADED: OnceLock<Ports> = OnceLock::new();
    LOADED.get_or_init(|| {
        let text = crate::bounded::gunzip(PORTS, MAX_BYTES).unwrap_or_default();
        // Kept for the whole run, as the ports are.
        let text: &'static str = String::from_utf8(text).unwrap_or_default().leak();
        let mut loaded = Ports {
            all: Vec::new(),
            by_code: HashMap::new(),
            by_name: HashMap::new(),
        };
        for line in text.lines() {
            let mut fields = line.split('\t');
            let mut next = || fields.next().unwrap_or_default();
            let (code, port) = (next(), next() == "1");
            let known = next().parse().unwrap_or(0.0);
            let (Ok(lat), Ok(lon)) = (next().parse(), next().parse()) else {
                continue;
            };
            let names: [String; 6] = std::array::from_fn(|_| next().to_owned());
            let index = loaded.all.len();
            for name in names.iter().map(|name| folded(name)) {
                if name.is_empty() {
                    continue;
                }
                let of_name = loaded.by_name.entry(name).or_default();
                if of_name.last() != Some(&index) {
                    of_name.push(index);
                }
            }
            loaded.by_code.insert(code, index);
            loaded.all.push(Port {
                code: code.to_owned(),
                port,
                known,
                lat,
                lon,
                names,
            });
        }
        loaded
    })
}

/// A name in plain capital letters, single spaces between its words, without what does
/// not name a place.
fn folded(name: &str) -> String {
    let words: Vec<String> = name
        .split(|c: char| !c.is_alphanumeric())
        .map(|word| globecraft_core::language::fold_name(word).to_uppercase())
        .filter(|word| !word.is_empty())
        .skip_while(|word| ["PORT", "OF", "DE", "HAFEN"].contains(&word.as_str()))
        .collect();
    words.join(" ")
}

/// The port whose code `text` is or begins with, blanks and dashes in it or not.
fn by_code(text: &str) -> Option<&'static Port> {
    let ports = ports();
    let find = |code: &str| {
        let code = OTHER_CODES
            .iter()
            .find(|(typed, _)| *typed == code)
            .map_or(code, |(_, code)| code);
        ports.by_code.get(code).map(|&index| &ports.all[index])
    };
    let words: Vec<&str> = text
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|word| !word.is_empty())
        .collect();
    match words[..] {
        [first, second, ..] if first.len() == 2 && second.len() == 3 => {
            find(&format!("{first}{second}"))
        }
        [first, ..] if first.len() == 5 => find(first),
        _ => None,
    }
}

/// The port of this name nearest `near`: a known port before other places.
fn by_name(text: &str, near: (f64, f64)) -> Option<&'static Port> {
    let ports = ports();
    let text = folded(text);
    let words: Vec<&str> = text.split(' ').collect();
    (1..=words.len())
        .rev()
        .map(|count| &words[..count])
        .filter(|words| !words.iter().all(|word| NOT_NAMES.contains(word)))
        .map(|words| words.join(" "))
        .filter(|name| name.len() >= 4)
        .find_map(|name| ports.by_name.get(&name))?
        .iter()
        .map(|&index| &ports.all[index])
        .min_by(|a, b| {
            let far = |port: &Port| haversine_km(near, port.at());
            b.port.cmp(&a.port).then(far(a).total_cmp(&far(b)))
        })
}

/// The port a ship's reported `destination` means, for a ship at `near` that left
/// `origin`: the last of several ("BEANR>FRLEH"), or of a shuttle's two ends the other.
pub fn destination(
    destination: &str,
    near: (f64, f64),
    origin: Option<&Port>,
) -> Option<&'static Port> {
    let text = destination.trim().to_uppercase();
    let find = |part: &str| by_code(part).or_else(|| by_name(part, near));
    let shuttle = text.contains("<");
    let parts: Vec<&str> = text
        .split(['>', '<', '/'])
        .flat_map(|part| part.split("=="))
        .map(|part| part.trim_matches(|c: char| !c.is_alphanumeric()))
        .filter(|part| !part.is_empty())
        .collect();
    let parts = match parts[..] {
        // "GBLGP-SEGOT": two codes, not a name with a dash.
        [one] => match one.split_once('-') {
            Some((from, to)) if by_code(from).is_some() && by_code(to).is_some() => vec![from, to],
            _ => vec![one],
        },
        _ => parts,
    };
    let mut found = parts.iter().rev().filter_map(|part| find(part));
    if shuttle {
        found.find(|port| origin.is_none_or(|origin| origin.code != port.code))
    } else {
        // The last must be known: the one before it is where the ship came from.
        find(parts.last()?)
    }
}

/// The port a ship at `at` lies in: the nearest, but rather the well-known one than a
/// basin of it with a code of its own.
pub fn at(at: (f64, f64)) -> Option<&'static Port> {
    ports()
        .all
        .iter()
        .filter(|port| (port.lat - at.0).abs() < 0.3)
        .map(|port| (haversine_km(at, port.at()), port))
        .filter(|(km, port)| *km <= if port.port { PORT_KM } else { PLACE_KM })
        .max_by(|(a, x), (b, y)| {
            let score = |km: f64, port: &Port| port.known.sqrt() / (km + 2.0);
            let ports = x.port.cmp(&y.port);
            ports.then(score(*a, x).total_cmp(&score(*b, y)))
        })
        .map(|(_, port)| port)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_destination_as_crews_type_it_finds_its_port() {
        let north_sea = (52.0, 3.0);
        let code = |text: &str| destination(text, north_sea, None).map(|port| port.code.as_str());
        for (typed, port) in [
            ("NLRTM", "NLRTM"),
            ("SG SIN", "SGSIN"),
            ("BEANR >FRLEH", "FRLEH"),
            ("BEANT>MAPTM", "MAPTM"),
            ("NL RTM HAR UK VV", "NLRTM"),
            ("ROTTERDAM", "NLRTM"),
            ("ANTWERPEN 614", "BEANR"),
            ("FALMOUTH FOR ORDER", "GBFAL"),
            ("SANTOS", "BRSSZ"),
        ] {
            assert_eq!(code(typed), Some(port), "{typed}");
        }
        for nowhere in ["FOR ORDERS", "?", "", "HARBOUR TUG", "SUNK INNER ANCH"] {
            assert_eq!(code(nowhere), None, "{nowhere}");
        }
        // A shuttle goes to the end it did not come from.
        let felixstowe = at((51.95, 1.32)).unwrap();
        let to = destination("NLVLA<>GBFXT", north_sea, Some(felixstowe)).unwrap();
        assert_ne!(to.code, "GBFXT");
    }

    #[test]
    fn a_berth_belongs_to_its_port() {
        assert_eq!(at((53.53, 9.92)).unwrap().name(Lang::En), "Hamburg");
        assert_eq!(at((53.53, 9.92)).unwrap().name(Lang::Ja), "ハンブルク");
        assert!(at((45.0, -30.0)).is_none(), "the Atlantic is no port");
    }
}
