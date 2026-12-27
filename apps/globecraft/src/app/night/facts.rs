//! What is told of something picked in the night sky.
use super::SkyMode;
use super::names::{BODIES, InSky, MOON, body_index, planet_of};
use super::reckon::{LAND_STEPS, Reckoner, Sky};
use crate::app::time::format_zoned;
use globecraft_core::language::Lang;
use globecraft_core::numbers::{decimal, whole};
use globecraft_core::planets::MOONS;
use globecraft_data::deep_sky::{DeepObject, OBJECTS, ObjectKind};
use globecraft_data::night_sky::{CONSTELLATIONS, Kind, STARS, constellation};
use globecraft_data::satellites::{Satellite, SatelliteGroup};
use globecraft_data::small_bodies;
use globecraft_render::close_up::MoonStands;
use globecraft_render::night_sky::{
    Body, CraftSky, Direction, Wanted, Watcher, next_crossing, wanderer_direction,
};
use globecraft_render::sky_craft::CraftPass;

/// Half as wide as each body is, km, in the order of `BODIES`.
const RADII_KM: [f64; 9] = [
    695_700.0, 1_737.4, 2_440.5, 6_051.8, 3_396.2, 71_492.0, 60_268.0, 25_559.0, 24_764.0,
];
const SATURN: usize = 6;
/// Saturn's rings reach this many times as far as itself.
const RINGS_REACH: f64 = 2.27;
/// How far each moon of `MOONS` gets from its planet at most, minutes of arc.
const MOON_REACH_ARCMIN: [f64; MOONS.len()] = [
    2.3, 3.7, 6.0, 10.5, 0.5, 0.6, 0.75, 1.0, 1.4, 3.3, 9.6, 0.17, 0.25, 0.34, 0.56, 0.75, 0.28,
    0.58, 1.45, 4.5, 41.0, 0.36, 0.37, 0.37, 0.38, 0.39, 0.41, 0.41, 0.8, 0.8, 1.02,
];
const LEAST_ARCMIN: f32 = 0.2;
const OUR_MOON_ARCMIN: f32 = 31.0;
/// What binoculars (10×50) add, magnitudes.
const BINOCULARS_GAIN: f32 = 4.3;

/// Half as wide as a body looks, minutes of arc.
pub(super) fn radius_arcmin(body: &Body) -> f64 {
    let radius = RADII_KM[body_index(body.kind)];
    (radius / body.distance_km).asin().to_degrees() * 60.0
}

/// An object's length and breadth, minutes of arc.
pub(super) fn long_arcmin(one: &DeepObject) -> (f32, f32) {
    let long = one.size.0.max(LEAST_ARCMIN);
    (long, if one.size.1 > 0.0 { one.size.1 } else { long })
}

/// How large something is in the sky, degrees; for a moon its way round its planet.
pub(super) fn size_deg(what: &InSky, reckoner: &Reckoner, _unix: f64) -> Option<f64> {
    let arcmin = match what {
        InSky::Object(object) => f64::from(long_arcmin(&OBJECTS[*object]).0),
        InSky::Moon(moon) => 2.0 * MOON_REACH_ARCMIN[*moon],
        InSky::Body(body) => {
            let known = reckoner.sky.as_ref()?.body(*body)?;
            let rings = if *body == SATURN { RINGS_REACH } else { 1.0 };
            2.0 * radius_arcmin(&known.body) * rings
        }
        _ => return None,
    };
    Some(arcmin / 60.0)
}

/// The bearing in words: N, NE, E …
pub(super) fn way(lang: Lang, bearing: f32) -> String {
    let point = |quarter: usize| {
        lang.text(["night-way-0", "night-way-1", "night-way-2", "night-way-3"][quarter])
    };
    let eighth = (bearing / 45.0).round() as usize % 8;
    if eighth.is_multiple_of(2) {
        return point(eighth / 2).to_owned();
    }
    // Between two: both, that of north and south first.
    let first = if (3..=5).contains(&eighth) { 2 } else { 0 };
    let second = if eighth < 4 { 1 } else { 3 };
    format!("{}{}", point(first), point(second))
}

