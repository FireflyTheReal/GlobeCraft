//! The desktop's OpenStreetMap layers from vector tiles: roads, railways, ferries and
//! runways, places of interest, peaks, waters and parks, and street-level photos.
//! The data crate streams the tiles round the view (`TiledLayer`); here they become
//! the phone's dots, names and lines.

use crate::layers::{Info, Mark, Path};
use globecraft_data::{
    ViewQuery,
    poi::{PoiLineKind, PoiTiles, PointKind},
    roads::RoadTiles,
    runtime::ServiceRuntime,
    street_photos::{
        PhotoSnapshot, PhotoSource, PhotoTiles,
        coverage::{Coverage, CoverageLine},
        filter::PhotoFilter,
    },
    transport::{LineKind, TransportQuery, TransportTiles},
};
use std::sync::Arc;

/// Lines and points one of these layers draws at most.
const MAX_LINES: usize = 4_000;
const MAX_POINTS: usize = 1_500;
/// Roads with photos are drawn this far around the view's middle at least (km), and so
/// many times as far as the camera is high; this many of their points at most.
const ROADS_WITHIN_KM: f64 = 1.2;
const ROADS_WITHIN_ALTITUDES: f64 = 2.5;
const MAX_ROAD_POINTS: usize = 30_000;
/// Higher than this (km) they are drawn thinner.
const THIN_FROM_KM: f64 = 4.0;
/// Roads with 360° photos, and with ordinary ones only.
const ROUND_ROAD: [u8; 3] = [40, 135, 255];
const FLAT_ROAD: [u8; 3] = [130, 180, 240];
/// Places of interest are named down to this rank (1 the most important).
const NAMED_POI_RANK: u32 = 2;

/// Which of these layers are on.
#[derive(Clone, Copy, Default)]
pub(crate) struct Shown {
    pub(crate) roads: bool,
    pub(crate) transport: bool,
    pub(crate) poi: bool,
    pub(crate) peaks: bool,
    pub(crate) waters: bool,
    pub(crate) parks: bool,
    pub(crate) photos: bool,
    pub(crate) commons: bool,
}

#[derive(Default)]
pub(crate) struct Vectors {
    roads: RoadTiles,
    road_list: Option<Arc<[globecraft_data::roads::Road]>>,
    transport: TransportTiles,
    poi: PoiTiles,
    photos: PhotoTiles,
    coverage: Coverage,
    filter: PhotoFilter,
    /// The view's middle and the camera's height (km).
    view: (f64, f64, f64),
    shown: Shown,
}

/// Each source's own colour, as on the desktop: Panoramax's, Mapillary's, Commons', and
/// the user's own photos'.
fn photo_colour(source: PhotoSource) -> [u8; 3] {
    match source {
        PhotoSource::Panoramax => [255, 170, 40],
        PhotoSource::Mapillary => [5, 203, 99],
        PhotoSource::Commons => [178, 112, 255],
        PhotoSource::Own => [255, 92, 150],
    }
}

impl Vectors {
    pub(crate) fn update(&mut self, runtime: &ServiceRuntime, shown: Shown, view: ViewQuery) {
        self.shown = shown;
        self.roads.update(runtime, shown.roads, view, || {});
        self.road_list = if shown.roads {
            self.roads.roads()
        } else {
            None
        };
        self.transport.update(
            runtime,
            TransportQuery {
                enabled: shown.transport,
                rail_or_airports: shown.transport,
                view,
            },
            || {},
        );
        let poi = shown.poi || shown.peaks || shown.waters || shown.parks;
        self.poi.update(runtime, poi, view, || {});
        self.photos.update(runtime, shown.photos, view, || {});
        self.coverage.update(runtime, shown.photos, view, || {});
        self.view = (view.latitude, view.longitude, view.altitude_km);
        self.photos
            .update_commons(runtime, shown.commons, view, || {});
    }

    /// Whether the photos and the roads with them show, until the next update.
    pub(crate) fn show_photos(&mut self, on: bool) {
        self.shown.photos = on;
    }

