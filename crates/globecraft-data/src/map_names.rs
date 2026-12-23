//! Which of a feature's names the map shows: the app's language's, from the tags of
//! OpenMapTiles' tiles (`name`, `name_en`, `name:latin`, `name:de`…). For the vector
//! sets (roads, railways and airports, places of interest); the borders keep a town's
//! names in every language (`crate::boundaries`).
use globecraft_core::language::Lang;
use std::sync::atomic::{AtomicU8, Ordering};

/// The language's place in [`Lang::ALL`].
static LANGUAGE: AtomicU8 = AtomicU8::new(0);

/// The map's names follow this language: tiles already read are read again.
pub fn set_language(lang: Lang) {
    let place = Lang::ALL.iter().position(|known| *known == lang);
    LANGUAGE.store(place.unwrap_or_default() as u8, Ordering::Relaxed);
}

pub(crate) fn language() -> Lang {
    let place = usize::from(LANGUAGE.load(Ordering::Relaxed));
    Lang::ALL.get(place).copied().unwrap_or(Lang::En)
}

/// A feature's name for `lang`, `text` reading its tags: [`own`], else English.
pub(crate) fn pick(lang: Lang, text: impl Fn(&str) -> Option<String>) -> Option<String> {
    own(lang, &text)
        .or_else(|| text("name_en"))
        .or_else(|| text("name:latin"))
        .or_else(|| text("name"))
}

/// The name in a language other than English, else the local one when that is in Latin
/// letters: "Karlův most" says more to a German than "Charles Bridge".
pub(crate) fn own<T: PartialEq>(lang: Lang, text: impl Fn(&str) -> Option<T>) -> Option<T> {
    let own = match lang {
        Lang::En => return None,
        Lang::PtBr => text("name:pt"),
        Lang::Es => text("name:es"),
        Lang::Fr => text("name:fr"),
        // `name_de` falls back to the local name, in whatever letters.
        Lang::De => {
            text("name:de").or_else(|| text("name_de").filter(|_| text("name_de") != text("name")))
        }
    };
    own.or_else(|| text("name").filter(|_| text("name") == text("name:latin")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_follows_the_language_then_the_place_then_english() {
        let named = |lang, tags: &[(&str, &str)]| {
            pick(lang, |tag| {
                let found = tags.iter().find(|(key, _)| *key == tag);
                found.map(|(_, name)| (*name).to_owned())
            })
        };
        let bridge = [
            ("name", "Karlův most"),
            ("name:latin", "Karlův most"),
            ("name_en", "Charles Bridge"),
            ("name_de", "Karlsbrücke"),
        ];
        assert_eq!(named(Lang::En, &bridge).unwrap(), "Charles Bridge");
        assert_eq!(named(Lang::De, &bridge).unwrap(), "Karlsbrücke");
        assert_eq!(named(Lang::PtBr, &bridge).unwrap(), "Karlův most");
        let hospital = [
            ("name", "半蔵門病院"),
            ("name:latin", "Hanzomon Hospital"),
            ("name_en", "Hanzomon Hospital"),
            ("name_de", "半蔵門病院"),
        ];
        for lang in Lang::ALL {
            assert_eq!(named(lang, &hospital).unwrap(), "Hanzomon Hospital");
        }
        assert_eq!(named(Lang::De, &[("name", "半蔵門")]).unwrap(), "半蔵門");
        assert_eq!(named(Lang::De, &[]), None);
    }
}
