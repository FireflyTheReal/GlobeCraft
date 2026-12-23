//! Esri I3S scene layers (`3DObject`, node pages, Draco geometry), read into the same
//! tiles as 3D Tiles: Estonia's Maa- ja Ruumiamet publishes its buildings this way.
//! Positions are metres east, north and up from each node's box centre, in the
//! layer's projected system; only L-EST97 (EPSG:3301) is read.
use super::tileset::{Content, Region, Tile, Tileset};
use crate::Error;
use glam::{DMat4, DQuat, DVec3};
use serde_json::Value;

/// The layer's projected system: L-EST97.
const EPSG_L_EST97: u64 = 3301;
/// Node pages read at once while reading a layer.
const PAGES_AT_ONCE: usize = 8;
/// A layer has at most this many node pages (Estonia's has 72).
const MAX_PAGES: usize = 4096;
/// Nodes are switched to their children (`maxScreenThresholdSQ`) when their box's
/// diameter on screen passes the square root of their threshold (pixels on a screen
/// about 1000 high, as the tileset's `SCREEN_POINTS`): their geometric error is the
/// box's diameter times `MAX_SCREEN_ERROR_POINTS` over that root.
const SCREEN_ERROR_POINTS: f64 = super::tileset::MAX_SCREEN_ERROR_POINTS;

/// A layer read whole: its node pages as tiles (node `i` is tile `i`, the root 0),
/// each tile with a mesh holding its Draco geometry's address and its box centre in
/// L-EST97 (the transform's translation, for `decode`).
pub(super) async fn read_layer(layer: &str) -> Result<Tileset, Error> {
    let description = super::disk::cached(layer, super::disk::Order::ServerFirst).await?;
    let description: Value = serde_json::from_slice(&description)?;
    let draco = draco_buffers(&description, layer)?;
    let per_page = description["nodePages"]["nodesPerPage"]
        .as_u64()
        .filter(|&n| n > 0)
        .ok_or_else(|| unsupported(layer, "no node pages"))? as usize;
    let mut tiles = Vec::new();
    for first in (0..MAX_PAGES).step_by(PAGES_AT_ONCE) {
        let mut reads = tokio::task::JoinSet::new();
        for page in first..first + PAGES_AT_ONCE {
            let address = format!("{layer}/nodepages/{page}");
            reads.spawn(async move {
                let bytes = super::disk::cached(&address, super::disk::Order::DiskFirst).await;
                (page, bytes)
            });
        }
        let mut pages = Vec::new();
        while let Some(read) = reads.join_next().await {
            let (page, bytes) = read.map_err(|error| Error::msg(error.to_string()))?;
            pages.push((page, bytes?));
        }
        pages.sort_unstable_by_key(|(page, _)| *page);
        let mut last = false;
        for (_, bytes) in pages {
            let page: Value = serde_json::from_slice(&bytes)?;
            let nodes = page["nodes"].as_array().map_or(&[][..], Vec::as_slice);
            last |= nodes.len() < per_page;
            for node in nodes {
                let (index, tile) = node_tile(node, layer, &draco)?;
                if index >= tiles.len() {
                    tiles.resize_with(index + 1, || None);
                }
                tiles[index] = Some(tile);
            }
        }
        if last {
            break;
        }
    }
    let tiles: Vec<Tile> = tiles
        .into_iter()
        .map(|tile| tile.ok_or_else(|| unsupported(layer, "a node is missing")))
        .collect::<Result<_, _>>()?;
    if tiles
        .iter()
        .flat_map(|tile| &tile.children)
        .any(|&child| child >= tiles.len())
    {
        return Err(unsupported(layer, "a child is missing"));
    }
    Ok(Tileset { tiles })
}

fn unsupported(layer: &str, what: &str) -> Error {
    Error::Unsupported(format!("I3S {layer}: {what}"))
}

/// Each geometry definition's Draco buffer (its index among the definition's
/// buffers): the layer must be in L-EST97.
fn draco_buffers(description: &Value, layer: &str) -> Result<Vec<Option<usize>>, Error> {
    let crs = &description["spatialReference"];
    if crs["latestWkid"].as_u64().or(crs["wkid"].as_u64()) != Some(EPSG_L_EST97) {
        return Err(unsupported(layer, "not in L-EST97"));
    }
    Ok(description["geometryDefinitions"]
        .as_array()
        .map_or(&[][..], Vec::as_slice)
        .iter()
        .map(|definition| {
            definition["geometryBuffers"]
                .as_array()?
                .iter()
                .position(|buffer| buffer["compressedAttributes"]["encoding"] == "draco")
        })
        .collect())
}

