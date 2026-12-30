//! Geographic preparation for roads, buildings, AIS, predicted satellites and traffic.
mod buildings;
mod house_view;
mod poi;
mod sun_march;
mod transport;
mod trees;
mod worker;
use crate::motion;
use crate::overlays::{Ground, GroundHeights, OverlayGround, TerrainVisibility};
pub use buildings::{
    BuildingMesh, BuildingVertex, FACADE_PHOTO, FRAME_PHOTO, FramePixels, LIDAR_LEGEND_CLASSES,
    LIDAR_POINT, MAX_FACADES, NO_ROOF, WALL_FACE, lidar_class_colour, paint_buildings,
};
use emath::{Pos2, Rect, Vec2};
use globecraft_core::{camera::Basis, math::destination};
use globecraft_data::{
    buildings::BuildingSnapshot, roads::Road, satellites::Satellite, tiles::TileCache,
    traffic::TrafficTiles, vessels::Vessel,
};
pub use house_view::HouseView;
pub use poi::{PoiKey, PoiLayers, PoiShown, ProjectedPoi, ProjectedPoiLabel, ProjectedPoiLine};
use std::sync::Arc;
pub use transport::{
    ProjectedAirport, ProjectedTransport, ProjectedTransportLine, TransportLayers,
};
pub use worker::LiveWorker;

/// A layer that shows below an altitude fades in from there down to this fraction of
/// it, then stays fully visible, as the state borders do.
const FADE_FULL_RATIO: f64 = 0.5;

/// Opacity of a layer shown below `max_altitude_km` at `altitude_km`: 0 at the limit,
/// rising smoothly to 1 at `FADE_FULL_RATIO` of it.
pub fn altitude_fade(max_altitude_km: f64, altitude_km: f64) -> f32 {
    if max_altitude_km <= 0.0 {
        return 0.0;
    }
    let t = ((max_altitude_km - altitude_km) / (max_altitude_km * (1.0 - FADE_FULL_RATIO)))
        .clamp(0.0, 1.0);
    (t * t * (3.0 - 2.0 * t)) as f32
}

const VESSEL_HEADING_PROBE_KM: f64 = 2.0;
/// Dead reckoning moves a vessel along its course for at most this long after its
/// last AIS report (reports come every few seconds to minutes; a ship that stops
/// reporting is not sailed across the map).
const VESSEL_EXTRAPOLATION_MAX_SECS: f64 = 600.0;
/// Reports this old are drawn at the stale opacity.
const VESSEL_STALE_SECS: f64 = 1800.0;
/// Below this, AIS speed is mostly GPS jitter of a moored or anchored ship.
const VESSEL_MIN_MOVING_KNOTS: f64 = 0.5;
const VESSEL_MAX_SPEED_KNOTS: f64 = 60.0;
const KM_PER_NAUTICAL_MILE: f64 = 1.852;
const SECONDS_PER_HOUR: f64 = 3600.0;
const VESSEL_ICON_POINTS: f32 = 8.0;
const VESSEL_WIDTH_RATIO: f32 = 0.55;
const VESSEL_REAR_RATIO: f32 = 0.8;
const VESSEL_TAIL_RATIO: f32 = 0.65;
const MIN_HEADING_LENGTH_SQUARED: f32 = 0.0001;

