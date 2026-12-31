//! Paths and polygons kept as places (E4): made from the ruler's lines and shapes,
//! their points edited with the ruler's point editor (the place follows each change),
//! styled, flown to and drawn on the globe.
use super::App;
use eframe::egui::{self, Color32, Mesh, Painter, Rect, Stroke};
use globecraft_core::camera::Basis;
use globecraft_core::commands::params::PlaceStyle;
use globecraft_core::placemark::{GroundOverlay, MarkerStyle, PlaceItem, PlaceNode, PlacePath};
use globecraft_render::overlays::Ground;
use serde_json::{Value, json};

/// A path's line is never drawn wider than this (points), whatever a file or a
/// command asks.
pub(super) const MAX_LINE_WIDTH_POINTS: f32 = 32.0;
/// A path is flown to from this many times its larger side above it.
const PATH_VIEW_ALTITUDE_PER_KM: f64 = 1.2;
/// ... and never closer than a placemark is shown from.
const MIN_PATH_VIEW_ALTITUDE_KM: f64 = 3.0;

/// The fewest points a path (two) and a polygon (three) are made of.
fn min_points(polygon: bool) -> usize {
    if polygon { 3 } else { 2 }
}

/// A colour written `#rrggbb` or `#rrggbbaa` (the `#` optional), as sRGB RGBA.
pub(super) fn parse_hex_rgba(text: &str) -> Result<[u8; 4], String> {
    let hex = text.trim().trim_start_matches('#');
    let byte = |at: usize| {
        hex.get(at..at + 2)
            .and_then(|pair| u8::from_str_radix(pair, 16).ok())
    };
    let parsed = match hex.len() {
        6 => byte(0)
            .zip(byte(2))
            .zip(byte(4))
            .map(|((r, g), b)| [r, g, b, 255]),
        8 => byte(0)
            .zip(byte(2))
            .zip(byte(4))
            .zip(byte(6))
            .map(|(((r, g), b), a)| [r, g, b, a]),
        _ => None,
    };
    parsed.ok_or_else(|| format!("colours are #rrggbb or #rrggbbaa, not '{text}'"))
}

/// A colour as `#rrggbbaa`.
pub(super) fn hex_rgba([r, g, b, a]: [u8; 4]) -> String {
    format!("#{r:02x}{g:02x}{b:02x}{a:02x}")
}

/// The altitude (km) a path is shown from: its larger side in view.
pub(super) fn path_view(path: &PlacePath) -> Option<(f64, f64, f64)> {
    let ((lat, lon), km) = path.extent()?;
    Some((
        lat,
        lon,
        (km * PATH_VIEW_ALTITUDE_PER_KM).max(MIN_PATH_VIEW_ALTITUDE_KM),
    ))
}

/// Where Fly To takes the camera for a picture on the ground: above it, as for the
/// polygon of its corners.
pub(super) fn overlay_view(overlay: &GroundOverlay) -> Option<(f64, f64, f64)> {
    path_view(&PlacePath {
        points: overlay.corners.to_vec(),
        closed: true,
        ..Default::default()
    })
}

