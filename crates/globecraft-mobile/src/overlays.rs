//! Borders and place names for the phone (mobile plan, Phase 2). The desktop draws them
//! with egui; here the render worker prepares their screen geometry with each frame
//! (`OverlayPreparer`, the desktop's own) and the host draws it natively: lines as
//! segments, names with the system's fonts, which also decide which names fit.

use globecraft_core::language::Lang;
use globecraft_data::{
    boundaries::{
        BoundaryData, BoundaryLoader, BoundaryUpdates, LabelKind, OsmTileView, StatusLog,
        load_boundaries_async,
    },
    runtime::ServiceRuntime,
};
use globecraft_render::overlays::{BorderKind, OverlayGeometry, PreparedName};
use std::sync::Arc;

/// The border tiles' disk cache (the desktop's default under Settings › Cache).
const BORDER_CACHE_BYTES: u64 = 256 * 1024 * 1024;

/// One name on screen, in points, by priority (countries first, then by rank).
pub struct Label {
    pub x: f32,
    pub y: f32,
    /// 0 country, 1 state, 2 city, 6 the city one is in, held in view away from its place.
    pub kind: u8,
    pub text: String,
}

/// The overlays of the frame on screen.
#[derive(Default)]
pub struct OverlayFrame {
    /// Segments as x0, y0, x1, y1, kind (0 country, 1 state, 2 municipal, 3 disputed),
    /// in points.
    pub lines: Vec<f32>,
    pub labels: Vec<Label>,
}

pub(crate) struct Boundaries {
    loader: BoundaryLoader,
    updates: BoundaryUpdates,
    pub(crate) data: Arc<BoundaryData>,
}

impl Boundaries {
    pub(crate) fn start(runtime: &ServiceRuntime) -> std::io::Result<Self> {
        // The host ticks while borders load (`is_loading`) and takes new data then:
        // nothing to wake.
        let log: StatusLog = Arc::default();
        let (patches, loader) = load_boundaries_async(log, runtime.handle(), || {});
        let updates = BoundaryUpdates::new(patches, || {})?;
        Ok(Self {
            loader,
            updates,
            data: Arc::new(BoundaryData::default()),
        })
    }

    /// Takes newly prepared data and streams border tiles around the camera.
    pub(crate) fn update(&mut self, cam: &globecraft_core::camera::Cam, shown: bool) -> bool {
        self.loader.request_osm_tiles(OsmTileView {
            enabled: shown,
            lat: cam.lat,
            lon: cam.lon,
            altitude_km: cam.alt,
            tilt_deg: cam.tilt,
            cache_limit_bytes: BORDER_CACHE_BYTES,
            load_ahead: false,
            states_visible: shown,
        });
        match self.updates.take_latest() {
            Some(snapshot) => {
                self.data = snapshot.data;
                true
            }
            None => false,
        }
    }

    pub(crate) fn is_loading(&self) -> bool {
        self.loader.is_loading()
    }
}

/// The host's view of prepared geometry: names in `lang`.
pub(crate) fn frame_overlays(geometry: &OverlayGeometry, lang: Lang) -> OverlayFrame {
    let mut lines = Vec::with_capacity(geometry.borders.len() * 5);
    for (kind, [a, b]) in &geometry.borders {
        let kind = match kind {
            BorderKind::Country => 0.0,
            BorderKind::StateBig | BorderKind::State => 1.0,
            BorderKind::City => 2.0,
            BorderKind::Disputed => 3.0,
        };
        lines.extend_from_slice(&[a.x, a.y, b.x, b.y, kind]);
    }
    let labels = geometry
        .labels
        .iter()
        .map(|prepared| {
            let label = geometry.name(prepared);
            let held = matches!(prepared.name, PreparedName::Held(_));
            Label {
                x: prepared.position.x,
                y: prepared.position.y,
                kind: match label.kind {
                    LabelKind::Country => 0,
                    LabelKind::State => 1,
                    // Held away from its place: written without a town's dot.
                    LabelKind::City if held => 6,
                    LabelKind::City => 2,
                },
                text: label.text(lang).to_owned(),
            }
        })
        .collect();
    OverlayFrame { lines, labels }
}

impl OverlayFrame {
    /// The names as JSON lines for the hosts: `[{"x":…,"y":…,"k":0,"t":"Brazil"},…]`.
    pub fn labels_json(&self) -> String {
        let labels: Vec<_> = self
            .labels
            .iter()
            .map(|label| {
                serde_json::json!({
                    "x": label.x, "y": label.y, "k": label.kind, "t": label.text,
                })
            })
            .collect();
        serde_json::Value::Array(labels).to_string()
    }
}
