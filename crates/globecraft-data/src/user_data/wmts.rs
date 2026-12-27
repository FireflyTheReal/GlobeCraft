//! A WMTS service's layers, from its capabilities document: those with tiles in Web
//! Mercator's own levels, which the globe draws as any web map.
use super::arcgis::{plain_text, shortened};
use super::capabilities::reference_text;
use super::services::{Gives, Offer, percent};
use super::{UserSource, services};
use quick_xml::events::{BytesStart, Event};
use std::collections::HashMap;

/// Deeper documents are refused.
const MAX_DEPTH: usize = 64;
/// The scale of level 0 with 256-pixel tiles, as the standard counts it.
const LEVEL_0_SCALE: f64 = 559_082_264.028_717_8;
/// The corner every Web Mercator grid begins at, metres.
const CORNER_M: f64 = 20_037_508.342_789;
const FINEST_LEVEL: i32 = 22;

/// An element with what it holds; names without their prefix.
#[derive(Default)]
struct Node {
    name: String,
    attrs: HashMap<String, String>,
    text: String,
    children: Vec<Node>,
}

impl Node {
    fn all<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Node> {
        self.children.iter().filter(move |child| child.name == name)
    }
    fn child(&self, name: &str) -> Option<&Node> {
        self.children.iter().find(|child| child.name == name)
    }
    fn says(&self, name: &str) -> Option<&str> {
        let text = self.child(name)?.text.trim();
        (!text.is_empty()).then_some(text)
    }
    fn number(&self, name: &str) -> Option<f64> {
        self.says(name)?.parse().ok()
    }
}

fn read_tree(bytes: &[u8]) -> Result<Node, crate::Error> {
    fn node(tag: &BytesStart<'_>) -> Node {
        let attrs = tag.attributes().flatten().map(|attribute| {
            let name = attribute.key.local_name().as_ref().to_owned();
            // `&amp;` in an address.
            let value = attribute.value.replace("&amp;", "&");
            (name, value)
        });
        Node {
            name: tag.local_name().as_ref().to_owned(),
            attrs: attrs.collect(),
            ..Node::default()
        }
    }
    let mut reader = quick_xml::Reader::from_reader(bytes);
    let mut buffer = Vec::new();
    let mut open = vec![Node::default()];
    loop {
        match reader.read_event_into(&mut buffer)? {
            Event::Start(tag) => {
                if open.len() > MAX_DEPTH {
                    return Err(crate::Error::msg("the capabilities are nested too deeply"));
                }
                open.push(node(&tag));
            }
            Event::Empty(tag) => {
                if let Some(parent) = open.last_mut() {
                    parent.children.push(node(&tag));
                }
            }
            Event::End(_) => {
                if let (Some(done), Some(parent)) = (open.pop(), open.last_mut()) {
                    parent.children.push(done);
                } else {
                    return Err(crate::Error::msg("the capabilities close what is not open"));
                }
            }
            event @ (Event::Text(_) | Event::CData(_) | Event::GeneralRef(_)) => {
                let piece = match &event {
                    Event::Text(text) => text.xml10_content().into_owned(),
                    Event::CData(text) => text.xml10_content().into_owned(),
                    Event::GeneralRef(reference) => reference_text(reference).unwrap_or_default(),
                    _ => String::new(),
                };
                if let Some(node) = open.last_mut() {
                    node.text.push_str(&piece);
                }
            }
            Event::Eof => break,
            _ => {}
        }
        buffer.clear();
    }
    let root = open.swap_remove(0);
    (root.children.into_iter().next()).ok_or_else(|| crate::Error::msg("an empty document"))
}

/// A set of tile grids that are the web maps' own levels.
struct Grid {
    /// What stands before the level in a grid's name: "" or "EPSG:3857:".
    prefix: String,
    levels: Vec<u8>,
    tile_px: u16,
}

