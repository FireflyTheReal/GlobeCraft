//! Street-level photos (D4, Julien 2026-11-29): where photos were taken, as markers on
//! the ground close up, and the picked photo in the side pane with who took it, its
//! licence and a link to its service's page.
use super::App;
use super::here::Card;
use eframe::egui::{self, Color32, Pos2, Rect, Sense, Stroke, Vec2, vec2};
use globecraft_core::commands::PhotoCommand;
use globecraft_core::commands::params::SelectPhoto;
use globecraft_core::held::Held;
use globecraft_core::layers::MapLayer;
use globecraft_data::street_photos::{Photo, PhotoPick, PhotoSnapshot, PhotoSource, PhotoTiles};
use globecraft_render::panorama::{self, Look};
use globecraft_render::street_photos::{PhotoMarker, marker_at, markers, paths};
use serde_json::{Value, json};
use std::sync::Arc;

/// A marker's radius, and how far from it a click still picks it (points).
const MARKER_RADIUS_POINTS: f32 = 4.5;
const PICK_RADIUS_POINTS: f32 = 10.0;
/// How far the line showing the way the camera looked reaches (points).
const HEADING_POINTS: f32 = 10.0;
/// The picked photo's ring (points).
const PICKED_RING_POINTS: f32 = 8.0;
/// Each service's colour.
const PANORAMAX_COLOUR: Color32 = Color32::from_rgb(255, 170, 40);
const MAPILLARY_COLOUR: Color32 = Color32::from_rgb(5, 203, 99);
const OUTLINE: Color32 = Color32::from_rgb(30, 30, 30);
/// The lines photos were taken along, where a tile is too dense to hold them: width
/// (points) and how much of the service's colour shows.
const PATH_WIDTH_POINTS: f32 = 2.0;
const PATH_OPACITY: f32 = 0.6;
/// The large view: its size at first and at least, the line under the picture, and how
/// far a scroll zooms (per point scrolled) and how far in a flat photo zooms.
const LARGE_HEIGHT_POINTS: f32 = 560.0;
const LARGE_MIN_SIZE: Vec2 = vec2(420.0, 320.0);
const LARGE_FOOTER_POINTS: f32 = 30.0;
const ZOOM_PER_POINT: f64 = 0.003;
const MAX_FLAT_ZOOM: f32 = 8.0;

/// The photo tiles, the markers last drawn, and the picked photo.
#[derive(Default)]
pub(super) struct StreetPhotoState {
    pub(super) tiles: PhotoTiles,
    pub(super) current: Vec<Arc<PhotoSnapshot>>,
    markers: Vec<PhotoMarker>,
    /// Lines of dense tiles on screen, each with its opacity.
    paths: Vec<(Vec<Pos2>, f32)>,
    /// What the markers were placed for: they are placed again only when it changes.
    placed_for: Option<Placed>,
    /// The markers were placed while tiles faded: their opacity is not final.
    placed_fading: bool,
    pub(super) selected: Option<SelectedPhoto>,
}

/// The view, the tiles and the relief markers were placed for.
#[derive(PartialEq)]
struct Placed {
    basis: globecraft_core::camera::Basis,
    rect: Rect,
    /// The snapshots: a new snapshot is a new set of tiles.
    snapshots: Vec<Held<PhotoSnapshot>>,
    ground: Option<globecraft_render::overlays::OverlayGround>,
    /// The frame's drawn ground they were hidden by.
    depth: Option<Held<globecraft_render::overlays::DepthMap>>,
}

/// The photo shown in the side pane.
pub(super) struct SelectedPhoto {
    photo: Photo,
    pick: PhotoPick,
    /// What arrived last: while a neighbour loads, the photo stepped from.
    shown: Option<Result<Shown, String>>,
    /// A neighbour stepped to is on its way.
    stepping: bool,
    /// The large view is open, and where it looks.
    large: bool,
    look: Look,
    flat: FlatView,
}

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

#[cfg(test)]
impl StreetPhotoState {
    /// `photo` shown large with `picture`, as if it had arrived (screenshots).
    pub(super) fn show_large(
        &mut self,
        ctx: &egui::Context,
        photo: Photo,
        picture: egui::ColorImage,
    ) {
        let texture = ctx.load_texture("street-photo-sample", picture, Default::default());
        self.selected = Some(SelectedPhoto {
            photo,
            pick: PhotoPick::default(),
            shown: Some(Ok(Shown {
                texture,
                author: Some("Sample".into()),
                licence: "CC0".into(),
                heading_deg: None,
                previous: None,
                next: None,
            })),
            stepping: false,
            large: true,
            look: Look::default(),
            flat: FlatView::default(),
        });
    }
}