/// Two or three figures are enough: 548, 4.2, 88,000, 0.017.
fn figures(value: f64, lang: Lang) -> String {
    if value <= 0.0 {
        return "0".into();
    }
    let magnitude = value.log10().floor();
    let step = 10f64.powf(magnitude - if value >= 100.0 { 2.0 } else { 1.0 });
    let round = (value / step).round() * step;
    if round >= 10.0 {
        whole(round, lang)
    } else {
        decimal(
            round,
            (1.0 - round.log10().floor()).clamp(1.0, 5.0) as usize,
            lang,
        )
    }
}

/// 12, 3.4, 3.
fn short(value: f32, lang: Lang) -> String {
    let tenths = (value * 10.0).round();
    let places = usize::from(value < 9.95 && tenths % 10.0 != 0.0);
    decimal(f64::from(value), places, lang)
}

/// "3°", "12′", "50″": an angle.
pub(super) fn angle(arcmin: f32, lang: Lang) -> String {
    if arcmin >= 60.0 {
        format!("{}°", short(arcmin / 60.0, lang))
    } else if arcmin >= 1.0 {
        format!("{}′", short(arcmin, lang))
    } else {
        format!("{}″", short(arcmin * 60.0, lang))
    }
}

/// A line begins with a capital; a star's Greek letter stays as it is.
fn begun(line: &str) -> String {
    let mut letters = line.chars();
    match letters.next() {
        Some(first) if first.is_ascii_lowercase() || ('à'..='ý').contains(&first) => {
            first.to_uppercase().chain(letters).collect()
        }
        _ => line.to_owned(),
    }
}

/// What the pane shows of something picked.
#[derive(Clone, Debug, Default)]
pub(super) struct Card {
    pub title: String,
    pub under: String,
    pub lines: Vec<String>,
    /// Its article in the encyclopedia of the interface's language.
    pub article: Option<String>,
    /// Whose picture it is, and its page.
    pub credit: Option<(&'static str, &'static str)>,
    /// When it next passes, and where to look then.
    pub pass: Option<(f64, Direction)>,
}

/// For whom and when it is told.
pub(super) struct Told<'a> {
    pub lang: Lang,
    pub unix: f64,
    pub zone_secs: f64,
    pub satellites: &'a [Satellite],
}

impl Told<'_> {
    fn text(&self, key: &str) -> String {
        self.lang.text(key).to_owned()
    }

    fn with(&self, key: &str, name: &str, value: impl Into<String>) -> String {
        self.lang.format(key, &[(name, value.into().into())])
    }

    /// The hour, with the day if it is another one.
    fn clock(&self, unix: f64) -> String {
        let at = format_zoned(unix, self.zone_secs);
        let today = format_zoned(self.unix, self.zone_secs);
        let from = if at[..10] == today[..10] { 11 } else { 0 };
        at[from..16].to_owned()
    }

    fn stands(&self, at: Direction) -> String {
        if at.up < 0.0 {
            return self.text("night-below");
        }
        let height = format!("{:.0}", at.up);
        let args = [
            ("height", height.into()),
            ("way", way(self.lang, at.bearing).into()),
        ];
        self.lang.format("night-stands", &args)
    }
}

impl SkyMode {
    /// What is known of what is picked, and where it stands now.
    pub(super) fn card(&self, told: &Told<'_>) -> Option<Card> {
        let picked = self.picked.as_ref()?;
        let sky = self.reckoner.sky.as_ref()?;
        let mut card = Card {
            title: picked.name(told.lang, told.satellites),
            ..Card::default()
        };
        match picked {
            InSky::Star(star) => star_card(told, sky, *star, &mut card),
            InSky::Body(body) => body_card(told, sky, *body, &mut card),
            InSky::Moon(moon) => self.moon_card(told, *moon, &mut card),
            InSky::Figure(figure) => figure_card(told, *figure, &mut card),
            InSky::Object(object) => object_card(told, sky, *object, &mut card),
            InSky::Small(designation) => small_card(told, designation, &mut card)?,
            InSky::Craft(norad) => {
                self.craft_card(told, norad, &mut card);
                card.lines = card.lines.iter().map(|line| begun(line)).collect();
                return Some(card);
            }
        }
        if let Some(at) = self.stands(picked, told.unix) {
            let mut line = told.stands(at);
            let wanted = match picked {
                InSky::Body(body) => Some(Wanted::Body(BODIES[*body].1)),
                InSky::Moon(moon) => Some(Wanted::Body(Some(planet_of(*moon)))),
                InSky::Small(designation) => small_bodies::known(designation)
                    .and_then(|body| wanderer_direction(&body.orbit, told.unix))
                    .map(Wanted::Fixed),
                _ => picked.fixed().map(Wanted::Fixed),
            };
            let next =
                wanted.and_then(|wanted| next_crossing(self.lat, self.lon, told.unix, wanted));
            // Over the horizon, but behind a hill.
            let step = (f64::from(at.bearing) * LAND_STEPS as f64 / 360.0) as usize % LAND_STEPS;
            let land = self.reckoner.land.get(step).copied().unwrap_or_default();
            if at.up >= 0.0 && at.up < land {
                line = format!("{line} · {}", told.text("night-behind-land"));
            }
            if let Some((unix, rising)) = next {
                let key = if rising { "night-rises" } else { "night-sets" };
                line = format!("{line} · {}", told.with(key, "time", told.clock(unix)));
            }
            card.lines.push(line);
        }
        card.under = begun(&card.under);
        card.lines = card.lines.iter().map(|line| begun(line)).collect();
        Some(card)
    }

