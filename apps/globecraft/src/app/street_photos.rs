//! Street-level photos (D4, Julien 2026-11-29): where photos were taken, as markers on
//! the ground close up, and the picked photo in the side pane with who took it, its
//! licence and a link to its service's page.
use super::App;
use eframe::egui::{self, Color32, Pos2, Rect, Sense, Stroke};
use globecraft_core::commands::PhotoCommand;
use globecraft_core::commands::params::SelectPhoto;
use globecraft_core::held::Held;
use globecraft_core::layers::MapLayer;
use globecraft_data::buildings::BuildingTiles;
use globecraft_data::poi::PoiTiles;
use globecraft_data::street_photos::coverage::{Coverage, Network};
use globecraft_data::street_photos::dates::{Dates, day};
use globecraft_data::street_photos::drive::Route;
use globecraft_data::street_photos::filter::PhotoFilter;
use globecraft_data::street_photos::near::{NearPick, Wish, bearing};
use globecraft_data::street_photos::{
    Photo, PhotoDetails, PhotoPick, PhotoSnapshot, PhotoSource, PhotoTiles, SharpPhoto, walk,
};
use globecraft_render::panorama;
use globecraft_render::panorama::tone::Tone;
use globecraft_render::street_photos::{
    PhotoMarker, RoadPiece, Scene, marker_at, markers, road_at, roads,
};
use serde_json::{Value, json};
use std::sync::Arc;

mod choice;
mod drive;
pub(super) mod figure;
mod headset;
mod keep;
mod large;
mod logo;
mod overlay;
mod own;
mod plan;
use large::Taken;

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
const COMMONS_COLOUR: Color32 = Color32::from_rgb(178, 112, 255);
const OWN_COLOUR: Color32 = Color32::from_rgb(255, 92, 150);
const OUTLINE: Color32 = Color32::from_rgb(30, 30, 30);
/// The roads with photos: one blue whoever holds them, strong and wide where there are
/// 360° ones (points, opacity).
const ROAD_COLOUR: Color32 = Color32::from_rgb(40, 135, 255);
const ROUND_ROAD: (f32, f32) = (3.2, 0.92);
const FLAT_ROAD: (f32, f32) = (2.2, 0.5);
/// Higher than this they get thinner, down to this share of their width.
const THIN_FROM_KM: f64 = 4.0;
const LEAST_ROAD_SHARE: f32 = 0.4;
/// A click this near a road with photos means it, and a photo on it (points).
const ROAD_PICK_POINTS: f32 = 9.0;
const ON_ROAD_PICK_POINTS: f32 = 26.0;
/// Walking on in a direction takes an arrow within this angle of it (degrees).
const WALK_ASIDE_DEG: f64 = 60.0;

/// The buildings around a photo are read as for a view this high over it (km).
const HOUSES_FROM_KM: f64 = 0.12;

/// The photo tiles, the markers last drawn, and the picked photo.
#[derive(Default)]
pub(super) struct StreetPhotoState {
    pub(super) tiles: PhotoTiles,
    /// The roads there are photos of.
    pub(super) coverage: Coverage,
    pub(super) current: Vec<Arc<PhotoSnapshot>>,
    /// The user's own photos show with them.
    own_shown: bool,
    markers: Vec<PhotoMarker>,
    /// Those roads on screen.
    roads: Vec<RoadPiece>,
    /// What the markers were placed for: they are placed again only when it changes.
    placed_for: Option<Placed>,
    /// The markers were placed while tiles faded: their opacity is not final.
    placed_fading: bool,
    pub(super) selected: Option<SelectedPhoto>,
    /// The headset that shows it as well.
    headset: Option<headset::Worn>,
    /// The figure is held here over the globe.
    figure: Option<Pos2>,
    /// The photo nearest to a place is looked for.
    landing: Option<NearPick>,
    /// The buildings around the photo looked around in, which going on to the next one
    /// passes by; read whether or not the globe shows them.
    houses: BuildingTiles,
    /// The shops and sights around it, for their names.
    places: PoiTiles,
    /// Which photos are wanted.
    filter: PhotoFilter,
    /// The names in the photo are wanted.
    named: bool,
    /// Once the photo looked for is here: the place it is to show, and the line to drive.
    looked_for: Option<overlay::Target>,
    landing_drive: Option<Route>,
    /// A photo is being written to a file.
    saving: Option<keep::Saving>,
    /// The user's own photos: their window, and sending them.
    pub(super) own: own::OwnPhotos,
}

