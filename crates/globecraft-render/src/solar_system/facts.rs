//! What is told of a thing of the solar system: its sort, how far away and how fast it is.
use super::{EARTH, Extra, Heavens, Thing, planet_orbits};
use crate::space_view::KM_PER_AU;
use globecraft_core::language::Lang;
use globecraft_core::numbers::{decimal, size, whole};
use globecraft_core::orbits::{day_of_unix, unix_of_day};
use globecraft_data::small_bodies::Pass;

const LIGHT_KM_PER_SECOND: f64 = 299_792.458;
/// GM of the Sun, km³/s².
const SUN_PULL_KM: f64 = 1.327_124_4e11;

/// A distance: in km near by, in millions of km, and in au with it.
pub fn far(au: f64, lang: Lang) -> String {
    let km = au * KM_PER_AU;
    if km < 1e7 {
        if km < 10.0 {
            let metres = whole((km * 1_000.0).round(), lang);
            return lang.format("space-metres", &[("count", metres.into())]);
        }
        let rounded = if km < 1e4 {
            km.round()
        } else {
            (km / 100.0).round() * 100.0
        };
        return lang.format("space-km", &[("count", whole(rounded, lang).into())]);
    }
    let millions = km / 1e6;
    let millions = if millions < 100.0 {
        decimal(millions, 1, lang)
    } else {
        whole(millions.round(), lang)
    };
    let args = [
        ("count", millions.into()),
        (
            "au",
            decimal(au, if au < 10.0 { 2 } else { 1 }, lang).into(),
        ),
    ];
    lang.format("space-million-km", &args)
}

fn light_time(au: f64, lang: Lang) -> String {
    let secs = au * KM_PER_AU / LIGHT_KM_PER_SECOND;
    if secs < 100.0 {
        lang.format("world-seconds", &[("count", decimal(secs, 1, lang).into())])
    } else if secs < 5_400.0 {
        lang.format(
            "world-minutes",
            &[("count", whole((secs / 60.0).round(), lang).into())],
        )
    } else {
        lang.format(
            "world-hours",
            &[("hours", decimal(secs / 3_600.0, 1, lang).into())],
        )
    }
}

fn period(days: f64, lang: Lang) -> String {
    if days < 730.0 {
        let digits = usize::from(days < 100.0);
        lang.format(
            "world-days",
            &[("days", decimal(days, digits, lang).into())],
        )
    } else {
        let years = days / 365.25;
        let digits = usize::from(years < 100.0);
        lang.format(
            "space-years",
            &[("years", decimal(years, digits, lang).into())],
        )
    }
}

/// A word for what something is.
pub fn kind(thing: &Thing, lang: Lang, extra: &Extra) -> String {
    match thing {
        Thing::Sun => lang.text("night-star").to_owned(),
        Thing::Planet(_) => lang.text("night-planet").to_owned(),
        Thing::Moon | Thing::MoonOf(_) | Thing::Companion(_) => {
            let host = thing.goes_round().map(|(host, _)| host).unwrap_or_default();
            let planet = host.name(lang, extra);
            lang.format("night-moon-of", &[("planet", planet.into())])
        }
        Thing::Small(designation) => {
            let Some(body) = extra.small(designation) else {
                return lang.text("space-asteroid").to_owned();
            };
            lang.text(body.sort()).to_owned()
        }
    }
}

