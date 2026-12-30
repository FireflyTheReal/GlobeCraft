//! The picked photo large over the globe: a 360° one to look around in and to walk on
//! from (arrows on the ground, or a click on the street), a flat one to zoom into. The
//! 2,048-pixel picture shows at once, its sharper pieces as they arrive.
use super::{Shown, colour, step_buttons};
use crate::app::App;
use crate::app::ui::surface::{Surface, Width};
use eframe::egui::{self, Color32, Pos2, Rect, Sense, Shape, Stroke, Vec2, vec2};
use globecraft_core::held::Held;
use globecraft_data::street_photos::dates::{Dates, day};
use globecraft_data::street_photos::walk::{self, Way};
use globecraft_data::street_photos::{self, Grid, Photo, PhotoSnapshot, Piece, SharpPhoto};
use globecraft_render::panorama::{self, Look};
use serde_json::json;
use std::collections::{BTreeMap, BTreeSet};

/// The view's size at first and at least when it does not fill the globe's area, the
/// line under the picture, and how far a scroll zooms (per point scrolled) and how far
/// in a flat photo zooms.
const HEIGHT_POINTS: f32 = 560.0;
const MIN_SIZE: Vec2 = vec2(420.0, 320.0);
const FOOTER_POINTS: f32 = 30.0;
const ZOOM_PER_POINT: f64 = 0.003;
const MAX_FLAT_ZOOM: f32 = 8.0;

/// Sharper pieces are asked for once a photo has shown this long, so walking on fast
/// does not fetch them; a photo that comes whole later, unless one zooms in (seconds,
/// degrees).
const PIECES_AFTER_S: f64 = 0.25;
const WHOLE_AFTER_S: f64 = 1.5;
const WHOLE_BELOW_DEG: f64 = 60.0;
/// They are asked for when a screen pixel is smaller than this share of the picture's.
const SOFT: f64 = 0.9;
/// Pieces held on the GPU: about twice what a wide view shows.
const MAX_HELD_PIECES: usize = 48;
/// The photo walked to likely next is fetched ahead after this long (seconds), when it
/// lies within this angle of where one looks (degrees).
const AHEAD_AFTER_S: f64 = 0.4;
const AHEAD_WITHIN_DEG: f64 = 50.0;

/// The photo walked from fades out over this time, drawn this much nearer at the end.
const FADE_S: f64 = 0.35;
const FADE_ZOOM: f64 = 0.35;
const SAME_SPOT_M: f64 = 2.5;

/// A camera's height over the street, on a car or in a hand (metres).
const CAMERA_HEIGHT_M: f64 = 2.2;
/// Arrows lie on the ground this far away (metres), and are drawn this large.
const ARROW_AT_M: f64 = 4.6;
const ARROW_HALF_WIDTH_M: f64 = 0.62;
const ARROW_LENGTH_M: f64 = 0.95;
const ARROW_THICK_M: f64 = 0.42;
/// A click this near an arrow means it (points).
const ARROW_REACH_POINTS: f32 = 8.0;
/// A point on the street farther than this is taken as this far, and so is one up to
/// this high over the horizon (metres, degrees).
const FARTHEST_M: f64 = 30.0;
const HIGHEST_DEG: f64 = 12.0;
/// The ring under the pointer on the street: its radius (metres) and corners.
const RING_M: f64 = 0.55;
const RING_CORNERS: usize = 32;
/// The ring shows nearer than this (metres); farther it would be a line.
const RING_WITHIN_M: f64 = 18.0;

/// A flat photo in the large view: zoomed (one: whole) around a point of it (0 to 1).
#[derive(Clone, Copy)]
struct FlatView {
    zoom: f32,
    centre: Pos2,
}

impl Default for FlatView {
    fn default() -> Self {
        Self {
            zoom: 1.0,
            centre: Pos2::new(0.5, 0.5),
        }
    }
}

/// How the large view shows its photo.
pub(super) struct View {
    pub(super) look: Look,
    flat: FlatView,
    /// Fills the globe's area.
    fills_globe: bool,
    /// The photo walked from, fading out.
    leaving: Option<Leaving>,
    /// The photos around the one shown, and for which photo and tiles they were found.
    near: Vec<Photo>,
    near_for: Option<(String, Vec<Held<PhotoSnapshot>>)>,
}

