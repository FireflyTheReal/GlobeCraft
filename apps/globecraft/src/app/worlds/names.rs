//! The names of another world's places on its globe: the larger the place, the farther
//! away it is named; where spacecraft landed, always. A name clicked is told in the pane.
use super::{App, kind_words};
use crate::app::ui::theme::Tokens;
use eframe::egui::{self, Align2, Color32, Pos2, Rect, Shape, Stroke, vec2};
use globecraft_core::EARTH_RADIUS_KM;
use globecraft_core::body::Body;
use globecraft_core::camera::Basis;
use globecraft_core::layers::MapLayer;
use globecraft_core::math::{destination, ll_to_v3};
use globecraft_data::world_names::{self, Kind, Place};
use globecraft_render::overlays::{Ground, TerrainVisibility, project_unhidden};

/// Names drawn at most, and the room round each.
const MOST_NAMES: usize = 70;
const ROOM: egui::Vec2 = vec2(7.0, 4.0);
/// A place is named from this wide on the screen, and no more when it is this many times
/// as large as the view, points.
const NAMED_FROM: f32 = 30.0;
const LETTERED_FROM: f32 = 46.0;
const NAMED_TO_VIEWS: f32 = 1.6;
/// Where there are more landing sites than this, those without people are shown only from
/// this low, km over a globe of the Earth's size.
const MANY: usize = 12;
const LANDINGS_BELOW_KM: f64 = 7_000.0;
const HALO: Color32 = Color32::from_rgba_premultiplied(10, 10, 14, 205);
pub(super) const NAME: Color32 = Color32::from_rgb(244, 242, 234);
pub(super) const PLAIN: Color32 = Color32::from_rgb(190, 212, 255);
pub(super) const LANDED: Color32 = Color32::from_rgb(255, 196, 84);
/// The ring round what is picked.
const RING_POINTS: usize = 72;

/// The colour of a place's name.
pub(super) fn colour(kind: Kind) -> Color32 {
    match kind {
        Kind::Landing { .. } => LANDED,
        Kind::Sea | Kind::Plain | Kind::Lake => PLAIN,
        _ => NAME,
    }
}

/// How large a place of `across_km` is on the screen, points, seen from `basis`: `None`
/// behind the globe.
fn on_screen(basis: &Basis, rect: Rect, place: &Place, across_km: f32, scale: f64) -> Option<f32> {
    let at = ll_to_v3(place.lat, place.lon);
    let to = basis.c - at;
    if to.dot(at) <= 0.0 {
        return None;
    }
    let across = f64::from(across_km) / scale / EARTH_RADIUS_KM;
    let view = 2.0 * basis.half_tan() * to.length();
    Some((across / view * f64::from(rect.height())) as f32)
}

/// A flag on its pole, its foot at `at`.
pub(super) fn flag(painter: &egui::Painter, at: Pos2, size: f32, colour: Color32) {
    let top = at - vec2(0.0, size);
    let cloth = |out: f32| {
        vec![
            top + vec2(-out * 0.3, -out),
            top + vec2(size * 0.72 + out, size * 0.27),
            top + vec2(-out * 0.3, size * 0.54 + out),
        ]
    };
    painter.line_segment([at, top], Stroke::new(3.4, HALO));
    painter.add(Shape::convex_polygon(cloth(1.4), HALO, Stroke::NONE));
    painter.line_segment([at, top], Stroke::new(1.5, colour));
    painter.add(Shape::convex_polygon(cloth(0.0), colour, Stroke::NONE));
    painter.circle_filled(at, 2.0, colour);
}

