//! A tiled vector layer (D5, the vector rebuild's seam, roadmap 3.3): a tile type and
//! the spec it streams from. Streaming, the altitude it shows below, its status and its
//! snapshots are the same for every layer, so a new layer is its spec, its decoding,
//! and what render and the app draw from its tiles.
use super::{Snapshot, Spec, TileStream, View};
use std::sync::Arc;

/// What a tiled layer has of the view, for its line in the Layers pane.
#[derive(Clone, Debug, PartialEq)]
pub enum LayerStatus {
    /// The camera is above the layer's highest altitude (km).
    TooHigh {
        max_altitude_km: f64,
    },
    Failed(String),
    Loading,
    Ready,
}

impl LayerStatus {
    /// From a layer's highest altitude, the camera's, its error and its downloads.
    pub(crate) fn of(
        max_altitude_km: f64,
        altitude_km: f64,
        error: Option<String>,
        loading: bool,
    ) -> Self {
        if altitude_km > max_altitude_km {
            Self::TooHigh { max_altitude_km }
        } else if let Some(error) = error {
            Self::Failed(error)
        } else if loading {
            Self::Loading
        } else {
            Self::Ready
        }
    }
}

/// A layer's tile, with the one set it streams from.
pub trait LayerTile: Send + Sync + Sized + 'static {
    const SPEC: &'static Spec<Self>;
}

/// One tiled vector layer: call [`Self::update`] every frame. Its stream (with its
/// disk file) starts when it is first shown.
pub struct TiledLayer<T: Send + Sync + 'static> {
    spec: &'static Spec<T>,
    stream: Option<TileStream<T>>,
}

impl<T: LayerTile> Default for TiledLayer<T> {
    fn default() -> Self {
        Self::with_spec(T::SPEC)
    }
}

impl<T: Send + Sync + 'static> TiledLayer<T> {
    /// A layer of a tile type streamed from more than one set (street photos).
    pub(crate) const fn with_spec(spec: &'static Spec<T>) -> Self {
        Self { spec, stream: None }
    }

    /// Keeps the tiles around `view` while `enabled` and the camera is no higher than
    /// the spec's `max_altitude_km`; else lets them go.
    pub fn update(
        &mut self,
        runtime: &crate::runtime::ServiceRuntime,
        enabled: bool,
        view: crate::ViewQuery,
        repaint: impl Fn() + Send + Sync + Clone + 'static,
    ) {
        self.update_from(runtime, enabled, view, self.spec.min_zoom, repaint);
    }

    /// As [`Self::update`], with tiles at least as fine as `floor`.
    pub(crate) fn update_from(
        &mut self,
        runtime: &crate::runtime::ServiceRuntime,
        enabled: bool,
        view: crate::ViewQuery,
        floor: u8,
        repaint: impl Fn() + Send + Sync + Clone + 'static,
    ) {
        let spec = self.spec;
        if !enabled || view.altitude_km > spec.max_altitude_km {
            if let Some(stream) = &mut self.stream {
                stream.hide();
            }
            return;
        }
        self.stream
            .get_or_insert_with(|| TileStream::new(spec))
            .update(runtime, View { at: view, floor }, repaint);
    }

    /// The tiles to draw, when something is loaded: the same snapshot while they do
    /// not change, so its projection is reused.
    pub fn shared_snapshot(&self) -> Option<Arc<Snapshot<T>>> {
        self.stream.as_ref().and_then(TileStream::shared_snapshot)
    }

    /// Why nothing shows yet, if something is wrong.
    pub fn error(&self) -> Option<String> {
        self.stream.as_ref()?.error()
    }

    /// Whether downloads are running.
    pub fn loading(&self) -> bool {
        self.stream.as_ref().is_some_and(TileStream::loading)
    }

    /// What it has of a view from `altitude_km`.
    pub fn status(&self, altitude_km: f64) -> LayerStatus {
        LayerStatus::of(
            self.spec.max_altitude_km,
            altitude_km,
            self.error(),
            self.loading(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_layer_reports_its_altitude_then_errors_then_downloads() {
        // A layer never shown has no stream: ready below its altitude, too high above.
        let names = crate::boundaries::PlaceNameTiles::default();
        let max_altitude_km = crate::boundaries::place_names::MAX_ALTITUDE_KM;
        assert!(names.stream.is_none());
        assert_eq!(names.status(max_altitude_km / 2.0), LayerStatus::Ready);
        assert_eq!(
            names.status(max_altitude_km + 1.0),
            LayerStatus::TooHigh { max_altitude_km }
        );
        // Too high comes first, then an error, then downloads.
        let failed = || Some("offline".to_owned());
        assert_eq!(
            LayerStatus::of(5.0, 6.0, failed(), true),
            LayerStatus::TooHigh {
                max_altitude_km: 5.0
            }
        );
        assert_eq!(
            LayerStatus::of(5.0, 4.0, failed(), true),
            LayerStatus::Failed("offline".into())
        );
        assert_eq!(LayerStatus::of(5.0, 4.0, None, true), LayerStatus::Loading);
    }
}
