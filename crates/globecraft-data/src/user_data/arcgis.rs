//! ArcGIS map and image services as web maps, and the search of Esri's Living Atlas of
//! the World for them. The atlas's list is public and takes no key; only services
//! anyone may open and that draw pictures are listed. Each has its own terms, shown
//! before it is added.
use super::services::{Gives, Offer};
use super::{UserSource, legend::LegendEntry};
use serde_json::Value;

/// The curated list of every Living Atlas item ("LAW Search", owned by
/// Esri_LivingAtlas; checked 2026-12-22).
const ATLAS_GROUP: &str = "47dd57c9a59d458c86d3d6b978560088";
const SEARCH_URL: &str = "https://www.arcgis.com/sharing/rest/search";
/// Items asked for, and the largest answers read.
const RESULTS: usize = 40;
const MAX_SEARCH_BYTES: u64 = 8 * 1024 * 1024;
const MAX_SERVICE_BYTES: u64 = 8 * 1024 * 1024;
const MAX_LEGEND_BYTES: u64 = 8 * 1024 * 1024;
/// Rows of a service's legend shown at most.
const MAX_LEGEND_ROWS: usize = 60;
/// The longest summary, credit and licence shown (characters).
const MAX_TEXT_CHARS: usize = 400;
/// What an item's type keywords say of a service this app cannot show without an
/// account, or that serves values rather than pictures.
const UNUSABLE_KEYWORDS: [&str; 4] = [
    "Requires Subscription",
    "Requires Credits",
    "Tiled Imagery",
    "Elevation 3D Layer",
];
/// Web Mercator, by its two numbers.
const WEB_MERCATOR: [u64; 2] = [102_100, 3857];
/// A 256-pixel tile's pixel at level 0 (metres).
const LEVEL_0_PIXEL_M: f64 = 156_543.033_928;
/// The deepest level asked of a service that does not say how fine its data is.
const DEFAULT_MAX_ZOOM: u8 = 18;

/// A service of the Living Atlas.
#[derive(Clone, Debug, PartialEq)]
pub struct AtlasItem {
    pub id: String,
    pub title: String,
    /// The service's address, up to `MapServer` or `ImageServer`.
    pub url: String,
    pub summary: String,
    /// Whom its publisher asks to be credited.
    pub credit: String,
    /// Its terms, as plain text; empty when it names none.
    pub licence: String,
}

impl AtlasItem {
    /// Its page, with its whole description and terms.
    pub fn page(&self) -> String {
        format!("https://www.arcgis.com/home/item.html?id={}", self.id)
    }
}

/// The Living Atlas's map and image services about `query`, best match first.
pub async fn search_atlas(query: String) -> Result<Vec<AtlasItem>, crate::Error> {
    let words = search_words(&query);
    if words.is_empty() {
        return Ok(Vec::new());
    }
    let mut url = url::Url::parse(SEARCH_URL).map_err(|e| crate::Error::msg(e.to_string()))?;
    url.query_pairs_mut()
        .append_pair(
            "q",
            &format!(
                "({words}) AND group:{ATLAS_GROUP} AND (type:\"Map Service\" OR type:\"Image Service\")"
            ),
        )
        .append_pair("num", &RESULTS.to_string())
        .append_pair("f", "json");
    let client = crate::http::client(crate::http::Policy::UserData)?;
    let bytes = crate::http::body(client.get(url), MAX_SEARCH_BYTES).await?;
    parse_items(&serde_json::from_slice(&bytes)?)
}

/// The words of a query without the search's own syntax (`:`, `"`, `(`…).
fn search_words(query: &str) -> String {
    query
        .split(|c: char| !(c.is_alphanumeric() || c == '\'' || c == '.'))
        .filter(|word| !word.is_empty() && !["AND", "OR", "NOT"].contains(word))
        .collect::<Vec<_>>()
        .join(" ")
}

