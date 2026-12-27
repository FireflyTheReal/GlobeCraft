//! What an open service or a catalogue of open data has to offer, whatever it speaks:
//! WMS and WMTS capabilities, ArcGIS folders, maps and feature layers, OGC API Features
//! and STAC collections, and CKAN portals. Its address is enough: the answer tells which
//! of them it is.
use super::arcgis::{self, plain_text, shortened};
use super::{FeatureFormat, UserSource, capabilities, is_url, wms_template, wmts};
use serde_json::Value;

/// The largest answer read: NASA GIBS lists 1,300 layers in 6 MB.
const MAX_BYTES: u64 = 24 * 1024 * 1024;
/// Data sets asked of a portal at once.
const PORTAL_ROWS: usize = 100;
/// Features asked of an OGC API a page (more are fetched page by page).
const PAGE_FEATURES: usize = 1_000;
/// Scenes of a STAC collection shown at once.
const SCENES: usize = 200;

/// Something a service has, ready to be a layer or to be looked into.
#[derive(Clone, Debug, PartialEq)]
pub struct Offer {
    pub title: String,
    pub summary: String,
    /// Whom to credit.
    pub credit: String,
    /// Its terms, as far as the service names any.
    pub licence: String,
    pub gives: Gives,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Gives {
    Layer(UserSource),
    /// The address of another service, with more.
    Service(String),
}

/// What a service has.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Listing {
    pub offers: Vec<Offer>,
    /// The service itself looked for the words; else everything it has is listed.
    pub searched: bool,
}

/// Where to look for data: portals of open data and services with much of it, by name and
/// address. Checked 2026-12-27.
pub const CATALOGUES: [(&str, &str); 9] = [
    (
        "Humanitarian Data Exchange",
        "https://data.humdata.org/api/3/action",
    ),
    (
        "GovData (Deutschland)",
        "https://ckan.govdata.de/api/3/action",
    ),
    ("data.gov.uk", "https://data.gov.uk/api/3/action"),
    ("Open Canada", "https://open.canada.ca/data/api/3/action"),
    (
        "NASA GIBS",
        "https://gibs.earthdata.nasa.gov/wmts/epsg3857/best/1.0.0/WMTSCapabilities.xml",
    ),
    (
        "swisstopo",
        "https://wmts.geo.admin.ch/EPSG/3857/1.0.0/WMTSCapabilities.xml?lang=en",
    ),
    (
        "Weather Canada",
        "https://api.weather.gc.ca/collections?f=json",
    ),
    (
        "Earth Search (Sentinel, Landsat)",
        "https://earth-search.aws.element84.com/v1/collections",
    ),
    (
        "basemap.at",
        "https://mapsneu.wien.gv.at/basemapneu/1.0.0/WMTSCapabilities.xml",
    ),
];

impl Offer {
    fn new(title: String, gives: Gives) -> Self {
        Self {
            title,
            summary: String::new(),
            credit: String::new(),
            licence: String::new(),
            gives,
        }
    }

    /// Whether it answers all the words typed.
    pub fn is_about(&self, words: &str) -> bool {
        let text = format!("{} {}", self.title, self.summary).to_lowercase();
        words
            .split_whitespace()
            .all(|word| text.contains(&word.to_lowercase()))
    }
}

