//! Read and write KML/KMZ places through the shared GeoRust KML pipeline.
use ::kml::{
    Kml, KmlReader, KmlWriter,
    types::{
        Coord, Element, Folder, Geometry, KmlDocument, KmlVersion, LineString, LinearRing,
        Placemark as KmlPlacemark, Point, Polygon,
    },
};
use globecraft_core::{
    language::Lang,
    placemark::{PathStyle, PlaceItem, PlaceNode, PlacePath, Placemark, Places},
    time::{PlaceTime, iso_utc, parse_kml_time},
};
use quick_xml::{
    Writer,
    events::{BytesDecl, Event},
};
use std::collections::HashMap;

mod guard;
mod kmz;
mod link;
pub(crate) use kmz::entry as kmz_entry;
pub use link::MIN_REFRESH_SECS;
mod overlay;
mod tour;

fn element(name: &str, content: &str) -> Kml<f64> {
    Kml::Element(Element {
        name: name.into(),
        content: Some(content.into()),
        ..Default::default()
    })
}
fn encode(node: &PlaceNode) -> Result<Kml<f64>, crate::Error> {
    let visibility = element("visibility", if node.visible { "1" } else { "0" });
    Ok(match &node.item {
        PlaceItem::Marker(pm) => {
            globecraft_core::coordinates::validate_coordinates(pm.lat, pm.lon)?;
            let Kml::Element(visibility) = visibility else {
                unreachable!()
            };
            Kml::Placemark(KmlPlacemark {
                name: Some(pm.name.clone()),
                description: Some(pm.desc.clone()),
                geometry: Some(Geometry::Point(Point::new(pm.lon, pm.lat, Some(0.0)))),
                children: std::iter::once(visibility)
                    .chain(pm.time.map(time_element))
                    .collect(),
                ..Default::default()
            })
        }
        PlaceItem::Path(path) => {
            for &(lat, lon) in &path.points {
                globecraft_core::coordinates::validate_coordinates(lat, lon)?;
            }
            let Kml::Element(visibility) = visibility else {
                unreachable!()
            };
            Kml::Placemark(KmlPlacemark {
                name: Some(path.name.clone()),
                description: Some(path.desc.clone()),
                geometry: Some(path_geometry(path)),
                children: vec![visibility, style_element(&path.style)],
                ..Default::default()
            })
        }
        PlaceItem::Tour(tour) => {
            for stop in &tour.stops {
                globecraft_core::coordinates::validate_coordinates(stop.cam.lat, stop.cam.lon)?;
            }
            Kml::Element(tour::encode(tour))
        }
        PlaceItem::Overlay(picture) => {
            for &(lat, lon) in &picture.corners {
                globecraft_core::coordinates::validate_coordinates(lat, lon)?;
            }
            Kml::Element(overlay::encode(picture, node.visible))
        }
        PlaceItem::Folder {
            name,
            description,
            link: Some(link),
            ..
        } => Kml::Element(link::encode(name, description, node.visible, link)),
        PlaceItem::Folder {
            name,
            description,
            document,
            children,
            link: None,
        } => {
            let children = children.iter().map(encode).collect::<Result<Vec<_>, _>>()?;
            if *document {
                Kml::Document {
                    attrs: Default::default(),
                    elements: [
                        element("name", name),
                        element("description", description),
                        visibility,
                    ]
                    .into_iter()
                    .chain(children)
                    .collect(),
                }
            } else {
                Kml::Folder(Folder {
                    name: Some(name.clone()),
                    description: Some(description.clone()),
                    elements: std::iter::once(visibility).chain(children).collect(),
                    ..Default::default()
                })
            }
        }
    })
}
/// A path's KML geometry: a `LineString`, or a polygon's outer ring closed by its
/// first point again; both follow the ground (`tessellate`), as Google Earth draws them.
fn path_geometry(path: &PlacePath) -> Geometry<f64> {
    let coords = |points: &mut dyn Iterator<Item = &(f64, f64)>| -> Vec<Coord<f64>> {
        points
            .map(|&(lat, lon)| Coord {
                x: lon,
                y: lat,
                z: Some(0.0),
            })
            .collect()
    };
    if path.is_polygon() {
        Geometry::Polygon(Polygon {
            outer: LinearRing {
                coords: coords(&mut path.points.iter().chain(path.points.first())),
                tessellate: true,
                ..Default::default()
            },
            tessellate: true,
            ..Default::default()
        })
    } else {
        Geometry::LineString(LineString {
            coords: coords(&mut path.points.iter()),
            tessellate: true,
            ..Default::default()
        })
    }
}