    /// Which photos, and roads with them, are wanted.
    pub(crate) fn filter_photos(&mut self, filter: PhotoFilter) {
        self.filter = filter;
        self.coverage.set_filter(filter);
    }

    /// The tiles of the photo layers that are on.
    fn photo_snapshots(&self) -> Vec<std::sync::Arc<PhotoSnapshot>> {
        let street = self.shown.photos.then(|| self.photos.shared_snapshots());
        let commons = self.photos.commons().filter(|_| self.shown.commons);
        let own = self.photos.own().filter(|_| self.shown.photos);
        (street.into_iter().flatten().chain(commons).chain(own)).collect()
    }

    /// The street-level photos round the view, while their layer is on.
    pub(crate) fn photos(&self) -> Vec<globecraft_data::street_photos::Photo> {
        if !self.shown.photos && !self.shown.commons {
            return Vec::new();
        }
        (self.photo_snapshots().iter())
            .flat_map(|snapshot| &snapshot.tiles)
            .flat_map(|tile| tile.photos.iter().cloned())
            .filter(|photo| self.filter.takes(photo))
            .collect()
    }

    pub(crate) fn marks(&self) -> Vec<Mark> {
        let mut marks = Vec::new();
        let shown = self.shown;
        if let Some(snapshot) = self.poi.shared_snapshot() {
            for point in snapshot.tiles.iter().flat_map(|tile| &tile.points) {
                let (on, colour, label) = match point.kind {
                    PointKind::Poi => (shown.poi, [255, 214, 120], point.rank <= NAMED_POI_RANK),
                    PointKind::Peak => (shown.peaks, [205, 160, 120], true),
                    PointKind::Water => (shown.waters, [120, 190, 255], true),
                    PointKind::Park => (shown.parks, [120, 210, 120], true),
                };
                if !on || marks.len() >= MAX_POINTS {
                    continue;
                }
                let title = match point.elevation_m {
                    Some(m) if point.kind == PointKind::Peak => format!("{} ({m} m)", point.name),
                    _ => point.name.clone(),
                };
                let what = if point.subclass.is_empty() {
                    point.class.clone()
                } else {
                    format!("{} · {}", point.class, point.subclass)
                };
                marks.push(Mark {
                    lat: point.lat,
                    lon: point.lon,
                    colour,
                    size: if point.kind == PointKind::Water { 0.0 } else { 3.0 },
                    label: (label && !point.name.is_empty()).then(|| title.clone()),
                    info: Info {
                        title,
                        lines: vec![what],
                        url: Some(format!(
                            "https://www.openstreetmap.org/?mlat={:.6}&mlon={:.6}#map=17/{:.6}/{:.6}",
                            point.lat, point.lon, point.lat, point.lon
                        )),
                        ..Info::default()
                    },
                });
            }
        }
        if shown.transport
            && let Some(snapshot) = self.transport.shared_snapshot()
        {
            for airport in snapshot.tiles.iter().flat_map(|tile| &tile.airports) {
                let code = airport.iata.clone().or_else(|| airport.icao.clone());
                marks.push(Mark {
                    lat: airport.lat,
                    lon: airport.lon,
                    colour: [200, 200, 210],
                    size: 3.0,
                    label: code.clone(),
                    info: Info {
                        title: airport.name.clone(),
                        lines: code.into_iter().collect(),
                        url: None,
                        ..Info::default()
                    },
                });
            }
        }
        if shown.photos || shown.commons {
            let network = self.coverage.network();
            for snapshot in self.photo_snapshots() {
                for photo in snapshot.tiles.iter().flat_map(|tile| &tile.photos) {
                    // Its road says that it is there.
                    let own = photo.source == PhotoSource::Own;
                    let beside =
                        (network.as_ref()).is_some_and(|on| on.beside(photo.lat, photo.lon));
                    if !self.filter.takes(photo) || beside && !own {
                        continue;
                    }
                    if marks.len() >= MAX_POINTS * 2 {
                        break;
                    }
                    marks.push(Mark {
                        lat: photo.lat,
                        lon: photo.lon,
                        colour: photo_colour(photo.source),
                        size: 3.0,
                        label: None,
                        info: Info {
                            title: photo.source.name().to_owned(),
                            lines: Vec::new(),
                            url: Some(photo.page()),
                            photo: Some(photo.id.to_string()),
                            ..Info::default()
                        },
                    });
                }
            }
        }
        marks
    }