/// Looks at the service or portal at `address` for `words`; collections of scenes are
/// asked for those in `near` (west, south, east, north).
pub async fn look(
    address: String,
    words: String,
    near: Option<[f64; 4]>,
) -> Result<Listing, crate::Error> {
    let address = address.trim().to_owned();
    if !is_url(&address) {
        return Err(crate::Error::msg(
            "give an address that begins with https://",
        ));
    }
    if let Some(at) = address.find("/api/3/action") {
        return portal(&address[..at], &words).await;
    }
    if address.contains("/rest/services") {
        return Ok(listed(arcgis::offers(&address).await?));
    }
    let first = fetch(&address).await;
    if let Ok(bytes) = &first
        && let Some(offers) = read(&address, bytes, near)
    {
        return Ok(listed(offers?));
    }
    // A bare address: what it could be is asked in turn.
    let base = without_request(&address);
    let joiner = if base.contains('?') { "&" } else { "?" };
    let site = address.split(['?', '#']).next().unwrap_or(&address);
    let site = site.trim_end_matches('/');
    for guess in [
        format!("{base}{joiner}SERVICE=WMS&REQUEST=GetCapabilities"),
        format!("{base}{joiner}SERVICE=WMTS&REQUEST=GetCapabilities"),
        format!("{site}/collections?f=json"),
    ] {
        if let Ok(bytes) = fetch(&guess).await
            && let Some(offers) = read(&guess, &bytes, near)
        {
            return Ok(listed(offers?));
        }
    }
    if let Ok(found) = portal(site, &words).await {
        return Ok(found);
    }
    first?;
    Err(crate::Error::msg(
        "nothing known answers there: WMS, WMTS, ArcGIS, OGC API, STAC or CKAN",
    ))
}

fn listed(offers: Vec<Offer>) -> Listing {
    Listing {
        offers,
        searched: false,
    }
}

async fn fetch(address: &str) -> Result<Vec<u8>, crate::Error> {
    let client = crate::http::client(crate::http::Policy::UserData)?;
    let request = client.get(address).header(
        "Accept",
        "application/json, application/xml, text/xml, */*;q=0.5",
    );
    crate::http::body(request, MAX_BYTES).await
}

/// The offers of an answer; `None` when it is none of the known ones.
fn read(
    address: &str,
    bytes: &[u8],
    near: Option<[f64; 4]>,
) -> Option<Result<Vec<Offer>, crate::Error>> {
    let start = bytes.trim_ascii_start();
    let start = start.strip_prefix("\u{feff}".as_bytes()).unwrap_or(start);
    if start.first() == Some(&b'<') {
        let head = String::from_utf8_lossy(&start[..start.len().min(4_096)]).into_owned();
        if head.contains("WMS_Capabilities") || head.contains("WMT_MS_Capabilities") {
            return Some(web_map_service(address, start));
        }
        return head
            .contains("Capabilities")
            .then(|| wmts::offers(address, start));
    }
    let answer: Value = serde_json::from_slice(start).ok()?;
    if answer["type"] == "FeatureCollection" {
        let name = address.split(['?', '#']).next().unwrap_or(address);
        let name = name.trim_end_matches('/').rsplit('/').next();
        let layer = features(address.to_owned(), FeatureFormat::GeoJson);
        return Some(Ok(vec![Offer::new(
            name.unwrap_or(address).to_owned(),
            Gives::Layer(layer),
        )]));
    }
    (answer["collections"].is_array()).then(|| Ok(collections(address, &answer, near)))
}

fn features(location: String, format: FeatureFormat) -> UserSource {
    UserSource::Features {
        location,
        format,
        refresh_minutes: 0,
        value_field: None,
    }
}

/// An address without what asks an OGC service for something.
pub(super) fn without_request(address: &str) -> String {
    let Some((base, query)) = address.split_once('?') else {
        return address.to_owned();
    };
    let asked = ["request=", "service=", "version="];
    let kept: Vec<&str> = query
        .split('&')
        .filter(|part| !part.is_empty())
        .filter(|part| {
            let part = part.to_ascii_lowercase();
            asked.iter().all(|key| !part.starts_with(key))
        })
        .collect();
    if kept.is_empty() {
        base.to_owned()
    } else {
        format!("{base}?{}", kept.join("&"))
    }
}

/// A WMS's layers.
fn web_map_service(address: &str, bytes: &[u8]) -> Result<Vec<Offer>, crate::Error> {
    let text = String::from_utf8_lossy(bytes);
    if !["3857", "900913", "102100"]
        .iter()
        .any(|number| text.contains(number))
    {
        return Err(crate::Error::msg(
            "this WMS draws no maps in Web Mercator, which the globe needs",
        ));
    }
    let base = without_request(address);
    let layers = capabilities::parse(bytes)?;
    Ok((layers.into_iter())
        .map(|layer| {
            let source = UserSource::Tiles {
                template: wms_template(&base, &percent(&layer.name)),
                min_zoom: 0,
                max_zoom: 18,
                tile_px: 256,
            };
            Offer::new(plain_text(&layer.title), Gives::Layer(source))
        })
        .collect())
}