/// The view, the tiles and the relief markers were placed for.
#[derive(PartialEq)]
struct Placed {
    basis: globecraft_core::camera::Basis,
    rect: Rect,
    /// The snapshots: a new snapshot is a new set of tiles.
    snapshots: Vec<Held<PhotoSnapshot>>,
    network: Option<Held<Network>>,
    ground: Option<globecraft_render::overlays::OverlayGround>,
    /// The frame's drawn ground they were hidden by.
    depth: Option<Held<globecraft_render::overlays::DepthMap>>,
    /// The blocks they were hidden by.
    blocks: Option<Held<globecraft_data::buildings::BuildingSnapshot>>,
    /// The picked photo always has its marker.
    picked: Option<Photo>,
    filter: PhotoFilter,
}

/// How a photo is looked at once it shows.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Aim {
    /// Clockwise from north, up from the horizon, and from top to bottom of the view.
    bearing_deg: Option<f64>,
    pitch_deg: f64,
    field_deg: Option<f64>,
    /// Toward this place instead.
    place: Option<(f64, f64)>,
}

impl Aim {
    /// Toward `place`, a little over the street.
    fn at(place: (f64, f64)) -> Self {
        Self {
            pitch_deg: 6.0,
            place: Some(place),
            ..Self::default()
        }
    }
}

/// The photo of the same spot from another day beside the one shown (`photo.compare`).
struct Compare {
    photo: Photo,
    pick: PhotoPick,
    shown: Option<Result<Shown, String>>,
    /// Where the line between them stands (0 to 1 across the view).
    split: f32,
}

/// The photo shown in the side pane.
pub(super) struct SelectedPhoto {
    photo: Photo,
    pick: PhotoPick,
    /// What arrived last: while a neighbour loads, the photo stepped from.
    shown: Option<Result<Shown, String>>,
    /// A neighbour stepped to is on its way.
    stepping: bool,
    /// The large view is open, and how it shows the photo.
    large: bool,
    view: large::View,
    /// The photos of the same spot on other days, once asked for.
    dates: Option<Dates>,
    /// The camera flies to it: the large view opens on arrival.
    landing: bool,
    /// How it is to be looked at first.
    aim: Option<Aim>,
    /// The place one came to look at.
    target: Option<overlay::Target>,
    driving: Option<drive::Driving>,
    compare: Option<Compare>,
    /// The neighbour on its way.
    going: Option<Photo>,
}

impl SelectedPhoto {
    /// `photo`, on its way.
    fn start(
        runtime: &globecraft_data::runtime::ServiceRuntime,
        ctx: &egui::Context,
        photo: Photo,
    ) -> Self {
        let ctx = ctx.clone();
        Self {
            pick: PhotoPick::start(runtime, photo.clone(), move || ctx.request_repaint()),
            photo,
            shown: None,
            stepping: false,
            large: false,
            view: large::View::default(),
            dates: None,
            landing: false,
            aim: None,
            target: None,
            driving: None,
            compare: None,
            going: None,
        }
    }
}

#[cfg(test)]
impl StreetPhotoState {
    /// Another photo is on its way (live tests).
    pub(super) fn stepping(&self) -> bool {
        (self.selected.as_ref()).is_some_and(|selected| selected.stepping)
    }

    /// `photo` shown large with `picture`, as if it had arrived (screenshots).
    pub(super) fn show_large(
        &mut self,
        ctx: &egui::Context,
        photo: Photo,
        picture: egui::ColorImage,
    ) {
        let texture = ctx.load_texture("street-photo-sample", picture, Default::default());
        self.selected = Some(SelectedPhoto {
            photo: photo.clone(),
            pick: PhotoPick::default(),
            shown: Some(Ok(Shown {
                texture,
                details: Arc::new(PhotoDetails {
                    picture: globecraft_data::street_photos::Picture {
                        width: 0,
                        height: 0,
                        rgba: Vec::new(),
                    },
                    sharp: None,
                    author: None,
                    licence: String::new(),
                    field_deg: None,
                    photo: photo.clone(),
                    previous: None,
                    next: None,
                    near: Vec::new(),
                }),
                author: Some("Sample".into()),
                licence: "CC0".into(),
                field_deg: None,
                sharp: None,
                since: None,
                previous: None,
                next: None,
                near: Vec::new(),
            })),
            stepping: false,
            large: true,
            view: large::View::default(),
            dates: None,
            landing: false,
            aim: None,
            target: None,
            driving: None,
            compare: None,
            going: None,
        });
    }
}

