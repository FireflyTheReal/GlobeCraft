//! LiDAR point clouds (France, IGN LiDAR HD): the classified points round the view's
//! centre, streamed from IGN's Entwine Point Tiles (EPT: an octree of LAZ files per
//! 50 km block, plain HTTPS, Licence Ouverte 2.0). The 65 blocks are listed in one
//! index (500 KB, read once); a block's octree is read from its hierarchy files, and
//! the nodes round the centre from coarse to fine, as many as the point budget
//! allows. Coordinates are Lambert-93 (EPSG:2154) with IGN69 heights.
mod relief;

use std::sync::Arc;

const BASE: &str = "https://data.geopf.fr/chunk/telechargement/download/lidarhd_fxx_ept/";
const INDEX_URL: &str =
    "https://data.geopf.fr/chunk/telechargement/download/lidarhd_fxx_ept/vpc/index.vpc";
const MAX_INDEX_BYTES: u64 = 8 << 20;
const MAX_JSON_BYTES: u64 = 16 << 20;
/// A node holds about 20,000 points (~300 KB); far more is not an EPT node.
const MAX_NODE_BYTES: u64 = 32 << 20;
/// Nodes read for one view at most…
const MAX_NODES: usize = 64;
/// …this many at once.
const PARALLEL_NODES: usize = 6;
/// …and points expected inside the circle at most. Levels are read whole, coarse
/// first, so the density is even; the first level past either limit is left out.
pub const MAX_POINTS: usize = 400_000;
/// A node expected to add fewer points inside the circle is not worth its download
/// (a coarse node spreads its 20,000 points over the whole 50 km block).
const MIN_NODE_YIELD: f64 = 500.0;
/// Hierarchy files read for one view at most (each holds a few levels).
const MAX_HIERARCHY_FILES: usize = 8;
/// Nodes this share of the radius wide are as fine as it goes (about 20,000 points
/// each: some 2 points a square metre at a 400 m radius); the point budget stops
/// before them where the circle holds more.
const FINEST_NODE_PER_RADIUS: f64 = 0.125;

/// One point: where, how high (metres over the geoid), and its ASPRS class.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CloudPoint {
    pub lat: f64,
    pub lon: f64,
    pub height_m: f32,
    pub class: u8,
    /// Its hillshade (0 dark to 255 lit, `relief`): of the surface (with trees and
    /// roofs) and of the bare earth under it.
    pub relief: [u8; 2],
}

/// The points round a place.
#[derive(Clone, Debug, Default)]
pub struct Cloud {
    pub points: Vec<CloudPoint>,
    pub lat: f64,
    pub lon: f64,
    pub radius_m: f64,
}

/// One EPT block of the index: its name and its area in degrees.
#[derive(Clone, Debug, PartialEq)]
pub struct Block {
    pub id: String,
    pub west: f64,
    pub south: f64,
    pub east: f64,
    pub north: f64,
    /// Its outline as the index gives it (longitude, latitude).
    pub ring: Vec<(f64, f64)>,
}

/// The blocks of IGN's index (a STAC-like collection; each feature's polygon is in
/// degrees, longitude first).
pub fn parse_index(json: &serde_json::Value) -> Vec<Block> {
    json.get("features")
        .and_then(|features| features.as_array())
        .into_iter()
        .flatten()
        .filter_map(|feature| {
            let id = feature.get("id")?.as_str()?;
            if id.is_empty() || !id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') {
                return None;
            }
            let ring = feature.pointer("/geometry/coordinates/0")?.as_array()?;
            let points: Vec<(f64, f64)> = ring
                .iter()
                .filter_map(|point| Some((point.get(0)?.as_f64()?, point.get(1)?.as_f64()?)))
                .collect();
            let fold = |pick: fn(&(f64, f64)) -> f64, min: bool| {
                points.iter().map(pick).fold(
                    if min {
                        f64::INFINITY
                    } else {
                        f64::NEG_INFINITY
                    },
                    |a, b| if min { a.min(b) } else { a.max(b) },
                )
            };
            let block = Block {
                id: id.to_owned(),
                west: fold(|p| p.0, true),
                south: fold(|p| p.1, true),
                east: fold(|p| p.0, false),
                north: fold(|p| p.1, false),
                ring: points,
            };
            (block.west.is_finite() && block.north.is_finite()).then_some(block)
        })
        .collect()
}