impl Default for View {
    fn default() -> Self {
        Self {
            look: Look::default(),
            flat: FlatView::default(),
            fills_globe: true,
            leaving: None,
            near: Vec::new(),
            near_for: None,
        }
    }
}

struct Leaving {
    texture: egui::TextureHandle,
    look: Look,
    /// How much nearer it comes while it fades: one walks into it.
    nearer: f64,
    /// When it began to fade (the interface's time).
    since: Option<f64>,
}

/// The sharp pieces of the photo shown.
pub(super) struct SharpView {
    photo: SharpPhoto,
    held: BTreeMap<Piece, HeldPiece>,
    /// Counts the frames, to know which pieces were not seen for long.
    frame: u64,
    /// When the photo first showed (the interface's time).
    since: Option<f64>,
}

struct HeldPiece {
    texture: egui::TextureHandle,
    seen: u64,
}

impl SharpView {
    pub(super) fn new(photo: SharpPhoto) -> Self {
        Self {
            photo,
            held: BTreeMap::new(),
            frame: 0,
            since: None,
        }
    }

    /// Takes the pieces that arrived onto the GPU, and lets go of ones not seen for long.
    fn receive(&mut self, ctx: &egui::Context) {
        self.frame += 1;
        for (piece, picture) in self.photo.take() {
            let texture = ctx.load_texture(
                format!("street-photo-{}-{}", piece.0, piece.1),
                egui::ColorImage::from_rgba_unmultiplied(
                    [picture.width as usize, picture.height as usize],
                    &picture.rgba,
                ),
                egui::TextureOptions::LINEAR,
            );
            let seen = self.frame;
            self.held.insert(piece, HeldPiece { texture, seen });
        }
        if self.held.len() > MAX_HELD_PIECES {
            let mut oldest: Vec<_> = self
                .held
                .iter()
                .map(|(at, held)| (held.seen, *at))
                .collect();
            oldest.sort_unstable();
            let dropped: BTreeSet<Piece> = oldest[..self.held.len() - MAX_HELD_PIECES]
                .iter()
                .filter(|(seen, _)| seen + 1 < self.frame)
                .map(|(_, piece)| *piece)
                .collect();
            self.held.retain(|piece, _| !dropped.contains(piece));
            self.photo.forget(&dropped);
        }
    }

    /// Draws the pieces that are here and asks for the ones that are not. `shape` gives
    /// a part of the picture (0 to 1 across and down) as a mesh, or nothing when it is
    /// out of view.
    fn paint(
        &mut self,
        ui: &egui::Ui,
        painter: &egui::Painter,
        runtime: &globecraft_data::runtime::ServiceRuntime,
        need: Need,
        shape: impl Fn(Rect, egui::TextureId) -> Option<egui::Mesh>,
    ) {
        let Need {
            soft,
            zoomed_in,
            middle,
        } = need;
        let ctx = ui.ctx();
        self.receive(ctx);
        let now = ctx.input(|input| input.time);
        let shown_for = now - *self.since.get_or_insert(now);
        let wait = if self.photo.whole() && !zoomed_in {
            WHOLE_AFTER_S
        } else {
            PIECES_AFTER_S
        };
        let ask = soft && shown_for >= wait;
        if soft && !ask {
            ctx.request_repaint_after_secs((wait - shown_for) as f32);
        }
        let repaint = {
            let ctx = ctx.clone();
            move || ctx.request_repaint()
        };
        let Some(grid) = self.photo.grid() else {
            if ask {
                self.photo.fetch_whole(runtime, repaint);
            }
            return;
        };
        let mut wanted: Vec<(f32, Piece)> = Vec::new();
        for piece in pieces(grid) {
            let part = part(grid, piece);
            match self.held.get_mut(&piece) {
                Some(held) => {
                    if let Some(mesh) = shape(part, held.texture.id()) {
                        held.seen = self.frame;
                        painter.add(Shape::mesh(mesh));
                    }
                }
                None if ask && shape(part, egui::TextureId::default()).is_some() => {
                    // Nearest first, across the seam too.
                    let mut aside = part.center() - middle;
                    aside.x -= aside.x.round();
                    wanted.push((aside.length(), piece));
                }
                None => {}
            }
        }
        wanted.sort_by(|a, b| a.0.total_cmp(&b.0));
        let wanted: Vec<Piece> = wanted.into_iter().map(|(_, piece)| piece).collect();
        self.photo.want(runtime, &wanted, repaint);
    }
}