/// A photo that arrived: its picture on the GPU, and what its service says of it.
struct Shown {
    texture: egui::TextureHandle,
    /// As it came.
    details: Arc<PhotoDetails>,
    /// Its sharper pieces, when it has any.
    sharp: Option<large::SharpView>,
    /// When it first showed large (the interface's time).
    since: Option<f64>,
    author: Option<String>,
    licence: String,
    /// What a flat photo takes in along its longer side (degrees), when known.
    field_deg: Option<f32>,
    /// The photos before and after it.
    previous: Option<Photo>,
    next: Option<Photo>,
    /// Those around it its service told along with it.
    near: Vec<Photo>,
}

impl Shown {
    /// `details` with their picture on the GPU, evened out when `even_light`.
    fn new(ctx: &egui::Context, details: Arc<PhotoDetails>, even_light: bool) -> Self {
        let picture = &details.picture;
        let size = [picture.width as usize, picture.height as usize];
        let tone = even_light.then(|| Tone::of(picture));
        let image = match &tone {
            Some(tone) => {
                let mut rgba = picture.rgba.clone();
                tone.apply(&mut rgba);
                egui::ColorImage::from_rgba_unmultiplied(size, &rgba)
            }
            None => egui::ColorImage::from_rgba_unmultiplied(size, &picture.rgba),
        };
        Self {
            texture: ctx.load_texture("street-photo", image, egui::TextureOptions::LINEAR),
            sharp: (details.sharp.clone())
                .map(|sharp| large::SharpView::new(SharpPhoto::new(sharp), tone)),
            since: None,
            author: details.author.clone(),
            licence: details.licence.clone(),
            field_deg: details.field_deg,
            previous: details.previous.clone(),
            next: details.next.clone(),
            near: details.near.clone(),
            details,
        }
    }
}

impl StreetPhotoState {
    /// Which photos show, and whether names are written in them.
    pub(super) fn prefer(
        &mut self,
        preferences: &globecraft_data::settings::street_view::StreetViewPreferences,
    ) {
        self.filter = preferences.filter;
        self.named = preferences.names;
    }

    /// Loads the tiles around the view while the layer shows.
    pub(super) fn update(
        &mut self,
        runtime: &globecraft_data::runtime::ServiceRuntime,
        ctx: &egui::Context,
        on_earth: bool,
        (street, commons): (bool, bool),
        view: globecraft_data::ViewQuery,
    ) {
        let wake = {
            let ctx = ctx.clone();
            move || ctx.request_repaint()
        };
        // Also while the figure is held, to show where it can stand.
        let held = on_earth && self.figure.is_some();
        let street = on_earth && street || held;
        self.coverage.set_filter(self.filter);
        (self.coverage).update(runtime, street, view, wake.clone());
        self.tiles.update(runtime, street, view, wake.clone());
        let commons = on_earth && commons;
        self.tiles
            .update_commons(runtime, commons, view, wake.clone());
        let around = (self.selected.as_ref())
            .filter(|selected| on_earth && selected.large)
            .map(|selected| globecraft_data::ViewQuery {
                latitude: selected.photo.lat,
                longitude: selected.photo.lon,
                altitude_km: HOUSES_FROM_KM,
                tilt_deg: 0.0,
                heading_deg: 0.0,
            });
        let (large, near) = (around.is_some(), around.unwrap_or(view));
        self.houses.update(runtime, large, near, wake.clone());
        self.places.update(runtime, large && self.named, near, wake);
        self.current = if street {
            self.tiles.shared_snapshots()
        } else {
            Vec::new()
        };
        self.current
            .extend(self.tiles.commons().filter(|_| commons));
        self.own_shown = street;
        self.own_changed();
        let now = std::time::Instant::now();
        if self.current.iter().any(|snapshot| snapshot.fading(now)) {
            ctx.request_repaint();
        }
    }