/// The block holding `(lat, lon)`, if any.
/// The outline of where points can be loaded: the blocks' edges, less the parts
/// inside or along another block, so neighbours merge into one area (Julien, 12 Dec
/// 2026: "mark/outline the region where they can appear"). The index's blocks are
/// rectangles in longitude and latitude that overlap their neighbours a little.
pub fn coverage_outline(blocks: &[Block]) -> Vec<Edge> {
    let mut out = Vec::new();
    for (index, block) in blocks.iter().enumerate() {
        let others = || {
            blocks
                .iter()
                .enumerate()
                .filter(move |(other, _)| *other != index)
                .map(|(_, b)| b)
        };
        for (&a, &b) in block.ring.iter().zip(block.ring.iter().skip(1)) {
            let vertical = (a.0 - b.0).abs() <= EDGE_SLACK_DEG;
            let horizontal = (a.1 - b.1).abs() <= EDGE_SLACK_DEG;
            if vertical == horizontal {
                // A point, or a slanted edge: kept whole.
                if !vertical {
                    out.push([a, b]);
                }
                continue;
            }
            // The edge as an interval along its axis, at its place across it.
            let (across, from, to) = if vertical {
                (a.0, a.1, b.1)
            } else {
                (a.1, a.0, b.0)
            };
            let (low, high) = (from.min(to), from.max(to));
            // Just outside the block across the edge: where another block must reach
            // for the edge to lie inside the area.
            let (own_low, own_high) = if vertical {
                (block.west, block.east)
            } else {
                (block.south, block.north)
            };
            let outside = if (across - own_low).abs() <= (across - own_high).abs() {
                across - EDGE_PROBE_DEG
            } else {
                across + EDGE_PROBE_DEG
            };
            let mut gaps = vec![(low, high)];
            for other in others() {
                let (lo_across, hi_across, lo_along, hi_along) = if vertical {
                    (other.west, other.east, other.south, other.north)
                } else {
                    (other.south, other.north, other.west, other.east)
                };
                if outside <= lo_across || outside >= hi_across {
                    continue;
                }
                gaps = gaps
                    .into_iter()
                    .flat_map(|(l, h)| {
                        let mut kept = Vec::new();
                        if lo_along > l {
                            kept.push((l, lo_along.min(h)));
                        }
                        if hi_along < h {
                            kept.push((hi_along.max(l), h));
                        }
                        kept
                    })
                    .filter(|(l, h)| h - l > EDGE_SLACK_DEG)
                    .collect();
            }
            for (l, h) in gaps {
                out.push(if vertical {
                    [(across, l), (across, h)]
                } else {
                    [(l, across), (h, across)]
                });
            }
        }
    }
    out
}

/// A block's edge: from and to, as longitude and latitude.
pub type Edge = [(f64, f64); 2];

/// Coordinates closer than this (degrees) are the same.
const EDGE_SLACK_DEG: f64 = 1e-6;
/// How far outside an edge another block is looked for (degrees, about 10 m).
const EDGE_PROBE_DEG: f64 = 1e-4;

pub fn block_at(blocks: &[Block], lat: f64, lon: f64) -> Option<&Block> {
    blocks
        .iter()
        .find(|b| (b.west..=b.east).contains(&lon) && (b.south..=b.north).contains(&lat))
}

/// Lambert-93 (EPSG:2154): conic conformal on GRS80, standard parallels 44° and 49°,
/// origin 46.5° N 3° E at 700,000 m east and 6,600,000 m north.
mod lambert93 {
    const A: f64 = 6_378_137.0;
    const INVERSE_FLATTENING: f64 = 298.257_222_101;
    const X0: f64 = 700_000.0;
    const Y0: f64 = 6_600_000.0;
    const LON0_DEG: f64 = 3.0;

    struct Cone {
        e: f64,
        n: f64,
        af: f64,
        r0: f64,
    }