/// KML's colour text, `aabbggrr` in hexadecimal, of sRGB `rgba`.
fn kml_color([r, g, b, a]: [u8; 4]) -> String {
    format!("{a:02x}{b:02x}{g:02x}{r:02x}")
}

/// The sRGB `rgba` of KML colour text (`aabbggrr`, a leading `#` allowed).
fn parse_kml_color(text: &str) -> Option<[u8; 4]> {
    let hex = text.trim().trim_start_matches('#');
    if hex.len() != 8 || !hex.is_ascii() {
        return None;
    }
    let byte = |at: usize| u8::from_str_radix(&hex[at..at + 2], 16).ok();
    Some([byte(6)?, byte(4)?, byte(2)?, byte(0)?])
}

/// A path's inline `<Style>`: its `LineStyle` and, for the fill, its `PolyStyle`.
fn style_element(style: &PathStyle) -> Element {
    let text = |name: &str, content: String| Element {
        name: name.into(),
        content: Some(content),
        ..Default::default()
    };
    let part = |name: &str, children: Vec<Element>| Element {
        name: name.into(),
        children,
        ..Default::default()
    };
    part(
        "Style",
        vec![
            part(
                "LineStyle",
                vec![
                    text("color", kml_color(style.line)),
                    text("width", format!("{}", style.width_points)),
                ],
            ),
            part("PolyStyle", vec![text("color", kml_color(style.fill))]),
        ],
    )
}

/// What a KML `Style` says of a path's look, over `base`: its `LineStyle`'s colour and
/// width, its `PolyStyle`'s colour (`fill` 0 clears it, `outline` 0 hides the line).
fn read_style(style: &Element, base: PathStyle) -> PathStyle {
    let child = |element: &'_ Element, name: &str| -> Option<String> {
        element
            .children
            .iter()
            .find(|child| child.name == name)
            .and_then(|child| child.content.clone())
    };
    let mut out = base;
    for part in &style.children {
        match part.name.as_str() {
            "LineStyle" => {
                if let Some(color) = child(part, "color").as_deref().and_then(parse_kml_color) {
                    out.line = color;
                }
                if let Some(width) = child(part, "width")
                    .and_then(|width| width.trim().parse::<f32>().ok())
                    .filter(|width| width.is_finite() && *width >= 0.0)
                {
                    out.width_points = width.min(MAX_LINE_WIDTH_POINTS);
                }
            }
            "PolyStyle" => {
                if let Some(color) = child(part, "color").as_deref().and_then(parse_kml_color) {
                    out.fill = color;
                }
                if child(part, "fill").is_some_and(|fill| !visible(Some(&fill))) {
                    out.fill[3] = 0;
                }
                if child(part, "outline").is_some_and(|outline| !visible(Some(&outline))) {
                    out.line[3] = 0;
                }
            }
            _ => {}
        }
    }
    out
}

/// Line widths read from files stop here (points), so a damaged one cannot fill the view.
const MAX_LINE_WIDTH_POINTS: f32 = 32.0;

/// The document's shared styles by id (`#id`), each as an `Element` tree the way an
/// inline `<Style>` reads; a `StyleMap` stands for its `normal` style.
#[derive(Default)]
struct SharedStyles {
    styles: HashMap<String, Element>,
    maps: HashMap<String, String>,
}

impl SharedStyles {
    fn collect(&mut self, kml: &Kml<f64>) {
        match kml {
            Kml::KmlDocument(doc) => doc.elements.iter().for_each(|e| self.collect(e)),
            Kml::Document { elements, .. } => elements.iter().for_each(|e| self.collect(e)),
            Kml::Folder(folder) => folder.elements.iter().for_each(|e| self.collect(e)),
            Kml::Style(style) => {
                if let Some(id) = &style.id {
                    self.styles.insert(id.clone(), shared_style_element(style));
                }
            }
            Kml::StyleMap(map) => {
                if let (Some(id), Some(normal)) =
                    (&map.id, map.pairs.iter().find(|pair| pair.key == "normal"))
                {
                    self.maps.insert(id.clone(), normal.style_url.clone());
                }
            }
            _ => {}
        }
    }
    /// The style a `styleUrl` names in this document (`#id`, through one `StyleMap`).
    fn get(&self, url: &str) -> Option<&Element> {
        let id = url.trim().strip_prefix('#')?;
        match self.maps.get(id) {
            Some(normal) => self.styles.get(normal.trim().strip_prefix('#')?),
            None => self.styles.get(id),
        }
    }
}