    /// Takes the user's own photos as they are now, for the commands of the same frame too.
    fn own_changed(&mut self) {
        let own = |snapshot: &Arc<PhotoSnapshot>| {
            let first = snapshot.tiles.iter().flat_map(|tile| &tile.photos).next();
            first.is_some_and(|photo| photo.source == PhotoSource::Own)
        };
        self.current.retain(|snapshot| !own(snapshot));
        self.current
            .extend(self.tiles.own().filter(|_| self.own_shown));
    }
}

fn colour(source: PhotoSource) -> Color32 {
    match source {
        PhotoSource::Panoramax => PANORAMAX_COLOUR,
        PhotoSource::Mapillary => MAPILLARY_COLOUR,
        PhotoSource::Commons => COMMONS_COLOUR,
        PhotoSource::Own => OWN_COLOUR,
    }
}

pub(super) fn source_code(source: PhotoSource) -> &'static str {
    source.code()
}

/// What a photo from a file is called: one's own, or by the name it has among the places
/// (whose that is nobody knows).
fn own_words(shown: &Shown, lang: globecraft_core::language::Lang) -> &str {
    (shown.author.as_deref()).unwrap_or_else(|| lang.text("photo-save-own"))
}

impl App {
    /// Whether photos, or the roads with photos, show now.
    fn street_photos_shown(&self) -> bool {
        (self.layer(MapLayer::StreetPhotos)
            || self.layer(MapLayer::CommonsPhotos)
            || self.map_data.photos.figure.is_some())
            && self.cam.alt <= globecraft_data::street_photos::coverage::MAX_ALTITUDE_KM
            && self.explorer.on_earth()
            && !self.flat_earth.open
    }

    #[cfg(test)]
    pub(super) fn photo_marker_count(&self) -> usize {
        self.map_data.photos.markers.len()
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
            self.map_data.photos.roads.clear();
            self.map_data.photos.placed_for = None;
            return;
        }
        let source = self.ground_source();
        let depth = self.frame.renderer.depth_for(basis, rect);
        let now = std::time::Instant::now();
        let blocks = (self.layer(MapLayer::Buildings)
            && self.cam.alt <= globecraft_data::buildings::MAX_ALTITUDE_KM)
            .then(|| self.map_data.buildings.current.clone())
            .flatten();
        let photos = &mut self.map_data.photos;
        let picked = photos.selected.as_ref().map(|selected| &selected.photo);
        let network = photos.coverage.network();
        let placed = Placed {
            basis: *basis,
            rect,
            snapshots: photos.current.iter().map(Held::of).collect(),
            network: network.as_ref().map(Held::of),
            ground: source.ground(),
            depth: depth.as_ref().map(Held::of),
            blocks: blocks.as_ref().map(Held::of),
            picked: picked.cloned(),
            filter: photos.filter,
        };
        let fading = photos.current.iter().any(|snapshot| snapshot.fading(now));
        if fading || photos.placed_fading || photos.placed_for.as_ref() != Some(&placed) {
            let heights = source.heights();
            let ground = heights
                .as_ref()
                .map(|heights| heights as &dyn globecraft_render::overlays::Ground);
            let visibility = globecraft_render::overlays::TerrainVisibility::new(basis, ground)
                .map(|visibility| visibility.with_depth(depth.as_deref(), rect));
            let houses = (blocks.as_ref()).and_then(|blocks| {
                globecraft_render::live_layers::HouseView::new(basis, &blocks.tiles)
            });
            let scene = Scene {
                basis,
                rect,
                ground,
                visibility: visibility.as_ref(),
                houses: houses.as_ref(),
                network: network.as_deref(),
                filter: photos.filter,
            };
            photos.markers = markers(&scene, &photos.current, picked, now);
            photos.roads = (network.as_deref())
                .map(|network| roads(&scene, &network.lines))
                .unwrap_or_default();
            photos.placed_for = Some(placed);
            photos.placed_fading = fading;
        }
        let scale = self.settings.map_scale;
        // From high up a road is thinner, or a town would be one blue patch.
        let high = (self.cam.alt / THIN_FROM_KM).max(1.0).log2() as f32;
        let thinner = (1.0 - 0.15 * high).max(LEAST_ROAD_SHARE);
        for road in &photos.roads {
            let (width, opacity) = if road.panorama { ROUND_ROAD } else { FLAT_ROAD };
            let share = thinner * road.near.max(LEAST_ROAD_SHARE);
            let opacity = opacity * (0.35 + 0.65 * road.near);
            painter.add(egui::Shape::line(
                road.points.clone(),
                Stroke::new(width * share * scale, ROAD_COLOUR.gamma_multiply(opacity)),
            ));
        }
        for marker in &photos.markers {
            // Its road says that it is there.
            if marker.on_road && picked != Some(&marker.photo) {
                continue;
            }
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
        let scale = self.settings.map_scale;
        let photos = &self.map_data.photos;
        let marks = photos.markers.iter().filter(|marker| !marker.on_road);
        let marked = marker_at(marks, pointer, PICK_RADIUS_POINTS * scale);
        // On a road the nearest one, if any is known yet.
        let on_road = || {
            let round = photos.markers.iter().filter(|marker| marker.photo.panorama);
            let reach = ON_ROAD_PICK_POINTS * scale;
            (self.street_road_at(pointer))
                .then(|| {
                    marker_at(round, pointer, reach)
                        .or_else(|| marker_at(&photos.markers, pointer, reach))
                })
                .flatten()
        };
        marked.or_else(on_road).map(|marker| &marker.photo)
    }

