//! The picked photo large over the globe: a 360° one to look around in and to walk on
//! from (arrows on the ground, or a click on the street), a flat one to zoom into. The
//! 2,048-pixel picture shows at once, its sharper pieces as they arrive.
use super::overlay::{Measuring, Surroundings, Writing};
use super::plan::Plan;
use super::{Compare, Shown, colour, headset, help_key, keep, logo, step_buttons};
use crate::app::App;
use crate::app::ui::icons;
use crate::app::ui::surface::{Surface, Width};
use eframe::egui::{self, Color32, Pos2, Rect, Sense, Shape, Stroke, Vec2, vec2};
use globecraft_core::held::Held;
use globecraft_data::buildings::BuildingTile;
use globecraft_data::street_photos::dates::{Dates, day};
use globecraft_data::street_photos::filter::PhotoFilter;
use globecraft_data::street_photos::walk::{self, Way};
use globecraft_data::street_photos::{self, Photo, PhotoSnapshot, PhotoSource, Piece, SharpPhoto};
use globecraft_render::panorama::step::{Moved, Stand, Step};
use globecraft_render::panorama::tone::Tone;
use globecraft_render::panorama::{self, Look, ground};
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
/// What a headset shows of a photo: about so many pixels to a degree.
const HEADSET_PX_PER_DEG: f64 = 22.0;
/// Pieces held on the GPU: about twice what a wide view shows.
const MAX_HELD_PIECES: usize = 48;
/// The photo walked to likely next is fetched ahead after this long (seconds), when it
/// lies within this angle of where one looks (degrees).
const AHEAD_AFTER_S: f64 = 0.4;
const AHEAD_WITHIN_DEG: f64 = 50.0;

/// Going from one 360° photo to the next takes this long; where the way between is not to
/// be shown (a flat photo, the same spot on another day) one fades into the other.
const STEP_S: f64 = 0.7;
const FADE_S: f64 = 0.35;

/// A click this near an arrow means it (points).
const ARROW_REACH_POINTS: f32 = 8.0;

/// The line between two days: how near to it a drag takes it, and its knob (points).
const SPLIT_REACH_POINTS: f32 = 9.0;
const SPLIT_KNOB_POINTS: f32 = 13.0;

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
    near_for: Option<NearFor>,
    plan: Plan,
    /// What stands around the photo, and what has a name there.
    pub(super) surroundings: Surroundings,
    /// Measuring in the photo, while it is on.
    pub(super) measuring: Option<Measuring>,
    /// Driving along: the way of its last step, and how far the view has yet to turn.
    pub(super) driven_deg: Option<f64>,
    pub(super) turning_deg: f64,
}

/// The photo, the tiles and the filter the photos around were found for.
type NearFor = (String, Vec<Held<PhotoSnapshot>>, PhotoFilter);

impl Default for View {
    fn default() -> Self {
        Self {
            look: Look::default(),
            flat: FlatView::default(),
            fills_globe: true,
            leaving: None,
            near: Vec::new(),
            near_for: None,
            plan: Plan::default(),
            surroundings: Surroundings::default(),
            measuring: None,
            driven_deg: None,
            turning_deg: 0.0,
        }
    }
}

struct Leaving {
    texture: egui::TextureHandle,
    /// It is a 360° photo.
    round: bool,
    /// Where its middle looked, and where the new one's looks: clockwise from north.
    facing: Option<(f64, f64)>,
    /// The way between the two, when it is shown.
    step: Option<Step>,
    /// When it began to go (the interface's time).
    since: Option<f64>,
}

impl Leaving {
    /// How much of the way is gone at `now` (0 to 1): slow at both ends.
    fn gone(&mut self, now: f64) -> f64 {
        let whole = if self.step.is_some() { STEP_S } else { FADE_S };
        let gone = ((now - *self.since.get_or_insert(now)) / whole).clamp(0.0, 1.0);
        gone * gone * (3.0 - 2.0 * gone)
    }
}

/// A photo one comes from or goes to.
#[derive(Clone, Copy)]
pub(super) struct Taken<'a> {
    pub(super) photo: &'a Photo,
    /// Where its middle looks, as far as that is known.
    pub(super) facing_deg: Option<f64>,
}

/// The sharp pieces of the photo shown.
pub(super) struct SharpView {
    photo: SharpPhoto,
    /// Evens out their light as the whole photo's.
    tone: Option<Tone>,
    held: BTreeMap<Piece, HeldPiece>,
    /// Counts the frames, to know which pieces were not seen for long.
    frame: u64,
    /// When the photo first showed (the interface's time).
    since: Option<f64>,
    /// While a headset shows the photo too: the pieces that came and are not there yet.
    pub(super) copies: Option<Vec<(Piece, globecraft_headset::Picture)>>,
}

