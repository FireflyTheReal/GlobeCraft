//! How KML says places look: inline and shared styles of placemarks and paths.
use super::visible;
use ::kml::{Kml, types::Element};
use globecraft_core::placemark::{MarkerStyle, PathStyle};
use std::collections::HashMap;

/// Google Earth's own mark of a place that has no other.
const PLAIN_PIN: &str = "/mapfiles/kml/pushpin/ylw-pushpin.png";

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

fn text(name: &str, content: String) -> Element {
    Element {
        name: name.into(),
        content: Some(content),
        ..Default::default()
    }
}

fn part(name: &str, children: Vec<Element>) -> Element {
    Element {
        name: name.into(),
        children,
        ..Default::default()
    }
}

fn child<'a>(element: &'a Element, name: &str) -> Option<&'a str> {
    let child = element.children.iter().find(|child| child.name == name)?;
    child.content.as_deref().map(str::trim)
}

fn number(element: &Element, name: &str, most: f32) -> Option<f32> {
    let value: f32 = child(element, name)?.parse().ok()?;
    (value.is_finite() && value >= 0.0).then_some(value.min(most))
}

/// A placemark's inline `<Style>`, unless it looks as they all do.
pub(super) fn of_marker(style: &MarkerStyle) -> Option<Element> {
    if *style == MarkerStyle::default() {
        return None;
    }
    let mut icon = vec![text("scale", style.scale.to_string())];
    icon.extend(style.color.map(|color| text("color", kml_color(color))));
    icon.extend((style.icon.clone()).map(|href| part("Icon", vec![text("href", href)])));
    let label = vec![
        text("color", kml_color(style.label)),
        text("scale", style.label_scale.to_string()),
    ];
    let parts = vec![part("IconStyle", icon), part("LabelStyle", label)];
    Some(part("Style", parts))
}

/// A placemark's look: what each of its styles says, over the ones before.
pub(super) fn read_marker<'a>(styles: impl Iterator<Item = &'a Element>) -> MarkerStyle {
    let mut out = MarkerStyle::default();
    for part in styles.flat_map(|style| &style.children) {
        let color = child(part, "color").and_then(parse_kml_color);
        let scale = number(part, "scale", MarkerStyle::MAX_SCALE);
        match part.name.as_str() {
            "IconStyle" => {
                out.color = color.or(out.color);
                out.scale = scale.unwrap_or(out.scale);
                let icon = part.children.iter().find(|child| child.name == "Icon");
                if let Some(href) = icon.and_then(|icon| child(icon, "href")) {
                    // Google Earth's yellow pin is what a place has without a picture.
                    let plain = href.is_empty() || href.contains(PLAIN_PIN);
                    out.icon = (!plain).then(|| href.to_owned());
                }
            }
            "LabelStyle" => {
                out.label = color.unwrap_or(out.label);
                out.label_scale = scale.unwrap_or(out.label_scale);
            }
            _ => {}
        }
    }
    out
}

/// A path's look, as [`read_marker`].
pub(super) fn read_path<'a>(styles: impl Iterator<Item = &'a Element>) -> PathStyle {
    styles.fold(PathStyle::default(), |style, element| {
        read_style(element, style)
    })
}

/// A path's inline `<Style>`: its `LineStyle` and, for the fill, its `PolyStyle`.
pub(super) fn of_path(style: &PathStyle) -> Element {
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
    let mut out = base;
    for part in &style.children {
        match part.name.as_str() {
            "LineStyle" => {
                if let Some(color) = child(part, "color").and_then(parse_kml_color) {
                    out.line = color;
                }
                if let Some(width) = number(part, "width", MAX_LINE_WIDTH_POINTS) {
                    out.width_points = width;
                }
            }
            "PolyStyle" => {
                if let Some(color) = child(part, "color").and_then(parse_kml_color) {
                    out.fill = color;
                }
                if child(part, "fill").is_some_and(|fill| !visible(Some(fill))) {
                    out.fill[3] = 0;
                }
                if child(part, "outline").is_some_and(|outline| !visible(Some(outline))) {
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
pub(super) struct Shared {
    styles: HashMap<String, Element>,
    maps: HashMap<String, String>,
}

impl Shared {
    pub(super) fn collect(&mut self, kml: &Kml<f64>) {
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
    pub(super) fn get(&self, url: &str) -> Option<&Element> {
        let id = url.trim().strip_prefix('#')?;
        match self.maps.get(id) {
            Some(normal) => self.styles.get(normal.trim().strip_prefix('#')?),
            None => self.styles.get(id),
        }
    }
}

/// A typed shared `Style`, as the `Element` tree an inline one reads as.
fn shared_style_element(style: &::kml::types::Style) -> Element {
    let yes = |yes: bool| if yes { "1" } else { "0" }.to_owned();
    let mut parts = Vec::new();
    if let Some(icon) = &style.icon {
        let href = icon.icon.href.clone();
        let mut icon_parts = vec![text("scale", icon.scale.to_string())];
        // White changes no icon, and is what the reader says where the file gives no
        // colour: a dot keeps its own.
        if icon.color != "ffffffff" {
            icon_parts.push(text("color", icon.color.clone()));
        }
        icon_parts.push(part("Icon", vec![text("href", href)]));
        parts.push(part("IconStyle", icon_parts));
    }
    if let Some(label) = &style.label {
        let label_parts = vec![
            text("color", label.color.clone()),
            text("scale", label.scale.to_string()),
        ];
        parts.push(part("LabelStyle", label_parts));
    }
    if let Some(line) = &style.line {
        let line_parts = vec![
            text("color", line.color.clone()),
            text("width", line.width.to_string()),
        ];
        parts.push(part("LineStyle", line_parts));
    }
    if let Some(poly) = &style.poly {
        let poly_parts = vec![
            text("color", poly.color.clone()),
            text("fill", yes(poly.fill)),
            text("outline", yes(poly.outline)),
        ];
        parts.push(part("PolyStyle", poly_parts));
    }
    part("Style", parts)
}