#[derive(Clone, Copy, PartialEq)]
pub struct LiveView {
    pub basis: Basis,
    pub rect: Rect,
    pub altitude_km: f64,
    pub map_scale: f32,
    pub pixels_per_point: f32,
    pub traffic_width_px: usize,
    pub traffic_height_px: usize,
    /// Relief under the layers, when terrain is drawn: lines and markers sit on the
    /// ridges and valleys they follow, as borders, ruler and placemarks already do.
    pub ground: Option<OverlayGround>,
}
impl LiveView {
    /// The same camera and viewport; relief generation is compared separately because
    /// it only moves points by a few pixels and must not blank a layer while the new
    /// heights are projected.
    pub fn same_frame(&self, other: &Self) -> bool {
        self.basis == other.basis
            && self.rect == other.rect
            && self.altitude_km == other.altitude_km
            && self.map_scale == other.map_scale
            && self.pixels_per_point == other.pixels_per_point
            && self.traffic_width_px == other.traffic_width_px
            && self.traffic_height_px == other.traffic_height_px
    }
    /// How often vessels move in this view, in seconds (see [`crate::motion`]).
    pub fn vessel_step(&self) -> f64 {
        motion::step_secs(
            self.altitude_km,
            self.rect.height(),
            motion::VESSEL_SPEED_KM_S,
        )
    }
    /// How often satellites move in this view, in seconds.
    pub fn satellite_step(&self) -> f64 {
        motion::step_secs(
            self.altitude_km,
            self.rect.height(),
            motion::SATELLITE_SPEED_KM_S,
        )
    }
}
/// The basemap blocks take their colours from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BuildingImagery {
    pub provider: globecraft_data::tiles::Provider,
    pub release: u16,
    /// The tile cache's imagery generation: fine imagery arriving colours the blocks
    /// again.
    pub generation: u64,
}
#[derive(Clone)]
pub struct LiveInput {
    pub view: LiveView,
    pub roads: Option<Arc<[Road]>>,
    pub buildings: Option<Arc<BuildingSnapshot>>,
    /// Detailed national building models, drawn with the blocks and in their place.
    pub models: Option<Arc<globecraft_data::building_models::ModelSnapshot>>,
    /// LiDAR points round the view (Point clouds), drawn among the blocks.
    pub point_cloud: Option<Arc<globecraft_data::point_clouds::Cloud>>,
    /// Trees, drawn with the blocks.
    pub trees: Option<Arc<globecraft_data::trees::TreeSnapshot>>,
    /// Where the sun is (unit vector), when Sunlight is on: blocks are lit by it. The
    /// app moves it in steps, so a still view keeps its blocks between them.
    pub sun: Option<glam::DVec3>,
    /// The imagery under the blocks: they take its colours.
    pub imagery: Option<BuildingImagery>,
    pub vessels: Option<Arc<[Vessel]>>,
    pub satellites: Option<Arc<[Satellite]>>,
    pub traffic: Option<Arc<TrafficTiles>>,
    /// Railways, ferries and airports, and which of them are on.
    pub transport: Option<Arc<globecraft_data::transport::TransportSnapshot>>,
    pub transport_layers: TransportLayers,
    /// Places of interest, peaks, waters and parks, and which of them are on.
    pub poi: Option<Arc<globecraft_data::poi::PoiSnapshot>>,
    pub poi_layers: PoiLayers,
    /// The place names on screen, which keep their places (`poi::PoiShown`).
    pub poi_shown: Option<Arc<poi::PoiShown>>,
    /// The frame's drawn ground (`overlays::DepthMap`), for hiding what lies behind
    /// the relief; the frame worker adds it.
    pub depth: Option<Arc<crate::overlays::DepthMap>>,
    pub unix_secs: f64,
    /// The app's time less the wall clock (0 when live): satellites are drawn where
    /// they are at the app's time, so the timeline moves them; ships, reported
    /// live, age by the wall clock.
    pub scene_offset_secs: f64,
    /// When the input was made: building tiles fade in and out by it.
    pub now: std::time::Instant,
    /// Satellites at their height; off, on the ground below them.
    pub satellite_heights: bool,
}
fn same<T: ?Sized>(a: &Option<Arc<T>>, b: &Option<Arc<T>>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => Arc::ptr_eq(a, b),
        (None, None) => true,
        _ => false,
    }
}
impl LiveInput {
    /// The same camera and layer selection, whatever the data or time: geometry for
    /// this view stays on screen while newly arrived tile snapshots are projected
    /// (requiring the same snapshot pointers blanked the transport and places layers
    /// on every tile that arrived). A layer that is turned off, or whose data is
    /// cleared, changes presence and is hidden at once instead of after projection.
    pub fn same_view(&self, other: &Self) -> bool {
        self.view.same_frame(&other.view)
            && self.transport_layers == other.transport_layers
            && self.poi_layers == other.poi_layers
            && self.roads.is_some() == other.roads.is_some()
            && self.buildings.is_some() == other.buildings.is_some()
            && self.models.is_some() == other.models.is_some()
            && self.point_cloud.is_some() == other.point_cloud.is_some()
            && self.vessels.is_some() == other.vessels.is_some()
            && self.satellites.is_some() == other.satellites.is_some()
            && self.satellite_heights == other.satellite_heights
            && self.traffic.is_some() == other.traffic.is_some()
            && self.transport.is_some() == other.transport.is_some()
            && self.poi.is_some() == other.poi.is_some()
    }
    pub fn same_request(&self, other: &Self) -> bool {
        self.view == other.view
            && self.same_transport(other)
            && same(&self.roads, &other.roads)
            && self.same_buildings(other)
            && same(&self.vessels, &other.vessels)
            && same(&self.satellites, &other.satellites)
            && self.satellite_heights == other.satellite_heights
            && same(&self.traffic, &other.traffic)
            && (self.vessels.is_none() || self.same_vessel_time(other))
            && (self.satellites.is_none() || self.same_satellite_time(other))
    }
    /// The same blocks under the same light (the app moves the sun in steps), and
    /// no tile of them fading in or out.
    fn same_buildings(&self, other: &Self) -> bool {
        same(&self.buildings, &other.buildings)
            && same(&self.models, &other.models)
            && same(&self.point_cloud, &other.point_cloud)
            && same(&self.trees, &other.trees)
            && self.imagery == other.imagery
            && self.sun == other.sun
            && (self.now == other.now || !self.buildings_fading())
    }
    /// Whether a building tile is fading in or out.
    fn buildings_fading(&self) -> bool {
        self.buildings
            .as_ref()
            .is_some_and(|snapshot| snapshot.fading(self.now))
            || self
                .trees
                .as_ref()
                .is_some_and(|snapshot| snapshot.fading(self.now))
    }
    fn same_transport(&self, other: &Self) -> bool {
        same(&self.transport, &other.transport)
            && self.transport_layers == other.transport_layers
            && same(&self.poi, &other.poi)
            && self.poi_layers == other.poi_layers
            && same(&self.poi_shown, &other.poi_shown)
    }
    fn same_vessel_time(&self, other: &Self) -> bool {
        let step = self.view.vessel_step();
        motion::tick(self.unix_secs, step) == motion::tick(other.unix_secs, step)
    }
    fn same_satellite_time(&self, other: &Self) -> bool {
        let step = self.view.satellite_step();
        motion::tick(self.satellite_unix(), step) == motion::tick(other.satellite_unix(), step)
    }
    /// The moment satellites are drawn for: the app's time.
    pub fn satellite_unix(&self) -> f64 {
        self.unix_secs + self.scene_offset_secs
    }
}