impl App {
    /// `places.addPath` / `places.addPolygon`: each of the ruler's lines (two points
    /// or more; shapes three or more) becomes a path place in the selected folder, and
    /// the ruler is cleared. While a place's points are being edited, it is that place
    /// that takes the ruler's first line, made a path or a polygon.
    pub(super) fn add_ruler_paths(
        &mut self,
        name: Option<String>,
        polygon: bool,
    ) -> Result<Value, String> {
        let drawn: Vec<Vec<(f64, f64)>> = self
            .measure
            .paths
            .paths()
            .filter(|points| points.len() >= min_points(polygon))
            .map(<[_]>::to_vec)
            .collect();
        if drawn.is_empty() {
            return Err(if polygon {
                "draw a shape with the ruler first (three points or more)"
            } else {
                "draw a line with the ruler first (two points or more)"
            }
            .into());
        }
        if let Some(id) = self.places.editing.take()
            && let Some(PlaceNode {
                item: PlaceItem::Path(path),
                ..
            }) = self.places.items.find_mut(id)
        {
            path.points = drawn[0].clone();
            path.times.clear();
            path.closed = polygon;
            if let Some(name) = name.filter(|name| !name.is_empty()) {
                path.name = name;
            }
            let name = path.name.clone();
            self.clear_ruler();
            self.places.selection = Some(id);
            return Ok(json!({"updated": name}));
        }
        let parent = self.places.selection.filter(|id| {
            self.places
                .items
                .find_mut(*id)
                .is_some_and(|node| matches!(node.item, PlaceItem::Folder { link: None, .. }))
        });
        let existing = self
            .places
            .items
            .paths(false)
            .filter(|(_, path)| path.closed == polygon)
            .count();
        let several = drawn.len() > 1;
        let mut names = Vec::new();
        for (index, points) in drawn.into_iter().enumerate() {
            let name = match name.as_deref().filter(|name| !name.is_empty()) {
                Some(name) if several => format!("{name} {}", index + 1),
                Some(name) => name.to_owned(),
                None => self.lang.format(
                    if polygon {
                        "places-polygon-generated-name"
                    } else {
                        "places-path-generated-name"
                    },
                    &[("number", (existing + index + 1).to_string().into())],
                ),
            };
            let node = PlaceNode::path(PlacePath {
                name: name.clone(),
                desc: String::new(),
                points,
                closed: polygon,
                ..Default::default()
            })
            .on(self.explorer.active);
            self.places.selection = Some(node.id());
            self.places.items.insert(parent, node);
            names.push(name);
        }
        self.clear_ruler();
        self.reveal_places();
        Ok(json!({"added": names}))
    }

    /// The ruler emptied (an Undo brings its points back), its drag let go.
    fn clear_ruler(&mut self) {
        self.measure.paths.clear();
        self.measure.drag = None;
    }

    /// The selected place, when it is a path or polygon.
    pub(super) fn selected_path(&self) -> Option<&PlacePath> {
        match &self.places.items.find(self.places.selection?)?.item {
            PlaceItem::Path(path) => Some(path),
            _ => None,
        }
    }

    /// The first place named `name`, or the selected one, when it is one `wanted`.
    pub(super) fn named_or_selected(
        &self,
        name: Option<&str>,
        wanted: impl Fn(&PlaceItem) -> bool,
    ) -> Option<u64> {
        let node = match name.filter(|name| !name.is_empty()) {
            Some(name) => self.places.items.find_by_name(name),
            None => (self.places.selection).and_then(|id| self.places.items.find(id)),
        };
        node.filter(|node| wanted(&node.item)).map(PlaceNode::id)
    }

    /// The path place, or picture on the ground (E5), named `name`, or the selected one.
    pub(super) fn path_id(&self, name: Option<&str>) -> Result<u64, String> {
        let is_path =
            |node: &PlaceNode| matches!(node.item, PlaceItem::Path(_) | PlaceItem::Overlay(_));
        match name.filter(|name| !name.is_empty()) {
            Some(name) => self
                .places
                .items
                .find_by_name(name)
                .filter(|node| is_path(node))
                .map(PlaceNode::id)
                .ok_or_else(|| format!("no path, polygon or picture on the ground named '{name}'")),
            None => self
                .places
                .selection
                .filter(|id| self.places.items.find(*id).is_some_and(is_path))
                .ok_or_else(|| {
                    "select a path, polygon or picture on the ground in Places first".into()
                }),
        }
    }

    /// `places.editPoints`: puts the path's points into the ruler and opens its point
    /// editor; each change to the ruler's first line moves the place with it. Run again
    /// for the place being edited, it ends the editing (the ruler is cleared and put
    /// away, so a click on the globe no longer adds points).
    pub(super) fn edit_path_points(&mut self, name: Option<&str>) -> Result<Value, String> {
        if name.is_none_or(str::is_empty) && self.places.editing.is_some() {
            self.places.editing = None;
            self.clear_ruler();
            self.measure.on = false;
            return Ok(json!({"editing": false}));
        }
        let id = self.path_id(name)?;
        // A picture on the ground's corners are a closed shape of four points.
        let (label, points, closed) = match self.places.items.find(id).map(|node| &node.item) {
            Some(PlaceItem::Path(path)) => (path.name.clone(), path.points.clone(), path.closed),
            Some(PlaceItem::Overlay(overlay)) => {
                (overlay.name.clone(), overlay.corners.to_vec(), true)
            }
            _ => return Err("select a path or polygon in Places first".into()),
        };
        self.clear_ruler();
        for &point in &points {
            self.measure.paths.add_point(point, false);
        }
        self.measure.paths.set_closed(closed);
        self.measure.on = true;
        self.places.editing = Some(id);
        self.places.selection = Some(id);
        self.run("ruler.editPoints", Value::Null)?;
        Ok(json!({"editing": label, "points": points.len()}))
    }

