//! What is written over the photo in the large view: the names of streets, shops and
//! sights, the place one came to look at, and what one measures.
use super::large::View;
use crate::app::ui::theme::Tokens;
use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, Shape, Stroke, Vec2, vec2};
use globecraft_core::held::Held;
use globecraft_core::language::Lang;
use globecraft_core::units::DistanceUnits;
use globecraft_data::buildings::BuildingTile;
use globecraft_data::poi::PoiSnapshot;
use globecraft_data::street_photos::Photo;
use globecraft_data::street_photos::coverage::{Coverage, Network};
use globecraft_render::panorama::Look;
use globecraft_render::panorama::around::Around;
use globecraft_render::panorama::measure::{Measured, Ruler, Toward};
use globecraft_render::panorama::names::{self, Nearby, StreetName};
use std::sync::Arc;

/// Street names are laid out this large (points) and carried onto the ground.
const STREET_FONT_POINTS: f32 = 40.0;
const PLACE_FONT_POINTS: f32 = 13.0;
const SIGHT_FONT_POINTS: f32 = 15.0;
/// A place's name stands on a stem this long.
const STEM_POINTS: f32 = 12.0;
/// A label keeps this far from the photo's edge.
const LABEL_EDGE_POINTS: f32 = 4.0;
const LABEL_FILL: Color32 = Color32::from_rgba_premultiplied(16, 22, 28, 205);
/// The place one looks at is marked so high over the street (metres).
const TARGET_OVER_M: f64 = 5.0;
const MEASURE_COLOUR: Color32 = Color32::from_rgb(255, 205, 60);

/// A place one came to look at.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Target {
    pub(super) place: (f64, f64),
    pub(super) name: Option<String>,
}

/// Measuring in the photo: the points clicked, as directions in it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Measuring {
    from: Option<Toward>,
    to: Option<Toward>,
    /// The last click hit nothing known.
    missed: bool,
}

/// What the surroundings were gathered for.
#[derive(PartialEq)]
struct For {
    photo: Arc<str>,
    houses: usize,
    network: Option<Held<Network>>,
    places: Option<Held<PoiSnapshot>>,
}

/// What stands around the photo, gathered again when the photo or the map's data change.
#[derive(Default)]
pub(super) struct Surroundings {
    made: Option<For>,
    pub(super) around: Option<Around>,
    nearby: Nearby,
}

impl Surroundings {
    pub(super) fn gather(
        &mut self,
        photo: &Photo,
        facing_deg: Option<f64>,
        houses: &[Arc<BuildingTile>],
        coverage: &Coverage,
        places: Option<&Arc<PoiSnapshot>>,
    ) {
        let wanted = For {
            photo: photo.id.clone(),
            houses: houses.len(),
            network: coverage.network().as_ref().map(Held::of),
            places: places.map(Held::of),
        };
        if self.made.as_ref() == Some(&wanted) {
            return;
        }
        let at = (photo.lat, photo.lon);
        self.around = Some(Around::new(houses, at, facing_deg.unwrap_or_default()));
        let tiles = places.map_or(&[][..], |places| &places.tiles);
        self.nearby = Nearby::new(at, coverage.roads(), tiles);
        self.made = Some(wanted);
    }
}

/// What the writing needs of the app.
#[derive(Clone, Copy)]
pub(super) struct Writing<'a> {
    pub(super) lang: Lang,
    pub(super) names: bool,
    pub(super) units: DistanceUnits,
    pub(super) target: Option<&'a Target>,
}

/// A length in the user's units, to the decimetre where that says something.
fn length(metres: f64, units: DistanceUnits) -> String {
    let fine = units == DistanceUnits::Metric && metres < 20.0;
    units.length(metres, usize::from(fine))
}

