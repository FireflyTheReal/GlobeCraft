//! Asteroids, dwarf planets and comets: 11,500 orbits that come with the app
//! (`scripts/small_bodies.py`), the comets near the Sun now and the asteroids passing the
//! Earth from NASA/JPL's Small-Body Database, asked for while the solar system is shown.
use crate::http::Policy;
use globecraft_core::language::{Lang, fold_name};
use globecraft_core::orbits::{Conic, day_of_unix, unix_of_day};
use std::sync::{Arc, LazyLock, RwLock};

const MAX_TABLE_BYTES: u64 = 8 << 20;
const QUERY: &str = "https://ssd-api.jpl.nasa.gov/sbdb_query.api";
const PASSES: &str = "https://ssd-api.jpl.nasa.gov/cad.api";
const MAX_ANSWER_BYTES: u64 = 4_000_000;
/// The Julian date of J2000.
const J2000_JD: f64 = 2_451_545.0;
/// The Moon's mean distance, au.
pub const LUNAR_DISTANCE_AU: f64 = 384_400.0 / 149_597_870.7;

/// An asteroid, a dwarf planet or a comet.
#[derive(Clone, Debug, PartialEq)]
pub struct SmallBody {
    pub comet: bool,
    /// "4", "1P", "2025 N1".
    pub designation: String,
    /// "Vesta", "1P/Halley"; may be empty.
    pub name: String,
    /// JPL's sort of orbit: MBA, TJN, APO, TNO, JFc…
    pub class: String,
    pub orbit: Conic,
    /// H and G of an asteroid, M1 and K1 of a comet.
    brightness: Option<(f64, f64)>,
    pub diameter_km: Option<f64>,
    articles: String,
}

impl SmallBody {
    fn read(line: &str) -> Option<Self> {
        let mut cells = line.splitn(14, '\t');
        let comet = cells.next()? == "c";
        let mut text = || cells.next().unwrap_or_default().to_owned();
        let (designation, name, class) = (text(), text(), text());
        let mut number = || text().parse::<f64>().ok();
        let (q, e, i) = (number()?, number()?, number()?);
        let (node, perihelion, day) = (number()?, number()?, number()?);
        let first = number();
        let second = number().unwrap_or(if comet { 10.0 } else { 0.15 });
        let diameter_km = number();
        Some(Self {
            comet,
            designation,
            name,
            class,
            orbit: Conic::new(q, e, i, node, perihelion, day),
            brightness: first.map(|first| (first, second)),
            diameter_km,
            articles: text(),
        })
    }

    /// "Vesta", "1P/Halley", "2026 YE1".
    pub fn title(&self) -> &str {
        if self.name.is_empty() {
            &self.designation
        } else {
            &self.name
        }
    }

    /// The title of its Wikipedia article in `lang`, if one is known.
    pub fn article(&self, lang: Lang) -> Option<&str> {
        let index = match lang {
            Lang::En => 0,
            Lang::De => 1,
            Lang::Es => 2,
            Lang::Fr => 3,
            Lang::Ja => 4,
            Lang::PtBr => 5,
        };
        let title = self.articles.split('\t').nth(index)?;
        let title = if title == "=" {
            self.articles.split('\t').next()?
        } else {
            title
        };
        (!title.is_empty()).then_some(title)
    }