/// A name inside an address's query; a layer list's commas and colons stay.
pub(super) fn percent(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || b"-_.~,:/".contains(&byte) {
            out.push(byte.into());
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

/// The collections of an OGC API Features or a STAC service.
fn collections(address: &str, answer: &Value, near: Option<[f64; 4]>) -> Vec<Offer> {
    let text = |value: &Value| shortened(&plain_text(value.as_str().unwrap_or_default()));
    (answer["collections"].as_array().into_iter().flatten())
        .filter(|one| {
            one["itemType"]
                .as_str()
                .is_none_or(|kind| kind == "feature")
        })
        .filter_map(|one| {
            let id = one["id"].as_str()?;
            let links = || one["links"].as_array().into_iter().flatten();
            let items = links().filter(|link| link["rel"] == "items");
            let json = items.filter(|link| {
                let kind = link["type"].as_str().unwrap_or("geo+json");
                let other = (link["href"].as_str()).is_some_and(|href| href.contains("jsonfg"));
                kind.contains("geo+json") && !other
            });
            let href = json.filter_map(|link| link["href"].as_str()).next()?;
            let mut items = url::Url::parse(address).ok()?.join(href).ok()?;
            let scenes = one["stac_version"].is_string();
            let limit = if scenes { SCENES } else { PAGE_FEATURES };
            if items.query_pairs().all(|(key, _)| key != "limit") {
                items
                    .query_pairs_mut()
                    .append_pair("limit", &limit.to_string());
            }
            if let (true, Some([west, south, east, north])) = (scenes, near) {
                let place = format!("{west:.3},{south:.3},{east:.3},{north:.3}");
                items.query_pairs_mut().append_pair("bbox", &place);
            }
            let title = one["title"].as_str().filter(|title| !title.is_empty());
            let producers = one["providers"].as_array().into_iter().flatten();
            let producers: Vec<&str> = producers.filter_map(|one| one["name"].as_str()).collect();
            Some(Offer {
                title: plain_text(title.unwrap_or(id)),
                summary: text(&one["description"]),
                credit: match one["attribution"].as_str() {
                    Some(credit) => plain_text(credit),
                    None => producers.join(", "),
                },
                licence: text(&one["license"]),
                gives: Gives::Layer(features(items.into(), FeatureFormat::GeoJson)),
            })
        })
        .collect()
}

/// The data sets of a CKAN portal about `words` that can be shown on a map.
async fn portal(site: &str, words: &str) -> Result<Listing, crate::Error> {
    let mut url = url::Url::parse(&format!("{site}/api/3/action/package_search"))
        .map_err(|error| crate::Error::msg(error.to_string()))?;
    url.query_pairs_mut()
        .append_pair("q", words.trim())
        .append_pair("rows", &PORTAL_ROWS.to_string());
    let answer: Value = serde_json::from_slice(&fetch(url.as_str()).await?)?;
    if answer["success"] != true {
        return Err(crate::Error::msg("the portal does not answer searches"));
    }
    Ok(Listing {
        offers: data_sets(&answer["result"]),
        searched: true,
    })
}

fn data_sets(result: &Value) -> Vec<Offer> {
    let mut offers: Vec<Offer> = Vec::new();
    for set in result["results"].as_array().into_iter().flatten() {
        let title = plain_text(set["title"].as_str().unwrap_or_default());
        let publisher = set["organization"]["title"].as_str();
        let resources = set["resources"].as_array().into_iter().flatten();
        let found: Vec<(&Value, Gives)> = resources
            .filter_map(|one| Some((one, resource(one)?)))
            .collect();
        let several = found.len() > 1;
        for (one, gives) in found {
            if offers.iter().any(|offer| offer.gives == gives) {
                continue;
            }
            let name = plain_text(one["name"].as_str().unwrap_or_default());
            let title = if several && !name.is_empty() && name != title {
                format!("{title} – {name}")
            } else {
                title.clone()
            };
            offers.push(Offer {
                title,
                summary: shortened(&plain_text(
                    &set["notes"].as_str().unwrap_or_default().replace("**", ""),
                )),
                credit: publisher.unwrap_or_default().to_owned(),
                licence: set["license_title"].as_str().unwrap_or_default().to_owned(),
                gives,
            });
        }
    }
    offers
}

/// What a file or service of a data set gives here, by its format and its address.
fn resource(one: &Value) -> Option<Gives> {
    let address = one["url"].as_str()?.trim();
    if !is_url(address) {
        return None;
    }
    let format = one["format"]
        .as_str()
        .unwrap_or_default()
        .to_ascii_lowercase();
    let lower = address.to_ascii_lowercase();
    let services = ["/mapserver", "/imageserver", "/featureserver"];
    if lower.contains("/rest/services/") && services.iter().any(|kind| lower.contains(kind)) {
        return Some(Gives::Service(address.to_owned()));
    }
    let asks = lower.contains("request=getcapabilities") && !lower.contains("service=wfs");
    if asks || ["wms", "wmts"].iter().any(|kind| format.contains(kind)) {
        return Some(Gives::Service(address.to_owned()));
    }
    let path = lower.split(['?', '#']).next().unwrap_or(&lower);
    if format.contains("geojson") || path.ends_with(".geojson") {
        return Some(Gives::Layer(features(
            address.to_owned(),
            FeatureFormat::GeoJson,
        )));
    }
    (format == "gpx" || path.ends_with(".gpx"))
        .then(|| Gives::Layer(features(address.to_owned(), FeatureFormat::Gpx)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn location(offer: &Offer) -> &str {
        match &offer.gives {
            Gives::Layer(UserSource::Features { location, .. }) => location,
            Gives::Layer(UserSource::Tiles { template, .. }) => template,
            Gives::Service(address) => address,
        }
    }

    #[test]
    fn a_portal_lists_what_a_map_can_show() {
        let answer = json!({"results": [
            {"title": "Quakes", "notes": "**Strong** ones", "license_title": "CC BY",
             "organization": {"title": "ADAM"}, "resources": [
                {"format": "GeoJSON", "name": "Shaking", "url": "https://a.example/q.geojson"},
                {"format": "CSV", "url": "https://a.example/q.csv"},
                {"format": "", "name": "Service",
                 "url": "https://b.example/arcgis/rest/services/Q/FeatureServer"}]},
            {"title": "Drill holes", "organization": null, "resources": [
                {"format": "http://publications.europa.eu/resource/authority/file-type/XML",
                 "url": "https://c.example/wms?REQUEST=GetCapabilities&SERVICE=WMS"},
                {"format": "PDF", "url": "https://c.example/map.pdf"}]}
        ]});
        let offers = data_sets(&answer);
        let told: Vec<_> = offers
            .iter()
            .map(|one| (one.title.as_str(), location(one)))
            .collect();
        assert_eq!(
            told,
            [
                ("Quakes – Shaking", "https://a.example/q.geojson"),
                (
                    "Quakes – Service",
                    "https://b.example/arcgis/rest/services/Q/FeatureServer"
                ),
                (
                    "Drill holes",
                    "https://c.example/wms?REQUEST=GetCapabilities&SERVICE=WMS"
                ),
            ]
        );
        assert_eq!(
            (offers[0].credit.as_str(), offers[0].licence.as_str()),
            ("ADAM", "CC BY")
        );
        assert!(offers[0].is_about("quakes strong") && !offers[0].is_about("volcano"));
    }

    #[test]
    fn collections_give_their_features_and_scenes_those_in_view() {
        let answer = json!({"collections": [
            {"id": "stations", "title": "Stations", "itemType": "feature", "links": [
                {"rel": "items", "type": "text/html", "href": "https://a.example/s/items?f=html"},
                {"rel": "items", "type": "application/geo+json", "href": "/s/items?f=json"}]},
            {"id": "papers", "itemType": "record", "links": [
                {"rel": "items", "type": "application/geo+json", "href": "/p/items"}]},
            {"id": "s2", "title": "Sentinel-2", "stac_version": "1.0.0", "license": "proprietary",
             "providers": [{"name": "ESA"}], "links": [
                {"rel": "items", "type": "application/geo+json", "href": "https://b.example/s2/items"}]}
        ]});
        let offers = collections(
            "https://a.example/collections?f=json",
            &answer,
            Some([7.0, 46.0, 9.0, 47.0]),
        );
        assert_eq!(offers.len(), 2);
        assert_eq!(
            location(&offers[0]),
            "https://a.example/s/items?f=json&limit=1000"
        );
        assert_eq!(
            location(&offers[1]),
            "https://b.example/s2/items?limit=200&bbox=7.000%2C46.000%2C9.000%2C47.000"
        );
        assert_eq!(offers[1].credit, "ESA");
    }

    #[test]
    fn a_wms_answer_becomes_its_layers() {
        let xml = br#"<?xml version="1.0"?><WMS_Capabilities version="1.3.0"><Capability><Layer>
            <CRS>EPSG:3857</CRS><Layer><Name>relief shade</Name><Title>Relief</Title></Layer>
            </Layer></Capability></WMS_Capabilities>"#;
        let address = "https://a.example/ows?map=x&SERVICE=WMS&REQUEST=GetCapabilities";
        let offers = read(address, xml, None).unwrap().unwrap();
        assert_eq!(offers[0].title, "Relief");
        let template = location(&offers[0]);
        assert!(template.starts_with("https://a.example/ows?map=x&SERVICE=WMS&REQUEST=GetMap"));
        assert!(template.contains("LAYERS=relief%20shade&"), "{template}");
        assert!(read(address, b"<html></html>", None).is_none());
        let polar = String::from_utf8_lossy(xml).replace("3857", "3031");
        assert!(read(address, polar.as_bytes(), None).unwrap().is_err());
    }

    #[test]
    #[ignore = "network: looks into every catalogue offered"]
    fn live_catalogues_answer() {
        let runtime = crate::runtime::ServiceRuntime::new().unwrap();
        let near = Some([7.0, 46.0, 9.0, 47.0]);
        for (name, address) in CATALOGUES {
            let found = look(address.to_owned(), "flood".into(), near);
            let found = runtime.handle().block_on(found).unwrap();
            let layers = (found.offers.iter()).filter(|one| matches!(one.gives, Gives::Layer(_)));
            println!(
                "{name}: {} offers, {} layers",
                found.offers.len(),
                layers.count()
            );
            assert!(!found.offers.is_empty(), "{name}");
            for offer in found.offers.iter().take(4) {
                let Gives::Layer(source) = &offer.gives else {
                    continue;
                };
                let told = match source.clone() {
                    UserSource::Tiles {
                        template, min_zoom, ..
                    } => {
                        let tile = super::super::test_tile(template, min_zoom.max(1));
                        format!("{:?}", runtime.handle().block_on(tile))
                    }
                    UserSource::Features {
                        location, format, ..
                    } => {
                        let set = super::super::load_features(location, format, None);
                        let set = runtime.handle().block_on(set);
                        format!("{:?}", set.map(|set| (set.points.len(), set.lines.len())))
                    }
                };
                println!("  {}: {told}", offer.title);
            }
        }
        for address in [
            "https://sampleserver6.arcgisonline.com/arcgis/rest/services",
            "https://sampleserver6.arcgisonline.com/arcgis/rest/services/Earthquakes_Since1970/FeatureServer",
            "https://api.weather.gc.ca",
            "https://demo.ldproxy.net/daraa",
            "https://data.humdata.org",
        ] {
            let found = look(address.to_owned(), String::new(), near);
            let found = runtime.handle().block_on(found).unwrap();
            println!("{address}: {:?}", found.offers.first());
            assert!(!found.offers.is_empty(), "{address}");
        }
    }
}