fn pieces(grid: Grid) -> impl Iterator<Item = Piece> {
    (0..grid.rows).flat_map(move |row| (0..grid.columns).map(move |column| (column, row)))
}

/// Where a piece lies in the picture (0 to 1 across and down).
fn part(grid: Grid, (column, row): Piece) -> Rect {
    let share = vec2(1.0 / grid.columns as f32, 1.0 / grid.rows as f32);
    Rect::from_min_size(
        Pos2::new(column as f32 * share.x, row as f32 * share.y),
        share,
    )
}

/// `part` of a 360° picture as `look` sees it in `rect`, or `None` out of view.
fn sphere(
    look: Look,
    rect: Rect,
    part: Rect,
    texture: egui::TextureId,
    colour: Color32,
) -> Option<egui::Mesh> {
    let (corners, triangles) = panorama::mesh(look, rect, part);
    if triangles.is_empty() {
        return None;
    }
    let mut mesh = egui::Mesh::with_texture(texture);
    mesh.vertices = corners
        .into_iter()
        .map(|(pos, uv)| egui::epaint::Vertex {
            pos,
            uv: Pos2::new(uv[0], uv[1]),
            color: colour,
        })
        .collect();
    mesh.indices = triangles;
    Some(mesh)
}

/// The direction to a point on the ground: `ahead` metres along the bearing `yaw_deg`
/// (degrees right of the picture's middle) and `aside` metres right of that line.
fn on_the_ground(yaw_deg: f64, ahead: f64, aside: f64) -> glam::DVec3 {
    let (sine, cosine) = yaw_deg.to_radians().sin_cos();
    glam::DVec3::new(
        sine * ahead + cosine * aside,
        -CAMERA_HEIGHT_M,
        cosine * ahead - sine * aside,
    )
}

/// An arrow's corners on screen, around it: its tip, the right arm's end, the hollow,
/// the left arm's end.
type Corners = [Pos2; 6];
/// The arrow's triangles over them.
const ARROW_TRIANGLES: [u32; 12] = [0, 1, 2, 0, 2, 3, 0, 3, 4, 0, 4, 5];

/// An arrow on the ground pointing away along `yaw_deg`; `None` when part of it is
/// behind the camera.
fn arrow(look: Look, rect: Rect, yaw_deg: f64) -> Option<Corners> {
    let (tail, tip) = (ARROW_AT_M, ARROW_AT_M + ARROW_LENGTH_M);
    let corners = [
        (tip, 0.0),
        (tail + ARROW_THICK_M, ARROW_HALF_WIDTH_M),
        (tail, ARROW_HALF_WIDTH_M),
        (tip - ARROW_THICK_M, 0.0),
        (tail, -ARROW_HALF_WIDTH_M),
        (tail + ARROW_THICK_M, -ARROW_HALF_WIDTH_M),
    ];
    let mut screen = [Pos2::ZERO; 6];
    for (at, (ahead, aside)) in screen.iter_mut().zip(corners) {
        *at = look.project(rect, on_the_ground(yaw_deg, ahead, aside))?;
    }
    Some(screen)
}

/// The street under a direction: how far away (metres), or `None` when it points up.
fn street(pitch_deg: f64) -> Option<f64> {
    if pitch_deg > HIGHEST_DEG {
        return None;
    }
    let down = (-pitch_deg).to_radians().tan();
    Some(if down <= CAMERA_HEIGHT_M / FARTHEST_M {
        FARTHEST_M
    } else {
        CAMERA_HEIGHT_M / down
    })
}

/// A way out of a photo as its arrow.
struct Arrow {
    way: Way,
    corners: Corners,
}

impl Arrow {
    fn meant_by(&self, pointer: Pos2) -> bool {
        Rect::from_points(&self.corners)
            .expand(ARROW_REACH_POINTS)
            .contains(pointer)
    }

    fn paint(&self, painter: &egui::Painter, hovered: bool) {
        let fill = if hovered {
            colour(self.way.photo.source)
        } else {
            Color32::from_white_alpha(225)
        };
        let outline = Stroke::new(1.5, Color32::from_black_alpha(150));
        painter.add(Shape::closed_line(self.corners.to_vec(), outline));
        let mut mesh = egui::Mesh::default();
        for corner in self.corners {
            mesh.colored_vertex(corner, fill);
        }
        mesh.indices = ARROW_TRIANGLES.to_vec();
        painter.add(Shape::mesh(mesh));
    }
}