    /// Each frame while a place's points are being edited: the place takes the ruler's
    /// first line (two points or more) and its open or closed form. The editing ends
    /// when the place is gone or the ruler is cleared.
    pub(super) fn follow_edited_path(&mut self) {
        let Some(id) = self.places.editing else {
            return;
        };
        let closed = self.measure.paths.closed();
        let first = self.measure.paths.paths().next().map(<[_]>::to_vec);
        match (first, self.places.items.find_mut(id)) {
            (
                Some(points),
                Some(PlaceNode {
                    item: PlaceItem::Path(path),
                    ..
                }),
            ) => {
                if points.len() >= 2 && (path.points != points || path.closed != closed) {
                    if path.points.len() != points.len() || closed {
                        path.times.clear();
                    }
                    path.points = points;
                    path.closed = closed;
                }
            }
            // A picture on the ground keeps four corners: a fifth point or one fewer
            // leaves it where it was.
            (
                Some(points),
                Some(PlaceNode {
                    item: PlaceItem::Overlay(overlay),
                    ..
                }),
            ) => {
                if let Ok(corners) = <[(f64, f64); 4]>::try_from(points) {
                    overlay.corners = corners;
                }
            }
            _ => self.places.editing = None,
        }
    }

    /// The place `places.style` is about: anything but a folder and a tour.
    fn styled_id(&self, name: Option<&str>) -> Result<u64, String> {
        let marker = self.named_or_selected(name, |item| matches!(item, PlaceItem::Marker(_)));
        marker.map_or_else(|| self.path_id(name), Ok)
    }

    /// `places.style`: a placemark's icon, colours and sizes, a path's line colour and
    /// width, a polygon's fill and a picture on the ground's opacity.
    pub(super) fn style_path(&mut self, p: PlaceStyle) -> Result<Value, String> {
        let id = self.styled_id(p.name.as_deref())?;
        let [color, label] = [&p.color, &p.label].map(|c| c.as_deref().map(parse_hex_rgba));
        let (color, label) = (color.transpose()?, label.transpose()?);
        let line = p.line.as_deref().map(parse_hex_rgba).transpose()?;
        let fill = p.fill.as_deref().map(parse_hex_rgba).transpose()?;
        let path = match self.places.items.find_mut(id).map(|node| &mut node.item) {
            Some(PlaceItem::Path(path)) => path,
            Some(PlaceItem::Overlay(overlay)) => {
                if let Some(opacity) = p.opacity {
                    overlay.opacity = (opacity as f32).clamp(0.0, 1.0);
                }
                return Ok(json!({"name": overlay.name, "opacity": overlay.opacity}));
            }
            Some(PlaceItem::Marker(pm)) => {
                let style = &mut pm.style;
                style.color = color.or(style.color);
                style.label = label.unwrap_or(style.label);
                let size = |size: f64| (size as f32).clamp(0.0, MarkerStyle::MAX_SCALE);
                style.scale = p.scale.map_or(style.scale, size);
                style.label_scale = p.label_scale.map_or(style.label_scale, size);
                if let Some(icon) = p.icon {
                    style.icon = Some(icon.trim().to_owned()).filter(|icon| !icon.is_empty());
                }
                return Ok(json!({
                    "name": pm.name,
                    "color": style.color.map(hex_rgba),
                    "scale": style.scale,
                    "icon": style.icon,
                    "label": hex_rgba(style.label),
                    "label_scale": style.label_scale,
                }));
            }
            _ => return Err("select a place in Places first".into()),
        };
        let style = &mut path.style;
        if let Some(line) = line {
            style.line = line;
        }
        if let Some(fill) = fill {
            style.fill = fill;
        }
        if let Some(width) = p.width {
            style.width_points = (width as f32).clamp(0.0, MAX_LINE_WIDTH_POINTS);
        }
        Ok(json!({
            "name": path.name,
            "line": hex_rgba(style.line),
            "width": style.width_points,
            "fill": hex_rgba(style.fill),
        }))
    }