    /// Whether a road with photos is drawn under `pointer`.
    pub(super) fn street_road_at(&self, pointer: Pos2) -> bool {
        self.street_photos_shown()
            && road_at(
                &self.map_data.photos.roads,
                pointer,
                ROAD_PICK_POINTS * self.settings.map_scale,
            )
            .is_some()
    }

    pub(super) fn run_photo(&mut self, command: PhotoCommand) -> Result<Value, String> {
        match command {
            PhotoCommand::Select(SelectPhoto { source, id }) => {
                let source = PhotoSource::from_code(&source)
                    .ok_or("source: panoramax, mapillary, commons or own")?;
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
                Ok(self.select_photo(photo))
            }
            PhotoCommand::Near(place) => self.photo_near(Wish {
                filter: self.settings.street_view.filter,
                ..Wish::stand((place.lat, place.lon))
            }),
            PhotoCommand::LookAt(target) => {
                let place = (target.lat, target.lon);
                let answer = self.photo_near(Wish {
                    place,
                    look: true,
                    filter: self.settings.street_view.filter,
                    within_m: None,
                })?;
                let target = overlay::Target {
                    place,
                    name: target.name.filter(|name| !name.is_empty()),
                };
                match &mut self.map_data.photos.selected {
                    // One in memory is on its way at once.
                    Some(selected) if self.map_data.photos.landing.is_none() => {
                        selected.aim = Some(Aim::at(place));
                        selected.target = Some(target);
                    }
                    _ => self.map_data.photos.looked_for = Some(target),
                }
                Ok(answer)
            }
            PhotoCommand::Drive(asked) => self.drive_photos(&asked),
            PhotoCommand::Compare(asked) => self.compare_photo(asked.date.as_deref()),
            PhotoCommand::Filter(asked) => {
                let filter = &mut self.settings.street_view.filter;
                if let Some(round) = asked.round_only {
                    filter.round_only = round;
                }
                if let Some(year) = asked.since_year {
                    filter.since_year = i32::try_from(year).ok().filter(|year| *year > 0);
                }
                *filter = filter.sane();
                Ok(json!({"round_only": filter.round_only, "since_year": filter.since_year}))
            }
            PhotoCommand::CopyLink => self.copy_photo_link(),
            PhotoCommand::Keep => self.keep_photo(),
            PhotoCommand::Save(asked) => self.save_photo(asked.whole.unwrap_or(false)),
            PhotoCommand::Names(switch) => {
                let names = &mut self.settings.street_view.names;
                *names = switch.on.unwrap_or(!*names);
                Ok(json!({"on": *names}))
            }
            PhotoCommand::EvenLight(switch) => {
                let even = &mut self.settings.street_view.even_light;
                let before = *even;
                *even = switch.on.unwrap_or(!before);
                let on = *even;
                let ctx = self.ctx.clone();
                if on != before
                    && let Some(selected) = &mut self.map_data.photos.selected
                {
                    // The same pictures anew, as they came.
                    if let Some(Ok(shown)) = &mut selected.shown {
                        let since = shown.since;
                        *shown = Shown::new(&ctx, Arc::clone(&shown.details), on);
                        shown.since = since;
                    }
                    if let Some(Ok(shown)) =
                        (selected.compare.as_mut()).and_then(|compare| compare.shown.as_mut())
                    {
                        *shown = Shown::new(&ctx, Arc::clone(&shown.details), on);
                    }
                }
                Ok(json!({"on": on}))
            }
            PhotoCommand::Measure(switch) => {
                let selected = (self.map_data.photos.selected.as_mut())
                    .filter(|selected| selected.large)
                    .ok_or("no photo is shown large (photo.near)")?;
                let on = switch.on.unwrap_or(selected.view.measuring.is_none());
                selected.view.measuring = on.then(overlay::Measuring::default);
                Ok(json!({"on": on}))
            }
            PhotoCommand::Headset(switch) => self.photo_in_headset(switch.on),
            PhotoCommand::Own(switch) => Ok(self.own_photos_shown(switch.on)),
            PhotoCommand::AddOwn(asked) => self.add_own_photos(asked.path),
            PhotoCommand::PlaceOwn(asked) => self.place_own_photo(&asked),
            PhotoCommand::RemoveOwn(asked) => self.remove_own_photo(&asked.id),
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
                };
                self.step_to_photo(photo)
            }
            PhotoCommand::Walk(way) => {
                let selected = self
                    .map_data
                    .photos
                    .selected
                    .as_ref()
                    .ok_or("no photo is shown (photo.select)")?;
                let Some(Ok(shown)) = &selected.shown else {
                    return Err("the photo is still loading".into());
                };
                if !way.bearing_deg.is_finite() {
                    return Err("bearing_deg: degrees clockwise from north".into());
                }
                let near = self.photos_around(&selected.photo);
                let to = match way.metres {
                    Some(metres) => walk::toward(
                        &selected.photo,
                        &near,
                        way.bearing_deg,
                        metres.clamp(0.0, walk::AROUND_M),
                    ),
                    None => {
                        let same_drive: Vec<&Photo> =
                            shown.previous.iter().chain(&shown.next).collect();
                        walk::ways(&selected.photo, &near, &same_drive)
                            .into_iter()
                            .map(|to| (walk::apart(to.bearing_deg, way.bearing_deg), to))
                            .filter(|(aside, _)| *aside <= WALK_ASIDE_DEG)
                            .min_by(|a, b| a.0.total_cmp(&b.0))
                            .map(|(_, to)| to)
                    }
                };
                self.step_to_photo(to.map(|to| to.photo))
            }
            PhotoCommand::Date(asked) => {
                let ctx = self.ctx.clone();
                let selected = self
                    .map_data
                    .photos
                    .selected
                    .as_mut()
                    .ok_or("no photo is shown (photo.select)")?;
                let (runtime, photo) = (&self.runtime, &selected.photo);
                let found = selected
                    .dates
                    .get_or_insert_with(|| {
                        Dates::start(runtime, photo.clone(), move || ctx.request_repaint())
                    })
                    .get();
                let photos = match found {
                    None if asked.date.is_some() => {
                        return Err("the photos of other days are still loading".into());
                    }
                    None => return Ok(json!({"loading": true})),
                    Some(Err(error)) => {
                        // Asked for again the next time.
                        selected.dates = None;
                        return Err(error);
                    }
                    Some(Ok(photos)) => photos,
                };
                let Some(date) = asked.date else {
                    let days: Vec<String> = photos.iter().filter_map(day).collect();
                    return Ok(json!({"dates": days}));
                };
                let photo = photos
                    .into_iter()
                    .find(|photo| day(photo).is_some_and(|day| day == date));
                self.step_to_photo(photo)
            }
            PhotoCommand::Clear => {
                self.map_data.photos.selected = None;
                globecraft_data::street_photos::forget_recent();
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

    /// Where the photo shown was taken, and which way one looks in it.
    pub(super) fn photo_place(&self) -> Option<(f64, f64, Option<f64>)> {
        let selected = self.map_data.photos.selected.as_ref()?;
        let photo = &selected.photo;
        let heading = photo.heading_deg.map(|heading| {
            let turned = if photo.panorama && selected.large {
                selected.view.look.yaw_deg
            } else {
                0.0
            };
            f64::from(heading) + turned
        });
        Some((photo.lat, photo.lon, heading))
    }

    /// The photos around `photo`: of the tiles in memory, and those that came with it.
    fn photos_around(&self, photo: &Photo) -> Vec<Photo> {
        let tiles = &self.map_data.photos.current;
        let told = (self.map_data.photos.selected.as_ref())
            .and_then(|selected| selected.shown.as_ref()?.as_ref().ok())
            .map(|shown| shown.near.as_slice());
        walk::around(
            photo,
            tiles
                .iter()
                .flat_map(|snapshot| &snapshot.tiles)
                .flat_map(|tile| &tile.photos)
                .chain(told.unwrap_or_default())
                .filter(|photo| self.map_data.photos.filter.takes(photo)),
        )
    }

    /// `photo.compare`: the photo of the same spot from another day beside the one shown.
    fn compare_photo(&mut self, date: Option<&str>) -> Result<Value, String> {
        let ctx = self.ctx.clone();
        let selected =
            (self.map_data.photos.selected.as_mut()).ok_or("no photo is shown (photo.select)")?;
        let Some(date) = date else {
            selected.compare = None;
            return Ok(json!({"on": false}));
        };
        let photos = match selected.dates.as_ref().and_then(Dates::get) {
            Some(photos) => photos?,
            None => return Err("the days are not known yet (photo.date lists them)".into()),
        };
        let photo = (photos.into_iter())
            .find(|photo| day(photo).is_some_and(|day| day == date))
            .filter(|photo| photo.id != selected.photo.id)
            .ok_or("no photo of this spot from that day")?;
        selected.driving = None;
        selected.view.measuring = None;
        selected.compare = Some(Compare {
            pick: PhotoPick::start(&self.runtime, photo.clone(), move || ctx.request_repaint()),
            photo,
            shown: None,
            split: 0.5,
        });
        Ok(json!({"on": true, "date": date}))
    }

    /// The user goes on to `photo`: that ends driving along and comparing.
    fn step_to_photo(&mut self, photo: Option<Photo>) -> Result<Value, String> {
        if let Some(selected) = &mut self.map_data.photos.selected {
            selected.driving = None;
        }
        self.go_to_photo(photo)
    }

    /// Shows `photo` in place of the one shown once it has arrived.
    fn go_to_photo(&mut self, photo: Option<Photo>) -> Result<Value, String> {
        let selected = self
            .map_data
            .photos
            .selected
            .as_mut()
            .ok_or("no photo is shown (photo.select)")?;
        let photo = photo
            .filter(|_| !selected.stepping)
            .ok_or("no photo that way")?;
        selected.going = Some(photo.clone());
        let ctx = self.ctx.clone();
        selected.pick =
            PhotoPick::start(&self.runtime, photo.clone(), move || ctx.request_repaint());
        selected.stepping = true;
        Ok(photo_json(&photo))
    }

    /// Takes the picked photo once it has arrived. One stepped to takes the place of
    /// the photo before it, looks the same way, and the camera goes along.
    pub(super) fn receive_photo(&mut self, ctx: &egui::Context) {
        let still = self.reduce_motion();
        let even_light = self.settings.street_view.even_light;
        let houses = (self.map_data.photos.houses.shared_snapshot())
            .map(|houses| houses.tiles.clone())
            .unwrap_or_default();
        let Some(selected) = &mut self.map_data.photos.selected else {
            return;
        };
        if let Some(compare) = &mut selected.compare
            && let Some(arrived) = compare.pick.take()
        {
            compare.shown = Some(match arrived {
                Ok(details) => {
                    compare.photo = details.photo.clone();
                    Ok(Shown::new(ctx, details, even_light))
                }
                Err(error) => Err(error.to_string()),
            });
        }
        if let Some(arrived) = selected.pick.take() {
            let stepped = std::mem::take(&mut selected.stepping);
            // A step that fails leaves the photo one came from.
            if let (true, Err(error), Some(Ok(_))) = (stepped, &arrived, &selected.shown) {
                let missed = selected.going.take();
                if let (Some(driving), Some(photo)) = (&mut selected.driving, &missed)
                    && driving.missed(photo)
                {
                    return;
                }
                selected.driving = None;
                self.status = self
                    .lang
                    .format("photo-error", &[("error", error.to_string().into())]);
                return;
            }
            if let Ok(details) = &arrived {
                if stepped {
                    let from = match &selected.shown {
                        Some(Ok(shown)) => {
                            let photo = &selected.photo;
                            let (before, after) = (shown.previous.as_ref(), shown.next.as_ref());
                            let facing_deg = walk::facing(photo, before, after);
                            Some((&shown.texture, Taken { photo, facing_deg }))
                        }
                        _ => None,
                    };
                    let photo = &details.photo;
                    let (before, after) = (details.previous.as_ref(), details.next.as_ref());
                    let to = Taken {
                        photo,
                        facing_deg: walk::facing(photo, before, after),
                    };
                    selected.view.step(from, to, &houses, !still);
                    self.motion.fly = None;
                    (self.cam.lat, self.cam.lon) = (details.photo.lat, details.photo.lon);
                }
                if selected.photo.id != details.photo.id {
                    selected.dates = None;
                    selected.compare = None;
                    selected.view.measuring =
                        (selected.view.measuring).map(|_| overlay::Measuring::default());
                }
                selected.photo = details.photo.clone();
                if let Some(driving) = &mut selected.driving {
                    driving.arrived(&selected.photo);
                }
                if let Some(aim) = selected.aim.take() {
                    let (before, after) = (details.previous.as_ref(), details.next.as_ref());
                    let photo = &details.photo;
                    let facing_deg = walk::facing(photo, before, after);
                    let toward = (aim.place)
                        .map(|place| bearing((photo.lat, photo.lon), place))
                        .or(aim.bearing_deg);
                    if let Some((toward, facing)) = toward.zip(facing_deg) {
                        selected.view.look.yaw_deg = (toward - facing).rem_euclid(360.0);
                    }
                    selected.view.look.pitch_deg = aim.pitch_deg;
                    if let Some(field) = aim.field_deg {
                        selected.view.look.field_deg =
                            field.clamp(panorama::MIN_FIELD_DEG, panorama::MAX_FIELD_DEG);
                    }
                }
            }
            selected.shown = Some(match arrived {
                Ok(details) => Ok(Shown::new(ctx, details, even_light)),
                Err(error) => {
                    // Nothing to drive on from.
                    selected.driving = None;
                    Err(error.to_string())
                }
            });
        }
    }

    /// The picked photo in the side pane.
    pub(super) fn photo_details(&mut self, ui: &mut egui::Ui) {
        let lang = self.lang;
        self.receive_photo(ui.ctx());
        let (mut step, mut kept) = (None, None);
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
                logo::paint(ui, picture.rect, &photo);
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
                if photo.source == PhotoSource::Own {
                    ui.label(own_words(shown, lang));
                } else {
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
                ui.horizontal_wrapped(|ui| {
                    for (icon, id) in [
                        ("copy", "photo.copyLink"),
                        ("bookmark", "photo.keep"),
                        ("save", "photo.save"),
                    ] {
                        let help = lang.text(help_key(id));
                        if super::ui::icons::icon_button(ui, icon, help).clicked() {
                            kept = Some(id);
                        }
                    }
                });
            }
        }
        if let Some(date) = day(&photo) {
            ui.label(lang.format("photo-taken", &[("date", date.into())]));
        }
        let page = photo.page();
        if !page.is_empty()
            && ui
                .button(lang.format("photo-open-page", &[("source", photo.source.name().into())]))
                .clicked()
        {
            ui.ctx().open_url(egui::OpenUrl::new_tab(page));
        }
        if ui
            .button(lang.text("cmd-view-google-maps"))
            .on_hover_text(lang.text("cmd-view-google-maps-help"))
            .clicked()
        {
            self.run_reporting("view.googleMaps", Value::Null);
        }
        if let Some(id) = kept {
            self.run_reporting(id, json!({}));
        }
        if open_large {
            self.run_reporting("photo.large", json!({"on": true}));
        }
        if let Some(direction) = step {
            self.run_reporting("photo.step", json!({"direction": direction}));
        }
    }
}

/// The text that explains a `photo.*` command.
fn help_key(id: &str) -> &'static str {
    match id {
        "photo.names" => "cmd-photo-names-help",
        "photo.evenLight" => "cmd-photo-even-light-help",
        "photo.measure" => "cmd-photo-measure-help",
        "photo.headset" => "cmd-photo-headset-help",
        "photo.copyLink" => "cmd-photo-copy-link-help",
        "photo.keep" => "cmd-photo-keep-help",
        "photo.save" => "cmd-photo-save-help",
        "photo.drive" => "cmd-photo-drive-help",
        _ => "cmd-photo-compare-help",
    }
}

/// A photo as the commands name it.
fn photo_json(photo: &Photo) -> Value {
    json!({"source": source_code(photo.source), "id": *photo.id, "page": photo.page()})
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