/// A typed shared `Style`'s line and fill, as the `Element` tree an inline one reads as.
fn shared_style_element(style: &::kml::types::Style) -> Element {
    let text = |name: &str, content: String| Element {
        name: name.into(),
        content: Some(content),
        ..Default::default()
    };
    let mut children = Vec::new();
    if let Some(line) = &style.line {
        children.push(Element {
            name: "LineStyle".into(),
            children: vec![
                text("color", line.color.clone()),
                text("width", line.width.to_string()),
            ],
            ..Default::default()
        });
    }
    if let Some(poly) = &style.poly {
        children.push(Element {
            name: "PolyStyle".into(),
            children: vec![
                text("color", poly.color.clone()),
                text("fill", if poly.fill { "1" } else { "0" }.into()),
                text("outline", if poly.outline { "1" } else { "0" }.into()),
            ],
            ..Default::default()
        });
    }
    Element {
        name: "Style".into(),
        children,
        ..Default::default()
    }
}

/// A path read from a placemark's geometry: a `LineString` (two points or more), or a
/// `Polygon`'s or `LinearRing`'s outer ring (three or more; the repeated first point
/// dropped). Inner rings (holes) are not kept. The first line or polygon of a
/// `MultiGeometry` that holds no point.
fn geometry_path(geometry: &Geometry<f64>) -> Option<(Vec<(f64, f64)>, bool)> {
    let points = |coords: &[Coord<f64>]| -> Vec<(f64, f64)> {
        coords.iter().map(|coord| (coord.y, coord.x)).collect()
    };
    let ring = |coords: &[Coord<f64>]| {
        let mut ring = points(coords);
        if ring.len() > 1 && ring.first() == ring.last() {
            ring.pop();
        }
        (ring.len() >= 3).then_some((ring, true))
    };
    match geometry {
        Geometry::LineString(line) if line.coords.len() >= 2 => Some((points(&line.coords), false)),
        Geometry::LinearRing(linear) => ring(&linear.coords),
        Geometry::Polygon(polygon) => ring(&polygon.outer.coords),
        Geometry::MultiGeometry(collection)
            if !collection
                .geometries
                .iter()
                .any(|geometry| matches!(geometry, Geometry::Point(_))) =>
        {
            collection.geometries.iter().find_map(geometry_path)
        }
        _ => None,
    }
}

/// The triangles that fill a polygon's ring of (lat, lon) points, as index triples
/// (earcut over longitudes unwrapped around the first point, so a polygon across the
/// date line fills on its side). Empty when it cannot be cut (fewer than three points).
pub fn fill_triangles(points: &[(f64, f64)]) -> Vec<[usize; 3]> {
    let Some(&(_, first_lon)) = points.first() else {
        return Vec::new();
    };
    let flat: Vec<[f64; 2]> = points
        .iter()
        .map(|&(lat, lon)| {
            [
                first_lon + (lon - first_lon + 180.0).rem_euclid(360.0) - 180.0,
                lat,
            ]
        })
        .collect();
    let mut indices: Vec<u32> = Vec::new();
    earcut::Earcut::new().earcut(flat.iter().copied(), &[], &mut indices);
    indices
        .as_chunks::<3>()
        .0
        .iter()
        .map(|t| [t[0] as usize, t[1] as usize, t[2] as usize])
        .collect()
}

/// A picture packed into a KMZ: where it was, its entry in the archive, its bytes.
struct Packed {
    href: String,
    entry: String,
    bytes: Vec<u8>,
}

/// Packs the local pictures of the ground overlays in `nodes` into `packed` (once
/// each, under `files/`) and points the overlays at their entries. A picture that
/// cannot be read keeps its path.
fn pack_pictures(nodes: &mut [PlaceNode], packed: &mut Vec<Packed>) {
    for node in nodes {
        match &mut node.item {
            PlaceItem::Overlay(picture) if !crate::files::is_web(&picture.href) => {
                if let Some(done) = packed.iter().find(|done| done.href == picture.href) {
                    picture.href = done.entry.clone();
                    continue;
                }
                match crate::files::read_local(&picture.href, crate::files::MAX_PICTURE_BYTES) {
                    Ok(bytes) => {
                        let name = picture
                            .href
                            .rsplit(['/', '\\', '#'])
                            .next()
                            .filter(|name| !name.is_empty())
                            .unwrap_or("picture");
                        let entry = format!("files/{}_{name}", packed.len() + 1);
                        packed.push(Packed {
                            href: std::mem::replace(&mut picture.href, entry.clone()),
                            entry,
                            bytes,
                        });
                    }
                    Err(error) => crate::log_line!(
                        "KMZ export: the picture {} stays outside the archive: {error}",
                        picture.href
                    ),
                }
            }
            PlaceItem::Folder {
                link: None,
                children,
                ..
            } => pack_pictures(children, packed),
            _ => {}
        }
    }
}

