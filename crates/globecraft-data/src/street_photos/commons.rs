//! Photos on Wikimedia Commons with the place they were taken at: a layer of its own
//! beside the street-level photos. The places come from the wiki's search by coordinates,
//! one question for each tile; a photo and whose it is only when it is picked. Every
//! photo has its own licence, which is shown with it.
use super::{Found, MAX_ALTITUDE_KM, Photo, PhotoSource, PhotoTile, size_bytes, thinned};
use crate::tile_grid::TileKey;
use crate::vector_tiles::{Source, Spec};
use serde_json::Value;

/// One question each (at most 500 photos, the nearest to the tile's middle first).
const ZOOM: u8 = 15;
/// Pictures are asked for this wide: one of the widths Wikimedia keeps ready.
const PICTURE_WIDTH: u32 = 1920;
/// What shows as a photo: no drawings, books, sounds or films.
const PICTURES: [&str; 6] = [".jpg", ".jpeg", ".png", ".webp", ".tif", ".tiff"];
/// A name longer than this is a text about the name.
const MAX_AUTHOR_CHARS: usize = 120;

pub(super) static COMMONS: Spec<PhotoTile> = Spec {
    set: "photos-commons",
    source: Source::Web(
        "https://commons.wikimedia.org/w/api.php?action=query&format=json&formatversion=2&list=geosearch&gsnamespace=6&gslimit=500&gsbbox={north}%7C{west}%7C{south}%7C{east}",
    ),
    bands: &[],
    min_zoom: ZOOM,
    max_zoom: ZOOM,
    max_altitude_km: MAX_ALTITUDE_KM,
    skip_zoom: None,
    tiles_across_view: 3.0,
    min_radius_km: 0.5,
    max_tiles: 9,
    max_floor_tiles: 9,
    max_cached_tiles: 48,
    max_cached_bytes: crate::vector_tiles::MAX_VECTOR_CACHE_BYTES,
    size_bytes,
    decode,
};

/// A picture file among the search's finds.
fn found_photo(file: &Value) -> Option<Photo> {
    let title = file.get("title")?.as_str()?.to_lowercase();
    if !PICTURES.iter().any(|ending| title.ends_with(ending)) {
        return None;
    }
    let (lat, lon) = (file.get("lat")?.as_f64()?, file.get("lon")?.as_f64()?);
    (lat.abs() <= 90.0 && lon.abs() <= 180.0).then_some(())?;
    Some(Photo {
        source: PhotoSource::Commons,
        id: file.get("pageid")?.as_u64()?.to_string().into(),
        lat,
        lon,
        heading_deg: None,
        panorama: false,
        taken_ms: None,
    })
}

/// The photos of an answer to a tile's question.
fn decode(_: TileKey, bytes: &[u8]) -> Option<PhotoTile> {
    let answer: Value = serde_json::from_slice(bytes).ok()?;
    let found = answer.get("query")?.get("geosearch")?.as_array()?;
    Some(PhotoTile {
        photos: thinned(found.iter().filter_map(found_photo).collect()),
        paths: Vec::new(),
    })
}

/// The address of what the wiki knows of a photo.
pub(super) fn address(id: &str) -> String {
    format!(
        "https://commons.wikimedia.org/w/api.php?action=query&format=json&formatversion=2&pageids={id}&prop=imageinfo&iiprop=url%7Cextmetadata&iiurlwidth={PICTURE_WIDTH}&iiextmetadatafilter=Artist%7CCredit%7CLicenseShortName%7CDateTimeOriginal"
    )
}

/// The picture's address, its author, licence and day from the wiki's answer.
pub(super) fn details(answer: &Value, asked: &Photo) -> Option<Found> {
    let page = answer.get("query")?.get("pages")?.get(0)?;
    let info = page.get("imageinfo")?.get(0)?;
    let address = ["thumburl", "url"]
        .iter()
        .find_map(|name| info.get(name)?.as_str())
        .filter(|address| address.starts_with("https://"))?
        .to_owned();
    // The wiki's words are HTML.
    let words = |name: &str| {
        let html = info.get("extmetadata")?.get(name)?.get("value")?.as_str()?;
        let text = crate::user_data::plain_text(html);
        let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
        (!text.is_empty()).then_some(text)
    };
    let mut photo = asked.clone();
    photo.taken_ms = words("DateTimeOriginal").as_deref().and_then(day);
    let author = words("Artist").or_else(|| words("Credit")).map(|name| {
        match name.char_indices().nth(MAX_AUTHOR_CHARS) {
            Some((end, _)) => format!("{}…", &name[..end]),
            None => name,
        }
    });
    Some(Found {
        address,
        sharp: None,
        author,
        // Without one it says so: the page tells.
        licence: words("LicenseShortName").unwrap_or_else(|| "?".into()),
        field_deg: None,
        photo,
        previous: None,
        next: None,
    })
}

