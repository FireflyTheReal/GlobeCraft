//! The night sky for the host to draw: what shows over a place at a moment
//! ([`night_sky`], which needs no globe and runs on any thread), what is known of a star
//! picked there, and how bright cities make the sky.
use crate::{Globe, jobs::Slot};
use globecraft_core::celestial::SkyBodyKind;
use globecraft_data::deep_sky::OBJECTS;
use globecraft_data::encyclopedia::{self, Beginning};
use globecraft_data::light_pollution;
use globecraft_data::night_sky::{CONSTELLATIONS, Constellation, Kind, STARS, constellation};
use globecraft_render::close_up::{MoonStands, close_up as disc_of};
use globecraft_render::horizon::Land;
use globecraft_render::night_sky::{
    Direction, NightSky, PICTURE_COLUMNS, Wanted, Watcher, faint_stars_about, next_crossing,
    night_sky as sky_over, star_colour, whereabouts,
};
use serde_json::{Value, json};
use std::time::{Duration, Instant};

/// The sky's picture: half a degree a row.
const PICTURE_ROWS: usize = 184;
/// Without an answer (no network) the map is asked again this much later.
const AGAIN_AFTER: Duration = Duration::from_secs(20);
/// A place this near the last one has the same sky glow, degrees.
const SAME_PLACE_DEG: f64 = 0.02;

/// The sky `watcher` sees as the host reads it: whole numbers, those with a point as
/// their bits. `darkness, darkest, faintest`; how many stars, bodies, lines, names,
/// objects, picture columns and rows there are; then
/// - for each star its index, bearing, height, magnitudes over the faintest, colour;
/// - for each body its kind (0 the Sun, 1 the Moon, then the planets outwards), bearing,
///   height, magnitude, magnitudes over the faintest, lit share, where its light comes
///   from, its distance in km, and the bearing and height of a place a little north of it;
/// - for each line its constellation, and the bearing and height of both ends;
/// - for each constellation the bearing and height of its name;
/// - for each galaxy, nebula and cluster its index, bearing, height, those of a place a
///   little north of it, magnitudes over the faintest, and how it stands out;
/// - the picture (`NightSky::picture`), a colour a pixel.
pub fn night_sky(watcher: &Watcher, land: &Land) -> Vec<i32> {
    let Ok(sky) = sky_over(watcher, land) else {
        return Vec::new();
    };
    let NightSky {
        stars,
        bodies,
        lines,
        names,
        objects,
        ..
    } = &sky;
    let mut flat = Flat(Vec::with_capacity(
        PICTURE_COLUMNS * PICTURE_ROWS + 5 * stars.len() + 5 * lines.len() + 512,
    ));
    for value in [sky.darkness, sky.darkest, sky.faintest] {
        flat.number(value as f32);
    }
    for count in [
        stars.len(),
        bodies.len(),
        lines.len(),
        names.len(),
        objects.len(),
        PICTURE_COLUMNS,
        PICTURE_ROWS,
    ] {
        flat.0.push(count as i32);
    }
    for star in stars {
        flat.0.push(star.index as i32);
        flat.direction(star.at);
        flat.number(star.over_faintest);
        let colour = star_colour(STARS[star.index].colour_index) * 255.0;
        flat.colour(colour.to_array().map(|channel| channel as u8));
    }
    for body in bodies {
        flat.0.push(body.kind.map_or(0, kind_code));
        flat.direction(body.at);
        for value in [
            body.magnitude,
            body.over_faintest,
            body.lit,
            body.lit_towards,
            body.distance_km as f32,
        ] {
            flat.number(value);
        }
        flat.direction(body.north);
    }
    for (constellation, ends) in lines {
        flat.0.push(*constellation as i32);
        ends.iter().for_each(|end| flat.direction(*end));
    }
    names.iter().for_each(|name| flat.direction(*name));
    for object in objects {
        flat.0.push(object.index as i32);
        flat.direction(object.at);
        flat.direction(object.north);
        flat.number(object.bright);
        flat.number(object.stands_out);
    }
    for colour in sky.picture(PICTURE_ROWS) {
        flat.colour(colour);
    }
    flat.0
}

/// The stars only a glass shows about a direction: for each its bearing, height, how many
/// magnitudes it is over the faintest seen, and its colour.
pub fn faint_stars(
    watcher: &Watcher,
    land: &Land,
    about: Direction,
    radius_deg: f64,
) -> Vec<i32> {
    let stars = faint_stars_about(watcher, land, about, radius_deg).unwrap_or_default();
    let mut flat = Flat(Vec::with_capacity(stars.len() * 4));
    for star in stars {
        flat.direction(star.at);
        flat.number(star.over_faintest);
        let colour = star_colour(Some(star.colour_index)) * 255.0;
        flat.colour(colour.to_array().map(|channel| channel as u8));
    }
    flat.0
}