/// Writes `places` to `path` as KML, or as KMZ (by its extension) with the pictures
/// of its ground overlays inside.
pub fn save_kml(path: &str, places: &Places) -> Result<(), crate::Error> {
    let mut packed = Vec::new();
    let packed_roots;
    let roots = if is_kmz(path) {
        let mut roots = places.roots.clone();
        pack_pictures(&mut roots, &mut packed);
        packed_roots = roots;
        &packed_roots
    } else {
        &places.roots
    };
    let mut elements = roots.iter().map(encode).collect::<Result<Vec<_>, _>>()?;
    if !matches!(elements.as_slice(), [Kml::Document { .. }]) {
        elements = vec![Kml::Document {
            attrs: Default::default(),
            elements: std::iter::once(element("name", "GlobeCraft"))
                .chain(elements)
                .collect(),
        }];
    }
    let document = Kml::KmlDocument(KmlDocument {
        version: KmlVersion::V22,
        attrs: [("xmlns".into(), "http://www.opengis.net/kml/2.2".into())].into(),
        elements,
    });
    // Validate and encode fully before touching the destination.
    let mut bytes = Vec::new();
    let mut xml = Writer::new(&mut bytes);
    xml.write_event(Event::Decl(BytesDecl::new("1.0", Some("UTF-8"), None)))?;
    drop(xml);
    KmlWriter::from_writer(&mut bytes).write(&document)?;
    let bytes = if is_kmz(path) {
        let pictures: Vec<_> = packed
            .iter()
            .map(|picture| (picture.entry.as_str(), picture.bytes.as_slice()))
            .collect();
        kmz::encode(&bytes, &pictures)?
    } else {
        bytes
    };
    Ok(crate::paths::write_atomic(
        std::path::Path::new(path),
        &bytes,
        false,
    )?)
}
/// A placemark's `TimeStamp` (`when`) or `TimeSpan` (`begin`, `end`), when it has a
/// readable one.
fn place_time(children: &[Element]) -> Option<PlaceTime> {
    let part = |element: &Element, name: &str| {
        element
            .children
            .iter()
            .find(|child| child.name == name)
            .and_then(|child| child.content.as_deref())
            .and_then(parse_kml_time)
    };
    children
        .iter()
        .find_map(|element| match element.name.as_str() {
            "TimeStamp" => part(element, "when").map(PlaceTime::Stamp),
            "TimeSpan" => {
                let (begin, end) = (part(element, "begin"), part(element, "end"));
                (begin.is_some() || end.is_some()).then_some(PlaceTime::Span { begin, end })
            }
            _ => None,
        })
}

/// The KML element of a place's time.
fn time_element(time: PlaceTime) -> Element {
    let part = |name: &str, unix: f64| Element {
        name: name.into(),
        content: Some(iso_utc(unix)),
        ..Default::default()
    };
    match time {
        PlaceTime::Stamp(unix) => Element {
            name: "TimeStamp".into(),
            children: vec![part("when", unix)],
            ..Default::default()
        },
        PlaceTime::Span { begin, end } => Element {
            name: "TimeSpan".into(),
            children: begin
                .map(|unix| part("begin", unix))
                .into_iter()
                .chain(end.map(|unix| part("end", unix)))
                .collect(),
            ..Default::default()
        },
    }
}

