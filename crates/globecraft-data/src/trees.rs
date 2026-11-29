//! Trees (D3, Julien 2026-11-29: OSM2World-style details): the single trees and tree
//! rows mapped in OpenStreetMap, from Overture's base tiles (`land`, subtype `tree`;
//! zoom 13, 1,004 trees in Erfurt's old-town tile and 5,877 in Munich's, Nov 2026).
//! Few carry a height: a tree's size comes from its leaf type, with what is mapped
//! (`height`, `diameter_crown`) taking over.
use crate::boundaries::osm_tiles::content::TileKey;
use crate::mvt::{self, GeomType};
use crate::vector_tiles::{Snapshot, Source, Spec, TileStream, View};
use std::sync::Arc;

/// Trees are drawn only below this altitude: higher, they are smaller than a pixel.
pub const MAX_ALTITUDE_KM: f64 = 3.0;
/// The only level the base tiles reach.
const ZOOM: u8 = 13;
/// Trees in a mapped row stand this far apart when the row does not map them.
const ROW_SPACING_M: f64 = 8.0;
/// A tree's height when none is mapped, by leaf type (metres).
const BROADLEAVED_HEIGHT_M: f32 = 12.0;
const NEEDLELEAVED_HEIGHT_M: f32 = 15.0;
/// Heights mapped beyond these are left out as mistakes (metres).
const MIN_HEIGHT_M: f32 = 1.0;
const MAX_HEIGHT_M: f32 = 120.0;
/// A crown's width against the tree's height when none is mapped.
const BROADLEAVED_CROWN_SHARE: f32 = 0.6;
const NEEDLELEAVED_CROWN_SHARE: f32 = 0.4;

/// One tree.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tree {
    pub lat: f64,
    pub lon: f64,
    pub height_m: f32,
    /// The crown's width (metres).
    pub crown_m: f32,
    /// A conifer: a cone, not a rounded crown.
    pub needles: bool,
}

/// One tile's trees.
#[derive(Debug, Default)]
pub struct TreeTile {
    pub trees: Vec<Tree>,
}

static SPEC: Spec<TreeTile> = Spec {
    set: "trees",
    source: Source::Overture("base"),
    bands: &[],
    min_zoom: ZOOM,
    max_zoom: ZOOM,
    skip_zoom: None,
    tiles_across_view: 3.0,
    min_radius_km: 1.5,
    max_tiles: 16,
    max_floor_tiles: 16,
    max_cached_tiles: 32,
    max_cached_bytes: crate::vector_tiles::MAX_VECTOR_CACHE_BYTES,
    size_bytes,
    decode,
};

fn size_bytes(tile: &TreeTile) -> usize {
    std::mem::size_of::<TreeTile>() + tile.trees.capacity() * std::mem::size_of::<Tree>()
}

/// The tree tiles around the view, as the projection reads them.
pub type TreeSnapshot = Snapshot<TreeTile>;

/// The tree layer (shown with the buildings).
#[derive(Default)]
pub struct TreeTiles {
    stream: Option<TileStream<TreeTile>>,
}

impl TreeTiles {
    pub fn update(
        &mut self,
        runtime: &crate::runtime::ServiceRuntime,
        enabled: bool,
        view: crate::ViewQuery,
        repaint: impl Fn() + Send + Sync + Clone + 'static,
    ) {
        let stream = self.stream.get_or_insert_with(|| TileStream::new(&SPEC));
        if !enabled || view.altitude_km > MAX_ALTITUDE_KM {
            stream.hide();
            return;
        }
        stream.update(
            runtime,
            View {
                at: view,
                floor: ZOOM,
            },
            repaint,
        );
    }

    /// The tiles to draw; the same snapshot while they do not change.
    pub fn shared_snapshot(&self) -> Option<Arc<TreeSnapshot>> {
        self.stream.as_ref().and_then(TileStream::shared_snapshot)
    }
}