/// The disc of a body (0 the Sun, 1 the Moon, then the planets outwards) drawn near, from
/// a place on Earth, `side` pixels wide: how far it reaches from its middle, seconds of
/// arc; its pixels a side; how many moons; for each its index in `planets::MOONS`, how far
/// east and north of the middle it stands, its radius (seconds of arc), its magnitude and
/// how it stands (0 beside, 1 in front, 2 behind, 3 in the shadow); then its pixels,
/// covering as much as they hide.
pub fn close_up(lat: f64, lon: f64, unix: f64, body: usize, side: usize) -> Vec<i32> {
    let kind = BODIES.get(body).copied();
    let Some(seen) = kind.and_then(|kind| disc_of(lat, lon, unix, kind, side)) else {
        return Vec::new();
    };
    let mut flat = Flat(Vec::with_capacity(3 + 6 * 8 + seen.light.len()));
    flat.number(seen.half_arcsec as f32);
    flat.0.push(seen.side as i32);
    flat.0.push(seen.moons.len() as i32);
    for moon in &seen.moons {
        flat.0.push(moon.index as i32);
        let far = [moon.east_arcsec, moon.north_arcsec, moon.radius_arcsec];
        far.into_iter().for_each(|value| flat.number(value as f32));
        flat.number(moon.magnitude as f32);
        flat.0.push(match moon.stands {
            MoonStands::Beside => 0,
            MoonStands::InFront => 1,
            MoonStands::Behind => 2,
            MoonStands::InShadow => 3,
        });
    }
    let pixels = seen.light.iter().zip(&seen.covers);
    flat.0.extend(pixels.map(|(light, covers)| {
        // A host multiplies a colour by how much it covers.
        let whole = |channel: u8| {
            let shown = u16::from(channel) * 255 / u16::from(*covers).max(1);
            shown.min(255) as u8
        };
        let [red, green, blue] = light.map(whole);
        i32::from_be_bytes([*covers, red, green, blue])
    }));
    flat.0
}

struct Flat(Vec<i32>);

impl Flat {
    fn number(&mut self, value: f32) {
        self.0.push(value.to_bits().cast_signed());
    }
    fn direction(&mut self, at: Direction) {
        self.number(at.bearing);
        self.number(at.up);
    }
    fn colour(&mut self, [red, green, blue]: [u8; 3]) {
        self.0.push(i32::from_be_bytes([255, red, green, blue]));
    }
}

const BODIES: [Option<SkyBodyKind>; 9] = [
    None,
    Some(SkyBodyKind::Moon),
    Some(SkyBodyKind::Mercury),
    Some(SkyBodyKind::Venus),
    Some(SkyBodyKind::Mars),
    Some(SkyBodyKind::Jupiter),
    Some(SkyBodyKind::Saturn),
    Some(SkyBodyKind::Uranus),
    Some(SkyBodyKind::Neptune),
];

fn kind_code(kind: SkyBodyKind) -> i32 {
    match kind {
        SkyBodyKind::Moon => 1,
        SkyBodyKind::Mercury => 2,
        SkyBodyKind::Venus => 3,
        SkyBodyKind::Mars => 4,
        SkyBodyKind::Jupiter => 5,
        SkyBodyKind::Saturn => 6,
        SkyBodyKind::Uranus => 7,
        SkyBodyKind::Neptune => 8,
    }
}

/// How bright cities make the sky over the place last asked about, and the article read
/// last.
#[derive(Default)]
pub(crate) struct Night {
    at: Option<(f64, f64)>,
    asked: Option<Instant>,
    city: Slot<Option<f64>>,
    city_mcd: Option<f64>,
    waiting: bool,
    title: String,
    article: Slot<Option<Beginning>>,
}

impl Globe {
    /// Where a `kind` ("star", "body", "figure", "object" or "small") of the sky stands over a place, seen or
    /// not: `{"bearing", "up"}`; with `crossing` also `{"next", "rising"}`, when it next passes
    /// the horizon, if it does within a day.
    pub(crate) fn sky_place(
        &self,
        (kind, index): (&str, usize),
        (lat, lon): (f64, f64),
        unix: f64,
        crossing: bool,
    ) -> Option<Value> {
        let wanted = match kind {
            "star" => Wanted::Fixed(STARS.get(index)?.direction),
            "figure" => Wanted::Fixed(CONSTELLATIONS.get(index)?.middle),
            "object" => Wanted::Fixed(OBJECTS.get(index)?.direction),
            "body" => Wanted::Body(*BODIES.get(index)?),
            "small" => Wanted::Fixed(self.sky_small_direction(index, unix)?),
            _ => return None,
        };
        let at = whereabouts(lat, lon, unix, wanted)?;
        let next = crossing.then(|| next_crossing(lat, lon, unix, wanted));
        let next = next.flatten();
        Some(json!({
            "bearing": at.bearing,
            "up": at.up,
            "next": next.map(|(unix, _)| unix),
            "rising": next.map(|(_, rising)| rising),
        }))
    }