/// A photo that arrived: its picture on the GPU, and what its service says of it.
struct Shown {
    texture: egui::TextureHandle,
    author: Option<String>,
    licence: String,
    /// The way its camera looked, and the photos before and after it.
    heading_deg: Option<f32>,
    previous: Option<Photo>,
    next: Option<Photo>,
}

impl StreetPhotoState {
    /// Loads the tiles around the view while the layer shows.
    pub(super) fn update(
        &mut self,
        runtime: &globecraft_data::runtime::ServiceRuntime,
        ctx: &egui::Context,
        enabled: bool,
        view: globecraft_data::ViewQuery,
    ) {
        let wake = {
            let ctx = ctx.clone();
            move || ctx.request_repaint()
        };
        self.tiles.update(runtime, enabled, view, wake);
        self.current = if enabled {
            self.tiles.shared_snapshots()
        } else {
            Vec::new()
        };
        let now = std::time::Instant::now();
        if self.current.iter().any(|snapshot| snapshot.fading(now)) {
            ctx.request_repaint();
        }
    }
}

fn colour(source: PhotoSource) -> Color32 {
    match source {
        PhotoSource::Panoramax => PANORAMAX_COLOUR,
        PhotoSource::Mapillary => MAPILLARY_COLOUR,
    }
}

fn source_code(source: PhotoSource) -> &'static str {
    match source {
        PhotoSource::Panoramax => "panoramax",
        PhotoSource::Mapillary => "mapillary",
    }
}

impl App {
    /// Whether the photo markers show now.
    fn street_photos_shown(&self) -> bool {
        self.layer(MapLayer::StreetPhotos)
            && self.cam.alt <= globecraft_data::street_photos::MAX_ALTITUDE_KM
            && self.explorer.on_earth()
            && !self.flat_earth.open
    }

    /// The markers of the photos around the view; the picked one ringed.
    pub(super) fn paint_street_photos(
        &mut self,
        painter: &egui::Painter,
        basis: &globecraft_core::camera::Basis,
        rect: Rect,
    ) {
        if !self.street_photos_shown() {
            self.map_data.photos.markers.clear();
            self.map_data.photos.paths.clear();
            self.map_data.photos.placed_for = None;
            return;
        }
        let source = self.ground_source();
        let depth = self.frame.renderer.depth_for(basis, rect);
        let now = std::time::Instant::now();
        let photos = &mut self.map_data.photos;
        let placed = Placed {
            basis: *basis,
            rect,
            snapshots: photos.current.iter().map(Held::of).collect(),
            ground: source.ground(),
            depth: depth.as_ref().map(Held::of),
        };
        let fading = photos.current.iter().any(|snapshot| snapshot.fading(now));
        if fading || photos.placed_fading || photos.placed_for.as_ref() != Some(&placed) {
            let heights = source.heights();
            let ground = heights
                .as_ref()
                .map(|heights| heights as &dyn globecraft_render::overlays::Ground);
            let visibility = globecraft_render::overlays::TerrainVisibility::new(basis, ground)
                .map(|visibility| visibility.with_depth(depth.as_deref(), rect));
            photos.markers = markers(
                basis,
                rect,
                ground,
                visibility.as_ref(),
                &photos.current,
                now,
            );
            photos.paths = paths(basis, rect, ground, &photos.current, now);
            photos.placed_for = Some(placed);
            photos.placed_fading = fading;
        }
        let scale = self.settings.map_scale;
        // Dense Panoramax tiles: where its photos are, until the finest tiles show them.
        for (path, opacity) in &photos.paths {
            let colour = PANORAMAX_COLOUR.gamma_multiply(PATH_OPACITY * opacity);
            painter.add(egui::Shape::line(
                path.clone(),
                Stroke::new(PATH_WIDTH_POINTS * scale, colour),
            ));
        }
        let picked = photos.selected.as_ref().map(|selected| &selected.photo);
        for marker in &photos.markers {
            let fill = colour(marker.photo.source).gamma_multiply(marker.opacity);
            let outline = OUTLINE.gamma_multiply(marker.opacity);
            if let Some(heading) = marker.heading {
                painter.line_segment(
                    [marker.at, marker.at + heading * HEADING_POINTS * scale],
                    Stroke::new(2.0 * scale, fill),
                );
            }
            painter.circle(
                marker.at,
                MARKER_RADIUS_POINTS * scale,
                fill,
                Stroke::new(1.0 * scale, outline),
            );
            if marker.photo.panorama {
                // A 360° photo: a ring around it.
                painter.circle_stroke(
                    marker.at,
                    (MARKER_RADIUS_POINTS + 2.0) * scale,
                    Stroke::new(1.2 * scale, fill),
                );
            }
            if picked.is_some_and(|photo| {
                photo.source == marker.photo.source && photo.id == marker.photo.id
            }) {
                painter.circle_stroke(
                    marker.at,
                    PICKED_RING_POINTS * scale,
                    Stroke::new(2.0 * scale, Color32::WHITE),
                );
            }
        }
    }