/// What is known of something at the time shown.
///
/// `day_words` writes a moment's day, `pass` is its next one by the Earth.
pub fn lines(
    thing: &Thing,
    lang: Lang,
    (heavens, extra): (&Heavens, &Extra),
    pass: Option<&Pass>,
    day_words: impl Fn(f64) -> String,
) -> Vec<String> {
    let small = match thing {
        Thing::Small(designation) => extra.small(designation),
        _ => None,
    };
    let unix = unix_of_day(heavens.day);
    let place = heavens.place(thing, extra);
    let mut lines = Vec::new();
    match small {
        Some(body) => {
            if let Some((km, measured)) = body.size_km() {
                lines.push(size(km, measured, lang));
            }
        }
        None => lines.push(size(2.0 * thing.radius_km(extra), true, lang)),
    }
    let from_sun = place.length();
    let from_earth = place.distance(heavens.planets[EARTH]);
    if *thing != Thing::Sun {
        let args = [("far", far(from_sun, lang).into())];
        lines.push(lang.format("space-from-sun", &args));
    }
    if *thing != Thing::Planet(EARTH) {
        let args = [
            ("far", far(from_earth, lang).into()),
            ("light", light_time(from_earth, lang).into()),
        ];
        lines.push(lang.format("space-from-earth", &args));
    }
    let round = match thing {
        Thing::Planet(planet) => {
            let orbits = planet_orbits(heavens.day);
            orbits.map(|(planets, _)| planets[*planet])
        }
        _ => small.map(|body| body.orbit),
    };
    if let Some(orbit) = round {
        let half = orbit.half_length_au();
        let inverse = if half.is_finite() {
            1.0 / half
        } else {
            (orbit.eccentricity - 1.0) / -orbit.perihelion_au
        };
        let speed = (SUN_PULL_KM / KM_PER_AU * (2.0 / from_sun - inverse))
            .max(0.0)
            .sqrt();
        let args = [("speed", decimal(speed, 1, lang).into())];
        lines.push(lang.format("space-speed", &args));
        lines.push(match orbit.period_days() {
            Some(days) => lang.format("space-round-sun", &[("time", period(days, lang).into())]),
            None => lang.text("space-never-back").to_owned(),
        });
    }
    if let Some((host, days)) = thing.goes_round() {
        let away = place.distance(heavens.place(&host, extra));
        let args = [
            ("planet", host.name(lang, extra).into()),
            ("far", far(away, lang).into()),
            ("time", period(days, lang).into()),
        ];
        lines.push(lang.format("space-round-planet", &args));
    }
    if let Some(body) = small.filter(|body| body.comet) {
        if let Some(magnitude) = body.magnitude(from_sun, from_earth) {
            let args = [
                ("magnitude", decimal(magnitude, 1, lang).into()),
                ("how", lang.text(seen_with(magnitude)).into()),
            ];
            lines.push(lang.format("space-magnitude", &args));
        }
        // The perihelion nearest to the time shown.
        let mut day = body.orbit.perihelion_day;
        if let Some(period) = body.orbit.period_days() {
            day += period * ((day_of_unix(unix) - day) / period).round();
        }
        let args = [
            ("day", day_words(unix_of_day(day)).into()),
            ("far", far(body.orbit.perihelion_au, lang).into()),
        ];
        lines.push(lang.format("space-perihelion", &args));
    }
    if let Some(pass) = pass {
        let args = [
            ("day", day_words(pass.unix).into()),
            ("far", far(pass.distance_au, lang).into()),
        ];
        lines.push(lang.format("space-passes", &args));
    }
    lines
}

/// What one needs to see something of a magnitude.
fn seen_with(magnitude: f64) -> &'static str {
    match magnitude {
        ..5.5 => "space-by-eye",
        ..9.5 => "space-by-binoculars",
        ..14.0 => "space-by-telescope",
        _ => "space-by-large-telescope",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn distances_and_sizes_are_told_in_fitting_units() {
        assert!(far(0.002_57, Lang::En).starts_with("384,500 km"));
        assert!(far(1.0, Lang::De).contains("150"), "{}", far(1.0, Lang::De));
        assert!(light_time(1.0, Lang::En).starts_with("8 "));
        assert!(period(365.25 * 11.86, Lang::De).starts_with("11,9"));
        assert!(size(0.34, true, Lang::En).contains("340"));
        assert_eq!(globecraft_core::numbers::metres(0.127, Lang::En), "130");
        for (magnitude, key) in [(2.0, "eye"), (8.0, "binoculars"), (12.0, "telescope")] {
            assert!(seen_with(magnitude).ends_with(key));
        }
    }

    #[test]
    fn small_bodies_have_their_sorts() {
        let extra = Extra::default();
        let kind = |designation: &str| extra.small(designation).unwrap().sort();
        assert_eq!(kind("134340"), "space-dwarf-planet");
        assert_eq!(kind("4"), "space-main-belt");
        assert_eq!(kind("99942"), "space-near-earth");
        assert_eq!(kind("1P"), "space-comet");
        assert_eq!(kind("2025 N1"), "space-interstellar");
        assert_eq!(kind("617"), "space-trojan");
    }
}
