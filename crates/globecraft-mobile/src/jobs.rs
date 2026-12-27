//! Background answers the host collects on its next tick: place search (Nominatim, as
//! the desktop's search box) and KML files opened from the Files app.

use crate::places::placed;
use globecraft_core::{
    body::Body,
    language::Lang,
    placemark::{GroundOverlay, PlaceItem, PlacePath, Placemark},
    tour::Tour,
};
use globecraft_data::runtime::ServiceRuntime;
use std::sync::{Arc, Mutex, PoisonError};

/// One answer handed from a background task to the host's thread.
pub(crate) struct Slot<T>(Arc<Mutex<Option<T>>>);

impl<T> Clone for Slot<T> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

impl<T> Default for Slot<T> {
    fn default() -> Self {
        Self(Arc::default())
    }
}

impl<T> Slot<T> {
    pub(crate) fn put(&self, value: T) {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = Some(value);
    }
    pub(crate) fn take(&self) -> Option<T> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).take()
    }
}

/// A search's results as JSON: `{"query":…,"results":[{"name","lat","lon","alt"}]}`, or
/// `{"query":…,"error":…}`.
pub(crate) fn search(runtime: &ServiceRuntime, query: String, lang: Lang, out: Slot<String>) {
    runtime.spawn(async move {
        let answer = match globecraft_data::search::geocode(&query, lang.code()).await {
            Ok(results) => serde_json::json!({
                "query": query,
                "results": results
                    .iter()
                    .map(|r| serde_json::json!({
                        "name": r.name, "lat": r.lat, "lon": r.lon, "alt": r.alt,
                    }))
                    .collect::<Vec<_>>(),
            }),
            Err(error) => serde_json::json!({ "query": query, "error": error.to_string() }),
        };
        out.put(answer.to_string());
    });
}

/// What a KML or KMZ file holds that the phone shows: its placemarks, paths and
/// polygons with their worlds, and tours.
pub(crate) struct KmlContent {
    pub(crate) markers: Vec<(Body, Placemark)>,
    pub(crate) paths: Vec<(Body, PlacePath)>,
    pub(crate) tours: Vec<Tour>,
    /// Pictures on the ground, each with its picture (those that could be had).
    pub(crate) overlays: Vec<(GroundOverlay, Arc<image::RgbaImage>)>,
}

/// A KML or KMZ file's content, read off the host's thread.
pub(crate) fn open_kml(
    runtime: &ServiceRuntime,
    path: String,
    lang: Lang,
    out: Slot<Result<KmlContent, String>>,
) {
    let handle = runtime.handle().clone();
    runtime.handle().spawn(async move {
        let read = handle
            .spawn_blocking(move || globecraft_data::kml::load_kml(&path, lang))
            .await
            .map_err(|error| error.to_string())
            .and_then(|read| read.map_err(|error| error.to_string()));
        let places = match read {
            Ok(places) => places,
            Err(error) => return out.put(Err(error)),
        };
        let mut overlays = Vec::new();
        for (_, overlay) in places.overlays_on(Body::Earth).take(MAX_OVERLAYS) {
            match globecraft_data::files::load_overlay_picture(&overlay.href).await {
                Ok(picture) => overlays.push((overlay.clone(), picture)),
                Err(error) => globecraft_data::log_line!("overlay {}: {error}", overlay.name),
            }
        }
        out.put(Ok(KmlContent {
            markers: crate::places::markers(&places),
            paths: placed(&places.roots, &|item| match item {
                PlaceItem::Path(path) => Some(path.clone()),
                _ => None,
            }),
            tours: placed(&places.roots, &|item| match item {
                PlaceItem::Tour(tour) => Some(tour.clone()),
                _ => None,
            })
            .into_iter()
            .map(|(_, tour)| tour)
            .collect(),
            overlays,
        }));
    });
}

/// Pictures on the ground read from one file at most (each up to 64 MiB decoded).
const MAX_OVERLAYS: usize = 4;