    fn cone() -> Cone {
        let f = 1.0 / INVERSE_FLATTENING;
        let e = (2.0 * f - f * f).sqrt();
        let m = |phi: f64| phi.cos() / (1.0 - (e * phi.sin()).powi(2)).sqrt();
        let t = |phi: f64| {
            (std::f64::consts::FRAC_PI_4 - phi / 2.0).tan()
                / ((1.0 - e * phi.sin()) / (1.0 + e * phi.sin())).powf(e / 2.0)
        };
        let (phi1, phi2, phi0) = (49f64.to_radians(), 44f64.to_radians(), 46.5f64.to_radians());
        let n = (m(phi1).ln() - m(phi2).ln()) / (t(phi1).ln() - t(phi2).ln());
        let af = A * m(phi1) / (n * t(phi1).powf(n));
        Cone {
            e,
            n,
            af,
            r0: af * t(phi0).powf(n),
        }
    }

    /// Lambert-93 metres to degrees: `(lat, lon)`.
    pub fn to_degrees(x: f64, y: f64) -> (f64, f64) {
        let Cone { e, n, af, r0 } = cone();
        let (dx, dy) = (x - X0, r0 - (y - Y0));
        let r = dx.hypot(dy).copysign(n);
        let theta = dx.atan2(dy);
        let t = (r / af).powf(1.0 / n);
        let mut phi = std::f64::consts::FRAC_PI_2 - 2.0 * t.atan();
        for _ in 0..8 {
            let s = e * phi.sin();
            phi = std::f64::consts::FRAC_PI_2
                - 2.0 * (t * ((1.0 - s) / (1.0 + s)).powf(e / 2.0)).atan();
        }
        (phi.to_degrees(), (theta / n).to_degrees() + LON0_DEG)
    }

    /// Degrees to Lambert-93 metres: `(x, y)`.
    pub fn from_degrees(lat: f64, lon: f64) -> (f64, f64) {
        let Cone { e, n, af, r0 } = cone();
        let phi = lat.to_radians();
        let t = (std::f64::consts::FRAC_PI_4 - phi / 2.0).tan()
            / ((1.0 - e * phi.sin()) / (1.0 + e * phi.sin())).powf(e / 2.0);
        let r = af * t.powf(n);
        let theta = n * (lon - LON0_DEG).to_radians();
        (X0 + r * theta.sin(), Y0 + r0 - r * theta.cos())
    }
}

/// An EPT octree node: depth and place (`D-X-Y-Z`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct Node {
    d: u32,
    x: u64,
    y: u64,
    z: u64,
}

impl Node {
    fn key(self) -> String {
        format!("{}-{}-{}-{}", self.d, self.x, self.y, self.z)
    }

    fn parse(key: &str) -> Option<Self> {
        let mut parts = key.split('-').map(|part| part.parse::<u64>().ok());
        let node = Self {
            d: u32::try_from(parts.next()??).ok()?,
            x: parts.next()??,
            y: parts.next()??,
            z: parts.next()??,
        };
        (parts.next().is_none() && node.d < 32).then_some(node)
    }

    /// Its square in Lambert-93 metres: west, south, width.
    fn square(self, cube: &[f64; 6]) -> (f64, f64, f64) {
        let width = (cube[3] - cube[0]) / f64::from(1u32 << self.d);
        (
            cube[0] + self.x as f64 * width,
            cube[1] + self.y as f64 * width,
            width,
        )
    }

    /// Whether its square reaches within `radius` of `(x, y)`.
    fn reaches(self, cube: &[f64; 6], (x, y): (f64, f64), radius: f64) -> bool {
        let (west, south, width) = self.square(cube);
        let nearest_x = x.clamp(west, west + width);
        let nearest_y = y.clamp(south, south + width);
        (nearest_x - x).hypot(nearest_y - y) <= radius
    }
}

/// The nodes to read round `centre`: every node down to the depth whose squares are
/// about `radius` wide, that reaches the circle, coarse first; with their point
/// counts from the hierarchy. `-1` in a hierarchy is a subtree in its own file:
/// `deeper` lists them.
fn pick(
    hierarchy: &serde_json::Map<String, serde_json::Value>,
    cube: &[f64; 6],
    centre: (f64, f64),
    radius: f64,
) -> (Vec<(Node, u64)>, Vec<Node>) {
    let width = cube[3] - cube[0];
    let finest = (width / (radius * FINEST_NODE_PER_RADIUS))
        .log2()
        .ceil()
        .max(0.0) as u32;
    let mut nodes: Vec<(Node, u64)> = Vec::new();
    let mut deeper = Vec::new();
    for (key, count) in hierarchy {
        let Some(node) = Node::parse(key) else {
            continue;
        };
        if node.d > finest || !node.reaches(cube, centre, radius) {
            continue;
        }
        match count.as_i64() {
            Some(-1) => deeper.push(node),
            Some(count) if count > 0 => nodes.push((node, count as u64)),
            _ => {}
        }
    }
    nodes.sort_by_key(|(node, _)| (node.d, node.x, node.y, node.z));
    (nodes, deeper)
}