    /// The shown paths and polygons on the globe, on the relief when it is drawn: a
    /// polygon's fill, then each line along great circles. The place whose points are
    /// being edited is left to the ruler, which draws it meanwhile.
    pub(super) fn draw_place_paths(
        &self,
        painter: &Painter,
        basis: &Basis,
        rect: Rect,
        ground: Option<&dyn Ground>,
    ) {
        let on_screen = |(lat, lon): (f64, f64)| {
            basis.project(
                globecraft_render::overlays::ground_position(basis, ground, lat, lon),
                rect,
            )
        };
        let shown = self.scene_unix();
        for (id, path) in self.places.items.paths_on(self.explorer.active) {
            if self.places.editing == Some(id) {
                continue;
            }
            let [r, g, b, a] = path.style.fill;
            if path.is_polygon() && a > 0 {
                let fill = Color32::from_rgba_unmultiplied(r, g, b, a);
                let screen: Vec<_> = (path.points.iter().chain(path.holes.iter().flatten()))
                    .map(|&p| on_screen(p))
                    .collect();
                let mut mesh = Mesh::default();
                for triangle in globecraft_data::kml::fill_triangles(&path.points, &path.holes) {
                    let corners = triangle.map(|index| screen[index]);
                    if let [Some(a), Some(b), Some(c)] = corners {
                        let base = mesh.vertices.len() as u32;
                        for corner in [a, b, c] {
                            mesh.colored_vertex(corner, fill);
                        }
                        mesh.add_triangle(base, base + 1, base + 2);
                    }
                }
                if !mesh.is_empty() {
                    painter.add(egui::Shape::mesh(mesh));
                }
            }
            let [r, g, b, a] = path.style.line;
            if a == 0 || path.style.width_points <= 0.0 {
                continue;
            }
            let stroke = Stroke::new(
                path.style.width_points,
                Color32::from_rgba_unmultiplied(r, g, b, a),
            );
            let mut legs = path.legs();
            legs.extend(path.hole_legs());
            for leg in globecraft_render::overlays::ruler::project_legs(basis, rect, &legs, ground)
            {
                for segment in leg.segments {
                    painter.line_segment(segment, stroke);
                }
            }
            // A recorded track's place at the time shown.
            if let Some(at) = path.place_at(shown).and_then(on_screen) {
                let style = MarkerStyle {
                    color: Some([r, g, b, 255]),
                    ..Default::default()
                };
                (self.places.icons).paint(painter, at, &path.name, &style, self.settings.map_scale);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_are_read_with_or_without_alpha_and_written_with_it() {
        assert_eq!(parse_hex_rgba("#ff8000"), Ok([255, 128, 0, 255]));
        assert_eq!(parse_hex_rgba(" 00ff0080 "), Ok([0, 255, 0, 128]));
        assert!(parse_hex_rgba("#ff80").is_err());
        assert!(parse_hex_rgba("#gg8000").is_err());
        assert!(parse_hex_rgba("#ff800é").is_err());
        assert_eq!(hex_rgba([255, 128, 0, 64]), "#ff800040");
    }

    #[test]
    fn a_path_is_shown_from_above_its_larger_side() {
        let path = |points: Vec<(f64, f64)>| PlacePath {
            points,
            ..Default::default()
        };
        let (lat, lon, km) = path_view(&path(vec![(0.0, 0.0), (0.0, 1.0)])).unwrap();
        assert_eq!((lat, lon), (0.0, 0.5));
        assert!((km - globecraft_core::KM_PER_DEGREE * PATH_VIEW_ALTITUDE_PER_KM).abs() < 1e-6);
        // A short one from no closer than a placemark.
        let (_, _, km) = path_view(&path(vec![(0.0, 0.0), (0.0, 0.0001)])).unwrap();
        assert_eq!(km, MIN_PATH_VIEW_ALTITUDE_KM);
        assert!(path_view(&path(Vec::new())).is_none());
    }
}
