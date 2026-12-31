//! Places commands (`places.*`).
use super::position;
use crate::app::App;
use crate::app::tours::stop_number;
use globecraft_core::body::Body;
use globecraft_core::commands::PlacesCommand;
use globecraft_core::placemark::{PlaceItem, PlaceNode, Placemark};
use serde_json::{Value, json};

/// Altitude a placemark is shown from, as in the Places tree.
const PLACE_FLY_ALTITUDE_KM: f64 = 3.0;
/// ... and on other worlds, whose maps are coarser.
const WORLD_PLACE_FLY_ALTITUDE_KM: f64 = 60.0;

impl App {
    /// Runs a `places.*` command.
    pub(super) fn run_places(&mut self, command: PlacesCommand) -> Result<Value, String> {
        Ok(match command {
            PlacesCommand::AddAtCenter(p) => {
                if let Some(name) = p.name {
                    self.places.new_name = name;
                }
                self.add_center_placemark();
                if let Some(desc) = p.description
                    && let Some(node) = self
                        .places
                        .selection
                        .and_then(|id| self.places.items.find_mut(id))
                {
                    *node.description_mut() = desc;
                }
                self.reveal_places();
                json!({"added": {"lat": self.cam.lat, "lon": self.cam.lon}})
            }
            PlacesCommand::Add(p) => {
                let (lat, lon) = position(p.lat, p.lon)?;
                let parent = match p.folder.as_deref().filter(|f| !f.is_empty()) {
                    Some(folder) => Some(
                        self.places
                            .items
                            .find_by_name(folder)
                            .filter(|n| matches!(n.item, PlaceItem::Folder { link: None, .. }))
                            .map(PlaceNode::id)
                            .ok_or_else(|| format!("no folder named '{folder}'"))?,
                    ),
                    None => None,
                };
                let name = p.name.filter(|n| !n.is_empty()).unwrap_or_else(|| {
                    self.lang.format(
                        "placemarks-generated-name",
                        &[("number", (self.places.items.len() + 1).to_string().into())],
                    )
                });
                let node = PlaceNode::marker(Placemark {
                    name: name.clone(),
                    desc: p.description.unwrap_or_default(),
                    lat,
                    lon,
                    ..Default::default()
                })
                .on(self.explorer.active);
                self.places.selection = Some(node.id());
                self.places.items.insert(parent, node);
                json!({"added": name})
            }
            PlacesCommand::AddFolder(p) => {
                if let Some(name) = p.name {
                    self.places.new_name = name;
                }
                self.add_places_folder();
                self.reveal_places();
                json!({})
            }
            PlacesCommand::FlyTo(p) => {
                let node = self.places.items.find_by_name(&p.name);
                let id = node.ok_or_else(|| format!("no place named '{}'", p.name))?.id();
                self.fly_to_place(id, None)?
            }
            PlacesCommand::Remove(p) => {
                let id = match p.name.as_deref().filter(|name| !name.is_empty()) {
                    Some(name) => self
                        .places
                        .items
                        .find_by_name(name)
                        .map(PlaceNode::id)
                        .ok_or_else(|| format!("no place named '{name}'"))?,
                    None => self.places.selection.ok_or("select a place in Places first")?,
                };
                let name = self.places.items.find(id).map(|node| node.name().to_owned());
                self.places
                    .delete(id, self.measure.paths.undo_steps(), false);
                // A tour removed (Tour panel's Delete Tour, or its folder) stops
                // playing or recording.
                let items = &self.places.items;
                let gone = |tour: u64| items.find(tour).is_none();
                let recording_gone = self.places.recording.as_ref().is_some_and(|(tour, _)| gone(*tour));
                let playing_gone = self.places.playing.as_ref().is_some_and(|playing| gone(playing.id));
                let resume_gone = self.places.resume.is_some_and(|(tour, _)| gone(tour));
                if recording_gone {
                    self.places.recording = None;
                }
                if playing_gone {
                    self.stop_tour();
                }
                if playing_gone || resume_gone {
                    self.places.resume = None;
                }
                json!({"removed": name})
            }
            PlacesCommand::GoogleEarth => self.take_over_google_earth()?,
            PlacesCommand::Open => {
                self.pick_kml_open();
                json!({})
            }
            PlacesCommand::Save => {
                let path = self.resolve_kml_path(&self.places.kml_path.clone());
                self.save_kml_to(path.clone());
                json!({"saving": path})
            }
            PlacesCommand::SaveAs => {
                self.pick_kml_save_as();
                json!({})
            }
            PlacesCommand::Export(p) => {
                self.export_places(p.path.as_deref(), p.format.as_deref())?
            }
            PlacesCommand::Clear => {
                self.clear_places();
                json!({})
            }
            PlacesCommand::AddPath(p) => self.add_ruler_paths(p.name, false)?,
            PlacesCommand::AddPolygon(p) => self.add_ruler_paths(p.name, true)?,
            PlacesCommand::AddOverlay(p) => self.add_overlay(p)?,
            PlacesCommand::AddLink(p) => self.add_link(p)?,
            PlacesCommand::Viewshed(p) => self.toggle_viewshed(p)?,
            PlacesCommand::RefreshLink(p) => self.refresh_link(p)?,
            PlacesCommand::TransformOverlay(p) => self.transform_overlay(p)?,
            PlacesCommand::AddModel(p) => self.add_model(p)?,
            PlacesCommand::TransformModel(p) => self.transform_model(p)?,
            PlacesCommand::AddAddresses(p) => self.add_addresses(p)?,
            PlacesCommand::Photo(p) => self.show_place_photo(p.name.as_deref())?,
            PlacesCommand::EditPoints(p) => self.edit_path_points(p.name.as_deref())?,
            PlacesCommand::Style(p) => self.style_path(p)?,
            PlacesCommand::Move(p) => {
                let (lat, lon) = position(p.lat, p.lon)?;
                let id = match p.name.as_deref().filter(|name| !name.is_empty()) {
                    Some(name) => self.places.items.find_by_name(name).map(PlaceNode::id),
                    None => self.places.selection,
                }
                .ok_or("select a placemark in Places first")?;
                let Some(PlaceNode {
                    item: PlaceItem::Marker(pm),
                    ..
                }) = self.places.items.find_mut(id)
                else {
                    return Err("only placemarks move this way; edit a path's points".into());
                };
                (pm.lat, pm.lon) = (lat, lon);
                json!({"moved": pm.name, "lat": lat, "lon": lon})
            }
            PlacesCommand::RecordTour(p) => self.record_tour(p.on)?,
            PlacesCommand::PlayTour(p) => match (p.from, p.live) {
                // From its start, a tour with an up-to-date pre-render plays it.
                (None, None | Some(false)) => match self.play_tour_video(p.name.as_deref()) {
                    Some(playing) => playing,
                    None => self.play_tour(p.name.as_deref(), None)?,
                },
                _ => self.play_tour(p.name.as_deref(), p.from)?,
            },
            PlacesCommand::ResumeTour(p) => self.resume_tour(p.name.as_deref())?,
            PlacesCommand::NewTour(p) => self.new_tour(p.name)?,
            PlacesCommand::StopTour => {
                let (tour, video) = (self.stop_tour(), self.stop_tour_video());
                if video {
                    globecraft_data::log_line!("Tour video: stopped by tour.stop");
                }
                json!({"stopped": tour || video})
            }
            PlacesCommand::PrerenderTour(p) => self.prerender_tour(p.name.as_deref(), p.fps)?,
            PlacesCommand::ExportTourMovie(p) => {
                self.export_tour_movie(p.name.as_deref(), p.path.as_deref(), p.fps)?
            }
            PlacesCommand::GoToStop(p) => self.go_to_stop(p.name.as_deref(), p.stop)?,
            PlacesCommand::AddStop(p) => self.add_stop(p.name.as_deref(), p.after)?,
            PlacesCommand::UpdateStop(p) => self.update_stop(p.name.as_deref(), p.stop)?,
            PlacesCommand::RemoveStop(p) => self.edit_tour(p.name.as_deref(), |tour| {
                tour.remove_stop(stop_number(p.stop)).map(|_| json!({"removed": p.stop}))
            })?,
            PlacesCommand::MoveStop(p) => self.edit_tour(p.name.as_deref(), |tour| {
                tour.move_stop(stop_number(p.stop), stop_number(p.to))
                    .map(|now| json!({"moved": p.stop, "to": now}))
            })?,
            PlacesCommand::TimeStop(p) => self.edit_tour(p.name.as_deref(), |tour| {
                tour.set_timing(stop_number(p.stop), p.fly_secs, p.wait_secs)
                    .map(|stop| json!({"stop": p.stop, "fly_secs": stop.fly_secs, "wait_secs": stop.wait_secs}))
            })?,
        })
    }

