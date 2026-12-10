//! Background answers the host collects on its next tick: place search (Nominatim, as
//! the desktop's search box) and KML files opened from the Files app.

use globecraft_core::{language::Lang, placemark::Placemark};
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

/// The placemarks of a KML or KMZ file, read off the host's thread.
pub(crate) fn open_kml(
    runtime: &ServiceRuntime,
    path: String,
    lang: Lang,
    out: Slot<Result<Vec<Placemark>, String>>,
) {
    runtime.handle().spawn_blocking(move || {
        let read = globecraft_data::kml::load_kml(&path, lang)
            .map(|places| places.markers(false).cloned().collect())
            .map_err(|error| error.to_string());
        out.put(read);
    });
}
