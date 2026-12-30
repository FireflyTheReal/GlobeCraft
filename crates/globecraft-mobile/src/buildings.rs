//! 3D buildings on the phone: the desktop's Overture blocks, national 3D models and
//! trees round the camera, projected for each frame and painted into its pixels on
//! the frame worker (`live_layers::paint_buildings`), since the phone shows frames as
//! pixels and has no depth pass of its own.
use globecraft_core::camera::{Basis, Cam};
use globecraft_data::building_models::{BuildingModels, ModelSnapshot, SOURCES};
use globecraft_data::buildings::{BuildingSnapshot, BuildingTiles};
use globecraft_data::runtime::ServiceRuntime;
use globecraft_data::tiles::Provider;
use globecraft_data::trees::{TreeSnapshot, TreeTiles};
use globecraft_render::live_layers::{BuildingImagery, LiveInput, LiveView};
use globecraft_render::overlays::OverlayGround;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// The sun moves the blocks' light in steps of this many seconds, as on the desktop,
/// so a still view keeps its frame between them.
const SUN_STEP_SECS: f64 = 60.0;

/// The building data round the camera, and whether any arrived since last asked.
#[derive(Default)]
pub(crate) struct Buildings {
    tiles: BuildingTiles,
    models: BuildingModels,
    trees: TreeTiles,
    blocks: Option<Arc<BuildingSnapshot>>,
    model_tiles: Option<Arc<ModelSnapshot>>,
    tree_tiles: Option<Arc<TreeSnapshot>>,
    arrived: Arc<AtomicBool>,
}

/// What a frame's buildings are drawn with, besides the camera.
pub(crate) struct FrameLook {
    pub basis: Basis,
    pub width: usize,
    pub height: usize,
    pub cam: Cam,
    /// Sunlight is on: the blocks are lit by the sun at the app's time.
    pub sunlight: bool,
    pub imagery: Option<BuildingImagery>,
    pub ground: Option<OverlayGround>,
    pub unix_secs: f64,
}

impl Buildings {
    /// Loads the buildings round `cam` while `on`, and the trees while `trees` (on the
    /// Earth); true when what is drawn changed (new tiles arrived, or a layer went on
    /// or off).
    pub fn update(&mut self, runtime: &ServiceRuntime, on: bool, trees: bool, cam: &Cam) -> bool {
        let view = globecraft_data::ViewQuery::from(*cam);
        let arrived = self.arrived.clone();
        let wake = move || arrived.store(true, Ordering::Release);
        self.tiles.update(runtime, on, view, wake.clone());
        // Every national model the desktop has, as its Data Sources default.
        self.models
            .update(runtime, on, [true; SOURCES.len()], view, wake.clone());
        self.trees.update(runtime, trees, view, wake);
        let before = (
            self.blocks.clone(),
            self.model_tiles.clone(),
            self.tree_tiles.clone(),
        );
        self.blocks = on.then(|| self.tiles.shared_snapshot()).flatten();
        self.model_tiles = on.then(|| self.models.snapshot()).flatten();
        self.tree_tiles = trees.then(|| self.trees.shared_snapshot()).flatten();
        let now = std::time::Instant::now();
        let fading = self.blocks.as_ref().is_some_and(|s| s.fading(now))
            || self.tree_tiles.as_ref().is_some_and(|s| s.fading(now));
        let changed = !same(&before.0, &self.blocks)
            || !same(&before.1, &self.model_tiles)
            || !same(&before.2, &self.tree_tiles);
        self.arrived.swap(false, Ordering::AcqRel) || changed || fading
    }

    /// Whether national models are still on their way.
    /// The tiles of blocks around, which stop who walks.
    pub(crate) fn houses(&self) -> Vec<Arc<globecraft_data::buildings::BuildingTile>> {
        (self.blocks.as_ref()).map_or_else(Vec::new, |blocks| blocks.tiles.clone())
    }

    pub fn loading(&self) -> bool {
        self.models.loading()
    }

    /// The input the frame worker projects them from, when any are loaded. The view
    /// is the frame's own pixels, one pixel a point.
    pub fn input(&self, look: FrameLook) -> Option<LiveInput> {
        if self.blocks.is_none() && self.model_tiles.is_none() && self.tree_tiles.is_none() {
            return None;
        }
        let rect = emath::Rect::from_min_size(
            emath::Pos2::ZERO,
            emath::vec2(look.width as f32, look.height as f32),
        );
        Some(LiveInput {
            view: LiveView {
                basis: look.basis,
                rect,
                altitude_km: look.cam.alt,
                map_scale: 1.0,
                pixels_per_point: 1.0,
                traffic_width_px: look.width.max(1),
                traffic_height_px: look.height.max(1),
                ground: look.ground,
            },
            roads: None,
            buildings: self.blocks.clone(),
            models: self.model_tiles.clone(),
            point_cloud: None,
            trees: self.tree_tiles.clone(),
            sun: look.sunlight.then(|| {
                let time = (look.unix_secs / SUN_STEP_SECS).floor() * SUN_STEP_SECS;
                let (latitude, longitude) = globecraft_core::math::subsolar(time);
                globecraft_core::math::ll_to_v3(latitude, longitude)
            }),
            imagery: look.imagery,
            vessels: None,
            satellites: None,
            traffic: None,
            transport: None,
            transport_layers: Default::default(),
            poi: None,
            poi_layers: Default::default(),
            poi_shown: None,
            depth: None,
            unix_secs: look.unix_secs,
            scene_offset_secs: 0.0,
            now: std::time::Instant::now(),
            satellite_heights: false,
        })
    }
}

fn same<T: ?Sized>(a: &Option<Arc<T>>, b: &Option<Arc<T>>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => Arc::ptr_eq(a, b),
        (None, None) => true,
        _ => false,
    }
}

/// The imagery the blocks take their colours from, when the basemap is imagery.
pub(crate) fn imagery(
    basemap: Provider,
    release: u16,
    cache: &globecraft_data::tiles::TileCache,
) -> Option<BuildingImagery> {
    basemap.is_imagery().then(|| BuildingImagery {
        provider: basemap,
        release,
        generation: cache.imagery_generation(),
    })
}
