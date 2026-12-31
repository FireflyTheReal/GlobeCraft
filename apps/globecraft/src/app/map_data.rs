//! The map data layers (roadmap 10.2: one of the feature states split out of `App`).
use super::{buildings, live_layers, roads, street_photos};
use eframe::egui;
use globecraft_data::runtime::ServiceRuntime;

/// What the map data layers need to know of the view, each frame.
pub(super) struct MapDataQuery {
    /// The globe shows the Earth (not another world or the flat map).
    pub(super) earth: bool,
    /// The camera: latitude, longitude, altitude (km) and tilt (degrees).
    pub(super) view: globecraft_data::ViewQuery,
    /// A transport layer shows.
    pub(super) transport: bool,
    /// Railways or airports show (not only ferries).
    pub(super) rail_or_airports: bool,
    /// A places of interest layer shows.
    pub(super) poi: bool,
    pub(super) roads: bool,
    pub(super) buildings: bool,
    /// Which national 3D building models are used (`data.buildings`).
    pub(super) building_models: [bool; globecraft_data::building_models::SOURCES.len()],
    /// Whether with their own photographs (`data.buildingPhotos`).
    pub(super) building_photos: bool,
    /// Street-level photos show.
    pub(super) photos: bool,
    /// So do the photos on Wikimedia Commons.
    pub(super) commons: bool,
    /// Somebody wants to take off from a runway around here.
    pub(super) runways: Option<(f64, f64)>,
}

/// Roads, buildings, transport and places of interest: their tiles around the view and the
/// shapes drawn from them.
#[derive(Default)]
pub(super) struct MapDataState {
    pub(super) transport: globecraft_data::transport::TransportTiles,
    pub(super) transport_shapes: live_layers::TransportShapes,
    /// The runways around a place, while somebody wants to take off (`flying`).
    pub(super) runways: globecraft_data::transport::TransportTiles,
    pub(super) poi: globecraft_data::poi::PoiTiles,
    pub(super) poi_shapes: live_layers::PoiShapes,
    pub(super) roads: roads::RoadOverlay,
    pub(super) buildings: buildings::BuildingOverlay,
    pub(super) photos: street_photos::StreetPhotoState,
}

impl MapDataState {
    /// Loads the tiles around the view for the layers that show, and wakes the
    /// interface when they land.
    pub(super) fn update(
        &mut self,
        runtime: &ServiceRuntime,
        ctx: &egui::Context,
        query: MapDataQuery,
    ) {
        let wake = || {
            let ctx = ctx.clone();
            move || ctx.request_repaint()
        };
        self.transport.update(
            runtime,
            globecraft_data::transport::TransportQuery {
                enabled: query.earth && query.transport,
                rail_or_airports: query.rail_or_airports,
                view: query.view,
            },
            wake(),
        );
        self.runways
            .look_for_runways(runtime, query.runways, wake());
        self.poi
            .update(runtime, query.earth && query.poi, query.view, wake());
        let roads = query.earth && query.roads;
        self.roads.tiles.update(runtime, roads, query.view, wake());
        self.roads.current = if roads {
            self.roads.tiles.roads()
        } else {
            None
        };
        let buildings = query.earth && query.buildings;
        self.buildings
            .tiles
            .update(runtime, buildings, query.view, wake());
        self.buildings.current = if buildings {
            self.buildings.tiles.shared_snapshot()
        } else {
            None
        };
        let photos = query.building_photos && self.buildings.photographs();
        self.buildings.models.set_photos(photos);
        self.buildings.models.update(
            runtime,
            buildings,
            query.building_models,
            query.view,
            wake(),
        );
        self.buildings.models_current = self.buildings.models.snapshot();
        self.buildings
            .trees
            .update(runtime, buildings, query.view, wake());
        self.buildings.trees_current = if buildings {
            self.buildings.trees.shared_snapshot()
        } else {
            None
        };
        self.photos.update(
            runtime,
            ctx,
            query.earth,
            (query.photos, query.commons),
            query.view,
        );
        // Their tiles fade in and out: drawn again until they are done.
        let now = std::time::Instant::now();
        if self
            .buildings
            .current
            .as_ref()
            .is_some_and(|snapshot| snapshot.fading(now))
            || self
                .buildings
                .trees_current
                .as_ref()
                .is_some_and(|snapshot| snapshot.fading(now))
        {
            ctx.request_repaint();
        }
    }
}