    /// The photo marker under `pointer`, when the markers show.
    pub(super) fn street_photo_at(&self, pointer: Pos2) -> Option<&Photo> {
        if !self.street_photos_shown() {
            return None;
        }
        marker_at(
            &self.map_data.photos.markers,
            pointer,
            PICK_RADIUS_POINTS * self.settings.map_scale,
        )
        .map(|marker| &marker.photo)
    }

    pub(super) fn run_photo(&mut self, command: PhotoCommand) -> Result<Value, String> {
        match command {
            PhotoCommand::Select(SelectPhoto { source, id }) => {
                let source = match source.to_ascii_lowercase().as_str() {
                    "panoramax" => PhotoSource::Panoramax,
                    "mapillary" => PhotoSource::Mapillary,
                    _ => return Err("source: panoramax or mapillary".into()),
                };
                // Only a photo around the view: its place and time come from its tile.
                let photo = self
                    .map_data
                    .photos
                    .current
                    .iter()
                    .flat_map(|snapshot| &snapshot.tiles)
                    .flat_map(|tile| &tile.photos)
                    .find(|photo| photo.source == source && *photo.id == *id)
                    .cloned()
                    .ok_or("no such photo around the view (Layers → Street-level photos)")?;
                let page = photo.page();
                self.close_other_cards(Card::Photo);
                let ctx = self.ctx.clone();
                self.map_data.photos.selected = Some(SelectedPhoto {
                    pick: PhotoPick::start(&self.runtime, photo.clone(), move || {
                        ctx.request_repaint()
                    }),
                    photo,
                    shown: None,
                    stepping: false,
                    large: false,
                    look: Look::default(),
                    flat: FlatView::default(),
                });
                Ok(json!({"source": source_code(source), "id": id, "page": page}))
            }
            PhotoCommand::Step(step) => {
                let forward = match step.direction.as_str() {
                    "next" => true,
                    "previous" => false,
                    _ => return Err("direction: next or previous".into()),
                };
                let selected = self
                    .map_data
                    .photos
                    .selected
                    .as_mut()
                    .ok_or("no photo is shown (photo.select)")?;
                let Some(Ok(shown)) = &selected.shown else {
                    return Err("the photo is still loading".into());
                };
                let photo = if forward {
                    shown.next.clone()
                } else {
                    shown.previous.clone()
                }
                .filter(|_| !selected.stepping)
                .ok_or("no photo that way")?;
                let ctx = self.ctx.clone();
                selected.pick =
                    PhotoPick::start(&self.runtime, photo.clone(), move || ctx.request_repaint());
                selected.stepping = true;
                Ok(
                    json!({"source": source_code(photo.source), "id": *photo.id, "page": photo.page()}),
                )
            }
            PhotoCommand::Clear => {
                self.map_data.photos.selected = None;
                Ok(Value::Null)
            }
            PhotoCommand::Large(switch) => {
                let selected = self
                    .map_data
                    .photos
                    .selected
                    .as_mut()
                    .ok_or("no photo is shown (photo.select)")?;
                selected.large = switch.on.unwrap_or(!selected.large);
                Ok(json!({"on": selected.large}))
            }
        }
    }