struct HeldPiece {
    texture: egui::TextureHandle,
    seen: u64,
}

impl SharpView {
    pub(super) fn new(photo: SharpPhoto, tone: Option<Tone>) -> Self {
        Self {
            photo,
            tone,
            held: BTreeMap::new(),
            frame: 0,
            since: None,
            copies: None,
        }
    }

    /// The pieces that come from now on are copied for a headset; those that are here come
    /// once more.
    pub(super) fn copy_pieces(&mut self) {
        self.copies = Some(Vec::new());
        self.photo.forget(&self.held.keys().copied().collect());
        self.held.clear();
    }

    /// The pieces' grid, once it is known.
    pub(super) fn grid(&self) -> Option<globecraft_data::street_photos::Grid> {
        self.photo.grid()
    }

    /// Takes the pieces that arrived onto the GPU, and lets go of ones not seen for long.
    fn receive(&mut self, ctx: &egui::Context) {
        self.frame += 1;
        for (piece, mut picture) in self.photo.take() {
            if let Some(tone) = &self.tone {
                tone.apply(&mut picture.rgba);
            }
            let texture = ctx.load_texture(
                format!("street-photo-{}-{}", piece.0, piece.1),
                egui::ColorImage::from_rgba_unmultiplied(
                    [picture.width as usize, picture.height as usize],
                    &picture.rgba,
                ),
                egui::TextureOptions::LINEAR,
            );
            if let Some(copies) = &mut self.copies {
                let (width, height) = (picture.width, picture.height);
                let rgba = std::sync::Arc::new(picture.rgba);
                let picture = globecraft_headset::Picture {
                    width,
                    height,
                    rgba,
                };
                copies.push((piece, picture));
            }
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
        for piece in panorama::pieces(grid) {
            let part = panorama::part(grid, piece);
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

/// `part` of a 360° picture as `look` sees it in `rect`, from beside its place while one
/// goes from photo to photo (`moved`); `None` out of view.
fn sphere(
    look: Look,
    rect: Rect,
    part: Rect,
    texture: egui::TextureId,
    colour: Color32,
    moved: Option<Moved<'_>>,
) -> Option<egui::Mesh> {
    let (corners, triangles) = panorama::mesh_from(look, rect, part, moved);
    if triangles.is_empty() {
        return None;
    }
    let mut mesh = egui::Mesh::with_texture(texture);
    mesh.vertices = corners
        .into_iter()
        .map(|(pos, uv, shows)| egui::epaint::Vertex {
            pos,
            uv: Pos2::new(uv[0], uv[1]),
            color: colour.gamma_multiply(shows),
        })
        .collect();
    mesh.indices = triangles;
    Some(mesh)
}

/// A way out of a photo as its arrow.
struct Arrow {
    way: Way,
    corners: ground::Corners,
}

impl Arrow {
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
        mesh.indices = ground::ARROW_TRIANGLES.to_vec();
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
    dates: Option<Picked>,
    /// A command of a button, with its parameters.
    run: Option<(&'static str, serde_json::Value)>,
    /// To the place clicked on the plan.
    there: Option<(f64, f64)>,
}

/// What was chosen in the list of days.
enum Picked {
    /// It was opened: the days are to be asked for.
    List,
    /// This day's photo in place of the one shown, or beside it.
    Day(String),
    Beside(String),
}

/// The day the photo was taken, as a menu of the days there are photos of its spot.
fn dates_menu(
    ui: &mut egui::Ui,
    lang: globecraft_core::language::Lang,
    photo: &Photo,
    dates: Option<&Dates>,
) -> Option<Picked> {
    if matches!(photo.source, PhotoSource::Commons | PhotoSource::Own) {
        return None;
    }
    let shown = day(photo)?;
    let mut outcome = None;
    let menu = ui.menu_button(format!("{shown} ⏷"), |ui| {
        let Some(dates) = dates else {
            outcome = Some(Picked::List);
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
                    if day == shown {
                        ui.label(egui::RichText::new(&day).strong());
                        continue;
                    }
                    ui.horizontal(|ui| {
                        if ui.button(&day).clicked() {
                            outcome = Some(Picked::Day(day.clone()));
                            ui.close();
                        }
                        let beside = lang.text("cmd-photo-compare");
                        let help = lang.text("cmd-photo-compare-help");
                        if ui.button(beside).on_hover_text(help).clicked() {
                            outcome = Some(Picked::Beside(day));
                            ui.close();
                        }
                    });
                }
            }
        }
    });
    menu.response.on_hover_text(lang.text("photo-dates-help"));
    outcome
}

impl View {
    /// The photo `from` gives way to the one stepped or walked `to`: it keeps the
    /// bearing, and the old one goes. `houses` stand around them.
    pub(super) fn step(
        &mut self,
        from: Option<(&egui::TextureHandle, Taken<'_>)>,
        to: Taken<'_>,
        houses: &[std::sync::Arc<BuildingTile>],
        animated: bool,
    ) {
        self.leaving = None;
        if let Some((texture, from)) = from {
            let facing = from.facing_deg.zip(to.facing_deg);
            // A flat photo looks where its camera did.
            let before = if from.photo.panorama {
                self.look
            } else {
                Look::default()
            };
            if let Some((old, new)) = facing {
                self.look = before.in_photo_facing(old, new);
            }
            let stand = |taken: Taken<'_>, facing_deg| Stand {
                lat: taken.photo.lat,
                lon: taken.photo.lon,
                facing_deg,
            };
            let step = facing
                .filter(|_| from.photo.panorama && to.photo.panorama)
                .and_then(|(old, new)| Step::new(stand(from, old), stand(to, new), houses));
            self.leaving = animated.then(|| Leaving {
                texture: texture.clone(),
                round: from.photo.panorama,
                facing,
                step,
                since: None,
            });
        }
        self.flat = FlatView::default();
    }

    /// Which way one looks, clockwise from north, as far as that is known.
    pub(super) fn bearing_deg(&self, photo: &Photo, shown: &Shown) -> Option<f64> {
        let facing = walk::facing(photo, shown.previous.as_ref(), shown.next.as_ref())?;
        let yaw = if photo.panorama {
            self.look.yaw_deg
        } else {
            0.0
        };
        Some(facing + yaw)
    }

    /// Finds the photos around `photo` again when it or the tiles changed; `told` came
    /// with it.
    fn look_around(
        &mut self,
        photo: &Photo,
        told: &[Photo],
        tiles: &[std::sync::Arc<PhotoSnapshot>],
        filter: PhotoFilter,
    ) {
        let held = tiles.iter().map(Held::of).collect();
        let wanted = (photo.id.to_string(), held, filter);
        if self.near_for.as_ref() != Some(&wanted) {
            let photos = tiles
                .iter()
                .flat_map(|snapshot| &snapshot.tiles)
                .flat_map(|tile| &tile.photos)
                .chain(told)
                .filter(|photo| filter.takes(photo));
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
        (photo, shown, compare): (&Photo, &mut Shown, Option<&mut Compare>),
    ) -> Option<(f64, Option<f64>)> {
        let painter = ui.painter_at(rect);
        if response.dragged() {
            let moved = response.drag_delta();
            self.look = self.look.dragged(moved.x, moved.y, rect.height());
            self.turning_deg = 0.0;
        }
        self.turn_along(f64::from(ui.input(|input| input.stable_dt)));
        self.look = self.look.zoomed(zoom(ui, response));
        let look = self.look;
        let gone = self.leave(ui);
        let leaving = self.leaving.as_ref();
        let moved = leaving
            .and_then(|leaving| leaving.step.as_ref())
            .map(|step| step.to(gone));
        if let Some(mesh) = sphere(
            look,
            rect,
            panorama::WHOLE,
            shown.texture.id(),
            Color32::WHITE,
            moved,
        ) {
            painter.add(Shape::mesh(mesh));
        }
        sharpen(ui, &painter, app.runtime, shown, look, rect, moved);
        self.paint_leaving(&painter, rect, gone);
        let facing_deg = walk::facing(photo, shown.previous.as_ref(), shown.next.as_ref());
        if let Some(compare) = compare {
            split(ui, rect, photo, compare, |ui, painter, compare| {
                let Some(Ok(other)) = &mut compare.shown else {
                    return;
                };
                let theirs =
                    walk::facing(&compare.photo, other.previous.as_ref(), other.next.as_ref());
                let look = match facing_deg.zip(theirs) {
                    Some((ours, theirs)) => look.in_photo_facing(ours, theirs),
                    None => look,
                };
                let texture = other.texture.id();
                painter.rect_filled(rect, 0.0, Color32::BLACK);
                if compare.photo.panorama {
                    let whole = panorama::WHOLE;
                    if let Some(mesh) = sphere(look, rect, whole, texture, Color32::WHITE, None) {
                        painter.add(Shape::mesh(mesh));
                    }
                    sharpen(ui, painter, app.runtime, other, look, rect, None);
                } else {
                    let size = other.texture.size_vec2();
                    let (frame, _) = fitted(rect, size, FlatView::default());
                    painter.image(texture, frame, panorama::WHOLE, Color32::WHITE);
                }
            });
            return None;
        }
        // Without the way its camera looked nobody knows where the streets are.
        self.over(
            ui,
            response,
            app,
            photo,
            shown,
            (look, rect, rect, facing_deg?),
        )
    }

    /// What lies over a photo seen with `look`, drawn in `rect`, of which `seen` shows, its
    /// middle facing so many degrees: names, a measurement, or the ways on.
    fn over(
        &mut self,
        ui: &egui::Ui,
        response: &egui::Response,
        app: Beside<'_>,
        photo: &Photo,
        shown: &Shown,
        (look, rect, seen, facing_deg): (Look, Rect, Rect, f64),
    ) -> Option<(f64, Option<f64>)> {
        if self.leaving.is_none() {
            self.paint_names(ui, (look, rect, seen), photo, facing_deg, app.writing);
        }
        if self.measuring.is_some() {
            self.measure(ui, response, (look, rect, seen), facing_deg, app.writing);
            return None;
        }
        self.ways_on(ui, rect, response, app, photo, shown, (look, facing_deg))
    }

    /// The ways on from a photo.
    pub(super) fn ways(&self, photo: &Photo, shown: &Shown) -> Vec<Way> {
        let same_drive: Vec<&Photo> = shown.previous.iter().chain(&shown.next).collect();
        walk::ways(photo, &self.near, &same_drive)
    }

    /// The arrows on the street of a photo seen with `look`, its middle facing
    /// `facing_deg`; where a click on one of them or on the street goes.
    #[expect(clippy::too_many_arguments, reason = "one view's parts")]
    fn ways_on(
        &self,
        ui: &egui::Ui,
        rect: Rect,
        response: &egui::Response,
        app: Beside<'_>,
        photo: &Photo,
        shown: &Shown,
        (look, facing_deg): (Look, f64),
    ) -> Option<(f64, Option<f64>)> {
        // On the way they would lie somewhere between.
        if self.leaving.is_some() {
            return None;
        }
        let painter = ui.painter_at(response.rect);
        let arrows: Vec<Arrow> = (self.ways(photo, shown).into_iter())
            .filter_map(|way| {
                let yaw_deg = way.bearing_deg - facing_deg;
                let corners = if photo.panorama {
                    ground::arrow(look, rect, yaw_deg)?
                } else {
                    ground::flat_arrow(look, rect, yaw_deg)?
                };
                Some(Arrow { way, corners })
            })
            .collect();
        if ui.input(|input| input.time) - app.since >= AHEAD_AFTER_S
            && let Some(next) = arrows
                .iter()
                .map(|arrow| {
                    let toward = facing_deg + look.yaw_deg;
                    (walk::apart(arrow.way.bearing_deg, toward), &arrow.way.photo)
                })
                .filter(|(aside, _)| *aside <= AHEAD_WITHIN_DEG)
                .min_by(|a, b| a.0.total_cmp(&b.0))
        {
            street_photos::prefetch(app.runtime, next.1);
        }
        let pointer = response
            .hover_pos()
            .filter(|_| !response.dragged() && !app.busy);
        let corners = || arrows.iter().map(|arrow| &arrow.corners);
        let hovered = pointer.and_then(|at| ground::meant(corners(), at, ARROW_REACH_POINTS));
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
        let metres = ground::street(pitch_deg)?;
        let bearing_deg = yaw_deg + facing_deg;
        walk::toward(photo, &self.near, bearing_deg, metres)?;
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        if metres < ground::RING_WITHIN_M
            && let Some(ring) = ground::ring(look, rect, yaw_deg, metres)
        {
            painter.add(Shape::closed_line(
                ring,
                Stroke::new(2.5, Color32::from_white_alpha(210)),
            ));
        }
        response.clicked().then_some((bearing_deg, Some(metres)))
    }

    /// How much of the way from the photo before is gone (0 to 1); at its end that photo
    /// is let go.
    fn leave(&mut self, ui: &egui::Ui) -> f64 {
        let now = ui.input(|input| input.time);
        let Some(leaving) = &mut self.leaving else {
            return 1.0;
        };
        let gone = leaving.gone(now);
        if gone >= 1.0 {
            self.leaving = None;
        } else {
            ui.ctx().request_repaint();
        }
        gone
    }

    /// The photo come from, over the new one while it goes.
    fn paint_leaving(&self, painter: &egui::Painter, rect: Rect, gone: f64) {
        let Some(leaving) = &self.leaving else {
            return;
        };
        let colour = Color32::from_white_alpha(((1.0 - gone) * 255.0) as u8);
        let texture = leaving.texture.id();
        if !leaving.round {
            let (frame, _) = fitted(rect, leaving.texture.size_vec2(), FlatView::default());
            painter.image(texture, frame, panorama::WHOLE, colour);
            return;
        }
        // It turns along when one looks around on the way.
        let look = leaving
            .facing
            .map_or(self.look, |(old, new)| self.look.in_photo_facing(new, old));
        let moved = leaving.step.as_ref().map(|step| step.from(gone));
        // On the way each part of it goes in its own time.
        let colour = if moved.is_some() {
            Color32::WHITE
        } else {
            colour
        };
        if let Some(mesh) = sphere(look, rect, panorama::WHOLE, texture, colour, moved) {
            painter.add(Shape::mesh(mesh));
        }
    }

    /// A flat photo fitted to `rect`, zoomed by scrolling and moved by dragging, and walked
    /// on from.
    fn flat(
        &mut self,
        ui: &egui::Ui,
        rect: Rect,
        response: &egui::Response,
        app: Beside<'_>,
        (photo, shown, compare): (&Photo, &mut Shown, Option<&mut Compare>),
    ) -> Option<(f64, Option<f64>)> {
        let painter = ui.painter_at(rect);
        let size = shown.texture.size_vec2();
        let (frame, _) = fitted(rect, size, self.flat);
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
        let flat = *flat;
        let seen = Rect::from_center_size(flat.centre, Vec2::splat(2.0 * half));
        painter.image(shown.texture.id(), frame, seen, Color32::WHITE);
        // The whole photo, most of it off screen when zoomed in.
        let (_, whole) = fitted(rect, size, flat);
        if let Some(sharp) = &mut shown.sharp {
            let drawn_px = f64::from(whole.width() * ui.pixels_per_point());
            let painter = painter.with_clip_rect(frame.intersect(rect));
            sharp.paint(
                ui,
                &painter,
                app.runtime,
                Need {
                    soft: f64::from(size.x) < drawn_px * SOFT,
                    zoomed_in: true,
                    middle: flat.centre,
                },
                |part, texture| {
                    let on_screen = |at: Pos2| whole.min + at.to_vec2() * whole.size();
                    let place = Rect::from_min_max(on_screen(part.min), on_screen(part.max));
                    place.intersects(frame).then(|| {
                        let mut mesh = egui::Mesh::with_texture(texture);
                        mesh.add_rect_with_uv(place, panorama::WHOLE, Color32::WHITE);
                        mesh
                    })
                },
            );
        }
        let gone = self.leave(ui);
        self.paint_leaving(&painter, rect, gone);
        if let Some(compare) = compare {
            split(ui, rect, photo, compare, |_, painter, compare| {
                let Some(Ok(other)) = &compare.shown else {
                    return;
                };
                painter.rect_filled(rect, 0.0, Color32::BLACK);
                let (frame, _) = fitted(rect, other.texture.size_vec2(), flat);
                let half = 0.5 / flat.zoom;
                let seen = Rect::from_center_size(flat.centre, Vec2::splat(2.0 * half));
                painter.image(other.texture.id(), frame, seen, Color32::WHITE);
            });
            return None;
        }
        let facing_deg = walk::facing(photo, shown.previous.as_ref(), shown.next.as_ref())?;
        let look = ground::flat_look(size, shown.field_deg);
        let seen = frame.intersect(rect);
        self.over(
            ui,
            response,
            app,
            photo,
            shown,
            (look, whole, seen, facing_deg),
        )
    }
}

/// Asks for the sharper pieces of a 360° photo that `look` shows, and draws those there.
fn sharpen(
    ui: &egui::Ui,
    painter: &egui::Painter,
    runtime: &globecraft_data::runtime::ServiceRuntime,
    shown: &mut Shown,
    look: Look,
    rect: Rect,
    moved: Option<Moved<'_>>,
) {
    let Some(sharp) = &mut shown.sharp else {
        return;
    };
    let mut screen_px = f64::from(rect.height() * ui.pixels_per_point()) / look.field_deg;
    if sharp.copies.is_some() {
        screen_px = screen_px.max(HEADSET_PX_PER_DEG);
    }
    let picture_px = f64::from(shown.texture.size_vec2().x) / 360.0;
    let middle = Pos2::new(
        (look.yaw_deg / 360.0 + 0.5).rem_euclid(1.0) as f32,
        (0.5 - look.pitch_deg / 180.0) as f32,
    );
    let need = Need {
        soft: picture_px < screen_px * SOFT,
        zoomed_in: look.field_deg <= WHOLE_BELOW_DEG,
        middle,
    };
    sharp.paint(ui, painter, runtime, need, |part, texture| {
        sphere(look, rect, part, texture, Color32::WHITE, moved)
    });
}

/// The photo of another day on its side of a line that can be dragged: the older one on
/// the left. `paint` draws it with a painter that keeps to that side.
fn split(
    ui: &egui::Ui,
    rect: Rect,
    photo: &Photo,
    compare: &mut Compare,
    paint: impl FnOnce(&egui::Ui, &egui::Painter, &mut Compare),
) {
    let older = compare.photo.taken_ms < photo.taken_ms;
    let at = rect.min.x + rect.width() * compare.split;
    let grip = Rect::from_x_y_ranges(
        (at - SPLIT_REACH_POINTS)..=(at + SPLIT_REACH_POINTS),
        rect.y_range(),
    );
    let response = ui
        .interact(grip, ui.id().with("photo-split"), Sense::drag())
        .on_hover_cursor(egui::CursorIcon::ResizeHorizontal);
    if let Some(pointer) = response
        .interact_pointer_pos()
        .filter(|_| response.dragged())
    {
        compare.split = ((pointer.x - rect.min.x) / rect.width().max(1.0)).clamp(0.02, 0.98);
    }
    let (left, right) = rect.split_left_right_at_x(at);
    let side = if older { left } else { right };
    paint(ui, &ui.painter_at(side), compare);
    let painter = ui.painter_at(rect);
    match &compare.shown {
        None => {
            painter.rect_filled(side, 0.0, Color32::from_black_alpha(120));
            egui::Spinner::new()
                .paint_at(ui, Rect::from_center_size(side.center(), vec2(28.0, 28.0)));
        }
        Some(Err(error)) => {
            painter.rect_filled(side, 0.0, Color32::from_black_alpha(170));
            painter.text(
                side.center(),
                egui::Align2::CENTER_CENTER,
                error,
                egui::FontId::proportional(13.0),
                Color32::WHITE,
            );
        }
        Some(Ok(_)) => {}
    }
    let line = [Pos2::new(at, rect.min.y), Pos2::new(at, rect.max.y)];
    painter.line_segment(line, Stroke::new(4.0, Color32::from_black_alpha(110)));
    painter.line_segment(line, Stroke::new(2.0, Color32::WHITE));
    let knob = Pos2::new(at, rect.center().y);
    painter.circle(
        knob,
        SPLIT_KNOB_POINTS,
        Color32::WHITE,
        Stroke::new(1.0, Color32::from_black_alpha(110)),
    );
    for side in [-1.0, 1.0] {
        let tip = knob + vec2(8.0 * side, 0.0);
        let back = vec2(-4.0 * side, 4.5);
        painter.add(Shape::line(
            vec![tip + back, tip, tip + vec2(back.x, -back.y)],
            Stroke::new(1.8, Color32::from_gray(50)),
        ));
    }
    let days = if older {
        [day(&compare.photo), day(photo)]
    } else {
        [day(photo), day(&compare.photo)]
    };
    for (text, corner, align) in [
        (
            &days[0],
            rect.left_top() + vec2(12.0, 12.0),
            egui::Align2::LEFT_TOP,
        ),
        (
            &days[1],
            rect.right_top() + vec2(-12.0, 12.0),
            egui::Align2::RIGHT_TOP,
        ),
    ] {
        let Some(text) = text else {
            continue;
        };
        let font = egui::FontId::proportional(15.0);
        let galley = painter.layout_no_wrap(text.clone(), font, Color32::WHITE);
        let pad = vec2(8.0, 4.0);
        let place = align.anchor_size(corner, galley.size() + 2.0 * pad);
        painter.rect_filled(place, 5.0, Color32::from_black_alpha(170));
        painter.galley(place.min + pad, galley, Color32::WHITE);
    }
}

/// Where a flat photo of `size` shows in `rect`: the frame it fills, and the whole of it as
/// `view` enlarges it.
fn fitted(rect: Rect, size: Vec2, view: FlatView) -> (Rect, Rect) {
    let fit = (rect.width() / size.x.max(1.0)).min(rect.height() / size.y.max(1.0));
    let frame = Rect::from_center_size(rect.center(), size * fit);
    let whole = frame.size() * view.zoom;
    let corner = frame.center() - view.centre.to_vec2() * whole;
    (frame, Rect::from_min_size(corner, whole))
}

/// What the view needs of the app beside the photo.
#[derive(Clone, Copy)]
struct Beside<'a> {
    runtime: &'a globecraft_data::runtime::ServiceRuntime,
    /// When the photo arrived (the interface's time).
    since: f64,
    /// Another photo is on its way.
    busy: bool,
    writing: Writing<'a>,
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
        self.poll_headset();
        self.receive_photo(ctx);
        self.poll_saved_photo();
        self.own_photos_window(ctx);
        self.go_on_driving(ctx);
        let preferences = self.settings.street_view;
        let units = self.distance_units();
        let has_line = self.measure.paths.paths().any(|points| points.len() >= 2);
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
        view.look_around(photo, &shown.near, &photos.current, preferences.filter);
        let writing = Writing {
            lang,
            names: preferences.names,
            units,
            target: selected.target.as_ref(),
        };
        let beside = Beside {
            runtime: &self.runtime,
            busy: stepping,
            since: *shown
                .since
                .get_or_insert_with(|| ctx.input(|input| input.time)),
            writing,
        };
        let title = if photo.source == PhotoSource::Own {
            super::own_words(shown, lang).to_owned()
        } else {
            let source = photo.source.name();
            lang.format("photo-large-title", &[("source", source.into())])
        };
        // On which street one stands.
        let title = match photos.coverage.street(photo.lat, photo.lon) {
            Some(street) => format!("{street} · {title}"),
            None => title,
        };
        let houses = (photos.houses.shared_snapshot())
            .map(|houses| houses.tiles.clone())
            .unwrap_or_default();
        let coverage = &photos.coverage;
        let facing_deg = walk::facing(photo, shown.previous.as_ref(), shown.next.as_ref());
        let places = photos.places.shared_snapshot();
        (view.surroundings).gather(photo, facing_deg, &houses, coverage, places.as_ref());
        let mut headset_went = None;
        if let Some(worn) = &mut photos.headset {
            let there = headset::There {
                photo,
                houses: &houses,
                loading: photos.houses.loading(),
                even_light: preferences.even_light,
            };
            headset_went = worn.follow(ctx, there, shown, view);
        }
        let compare = &mut selected.compare;
        let driving = selected.driving.as_ref();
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
                    outcome.walk = view.around(
                        ui,
                        rect,
                        &response,
                        beside,
                        (photo, shown, compare.as_mut()),
                    );
                } else {
                    outcome.walk = view.flat(
                        ui,
                        rect,
                        &response,
                        beside,
                        (photo, shown, compare.as_mut()),
                    );
                }
                logo::paint(ui, rect, photo);
                if let Some(gone) = driving.and_then(|driving| driving.gone()) {
                    let bar = Rect::from_min_size(
                        rect.left_bottom() - vec2(0.0, 3.0),
                        vec2(rect.width() * gone as f32, 3.0),
                    );
                    ui.painter().rect_filled(bar, 0.0, super::ROAD_COLOUR);
                }
                if photo.source != PhotoSource::Commons && compare.is_none() {
                    let bearing_deg = view.bearing_deg(photo, shown);
                    outcome.there =
                        (view.plan).show(ui, rect, photo, bearing_deg, coverage, &houses);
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
                    if compare.is_some() {
                        let stop = lang.text("cmd-photo-compare");
                        if ui.selectable_label(true, stop).clicked() {
                            outcome.run = Some(("photo.compare", json!({})));
                        }
                    } else {
                        outcome.dates = dates_menu(ui, lang, photo, selected.dates.as_ref());
                    }
                    if photo.source != PhotoSource::Commons {
                        let speed = preferences.speed;
                        let pressed = drive_buttons(ui, lang, driving.is_some(), speed, has_line);
                        outcome.run = pressed.or(outcome.run.take());
                    }
                    ui.separator();
                    for (icon, id, on) in [
                        ("label", "photo.names", preferences.names),
                        ("sun", "photo.evenLight", preferences.even_light),
                        ("measure", "photo.measure", view.measuring.is_some()),
                        ("headset", "photo.headset", photos.headset.is_some()),
                    ] {
                        if id == "photo.headset" && !globecraft_headset::POSSIBLE {
                            continue;
                        }
                        if tool(ui, icon, lang.text(help_key(id)), on) {
                            outcome.run = Some((id, json!({"on": !on})));
                        }
                    }
                    ui.separator();
                    for (icon, id) in [("copy", "photo.copyLink"), ("bookmark", "photo.keep")] {
                        if tool(ui, icon, lang.text(help_key(id)), false) {
                            outcome.run = Some((id, json!({})));
                        }
                    }
                    let save = icons::icon_button(ui, "save", lang.text(help_key("photo.save")));
                    egui::Popup::menu(&save).show(|ui| {
                        if let Some(whole) = keep::save_menu(ui, lang) {
                            outcome.run = Some(("photo.save", json!({"whole": whole})));
                        }
                    });
                    icons::icon_button(
                        ui,
                        "help",
                        lang.text(if photo.panorama {
                            "photo-look-around-help"
                        } else {
                            "photo-flat-help"
                        }),
                    );
                    let mut credit = Vec::new();
                    if photo.source == PhotoSource::Own {
                        credit.push(super::own_words(shown, lang).to_owned());
                    } else {
                        credit.extend(shown.author.clone());
                        credit.push(shown.licence.clone());
                    }
                    ui.add(
                        egui::Label::new(egui::RichText::new(credit.join(" · ")).weak()).truncate(),
                    );
                });
                outcome
            });
        let mut outcome = outcome.unwrap_or_default();
        if !stepping && !ctx.egui_wants_keyboard_input() {
            let bearing_deg = view.bearing_deg(photo, shown);
            ctx.input_mut(|input| {
                let mut pressed = |key| input.consume_key(egui::Modifiers::NONE, key);
                if pressed(egui::Key::ArrowRight) && shown.next.is_some() {
                    outcome.step = Some("next");
                } else if pressed(egui::Key::ArrowLeft) && shown.previous.is_some() {
                    outcome.step = Some("previous");
                } else if let Some(bearing_deg) = bearing_deg {
                    if pressed(egui::Key::Space) {
                        outcome.run = Some(("photo.drive", json!({})));
                    } else if pressed(egui::Key::ArrowUp) {
                        outcome.walk = Some((bearing_deg, None));
                    } else if pressed(egui::Key::ArrowDown) {
                        outcome.walk = Some((bearing_deg + 180.0, None));
                    }
                }
            });
        }
        if !stepping && let Some(bearing_deg) = headset_went {
            outcome.walk = Some((bearing_deg, None));
        }
        if !open {
            selected.large = false;
        }
        if let Some((id, params)) = outcome.run {
            self.run_reporting(id, params);
        } else if let Some((lat, lon)) = outcome.there {
            self.run_reporting("photo.near", json!({"lat": lat, "lon": lon}));
        } else if let Some(direction) = outcome.step {
            self.run_reporting("photo.step", json!({"direction": direction}));
        } else if let Some((bearing_deg, metres)) = outcome.walk {
            let mut way = json!({"bearing_deg": bearing_deg.rem_euclid(360.0)});
            if let Some(metres) = metres {
                way["metres"] = metres.into();
            }
            self.run_reporting("photo.walk", way);
        } else if let Some(picked) = outcome.dates {
            let (id, asked) = match picked {
                Picked::List => ("photo.date", json!({})),
                Picked::Day(date) => ("photo.date", json!({"date": date})),
                Picked::Beside(date) => ("photo.compare", json!({"date": date})),
            };
            self.run_reporting(id, asked);
        }
    }
}