/// Samples a side of a node's square for the share of it inside the circle.
const OVERLAP_SAMPLES: usize = 8;

/// The nodes worth reading, whole levels coarse first: a node's share of its points
/// inside the circle is about the share of its square inside it.
fn budget(
    mut nodes: Vec<(Node, u64)>,
    cube: &[f64; 6],
    centre: (f64, f64),
    radius: f64,
) -> Vec<Node> {
    nodes.sort_by_key(|(node, _)| (node.d, node.x, node.y, node.z));
    nodes.dedup_by_key(|(node, _)| *node);
    let yield_of = |(node, count): &(Node, u64)| {
        let (west, south, width) = node.square(cube);
        let step = width / OVERLAP_SAMPLES as f64;
        let inside = (0..OVERLAP_SAMPLES * OVERLAP_SAMPLES)
            .filter(|i| {
                let x = west + (i % OVERLAP_SAMPLES) as f64 * step + step / 2.0;
                let y = south + (i / OVERLAP_SAMPLES) as f64 * step + step / 2.0;
                (x - centre.0).hypot(y - centre.1) <= radius
            })
            .count();
        // A square far wider than the circle may sample none of it: its share is
        // the circle's area over the square's.
        let share = if inside == 0 && width > 2.0 * radius && node.reaches(cube, centre, radius) {
            std::f64::consts::PI * radius * radius / (width * width)
        } else {
            inside as f64 / (OVERLAP_SAMPLES * OVERLAP_SAMPLES) as f64
        };
        *count as f64 * share.min(1.0)
    };
    let (mut chosen, mut expected) = (Vec::new(), 0.0);
    for level in nodes.chunk_by(|(a, _), (b, _)| a.d == b.d) {
        let worth: Vec<&(Node, u64)> = level
            .iter()
            .filter(|n| yield_of(n) >= MIN_NODE_YIELD)
            .collect();
        let adds: f64 = worth.iter().map(|n| yield_of(n)).sum();
        if chosen.len() + worth.len() > MAX_NODES || expected + adds > MAX_POINTS as f64 {
            break;
        }
        expected += adds;
        chosen.extend(worth.iter().map(|(node, _)| *node));
    }
    chosen
}

/// The ASPRS classes kept: noise (7, 18) and IGN's artefacts (65) are left out.
fn kept(class: u8) -> bool {
    !matches!(class, 7 | 18 | 65)
}

/// Reads one node's LAZ file into points within `radius` of `centre`.
fn read_node(
    bytes: Vec<u8>,
    centre: (f64, f64),
    radius: f64,
) -> Result<Vec<CloudPoint>, crate::Error> {
    let fail = |error: las::Error| crate::Error::msg(format!("LAZ: {error}"));
    let mut reader = las::Reader::new(std::io::Cursor::new(bytes)).map_err(fail)?;
    let data = reader.read_all().map_err(fail)?;
    let points = data
        .x()
        .zip(data.y())
        .zip(data.z())
        .zip(data.classification())
        .filter(|(((x, y), _), class)| kept(*class) && (x - centre.0).hypot(y - centre.1) <= radius)
        .map(|(((x, y), z), class)| {
            let (lat, lon) = lambert93::to_degrees(x, y);
            CloudPoint {
                lat,
                lon,
                height_m: z as f32,
                class,
                relief: [0; 2],
            }
        })
        .collect();
    Ok(points)
}

async fn json(
    client: &reqwest::Client,
    url: &str,
    limit: u64,
) -> Result<serde_json::Value, crate::Error> {
    let bytes = crate::http::body(client.get(url), limit).await?;
    crate::http::parse_json(bytes).await
}

/// The blocks of the index.
pub async fn index() -> Result<Arc<Vec<Block>>, crate::Error> {
    let client = crate::http::client(crate::http::Policy::PointClouds)?;
    let index = json(&client, INDEX_URL, MAX_INDEX_BYTES).await?;
    Ok(Arc::new(parse_index(&index)))
}