    /// Takes the picked photo once it has arrived. One stepped to takes the place of
    /// the photo before it, looks the same way, and the camera goes along.
    pub(super) fn receive_photo(&mut self, ctx: &egui::Context) {
        let Some(selected) = &mut self.map_data.photos.selected else {
            return;
        };
        if let Some(arrived) = selected.pick.take() {
            let stepped = std::mem::take(&mut selected.stepping);
            if let Ok(details) = &arrived {
                let before = match &selected.shown {
                    Some(Ok(shown)) => shown.heading_deg,
                    _ => None,
                };
                if stepped {
                    if let (Some(from), Some(to)) = (before, details.photo.heading_deg) {
                        selected.look = selected
                            .look
                            .in_photo_facing(f64::from(from), f64::from(to));
                    }
                    selected.flat = FlatView::default();
                    self.motion.fly = None;
                    (self.cam.lat, self.cam.lon) = (details.photo.lat, details.photo.lon);
                }
                selected.photo = details.photo.clone();
            }
            selected.shown = Some(match arrived {
                Ok(details) => {
                    let picture = details.picture;
                    let image = egui::ColorImage::from_rgba_unmultiplied(
                        [picture.width as usize, picture.height as usize],
                        &picture.rgba,
                    );
                    Ok(Shown {
                        texture: ctx.load_texture(
                            "street-photo",
                            image,
                            egui::TextureOptions::LINEAR,
                        ),
                        author: details.author,
                        licence: details.licence,
                        heading_deg: details.photo.heading_deg,
                        previous: details.previous,
                        next: details.next,
                    })
                }
                Err(error) => Err(error.to_string()),
            });
        }
    }

    /// The picked photo in the side pane.
    pub(super) fn photo_details(&mut self, ui: &mut egui::Ui) {
        let lang = self.lang;
        self.receive_photo(ui.ctx());
        let mut step = None;
        let Some(selected) = &mut self.map_data.photos.selected else {
            return;
        };
        let photo = selected.photo.clone();
        let mut open_large = false;
        match &selected.shown {
            None => {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(lang.text("photo-loading"));
                });
            }
            Some(Err(error)) => {
                ui.colored_label(
                    ui.visuals().error_fg_color,
                    lang.format("photo-error", &[("error", error.clone().into())]),
                );
            }
            Some(Ok(shown)) => {
                let size = shown.texture.size_vec2();
                let width = ui.available_width().min(size.x);
                let picture = ui
                    .add(
                        egui::Image::new(&shown.texture)
                            .fit_to_exact_size(egui::vec2(width, width * size.y / size.x.max(1.0)))
                            .sense(Sense::click()),
                    )
                    .on_hover_cursor(egui::CursorIcon::ZoomIn);
                let label = if photo.panorama {
                    "photo-look-around"
                } else {
                    "photo-open-large"
                };
                if picture.clicked() || ui.button(lang.text(label)).clicked() {
                    open_large = true;
                }
                ui.horizontal(|ui| {
                    step = step_buttons(ui, lang, shown, selected.stepping);
                });
                if let Some(author) = &shown.author {
                    ui.label(lang.format("photo-author", &[("author", author.clone().into())]));
                }
                ui.label(lang.format(
                    "photo-licence",
                    &[
                        ("licence", shown.licence.clone().into()),
                        ("source", photo.source.name().into()),
                    ],
                ));
            }
        }
        if let Some(ms) = photo.taken_ms
            && let Some(taken) = chrono::DateTime::from_timestamp_millis(ms)
        {
            ui.label(lang.format(
                "photo-taken",
                &[("date", taken.date_naive().to_string().into())],
            ));
        }
        if ui
            .button(lang.format("photo-open-page", &[("source", photo.source.name().into())]))
            .clicked()
        {
            ui.ctx().open_url(egui::OpenUrl::new_tab(photo.page()));
        }
        if open_large {
            self.run_reporting("photo.large", json!({"on": true}));
        }
        if let Some(direction) = step {
            self.run_reporting("photo.step", json!({"direction": direction}));
        }
    }

    /// The picked photo large over the globe: a 360° photo to look around in (drag,
    /// scroll), a flat one to zoom into.
    pub(super) fn photo_window(&mut self, ctx: &egui::Context) {
        let lang = self.lang;
        self.receive_photo(ctx);
        let mut step = None;
        let Some(selected) = &mut self.map_data.photos.selected else {
            return;
        };
        if !selected.large {
            return;
        }
        let Some(Ok(shown)) = &selected.shown else {
            return;
        };
        let photo = &selected.photo;
        let stepping = selected.stepping;
        let (look, flat) = (&mut selected.look, &mut selected.flat);
        let title = lang.format(
            "photo-large-title",
            &[("source", photo.source.name().into())],
        );
        let (open, _) = super::ui::surface::Surface::dialog(
            "street_photo_large",
            &title,
            super::ui::surface::Width::Large,
        )
        .height(LARGE_HEIGHT_POINTS)
        .resizable(LARGE_MIN_SIZE)
        .show(ctx, lang, |ui| {
            let size = ui.available_size() - vec2(0.0, LARGE_FOOTER_POINTS);
            let (rect, response) =
                ui.allocate_exact_size(size.max(vec2(1.0, 1.0)), Sense::click_and_drag());
            let painter = ui.painter_at(rect);
            painter.rect_filled(rect, 0.0, Color32::BLACK);
            let scroll = if response.hovered() {
                ui.input(|input| input.smooth_scroll_delta.y)
            } else {
                0.0
            };
            let zoom = (f64::from(scroll) * ZOOM_PER_POINT).exp();
            if photo.panorama {
                if response.dragged() {
                    let moved = response.drag_delta();
                    *look = look.dragged(moved.x, moved.y, rect.height());
                }
                *look = look.zoomed(zoom);
                let (corners, triangles) = panorama::mesh(*look, rect);
                let mut mesh = egui::Mesh::with_texture(shown.texture.id());
                mesh.vertices = corners
                    .into_iter()
                    .map(|(pos, uv)| egui::epaint::Vertex {
                        pos,
                        uv: Pos2::new(uv[0], uv[1]),
                        color: Color32::WHITE,
                    })
                    .collect();
                mesh.indices = triangles;
                painter.add(egui::Shape::mesh(mesh));
            } else {
                flat.show(&painter, rect, &response, zoom as f32, &shown.texture);
            }
            ui.horizontal(|ui| {
                step = step_buttons(ui, lang, shown, stepping);
                ui.weak(lang.text(if photo.panorama {
                    "photo-look-around-help"
                } else {
                    "photo-zoom-help"
                }));
                let mut credit = Vec::new();
                if let Some(author) = &shown.author {
                    credit.push(author.clone());
                }
                credit.push(shown.licence.clone());
                ui.weak(credit.join(" · "));
            });
        });
        if step.is_none() && !stepping && !ctx.egui_wants_keyboard_input() {
            step = ctx.input_mut(|input| {
                let mut pressed = |key| input.consume_key(egui::Modifiers::NONE, key);
                if pressed(egui::Key::ArrowRight) && shown.next.is_some() {
                    Some("next")
                } else if pressed(egui::Key::ArrowLeft) && shown.previous.is_some() {
                    Some("previous")
                } else {
                    None
                }
            });
        }
        if !open {
            selected.large = false;
        }
        if let Some(direction) = step {
            self.run_reporting("photo.step", json!({"direction": direction}));
        }
    }
}