    fn moon_card(&self, told: &Told<'_>, moon: usize, card: &mut Card) {
        let planet = body_index(Some(planet_of(moon)));
        let name = told.text(&format!("night-body-{}", BODIES[planet].0));
        card.under = told.with("night-moon-of", "planet", name.clone());
        card.article = Some(told.text(&format!("night-moon-article-{moon}")));
        let disc = self.reckoner.known_disc(planet);
        let seen = disc.and_then(|disc| disc.moons.iter().find(|one| one.index == moon));
        let Some(seen) = seen else {
            return;
        };
        let magnitude = decimal(seen.magnitude, 1, told.lang);
        card.lines
            .push(told.with("night-magnitude", "magnitude", magnitude));
        let key = match seen.stands {
            MoonStands::Beside => return,
            MoonStands::InFront => "night-moon-in-front",
            MoonStands::Behind => "night-moon-behind",
            MoonStands::InShadow => "night-moon-in-shadow",
        };
        card.lines.push(told.with(key, "planet", name));
    }

    /// Where a satellite is, and when it next passes.
    fn craft_card(&self, told: &Told<'_>, norad: &str, card: &mut Card) {
        let craft = self.reckoner.craft.iter().find(|one| one.norad == norad);
        let satellite = told.satellites.iter().find(|one| one.norad == norad);
        let station = satellite.is_some_and(|one| one.group == SatelliteGroup::Station);
        let train = satellite.and_then(|one| one.train.as_ref());
        card.under = match train {
            Some(train) => told.with("night-train", "count", train.count.to_string()),
            None if station => told.text("night-space-station"),
            None => told.text("night-satellite"),
        };
        card.article = match norad {
            "25544" => Some(told.text("night-article-iss")),
            "48274" => Some(told.text("night-article-tiangong")),
            "20580" => Some(told.text("night-article-hubble")),
            _ => train.map(|_| "Starlink".to_owned()),
        };
        if let Some(one) = craft.filter(|one| one.seen.at.up > 0.0) {
            let far = whole((one.seen.distance_km / 10.0).round() * 10.0, told.lang);
            let bright = if !one.seen.lit {
                told.text("night-craft-shadow")
            } else if one.seen.over_faintest > 0.0 {
                let magnitude = decimal(one.seen.magnitude, 0, told.lang);
                told.with("night-magnitude", "magnitude", magnitude)
            } else {
                told.text("night-hidden")
            };
            card.lines.push(told.stands(one.seen.at));
            card.lines.push(told.with("night-far-km", "distance", far));
            card.lines.push(bright);
        }
        match self.reckoner.pass_of(norad) {
            None => {}
            Some(None) => card.lines.push(told.text("night-no-pass")),
            Some(Some(pass)) => {
                card.lines.push(pass_line(told, pass));
                let begins = pass.shows.map_or(pass.rise, |(from, _)| from);
                // Under way there is nothing to go to.
                card.pass = (told.unix < begins).then_some((begins, pass.highest));
            }
        }
    }
}