fn grid(set: &Node) -> Option<Grid> {
    let system = set.says("SupportedCRS")?;
    if !["3857", "900913", "102100"]
        .iter()
        .any(|n| system.contains(n))
    {
        return None;
    }
    let mut found: Option<Grid> = None;
    for matrix in set.all("TileMatrix") {
        let (id, side) = (matrix.says("Identifier")?, matrix.number("TileWidth")?);
        let scale = matrix.number("ScaleDenominator")?;
        let level = (LEVEL_0_SCALE * 256.0 / side / scale).log2();
        let z = level.round();
        let corner = matrix.says("TopLeftCorner")?.split_whitespace();
        let mut begins = corner.map(|part| part.parse::<f64>().ok());
        let whole = begins.all(|part| part.is_some_and(|m| (m.abs() - CORNER_M).abs() < 10.0));
        // A grid of a part of the world only counts its tiles from elsewhere.
        if !whole || (level - z).abs() > 0.02 || !(0..=FINEST_LEVEL).contains(&(z as i32)) {
            continue;
        }
        let z = z as u8;
        let Some(prefix) = id.strip_suffix(&z.to_string()) else {
            continue;
        };
        match &mut found {
            Some(grid) if grid.prefix == prefix && f64::from(grid.tile_px) == side => {
                grid.levels.push(z);
            }
            Some(_) => {}
            None if side == 256.0 || side == 512.0 => {
                found = Some(Grid {
                    prefix: prefix.to_owned(),
                    levels: vec![z],
                    tile_px: side as u16,
                });
            }
            None => {}
        }
    }
    found
}

/// The layers of the WMTS whose capabilities at `address` are `bytes`.
pub(super) fn offers(address: &str, bytes: &[u8]) -> Result<Vec<Offer>, crate::Error> {
    let root = read_tree(bytes)?;
    let contents = (root.child("Contents"))
        .ok_or_else(|| crate::Error::msg("this service lists no map tiles (is it a WMTS?)"))?;
    let grids: HashMap<&str, Grid> = contents
        .all("TileMatrixSet")
        .filter_map(|set| Some((set.says("Identifier")?, grid(set)?)))
        .collect();
    // Where tiles are asked with a query, for layers without a template of their own.
    let operations = root.child("OperationsMetadata");
    let get_tile = operations.and_then(|all| {
        all.all("Operation")
            .find(|one| one.attrs.get("name").is_some_and(|name| name == "GetTile"))
    });
    let query = get_tile
        .and_then(|one| {
            one.child("DCP")?
                .child("HTTP")?
                .child("Get")?
                .attrs
                .get("href")
        })
        .cloned()
        .unwrap_or_else(|| services::without_request(address));
    let provider = root.child("ServiceProvider");
    let credit = provider.and_then(|one| one.says("ProviderName"));
    let about = root.child("ServiceIdentification");
    let terms = about.and_then(|one| one.says("AccessConstraints"));
    let terms = terms.filter(|terms| !terms.eq_ignore_ascii_case("none"));
    let offers: Vec<Offer> = contents
        .all("Layer")
        .filter_map(|layer| {
            Some(Offer {
                title: plain_text(layer.says("Title").or(layer.says("Identifier"))?),
                summary: shortened(&plain_text(layer.says("Abstract").unwrap_or_default())),
                credit: plain_text(credit.unwrap_or_default()),
                licence: shortened(&plain_text(terms.unwrap_or_default())),
                gives: Gives::Layer(source(layer, &grids, &query)?),
            })
        })
        .collect();
    if offers.is_empty() {
        return Err(crate::Error::msg(
            "this WMTS has no pictures in Web Mercator, which the globe needs",
        ));
    }
    Ok(offers)
}

