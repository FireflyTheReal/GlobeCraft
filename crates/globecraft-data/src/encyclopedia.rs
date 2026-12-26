//! The first sentences of a Wikipedia article (CC BY-SA 4.0), by its title: what is told
//! of a star picked in the night sky.
use globecraft_core::language::Lang;

/// How much is asked for, and the largest answer read.
const SENTENCES: &str = "3";
const MAX_BYTES: u64 = 64 * 1024;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Beginning {
    pub text: String,
    /// The article's page.
    pub url: String,
}

/// Wikipedia's name for `lang` in its addresses.
fn edition(lang: Lang) -> &'static str {
    let code = lang.code();
    code.split_once('-').map_or(code, |(language, _)| language)
}

/// The beginning of `title` in `lang`'s Wikipedia; none where there is no such article.
pub async fn beginning(lang: Lang, title: &str) -> Result<Option<Beginning>, crate::Error> {
    let client = crate::http::client(crate::http::Policy::Encyclopedia)?;
    let address = format!("https://{}.wikipedia.org/w/api.php", edition(lang));
    let request = client.get(address).query(&[
        ("action", "query"),
        ("prop", "extracts|info"),
        ("inprop", "url"),
        ("exintro", "1"),
        ("explaintext", "1"),
        ("exsentences", SENTENCES),
        ("redirects", "1"),
        ("format", "json"),
        ("formatversion", "2"),
        ("titles", title),
    ]);
    let bytes = crate::http::body(request, MAX_BYTES).await?;
    Ok(read(&crate::http::parse_json(bytes).await?))
}

/// An article's text without the brackets after its first words: how the name is spoken
/// and written elsewhere. Brackets further on stay.
fn without_first_brackets(text: &str) -> String {
    let opens = |sign: char| matches!(sign, '(' | '（');
    let closes = |sign: char| matches!(sign, ')' | '）');
    let mut text = text.to_owned();
    let mut first = text.find(opens);
    while let Some(start) = first {
        if text[..start].chars().count() > FIRST_WORDS {
            break;
        }
        let mut depth = 0;
        let end = text[start..].char_indices().find_map(|(at, sign)| {
            depth += i32::from(opens(sign)) - i32::from(closes(sign));
            (depth == 0).then(|| start + at + sign.len_utf8())
        });
        let Some(end) = end else {
            break;
        };
        // "Vega (…) is": one space is left, "Vega (…), a star": none.
        let rest = text[end..].to_owned();
        let kept = text[..start].trim_end().to_owned();
        let kept_len = kept.len();
        text = kept + &rest;
        // Some have two, one right behind the other.
        let behind = text[kept_len..].trim_start();
        first = behind.starts_with(opens).then(|| text.len() - behind.len());
    }
    text
}
/// Brackets that open within so many characters are taken for those.
const FIRST_WORDS: usize = 60;

/// Without the names of templates a wiki's own upkeep left at the beginning
/// ("Vorlage:Infobox Mond/Wartung/A_Fallen").
fn without_templates(text: &str) -> &str {
    let mut rest = text.trim_start();
    while let Some((line, after)) = rest.split_once('\n') {
        let is_template = line.contains(':') && line.contains('/') && !line.contains(". ");
        if !is_template || !(line.starts_with("Vorlage:") || line.starts_with("Template:")) {
            break;
        }
        rest = after.trim_start();
    }
    rest
}

fn read(answer: &serde_json::Value) -> Option<Beginning> {
    let page = answer.pointer("/query/pages/0")?;
    let text = page.get("extract")?.as_str()?.trim();
    let url = page.get("fullurl")?.as_str()?;
    (!text.is_empty() && url.starts_with("https://")).then(|| Beginning {
        text: without_first_brackets(without_templates(text)),
        url: url.to_owned(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_wikis_upkeep_is_no_text() {
        let told = "Vorlage:Infobox Mond/Wartung/A_Fallen\nTitan ist ein Mond.\nEr ist groß.";
        assert_eq!(without_templates(told), "Titan ist ein Mond.\nEr ist groß.");
        assert_eq!(
            without_templates("Vorlage ist ein Wort."),
            "Vorlage ist ein Wort."
        );
    }

    #[test]
    fn the_first_brackets_go_and_later_ones_stay() {
        let read = without_first_brackets;
        assert_eq!(
            read("Der Uranus (IPA: [x] )(griechisch (alt) y) ist ein Planet (seit 1781)."),
            "Der Uranus ist ein Planet (seit 1781)."
        );
        assert_eq!(
            read("Vega (α Lyr), a star, shines."),
            "Vega, a star, shines."
        );
        assert_eq!(read("ベガ（Vega）は星。"), "ベガは星。");
        assert_eq!(read("Rigel (open is a star."), "Rigel (open is a star.");
        let late =
            "The International Space Station flies about the Earth every 92 minutes (or so).";
        assert_eq!(read(late), late);
    }

    #[test]
    fn an_article_begins_with_its_text_and_a_missing_one_with_nothing() {
        let page = json!({ "query": { "pages": [{
            "pageid": 1, "title": "Vega", "extract": "Vega is a star. ",
            "fullurl": "https://en.wikipedia.org/wiki/Vega",
        }] } });
        let read_page = read(&page).unwrap();
        assert_eq!(read_page.text, "Vega is a star.");
        assert_eq!(read_page.url, "https://en.wikipedia.org/wiki/Vega");
        let missing = json!({ "query": { "pages": [{ "title": "Nichts", "missing": true }] } });
        assert_eq!(read(&missing), None);
        assert_eq!((edition(Lang::PtBr), edition(Lang::De)), ("pt", "de"));
    }
}