    /// How much light cities add straight up over a place, `{"mcd"}` or, until it is
    /// known, `{"loading"}`.
    pub(crate) fn city_light(&mut self, lat: f64, lon: f64) -> Value {
        let night = &mut self.night;
        let near = |(old_lat, old_lon): (f64, f64)| {
            (old_lat - lat).abs() < SAME_PLACE_DEG && (old_lon - lon).abs() < SAME_PLACE_DEG
        };
        if !night.at.is_some_and(near) {
            // The answer for the place before is not for this one.
            (night.at, night.city, night.city_mcd) = (Some((lat, lon)), Slot::default(), None);
            (night.asked, night.waiting) = (None, false);
        }
        if let Some(answer) = night.city.take() {
            (night.city_mcd, night.waiting) = (answer, false);
        }
        let due = night
            .asked
            .is_none_or(|asked| asked.elapsed() > AGAIN_AFTER);
        if night.city_mcd.is_none() && !night.waiting && due {
            (night.asked, night.waiting) = (Some(Instant::now()), true);
            let out = night.city.clone();
            self.runtime.spawn(async move {
                let answer = light_pollution::over(lat, lon).await;
                if let Err(error) = &answer {
                    globecraft_data::log_line!("light pollution: {error}");
                }
                out.put(answer.ok());
            });
        }
        match self.night.city_mcd {
            Some(mcd) => json!({ "mcd": mcd }),
            None => json!({ "loading": self.night.waiting }),
        }
    }

    /// The names of the stars that have one (`[index, name, international name]`), and of the constellations
    /// (`[name, rank]`), in the globe's language.
    pub(crate) fn sky_names(&self) -> Value {
        let named = STARS.iter().enumerate();
        let named = named.filter(|(_, star)| !star.name.is_empty());
        let stars: Vec<Value> = named
            .map(|(index, star)| json!([index, star.name_in(self.lang), star.name]))
            .collect();
        let all = CONSTELLATIONS.iter();
        let constellations: Vec<Value> = all
            .map(|one| json!([one.name(self.lang), one.rank]))
            .collect();
        // Name, designation, common English name, kind, and how large (minutes of arc),
        // turned (degrees) and bright each is; its key, and how wide its picture is.
        let objects: Vec<Value> = OBJECTS
            .iter()
            .map(|one| {
                json!([
                    one.name(self.lang),
                    one.designation,
                    one.common(),
                    one.kind.code(),
                    one.size.0,
                    one.size.1,
                    one.turned,
                    one.magnitude,
                    one.key,
                    one.picture().map_or(0.0, |picture| picture.side),
                ])
            })
            .collect();
        json!({ "stars": stars, "constellations": constellations, "objects": objects })
    }

    /// What is known of a star of the table.
    pub(crate) fn star(&self, index: usize) -> Option<Value> {
        let star = STARS.get(index)?;
        let place = constellation(star.constellation).map(|one| one.name(self.lang));
        Some(json!({
            "name": star.name_in(self.lang),
            "letter": star.letter,
            "code": star.constellation,
            "constellation": place,
            "hipparcos": star.hipparcos,
            "magnitude": star.magnitude,
            "light_years": star.light_years,
            "suns": star.suns,
            "kelvins": star.kelvins(),
            "colour": star.colour_name(),
            "kind": match star.kind() {
                Kind::MainSequence => "main",
                Kind::Subgiant => "subgiant",
                Kind::Giant => "giant",
                Kind::Supergiant => "supergiant",
            },
            "article": star.article(self.lang),
        }))
    }

    /// What is known of a galaxy, nebula or cluster beyond its name.
    pub(crate) fn object(&self, index: usize) -> Option<Value> {
        let one = OBJECTS.get(index)?;
        Some(json!({
            "light_years": one.light_years,
            "article": one.article(self.lang),
            "credit": one.picture().map(|picture| picture.credit),
            "credit_url": one.picture().map(|picture| picture.page),
        }))
    }