/// "2019-05-03 14:22:11", or a day alone, at noon in Unix ms: other wordings ("circa
/// 1900") tell no day.
fn day(text: &str) -> Option<i64> {
    let day = chrono::NaiveDate::parse_from_str(text.get(..10)?, "%Y-%m-%d").ok()?;
    Some(day.and_hms_opt(12, 0, 0)?.and_utc().timestamp_millis())
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY: TileKey = TileKey {
        z: 15,
        x: 17_089,
        y: 11_300,
    };

    /// As the wiki answers `list=geosearch` (`formatversion=2`).
    const FOUND: &str = r#"{"batchcomplete":true,"query":{"geosearch":[
        {"pageid":101,"ns":6,"title":"File:Münster.JPG","lat":48.5817,"lon":7.7508,"dist":12.1,"primary":true},
        {"pageid":102,"ns":6,"title":"File:Map.svg","lat":48.582,"lon":7.751,"dist":20,"primary":true},
        {"pageid":103,"ns":6,"title":"File:Place.png","lat":48.583,"lon":7.752,"dist":90,"primary":true},
        {"pageid":104,"ns":6,"title":"File:Moon.jpg","lat":48.583,"lon":300.0,"dist":90,"primary":true}]}}"#;

    #[test]
    fn a_tile_holds_the_photos_and_nothing_else() {
        let photos = decode(KEY, FOUND.as_bytes()).unwrap().photos;
        let ids: Vec<&str> = photos.iter().map(|photo| &*photo.id).collect();
        assert_eq!(ids, ["101", "103"]);
        assert_eq!(photos[0].page(), "https://commons.wikimedia.org/?curid=101");
        // Nothing there is an empty tile; an error is none.
        let none = r#"{"batchcomplete":true,"query":{"geosearch":[]}}"#;
        assert!(decode(KEY, none.as_bytes()).unwrap().photos.is_empty());
        assert!(decode(KEY, br#"{"error":{"code":"toobig"}}"#).is_none());
    }

    #[test]
    fn a_photo_comes_with_whose_it_is_and_its_licence() {
        let asked = &decode(KEY, FOUND.as_bytes()).unwrap().photos[0];
        let artist = r#"<a href="//commons.wikimedia.org/wiki/User:A">Ada &amp; Bo</a>"#;
        let answer = serde_json::json!({"query": {"pages": [{
            "pageid": 101,
            "imageinfo": [{
                "thumburl": "https://upload.wikimedia.org/thumb/a.jpg/1920px-a.jpg",
                "url": "https://upload.wikimedia.org/a.jpg",
                "extmetadata": {
                    "Artist": {"value": artist},
                    "LicenseShortName": {"value": "CC BY-SA 4.0"},
                    "DateTimeOriginal": {"value": "2019-05-03 14:22:11"},
                },
            }],
        }]}});
        let found = details(&answer, asked).unwrap();
        assert!(found.address.ends_with("1920px-a.jpg"));
        assert_eq!(found.author.as_deref(), Some("Ada & Bo"));
        assert_eq!(found.licence, "CC BY-SA 4.0");
        assert_eq!(found.photo.taken_ms, Some(1_556_884_800_000));
        // A page without a picture, and a day in words.
        let empty = serde_json::json!({"query": {"pages": [{}]}});
        assert!(details(&empty, asked).is_none());
        assert_eq!(day("circa 1900"), None);
    }

    /// The real wiki: photos around Strasbourg's cathedral, and one of them.
    #[tokio::test]
    #[ignore = "manual: asks Wikimedia Commons"]
    async fn commons_live() {
        let Source::Web(address) = COMMONS.source else {
            panic!("a web source");
        };
        let address = crate::vector_tiles::web_address(address, KEY);
        let client = crate::http::client(crate::http::Policy::StreetPhotos).unwrap();
        let bytes = crate::http::body(client.get(&address), 4 << 20).await;
        let photos = decode(KEY, &bytes.unwrap()).expect("an answer").photos;
        println!("{} photos: {address}", photos.len());
        let photo = photos.first().expect("a photo").clone();
        let details = super::super::details(photo).await.unwrap();
        println!("{details:?}");
        assert!(details.picture.width > 0 && details.licence != "?");
    }
}