impl App {
    /// Draws the names and what is picked.
    pub(in crate::app) fn paint_world(
        &mut self,
        painter: &egui::Painter,
        basis: &Basis,
        rect: Rect,
        world: Body,
    ) {
        self.worlds.drawn.clear();
        let places = world_names::places(world);
        let scale = world.scale();
        let source = self.ground_source();
        let heights = source.heights();
        let ground = heights.as_ref().map(|heights| heights as &dyn Ground);
        let visibility = TerrainVisibility::new(basis, ground);
        let on_screen_at = |lat: f64, lon: f64| {
            project_unhidden(basis, rect, ground, visibility.as_ref(), lat, lon)
                .map(|at| Pos2::new(at.x as f32, at.y as f32))
        };
        if world == Body::Saturn {
            // Without the Sun's light they are as bright from either side.
            let sun = (self.worlds.sunlit).then(|| self.subsolar(self.scene_unix()).0);
            painter.add(rings(basis, rect, sun));
        }
        let picked = self.worlds.picked;
        // On the Moon seen whole the landings without people would hide the seas.
        let crowded = places
            .iter()
            .filter(|place| place.kind.is_landing())
            .count()
            > MANY;
        let near = !crowded || self.cam.alt < LANDINGS_BELOW_KM;
        if let Some(place) = self.worlds.place(world) {
            ring(painter, place, scale, &on_screen_at);
        }
        if !self.settings.layer_visible(MapLayer::PlaceLabels) {
            return;
        }
        let map_scale = self.settings.map_scale;
        let mut taken: Vec<Rect> = Vec::new();
        let mut shapes = Vec::new();
        // What is picked keeps its name; landing sites come first in the table.
        let order = picked
            .into_iter()
            .chain((0..places.len()).filter(|at| Some(*at) != picked));
        for index in order {
            if taken.len() >= MOST_NAMES {
                break;
            }
            let place = &places[index];
            let Some(size) = on_screen(basis, rect, place, place.counts_km, scale) else {
                continue;
            };
            let landed = place.kind.is_landing();
            let from = if place.kind == Kind::LetteredCrater {
                LETTERED_FROM
            } else {
                NAMED_FROM
            };
            let fits = (from * map_scale..rect.height() * NAMED_TO_VIEWS).contains(&size);
            let landing_shown = landed && (near || place.kind == Kind::Landing { crewed: true });
            if !(landing_shown || fits || Some(index) == picked) {
                continue;
            }
            let Some(at) = on_screen_at(place.lat, place.lon).filter(|at| rect.contains(*at))
            else {
                continue;
            };
            let points = if landed {
                12.5
            } else {
                // Larger places in larger letters, up to a great sea's.
                11.5 + 4.5 * (size / 400.0).clamp(0.0, 1.0)
            };
            let format = egui::TextFormat {
                font_id: crate::app::fonts::map_font(painter.ctx(), points * map_scale),
                color: colour(place.kind),
                italics: matches!(place.kind, Kind::Sea | Kind::Plain | Kind::Lake),
                ..Default::default()
            };
            let galley = painter.layout_job(egui::text::LayoutJob::single_section(
                place.name.to_owned(),
                format,
            ));
            let anchor = if landed {
                // Right of its flag.
                let left = at + vec2(12.0, -8.0) * map_scale;
                Align2::LEFT_CENTER.anchor_size(left, galley.size())
            } else {
                Rect::from_center_size(at, galley.size())
            };
            let room = if landed {
                anchor.union(Rect::from_center_size(at, vec2(6.0, 4.0)))
            } else {
                anchor
            }
            .expand2(ROOM * map_scale);
            if !rect.contains_rect(anchor) || taken.iter().any(|other| other.intersects(room)) {
                continue;
            }
            taken.push(room);
            self.worlds.drawn.push((room, index));
            if landed {
                flag(painter, at, 15.0 * map_scale, LANDED);
            }
            crate::app::antarctica::outlined(&mut shapes, painter, anchor.min, galley, HALO);
        }
        painter.extend(shapes);
        // The place under the pointer says what it is.
        let pointer = painter.ctx().input(|input| input.pointer.hover_pos());
        let hovered = pointer.and_then(|at| self.place_drawn_at(at));
        if let Some(index) = hovered {
            painter
                .ctx()
                .set_cursor_icon(egui::CursorIcon::PointingHand);
            let place = &places[index];
            if let Some((room, _)) = self.worlds.drawn.iter().find(|(_, at)| *at == index) {
                let words = kind_words(self.lang, place.kind);
                let tokens = Tokens::dark();
                let font = crate::app::fonts::map_font(painter.ctx(), 11.0 * map_scale);
                let galley = painter.layout_no_wrap(words, font, tokens.text);
                let at = Align2::CENTER_TOP.anchor_size(room.center_bottom(), galley.size());
                painter.rect_filled(at.expand2(vec2(6.0, 3.0)), 5.0, tokens.canvas);
                painter.galley(at.min, galley, tokens.text);
            }
        }
    }

