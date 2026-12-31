//! Read and write KML/KMZ places through the shared GeoRust KML pipeline.
use ::kml::{
    Kml, KmlReader, KmlWriter,
    types::{Element, Folder, Geometry, KmlDocument, KmlVersion, Placemark as KmlPlacemark, Point},
};
use globecraft_core::{
    body::Body,
    language::Lang,
    placemark::{PlaceItem, PlaceModel, PlaceNode, PlacePath, Placemark, Places, StandingPhoto},
    time::{PlaceTime, iso_utc, parse_kml_time},
};
use quick_xml::{
    Writer,
    events::{BytesDecl, Event},
};

mod guard;
mod kmz;
mod left_out;
mod link;
pub(crate) use kmz::entry as kmz_entry;
pub use left_out::{LeftOut, Why};
pub use link::MIN_REFRESH_SECS;
mod overlay;
mod shape;
mod stand;
mod style;
mod tour;
mod world;

fn element(name: &str, content: &str) -> Kml<f64> {
    Kml::Element(Element {
        name: name.into(),
        content: Some(content.into()),
        ..Default::default()
    })
}
fn encode(node: &PlaceNode) -> Result<Kml<f64>, crate::Error> {
    let visibility = Element {
        name: "visibility".into(),
        content: Some(if node.visible { "1" } else { "0" }.into()),
        ..Default::default()
    };
    Ok(match &node.item {
        PlaceItem::Marker(pm) => {
            globecraft_core::coordinates::validate_coordinates(pm.lat, pm.lon)?;
            if let Some(photo) = &pm.photo {
                let named = [("name", &pm.name), ("description", &pm.desc)];
                let children = (named.into_iter())
                    .map(|(name, text)| overlay::text(name, text.clone()))
                    .chain([visibility])
                    .chain(pm.time.map(time_element))
                    .chain(style::of_marker(&pm.style))
                    .chain(world::encode(node.world))
                    .chain(stand::encode_photo(pm, photo))
                    .collect();
                return Ok(Kml::Element(overlay::parent("PhotoOverlay", children)));
            }
            Kml::Placemark(KmlPlacemark {
                name: Some(pm.name.clone()),
                description: Some(pm.desc.clone()),
                geometry: Some(Geometry::Point(Point::new(pm.lon, pm.lat, Some(0.0)))),
                children: std::iter::once(visibility)
                    .chain(pm.time.map(time_element))
                    .chain(style::of_marker(&pm.style))
                    .chain(world::encode(node.world))
                    .collect(),
                ..Default::default()
            })
        }
        PlaceItem::Path(path) => {
            for &(lat, lon) in path.points.iter().chain(path.holes.iter().flatten()) {
                globecraft_core::coordinates::validate_coordinates(lat, lon)?;
            }
            let track = shape::track(path);
            Kml::Placemark(KmlPlacemark {
                name: Some(path.name.clone()),
                description: Some(path.desc.clone()),
                geometry: track.is_none().then(|| shape::geometry(path)),
                children: [visibility, style::of_path(&path.style)]
                    .into_iter()
                    .chain(world::encode(node.world))
                    .chain(track)
                    .collect(),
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
            let mut element = overlay::encode(picture, node.visible);
            element.children.extend(world::encode(node.world));
            Kml::Element(element)
        }
        PlaceItem::Model(model) => {
            globecraft_core::coordinates::validate_coordinates(model.lat, model.lon)?;
            Kml::Placemark(KmlPlacemark {
                name: Some(model.name.clone()),
                description: Some(model.desc.clone()),
                geometry: None,
                children: std::iter::once(visibility)
                    .chain(world::encode(node.world))
                    .chain([stand::encode_model(model)])
                    .collect(),
                ..Default::default()
            })
        }
        PlaceItem::Screen(picture) => {
            let mut element = stand::encode_screen(picture, node.visible);
            element.children.extend(world::encode(node.world));
            Kml::Element(element)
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
                        Kml::Element(visibility),
                    ]
                    .into_iter()
                    .chain(children)
                    .collect(),
                }
            } else {
                Kml::Folder(Folder {
                    name: Some(name.clone()),
                    description: Some(description.clone()),
                    elements: std::iter::once(Kml::Element(visibility))
                        .chain(children)
                        .collect(),
                    ..Default::default()
                })
            }
        }
    })
}
/// The triangles that fill a polygon's ring of (lat, lon) points without its `holes`,
/// as index triples into the points and then the holes' (earcut over longitudes
/// unwrapped around the first point, so a polygon across the date line fills on its
/// side). Empty when it cannot be cut (fewer than three points).
pub fn fill_triangles(points: &[(f64, f64)], holes: &[Vec<(f64, f64)>]) -> Vec<[usize; 3]> {
    let Some(&(_, first_lon)) = points.first() else {
        return Vec::new();
    };
    let flat: Vec<[f64; 2]> = (points.iter().chain(holes.iter().flatten()))
        .map(|&(lat, lon)| {
            [
                first_lon + (lon - first_lon + 180.0).rem_euclid(360.0) - 180.0,
                lat,
            ]
        })
        .collect();
    let mut from = points.len() as u32;
    let starts: Vec<u32> = holes
        .iter()
        .map(|hole| {
            let start = from;
            from += hole.len() as u32;
            start
        })
        .collect();
    let mut indices: Vec<u32> = Vec::new();
    earcut::Earcut::new().earcut(flat.iter().copied(), &starts, &mut indices);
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

/// Packs the local pictures of the ground overlays and icons in `nodes` into `packed`
/// (once each, under `files/`) and points the places at their entries. A picture that
/// cannot be read keeps its path.
fn pack_pictures(nodes: &mut [PlaceNode], packed: &mut Vec<Packed>) {
    each_model(nodes, &mut |model| {
        crate::place_models::name_pictures(model)
    });
    each_picture(nodes, &mut |href| {
        if crate::files::is_web(href) {
            return;
        }
        if let Some(done) = packed.iter().find(|done| done.href == *href) {
            *href = done.entry.clone();
            return;
        }
        match crate::files::read_local(href, crate::files::MAX_PICTURE_BYTES) {
            Ok(bytes) => {
                let name = (href.rsplit(['/', '\\', '#']).next())
                    .filter(|name| !name.is_empty())
                    .unwrap_or("picture");
                let entry = format!("files/{}_{name}", packed.len() + 1);
                packed.push(Packed {
                    href: std::mem::replace(href, entry.clone()),
                    entry,
                    bytes,
                });
            }
            Err(error) => crate::log_line!(
                "KMZ export: the picture {href} stays outside the archive: {error}"
            ),
        }
    });
}

fn each_model(nodes: &mut [PlaceNode], visit: &mut impl FnMut(&mut PlaceModel)) {
    for node in nodes {
        match &mut node.item {
            PlaceItem::Model(model) => visit(model),
            PlaceItem::Folder {
                link: None,
                children,
                ..
            } => each_model(children, visit),
            _ => {}
        }
    }
}

/// Every file's address among `nodes`: pictures, icons, photos, 3D models and what is on
/// them, but not what network links loaded.
fn each_picture(nodes: &mut [PlaceNode], visit: &mut impl FnMut(&mut String)) {
    for node in nodes {
        match &mut node.item {
            PlaceItem::Overlay(picture) => visit(&mut picture.href),
            PlaceItem::Marker(pm) => {
                pm.style.icon.iter_mut().for_each(&mut *visit);
                pm.photo.iter_mut().for_each(|photo| visit(&mut photo.href));
            }
            PlaceItem::Screen(picture) => visit(&mut picture.href),
            PlaceItem::Model(model) => {
                visit(&mut model.href);
                model.pictures.iter_mut().for_each(|(_, at)| visit(at));
            }
            PlaceItem::Folder {
                link: None,
                children,
                ..
            } => each_picture(children, visit),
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
        attrs: std::iter::once(("xmlns".into(), "http://www.opengis.net/kml/2.2".into()))
            .chain(world::hint(places))
            .collect(),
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
/// What a document says of all its places.
struct Context {
    lg: Lang,
    styles: style::Shared,
    /// The world its places lie on where they do not say.
    world: Body,
    /// What is not taken over.
    left_out: std::cell::RefCell<Vec<LeftOut>>,
    /// The first entry that could not be read: the file's error when no other could.
    failed: std::cell::RefCell<Option<crate::Error>>,
}

impl Context {
    fn leave_out(&self, entry: LeftOut) {
        self.left_out.borrow_mut().push(entry);
    }

    /// What reading an entry called `name` gave; one that cannot be read is left out
    /// alone, not the file with it.
    fn read<T>(&self, name: String, read: Result<T, crate::Error>) -> Option<T> {
        match read {
            Ok(read) => Some(read),
            Err(error) => {
                crate::log_line!("A KML entry could not be read: {error}");
                self.leave_out(LeftOut {
                    why: Why::Broken,
                    name,
                });
                self.failed.borrow_mut().get_or_insert(error);
                None
            }
        }
    }
}

fn collect(
    document: Kml<f64>,
    context: &Context,
    out: &mut Vec<PlaceNode>,
) -> Result<(), crate::Error> {
    let lg = context.lg;
    match document {
        Kml::KmlDocument(doc) => {
            for element in doc.elements {
                collect(element, context, out)?;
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
                collect(element, context, &mut children)?;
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
                collect(element, context, &mut children)?;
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
            let name = left_out::name_of(&element.children);
            let tour = context.read(name, tour::decode(&element, lg));
            out.extend(tour.map(PlaceNode::tour));
        }
        Kml::Element(element) if element.name == "NetworkLink" => {
            let name = left_out::name_of(&element.children);
            let link = link::decode(&element, lg.text("places-link-fallback-name"));
            let Some((name, description, visible, link)) = context.read(name, link) else {
                return Ok(());
            };
            let mut node = PlaceNode::link(name, description, link);
            node.visible = visible;
            out.push(node);
        }
        Kml::Element(element) if element.name == "GroundOverlay" => {
            let name = left_out::name_of(&element.children);
            let picture = overlay::decode(&element, lg.text("places-overlay-fallback-name"));
            let Some((picture, visible)) = context.read(name, picture) else {
                return Ok(());
            };
            let world = world::decode(&element.children).unwrap_or(context.world);
            let mut node = PlaceNode::overlay(picture).on(world);
            node.visible = visible;
            out.push(node);
        }
        Kml::Element(element) if element.name == "ScreenOverlay" => {
            let name = left_out::name_of(&element.children);
            let Some(mut picture) = context.read(name.clone(), stand::decode_screen(&element))
            else {
                return Ok(());
            };
            picture.name = if name.is_empty() {
                lg.text("places-screen-fallback-name").to_owned()
            } else {
                name
            };
            let world = world::decode(&element.children).unwrap_or(context.world);
            let mut node = PlaceNode::screen(picture).on(world);
            node.visible = visible(content(&element.children, "visibility"));
            out.push(node);
        }
        Kml::Element(element) if element.name == "PhotoOverlay" => {
            let name = left_out::name_of(&element.children);
            match context.read(name.clone(), stand::decode_photo(&element)) {
                Some(Some((place, photo))) => {
                    out.push(photo_node(&element, name, place, photo, context));
                }
                Some(None) => context.leave_out(LeftOut {
                    why: Why::PhotoOverlay,
                    name,
                }),
                None => {}
            }
        }
        Kml::Placemark(pm) => {
            let name = pm.name.as_deref().unwrap_or_default().trim().to_owned();
            let nothing = left_out::placeless(&name);
            match context.read(name, placemark(pm, context)) {
                Some(None) => context.leave_out(nothing),
                Some(Some(node)) => out.push(node),
                None => {}
            }
        }
        _ => {}
    }
    Ok(())
}

fn content<'a>(children: &'a [Element], name: &str) -> Option<&'a str> {
    let child = children.iter().find(|child| child.name == name)?;
    child.content.as_deref()
}

/// A `PhotoOverlay` as the placemark where it was taken.
fn photo_node(
    element: &Element,
    name: String,
    (lat, lon): (f64, f64),
    photo: StandingPhoto,
    context: &Context,
) -> PlaceNode {
    let shared =
        content(&element.children, "styleUrl").and_then(|url| context.styles.get(url.trim()));
    let inline = element.children.iter().find(|entry| entry.name == "Style");
    let marker = Placemark {
        name: if name.is_empty() {
            context.lg.text("placemarks-fallback-name").to_owned()
        } else {
            name
        },
        desc: (content(&element.children, "description")
            .unwrap_or_default()
            .trim())
        .to_owned(),
        lat,
        lon,
        time: place_time(&element.children),
        style: style::read_marker([shared, inline].into_iter().flatten()),
        photo: Some(photo),
    };
    let world = world::decode(&element.children).unwrap_or(context.world);
    let mut node = PlaceNode::marker(marker).on(world);
    node.visible = visible(content(&element.children, "visibility"));
    node
}

/// A `Placemark`'s place: a marker, a path, a polygon or a recorded track; one of
/// several shapes is a folder of them.
fn placemark(pm: KmlPlacemark<f64>, context: &Context) -> Result<Option<PlaceNode>, crate::Error> {
    let shapes = shape::shapes(pm.geometry.as_ref(), &pm.children);
    let shared = pm
        .style_url
        .as_deref()
        .and_then(|url| context.styles.get(url));
    let inline = pm.children.iter().find(|entry| entry.name == "Style");
    let looks = [shared, inline];
    let name = pm.name.map_or_else(
        || context.lg.text("placemarks-fallback-name").to_owned(),
        |name| name.trim().to_owned(),
    );
    let mut desc = pm.description.unwrap_or_default().trim().to_owned();
    if desc.is_empty() {
        desc = world::told(&pm.children);
    }
    let shown = (pm.children.iter())
        .find(|entry| entry.name == "visibility")
        .and_then(|entry| entry.content.as_deref());
    let world = world::decode(&pm.children).unwrap_or(context.world);
    let time = place_time(&pm.children);
    let several = shapes.len() > 1;
    let mut nodes = Vec::new();
    for (index, shape) in shapes.into_iter().enumerate() {
        let (name, desc) = if several {
            (format!("{name} {}", index + 1), String::new())
        } else {
            (name.clone(), desc.clone())
        };
        let node = match shape {
            shape::Shape::Point((lat, lon)) => {
                let (lat, lon) = globecraft_core::coordinates::validate_coordinates(lat, lon)?;
                PlaceNode::marker(Placemark {
                    name,
                    desc,
                    lat,
                    lon,
                    time,
                    style: style::read_marker(looks.into_iter().flatten()),
                    photo: None,
                })
            }
            shape::Shape::Path(path) => {
                for &(lat, lon) in path.points.iter().chain(path.holes.iter().flatten()) {
                    globecraft_core::coordinates::validate_coordinates(lat, lon)?;
                }
                PlaceNode::path(PlacePath {
                    name,
                    desc,
                    style: style::read_path(looks.into_iter().flatten()),
                    ..path
                })
            }
        };
        nodes.push(node.on(world));
    }
    // A 3D model stands alone or beside the shapes.
    for element in pm.children.iter().filter(|entry| entry.name == "Model") {
        let model = PlaceModel {
            name: name.clone(),
            desc: desc.clone(),
            ..stand::decode_model(element)?
        };
        nodes.push(PlaceNode::model(model).on(world));
    }
    let mut node = match nodes.len() {
        0 => return Ok(None),
        1 => nodes.remove(0),
        _ => PlaceNode::folder(name, desc, false, nodes),
    };
    node.visible = visible(shown);
    Ok(Some(node))
}

pub(crate) fn parse_tree(txt: &str, lg: Lang) -> Result<Places, crate::Error> {
    read_tree(txt, lg).map(|(places, _)| places)
}

fn read_tree(txt: &str, lg: Lang) -> Result<(Places, Vec<LeftOut>), crate::Error> {
    let xml = guard::prepare(txt)?;
    let document = match KmlReader::<_, f64>::from_reader(xml.as_slice()).read() {
        Ok(document) => document,
        Err(::kml::Error::NoElements) => return Ok(Default::default()),
        Err(error) => return Err(error.into()),
    };
    places_from_document(document, lg)
}

/// A KMZ archive held in memory, read as [`load_kml`] reads one from a file.
#[cfg(feature = "fuzzing")]
pub(crate) fn parse_kmz(bytes: &[u8], lg: Lang) -> Result<Places, crate::Error> {
    parse_tree(&kmz::decode_from(std::io::Cursor::new(bytes))?, lg)
}

fn places_from_document(
    document: Kml<f64>,
    lg: Lang,
) -> Result<(Places, Vec<LeftOut>), crate::Error> {
    let mut styles = style::Shared::default();
    styles.collect(&document);
    let context = Context {
        lg,
        styles,
        world: world::hinted(&document),
        left_out: Default::default(),
        failed: Default::default(),
    };
    let mut out = Vec::new();
    collect(document, &context, &mut out)?;
    let places = Places { roots: out };
    let mut read_some = false;
    places.walk(|_, node| {
        read_some |= !matches!(&node.item, PlaceItem::Folder { link: None, .. });
    });
    match context.failed.into_inner() {
        Some(error) if !read_some => Err(error),
        _ => Ok((places, context.left_out.into_inner())),
    }
}

fn is_kmz(path: &str) -> bool {
    std::path::Path::new(path)
        .extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("kmz"))
}

/// The places of a KML or KMZ file.
pub fn load_kml(path: &str, lg: Lang) -> Result<Places, crate::Error> {
    read_kml(path, lg).map(|(places, _)| places)
}

/// The places of a KML or KMZ file, and what it holds besides them.
pub fn read_kml(path: &str, lg: Lang) -> Result<(Places, Vec<LeftOut>), crate::Error> {
    // Both formats pass through the guard: kml 0.14 can panic, loop or recurse
    // without bound on unprepared XML. Missing files stay `Error::Io(NotFound)`
    // for startup pruning of missing sources.
    let kmz = is_kmz(path);
    let txt = if kmz {
        kmz::decode(path)?
    } else {
        text_of(std::fs::read(path)?)
    };
    let (mut places, left_out) = read_tree(&txt, lg)?;
    resolve_relative(&mut places.roots, path, kmz);
    Ok((places, left_out))
}

/// Pictures on the ground, icons and network links named relatively, found beside
/// `source` (a file or a web address) or, for a KMZ file, inside it.
fn resolve_relative(nodes: &mut [PlaceNode], source: &str, kmz: bool) {
    fn links(nodes: &mut [PlaceNode], resolve: &impl Fn(&mut String)) {
        for node in nodes {
            match &mut node.item {
                PlaceItem::Folder {
                    link: Some(link), ..
                } => resolve(&mut link.href),
                PlaceItem::Folder { children, .. } => links(children, resolve),
                _ => {}
            }
        }
    }
    let resolve = |href: &mut String| *href = overlay::resolve(href, source, kmz);
    each_picture(nodes, &mut |href| resolve(href));
    links(nodes, &resolve);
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
pub(crate) fn text_of(bytes: Vec<u8>) -> String {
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