    /// What sort of thing it is, by JPL's sort of its orbit: the key of its words.
    pub fn sort(&self) -> &'static str {
        const DWARF_PLANETS: [&str; 5] = ["1", "134340", "136199", "136108", "136472"];
        if DWARF_PLANETS.contains(&self.designation.as_str()) {
            return "space-dwarf-planet";
        }
        if self.orbit.eccentricity > 1.1 {
            return "space-interstellar";
        }
        match self.class.as_str() {
            _ if self.comet => "space-comet",
            "APO" | "ATE" | "AMO" | "IEO" => "space-near-earth",
            "TJN" => "space-trojan",
            "TNO" | "CEN" => "space-far-out",
            "MBA" | "IMB" | "OMB" => "space-main-belt",
            _ => "space-asteroid",
        }
    }

    /// Its magnitude so far from the Sun and from the Earth, au; an asteroid's as if full.
    pub fn magnitude(&self, from_sun: f64, from_earth: f64) -> Option<f64> {
        let (first, second) = self.brightness?;
        Some(if self.comet {
            first + 5.0 * from_earth.log10() + second * from_sun.log10()
        } else {
            first + 5.0 * (from_earth * from_sun).log10()
        })
    }

    /// Its magnitude as it is seen: an asteroid's with the part of it the Sun does not
    /// light (the H, G system of the IAU).
    pub fn seen_magnitude(&self, from_sun: f64, from_earth: f64, phase: f64) -> Option<f64> {
        let full = self.magnitude(from_sun, from_earth)?;
        let (_, slope) = self.brightness.filter(|_| !self.comet).unwrap_or_default();
        if self.comet {
            return Some(full);
        }
        let part = |steep: f64, power: f64| (-steep * (phase / 2.0).tan().powf(power)).exp();
        let light = (1.0 - slope) * part(3.33, 0.63) + slope * part(1.87, 1.22);
        Some(full - 2.5 * light.max(1e-6).log10())
    }

    /// How large it is, km: measured, or by its brightness for a ground of middling
    /// darkness (then `false`).
    pub fn size_km(&self) -> Option<(f64, bool)> {
        const MIDDLING_ALBEDO: f64 = 0.14;
        if let Some(measured) = self.diameter_km {
            return Some((measured, true));
        }
        let (h, _) = self.brightness.filter(|_| !self.comet)?;
        Some((
            1_329.0 / MIDDLING_ALBEDO.sqrt() * 10_f64.powf(-h / 5.0),
            false,
        ))
    }
}

static BODIES: LazyLock<Vec<SmallBody>> = LazyLock::new(|| {
    let packed: &[u8] = include_bytes!("small-bodies.bin");
    let mut text = String::new();
    let mut plain = std::io::Read::take(flate2::read::DeflateDecoder::new(packed), MAX_TABLE_BYTES);
    if let Err(error) = std::io::Read::read_to_string(&mut plain, &mut text) {
        crate::log_line!("the asteroids' table: {error}");
        return Vec::new();
    }
    text.lines().filter_map(SmallBody::read).collect()
});

/// The bodies that come with the app, the brightest asteroids first, then the comets.
pub fn bodies() -> &'static [SmallBody] {
    &BODIES
}

/// The bodies whose names or numbers answer to what is typed, the best known first: their
/// indices in `among`.
pub fn search(among: &[SmallBody], typed: &str) -> Vec<usize> {
    let typed = fold_name(typed.trim());
    if typed.is_empty() {
        return Vec::new();
    }
    let rank = |body: &SmallBody| {
        let name = fold_name(&body.name);
        let designation = fold_name(&body.designation);
        if name == typed || designation == typed {
            Some(0)
        } else if name.starts_with(&typed) {
            Some(1)
        } else {
            let mut words = body.name.split([' ', '/', '(', '-']).skip(1);
            let within = words.any(|word| fold_name(word).starts_with(&typed));
            (within || designation.starts_with(&typed) && typed.len() > 2).then_some(2)
        }
    };
    let mut found: Vec<(u8, usize)> = (among.iter().enumerate())
        .filter_map(|(index, body)| Some((rank(body)?, index)))
        .collect();
    found.sort_unstable();
    found.into_iter().map(|(_, index)| index).collect()
}

/// An asteroid coming near the Earth.
#[derive(Clone, Debug, PartialEq)]
pub struct Pass {
    pub designation: String,
    /// When it is nearest.
    pub unix: f64,
    pub distance_au: f64,
    pub km_per_second: f64,
    /// By its brightness, or measured, km.
    pub size_km: Option<f64>,
}

fn field(row: &serde_json::Value, names: &[&str], name: &str) -> Option<String> {
    let index = names.iter().position(|one| *one == name)?;
    match row.get(index)? {
        serde_json::Value::String(text) => Some(text.trim().to_owned()),
        serde_json::Value::Number(number) => Some(number.to_string()),
        _ => None,
    }
}

fn read_table(answer: &serde_json::Value, mut each: impl FnMut(&dyn Fn(&str) -> Option<String>)) {
    let names: Vec<&str> = (answer["fields"].as_array().into_iter().flatten())
        .filter_map(serde_json::Value::as_str)
        .collect();
    for row in answer["data"].as_array().into_iter().flatten() {
        each(&|name| field(row, &names, name));
    }
}