fn metadata(elements: &[Kml<f64>], field: &str) -> Option<String> {
    elements.iter().find_map(|entry| match entry {
        Kml::Element(element) if element.name == field => element.content.clone(),
        _ => None,
    })
}
fn visible(value: Option<&str>) -> bool {
    !matches!(value.map(str::trim), Some("0" | "false"))
}
fn collect(
    document: Kml<f64>,
    lg: Lang,
    styles: &SharedStyles,
    out: &mut Vec<PlaceNode>,
) -> Result<(), crate::Error> {
    match document {
        Kml::KmlDocument(doc) => {
            for element in doc.elements {
                collect(element, lg, styles, out)?;
            }
        }
        Kml::Document { elements, attrs } => {
            let name = metadata(&elements, "name").unwrap_or_else(|| {
                lg.text(if attrs.contains_key(guard::FOLDER_ATTRIBUTE) {
                    "places-folder-name"
                } else {
                    "places-document-name"
                })
                .into()
            });
            let description = metadata(&elements, "description").unwrap_or_default();
            let visibility = visible(metadata(&elements, "visibility").as_deref());
            let mut children = Vec::new();
            for element in elements {
                collect(element, lg, styles, &mut children)?;
            }
            let mut node = PlaceNode::folder(
                name,
                description,
                !attrs.contains_key(guard::FOLDER_ATTRIBUTE),
                children,
            );
            node.visible = visibility;
            out.push(node);
        }
        Kml::Folder(folder) => {
            let visibility = visible(metadata(&folder.elements, "visibility").as_deref());
            let mut children = Vec::new();
            for element in folder.elements {
                collect(element, lg, styles, &mut children)?;
            }
            let mut node = PlaceNode::folder(
                folder
                    .name
                    .unwrap_or_else(|| lg.text("places-folder-name").into()),
                folder.description.unwrap_or_default(),
                false,
                children,
            );
            node.visible = visibility;
            out.push(node);
        }
        Kml::Element(element) if element.name == "Tour" => {
            out.push(PlaceNode::tour(tour::decode(&element, lg)?));
        }
        Kml::Element(element) if element.name == "NetworkLink" => {
            let (name, description, visible, link) =
                link::decode(&element, lg.text("places-link-fallback-name"))?;
            let mut node = PlaceNode::link(name, description, link);
            node.visible = visible;
            out.push(node);
        }
        Kml::Element(element) if element.name == "GroundOverlay" => {
            let (picture, visible) =
                overlay::decode(&element, lg.text("places-overlay-fallback-name"))?;
            let mut node = PlaceNode::overlay(picture);
            node.visible = visible;
            out.push(node);
        }
        Kml::Placemark(pm) if pm.geometry.as_ref().and_then(geometry_path).is_some() => {
            let (points, closed) = pm.geometry.as_ref().and_then(geometry_path).unwrap();
            for &(lat, lon) in &points {
                globecraft_core::coordinates::validate_coordinates(lat, lon)?;
            }
            let shared = pm.style_url.as_deref().and_then(|url| styles.get(url));
            let inline = pm.children.iter().find(|entry| entry.name == "Style");
            let style = [shared, inline]
                .into_iter()
                .flatten()
                .fold(PathStyle::default(), |style, element| {
                    read_style(element, style)
                });
            let mut node = PlaceNode::path(PlacePath {
                name: pm
                    .name
                    .map(|s| s.trim().to_owned())
                    .unwrap_or_else(|| lg.text("placemarks-fallback-name").into()),
                desc: pm.description.unwrap_or_default().trim().to_owned(),
                points,
                closed,
                style,
            });
            node.visible = visible(
                pm.children
                    .iter()
                    .find(|entry| entry.name == "visibility")
                    .and_then(|entry| entry.content.as_deref()),
            );
            out.push(node);
        }
        Kml::Placemark(pm) => {
            if let Some(coord) = pm.geometry.as_ref().and_then(first_coordinate) {
                let (lat, lon) =
                    globecraft_core::coordinates::validate_coordinates(coord.y, coord.x)?;
                let visibility = visible(
                    pm.children
                        .iter()
                        .find(|entry| entry.name == "visibility")
                        .and_then(|entry| entry.content.as_deref()),
                );
                let mut node = PlaceNode::marker(Placemark {
                    name: pm
                        .name
                        .map(|s| s.trim().to_owned())
                        .unwrap_or_else(|| lg.text("placemarks-fallback-name").into()),
                    desc: pm.description.unwrap_or_default().trim().to_owned(),
                    lat,
                    lon,
                    time: place_time(&pm.children),
                });
                node.visible = visibility;
                out.push(node);
            }
        }
        _ => {}
    }
    Ok(())
}