    /// The place whose name is at a point of the screen.
    fn place_drawn_at(&self, at: Pos2) -> Option<usize> {
        let drawn = self.worlds.drawn.iter();
        drawn
            .clone()
            .find(|(room, _)| room.contains(at))
            .map(|(_, index)| *index)
    }

    /// A click on the globe of another world.
    pub(in crate::app) fn click_world(&mut self, world: Body, at: Pos2) {
        let name = self
            .place_drawn_at(at)
            .map(|index| world_names::places(world)[index].name);
        let params = name.map_or_else(
            || serde_json::json!({}),
            |name| serde_json::json!({ "name": name }),
        );
        self.run_reporting("world.select", params);
    }
}

/// Saturn's rings round its globe, without what the globe hides. The Sun lights them all,
/// from `sun_lat` degrees over their plane.
fn rings(basis: &Basis, rect: Rect, sun_lat: Option<f64>) -> egui::Mesh {
    const TURN_STEPS: usize = 240;
    const RING_STEPS: usize = 5;
    /// The rings' light on the map's scale, as sunlit ice.
    const ICE: [f64; 3] = [232.0, 214.0, 184.0];
    let mut mesh = egui::Mesh::default();
    // Seen from the side the Sun does not light they are dimmer.
    let lit = if sun_lat.is_none_or(|sun| basis.c.z * sun >= 0.0) {
        1.0
    } else {
        0.35
    };
    let planet = Body::Saturn.radius_km();
    let point = |turn: usize, radius: f64| {
        let angle = turn as f64 * std::f64::consts::TAU / TURN_STEPS as f64;
        glam::DVec3::new(angle.cos(), angle.sin(), 0.0) * radius / planet
    };
    for (inner, outer, stops, light) in globecraft_core::planets::RINGS {
        let [red, green, blue] = ICE.map(|channel| (channel * light * lit) as u8);
        let colour = Color32::from_rgba_unmultiplied(red, green, blue, (stops * 255.0) as u8);
        for step in 0..RING_STEPS {
            let radius = |step: usize| inner + (outer - inner) * step as f64 / RING_STEPS as f64;
            for turn in 0..TURN_STEPS {
                let corners = [
                    point(turn, radius(step)),
                    point(turn + 1, radius(step)),
                    point(turn + 1, radius(step + 1)),
                    point(turn, radius(step + 1)),
                ];
                let on_screen = corners.map(|corner| basis.project_above(corner, rect));
                let [Some(a), Some(b), Some(c), Some(d)] = on_screen else {
                    continue;
                };
                let first = mesh.vertices.len() as u32;
                for corner in [a, b, c, d] {
                    mesh.colored_vertex(corner, colour);
                }
                mesh.add_triangle(first, first + 1, first + 2);
                mesh.add_triangle(first, first + 2, first + 3);
            }
        }
    }
    mesh
}

/// The ring round a place, on the ground.
fn ring(
    painter: &egui::Painter,
    place: &Place,
    scale: f64,
    on_screen_at: &dyn Fn(f64, f64) -> Option<Pos2>,
) {
    let radius_km = f64::from(place.across_km) / 2.0 / scale;
    if radius_km <= 0.0 {
        return;
    }
    let point = |index: usize| {
        let bearing = index as f64 * 360.0 / RING_POINTS as f64;
        let (lat, lon) = destination(place.lat, place.lon, bearing, radius_km);
        on_screen_at(lat, lon)
    };
    let points: Vec<Option<Pos2>> = (0..=RING_POINTS).map(point).collect();
    for run in points.split(Option::is_none) {
        let line: Vec<Pos2> = run.iter().copied().flatten().collect();
        if line.len() > 1 {
            painter.add(Shape::line(line.clone(), Stroke::new(3.6, HALO)));
            painter.add(Shape::line(line, Stroke::new(1.6, LANDED)));
        }
    }
}