fn read_passes(answer: &serde_json::Value) -> Vec<Pass> {
    let mut passes = Vec::new();
    read_table(answer, |cell| {
        let number = |name: &str| cell(name)?.parse::<f64>().ok();
        let pass = || {
            let size = number("diameter").or_else(|| {
                // Of middling darkness.
                Some(1_329.0 / 0.14_f64.sqrt() * 10_f64.powf(-number("h")? / 5.0))
            });
            Some(Pass {
                designation: cell("des")?,
                unix: unix_of_day(number("jd")? - J2000_JD),
                distance_au: number("dist")?,
                km_per_second: number("v_rel")?,
                size_km: size,
            })
        };
        passes.extend(pass());
    });
    passes
}

fn read_bodies(answer: &serde_json::Value) -> Vec<SmallBody> {
    let mut bodies = Vec::new();
    read_table(answer, |cell| {
        let number = |name: &str| cell(name)?.parse::<f64>().ok();
        let body = || {
            let class = cell("class").unwrap_or_default();
            let comet = cell("M1").is_some() || cell("K1").is_some() || class.ends_with('c');
            let name = if comet {
                cell("full_name")
            } else {
                cell("name")
            };
            let (first, second) = if comet {
                (number("M1"), number("K1").unwrap_or(10.0))
            } else {
                (number("H"), number("G").unwrap_or(0.15))
            };
            Some(SmallBody {
                comet,
                designation: cell("pdes")?,
                name: name.unwrap_or_default(),
                class,
                orbit: Conic::new(
                    number("q")?,
                    number("e")?,
                    number("i")?,
                    number("om")?,
                    number("w")?,
                    number("tp")? - J2000_JD,
                ),
                brightness: first.map(|first| (first, second)),
                diameter_km: number("diameter"),
                articles: String::new(),
            })
        };
        bodies.extend(body());
    });
    bodies
}

async fn ask(address: &str, query: &[(&str, &str)]) -> Result<serde_json::Value, crate::Error> {
    let client = crate::http::client(Policy::Space)?;
    let bytes = crate::http::body(client.get(address).query(query), MAX_ANSWER_BYTES).await?;
    crate::http::parse_json(bytes).await
}

/// The asteroids that pass within 20 times the Moon's distance from 7 days ago to 60 days
/// on, by when they do.
pub async fn passes() -> Result<Vec<Pass>, crate::Error> {
    let query = [
        ("dist-max", "20LD"),
        ("date-min", "-7"),
        ("date-max", "+60"),
        ("diameter", "true"),
        ("sort", "date"),
    ];
    Ok(read_passes(&ask(PASSES, &query).await?))
}

const FIELDS: &str = "pdes,name,full_name,class,q,e,i,om,w,tp,H,G,M1,K1,diameter";

/// The orbit of one body as it is known now.
pub async fn body(designation: &str) -> Result<Option<SmallBody>, crate::Error> {
    // Only what designations are made of.
    let clean: String = (designation.chars())
        .filter(|sign| sign.is_ascii_alphanumeric() || " -/".contains(*sign))
        .collect();
    let only = serde_json::json!({"AND": [format!("pdes|RE|^{clean}$")]}).to_string();
    let query = [
        ("fields", FIELDS),
        ("full-prec", "true"),
        ("sb-cdata", only.as_str()),
    ];
    Ok(read_bodies(&ask(QUERY, &query).await?).into_iter().next())
}

/// The comets JPL last told of (`comets`), for the views that do not ask themselves.
static LAST_COMETS: LazyLock<RwLock<Arc<[SmallBody]>>> = LazyLock::new(Default::default);

pub fn last_comets() -> Arc<[SmallBody]> {
    LAST_COMETS
        .read()
        .map(|last| last.clone())
        .unwrap_or_default()
}

/// One by its designation, of the comets last told of or of those that come with the app.
pub fn known(designation: &str) -> Option<SmallBody> {
    let last = last_comets();
    (last.iter().chain(bodies()))
        .find(|body| body.designation == designation)
        .cloned()
}

