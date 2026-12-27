//! The shapes of KML placemarks: points, lines, polygons with their holes, recorded
//! tracks (`gx:Track`), and several of them in one placemark.
use ::kml::types::{Coord, Element, Geometry, LineString, LinearRing, Polygon};
use globecraft_core::placemark::PlacePath;
use globecraft_core::time::{iso_utc, parse_kml_time};

pub(super) enum Shape {
    /// (lat, lon)
    Point((f64, f64)),
    /// Its points, holes and times; name and look are the placemark's.
    Path(PlacePath),
}

/// A path's KML geometry: a `LineString`, or a polygon's outer ring closed by its
/// first point again, with its holes; both follow the ground (`tessellate`), as Google
/// Earth draws them.
pub(super) fn geometry(path: &PlacePath) -> Geometry<f64> {
    let coord = |&(lat, lon): &(f64, f64)| Coord {
        x: lon,
        y: lat,
        z: Some(0.0),
    };
    if !path.is_polygon() {
        return Geometry::LineString(LineString {
            coords: path.points.iter().map(coord).collect(),
            tessellate: true,
            ..Default::default()
        });
    }
    let ring = |points: &Vec<_>| LinearRing {
        coords: (points.iter().chain(points.first())).map(coord).collect(),
        tessellate: true,
        ..Default::default()
    };
    Geometry::Polygon(Polygon {
        outer: ring(&path.points),
        inner: path.holes.iter().map(ring).collect(),
        tessellate: true,
        ..Default::default()
    })
}

/// A path with times as a `gx:Track`.
pub(super) fn track(path: &PlacePath) -> Option<Element> {
    if path.times.is_empty() || path.times.len() != path.points.len() || path.closed {
        return None;
    }
    let text = |name: &str, content: String| Element {
        name: name.into(),
        content: Some(content),
        ..Default::default()
    };
    let whens = path.times.iter().map(|unix| text("when", iso_utc(*unix)));
    let places = (path.points.iter()).map(|(lat, lon)| text("gx:coord", format!("{lon} {lat} 0")));
    Some(Element {
        name: "gx:Track".into(),
        attrs: [("xmlns:gx".into(), super::overlay::GX_NAMESPACE.into())].into(),
        children: whens.chain(places).collect(),
        ..Default::default()
    })
}

/// Every shape of a placemark, in order.
pub(super) fn shapes(geometry: Option<&Geometry<f64>>, children: &[Element]) -> Vec<Shape> {
    let mut out = Vec::new();
    if let Some(geometry) = geometry {
        add_geometry(geometry, &mut out);
    }
    for element in children {
        match element.name.as_str() {
            "Track" => out.extend(read_track(element)),
            "MultiTrack" => out.extend(
                (element.children.iter())
                    .filter(|child| child.name == "Track")
                    .filter_map(read_track),
            ),
            _ => {}
        }
    }
    out
}

/// A line of fewer than two points, and a ring of fewer than three, is a point at its
/// first.
fn add_geometry(geometry: &Geometry<f64>, out: &mut Vec<Shape>) {
    let points = |coords: &[Coord<f64>]| -> Vec<(f64, f64)> {
        coords.iter().map(|coord| (coord.y, coord.x)).collect()
    };
    let ring = |coords: &[Coord<f64>]| {
        let mut ring = points(coords);
        if ring.len() > 1 && ring.first() == ring.last() {
            ring.pop();
        }
        ring
    };
    let (coords, outline, holes) = match geometry {
        Geometry::Point(point) => {
            out.push(Shape::Point((point.coord.y, point.coord.x)));
            return;
        }
        Geometry::MultiGeometry(collection) => {
            for geometry in &collection.geometries {
                add_geometry(geometry, out);
            }
            return;
        }
        Geometry::LineString(line) => (points(&line.coords), false, Vec::new()),
        Geometry::LinearRing(linear) => (ring(&linear.coords), true, Vec::new()),
        Geometry::Polygon(polygon) => (
            ring(&polygon.outer.coords),
            true,
            (polygon.inner.iter())
                .map(|inner| ring(&inner.coords))
                .filter(|hole| hole.len() >= 3)
                .collect(),
        ),
        _ => return,
    };
    let fewest = if outline { 3 } else { 2 };
    if coords.len() >= fewest {
        out.push(Shape::Path(PlacePath {
            points: coords,
            closed: outline,
            holes,
            ..Default::default()
        }));
    } else {
        out.extend(coords.first().copied().map(Shape::Point));
    }
}

/// A `gx:Track`: each `when` belongs to the `gx:coord` of its number. Times that are
/// missing or do not rise are left out, the line stays.
fn read_track(track: &Element) -> Option<Shape> {
    let all = |name: &'static str| {
        (track.children.iter())
            .filter(move |child| child.name == name)
            .map(|child| child.content.as_deref().unwrap_or_default().trim())
    };
    let points: Vec<(f64, f64)> = all("coord")
        .filter_map(|text| {
            let mut numbers = text.split_whitespace().map(str::parse::<f64>);
            let (lon, lat) = (numbers.next()?.ok()?, numbers.next()?.ok()?);
            Some((lat, lon))
        })
        .collect();
    let times: Vec<f64> = all("when").filter_map(parse_kml_time).collect();
    let timed = times.len() == points.len() && times.is_sorted();
    match points.len() {
        0 => None,
        1 => Some(Shape::Point(points[0])),
        _ => Some(Shape::Path(PlacePath {
            points,
            times: if timed { times } else { Vec::new() },
            ..Default::default()
        })),
    }
}