/// The points of `block` within `radius_m` of `(lat, lon)`.
pub async fn load(block: Block, lat: f64, lon: f64, radius_m: f64) -> Result<Cloud, crate::Error> {
    let client = crate::http::client(crate::http::Policy::PointClouds)?;
    let base = format!("{BASE}{}/", block.id);
    let ept = json(&client, &format!("{base}ept.json"), MAX_JSON_BYTES).await?;
    let cube: [f64; 6] = ept
        .get("bounds")
        .and_then(|bounds| bounds.as_array())
        .filter(|bounds| bounds.len() == 6)
        .and_then(|bounds| {
            let values: Vec<f64> = bounds.iter().filter_map(|v| v.as_f64()).collect();
            values.try_into().ok()
        })
        .ok_or_else(|| crate::Error::msg("EPT: no bounds"))?;
    let centre = lambert93::from_degrees(lat, lon);
    let mut nodes = Vec::new();
    let mut files = vec![Node {
        d: 0,
        x: 0,
        y: 0,
        z: 0,
    }];
    let mut read = 0;
    while let Some(file) = files.pop() {
        if read >= MAX_HIERARCHY_FILES {
            break;
        }
        read += 1;
        let url = format!("{base}ept-hierarchy/{}.json", file.key());
        let hierarchy = json(&client, &url, MAX_JSON_BYTES).await?;
        let Some(hierarchy) = hierarchy.as_object() else {
            continue;
        };
        let (found, deeper) = pick(hierarchy, &cube, centre, radius_m);
        nodes.extend(found);
        files.extend(deeper);
    }
    let nodes = budget(nodes, &cube, centre, radius_m);
    let mut points = Vec::new();
    for batch in nodes.chunks(PARALLEL_NODES) {
        let mut reads = tokio::task::JoinSet::new();
        for node in batch.iter().copied() {
            let (client, url) = (client.clone(), format!("{base}ept-data/{}.laz", node.key()));
            reads.spawn(async move {
                let bytes = crate::http::body(client.get(url.as_str()), MAX_NODE_BYTES).await?;
                crate::cpu::run(crate::cpu::Service::Features, move || {
                    read_node(bytes, centre, radius_m)
                })
                .await
            });
        }
        while let Some(read) = reads.join_next().await {
            match read {
                Ok(Ok(read)) => points.extend(read),
                Ok(Err(error)) => crate::log_line!("Point cloud: {}: {error}", block.id),
                Err(error) => crate::log_line!("Point cloud: {}: {error}", block.id),
            }
        }
    }
    points.truncate(MAX_POINTS);
    let points = crate::cpu::run(crate::cpu::Service::Features, move || {
        relief::shade(&mut points, lat, lon, radius_m);
        Ok(points)
    })
    .await?;
    Ok(Cloud {
        points,
        lat,
        lon,
        radius_m,
    })
}

/// The camera is this low at most for points to load (km): higher, the view holds
/// more than a circle of them can fill.
pub const MAX_ALTITUDE_KM: f64 = 3.0;
/// The circle loaded round what the camera looks at: this many times its altitude
/// across, within these.
const RADIUS_PER_ALTITUDE: f64 = 1.5;
const MIN_RADIUS_M: f64 = 150.0;
const MAX_RADIUS_M: f64 = 800.0;
/// What is looked at moved this share of the circle's radius: load round it again.
const RELOAD_SHARE: f64 = 0.4;
/// A failed index or cloud is asked for again after this, doubling.
const RETRY: std::time::Duration = std::time::Duration::from_secs(30);
const METRES_PER_DEGREE: f64 = 111_320.0;
/// A tilted view sees the most of the ground between what it looks at and the
/// ground under the camera: the circle moves back this share of the way…
const BACK_SHARE: f64 = 0.5;
/// …and half its radius at most.
const MAX_BACK_RADII: f64 = 0.5;