/// A node page's node as a tile, with its index.
fn node_tile(node: &Value, layer: &str, draco: &[Option<usize>]) -> Result<(usize, Tile), Error> {
    let bad = || unsupported(layer, "a node without its index or box");
    let index = node["index"].as_u64().ok_or_else(bad)? as usize;
    let number = |value: &Value| value.as_f64().ok_or_else(bad);
    let triple = |value: &Value| -> Result<DVec3, Error> {
        Ok(DVec3::new(
            number(&value[0])?,
            number(&value[1])?,
            number(&value[2])?,
        ))
    };
    let obb = &node["obb"];
    let (centre, half) = (triple(&obb["center"])?, triple(&obb["halfSize"])?);
    let q = &obb["quaternion"];
    let turn = DQuat::from_xyzw(
        number(&q[0])?,
        number(&q[1])?,
        number(&q[2])?,
        number(&q[3])?,
    )
    .normalize();
    let corners = (0..8).map(|corner| {
        let sign = |bit: u32| if corner & (1 << bit) == 0 { -1.0 } else { 1.0 };
        centre + turn * (half * DVec3::new(sign(0), sign(1), sign(2)))
    });
    let mut region = Region {
        west: f64::INFINITY,
        south: f64::INFINITY,
        east: f64::NEG_INFINITY,
        north: f64::NEG_INFINITY,
        low_m: f64::INFINITY,
        high_m: f64::NEG_INFINITY,
    };
    for corner in corners {
        let (lat, lon) = L_EST97.to_geodetic(corner.x, corner.y);
        region.west = region.west.min(lon);
        region.east = region.east.max(lon);
        region.south = region.south.min(lat);
        region.north = region.north.max(lat);
        region.low_m = region.low_m.min(corner.z);
        region.high_m = region.high_m.max(corner.z);
    }
    let children: Vec<usize> = node["children"]
        .as_array()
        .map_or(&[][..], Vec::as_slice)
        .iter()
        .filter_map(|child| child.as_u64().map(|child| child as usize))
        .collect();
    // A leaf has nothing finer; a node without a threshold (the root) always is.
    let geometric_error = if children.is_empty() {
        0.0
    } else {
        match node["lodThreshold"].as_f64().filter(|&t| t > 0.0) {
            Some(threshold) => 2.0 * half.length() * SCREEN_ERROR_POINTS / threshold.sqrt(),
            None => f64::INFINITY,
        }
    };
    let geometry = &node["mesh"]["geometry"];
    let content = match (
        geometry["resource"].as_u64(),
        geometry["definition"]
            .as_u64()
            .and_then(|definition| draco.get(definition as usize).copied().flatten()),
    ) {
        (Some(resource), Some(buffer)) => {
            Content::Model(format!("{layer}/nodes/{resource}/geometries/{buffer}"))
        }
        _ => Content::None,
    };
    Ok((
        index,
        Tile {
            region,
            geometric_error,
            adds: false,
            content,
            children,
            transform: DMat4::from_translation(centre),
        },
    ))
}

/// A node's Draco geometry as triangles in Earth-centred coordinates: `transform` is
/// its tile's, holding the box centre (L-EST97 metres; heights above sea level, as
/// good as the ellipsoid's here: buildings are stood on the app's ground).
pub(super) fn decode(bytes: &[u8], transform: DMat4) -> Result<super::gltf::Triangles, Error> {
    let centre = transform.w_axis.truncate();
    let (positions, features, indices) = super::draco::decode_by_type(bytes)?;
    let points: Vec<DVec3> = positions
        .chunks_exact(3)
        .map(|offset| {
            let (lat, lon) = L_EST97.to_geodetic(centre.x + offset[0], centre.y + offset[1]);
            globecraft_core::ecef::from_geodetic(lat, lon, centre.z + offset[2])
        })
        .collect();
    let count = points.len() as u32;
    let triangles: Vec<[u32; 3]> = indices
        .chunks_exact(3)
        .map(|t| [t[0], t[1], t[2]])
        .filter(|t| t.iter().all(|&corner| corner < count))
        .collect();
    Ok(super::gltf::Triangles {
        building: features.unwrap_or_else(|| vec![0; points.len()]),
        two_sided: vec![true; triangles.len()],
        points,
        triangles,
        ..Default::default()
    })
}

/// A Lambert conformal conic projection with two standard parallels (Snyder, Map
/// Projections, 1987, pp. 107–109), on GRS80.
struct Lambert {
    origin_lon: f64,
    false_easting: f64,
    false_northing: f64,
    n: f64,
    /// a·F, and ρ at the origin's latitude.
    af: f64,
    rho0: f64,
    e: f64,
}

/// GRS80 (as WGS84's, within a tenth of a millimetre).
const GRS80_A_M: f64 = 6_378_137.0;
const GRS80_F: f64 = 1.0 / 298.257_222_101;

/// EPSG:3301.
static L_EST97: std::sync::LazyLock<Lambert> = std::sync::LazyLock::new(|| {
    Lambert::new(
        57.517_553_930_555_6,
        24.0,
        59.333_333_333_333_3,
        58.0,
        500_000.0,
        6_375_000.0,
    )
});

