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

fn read(answer: &serde_json::Value) -> Option<Beginning> {
    let page = answer.pointer("/query/pages/0")?;
    let text = page.get("extract")?.as_str()?.trim();
    let url = page.get("fullurl")?.as_str()?;
    (!text.is_empty() && url.starts_with("https://")).then(|| Beginning {
        text: text.to_owned(),
        url: url.to_owned(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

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