/// The circle to load for a view: round the ground the camera looks at (the view's
/// centre, `altitude_km` from the camera), moved back towards the camera when tilted.
pub fn circle_for(view: crate::ViewQuery) -> (f64, f64, f64) {
    let distance_m = view.altitude_km * 1000.0;
    let radius = (distance_m * RADIUS_PER_ALTITUDE).clamp(MIN_RADIUS_M, MAX_RADIUS_M);
    let back = (distance_m * view.tilt_deg.clamp(0.0, 90.0).to_radians().sin() * BACK_SHARE)
        .min(radius * MAX_BACK_RADII);
    let heading = view.heading_deg.to_radians();
    let lat = view.latitude - back * heading.cos() / METRES_PER_DEGREE;
    let lon = view.longitude
        - back * heading.sin() / (METRES_PER_DEGREE * view.latitude.to_radians().cos().max(0.01));
    (lat, lon, radius)
}

/// Whether a cloud loaded for `had` still serves `wanted`.
fn still_serves(had: (f64, f64, f64), wanted: (f64, f64, f64)) -> bool {
    let (dy, dx) = (
        (wanted.0 - had.0) * METRES_PER_DEGREE,
        (wanted.1 - had.1) * METRES_PER_DEGREE * had.0.to_radians().cos(),
    );
    dx.hypot(dy) <= had.2 * RELOAD_SHARE && (wanted.2 / had.2 - 1.0).abs() <= RELOAD_SHARE
}

/// The Point clouds layer's data: IGN's block index, read once, and the points round
/// what the camera looks at, loaded again when it moves on.
#[derive(Default)]
pub struct LivePointClouds {
    blocks: Option<Arc<Vec<Block>>>,
    outline: Option<Arc<Vec<Edge>>>,
    index: crate::live::Fetch<Arc<Vec<Block>>>,
    cloud: Option<Arc<Cloud>>,
    fetch: crate::live::Fetch<Cloud>,
    /// The circle being loaded or last loaded.
    asked: Option<(f64, f64, f64)>,
    /// The view is over France (with the index read).
    covered: bool,
    generation: u64,
}

impl LivePointClouds {
    pub fn update(
        &mut self,
        runtime: &crate::runtime::ServiceRuntime,
        enabled: bool,
        view: crate::ViewQuery,
        repaint: impl Fn() + Clone + Send + Sync + 'static,
    ) {
        if let Some(blocks) = self.index.receive("IGN LiDAR HD") {
            self.outline = Some(Arc::new(coverage_outline(&blocks)));
            self.blocks = Some(blocks);
        }
        if let Some(cloud) = self.fetch.receive("IGN LiDAR HD") {
            self.cloud = Some(Arc::new(cloud));
            self.generation += 1;
        }
        // The index from any height: its outline shows where to zoom in.
        let layer = crate::live::ENABLED && enabled;
        self.index
            .start_when_due(runtime, layer, (None, RETRY), repaint.clone(), index);
        let wanted = layer && view.altitude_km <= MAX_ALTITUDE_KM;
        let Some(blocks) = self.blocks.clone().filter(|_| wanted) else {
            return;
        };
        let circle = circle_for(view);
        let block = block_at(&blocks, circle.0, circle.1).cloned();
        self.covered = block.is_some();
        let Some(block) = block else {
            return;
        };
        if self.fetch.busy() {
            return;
        }
        if self.asked.is_none_or(|asked| !still_serves(asked, circle)) {
            // A new place: ask now, whatever the last place's retry wait was.
            self.fetch = crate::live::Fetch::default();
            self.asked = Some(circle);
        }
        let (lat, lon, radius) = self.asked.unwrap_or(circle);
        self.fetch
            .start_when_due(runtime, true, (None, RETRY), repaint, move || {
                load(block, lat, lon, radius)
            });
    }

    /// Where points can be loaded, outlined (`coverage_outline`), once the index is
    /// read.
    pub fn outline(&self) -> Option<Arc<Vec<Edge>>> {
        self.outline.clone()
    }

    /// The points loaded last, wherever the camera is now.
    pub fn cloud(&self) -> Option<Arc<Cloud>> {
        self.cloud.clone()
    }

    /// Goes up by one with each cloud loaded.
    pub fn generation(&self) -> u64 {
        self.generation
    }

    /// Replaces the points, as a finished download does (screenshots and tests).
    pub fn set_cloud(&mut self, cloud: Cloud) {
        self.asked = Some((cloud.lat, cloud.lon, cloud.radius_m));
        self.cloud = Some(Arc::new(cloud));
        self.generation += 1;
        self.fetch.loaded();
    }