pub struct ProjectedRoad {
    pub source_index: usize,
    pub segments: Vec<Vec<Pos2>>,
}
pub struct ProjectedVessel {
    pub source_index: usize,
    pub position: Pos2,
    pub icon: [Pos2; 4],
    /// Dimmed as the last AIS report ages.
    pub opacity: f32,
}
pub struct ProjectedSatellite {
    pub source_index: usize,
    /// Where the satellite is, at its height.
    pub position: Pos2,
    /// The point on the ground below it, when that is in front of the camera.
    pub ground: Option<Pos2>,
    pub altitude_km: f64,
    /// Whether the sun shines on it (outside the Earth's shadow, F2): those catching
    /// the light over a dark ground are the ones seen at dusk.
    pub sunlit: bool,
    /// Whether the satellite itself is in the view. Satellites out of it are kept
    /// when the ground below them is in it, for the line down to it (user,
    /// 2026-11-08): only that line is drawn.
    pub in_view: bool,
    /// The craft flying with it (docked, or in close formation), drawn as this one:
    /// their indices in the satellites.
    pub together: Vec<usize>,
}
pub struct LiveGeometry {
    pub input: LiveInput,
    pub roads: Arc<Vec<ProjectedRoad>>,
    pub buildings: Arc<BuildingMesh>,
    pub vessels: Arc<Vec<ProjectedVessel>>,
    pub satellites: Arc<Vec<ProjectedSatellite>>,
    pub traffic: Option<Arc<Vec<u8>>>,
    pub transport: Arc<ProjectedTransport>,
    pub poi: Arc<ProjectedPoi>,
}
#[derive(Default)]
pub struct LivePreparer {
    latest: Option<Arc<LiveGeometry>>,
    /// Where the relief heights come from when the view asks for them, and the
    /// imagery the blocks take their colours from.
    tiles: Option<Arc<TileCache>>,
    /// The blocks keep their corners' places in the world (`keeping_world`).
    keep_world: bool,
}
impl LivePreparer {
    /// A preparer that can raise live layers onto the relief from `cache`'s
    /// elevation tiles and colour blocks from its imagery.
    pub fn with_elevation(cache: Arc<TileCache>) -> Self {
        Self {
            tiles: Some(cache),
            ..Self::default()
        }
    }
    /// The blocks made to be seen again from elsewhere (`BuildingMesh::reprojected`),
    /// and taken a little past the view's edges: the phone draws its moving frames so.
    pub fn keeping_world(self) -> Self {
        Self {
            keep_world: true,
            ..self
        }
    }
    pub fn prepare(&mut self, input: LiveInput) -> Arc<LiveGeometry> {
        if let Some(old) = &self.latest
            && old.input.same_request(&input)
        {
            return old.clone();
        }
        let heights = GroundHeights::new(
            self.tiles.as_deref(),
            input.view.ground,
            input.view.altitude_km,
        );
        let ground = heights.as_ref().map(|heights| heights as &dyn Ground);
        let previous = self
            .latest
            .as_ref()
            .filter(|old| old.input.view.same_frame(&input.view));
        // Ground-following layers also need the same relief generation and altitude.
        let on_ground = self
            .latest
            .as_ref()
            .filter(|old| old.input.view == input.view);
        let roads = on_ground
            .filter(|old| same(&old.input.roads, &input.roads))
            .map(|old| old.roads.clone())
            .unwrap_or_else(|| Arc::new(project_roads(&input, ground)));
        let buildings = on_ground
            .filter(|old| old.input.same_buildings(&input))
            .map(|old| old.buildings.clone())
            .unwrap_or_else(|| {
                Arc::new(buildings::project_keeping(
                    &input,
                    ground,
                    self.tiles.as_deref(),
                    self.keep_world,
                ))
            });
        let vessels = previous
            .filter(|old| {
                same(&old.input.vessels, &input.vessels) && old.input.same_vessel_time(&input)
            })
            .map(|old| old.vessels.clone())
            .unwrap_or_else(|| Arc::new(project_vessels(&input, ground)));
        let satellites = previous
            .filter(|old| {
                same(&old.input.satellites, &input.satellites)
                    && old.input.satellite_heights == input.satellite_heights
                    && old.input.same_satellite_time(&input)
            })
            .map(|old| old.satellites.clone())
            .unwrap_or_else(|| Arc::new(project_satellites(&input)));
        let traffic =
            if let Some(old) = previous.filter(|old| same(&old.input.traffic, &input.traffic)) {
                old.traffic.clone()
            } else {
                input.traffic.as_ref().map(|tiles| {
                    Arc::new(crate::weather::project_traffic_tiles(
                        &input.view.basis,
                        input.view.rect,
                        input.view.traffic_width_px,
                        input.view.traffic_height_px,
                        tiles,
                    ))
                })
            };
        let reused = on_ground.filter(|old| old.input.same_transport(&input));
        let transport = reused
            .map(|old| old.transport.clone())
            .unwrap_or_else(|| Arc::new(transport::project(&input, ground)));
        let poi = reused
            .map(|old| old.poi.clone())
            .unwrap_or_else(|| Arc::new(poi::project(&input, ground)));
        let geometry = Arc::new(LiveGeometry {
            input,
            roads,
            buildings,
            vessels,
            satellites,
            traffic,
            transport,
            poi,
        });
        self.latest = Some(geometry.clone());
        geometry
    }
}
fn project_roads(input: &LiveInput, ground: Option<&dyn Ground>) -> Vec<ProjectedRoad> {
    let Some(roads) = &input.roads else {
        return Vec::new();
    };
    let visibility = TerrainVisibility::new(&input.view.basis, ground)
        .map(|visibility| visibility.with_depth(input.depth.as_deref(), input.view.rect));
    roads
        .iter()
        .enumerate()
        .map(|(source_index, road)| {
            // Each piece is clipped to the view in f64 (roadmap 1.9): a road beside a
            // tilted close-up camera projects millions of points off screen, where f32
            // steps made the visible part jitter. Clipped pieces that still meet stay
            // one polyline.
            let clip = input
                .view
                .rect
                .expand(crate::overlays::SEGMENT_CLIP_MARGIN_POINTS);
            let mut segments: Vec<Vec<Pos2>> = Vec::new();
            let mut visible: Vec<Pos2> = Vec::new();
            let mut previous = None;
            for &(lat, lon) in &road.points {
                let current = crate::overlays::project_unhidden(
                    &input.view.basis,
                    input.view.rect,
                    ground,
                    visibility.as_ref(),
                    lat,
                    lon,
                );
                let piece = previous
                    .zip(current)
                    .and_then(|(a, b)| crate::overlays::clip_segment([a, b], clip));
                match piece {
                    Some([a, b]) if visible.last() == Some(&a) => visible.push(b),
                    Some([a, b]) => {
                        if !visible.is_empty() {
                            segments.push(std::mem::take(&mut visible));
                        }
                        visible.extend([a, b]);
                    }
                    None if !visible.is_empty() => segments.push(std::mem::take(&mut visible)),
                    None => {}
                }
                previous = current;
            }
            if !visible.is_empty() {
                segments.push(visible);
            }
            ProjectedRoad {
                source_index,
                segments,
            }
        })
        .collect()
}
fn project_vessels(input: &LiveInput, ground: Option<&dyn Ground>) -> Vec<ProjectedVessel> {
    let Some(vessels) = &input.vessels else {
        return Vec::new();
    };
    let view = input.view;
    let visibility = TerrainVisibility::new(&view.basis, ground)
        .map(|visibility| visibility.with_depth(input.depth.as_deref(), view.rect));
    vessels
        .iter()
        .enumerate()
        .filter_map(|(source_index, ship)| {
            let age = (input.unix_secs - ship.observed_unix).max(0.0);
            let (lat, lon) = dead_reckon(ship, age);
            let at = view
                .basis
                .project(view.basis.surface_position(lat, lon), view.rect)?;
            // On screen first: the line-of-sight test is the expensive part.
            if !view.rect.contains(at)
                || visibility
                    .as_ref()
                    .is_some_and(|visibility| !visibility.visible(lat, lon))
            {
                return None;
            }
            // Preserve the original 2 km course probe; project it onto the selected model.
            let (lat, lon) = destination(lat, lon, ship.course, VESSEL_HEADING_PROBE_KM);
            let forward = view
                .basis
                .project(view.basis.surface_position(lat, lon), view.rect)
                .map(|p| p - at)
                .filter(|v| v.length_sq() > MIN_HEADING_LENGTH_SQUARED)
                .map(|v| v.normalized() * VESSEL_ICON_POINTS * view.map_scale)
                .unwrap_or(Vec2::new(0.0, -VESSEL_ICON_POINTS * view.map_scale));
            let right = Vec2::new(-forward.y, forward.x) * VESSEL_WIDTH_RATIO;
            Some(ProjectedVessel {
                opacity: motion::age_opacity(age, VESSEL_EXTRAPOLATION_MAX_SECS, VESSEL_STALE_SECS),
                source_index,
                position: at,
                icon: [
                    at + forward,
                    at + right - forward * VESSEL_REAR_RATIO,
                    at - forward * VESSEL_TAIL_RATIO,
                    at - right - forward * VESSEL_REAR_RATIO,
                ],
            })
        })
        .collect()
}
/// Where `ship` is `age` seconds after its report, sailing its course at its speed.
fn dead_reckon(ship: &Vessel, age: f64) -> (f64, f64) {
    let knots = ship.speed_knots.unwrap_or(0.0);
    if !(VESSEL_MIN_MOVING_KNOTS..=VESSEL_MAX_SPEED_KNOTS).contains(&knots)
        || !ship.course.is_finite()
    {
        return (ship.lat, ship.lon);
    }
    let km =
        knots * KM_PER_NAUTICAL_MILE / SECONDS_PER_HOUR * age.min(VESSEL_EXTRAPOLATION_MAX_SECS);
    destination(ship.lat, ship.lon, ship.course, km)
}
/// Satellites where they are: at their height above the ground, hidden only where
/// the Earth stands in front of them, with the point below them when it shows.
fn project_satellites(input: &LiveInput) -> Vec<ProjectedSatellite> {
    let Some(satellites) = &input.satellites else {
        return Vec::new();
    };
    let view = input.view;
    // Craft flying together are drawn once, as the station they are docked to.
    let now: Vec<(usize, globecraft_data::satellites::SatellitePosition)> = satellites
        .iter()
        .enumerate()
        .filter_map(|(index, sat)| sat.position(input.satellite_unix()).map(|at| (index, at)))
        .collect();
    let positions: Vec<_> = now.iter().map(|(_, at)| *at).collect();
    let norads: Vec<&str> = now
        .iter()
        .map(|(index, _)| satellites[*index].norad.as_str())
        .collect();
    let drawn_as = globecraft_data::satellites::together(&positions, &norads);
    let mut together: Vec<Vec<usize>> = vec![Vec::new(); now.len()];
    for (member, leader) in drawn_as.iter().enumerate() {
        if member != *leader {
            together[*leader].push(now[member].0);
        }
    }
    now.iter()
        .enumerate()
        .filter(|(k, _)| drawn_as[*k] == *k)
        .filter_map(|(k, (source_index, at))| {
            let (source_index, at) = (*source_index, *at);
            let position = if input.satellite_heights {
                view.basis.project_above(
                    view.basis.raised_position(at.lat, at.lon, at.altitude_km),
                    view.rect,
                )?
            } else {
                view.basis
                    .project(view.basis.surface_position(at.lat, at.lon), view.rect)?
            };
            let ground = view
                .basis
                .project(view.basis.surface_position(at.lat, at.lon), view.rect);
            let in_view = view.rect.contains(position);
            let ground_in_view =
                input.satellite_heights && ground.is_some_and(|ground| view.rect.contains(ground));
            (in_view || ground_in_view).then_some(ProjectedSatellite {
                source_index,
                position,
                ground,
                altitude_km: at.altitude_km,
                sunlit: !globecraft_core::math::in_earths_shadow(
                    at.lat,
                    at.lon,
                    at.altitude_km,
                    input.satellite_unix(),
                ),
                in_view,
                together: std::mem::take(&mut together[k]),
            })
        })
        .collect()
}

#[cfg(test)]
mod tests;