fn source(layer: &Node, grids: &HashMap<&str, Grid>, query: &str) -> Option<UserSource> {
    let picture = |format: &&str| {
        ["png", "jpeg", "jpg", "webp"]
            .iter()
            .any(|k| format.contains(k))
    };
    let formats: Vec<&str> = (layer.all("Format"))
        .map(|format| format.text.trim())
        .collect();
    let png = formats.iter().copied().find(|one| one.contains("png"));
    let format = png.or_else(|| formats.iter().copied().find(picture))?;
    // Of the grids it has, the one that goes deepest.
    let (set, link, grid) = layer
        .all("TileMatrixSetLink")
        .filter_map(|link| {
            let set = link.says("TileMatrixSet")?;
            Some((set, link, grids.get(set)?))
        })
        .max_by_key(|(.., grid)| grid.levels.iter().max().copied())?;
    let limits: Vec<&str> = (link.child("TileMatrixSetLimits").into_iter())
        .flat_map(|limits| limits.all("TileMatrixLimits"))
        .filter_map(|limit| limit.says("TileMatrix"))
        .collect();
    let has = |z: &&u8| limits.is_empty() || limits.contains(&&*format!("{}{z}", grid.prefix));
    let levels = || grid.levels.iter().filter(has);
    let (min_zoom, max_zoom) = (*levels().min()?, *levels().max()?);
    let usual = |style: &&Node| {
        style
            .attrs
            .get("isDefault")
            .is_some_and(|yes| yes == "true")
    };
    let style = (layer.all("Style").find(usual)).or(layer.child("Style"));
    let style = style
        .and_then(|style| style.says("Identifier"))
        .unwrap_or("default");
    let dimensions: Vec<(String, String)> = layer
        .all("Dimension")
        .filter_map(|one| {
            let name = one.says("Identifier")?.to_ascii_lowercase();
            let last = one.all("Value").last().map(|value| value.text.trim());
            let usual = one.says("Default").or(last)?;
            // Pictures of every day follow the app's time.
            let daily = usual.len() == 10
                && globecraft_core::time::parse_iso(usual).is_some()
                && one
                    .all("Value")
                    .any(|value| value.text.trim().ends_with("/P1D"));
            let value = if name == "time" && daily {
                "{date}"
            } else {
                usual
            };
            Some((name, value.to_owned()))
        })
        .collect();
    let own = layer.all("ResourceURL").find(|one| {
        let is = |key: &str, word: &str| one.attrs.get(key).is_some_and(|text| text == word);
        is("resourceType", "tile") && is("format", format)
    });
    let template = match own.and_then(|one| one.attrs.get("template")) {
        Some(template) => filled(template, |name| match name {
            "style" => Some(style.to_owned()),
            "tilematrixset" => Some(set.to_owned()),
            "tilematrix" => Some(format!("{}{{z}}", grid.prefix)),
            "tilerow" => Some("{y}".into()),
            "tilecol" => Some("{x}".into()),
            _ => {
                let known = dimensions.iter().find(|(known, _)| known == name);
                known.map(|(_, value)| value.clone())
            }
        })?,
        None => {
            let id = layer.says("Identifier")?;
            let joiner = match query.chars().last()? {
                '?' | '&' => "",
                _ if query.contains('?') => "&",
                _ => "?",
            };
            let mut address = format!(
                "{query}{joiner}SERVICE=WMTS&REQUEST=GetTile&VERSION=1.0.0&LAYER={}&STYLE={}\
                 &TILEMATRIXSET={}&TILEMATRIX={}{{z}}&TILEROW={{y}}&TILECOL={{x}}&FORMAT={}",
                percent(id),
                percent(style),
                percent(set),
                percent(&grid.prefix),
                percent(format)
            );
            for (name, value) in &dimensions {
                address.push_str(&format!("&{name}={value}"));
            }
            address
        }
    };
    Some(UserSource::Tiles {
        template,
        min_zoom,
        max_zoom,
        tile_px: grid.tile_px,
    })
}