/// `name` on the ground: its letters laid out flat and carried over one by one.
fn paint_street(ui: &egui::Ui, painter: &egui::Painter, name: &StreetName) {
    let font = FontId::proportional(STREET_FONT_POINTS);
    let (galley, atlas) = ui.fonts_mut(|fonts| {
        (
            fonts.layout_no_wrap(name.name.clone(), font, Color32::WHITE),
            fonts.font_image_size(),
        )
    });
    let texel = vec2(1.0 / atlas[0] as f32, 1.0 / atlas[1] as f32);
    let metres = name.letter_m / STREET_FONT_POINTS;
    let middle = galley.rect.center();
    let lay = |aside: Vec2, colour: Color32| {
        let mut mesh = egui::Mesh::default();
        for row in &galley.rows {
            let from = &row.row.visuals.mesh;
            let first = mesh.vertices.len() as u32;
            mesh.indices
                .extend(from.indices.iter().map(|index| first + index));
            mesh.vertices.extend(from.vertices.iter().map(|vertex| {
                let at = row.pos + vertex.pos.to_vec2() - middle;
                egui::epaint::Vertex {
                    pos: name.carried(at * metres + aside),
                    uv: (vertex.uv.to_vec2() * texel).to_pos2(),
                    color: colour,
                }
            }));
        }
        painter.add(Shape::mesh(mesh));
    };
    // A dark edge, so that it reads on snow and on a bright street.
    let edge = name.letter_m * 0.05;
    for aside in [
        vec2(edge, 0.0),
        vec2(-edge, 0.0),
        vec2(0.0, edge),
        vec2(0.0, -edge),
    ] {
        lay(aside, Color32::from_black_alpha(90));
    }
    lay(Vec2::ZERO, Color32::from_white_alpha(240));
}

/// A label standing on the point `at`.
fn paint_label(painter: &egui::Painter, at: Pos2, text: &str, size: f32, colour: Color32) {
    let galley = painter.layout_no_wrap(text.to_owned(), FontId::proportional(size), colour);
    let pad = vec2(7.0, 3.0);
    let foot = at - vec2(0.0, STEM_POINTS);
    let place = Align2::CENTER_BOTTOM.anchor_size(foot, galley.size() + 2.0 * pad);
    // Whole at the photo's edge too.
    let whole = painter.clip_rect().shrink(LABEL_EDGE_POINTS);
    let aside = (whole.min - place.min).max(Vec2::ZERO) + (whole.max - place.max).min(Vec2::ZERO);
    let place = place.translate(aside);
    painter.line_segment([at, foot], Stroke::new(1.5, colour));
    painter.circle_filled(at, 2.5, colour);
    painter.rect_filled(place, 5.0, LABEL_FILL);
    painter.galley(place.min + pad, galley, colour);
}

impl View {
    /// The names over the photo drawn with `look` in `rect`, of which `seen` shows.
    pub(super) fn paint_names(
        &self,
        ui: &egui::Ui,
        (look, rect, seen): (Look, Rect, Rect),
        photo: &Photo,
        facing_deg: f64,
        writing: Writing<'_>,
    ) {
        let Some(around) = &self.surroundings.around else {
            return;
        };
        let view = names::View {
            at: (photo.lat, photo.lon),
            facing_deg,
            look,
            rect,
            seen,
            around,
        };
        let painter = ui.painter_at(seen);
        if writing.names {
            for street in self.surroundings.nearby.streets(&view) {
                paint_street(ui, &painter, &street);
            }
            // The farther ones first: a near one's label lies over them.
            let mut places = self.surroundings.nearby.places(&view, 1.0);
            places.sort_by(|a, b| b.metres.total_cmp(&a.metres));
            for place in &places {
                let size = if place.sight {
                    SIGHT_FONT_POINTS
                } else {
                    PLACE_FONT_POINTS
                };
                paint_label(&painter, place.at, &place.name, size, Color32::WHITE);
            }
        }
        if let Some(target) = writing.target
            && let Some(at) = names::spot(&view, target.place, TARGET_OVER_M)
        {
            let accent = Tokens::get(ui.ctx()).accent;
            let name = target.name.as_deref().unwrap_or("⬇");
            paint_label(&painter, at, name, SIGHT_FONT_POINTS, accent);
        }
    }