/// What the user did in the large view.
#[derive(Default)]
struct Outcome {
    step: Option<&'static str>,
    /// To the photo that way: degrees clockwise from north, and metres.
    walk: Option<(f64, Option<f64>)>,
    /// The list of other days was opened, or one of them picked.
    dates: Option<Option<String>>,
}

/// The day the photo was taken, as a menu of the days there are photos of its spot.
fn dates_menu(
    ui: &mut egui::Ui,
    lang: globecraft_core::language::Lang,
    photo: &Photo,
    dates: Option<&Dates>,
) -> Option<Option<String>> {
    let shown = day(photo)?;
    let mut outcome = None;
    let menu = ui.menu_button(format!("{shown} ⏷"), |ui| {
        let Some(dates) = dates else {
            outcome = Some(None);
            ui.spinner();
            return;
        };
        match dates.get() {
            None => {
                ui.spinner();
            }
            Some(Err(error)) => {
                ui.label(lang.format("photo-error", &[("error", error.into())]));
            }
            Some(Ok(photos)) => {
                for day in photos.iter().filter_map(day) {
                    if ui.selectable_label(day == shown, &day).clicked() {
                        if day != shown {
                            outcome = Some(Some(day));
                        }
                        ui.close();
                    }
                }
            }
        }
    });
    menu.response.on_hover_text(lang.text("photo-dates-help"));
    outcome
}

impl View {
    /// The photo gives way to the one stepped or walked to: it keeps the bearing, and
    /// the old one fades. `to` is where the new photo's camera looked.
    pub(super) fn step(
        &mut self,
        from: Option<(&egui::TextureHandle, &Photo)>,
        to: &Photo,
        fade: bool,
    ) {
        let before = self.look;
        if let Some((texture, photo)) = from
            && let (Some(old), Some(new)) = (photo.heading_deg, to.heading_deg)
        {
            self.look = before.in_photo_facing(f64::from(old), f64::from(new));
            self.leaving = (fade && photo.panorama && to.panorama).then(|| {
                let (east, north) = (
                    (to.lon - photo.lon) * photo.lat.to_radians().cos(),
                    to.lat - photo.lat,
                );
                let moved_deg = east.atan2(north).to_degrees();
                // The same spot on another day comes no nearer.
                let moved = east.hypot(north) * globecraft_core::METERS_PER_DEGREE > SAME_SPOT_M;
                let looked_deg = f64::from(old) + before.yaw_deg;
                Leaving {
                    texture: texture.clone(),
                    look: before,
                    nearer: if moved {
                        (moved_deg - looked_deg).to_radians().cos().max(0.0)
                    } else {
                        0.0
                    },
                    since: None,
                }
            });
        }
        self.flat = FlatView::default();
    }

    /// Finds the photos around `photo` again when it or the tiles changed.
    fn look_around(&mut self, photo: &Photo, tiles: &[std::sync::Arc<PhotoSnapshot>]) {
        let wanted = (photo.id.to_string(), tiles.iter().map(Held::of).collect());
        if self.near_for.as_ref() != Some(&wanted) {
            let photos = tiles
                .iter()
                .flat_map(|snapshot| &snapshot.tiles)
                .flat_map(|tile| &tile.photos);
            self.near = walk::around(photo, photos);
            self.near_for = Some(wanted);
        }
    }