/// An asteroid or a comet: its sort, how bright and how far it is.
fn small_card(told: &Told<'_>, designation: &str, card: &mut Card) -> Option<()> {
    const KM_PER_AU: f64 = 149_597_870.7;
    let body = small_bodies::known(designation)?;
    card.under = told.text(body.sort());
    card.article = body.article(told.lang).map(str::to_owned);
    let anywhere = Watcher {
        lat: 0.0,
        lon: 0.0,
        height_m: 0.0,
        unix: told.unix,
        city_mcd: 0.0,
        gain: 0.0,
        through_ground: true,
    };
    let seen = CraftSky::over(&anywhere).ok()?.wanderer(&body);
    if let Some(seen) = seen {
        let magnitude = decimal(seen.magnitude, 1, told.lang);
        let far = figures(seen.from_earth_au * KM_PER_AU / 1e6, told.lang);
        card.lines
            .push(told.with("night-magnitude", "magnitude", magnitude));
        card.lines
            .push(told.with("night-far-millions", "distance", far));
    }
    Some(())
}

fn pass_line(told: &Told<'_>, pass: &CraftPass) -> String {
    let (from, to) = pass.shows.unwrap_or((pass.rise, pass.set));
    let key = if pass.shows.is_some() {
        "night-pass-seen"
    } else {
        "night-pass-unseen"
    };
    let to = format_zoned(to, told.zone_secs)[11..16].to_owned();
    told.lang.format(
        key,
        &[
            ("from", told.clock(from).into()),
            ("to", to.into()),
            ("height", format!("{:.0}", pass.highest.up).into()),
            ("way", way(told.lang, pass.highest.bearing).into()),
        ],
    )
}

fn star_card(told: &Told<'_>, sky: &Sky, index: usize, card: &mut Card) {
    let lang = told.lang;
    let star = &STARS[index];
    let kind = told.text(match star.kind() {
        Kind::MainSequence => "night-star-kind-of-main",
        Kind::Subgiant => "night-star-kind-of-subgiant",
        Kind::Giant => "night-star-kind-of-giant",
        Kind::Supergiant => "night-star-kind-of-supergiant",
    });
    let kind = star.colour_name().map_or(kind.clone(), |colour| {
        let colour = told.text(&format!("night-star-colour-{colour}"));
        let args = [("colour", colour.into()), ("kind", kind.into())];
        lang.format("night-star-kind", &args)
    });
    let within = constellation(star.constellation).map(|one| one.name(lang).to_owned());
    card.under = [Some(kind), within]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" · ");
    card.article = star.article(lang).map(str::to_owned);
    if let Some(far) = star.light_years {
        let far = figures(f64::from(far), lang);
        card.lines
            .push(told.with("night-star-far", "distance", far));
    }
    if let Some(suns) = star.suns {
        let suns = figures(f64::from(suns), lang);
        card.lines.push(told.with("night-star-suns", "times", suns));
    }
    if let Some(kelvins) = star.kelvins() {
        let celsius = ((f64::from(kelvins) - 273.0) / 100.0).round() * 100.0;
        card.lines
            .push(told.with("night-star-hot", "degrees", whole(celsius, lang)));
    }
    let magnitude = decimal(f64::from(star.magnitude), 1, lang);
    let mut bright = told.with("night-magnitude", "magnitude", magnitude);
    if !star.name.is_empty() && !star.letter.is_empty() {
        bright = format!("{} {} · {bright}", star.letter, star.constellation);
    }
    card.lines.push(bright);
    let seen = sky.stars.iter().find(|one| one.index == Some(index));
    if seen.is_some_and(|one| one.over <= 0.0) {
        card.lines.push(told.text("night-hidden"));
    }
}

fn body_card(told: &Told<'_>, sky: &Sky, index: usize, card: &mut Card) {
    let lang = told.lang;
    card.article = Some(told.text(&format!("night-article-{}", BODIES[index].0)));
    card.under = told.text(if index > MOON {
        "night-planet"
    } else if index == MOON {
        ""
    } else {
        "night-star"
    });
    let Some(known) = sky.body(index) else {
        return;
    };
    let body = &known.body;
    if index == MOON {
        let percent = format!("{:.0}", body.lit * 100.0);
        card.under = told.with("night-moon-lit", "percent", percent);
    }
    card.lines.push(if body.distance_km >= 1e6 {
        let far = whole((body.distance_km / 1e6).round(), lang);
        told.with("night-far-millions", "distance", far)
    } else {
        let far = whole((body.distance_km / 100.0).round() * 100.0, lang);
        told.with("night-far-km", "distance", far)
    });
    let size = angle(2.0 * radius_arcmin(body) as f32, lang);
    card.lines
        .push(told.with("night-object-wide", "size", size));
    if body.at.up > 0.0 && body.over_faintest <= 0.0 {
        card.lines.push(told.text("night-hidden"));
    }
}