    pub fn status(&self, altitude_km: f64, lang: globecraft_core::language::Lang) -> String {
        if altitude_km > MAX_ALTITUDE_KM {
            return lang.text("point-clouds-zoom-help").into();
        }
        if let Some(error) = self.index.error().or(self.fetch.error()) {
            return format!("IGN LiDAR HD: {error}");
        }
        if self.blocks.is_some() && !self.covered {
            return lang.text("point-clouds-outside-status").into();
        }
        match (&self.cloud, self.fetch.busy() || self.index.busy()) {
            (Some(cloud), false) => lang.format(
                "point-clouds-loaded-status",
                &[("count", (cloud.points.len() as i64).into())],
            ),
            _ => lang.text("point-clouds-loading-status").into(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lambert93_round_trips_and_matches_proj() {
        // Notre-Dame de Paris; PROJ gives 48.853765 N 2.352235 E for this point.
        let (lat, lon) = lambert93::to_degrees(652_469.0, 6_861_720.0);
        assert!((lat - 48.853_765).abs() < 1e-6 && (lon - 2.352_235).abs() < 1e-6);
        let (x, y) = lambert93::from_degrees(lat, lon);
        assert!((x - 652_469.0).abs() < 1e-3 && (y - 6_861_720.0).abs() < 1e-3);
        let (lat, lon) = lambert93::to_degrees(1_000_000.0, 6_200_000.0);
        assert!((lat - 42.836_775).abs() < 1e-6 && (lon - 6.666_842).abs() < 1e-6);
    }

    #[test]
    fn the_index_lists_blocks_and_finds_the_one_under_a_place() {
        let json = serde_json::json!({"type": "FeatureCollection", "features": [
            {"id": "DF_EPT", "geometry": {"type": "Polygon", "coordinates": [[
                [-2.557, 48.016, -1.0], [-2.557, 48.495, -1.0], [-1.930, 48.495, 450.0],
                [-1.930, 48.016, 450.0], [-2.557, 48.016, -1.0]]]}},
            {"id": "../evil", "geometry": {"type": "Polygon", "coordinates": [[[0.0, 0.0]]]}}
        ]});
        let blocks = parse_index(&json);
        assert_eq!(blocks.len(), 1);
        // One block alone: its whole outline.
        assert_eq!(coverage_outline(&blocks).len(), blocks[0].ring.len() - 1);
        assert_eq!(
            block_at(&blocks, 48.25, -2.24).map(|b| b.id.as_str()),
            Some("DF_EPT")
        );
        assert!(block_at(&blocks, 45.0, 5.0).is_none());
        // Two neighbours: the edge they share is left out of the outline.
        let square = |west: f64| Block {
            id: String::new(),
            west,
            south: 0.0,
            east: west + 1.0,
            north: 1.0,
            ring: vec![
                (west, 0.0),
                (west, 1.0),
                (west + 1.0, 1.0),
                (west + 1.0, 0.0),
                (west, 0.0),
            ],
        };
        let outline = coverage_outline(&[square(0.0), square(1.0)]);
        assert_eq!(outline.len(), 6);
        assert!(!outline.iter().any(|[a, b]| a.0 == 1.0 && b.0 == 1.0));
    }

    #[test]
    fn nodes_round_the_centre_are_picked_coarse_first_to_the_radius() {
        let cube = [0.0, 0.0, 0.0, 51_200.0, 51_200.0, 51_200.0];
        let hierarchy = serde_json::json!({
            "0-0-0-0": 100, "1-0-0-0": 100, "1-1-1-0": 100,
            "2-0-0-0": 100, "2-1-1-0": -1, "9-0-0-0": 100, "6-0-0-0": 100,
        });
        let (nodes, deeper) = pick(
            hierarchy.as_object().unwrap(),
            &cube,
            (100.0, 100.0),
            1_000.0,
        );
        let keys: Vec<String> = nodes.iter().map(|(node, _)| node.key()).collect();
        // 51.2 km over 2^9 is 100 m, an eighth of the radius: depth 9 is the
        // finest; 1-1-1-0 is too far.
        assert_eq!(
            keys,
            ["0-0-0-0", "1-0-0-0", "2-0-0-0", "6-0-0-0", "9-0-0-0"]
        );
        assert!(deeper.is_empty(), "2-1-1-0 starts 12.8 km away");
        assert!(Node::parse("1-2-3").is_none() && Node::parse("a-0-0-0").is_none());
    }

    #[test]
    fn the_budget_skips_thin_nodes_and_stops_at_a_whole_level() {
        let cube = [0.0, 0.0, 0.0, 51_200.0, 51_200.0, 51_200.0];
        let node = |d, x, y, z| Node { d, x, y, z };
        // The circle sits on the corner between the first squares of level 6.
        let centre = (800.0, 800.0);
        let nodes = vec![
            // 51.2 km wide: 20,000 points spread so thin a 400 m circle gets 2.
            (node(0, 0, 0, 0), 20_000),
            // 800 m wide: a quarter of the circle in each of the first two, none
            // in the third.
            (node(6, 0, 0, 0), 20_000),
            (node(6, 1, 0, 0), 20_000),
            (node(6, 3, 0, 0), 20_000),
            // 400 m wide: most of the first two; the third only touches it.
            (node(7, 1, 1, 0), 20_000),
            (node(7, 2, 1, 0), 20_000),
            (node(7, 3, 1, 0), 20_000),
        ];
        let kept: Vec<String> = budget(nodes.clone(), &cube, centre, 400.0)
            .iter()
            .map(|node| node.key())
            .collect();
        assert_eq!(kept, ["6-0-0-0", "6-1-0-0", "7-1-1-0", "7-2-1-0"]);
        // Level 7 stacked 70 cubes high has too many nodes worth reading.
        let mut many = nodes;
        many.extend((1..70).map(|z| (node(7, 1, 1, z), 20_000)));
        let kept = budget(many, &cube, centre, 400.0);
        assert_eq!(kept.len(), 2, "level 7 is left out whole: {kept:?}");
    }

    #[test]
    fn the_circle_follows_the_ground_looked_at_and_reloads_when_it_moves() {
        let view = |tilt_deg, altitude_km| crate::ViewQuery {
            latitude: 48.0,
            longitude: -2.0,
            altitude_km,
            tilt_deg,
            heading_deg: 0.0,
        };
        let (lat, lon, radius) = circle_for(view(0.0, 0.2));
        assert_eq!((lat, lon, radius), (48.0, -2.0, 300.0));
        // Tilted 30° looking north from 200 m: the camera is over the ground 100 m
        // south; the circle moves halfway back.
        let (back, _, _) = circle_for(view(30.0, 0.2));
        assert!(((48.0 - back) * METRES_PER_DEGREE - 50.0).abs() < 1.0);
        assert_eq!(circle_for(view(0.0, 0.01)).2, MIN_RADIUS_M);
        assert_eq!(circle_for(view(0.0, 2.0)).2, MAX_RADIUS_M);
        let had = (48.0, -2.0, 300.0);
        assert!(still_serves(
            had,
            (48.0 + 100.0 / METRES_PER_DEGREE, -2.0, 300.0)
        ));
        assert!(!still_serves(
            had,
            (48.0 + 150.0 / METRES_PER_DEGREE, -2.0, 300.0)
        ));
        assert!(!still_serves(had, (48.0, -2.0, 450.0)), "zoomed out");
    }

    #[test]
    #[ignore = "live: reads IGN's point clouds"]
    fn live_points_in_brittany() {
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let blocks = runtime.block_on(index()).expect("index");
        println!("{} blocks", blocks.len());
        let block = block_at(&blocks, 48.256, -2.245)
            .expect("the block of central Brittany")
            .clone();
        let started = std::time::Instant::now();
        let cloud = runtime
            .block_on(load(block, 48.256, -2.245, 400.0))
            .expect("points");
        println!("{} points in {:?}", cloud.points.len(), started.elapsed());
        assert!(cloud.points.len() > 50_000, "levels down to 200 m nodes");
        assert!(cloud.points.iter().any(|p| p.class == 6), "buildings");
        let heights: Vec<f32> = cloud.points.iter().map(|p| p.height_m).collect();
        let (low, high) = heights
            .iter()
            .fold((f32::MAX, f32::MIN), |(a, b), h| (a.min(*h), b.max(*h)));
        println!("heights {low} to {high} m");
        assert!(low > 0.0 && high < 450.0);
    }
}