// A Placemark that is not a path (`geometry_path`) is a marker at its first coordinate.
fn first_coordinate(geometry: &Geometry<f64>) -> Option<Coord<f64>> {
    match geometry {
        Geometry::Point(point) => Some(point.coord),
        Geometry::LineString(line) => line.coords.first().copied(),
        Geometry::LinearRing(ring) => ring.coords.first().copied(),
        Geometry::Polygon(polygon) => polygon.outer.coords.first().copied(),
        Geometry::MultiGeometry(collection) => {
            collection.geometries.iter().find_map(first_coordinate)
        }
        _ => None,
    }
}

pub(crate) fn parse_tree(txt: &str, lg: Lang) -> Result<Places, crate::Error> {
    let xml = guard::prepare(txt)?;
    let document = match KmlReader::<_, f64>::from_reader(xml.as_slice()).read() {
        Ok(document) => document,
        Err(::kml::Error::NoElements) => return Ok(Places::default()),
        Err(error) => return Err(error.into()),
    };
    places_from_document(document, lg)
}

/// A KMZ archive held in memory, read as [`load_kml`] reads one from a file.
#[cfg(feature = "fuzzing")]
pub(crate) fn parse_kmz(bytes: &[u8], lg: Lang) -> Result<Places, crate::Error> {
    parse_tree(&kmz::decode_from(std::io::Cursor::new(bytes))?, lg)
}

fn places_from_document(document: Kml<f64>, lg: Lang) -> Result<Places, crate::Error> {
    let mut styles = SharedStyles::default();
    styles.collect(&document);
    let mut out = Vec::new();
    collect(document, lg, &styles, &mut out)?;
    Ok(Places { roots: out })
}

fn is_kmz(path: &str) -> bool {
    std::path::Path::new(path)
        .extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("kmz"))
}

pub fn load_kml(path: &str, lg: Lang) -> Result<Places, crate::Error> {
    // Both formats pass through the guard: kml 0.14 can panic, loop or recurse
    // without bound on unprepared XML. Missing files stay `Error::Io(NotFound)`
    // for startup pruning of missing sources.
    let kmz = is_kmz(path);
    let txt = if kmz {
        kmz::decode(path)?
    } else {
        text_of(std::fs::read(path)?)
    };
    let mut places = parse_tree(&txt, lg)?;
    resolve_relative(&mut places.roots, path, kmz);
    Ok(places)
}

/// Pictures on the ground and network links named relatively, found beside `source`
/// (a file or a web address) or, for a KMZ file, inside it.
fn resolve_relative(nodes: &mut [PlaceNode], source: &str, kmz: bool) {
    for node in nodes {
        match &mut node.item {
            PlaceItem::Overlay(picture) => {
                picture.href = overlay::resolve(&picture.href, source, kmz);
            }
            PlaceItem::Folder {
                link: Some(link), ..
            } => link.href = overlay::resolve(&link.href, source, kmz),
            PlaceItem::Folder { children, .. } => resolve_relative(children, source, kmz),
            _ => {}
        }
    }
}

/// What a network link at `href` loaded (KML or KMZ bytes), its relative names
/// resolved against it.
pub(crate) fn parse_linked(bytes: Vec<u8>, href: &str, lg: Lang) -> Result<Places, crate::Error> {
    let kmz = bytes.starts_with(b"PK");
    let txt = if kmz {
        kmz::decode_from(std::io::Cursor::new(bytes))?
    } else {
        text_of(bytes)
    };
    let mut places = parse_tree(&txt, lg)?;
    // Inside a downloaded KMZ only web addresses can be reached again.
    resolve_relative(&mut places.roots, href, kmz && !href.starts_with("http"));
    Ok(places)
}

/// A KML file's text. KML is UTF-8, but files written by older programs come as
/// UTF-16 (with its byte-order mark) or in a one-byte Western encoding; reading
/// those as Latin-1 keeps their accented names instead of refusing the file.
fn text_of(bytes: Vec<u8>) -> String {
    let utf16 = |big_endian: bool| {
        let units: Vec<u16> = bytes[2..]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| {
                if big_endian {
                    u16::from_be_bytes(*pair)
                } else {
                    u16::from_le_bytes(*pair)
                }
            })
            .collect();
        String::from_utf16_lossy(&units)
    };
    match bytes.as_slice() {
        [0xff, 0xfe, ..] => utf16(false),
        [0xfe, 0xff, ..] => utf16(true),
        _ => match String::from_utf8(bytes) {
            Ok(text) => text
                .strip_prefix('\u{feff}')
                .map(str::to_owned)
                .unwrap_or(text),
            Err(error) => error.into_bytes().into_iter().map(char::from).collect(),
        },
    }
}

#[cfg(test)]
mod tests;