    /// What is told of a constellation: its Latin name and its brightest star.
    pub(crate) fn constellation(&self, index: usize) -> Option<Value> {
        let one: &Constellation = CONSTELLATIONS.get(index)?;
        let brightest = STARS
            .iter()
            .position(|star| star.constellation == one.code)?;
        let latin = one.name(globecraft_core::language::Lang::En);
        Some(json!({
            "name": one.name(self.lang),
            "latin": latin,
            "brightest": brightest,
            "brightest_name": STARS[brightest].name_in(self.lang),
            "article": one.article(self.lang),
        }))
    }

    /// The beginning of an article of the globe's language: `{"text", "url"}`, empty when
    /// there is none; nothing while it is awaited.
    pub(crate) fn article(&mut self, title: &str) -> Option<Value> {
        if self.night.title != title {
            title.clone_into(&mut self.night.title);
            self.night.article = Slot::default();
            let (out, lang, title) = (self.night.article.clone(), self.lang, title.to_owned());
            self.runtime.spawn(async move {
                let answer = encyclopedia::beginning(lang, &title).await;
                out.put(answer.unwrap_or_else(|error| {
                    globecraft_data::log_line!("article {title}: {error}");
                    None
                }));
            });
        }
        let answer = self.night.article.take()?;
        // Asked again, it is read again.
        self.night.title.clear();
        Some(answer.map_or_else(
            || json!({}),
            |beginning| json!({ "text": beginning.text, "url": beginning.url }),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sky_is_told_as_long_as_its_counts_say() {
        let g = crate::tests::globe();
        // Jena on 10 December 2026, 21:00 UTC.
        let watcher = Watcher {
            through_ground: false,
            lat: 50.927,
            lon: 11.589,
            height_m: 150.0,
            unix: 1_796_936_400.0,
            city_mcd: 1.0,
            gain: 0.0,
        };
        let flat = night_sky(&watcher, &Land::default());
        let number = |at: usize| f32::from_bits(flat[at].cast_unsigned());
        assert!((19.0..20.5).contains(&number(0)), "{}", number(0));
        let counts: Vec<usize> = flat[3..10].iter().map(|count| *count as usize).collect();
        let [stars, bodies, lines, names, objects, columns, rows] = counts[..] else {
            panic!("{counts:?}");
        };
        assert!(stars > 100 && lines > 100, "{counts:?}");
        assert_eq!((bodies, names), (9, CONSTELLATIONS.len()));
        let long =
            10 + 5 * stars + 10 * bodies + 5 * lines + 2 * names + 7 * objects + columns * rows;
        assert_eq!(flat.len(), long);
        // The brightest first: Sirius has risen.
        assert_eq!(STARS[flat[10] as usize].name, "Sirius");
        // Each body's number leads back to it, and what is told alone is the same.
        for body in 0..bodies {
            let at = 10 + 5 * stars + 10 * body;
            let kind = flat[at] as usize;
            let alone = g.sky_place(("body", kind), (50.927, 11.589), 1_796_936_400.0, true);
            let up = alone.unwrap()["up"].as_f64().unwrap();
            assert!(
                (up - f64::from(number(at + 2))).abs() < 0.01,
                "{kind}: {up}"
            );
        }
        assert_eq!(g.sky_place(("star", 99_999), (0.0, 0.0), 0.0, false), None);
        // The picture's last pixel is opaque.
        assert_eq!(flat[long - 1].cast_unsigned() >> 24, 255);
    }

    /// The app keeps lists of its own beside the table of the moons: one that is shorter
    /// ends it when such a moon is touched, as Phobos did.
    #[test]
    fn the_app_knows_every_moon() {
        use globecraft_core::planets::MOONS;
        let app = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../mobile/android/app/src/main"
        );
        let read = |path: &str| std::fs::read_to_string(format!("{app}/{path}")).unwrap();
        for lang in ["", "-de", "-es", "-fr", "-ja", "-pt-rBR"] {
            let texts = read(&format!("res/values{lang}/strings.xml"));
            for list in ["moon_names", "moon_articles"] {
                let (_, rest) = texts.split_once(&format!("name=\"{list}\"")).unwrap();
                let (items, _) = rest.split_once("</string-array>").unwrap();
                let count = items.matches("<item>").count();
                assert_eq!(count, MOONS.len(), "{list}{lang}");
            }
        }
        let discs = read("java/app/globecraft/mobile/Discs.kt");
        let (_, reach) = discs.split_once("MOON_REACH = floatArrayOf(").unwrap();
        let (reach, _) = reach.split_once(')').unwrap();
        assert_eq!(reach.split(',').count(), MOONS.len());
    }
}