    /// A 360° photo: looked around in, and walked on from.
    fn around(
        &mut self,
        ui: &egui::Ui,
        rect: Rect,
        response: &egui::Response,
        app: Beside<'_>,
        photo: &Photo,
        shown: &mut Shown,
    ) -> Option<(f64, Option<f64>)> {
        let painter = ui.painter_at(rect);
        if response.dragged() {
            let moved = response.drag_delta();
            self.look = self.look.dragged(moved.x, moved.y, rect.height());
        }
        self.look = self.look.zoomed(zoom(ui, response));
        let look = self.look;
        if let Some(mesh) = sphere(
            look,
            rect,
            panorama::WHOLE,
            shown.texture.id(),
            Color32::WHITE,
        ) {
            painter.add(Shape::mesh(mesh));
        }
        if let Some(sharp) = &mut shown.sharp {
            let screen_px = f64::from(rect.height() * ui.pixels_per_point()) / look.field_deg;
            let picture_px = f64::from(shown.texture.size_vec2().x) / 360.0;
            let middle = Pos2::new(
                (look.yaw_deg / 360.0 + 0.5).rem_euclid(1.0) as f32,
                (0.5 - look.pitch_deg / 180.0) as f32,
            );
            sharp.paint(
                ui,
                &painter,
                app.runtime,
                Need {
                    soft: picture_px < screen_px * SOFT,
                    zoomed_in: look.field_deg <= WHOLE_BELOW_DEG,
                    middle,
                },
                |part, texture| sphere(look, rect, part, texture, Color32::WHITE),
            );
        }
        self.fade_out(ui, &painter, rect);

        // Without the way its camera looked nobody knows where the streets are.
        let heading = f64::from(photo.heading_deg?);
        let same_drive: Vec<&Photo> = shown.previous.iter().chain(&shown.next).collect();
        let arrows: Vec<Arrow> = walk::ways(photo, &self.near, &same_drive)
            .into_iter()
            .filter_map(|way| {
                let corners = arrow(look, rect, way.bearing_deg - heading)?;
                Some(Arrow { way, corners })
            })
            .collect();
        if ui.input(|input| input.time) - app.since >= AHEAD_AFTER_S
            && let Some(next) = arrows
                .iter()
                .map(|arrow| {
                    let aside = arrow.way.bearing_deg - heading - look.yaw_deg;
                    let aside = (aside + 180.0).rem_euclid(360.0) - 180.0;
                    (aside.abs(), &arrow.way.photo)
                })
                .filter(|(aside, _)| *aside <= AHEAD_WITHIN_DEG)
                .min_by(|a, b| a.0.total_cmp(&b.0))
        {
            street_photos::prefetch(app.runtime, next.1);
        }
        let pointer = response
            .hover_pos()
            .filter(|_| !response.dragged() && !app.busy);
        let hovered = pointer.and_then(|at| arrows.iter().position(|arrow| arrow.meant_by(at)));
        for (index, arrow) in arrows.iter().enumerate() {
            arrow.paint(&painter, hovered == Some(index));
        }
        let at = pointer?;
        if let Some(index) = hovered {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            return response
                .clicked()
                .then(|| (arrows[index].way.bearing_deg, None));
        }
        let (yaw_deg, pitch_deg) = look.toward(rect, at);
        let metres = street(pitch_deg)?;
        let bearing_deg = yaw_deg + heading;
        walk::toward(photo, &self.near, bearing_deg, metres)?;
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        if metres < RING_WITHIN_M {
            let ring: Option<Vec<Pos2>> = (0..RING_CORNERS)
                .map(|corner| {
                    let angle = corner as f64 / RING_CORNERS as f64 * std::f64::consts::TAU;
                    let (aside, ahead) = angle.sin_cos();
                    look.project(
                        rect,
                        on_the_ground(yaw_deg, metres + ahead * RING_M, aside * RING_M),
                    )
                })
                .collect();
            if let Some(ring) = ring {
                painter.add(Shape::closed_line(
                    ring,
                    Stroke::new(2.5, Color32::from_white_alpha(210)),
                ));
            }
        }
        response.clicked().then_some((bearing_deg, Some(metres)))
    }

    /// The photo walked from, over the new one while it fades.
    fn fade_out(&mut self, ui: &egui::Ui, painter: &egui::Painter, rect: Rect) {
        let Some(leaving) = &mut self.leaving else {
            return;
        };
        let now = ui.input(|input| input.time);
        let gone = (now - *leaving.since.get_or_insert(now)) / FADE_S;
        if gone >= 1.0 {
            self.leaving = None;
            return;
        }
        let look = leaving.look.zoomed(1.0 + FADE_ZOOM * leaving.nearer * gone);
        let left = ((1.0 - gone) * 255.0) as u8;
        if let Some(mesh) = sphere(
            look,
            rect,
            panorama::WHOLE,
            leaving.texture.id(),
            Color32::from_white_alpha(left),
        ) {
            painter.add(Shape::mesh(mesh));
        }
        ui.ctx().request_repaint();
    }