impl Lambert {
    fn new(lat0: f64, lon0: f64, lat1: f64, lat2: f64, easting: f64, northing: f64) -> Self {
        let e = (GRS80_F * (2.0 - GRS80_F)).sqrt();
        let m = |lat: f64| {
            let s = lat.to_radians().sin();
            lat.to_radians().cos() / (1.0 - e * e * s * s).sqrt()
        };
        let t = |lat: f64| {
            let (phi, s) = (lat.to_radians(), lat.to_radians().sin());
            (std::f64::consts::FRAC_PI_4 - phi / 2.0).tan()
                / ((1.0 - e * s) / (1.0 + e * s)).powf(e / 2.0)
        };
        let n = (m(lat1).ln() - m(lat2).ln()) / (t(lat1).ln() - t(lat2).ln());
        let af = GRS80_A_M * m(lat1) / (n * t(lat1).powf(n));
        Self {
            origin_lon: lon0,
            false_easting: easting,
            false_northing: northing,
            n,
            af,
            rho0: af * t(lat0).powf(n),
            e,
        }
    }

    /// (latitude, longitude) in degrees of a projected point (metres).
    fn to_geodetic(&self, easting: f64, northing: f64) -> (f64, f64) {
        let x = easting - self.false_easting;
        let y = self.rho0 - (northing - self.false_northing);
        let rho = x.hypot(y).copysign(self.n);
        let t = (rho / self.af).powf(1.0 / self.n);
        let theta = (x * self.n.signum()).atan2(y * self.n.signum());
        let e = self.e;
        let mut phi = std::f64::consts::FRAC_PI_2 - 2.0 * t.atan();
        for _ in 0..8 {
            let s = phi.sin();
            phi = std::f64::consts::FRAC_PI_2
                - 2.0 * (t * ((1.0 - e * s) / (1.0 + e * s)).powf(e / 2.0)).atan();
        }
        (
            phi.to_degrees(),
            (theta / self.n).to_degrees() + self.origin_lon,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn l_est97_points_are_where_proj_puts_them() {
        // From PROJ (pyproj 3, EPSG:3301 → 4326), 2026-12-09.
        for (easting, northing, lat, lon) in [
            (542_000.0, 6_589_000.0, 59.436_750_698, 24.740_141_531),
            (
                552_242.906_214_7,
                6_591_048.230_146_2,
                59.453_996_137,
                24.921_121_474,
            ),
            (370_083.43, 6_377_179.09, 57.518_266_014, 21.831_917_394),
            (738_969.55, 6_633_514.35, 59.770_312_799, 28.255_509_501),
        ] {
            let (got_lat, got_lon) = L_EST97.to_geodetic(easting, northing);
            assert!(
                (got_lat - lat).abs() < 1e-8 && (got_lon - lon).abs() < 1e-8,
                "({easting}, {northing}): {got_lat}, {got_lon}, not {lat}, {lon}"
            );
        }
    }

    #[test]
    fn a_node_page_becomes_tiles_with_their_geometry_and_box() {
        let layer = "https://x/SceneServer/layers/0";
        let description: Value = serde_json::from_str(
            r#"{"spatialReference":{"wkid":3301,"latestWkid":3301},
                "nodePages":{"nodesPerPage":64},
                "geometryDefinitions":[{"geometryBuffers":[{"offset":8},
                    {"compressedAttributes":{"encoding":"draco","attributes":["position"]}}]}]}"#,
        )
        .unwrap();
        let draco = draco_buffers(&description, layer).unwrap();
        assert_eq!(draco, [Some(1)]);
        let node: Value = serde_json::from_str(
            r#"{"index":5,"parentIndex":4,"lodThreshold":1000000,
                "obb":{"center":[552242.9,6591048.2,148.2],"halfSize":[800,250,120],
                       "quaternion":[0,0,0,1]},
                "mesh":{"geometry":{"definition":0,"resource":4}},"children":[9,10]}"#,
        )
        .unwrap();
        let (index, tile) = node_tile(&node, layer, &draco).unwrap();
        assert_eq!(index, 5);
        assert_eq!(tile.children, [9, 10]);
        assert!(!tile.adds);
        assert!(matches!(&tile.content,
            Content::Model(address) if address == "https://x/SceneServer/layers/0/nodes/4/geometries/1"));
        // East Tallinn, 1.6 km wide.
        let r = &tile.region;
        assert!((59.44..59.46).contains(&r.south) && (59.45..59.47).contains(&r.north));
        assert!((24.90..24.92).contains(&r.west) && (24.92..24.94).contains(&r.east));
        assert!((r.low_m - 28.2).abs() < 1e-6 && (r.high_m - 268.2).abs() < 1e-6);
        // A 1.7 km box switched at 1000 pixels: 27 m of error.
        assert!((tile.geometric_error - 2.0 * 853.4 * 16.0 / 1000.0).abs() < 1.0);
        assert_eq!(
            tile.transform.w_axis.truncate(),
            DVec3::new(552242.9, 6591048.2, 148.2)
        );
        let other: Value = serde_json::from_str(r#"{"spatialReference":{"wkid":3857}}"#).unwrap();
        assert!(draco_buffers(&other, layer).is_err());
    }
}
