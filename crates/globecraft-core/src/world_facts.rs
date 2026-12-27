//! What is known of the worlds one can fly over, in the user's language.
use crate::EARTH_RADIUS_KM;
use crate::body::{Body, WorldSky};
use crate::language::Lang;
use crate::numbers::{decimal, whole};

/// A world is first seen whole, from this high over a globe of the Earth's size, km.
pub const FIRST_ALTITUDE_KM: f64 = 14_000.0;
/// What light goes in a second, km.
const LIGHT_KM_PER_SECOND: f64 = 299_792.458;
const EARTH_GRAVITY: f64 = 9.81;

/// How strongly a world pulls on its ground (m/s²), and from noon to noon there (hours).
fn known(body: Body) -> (f64, f64) {
    match body {
        Body::Moon => (1.62, 708.7),
        Body::Mercury => (3.70, 4_222.6),
        Body::Venus => (8.87, 2_802.0),
        Body::Mars => (3.73, 24.66),
        Body::Ceres => (0.28, 9.07),
        Body::Vesta => (0.25, 5.34),
        Body::Jupiter => (24.79, 9.93),
        Body::Io => (1.80, 42.5),
        Body::Europa => (1.31, 85.2),
        Body::Ganymede => (1.43, 171.7),
        Body::Callisto => (1.24, 401.6),
        Body::Saturn => (10.44, 10.7),
        Body::Mimas => (0.064, 22.6),
        Body::Enceladus => (0.113, 32.9),
        Body::Tethys => (0.146, 45.3),
        Body::Dione => (0.232, 65.7),
        Body::Rhea => (0.264, 108.5),
        Body::Titan => (1.35, 382.7),
        Body::Iapetus => (0.223, 1_917.0),
        Body::Uranus => (8.87, 17.24),
        Body::Miranda => (0.079, 33.9),
        Body::Ariel => (0.269, 60.5),
        Body::Umbriel => (0.2, 99.5),
        Body::Titania => (0.367, 208.9),
        Body::Oberon => (0.346, 323.1),
        Body::Neptune => (11.15, 16.11),
        Body::Triton => (0.779, 141.0),
        Body::Pluto | Body::Charon => (if body == Body::Pluto { 0.62 } else { 0.288 }, 153.3),
        Body::Earth | Body::Custom => (EARTH_GRAVITY, 24.0),
    }
}

/// The worlds in their groups, by the texts of their headings.
pub const GROUPS: [(&str, &[Body]); 6] = [
    (
        "world-group-near",
        &[
            Body::Earth,
            Body::Moon,
            Body::Mars,
            Body::Venus,
            Body::Mercury,
        ],
    ),
    ("world-group-small", &[Body::Vesta, Body::Ceres]),
    (
        "world-group-jupiter",
        &[
            Body::Jupiter,
            Body::Io,
            Body::Europa,
            Body::Ganymede,
            Body::Callisto,
        ],
    ),
    (
        "world-group-saturn",
        &[
            Body::Saturn,
            Body::Mimas,
            Body::Enceladus,
            Body::Tethys,
            Body::Dione,
            Body::Rhea,
            Body::Titan,
            Body::Iapetus,
        ],
    ),
    (
        "world-group-uranus",
        &[
            Body::Uranus,
            Body::Miranda,
            Body::Ariel,
            Body::Umbriel,
            Body::Titania,
            Body::Oberon,
        ],
    ),
    (
        "world-group-far",
        &[Body::Neptune, Body::Triton, Body::Pluto, Body::Charon],
    ),
];

/// The middle of the side of a world seen first: the side with the best known places.
pub fn first_look(world: Body) -> (f64, f64) {
    match world {
        Body::Moon => (-4.0, 2.0),
        // Valles Marineris and the volcanoes of Tharsis.
        Body::Mars => (4.0, -88.0),
        Body::Mercury => (20.0, 150.0),
        Body::Venus => (15.0, 20.0),
        Body::Ceres => (12.0, -120.0),
        Body::Vesta => (-10.0, 60.0),
        // The Great Red Spot.
        Body::Jupiter => (-10.0, -20.0),
        Body::Europa => (0.0, 180.0),
        Body::Mimas => (0.0, -104.0),
        // Where Voyager 2 saw them, and the heart of Pluto.
        Body::Miranda | Body::Ariel | Body::Umbriel | Body::Titania | Body::Oberon => (-55.0, 0.0),
        Body::Triton => (-25.0, 0.0),
        Body::Pluto => (22.0, 178.0),
        Body::Charon => (25.0, 0.0),
        _ => (10.0, 0.0),
    }
}

/// The name of a world.
pub fn name(lang: Lang, body: Body) -> String {
    let key = match body {
        Body::Earth => "top-earth".to_owned(),
        Body::Custom => "top-custom-planet".to_owned(),
        Body::Ceres => "world-ceres".to_owned(),
        Body::Vesta => "world-vesta".to_owned(),
        Body::Pluto => "world-pluto".to_owned(),
        Body::Charon => "world-charon".to_owned(),
        _ => match moon_index(body) {
            Some(index) => format!("night-moon-name-{index}"),
            None => format!("night-body-{}", body.code()),
        },
    };
    lang.text(&key).to_owned()
}