    /// A flat photo fitted to `rect`, zoomed by scrolling and moved by dragging.
    fn flat(
        &mut self,
        ui: &egui::Ui,
        rect: Rect,
        response: &egui::Response,
        app: Beside<'_>,
        shown: &mut Shown,
    ) {
        let painter = ui.painter_at(rect);
        let size = shown.texture.size_vec2();
        let fit = (rect.width() / size.x.max(1.0)).min(rect.height() / size.y.max(1.0));
        let frame = Rect::from_center_size(rect.center(), size * fit);
        let flat = &mut self.flat;
        flat.zoom = (flat.zoom * zoom(ui, response) as f32).clamp(1.0, MAX_FLAT_ZOOM);
        if response.dragged() {
            let moved = response.drag_delta() / frame.size() / flat.zoom;
            flat.centre -= moved;
        }
        // The part shown stays inside the photo.
        let half = 0.5 / flat.zoom;
        flat.centre = Pos2::new(
            flat.centre.x.clamp(half, 1.0 - half),
            flat.centre.y.clamp(half, 1.0 - half),
        );
        let seen = Rect::from_center_size(flat.centre, Vec2::splat(2.0 * half));
        painter.image(shown.texture.id(), frame, seen, Color32::WHITE);
        let (centre, zoomed) = (flat.centre, flat.zoom);
        if let Some(sharp) = &mut shown.sharp {
            let drawn_px = f64::from(frame.width() * zoomed * ui.pixels_per_point());
            let painter = painter.with_clip_rect(frame.intersect(rect));
            sharp.paint(
                ui,
                &painter,
                app.runtime,
                Need {
                    soft: f64::from(size.x) < drawn_px * SOFT,
                    zoomed_in: true,
                    middle: centre,
                },
                |part, texture| {
                    let on_screen =
                        |at: Pos2| frame.min + (at - seen.min) / seen.size() * frame.size();
                    let place = Rect::from_min_max(on_screen(part.min), on_screen(part.max));
                    place.intersects(frame).then(|| {
                        let mut mesh = egui::Mesh::with_texture(texture);
                        mesh.add_rect_with_uv(place, panorama::WHOLE, Color32::WHITE);
                        mesh
                    })
                },
            );
        }
    }
}

/// What the view needs of the app beside the photo.
#[derive(Clone, Copy)]
struct Beside<'a> {
    runtime: &'a globecraft_data::runtime::ServiceRuntime,
    /// When the photo arrived (the interface's time).
    since: f64,
    /// Another photo is on its way.
    busy: bool,
}

/// How much sharper the view needs its photo.
struct Need {
    /// The picture's own pixels show.
    soft: bool,
    /// Zoomed in: worth a large download at once.
    zoomed_in: bool,
    /// The place of the picture (0 to 1 across and down) looked at.
    middle: Pos2,
}

/// How much a scroll over the photo zooms in this frame.
fn zoom(ui: &egui::Ui, response: &egui::Response) -> f64 {
    let scroll = if response.hovered() {
        ui.input(|input| input.smooth_scroll_delta.y)
    } else {
        0.0
    };
    (f64::from(scroll) * ZOOM_PER_POINT).exp()
}

