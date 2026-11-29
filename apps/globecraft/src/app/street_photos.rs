//! Street-level photos (D4, Julien 2026-11-29): where photos were taken, as markers on
//! the ground close up, and the picked photo in the side pane with who took it, its
//! licence and a link to its service's page.
use super::App;
use super::here::Card;
use eframe::egui::{self, Color32, Pos2, Rect, Stroke};
use globecraft_core::commands::PhotoCommand;
use globecraft_core::commands::params::SelectPhoto;
use globecraft_core::layers::MapLayer;
use globecraft_data::street_photos::{Photo, PhotoPick, PhotoSnapshot, PhotoSource, PhotoTiles};
use globecraft_render::street_photos::{PhotoMarker, marker_at, markers};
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

/// The photo tiles, the markers last drawn, and the picked photo.
#[derive(Default)]
pub(super) struct StreetPhotoState {
    pub(super) tiles: PhotoTiles,
    pub(super) current: Vec<Arc<PhotoSnapshot>>,
    markers: Vec<PhotoMarker>,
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
    /// The snapshots, by address: a new snapshot is a new set of tiles.
    snapshots: Vec<usize>,
    ground: Option<globecraft_render::overlays::OverlayGround>,
}

/// The photo shown in the side pane.
pub(super) struct SelectedPhoto {
    photo: Photo,
    pick: PhotoPick,
    shown: Option<Result<Shown, String>>,
}

/// A photo that arrived: its picture on the GPU, and what its service says of it.
struct Shown {
    texture: egui::TextureHandle,
    author: Option<String>,
    licence: String,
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
            self.map_data.photos.placed_for = None;
            return;
        }
        let source = self.ground_source();
        let now = std::time::Instant::now();
        let photos = &mut self.map_data.photos;
        let placed = Placed {
            basis: *basis,
            rect,
            snapshots: photos
                .current
                .iter()
                .map(|snapshot| Arc::as_ptr(snapshot) as usize)
                .collect(),
            ground: source.ground(),
        };
        let fading = photos.current.iter().any(|snapshot| snapshot.fading(now));
        if fading || photos.placed_fading || photos.placed_for.as_ref() != Some(&placed) {
            let heights = source.heights();
            let ground = heights
                .as_ref()
                .map(|heights| heights as &dyn globecraft_render::overlays::Ground);
            photos.markers = markers(basis, rect, ground, &photos.current, now);
            photos.placed_for = Some(placed);
            photos.placed_fading = fading;
        }
        let scale = self.settings.map_scale;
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
                });
                Ok(json!({"source": source_code(source), "id": id, "page": page}))
            }
            PhotoCommand::Clear => {
                self.map_data.photos.selected = None;
                Ok(Value::Null)
            }
        }
    }

    /// The picked photo in the side pane.
    pub(super) fn photo_details(&mut self, ui: &mut egui::Ui) {
        let lang = self.lang;
        let Some(selected) = &mut self.map_data.photos.selected else {
            return;
        };
        if let Some(arrived) = selected.pick.take() {
            selected.shown = Some(match arrived {
                Ok(details) => {
                    let picture = details.picture;
                    let image = egui::ColorImage::from_rgba_unmultiplied(
                        [picture.width as usize, picture.height as usize],
                        &picture.rgba,
                    );
                    Ok(Shown {
                        texture: ui.ctx().load_texture(
                            "street-photo",
                            image,
                            egui::TextureOptions::LINEAR,
                        ),
                        author: details.author,
                        licence: details.licence,
                    })
                }
                Err(error) => Err(error.to_string()),
            });
        }
        let photo = selected.photo.clone();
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
                ui.add(
                    egui::Image::new(&shown.texture)
                        .fit_to_exact_size(egui::vec2(width, width * size.y / size.x.max(1.0))),
                );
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
        if photo.panorama {
            ui.weak(lang.text("photo-panorama-help"));
        }
        if ui
            .button(lang.format("photo-open-page", &[("source", photo.source.name().into())]))
            .clicked()
        {
            ui.ctx().open_url(egui::OpenUrl::new_tab(photo.page()));
        }
    }
}