/// An icon button that stays lit while it is `on`; whether it was pressed.
fn tool(ui: &mut egui::Ui, icon: &str, help: &str, on: bool) -> bool {
    let response = icons::icon_button(ui, icon, help);
    if on {
        let accent = crate::app::ui::theme::Tokens::get(ui.ctx()).accent;
        let edge = Stroke::new(1.5, accent);
        ui.painter()
            .rect_stroke(response.rect, 4.0, edge, egui::StrokeKind::Inside);
    }
    response.clicked()
}

/// ▶ to drive along, and while it does ⏸ with slower and faster; the ruler's line, when
/// there is one, to drive along that.
fn drive_buttons(
    ui: &mut egui::Ui,
    lang: globecraft_core::language::Lang,
    driving: bool,
    speed: u8,
    has_line: bool,
) -> Option<(&'static str, serde_json::Value)> {
    let mut pressed = None;
    let help = if driving {
        lang.text("photo-drive-stop")
    } else {
        lang.text(help_key("photo.drive"))
    };
    let icon = if driving { "time_pause" } else { "run" };
    if icons::icon_button(ui, icon, help).clicked() {
        pressed = Some(("photo.drive", json!({"on": !driving})));
    }
    if driving {
        for (text, name, to, there) in [
            (
                "−",
                "photo-drive-slower",
                speed.saturating_sub(1),
                speed > 1,
            ),
            ("+", "photo-drive-faster", speed + 1, speed < 3),
        ] {
            let name = lang.text(name);
            let button = ui
                .add_enabled(there, egui::Button::new(text))
                .on_hover_text(name);
            crate::app::ui::widgets::name_widget(&button, name);
            if button.clicked() {
                pressed = Some(("photo.drive", json!({"speed": to})));
            }
        }
    } else if has_line {
        let name = lang.text("photo-drive-line");
        if icons::icon_button(ui, "shape", name).clicked() {
            pressed = Some(("photo.drive", json!({"line": true})));
        }
    }
    pressed
}
