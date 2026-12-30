//! The figure under the navigator: dragged onto the map it stands in the street, and
//! the photo nearest to it opens. While it is held the map shows where photos are.
//! `photo.near` does the same for any place.
use super::SelectedPhoto;
use crate::app::App;
use crate::app::here::Card;
use eframe::egui::{self, Color32, Pos2, Rect, Sense, Stroke, Vec2};
use globecraft_core::layers::MapLayer;
use globecraft_data::street_photos::near::{self, NearPick, Wish};
use globecraft_data::street_photos::{Photo, PhotoSource};
use serde_json::{Value, json};

/// The figure's button (points).
const BUTTON_RADIUS_POINTS: f32 = 13.0;
/// The figure in the button and under the pointer (points high).
const FIGURE_POINTS: f32 = 18.0;
const HELD_FIGURE_POINTS: f32 = 38.0;
/// Let go this near its button it goes back (points).
const BACK_POINTS: f32 = 30.0;
/// It snaps to a photo's marker this near (points).
const SNAP_POINTS: f32 = 45.0;
/// A photo of the tiles in memory this near the place needs no question to the services
/// (metres).
const KNOWN_WITHIN_M: f64 = 40.0;
/// The camera comes down to this height over the photo (km), where its street's photos
/// are read.
pub(super) const LANDING_ALTITUDE_KM: f64 = 0.12;
/// The ring around the photo it would open.
const FOUND_COLOUR: Color32 = Color32::from_rgb(50, 130, 245);

/// A standing person, `height` points high, its feet at `foot`.
fn paint_figure(painter: &egui::Painter, foot: Pos2, height: f32, fill: Color32, edge: Color32) {
    let at = |x: f32, y: f32| foot + Vec2::new(x, y) * height;
    let head = at(0.0, -0.86);
    // Arms, body and legs as thick lines with round ends, first the edge around them.
    for (grow, colour) in [(0.05, edge), (0.0, fill)] {
        let limb = |from: Pos2, to: Pos2, width: f32| {
            let width = (width + 2.0 * grow) * height;
            painter.line_segment([from, to], Stroke::new(width, colour));
            painter.circle_filled(from, width / 2.0, colour);
            painter.circle_filled(to, width / 2.0, colour);
        };
        limb(at(-0.08, -0.38), at(-0.09, -0.06), 0.12);
        limb(at(0.08, -0.38), at(0.09, -0.06), 0.12);
        limb(at(-0.2, -0.58), at(-0.23, -0.34), 0.09);
        limb(at(0.2, -0.58), at(0.23, -0.34), 0.09);
        limb(at(-0.1, -0.6), at(0.1, -0.6), 0.16);
        limb(at(0.0, -0.58), at(0.0, -0.4), 0.27);
        painter.circle_filled(head, (0.13 + grow) * height, colour);
    }
}

impl App {
    /// Whether street-level photos can be looked for on the globe shown.
    fn street_view_offered(&self) -> bool {
        Self::offers(MapLayer::StreetPhotos)
            && self.explorer.on_earth()
            && !self.flat_earth.open
            && !self.settings.offline
    }