fn figure_card(told: &Told<'_>, index: usize, card: &mut Card) {
    let one = &CONSTELLATIONS[index];
    card.article = one.article(told.lang).map(str::to_owned);
    let latin = one.name(Lang::En);
    card.under = told.text("night-constellation");
    if latin != one.name(told.lang) {
        card.under = format!("{} · {latin}", card.under);
    }
    // The table has the brightest first.
    let brightest = STARS.iter().find(|star| star.constellation == one.code);
    if let Some(star) = brightest.filter(|star| !star.name.is_empty()) {
        let name = star.name_in(told.lang);
        card.lines
            .push(told.with("night-brightest-star", "name", name));
    }
}

fn object_card(told: &Told<'_>, sky: &Sky, index: usize, card: &mut Card) {
    let lang = told.lang;
    let one = &OBJECTS[index];
    card.article = one.article(lang).map(str::to_owned);
    card.credit = one.picture().map(|picture| (picture.credit, picture.page));
    card.under = told.text(kind_key(one.kind));
    if one.designation != one.name(lang) {
        card.under = format!("{} · {}", card.under, one.designation);
    }
    if let Some(far) = one.light_years {
        card.lines.push(if far >= 1e6 {
            let far = short((far / 1e6) as f32, lang);
            told.with("night-object-far-millions", "distance", far)
        } else {
            told.with("night-star-far", "distance", figures(far, lang))
        });
    }
    let (long, broad) = long_arcmin(one);
    let size = if broad < long * 0.9 {
        format!("{} × {}", angle(long, lang), angle(broad, lang))
    } else {
        angle(long, lang)
    };
    let mut size = told.with("night-object-wide", "size", size);
    let moons = long / OUR_MOON_ARCMIN;
    if moons >= 1.5 {
        let moons = told.with("night-object-moons", "count", short(moons, lang));
        size = format!("{size} · {moons}");
    }
    card.lines.push(size);
    if let Some(seen) = sky.objects.iter().find(|seen| seen.index == index) {
        // How many magnitudes a glass must add to show it.
        let needs = sky.of.gain as f32 - seen.bright;
        card.lines.push(told.text(if seen.lost {
            "night-object-lost"
        } else if needs <= 0.0 {
            "night-object-eye"
        } else if needs <= BINOCULARS_GAIN {
            "night-object-binoculars"
        } else {
            "night-object-telescope"
        }));
    }
}

pub(super) fn kind_key(kind: ObjectKind) -> &'static str {
    match kind {
        ObjectKind::Galaxy => "night-object-kind-galaxy",
        ObjectKind::Cluster => "night-object-kind-cluster",
        ObjectKind::Globular => "night-object-kind-globular",
        ObjectKind::Planetary => "night-object-kind-planetary",
        ObjectKind::Nebula => "night-object-kind-nebula",
        ObjectKind::Remnant => "night-object-kind-remnant",
        ObjectKind::Dark => "night-object-kind-dark",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_are_told_as_each_language_writes_them() {
        assert_eq!(figures(548.3, Lang::En), "548");
        assert_eq!(figures(4.246, Lang::En), "4.2");
        assert_eq!(figures(88_140.0, Lang::En), "88,100");
        assert_eq!(figures(0.0172, Lang::De), "0,017");
        assert_eq!(whole(1_234_567.0, Lang::De), "1.234.567");
        assert_eq!(short(3.02, Lang::En), "3");
        assert_eq!(short(2.54, Lang::De), "2,5");
        assert_eq!(angle(31.0, Lang::En), "31′");
        assert_eq!(angle(178.0, Lang::En), "3°");
        assert_eq!(angle(0.8, Lang::En), "48″");
        assert_eq!(decimal(-1.46, 1, Lang::En), "−1.5");
    }

    #[test]
    fn the_ways_of_the_compass_have_north_and_south_first() {
        let ways: Vec<String> = (0..9).map(|n| way(Lang::En, n as f32 * 45.0)).collect();
        assert_eq!(ways, ["N", "NE", "E", "SE", "S", "SW", "W", "NW", "N"]);
    }
}