/// A base tile's trees: its mapped trees, and trees along its mapped tree rows.
pub(crate) fn decode(key: TileKey, bytes: &[u8]) -> Option<TreeTile> {
    let layers = mvt::decode(bytes, |name| name == "land")?;
    let mut tile = TreeTile::default();
    for layer in &layers {
        let extent = f64::from(layer.extent.max(1));
        let inside =
            |&(x, y): &(f64, f64)| (0.0..extent).contains(&x) && (0.0..extent).contains(&y);
        let degrees = |(x, y): (f64, f64)| key.point(x / extent, y / extent);
        // Tile units across a metre, at the tile's middle.
        let (lat, _) = key.point(0.5, 0.5);
        let units_per_m = extent * f64::from(1u32 << key.z)
            / (std::f64::consts::TAU * globecraft_core::EARTH_RADIUS_M * lat.to_radians().cos());
        for feature in &layer.features {
            if layer.tag(feature, "subtype").and_then(mvt::Value::as_text) != Some("tree") {
                continue;
            }
            let tags = layer
                .tag(feature, "source_tags")
                .and_then(mvt::Value::as_text)
                .and_then(|text| serde_json::from_str::<serde_json::Value>(text).ok());
            let tag = |name: &str| tags.as_ref().and_then(|tags| tags.get(name)?.as_str());
            let needles = tag("leaf_type") == Some("needleleaved");
            let height_m = tag("height")
                .and_then(metres)
                .filter(|height| (MIN_HEIGHT_M..=MAX_HEIGHT_M).contains(height))
                .unwrap_or(if needles {
                    NEEDLELEAVED_HEIGHT_M
                } else {
                    BROADLEAVED_HEIGHT_M
                });
            let crown_m = tag("diameter_crown")
                .and_then(metres)
                .filter(|crown| (MIN_HEIGHT_M..=height_m * 2.0).contains(crown))
                .unwrap_or(
                    height_m
                        * if needles {
                            NEEDLELEAVED_CROWN_SHARE
                        } else {
                            BROADLEAVED_CROWN_SHARE
                        },
                );
            let mut plant = |point: (f64, f64)| {
                let (lat, lon) = degrees(point);
                tile.trees.push(Tree {
                    lat,
                    lon,
                    height_m,
                    crown_m,
                    needles,
                });
            };
            match feature.kind {
                GeomType::Point => feature
                    .parts
                    .iter()
                    .flatten()
                    .copied()
                    .filter(inside)
                    .for_each(&mut plant),
                // A row: a tree every few metres along it, starting half a step in.
                GeomType::Line => {
                    let step = ROW_SPACING_M * units_per_m;
                    for line in &feature.parts {
                        let mut carried = 0.5 * step;
                        for pair in line.windows(2) {
                            let ((ax, ay), (bx, by)) = (pair[0], pair[1]);
                            let length = (bx - ax).hypot(by - ay);
                            let mut at = carried;
                            while at < length {
                                let share = at / length;
                                let point = (ax + (bx - ax) * share, ay + (by - ay) * share);
                                if inside(&point) {
                                    plant(point);
                                }
                                at += step;
                            }
                            carried = at - length;
                        }
                    }
                }
                _ => {}
            }
        }
    }
    tile.trees.shrink_to_fit();
    Some(tile)
}

/// A mapped length in metres (`12`, `12 m`, `12.5`); feet and other units are left out.
fn metres(text: &str) -> Option<f32> {
    let text = text.trim();
    let number = text.strip_suffix('m').unwrap_or(text).trim();
    number.parse::<f32>().ok().filter(|value| value.is_finite())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mvt::encode::{TestFeature, TestValue, layer, tile};

    const KEY: TileKey = TileKey {
        z: 13,
        x: 4346,
        y: 2743,
    };

    #[test]
    fn trees_take_their_mapped_size_or_their_leaf_types() {
        let features = [
            TestFeature {
                tags: vec![
                    ("subtype", TestValue::Text("tree")),
                    (
                        "source_tags",
                        TestValue::Text(r#"{"natural":"tree","leaf_type":"broadleaved"}"#),
                    ),
                ],
                kind: 1,
                parts: vec![vec![(100, 100)]],
            },
            TestFeature {
                tags: vec![
                    ("subtype", TestValue::Text("tree")),
                    (
                        "source_tags",
                        TestValue::Text(
                            r#"{"natural":"tree","leaf_type":"needleleaved","height":"20 m","diameter_crown":"6"}"#,
                        ),
                    ),
                ],
                kind: 1,
                parts: vec![vec![(200, 100)]],
            },
            // Not a tree; and a tree outside the tile (in its buffer).
            TestFeature {
                tags: vec![("subtype", TestValue::Text("grass"))],
                kind: 1,
                parts: vec![vec![(300, 100)]],
            },
            TestFeature {
                tags: vec![("subtype", TestValue::Text("tree"))],
                kind: 1,
                parts: vec![vec![(-20, 100)]],
            },
        ];
        let tile = decode(KEY, &tile(&[layer("land", 4096, &features)])).unwrap();
        let sizes: Vec<(f32, f32, bool)> = tile
            .trees
            .iter()
            .map(|tree| (tree.height_m, tree.crown_m, tree.needles))
            .collect();
        assert_eq!(sizes, [(12.0, 12.0 * 0.6, false), (20.0, 6.0, true)]);
    }

    #[test]
    fn a_tree_row_is_planted_every_few_metres() {
        let features = [TestFeature {
            tags: vec![("subtype", TestValue::Text("tree"))],
            kind: 2,
            parts: vec![vec![(1000, 1000), (1500, 1000)]],
        }];
        let tile = decode(KEY, &tile(&[layer("land", 4096, &features)])).unwrap();
        // A zoom-13 tile is about 3 km across at 48° N: 500 units are about 380 m.
        let length_m = {
            let (lat, _) = KEY.point(0.5, 0.5);
            500.0 / 4096.0 / 8192.0
                * std::f64::consts::TAU
                * globecraft_core::EARTH_RADIUS_M
                * lat.to_radians().cos()
        };
        let expected = (length_m / ROW_SPACING_M).round() as usize;
        assert!(
            tile.trees.len().abs_diff(expected) <= 1,
            "{} trees",
            tile.trees.len()
        );
        assert!(tile.trees.windows(2).all(|pair| pair[0].lon < pair[1].lon));
    }

    #[test]
    fn mapped_lengths_are_read_in_metres() {
        assert_eq!(metres("12"), Some(12.0));
        assert_eq!(metres("12.5 m"), Some(12.5));
        assert_eq!(metres("40 ft"), None);
    }
}