    /// The figure's button at `centre`, `scale` times its size, and the figure while it
    /// is dragged over the globe in `viewport`.
    pub(in crate::app) fn street_figure(
        &mut self,
        ui: &egui::Ui,
        viewport: Rect,
        centre: Pos2,
        scale: f32,
    ) {
        if !self.street_view_offered() {
            self.map_data.photos.figure = None;
            return;
        }
        let radius = BUTTON_RADIUS_POINTS * scale;
        let place = Rect::from_center_size(centre, Vec2::splat(2.0 * radius));
        let id = ui.id().with("street-figure");
        let response = ui.interact(place, id, Sense::click_and_drag());
        let held = response
            .dragged()
            .then(|| response.interact_pointer_pos())
            .flatten();
        let let_go = response
            .drag_stopped()
            .then(|| response.interact_pointer_pos())
            .flatten()
            .filter(|at| viewport.contains(*at) && at.distance(centre) > BACK_POINTS);
        self.map_data.photos.figure = held;

        let t = crate::app::ui::theme::Tokens::get(ui.ctx());
        let painter = ui.painter_at(viewport);
        let fill = if response.hovered() {
            t.hover
        } else {
            t.ribbon.gamma_multiply(0.94)
        };
        painter.circle_filled(centre, radius, fill);
        painter.circle_stroke(centre, radius, Stroke::new(1.0, t.border_strong));
        let foot = |centre: Pos2, height: f32| centre + Vec2::new(0.0, height / 2.0);
        if held.is_none() {
            let height = FIGURE_POINTS * scale;
            paint_figure(
                &painter,
                foot(centre, height),
                height,
                t.accent,
                Color32::TRANSPARENT,
            );
        }
        let label = self.lang.text("street-figure-tooltip");
        response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, label));
        if let Some(at) = held {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
            let over = self.photo_under(at).map(|(marker, _)| marker);
            let painter = ui
                .ctx()
                .layer_painter(egui::LayerId::new(egui::Order::Tooltip, id.with("held")));
            if let Some(marker) = over {
                painter.circle_stroke(marker, 9.0, Stroke::new(3.0, FOUND_COLOUR));
            }
            paint_figure(
                &painter,
                over.unwrap_or(at),
                HELD_FIGURE_POINTS,
                t.accent,
                Color32::WHITE,
            );
            return;
        }
        if response.clicked() {
            self.run_reporting(
                "layer.show",
                json!({"layer": MapLayer::StreetPhotos.code()}),
            );
        }
        if let Some(at) = let_go {
            let photo = self.photo_under(at).map(|(_, photo)| photo);
            let place = photo
                .map(|photo| (photo.lat, photo.lon))
                .or_else(|| self.place_under(viewport, at));
            if let Some((lat, lon)) = place {
                self.run_reporting("photo.near", json!({"lat": lat, "lon": lon}));
            }
        }
        response.on_hover_text(label);
    }

    /// The photo whose marker the figure snaps to at `at`, and where that is on screen.
    fn photo_under(&self, at: Pos2) -> Option<(Pos2, Photo)> {
        // One stands in the street, not in a photo of a place.
        let markers: Vec<_> = (self.map_data.photos.markers.iter())
            .filter(|marker| marker.photo.source != PhotoSource::Commons)
            .cloned()
            .collect();
        let markers = &markers;
        let round: Vec<_> = (markers.iter())
            .filter(|marker| marker.photo.panorama)
            .cloned()
            .collect();
        globecraft_render::street_photos::marker_at(&round, at, SNAP_POINTS)
            .or_else(|| globecraft_render::street_photos::marker_at(markers, at, SNAP_POINTS))
            .map(|marker| (marker.at, marker.photo.clone()))
    }

    /// `photo.near`: opens the street-level photo nearest to a place. One in memory at
    /// once; else the services are asked, and `poll_landing` goes on.
    /// `photo.lookAt` for one that shows a place.
    pub(super) fn photo_near(&mut self, wish: Wish) -> Result<Value, String> {
        let (lat, lon) = wish.place;
        self.map_data.photos.landing_drive = None;
        globecraft_core::coordinates::validate_coordinates(lat, lon)
            .map_err(|error| error.to_string())?;
        if !self.street_view_offered() {
            return Err("street-level photos show on the Earth, online".into());
        }
        let here = Photo {
            source: PhotoSource::Panoramax,
            id: "".into(),
            lat,
            lon,
            heading_deg: None,
            panorama: true,
            taken_ms: None,
        };
        let known = self.photos_around(&here).into_iter().filter(|photo| {
            globecraft_core::math::haversine_km((lat, lon), (photo.lat, photo.lon)) * 1000.0
                <= KNOWN_WITHIN_M
        });
        if let Some(photo) = near::best(&wish, known) {
            return Ok(self.land_on(photo));
        }
        let ctx = self.ctx.clone();
        self.map_data.photos.landing = Some(NearPick::start(&self.runtime, wish, move || {
            ctx.request_repaint()
        }));
        self.status = self.lang.text("street-looking").into();
        Ok(json!({"looking": true}))
    }

    /// Goes on with a search for the nearest photo once it is answered.
    pub(super) fn poll_landing(&mut self) {
        let Some(found) = (self.map_data.photos.landing.as_ref()).and_then(NearPick::take) else {
            return;
        };
        let wish = (self.map_data.photos.landing.take())
            .map(|landing| landing.wish())
            .unwrap_or(Wish::stand((self.cam.lat, self.cam.lon)));
        let place = wish.place;
        let route = self.map_data.photos.landing_drive.take();
        match found {
            Ok(Some(photo)) => {
                self.status.clear();
                self.land_on(photo);
                if let Some(selected) = &mut self.map_data.photos.selected {
                    if wish.look {
                        selected.aim = Some(super::Aim::at(place));
                        selected.target = self.map_data.photos.looked_for.take();
                    }
                    if let Some(route) = route {
                        selected.drive_along(route);
                    }
                }
            }
            Ok(None) if wish.look => {
                self.status = self.lang.text("photo-look-none").into();
            }
            // Nobody took a photo there: the model of the streets is what there is.
            Ok(None) => {
                let heading = self.cam.heading;
                self.status = match self.start_walk(place, heading) {
                    Ok(()) => self.lang.text("walk-status").into(),
                    Err(error) => error,
                };
            }
            Err(error) => {
                self.status = self
                    .lang
                    .format("photo-error", &[("error", error.to_string().into())]);
            }
        }
    }

    /// Flies down to `photo` and opens it large, with the photos around it to walk on to.
    pub(super) fn land_on(&mut self, photo: Photo) -> Value {
        // Without the question for a key: one is on the way into a photo.
        self.settings
            .set_layer_visible(MapLayer::StreetPhotos, true);
        self.fly_to_with_orientation(
            photo.lat,
            photo.lon,
            LANDING_ALTITUDE_KM,
            photo.heading_deg.map(f64::from),
            None,
        );
        let answer = self.select_photo(photo);
        if let Some(selected) = &mut self.map_data.photos.selected {
            selected.large = true;
            selected.landing = true;
        }
        answer
    }

    /// Shows `photo` in the side pane.
    pub(super) fn select_photo(&mut self, photo: Photo) -> Value {
        self.close_other_cards(Card::Photo);
        let answer = super::photo_json(&photo);
        self.map_data.photos.selected = Some(SelectedPhoto::start(&self.runtime, &self.ctx, photo));
        answer
    }
}