/// The comets that are at their perihelion within a year and a half of now.
pub async fn comets(unix: f64) -> Result<Vec<SmallBody>, crate::Error> {
    let found = ask_for_comets(unix).await?;
    if let Ok(mut last) = LAST_COMETS.write() {
        *last = found.clone().into();
    }
    Ok(found)
}

async fn ask_for_comets(unix: f64) -> Result<Vec<SmallBody>, crate::Error> {
    const AROUND_DAYS: f64 = 550.0;
    let now = day_of_unix(unix) + J2000_JD;
    let (from, to) = (now - AROUND_DAYS, now + AROUND_DAYS);
    let only = serde_json::json!({"AND": [format!("tp|RG|{from:.0}|{to:.0}"), "M1|DF"]});
    let only = only.to_string();
    let query = [
        ("fields", FIELDS),
        ("full-prec", "true"),
        ("sb-kind", "c"),
        ("sb-cdata", only.as_str()),
    ];
    Ok(read_bodies(&ask(QUERY, &query).await?))
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::DVec3;

    /// 26 December 2026, 0:00 TDB.
    const DAY: f64 = 2_461_400.5 - J2000_JD;
    /// Where JPL Horizons has some of them then, and how near an orbit that does not
    /// change comes to it, au.
    const PLACES: [(&str, [f64; 3], f64); 5] = [
        ("Vesta", [1.986_811, 1.526_425, -0.287_240], 2e-3),
        ("Apophis", [0.725_789, 0.334_557, -0.000_697], 2e-3),
        ("Pluto", [20.194_238, -29.278_149, -2.707_770], 0.05),
        ("67P", [0.415_642, -4.109_170, -0.240_457], 2e-3),
        (
            "C/2025 N1 (ATLAS)",
            [-2.829_109, 14.446_577, -0.819_297],
            5e-3,
        ),
    ];

    fn named(name: &str) -> &'static SmallBody {
        &bodies()[search(bodies(), name)[0]]
    }

    #[test]
    fn bodies_are_where_jpl_has_them() {
        for (name, at, within) in PLACES {
            let place = named(name).orbit.position_au(DAY);
            let off = place.distance(DVec3::from_array(at));
            assert!(off < within, "{name}: {off} au off, {place}");
        }
    }

    #[test]
    fn they_are_found_by_name_and_number() {
        assert_eq!(named("4").name, "Vesta");
        assert_eq!(named("bopp").name, "C/1995 O1 (Hale-Bopp)");
        assert_eq!(named("67p").designation, "67P");
        assert_eq!(named("Pluto").article(Lang::De), Some("Pluto"));
        assert!(bodies().len() > 11_000);
        let halley = named("Halley");
        assert!(halley.comet && (halley.orbit.period_days().unwrap() / 365.25 - 76.0).abs() < 1.5);
        // Its perihelion of 28 July 2061.
        let next = halley.orbit.position_au(22_489.0);
        assert!((next.length() - 0.59).abs() < 0.12, "{next}");
    }

    #[test]
    fn answers_are_read() {
        let passes = read_passes(&serde_json::json!({
            "fields": ["des", "jd", "dist", "v_rel", "h", "diameter"],
            "data": [["2026 YE1", "2461400.70", "0.0479754", "4.8357", "25.698", null]],
        }));
        assert_eq!(passes.len(), 1);
        assert!((passes[0].size_km.unwrap() - 0.0258).abs() < 1e-3);
        assert!(
            (passes[0].unix - 1_798_260_480.0).abs() < 100.0,
            "{}",
            passes[0].unix
        );
        let bodies = read_bodies(&serde_json::json!({
            "fields": ["pdes", "name", "full_name", "class", "q", "e", "i", "om", "w", "tp", "H", "G", "M1", "K1", "diameter"],
            "data": [["1P", "Halley", "  1P/Halley", "HTC", "0.5748", "0.9679", "162.19", "59.10", "112.24", "2446469.97", null, null, "5.5", "8.0", "11.0"]],
        }));
        assert!(bodies[0].comet && bodies[0].title() == "1P/Halley");
        // As in 1986, 0.6 au from the Sun and 1 from the Earth.
        let magnitude = bodies[0].magnitude(0.6, 1.0).unwrap();
        assert!((magnitude - 3.7).abs() < 0.2, "{magnitude}");
    }
}