    /// Flies to a place, on its world: a placemark from near, a path and a picture from
    /// above their larger side, a tour to its first stop; or all from `altitude_km`.
    pub(in crate::app) fn fly_to_place(
        &mut self,
        id: u64,
        altitude_km: Option<f64>,
    ) -> Result<Value, String> {
        let node = self.places.items.find(id).ok_or("the place is gone")?;
        let (world, name) = (node.world, node.name().to_owned());
        let (lat, lon, altitude) = match &node.item {
            // Into the photo, unless a height is asked for.
            PlaceItem::Marker(pm)
                if pm.photo.is_some() && world == Body::Earth && altitude_km.is_none() =>
            {
                return self.show_place_photo(Some(&name));
            }
            PlaceItem::Marker(pm) if world == Body::Earth => {
                (pm.lat, pm.lon, PLACE_FLY_ALTITUDE_KM)
            }
            PlaceItem::Marker(pm) => (pm.lat, pm.lon, WORLD_PLACE_FLY_ALTITUDE_KM / world.scale()),
            PlaceItem::Path(path) => crate::app::place_paths::path_view(path)
                .ok_or_else(|| format!("'{name}' has no points"))?,
            PlaceItem::Tour(_) => return self.go_to_stop(Some(&name), 1),
            PlaceItem::Overlay(overlay) => crate::app::place_paths::overlay_view(overlay)
                .ok_or_else(|| format!("'{name}' has no corners"))?,
            PlaceItem::Model(model) => {
                let radius = self.places.models.radius_m(model);
                let altitude = crate::app::placed_models::view_altitude_km(radius);
                (model.lat, model.lon, altitude)
            }
            PlaceItem::Screen(_) => return Err(format!("'{name}' stays on the screen")),
            PlaceItem::Folder { .. } => return Err(format!("'{name}' is a folder")),
        };
        self.go_to_world(world);
        let altitude = altitude_km.map_or(altitude, |km| km / world.scale());
        self.fly_to(lat, lon, altitude);
        Ok(json!({"flying_to": {"lat": lat, "lon": lon}, "world": world.code()}))
    }
}