/// A planet's moon's place in the table of moons, which its texts are named by.
fn moon_index(body: Body) -> Option<usize> {
    let mut moons = crate::planets::MOONS.iter();
    moons.position(|moon| moon.name.eq_ignore_ascii_case(body.code()))
}

/// The title of a world's Wikipedia article.
pub fn article(lang: Lang, body: Body) -> String {
    match body {
        Body::Ceres => lang.text("world-article-ceres").to_owned(),
        Body::Vesta => lang.text("world-article-vesta").to_owned(),
        Body::Pluto => lang.text("world-article-pluto").to_owned(),
        Body::Charon => lang.text("world-article-charon").to_owned(),
        _ => {
            let key = match moon_index(body) {
                Some(index) => format!("night-moon-article-{index}"),
                None => format!("night-article-{}", body.code()),
            };
            lang.text(&key).to_owned()
        }
    }
}

/// The day of a landing as each language writes it.
pub fn day(written: &str, lang: Lang) -> String {
    let mut parts = written.split('-');
    let (Some(year), Some(month), Some(day)) = (parts.next(), parts.next(), parts.next()) else {
        return written.to_owned();
    };
    let short = |part: &str| part.trim_start_matches('0').to_owned();
    match lang {
        Lang::En => written.to_owned(),
        Lang::De => format!("{}.{}.{year}", short(day), short(month)),
        Lang::Es | Lang::Fr | Lang::PtBr => format!("{day}/{month}/{year}"),
        Lang::Ja => format!("{year}年{}月{}日", short(month), short(day)),
    }
}

/// Hours in words: in days from three of them.
fn long(hours: f64, lang: Lang) -> String {
    if hours >= 72.0 {
        let days = hours / 24.0;
        let days = decimal(days, usize::from(days < 100.0), lang);
        lang.format("world-days", &[("days", days.into())])
    } else {
        lang.format("world-hours", &[("hours", decimal(hours, 1, lang).into())])
    }
}

/// How large it is, how it pulls, how long its day is and how far away it is at `unix`;
/// `across` is how wide it is in the user's units.
pub fn lines(lang: Lang, world: Body, across: String, unix: f64) -> Vec<String> {
    let (pull, hours) = known(world);
    let times = world.radius_km() / EARTH_RADIUS_KM;
    let args = [
        ("distance", across.into()),
        ("times", decimal(times, 2, lang).into()),
    ];
    let mut lines = vec![lang.format("world-size", &args)];
    let percent = pull / EARTH_GRAVITY * 100.0;
    let percent = decimal(percent, usize::from(percent < 10.0), lang);
    lines.push(lang.format("world-gravity", &[("percent", percent.into())]));
    lines.push(lang.format("world-noon-to-noon", &[("time", long(hours, lang).into())]));
    let far = WorldSky::over(world, unix).and_then(|sky| Some(sky.earth_km?.length()));
    if let Some(far) = far {
        let secs = far / LIGHT_KM_PER_SECOND;
        let light = if secs < 100.0 {
            lang.format("world-seconds", &[("count", decimal(secs, 1, lang).into())])
        } else {
            let minutes = whole((secs / 60.0).round(), lang);
            lang.format("world-minutes", &[("count", minutes.into())])
        };
        let far = if far >= 1e7 {
            let millions = whole((far / 1e6).round(), lang);
            lang.format("night-far-millions", &[("distance", millions.into())])
        } else {
            let far = whole((far / 100.0).round() * 100.0, lang);
            lang.format("night-far-km", &[("distance", far.into())])
        };
        let args = [("far", far.into()), ("light", light.into())];
        lines.push(lang.format("world-far", &args));
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_world_is_in_a_group_and_has_its_words() {
        let grouped: Vec<Body> = (GROUPS.iter())
            .flat_map(|(_, bodies)| bodies.iter().copied())
            .collect();
        for body in Body::WORLDS {
            assert_eq!(grouped.iter().filter(|one| **one == body).count(), 1);
            for lang in Lang::ALL {
                assert!(!name(lang, body).contains("world-"));
                if body != Body::Earth {
                    let title = article(lang, body);
                    assert!(!title.contains("-article"), "{title}");
                    assert!(lines(lang, body, "1 km".into(), 1.8e9).len() >= 3);
                }
            }
        }
    }

    #[test]
    fn days_and_hours_are_written_as_each_language_does() {
        assert_eq!(day("1969-07-20", Lang::De), "20.7.1969");
        assert_eq!(day("1969-07-20", Lang::Ja), "1969年7月20日");
        assert!(long(24.66, Lang::De).starts_with("24,7"));
        assert!(long(708.7, Lang::En).starts_with("29.5"));
    }
}