fn parse_items(answer: &Value) -> Result<Vec<AtlasItem>, crate::Error> {
    service_error(answer)?;
    let text = |item: &Value, key: &str| shortened(&plain_text(item[key].as_str().unwrap_or("")));
    Ok(answer["results"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|item| item["access"] == "public")
        .filter(|item| {
            !item["typeKeywords"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .any(|word| UNUSABLE_KEYWORDS.contains(&word))
        })
        .filter_map(|item| {
            Some(AtlasItem {
                id: item["id"].as_str()?.to_owned(),
                title: plain_text(item["title"].as_str()?),
                url: service_address(item["url"].as_str()?)?,
                summary: text(item, "snippet"),
                credit: text(item, "accessInformation"),
                licence: text(item, "licenseInfo"),
            })
        })
        .collect())
}

/// A map or image service's address (`…/MapServer` or `…/ImageServer`) out of one that
/// may name a sublayer or carry a query. Only HTTPS without a port.
pub fn service_address(address: &str) -> Option<String> {
    let url = url::Url::parse(address.trim()).ok()?;
    if url.scheme() != "https" || url.port().is_some() || !url.username().is_empty() {
        return None;
    }
    let path = url.path();
    let end = ["/MapServer", "/ImageServer"]
        .iter()
        .find_map(|kind| path.find(kind).map(|at| at + kind.len()))?;
    Some(format!("https://{}{}", url.host_str()?, &path[..end]))
}

/// What the ArcGIS address names has to offer: a folder its services, a map its picture
/// and its layers of features, a feature service its layers.
pub(super) async fn offers(address: &str) -> Result<Vec<Offer>, crate::Error> {
    let path = address.split(['?', '#']).next().unwrap_or(address);
    let ends = ["/MapServer", "/ImageServer", "/FeatureServer"];
    let service = (ends.iter()).find_map(|kind| Some(&path[..path.find(kind)? + kind.len()]));
    let asked = service.unwrap_or(path.trim_end_matches('/'));
    let client = crate::http::client(crate::http::Policy::UserData)?;
    let bytes = crate::http::body(client.get(format!("{asked}?f=json")), MAX_SERVICE_BYTES).await?;
    let about: Value = serde_json::from_slice(&bytes)?;
    service_error(&about)?;
    let Some(service) = service else {
        return Ok(folder(asked, &about));
    };
    let mut offers = Vec::new();
    if !service.ends_with("/FeatureServer") {
        // One without pictures may still have features.
        let map = describe(service, &about);
        let features = feature_layers(service, &about);
        match map {
            Ok(map) => offers.push(Offer {
                title: map.name,
                summary: shortened(&plain_text(
                    about["serviceDescription"].as_str().unwrap_or_default(),
                )),
                credit: map.credit,
                licence: String::new(),
                gives: Gives::Layer(map.source),
            }),
            Err(error) if features.is_empty() => return Err(error),
            Err(_) => {}
        }
        offers.extend(features);
    } else {
        offers = feature_layers(service, &about);
    }
    if offers.is_empty() {
        return Err(crate::Error::msg("the service has no layers to show"));
    }
    Ok(offers)
}

/// A folder's services that can be shown, and its folders.
fn folder(address: &str, about: &Value) -> Vec<Offer> {
    let root = match address.find("/rest/services") {
        Some(at) => &address[..at + "/rest/services".len()],
        None => address,
    };
    let list = |key: &str| about[key].as_array().cloned().unwrap_or_default();
    let named = |name: &str| name.rsplit('/').next().unwrap_or(name).replace('_', " ");
    let services = list("services").into_iter().filter_map(|one| {
        let (name, kind) = (one["name"].as_str()?, one["type"].as_str()?);
        ["MapServer", "ImageServer", "FeatureServer"]
            .contains(&kind)
            .then(|| {
                (
                    named(name),
                    format!("{root}/{name}/{kind}"),
                    kind.to_owned(),
                )
            })
    });
    let folders = list("folders").into_iter().filter_map(|one| {
        let name = one.as_str()?;
        Some((named(name), format!("{root}/{name}"), String::new()))
    });
    (services.chain(folders))
        .map(|(title, address, summary)| Offer {
            title,
            summary,
            credit: String::new(),
            licence: String::new(),
            gives: Gives::Service(address),
        })
        .collect()
}

/// The layers of features a service hands out one by one.
fn feature_layers(service: &str, about: &Value) -> Vec<Offer> {
    let asks = about["capabilities"].as_str().unwrap_or("Query");
    if !asks.contains("Query") {
        return Vec::new();
    }
    let credit = plain_text(about["copyrightText"].as_str().unwrap_or_default());
    (about["layers"].as_array().into_iter().flatten())
        .filter(|layer| {
            let group = layer["subLayerIds"].as_array();
            let feature = layer["type"]
                .as_str()
                .is_none_or(|kind| kind == "Feature Layer");
            feature && group.is_none_or(Vec::is_empty) && !layer["geometryType"].is_null()
        })
        .filter_map(|layer| {
            let (id, name) = (layer["id"].as_u64()?, layer["name"].as_str()?);
            let location =
                format!("{service}/{id}/query?where=1%3D1&outFields=*&outSR=4326&f=geojson");
            Some(Offer {
                title: plain_text(name),
                summary: String::new(),
                credit: shortened(&credit),
                licence: String::new(),
                gives: Gives::Layer(UserSource::Features {
                    location,
                    format: super::FeatureFormat::GeoJson,
                    refresh_minutes: 0,
                    value_field: None,
                }),
            })
        })
        .collect()
}

/// What a service said of itself, as a web map.
#[derive(Clone, Debug, PartialEq)]
pub struct ArcgisMap {
    pub source: UserSource,
    pub name: String,
    pub credit: String,
}

/// Asks the service at `address` how it is drawn: from its ready-made tiles where they
/// are in Web Mercator, else a picture per tile.
pub async fn arcgis_map(address: String) -> Result<ArcgisMap, crate::Error> {
    let service = service_address(&address).ok_or_else(|| {
        crate::Error::msg("give the https:// address of an ArcGIS MapServer or ImageServer")
    })?;
    let client = crate::http::client(crate::http::Policy::UserData)?;
    let bytes =
        crate::http::body(client.get(format!("{service}?f=json")), MAX_SERVICE_BYTES).await?;
    describe(&service, &serde_json::from_slice(&bytes)?)
}

fn describe(service: &str, about: &Value) -> Result<ArcgisMap, crate::Error> {
    service_error(about)?;
    let image = service.ends_with("/ImageServer");
    let mercator = |reference: &Value| {
        ["wkid", "latestWkid"].iter().any(|key| {
            reference[*key]
                .as_u64()
                .is_some_and(|id| WEB_MERCATOR.contains(&id))
        })
    };
    let tiles = &about["tileInfo"];
    let pictures = tiles["format"]
        .as_str()
        .is_some_and(|format| !format.to_ascii_uppercase().contains("LERC"));
    let side = tiles["cols"].as_u64().unwrap_or(256);
    // Its levels are the web maps' own (some caches count theirs from elsewhere).
    let standard = tiles["lods"].as_array().is_some_and(|levels| {
        !levels.is_empty()
            && levels.iter().all(|level| {
                let (Some(z), Some(pixel)) =
                    (level["level"].as_i64(), level["resolution"].as_f64())
                else {
                    return false;
                };
                let width = pixel * side as f64 * 2f64.powi(z as i32);
                (width / (LEVEL_0_PIXEL_M * 256.0) - 1.0).abs() < 0.001
            })
    });
    let cached = about["singleFusedMapCache"] == true
        && mercator(&tiles["spatialReference"])
        && pictures
        && standard
        && matches!(side, 256 | 512);
    let source = if cached {
        let levels = tiles["lods"].as_array().into_iter().flatten();
        let levels = levels.filter_map(|level| level["level"].as_u64());
        let (low, high) = levels.fold((u64::MAX, 0), |(low, high), z| (low.min(z), high.max(z)));
        UserSource::Tiles {
            template: format!("{service}/tile/{{z}}/{{y}}/{{x}}"),
            min_zoom: low.min(22) as u8,
            max_zoom: high.min(22) as u8,
            tile_px: side as u16,
        }
    } else {
        // "TilesOnly" services answer no pictures; their values are not read here.
        if about["capabilities"]
            .as_str()
            .is_some_and(|can| can.contains("TilesOnly"))
        {
            return Err(crate::Error::msg(
                "this service only hands out tiles of its own grid, which cannot be shown here",
            ));
        }
        let request = if image { "exportImage" } else { "export" };
        UserSource::Tiles {
            template: format!(
                "{service}/{request}?bbox={{bbox}}&bboxSR=3857&imageSR=3857&size=256,256\
                 &format=png32&transparent=true&f=image"
            ),
            min_zoom: 0,
            max_zoom: finest_zoom(about),
            tile_px: 256,
        }
    };
    let name = ["name", "mapName"]
        .iter()
        .filter_map(|key| about[*key].as_str())
        .map(|name| name.rsplit('/').next().unwrap_or(name).replace('_', " "))
        .find(|name| !name.trim().is_empty() && name != "Layers")
        .or_else(|| {
            let mut parts = service.rsplit('/');
            parts.nth(1).map(|name| name.replace('_', " "))
        })
        .unwrap_or_default();
    Ok(ArcgisMap {
        source,
        name,
        credit: shortened(&plain_text(about["copyrightText"].as_str().unwrap_or(""))),
    })
}

/// The level at which a pixel of an image service is one of the map's: finer pictures
/// show no more.
fn finest_zoom(about: &Value) -> u8 {
    let Some(pixel) = about["pixelSizeX"].as_f64().filter(|pixel| *pixel > 0.0) else {
        return DEFAULT_MAX_ZOOM;
    };
    let reference = [
        &about["spatialReference"],
        &about["extent"]["spatialReference"],
    ]
    .into_iter()
    .find_map(|reference| {
        reference["latestWkid"]
            .as_u64()
            .or(reference["wkid"].as_u64())
    });
    // Geographic systems count in degrees; the others here are taken as metres.
    let metres = match reference {
        Some(4000..=4999) => pixel * globecraft_core::METERS_PER_DEGREE,
        _ => pixel,
    };
    (LEVEL_0_PIXEL_M / metres)
        .log2()
        .ceil()
        .clamp(2.0, f64::from(DEFAULT_MAX_ZOOM)) as u8
}

/// ArcGIS answers its errors as JSON with status 200.
fn service_error(answer: &Value) -> Result<(), crate::Error> {
    let error = &answer["error"];
    if error.is_null() {
        return Ok(());
    }
    let code = error["code"].as_i64().unwrap_or(0);
    Err(crate::Error::msg(match code {
        401 | 403 | 498 | 499 => "the service is only for signed-in ArcGIS users".to_owned(),
        _ => format!(
            "the service answered: {}",
            error["message"].as_str().unwrap_or("an error")
        ),
    }))
}

/// The address of the legend of a layer made here; `None` for other templates.
pub(super) fn legend_url(template: &str) -> Option<String> {
    let service = service_address(template)?;
    let rest = template.strip_prefix(service.as_str())?;
    ["/tile/", "/export?", "/exportImage?"]
        .iter()
        .any(|request| rest.starts_with(request))
        .then(|| format!("{service}/legend?f=json"))
}

/// A service's legend: its symbols with their names.
pub(super) async fn legend(url: &str) -> Result<Vec<LegendEntry>, crate::Error> {
    let client = crate::http::client(crate::http::Policy::UserData)?;
    let bytes = crate::http::body(client.get(url), MAX_LEGEND_BYTES).await?;
    crate::cpu::run(crate::cpu::Service::Features, move || {
        parse_legend(&serde_json::from_slice(&bytes)?)
    })
    .await
}

fn parse_legend(answer: &Value) -> Result<Vec<LegendEntry>, crate::Error> {
    service_error(answer)?;
    let mut entries: Vec<LegendEntry> = Vec::new();
    for layer in answer["layers"].as_array().into_iter().flatten() {
        let name = plain_text(layer["layerName"].as_str().unwrap_or(""));
        for row in layer["legend"].as_array().into_iter().flatten() {
            if entries.len() >= MAX_LEGEND_ROWS {
                return Ok(entries);
            }
            let Some(symbol) = row["imageData"]
                .as_str()
                .and_then(crate::base64::decode)
                .and_then(|bytes| super::raster::decode(&bytes).ok())
            else {
                continue;
            };
            let label = plain_text(row["label"].as_str().unwrap_or(""));
            entries.push(LegendEntry {
                symbol,
                // A layer drawn one way names its symbol after itself.
                label: if label.is_empty() {
                    name.clone()
                } else {
                    label
                },
            });
        }
    }
    if entries.is_empty() {
        return Err(crate::Error::msg("the service's legend is empty"));
    }
    Ok(entries)
}

pub(super) fn shortened(text: &str) -> String {
    match text.char_indices().nth(MAX_TEXT_CHARS) {
        Some((end, _)) => format!("{}…", text[..end].trim_end()),
        None => text.to_owned(),
    }
}

/// HTML as plain text on one line: tags dropped, the common entities read.
pub(super) fn plain_text(html: &str) -> String {
    let mut text = String::with_capacity(html.len());
    let mut in_tag = false;
    let mut characters = html.chars().peekable();
    while let Some(c) = characters.next() {
        match c {
            // Not the "<" of a legend's "<5".
            '<' if characters
                .peek()
                .is_some_and(|next| next.is_ascii_alphabetic() || matches!(next, '/' | '!')) =>
            {
                in_tag = true;
                text.push(' ');
            }
            '>' if in_tag => in_tag = false,
            _ if !in_tag => text.push(c),
            _ => {}
        }
    }
    let text = text
        .replace("&nbsp;", " ")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&rsquo;", "’")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&copy;", "©")
        .replace("&amp;", "&");
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn folders_and_feature_layers_are_offered() {
        let root = "https://a.example/arcgis/rest/services";
        let about = json!({"folders": ["Energy"], "services": [
            {"name": "Water/Flood_Zones", "type": "FeatureServer"},
            {"name": "Tool", "type": "GPServer"}]});
        let found = folder(&format!("{root}/Water"), &about);
        let told: Vec<_> = (found.iter())
            .map(|one| (one.title.clone(), one.gives.clone()))
            .collect();
        let service = |path: &str| Gives::Service(format!("{root}/{path}"));
        assert_eq!(
            told,
            [
                (
                    "Flood Zones".to_owned(),
                    service("Water/Flood_Zones/FeatureServer")
                ),
                ("Energy".to_owned(), service("Energy")),
            ]
        );
        let about = json!({"capabilities": "Query", "copyrightText": "Survey", "layers": [
            {"id": 0, "name": "Group", "subLayerIds": [1]},
            {"id": 1, "name": "Quakes", "type": "Feature Layer",
             "geometryType": "esriGeometryPoint", "subLayerIds": null}]});
        let layers = feature_layers(&format!("{root}/Q/FeatureServer"), &about);
        assert_eq!((layers.len(), layers[0].title.as_str()), (1, "Quakes"));
        assert!(
            matches!(&layers[0].gives, Gives::Layer(UserSource::Features { location, .. })
            if location.contains("/Q/FeatureServer/1/query?") && location.ends_with("f=geojson"))
        );
        assert!(feature_layers(root, &json!({"capabilities": "Map", "layers": []})).is_empty());
    }

    #[test]
    fn a_query_keeps_its_words_and_loses_the_search_syntax() {
        assert_eq!(search_words("sea-level rise"), "sea level rise");
        assert_eq!(search_words("x) OR type:\"Web Map\""), "x type Web Map");
        assert_eq!(search_words("  "), "");
    }

    #[test]
    fn only_public_picture_services_over_https_are_listed() {
        let item = |id: &str, url: &str, access: &str, words: Value| {
            json!({"id": id, "title": "Drought &amp; <b>heat</b>", "url": url, "access": access,
                   "typeKeywords": words, "snippet": "By&nbsp;year", "accessInformation": "© FAO",
                   "licenseInfo": "<p>Free&nbsp;to use</p>"})
        };
        let service = "https://a.example/rest/services/Heat/ImageServer";
        let answer = json!({"results": [
            item("1", service, "public", json!(["Data"])),
            item("2", service, "org", json!([])),
            item("3", service, "public", json!(["Requires Subscription"])),
            item("4", "http://a.example/rest/services/Heat/ImageServer", "public", json!([])),
            item("5", "https://a.example:6443/rest/services/Heat/MapServer", "public", json!([])),
            item("6", "https://a.example/rest/services/Heat/FeatureServer", "public", json!([])),
        ]});
        let items = parse_items(&answer).unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].title, "Drought & heat");
        assert_eq!(items[0].url, service);
        assert_eq!(items[0].summary, "By year");
        assert_eq!(items[0].licence, "Free to use");
        assert!(items[0].page().ends_with("id=1"));
    }

    #[test]
    fn an_address_is_cut_to_its_service() {
        assert_eq!(
            service_address("https://a.example/arcgis/rest/services/X/MapServer/3?token=1")
                .as_deref(),
            Some("https://a.example/arcgis/rest/services/X/MapServer")
        );
        assert_eq!(
            service_address("https://a.example/tiles/{z}/{x}/{y}.png"),
            None
        );
    }

    fn levels(first: f64) -> Value {
        json!(
            (0..5)
                .map(|z| json!({"level": z, "resolution": first / f64::from(1 << z)}))
                .collect::<Vec<_>>()
        )
    }

    #[test]
    fn ready_tiles_in_web_mercator_are_used_and_others_drawn_by_the_service() {
        let service = "https://a.example/rest/services/Relief/MapServer";
        let mut about = json!({
            "mapName": "Layers", "copyrightText": "Esri, <i>USGS</i>", "singleFusedMapCache": true,
            "capabilities": "Map,Query",
            "tileInfo": {"cols": 256, "format": "JPEG",
                "spatialReference": {"wkid": 102100, "latestWkid": 3857},
                "lods": levels(LEVEL_0_PIXEL_M)}
        });
        let map = describe(service, &about).unwrap();
        assert_eq!(map.name, "Relief");
        assert_eq!(map.credit, "Esri, USGS");
        assert_eq!(
            map.source,
            UserSource::Tiles {
                template: format!("{service}/tile/{{z}}/{{y}}/{{x}}"),
                min_zoom: 0,
                max_zoom: 4,
                tile_px: 256
            }
        );
        // Levels of its own, or another projection: a picture per tile.
        about["tileInfo"]["lods"] = levels(1_000.0);
        let UserSource::Tiles { template, .. } = describe(service, &about).unwrap().source else {
            panic!("tiles");
        };
        assert!(
            template.contains("/export?bbox={bbox}&bboxSR=3857"),
            "{template}"
        );
        // Tiles of values alone cannot be shown.
        about["capabilities"] = json!("Image,TilesOnly");
        assert!(describe(service, &about).is_err());
    }

    #[test]
    fn an_image_service_is_asked_no_finer_than_its_pixels() {
        let service = "https://a.example/rest/services/Heat/ImageServer";
        let zoom = |pixel: f64, reference: u64| {
            let about = json!({"name": "Heat", "pixelSizeX": pixel,
                "extent": {"spatialReference": {"wkid": reference}}});
            match describe(service, &about).unwrap().source {
                UserSource::Tiles { max_zoom, .. } => max_zoom,
                UserSource::Features { .. } => panic!("tiles"),
            }
        };
        assert_eq!(zoom(993.9, 102_100), 8);
        // A twelfth of a degree is about 9 km.
        assert_eq!(zoom(0.083_333_3, 4326), 5);
        assert_eq!(zoom(0.0, 102_100), DEFAULT_MAX_ZOOM);
    }

    #[test]
    fn a_service_behind_a_sign_in_says_so() {
        let answer = json!({"error": {"code": 499, "message": "Token Required"}});
        let error = describe("https://a.example/x/MapServer", &answer).unwrap_err();
        assert!(error.to_string().contains("signed-in"), "{error}");
    }

    #[test]
    fn a_legend_has_its_symbols_and_names() {
        let pixel = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";
        let answer = json!({"layers": [
            {"layerName": "Roads", "legend": [{"label": "", "imageData": pixel}]},
            {"layerName": "Heat", "legend": [{"label": " <5", "imageData": pixel},
                                              {"label": "5 &lt; <b>x</b>", "imageData": pixel},
                                              {"label": "bad", "imageData": "????"}]},
        ]});
        let labels: Vec<String> = parse_legend(&answer)
            .unwrap()
            .into_iter()
            .map(|entry| entry.label)
            .collect();
        assert_eq!(labels, ["Roads", "<5", "5 < x"]);
        let template = "https://a.example/r/X/ImageServer/exportImage?bbox={bbox}&f=image";
        assert_eq!(
            legend_url(template).as_deref(),
            Some("https://a.example/r/X/ImageServer/legend?f=json")
        );
        assert_eq!(legend_url("https://a.example/{z}/{x}/{y}.png"), None);
    }

    /// The atlas answers, and its services draw a tile (network).
    #[tokio::test]
    #[ignore = "network: searches the Living Atlas and draws a tile of each result"]
    async fn live_atlas_services_draw() {
        for query in ["drought", "ocean", "land cover", "soil", "population"] {
            let items = search_atlas(query.into()).await.unwrap();
            println!("{query}: {} services", items.len());
            for item in items.iter().take(8) {
                let outcome = match arcgis_map(item.url.clone()).await {
                    Ok(map) => {
                        let UserSource::Tiles {
                            template, max_zoom, ..
                        } = map.source
                        else {
                            unreachable!()
                        };
                        let tile = super::super::test_tile(template.clone(), 2.min(max_zoom)).await;
                        let legend = match legend_url(&template) {
                            Some(url) => legend(&url).await.map(|rows| rows.len()),
                            None => Ok(0),
                        };
                        format!("z{max_zoom} {tile:?} legend {legend:?}")
                    }
                    Err(error) => format!("not shown: {error}"),
                };
                println!("  {}: {outcome}", item.title);
            }
        }
    }
}
