//! Numbers as each language writes them.
use crate::language::Lang;

/// What a language puts between thousands, and before tenths.
fn marks(lang: Lang) -> (&'static str, &'static str) {
    match lang {
        Lang::En | Lang::Ja => (",", "."),
        Lang::Fr => ("\u{202f}", ","),
        _ => (".", ","),
    }
}

/// A whole number with its thousands apart.
pub fn whole(value: f64, lang: Lang) -> String {
    let digits = format!("{:.0}", value.abs());
    let mut text = String::new();
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            text.push_str(marks(lang).0);
        }
        text.push(digit);
    }
    if value < -0.5 {
        format!("−{text}")
    } else {
        text
    }
}

pub fn decimal(value: f64, places: usize, lang: Lang) -> String {
    format!("{value:.places$}")
        .replace('-', "−")
        .replace('.', marks(lang).1)
}

/// Kilometres as metres, two figures of them.
pub fn metres(km: f64, lang: Lang) -> String {
    let metres = (km * 1_000.0).max(1.0);
    let step = 10_f64.powf(metres.log10().floor() - 1.0).max(1.0);
    whole((metres / step).round() * step, lang)
}

/// How large something small is, in words: measured, or guessed from its brightness.
pub fn size(km: f64, measured: bool, lang: Lang) -> String {
    let (key, value) = if km < 1.0 {
        ("space-metres", metres(km, lang))
    } else if km < 20.0 {
        ("space-km", decimal(km, 1, lang))
    } else {
        ("space-km", whole(km.round(), lang))
    };
    let value = lang.format(key, &[("count", value.into())]);
    let key = if measured {
        "space-size"
    } else {
        "space-size-about"
    };
    lang.format(key, &[("size", value.into())])
}