    pub(crate) fn paths(&self) -> Vec<Path> {
        let mut paths = Vec::new();
        let shown = self.shown;
        if let Some(roads) = &self.road_list {
            for road in roads.iter().take(MAX_LINES) {
                let (colour, width) = match road.kind.as_str() {
                    "motorway" => ([255, 160, 60], 2.5),
                    "trunk" | "primary" => ([255, 220, 100], 2.0),
                    "secondary" | "tertiary" => ([255, 255, 255], 1.5),
                    _ => ([230, 230, 230], 1.0),
                };
                paths.push(Path {
                    points: road.points.clone(),
                    colour,
                    width,
                    dashed: road.restricted,
                });
            }
        }
        if shown.transport
            && let Some(snapshot) = self.transport.shared_snapshot()
        {
            for line in snapshot
                .tiles
                .iter()
                .flat_map(|tile| &tile.lines)
                .take(MAX_LINES)
            {
                let (colour, width, dashed) = match line.kind {
                    LineKind::Rail => ([180, 180, 190], 1.8, line.tunnel),
                    LineKind::RailService | LineKind::Tram | LineKind::Subway => {
                        ([160, 160, 170], 1.0, true)
                    }
                    LineKind::Ferry => ([90, 170, 255], 1.5, true),
                    LineKind::Runway => ([230, 230, 230], 3.0, false),
                    LineKind::Taxiway => ([200, 200, 200], 1.0, false),
                };
                paths.push(Path {
                    points: line.points.clone(),
                    colour,
                    width,
                    dashed,
                });
            }
        }
        if (shown.waters || shown.parks)
            && let Some(snapshot) = self.poi.shared_snapshot()
        {
            for line in snapshot
                .tiles
                .iter()
                .flat_map(|tile| &tile.lines)
                .take(MAX_LINES)
            {
                let (on, colour) = match line.kind {
                    PoiLineKind::River | PoiLineKind::Canal => (shown.waters, [90, 170, 255]),
                    PoiLineKind::Park => (shown.parks, [90, 200, 90]),
                };
                if on {
                    paths.push(Path {
                        points: line.points.clone(),
                        colour,
                        width: 1.2,
                        dashed: line.kind == PoiLineKind::Park,
                    });
                }
            }
        }
        let (.., altitude_km) = self.view;
        let thinner = (1.0 - 0.22 * (altitude_km / THIN_FROM_KM).max(1.0).log2()).max(0.4) as f32;
        let mut points = 0;
        for line in self.roads_with_photos().iter() {
            points += line.points.len();
            if points > MAX_ROAD_POINTS {
                break;
            }
            let (colour, width) = if line.panorama {
                (ROUND_ROAD, 3.4)
            } else {
                (FLAT_ROAD, 2.2)
            };
            paths.push(Path {
                points: line.points.clone(),
                colour,
                width: width * thinner,
                dashed: false,
            });
        }
        paths
    }

    /// The roads with photos around the view, while they show; those with 360° photos
    /// last.
    pub(crate) fn roads_with_photos(&self) -> Vec<CoverageLine> {
        let Some(network) = self.coverage.network().filter(|_| self.shown.photos) else {
            return Vec::new();
        };
        let (lat, lon, altitude_km) = self.view;
        let within = (altitude_km * ROADS_WITHIN_ALTITUDES).max(ROADS_WITHIN_KM);
        let near = |at: &(f64, f64)| globecraft_core::math::haversine_km((lat, lon), *at) <= within;
        let mut roads: Vec<CoverageLine> = (network.lines.iter())
            .filter(|line| {
                line.points.first().is_some_and(near) || line.points.last().is_some_and(near)
            })
            .cloned()
            .collect();
        roads.sort_by_key(|line| line.panorama);
        roads
    }
}