/// ◀ and ▶ to the photos before and after the one shown, where there are any; which
/// was pressed (`photo.step`'s direction).
fn step_buttons(
    ui: &mut egui::Ui,
    lang: globecraft_core::language::Lang,
    shown: &Shown,
    stepping: bool,
) -> Option<&'static str> {
    let mut pressed = None;
    if shown.previous.is_none() && shown.next.is_none() {
        return None;
    }
    for (symbol, name, direction, there) in [
        ("◀", "photo-previous", "previous", shown.previous.is_some()),
        ("▶", "photo-next", "next", shown.next.is_some()),
    ] {
        let button = ui
            .add_enabled(there && !stepping, egui::Button::new(symbol))
            .on_hover_text(lang.text(name));
        super::ui::widgets::name_widget(&button, lang.text(name));
        if button.clicked() {
            pressed = Some(direction);
        }
    }
    if stepping {
        ui.spinner();
    }
    pressed
}

impl FlatView {
    /// The photo fitted to `rect`, zoomed by scrolling and moved by dragging.
    fn show(
        &mut self,
        painter: &egui::Painter,
        rect: Rect,
        response: &egui::Response,
        zoom: f32,
        texture: &egui::TextureHandle,
    ) {
        let size = texture.size_vec2();
        let fit = (rect.width() / size.x.max(1.0)).min(rect.height() / size.y.max(1.0));
        let shown = Rect::from_center_size(rect.center(), size * fit);
        self.zoom = (self.zoom * zoom).clamp(1.0, MAX_FLAT_ZOOM);
        if response.dragged() {
            let moved = response.drag_delta() / shown.size() / self.zoom;
            self.centre -= moved;
        }
        // The part shown stays inside the photo.
        let half = 0.5 / self.zoom;
        self.centre = Pos2::new(
            self.centre.x.clamp(half, 1.0 - half),
            self.centre.y.clamp(half, 1.0 - half),
        );
        let part = Rect::from_center_size(self.centre, Vec2::splat(2.0 * half));
        painter.image(texture.id(), shown, part, Color32::WHITE);
    }
}