/// A template with every `{Name}` replaced; `None` when one has no value.
fn filled(template: &str, value: impl Fn(&str) -> Option<String>) -> Option<String> {
    let mut out = String::with_capacity(template.len());
    let mut rest = template;
    while let Some((before, after)) = rest.split_once('{') {
        let (name, after) = after.split_once('}')?;
        out.push_str(before);
        out.push_str(&value(&name.to_ascii_lowercase())?);
        rest = after;
    }
    out.push_str(rest);
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn matrix(id: &str, scale: f64, corner: &str) -> String {
        format!(
            "<TileMatrix><ows:Identifier>{id}</ows:Identifier><ScaleDenominator>{scale}</ScaleDenominator>
             <TopLeftCorner>{corner}</TopLeftCorner><TileWidth>256</TileWidth></TileMatrix>"
        )
    }

    fn document(layers: &str) -> String {
        let corner = "-20037508.3427892 20037508.3427892";
        let levels: String = (0..4)
            .map(|z| {
                matrix(
                    &format!("EPSG:3857:{z}"),
                    LEVEL_0_SCALE / 2f64.powi(z),
                    corner,
                )
            })
            .collect();
        let part = matrix("0", 1e6, "420000 350000");
        format!(
            r#"<Capabilities xmlns:ows="o" xmlns:xlink="x"><ows:ServiceProvider>
              <ows:ProviderName>Survey &amp; Co</ows:ProviderName></ows:ServiceProvider>
              <ows:OperationsMetadata><ows:Operation name="GetTile"><ows:DCP><ows:HTTP>
                <ows:Get xlink:href="https://a.example/wmts?key=1&amp;"/></ows:HTTP></ows:DCP>
              </ows:Operation></ows:OperationsMetadata><Contents>{layers}
              <TileMatrixSet><ows:Identifier>web</ows:Identifier>
                <ows:SupportedCRS>urn:ogc:def:crs:EPSG:6.18:3:3857</ows:SupportedCRS>{levels}</TileMatrixSet>
              <TileMatrixSet><ows:Identifier>own</ows:Identifier>
                <ows:SupportedCRS>urn:ogc:def:crs:EPSG::2056</ows:SupportedCRS>{part}</TileMatrixSet>
              </Contents></Capabilities>"#
        )
    }

    fn template(offer: &Offer) -> (&str, u8, u8) {
        match &offer.gives {
            Gives::Layer(UserSource::Tiles {
                template,
                min_zoom,
                max_zoom,
                ..
            }) => (template, *min_zoom, *max_zoom),
            _ => panic!("a tile layer"),
        }
    }

    #[test]
    fn layers_with_templates_and_with_queries_are_read() {
        let daily = "<Dimension><ows:Identifier>Time</ows:Identifier><Default>2026-12-26</Default>
            <Value>2000-02-24/2026-12-26/P1D</Value></Dimension>";
        let text = document(&format!(
            r#"<Layer><ows:Title>Snow</ows:Title><ows:Identifier>snow</ows:Identifier>
               <Style isDefault="true"><ows:Identifier>blue</ows:Identifier></Style>
               <Format>image/png</Format>{daily}
               <TileMatrixSetLink><TileMatrixSet>web</TileMatrixSet></TileMatrixSetLink>
               <ResourceURL format="image/png" resourceType="tile"
                 template="https://t.example/snow/{{Style}}/{{Time}}/{{TileMatrixSet}}/{{TileMatrix}}/{{TileRow}}/{{TileCol}}.png"/>
             </Layer>
             <Layer><ows:Title>Old map</ows:Title><ows:Identifier>old map</ows:Identifier>
               <Style><ows:Identifier>default</ows:Identifier></Style><Format>image/jpeg</Format>
               <TileMatrixSetLink><TileMatrixSet>web</TileMatrixSet><TileMatrixSetLimits>
                 <TileMatrixLimits><TileMatrix>EPSG:3857:1</TileMatrix></TileMatrixLimits>
                 <TileMatrixLimits><TileMatrix>EPSG:3857:2</TileMatrix></TileMatrixLimits>
               </TileMatrixSetLimits></TileMatrixSetLink></Layer>
             <Layer><ows:Title>Only there</ows:Title><ows:Identifier>x</ows:Identifier>
               <Format>image/png</Format>
               <TileMatrixSetLink><TileMatrixSet>own</TileMatrixSet></TileMatrixSetLink></Layer>"#
        ));
        let offers = offers("https://a.example/caps.xml", text.as_bytes()).unwrap();
        assert_eq!(offers.len(), 2);
        assert_eq!(offers[0].credit, "Survey & Co");
        assert_eq!(
            template(&offers[0]),
            (
                "https://t.example/snow/blue/{date}/web/EPSG:3857:{z}/{y}/{x}.png",
                0,
                3
            )
        );
        let (address, low, high) = template(&offers[1]);
        assert_eq!((low, high), (1, 2));
        assert!(
            address.starts_with("https://a.example/wmts?key=1&SERVICE=WMTS&REQUEST=GetTile")
                && address.contains("LAYER=old%20map&")
                && address.contains("TILEMATRIX=EPSG:3857:{z}&TILEROW={y}&TILECOL={x}"),
            "{address}"
        );
    }

    #[test]
    fn a_service_of_another_grid_says_so() {
        let text = document(
            "<Layer><ows:Title>Only there</ows:Title><Format>image/png</Format>
             <TileMatrixSetLink><TileMatrixSet>own</TileMatrixSet></TileMatrixSetLink></Layer>",
        );
        let error = offers("https://a.example", text.as_bytes()).unwrap_err();
        assert!(error.to_string().contains("Web Mercator"), "{error}");
        assert!(offers("https://a.example", b"<Capabilities/>").is_err());
        assert!(read_tree(b"</a>").is_err());
        assert!(read_tree("<a>".repeat(100).as_bytes()).is_err());
    }
}