impl App {
    /// The picked photo large over the globe.
    pub(in crate::app) fn photo_window(&mut self, ctx: &egui::Context) {
        let lang = self.lang;
        self.poll_landing();
        self.receive_photo(ctx);
        let flying = self.motion.fly.is_some();
        let photos = &mut self.map_data.photos;
        let Some(selected) = &mut photos.selected else {
            return;
        };
        if !selected.large || (selected.landing && flying) {
            return;
        }
        selected.landing = false;
        let Some(Ok(shown)) = &mut selected.shown else {
            return;
        };
        let photo = &selected.photo;
        let stepping = selected.stepping;
        let view = &mut selected.view;
        view.look_around(photo, &photos.current);
        let beside = Beside {
            runtime: &self.runtime,
            busy: stepping,
            since: *shown
                .since
                .get_or_insert_with(|| ctx.input(|input| input.time)),
        };
        let title = lang.format(
            "photo-large-title",
            &[("source", photo.source.name().into())],
        );
        let (open, outcome) = Surface::dialog("street_photo_large", &title, Width::Large)
            .height(HEIGHT_POINTS)
            .resizable(MIN_SIZE)
            .filling_globe(view.fills_globe)
            .show(ctx, lang, |ui| {
                let mut outcome = Outcome::default();
                let size = ui.available_size() - vec2(0.0, FOOTER_POINTS);
                let (rect, response) =
                    ui.allocate_exact_size(size.max(vec2(1.0, 1.0)), Sense::click_and_drag());
                ui.painter_at(rect).rect_filled(rect, 0.0, Color32::BLACK);
                if photo.panorama {
                    outcome.walk = view.around(ui, rect, &response, beside, photo, shown);
                } else {
                    view.flat(ui, rect, &response, beside, shown);
                }
                ui.horizontal(|ui| {
                    outcome.step = step_buttons(ui, lang, shown, stepping);
                    let size = if view.fills_globe {
                        "webcam-restore"
                    } else {
                        "webcam-maximize"
                    };
                    if ui.button(lang.text(size)).clicked() {
                        view.fills_globe = !view.fills_globe;
                    }
                    ui.weak(lang.text(if photo.panorama {
                        "photo-look-around-help"
                    } else {
                        "photo-zoom-help"
                    }));
                    outcome.dates = dates_menu(ui, lang, photo, selected.dates.as_ref());
                    let mut credit = Vec::new();
                    credit.extend(shown.author.clone());
                    credit.push(shown.licence.clone());
                    ui.weak(credit.join(" · "));
                });
                outcome
            });
        let mut outcome = outcome.unwrap_or_default();
        if !stepping && !ctx.egui_wants_keyboard_input() {
            let bearing_deg = photo
                .heading_deg
                .filter(|_| photo.panorama)
                .map(|heading| f64::from(heading) + view.look.yaw_deg);
            ctx.input_mut(|input| {
                let mut pressed = |key| input.consume_key(egui::Modifiers::NONE, key);
                if pressed(egui::Key::ArrowRight) && shown.next.is_some() {
                    outcome.step = Some("next");
                } else if pressed(egui::Key::ArrowLeft) && shown.previous.is_some() {
                    outcome.step = Some("previous");
                } else if let Some(bearing_deg) = bearing_deg {
                    if pressed(egui::Key::ArrowUp) {
                        outcome.walk = Some((bearing_deg, None));
                    } else if pressed(egui::Key::ArrowDown) {
                        outcome.walk = Some((bearing_deg + 180.0, None));
                    }
                }
            });
        }
        if !open {
            selected.large = false;
        }
        if let Some(direction) = outcome.step {
            self.run_reporting("photo.step", json!({"direction": direction}));
        } else if let Some((bearing_deg, metres)) = outcome.walk {
            let mut way = json!({"bearing_deg": bearing_deg.rem_euclid(360.0)});
            if let Some(metres) = metres {
                way["metres"] = metres.into();
            }
            self.run_reporting("photo.walk", way);
        } else if let Some(date) = outcome.dates {
            let asked = date.map_or(serde_json::Value::Null, |date| json!({"date": date}));
            self.run_reporting("photo.date", asked);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_arrow_lies_on_the_street_where_its_way_goes() {
        let rect = Rect::from_min_size(Pos2::ZERO, vec2(900.0, 600.0));
        let look = Look {
            yaw_deg: 30.0,
            ..Look::default()
        };
        // Straight ahead: centred, under the horizon, its tip farther up than its tail.
        let [tip, _, right, hollow, left, _] = arrow(look, rect, 30.0).unwrap();
        assert!((tip.x - 450.0).abs() < 0.1 && tip.y > 300.0);
        assert!(left.x < 450.0 && right.x > 450.0);
        assert!(tip.y < hollow.y && hollow.y < left.y && left.y < 600.0);
        // One to the right is on the right, one behind is not drawn.
        assert!(arrow(look, rect, 55.0).unwrap()[0].x > 500.0);
        assert!(arrow(look, rect, 210.0).is_none());
    }

    #[test]
    fn a_point_on_the_street_is_as_far_as_it_looks() {
        assert!((street(-45.0).unwrap() - CAMERA_HEIGHT_M).abs() < 1e-9);
        assert_eq!(street(-0.5), Some(FARTHEST_M));
        assert_eq!(street(5.0), Some(FARTHEST_M));
        assert_eq!(street(40.0), None);
    }

    #[test]
    fn pieces_cover_the_picture() {
        let grid = Grid {
            columns: 8,
            rows: 4,
        };
        assert_eq!(pieces(grid).count(), 32);
        assert_eq!(part(grid, (7, 3)).max, Pos2::new(1.0, 1.0));
    }
}