    /// Measuring: takes the clicks on the photo, and draws the points and what lies
    /// between them.
    pub(super) fn measure(
        &mut self,
        ui: &egui::Ui,
        response: &egui::Response,
        (look, rect, seen): (Look, Rect, Rect),
        facing_deg: f64,
        writing: Writing<'_>,
    ) {
        let (Some(measuring), Some(around)) = (&mut self.measuring, &self.surroundings.around)
        else {
            return;
        };
        let ruler = Ruler { around, facing_deg };
        let painter = ui.painter_at(seen);
        let pointer = response.hover_pos().filter(|at| seen.contains(*at));
        let toward = |at: Pos2| look.toward(rect, at);
        if pointer.is_some() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
        }
        if response.clicked()
            && let Some(at) = pointer.map(toward)
        {
            measuring.click(&ruler, at);
        }
        let on_screen = |(yaw, pitch): Toward| look.spot(rect, yaw, pitch);
        let end = measuring.to.or_else(|| pointer.map(toward));
        if let Some(from) = measuring.from
            && let Some(start) = on_screen(from)
        {
            let measured = end.and_then(|to| ruler.between(from, to));
            if let Some((stop, measured)) = end.and_then(on_screen).zip(measured) {
                let line = [start, stop];
                painter.line_segment(line, Stroke::new(5.0, Color32::from_black_alpha(120)));
                painter.line_segment(line, Stroke::new(2.5, MEASURE_COLOUR));
                painter.circle(stop, 4.5, MEASURE_COLOUR, Stroke::new(1.5, Color32::BLACK));
                let text = told(writing.lang, measured, writing.units);
                let middle = start.lerp(stop, 0.5);
                paint_label(&painter, middle, &text, SIGHT_FONT_POINTS, MEASURE_COLOUR);
            }
            painter.circle(start, 4.5, MEASURE_COLOUR, Stroke::new(1.5, Color32::BLACK));
        }
        let hint = match (measuring.missed, measuring.from, measuring.to) {
            (true, ..) => "photo-measure-unknown",
            (_, None, _) => "photo-measure-first",
            (_, Some(_), None) => "photo-measure-second",
            _ => return,
        };
        let at = seen.center_top() + vec2(0.0, 14.0);
        let text = writing.lang.text(hint).to_owned();
        let galley = painter.layout_no_wrap(text, FontId::proportional(14.0), Color32::WHITE);
        let pad = vec2(10.0, 5.0);
        let place = Align2::CENTER_TOP.anchor_size(at, galley.size() + 2.0 * pad);
        painter.rect_filled(place, 6.0, LABEL_FILL);
        painter.galley(place.min + pad, galley, Color32::WHITE);
    }
}

impl Measuring {
    fn click(&mut self, ruler: &Ruler<'_>, at: Toward) {
        match (self.from, self.to) {
            (Some(from), None) => {
                self.missed = ruler.between(from, at).is_none();
                if !self.missed {
                    self.to = Some(at);
                }
            }
            // The first point, or a new measurement.
            _ => {
                self.missed = !ruler.known(at);
                (self.from, self.to) = ((!self.missed).then_some(at), None);
            }
        }
    }
}

/// `measured` in words.
fn told(lang: Lang, measured: Measured, units: DistanceUnits) -> String {
    let id = if measured.upright {
        "photo-measure-height"
    } else {
        "photo-measure-length"
    };
    lang.format(
        id,
        &[
            ("metres", length(measured.metres, units).into()),
            ("within", length(measured.within_m, units).into()),
        ],
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_second_click_ends_a_measurement_and_a_third_begins_another() {
        let around = Around::new(&[], (48.0, 11.0), 0.0);
        let ruler = Ruler {
            around: &around,
            facing_deg: 0.0,
        };
        let mut measuring = Measuring::default();
        measuring.click(&ruler, (0.0, 40.0));
        assert!(measuring.missed && measuring.from.is_none());
        measuring.click(&ruler, (0.0, -30.0));
        assert_eq!(measuring.from, Some((0.0, -30.0)));
        measuring.click(&ruler, (40.0, -30.0));
        assert_eq!(measuring.to, Some((40.0, -30.0)));
        measuring.click(&ruler, (10.0, -20.0));
        assert_eq!((measuring.from, measuring.to), (Some((10.0, -20.0)), None));
    }

    #[test]
    fn lengths_are_written_in_the_users_units() {
        assert_eq!(length(3.27, DistanceUnits::Metric), "3.3 m");
        assert_eq!(length(41.7, DistanceUnits::Metric), "42 m");
        assert_eq!(length(3.048, DistanceUnits::Imperial), "10 ft");
    }
}
