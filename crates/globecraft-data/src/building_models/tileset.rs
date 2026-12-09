//! A 3D Tiles tileset (`tileset.json`, versions 1.0 and 1.1) as a tree of tiles, with
//! external tilesets grafted in as they load, and the tiles a view needs: by their
//! screen-space error, near and in front of the camera first.
use crate::Error;
use glam::{DMat4, DVec3};
use globecraft_core::{VERTICAL_FOV_HALF_TAN, ecef};
use serde_json::Value;

/// A tile's box on the ground: degrees, and heights over the ellipsoid (metres).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Region {
    pub west: f64,
    pub south: f64,
    pub east: f64,
    pub north: f64,
    pub low_m: f64,
    pub high_m: f64,
}

impl Region {
    fn of_points(points: impl IntoIterator<Item = DVec3>) -> Self {
        let mut region = Self {
            west: f64::INFINITY,
            south: f64::INFINITY,
            east: f64::NEG_INFINITY,
            north: f64::NEG_INFINITY,
            low_m: f64::INFINITY,
            high_m: f64::NEG_INFINITY,
        };
        for point in points {
            let (lat, lon, h) = ecef::to_geodetic(point);
            region.west = region.west.min(lon);
            region.east = region.east.max(lon);
            region.south = region.south.min(lat);
            region.north = region.north.max(lat);
            region.low_m = region.low_m.min(h);
            region.high_m = region.high_m.max(h);
        }
        region
    }

    /// Whether (`lat`, `lon`) is inside, give or take `margin_deg`.
    pub fn contains(&self, lat: f64, lon: f64, margin_deg: f64) -> bool {
        lat >= self.south - margin_deg
            && lat <= self.north + margin_deg
            && lon >= self.west - margin_deg
            && lon <= self.east + margin_deg
    }
}

/// What a tile holds.
#[derive(Clone, Debug, PartialEq)]
pub enum Content {
    None,
    /// A `.b3dm` or `.glb` at this address.
    Model(String),
    /// Another tileset at this address, its root becoming this tile's child once read.
    Tileset(String),
}

#[derive(Clone, Debug)]
pub struct Tile {
    pub region: Region,
    pub geometric_error: f64,
    /// Children add to this tile's content (`ADD`) rather than replace it.
    pub adds: bool,
    pub content: Content,
    pub children: Vec<usize>,
    /// The tile's frame in Earth-centred coordinates (its and its parents' transforms).
    pub transform: DMat4,
}

/// Tiles nested deeper than this are a broken file.
const MAX_DEPTH: usize = 64;

#[derive(Debug, Default)]
pub struct Tileset {
    pub tiles: Vec<Tile>,
}

impl Tileset {
    /// A tileset read from `json`, fetched from `address`; its root is tile 0.
    pub fn parse(json: &[u8], address: &str) -> Result<Self, Error> {
        Self::parse_under(json, address, DMat4::IDENTITY, false)
    }

    /// Adds the tileset in `json` (from `address`) as the child of tile `parent`.
    /// Returns its root.
    pub fn graft(&mut self, json: &[u8], address: &str, parent: usize) -> Result<usize, Error> {
        let (frame, adds) = (self.tiles[parent].transform, self.tiles[parent].adds);
        let sub = Self::parse_under(json, address, frame, adds)?;
        Ok(self.attach(sub, parent))
    }

    /// A tileset read from `json` (from `address`) on its own, for a tile whose frame
    /// is `frame` and whose children `adds`: read off the interface's thread (some of
    /// swisstopo's are 9 MB), then `attach`ed.
    pub fn parse_under(
        json: &[u8],
        address: &str,
        frame: DMat4,
        adds: bool,
    ) -> Result<Self, Error> {
        let mut tileset = Self::default();
        tileset.read(json, address, frame, adds)?;
        Ok(tileset)
    }

    /// Hangs `sub` under tile `parent`; returns its root's index.
    pub fn attach(&mut self, sub: Self, parent: usize) -> usize {
        let offset = self.tiles.len();
        self.tiles.extend(sub.tiles.into_iter().map(|mut tile| {
            for child in &mut tile.children {
                *child += offset;
            }
            tile
        }));
        self.tiles[parent].children.push(offset);
        offset
    }

    /// Reads a tileset into this empty one.
    fn read(&mut self, json: &[u8], address: &str, frame: DMat4, adds: bool) -> Result<(), Error> {
        let json: Value = serde_json::from_slice(json)?;
        let root = json
            .get("root")
            .ok_or_else(|| Error::Unsupported("a tileset without a root".into()))?;
        let base = url::Url::parse(address).map_err(|e| Error::msg(format!("{address}: {e}")))?;
        // Each tile with its parent's index, frame and refinement, and its depth.
        let mut stack: Vec<(&Value, Option<usize>, DMat4, bool, usize)> =
            vec![(root, None, frame, adds, 0)];
        while let Some((tile, parent, frame, inherited, depth)) = stack.pop() {
            if depth > MAX_DEPTH {
                return Err(Error::Unsupported("a tileset nested too deep".into()));
            }
            let transform = frame * matrix(tile.get("transform"));
            let adds = match tile.get("refine").and_then(Value::as_str) {
                Some(refine) => refine.eq_ignore_ascii_case("ADD"),
                None => inherited,
            };
            let region = tile
                .get("boundingVolume")
                .and_then(|volume| bounds(volume, transform))
                .unwrap_or(Region {
                    west: -180.0,
                    south: -90.0,
                    east: 180.0,
                    north: 90.0,
                    low_m: 0.0,
                    high_m: 0.0,
                });
            let uri = tile
                .get("content")
                .and_then(|c| c.get("uri").or_else(|| c.get("url")))
                .or_else(|| tile.pointer("/contents/0/uri"))
                .and_then(Value::as_str);
            let content = match uri.and_then(|uri| base.join(uri).ok()) {
                Some(address) if address.path().ends_with(".json") => {
                    Content::Tileset(address.to_string())
                }
                Some(address) => Content::Model(address.to_string()),
                None => Content::None,
            };
            let index = self.tiles.len();
            self.tiles.push(Tile {
                region,
                geometric_error: tile
                    .get("geometricError")
                    .and_then(Value::as_f64)
                    .unwrap_or(0.0),
                adds,
                content,
                children: Vec::new(),
                transform,
            });
            if let Some(parent) = parent {
                self.tiles[parent].children.push(index);
            }
            for child in tile
                .get("children")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
            {
                stack.push((child, Some(index), transform, adds, depth + 1));
            }
        }
        Ok(())
    }
}

fn matrix(value: Option<&Value>) -> DMat4 {
    value
        .and_then(Value::as_array)
        .and_then(|m| m.iter().map(Value::as_f64).collect::<Option<Vec<f64>>>())
        .filter(|m| m.len() == 16)
        .map_or(DMat4::IDENTITY, |m| DMat4::from_cols_slice(&m))
}

/// A bounding volume's region: `region` as given (radians), a `box` or `sphere` in
/// the tile's frame by its corners.
fn bounds(volume: &Value, transform: DMat4) -> Option<Region> {
    let numbers = |key: &str| -> Option<Vec<f64>> {
        volume
            .get(key)?
            .as_array()?
            .iter()
            .map(Value::as_f64)
            .collect()
    };
    if let Some(r) = numbers("region").filter(|r| r.len() == 6) {
        return Some(Region {
            west: r[0].to_degrees(),
            south: r[1].to_degrees(),
            east: r[2].to_degrees(),
            north: r[3].to_degrees(),
            low_m: r[4],
            high_m: r[5],
        });
    }
    if let Some(b) = numbers("box").filter(|b| b.len() == 12) {
        let centre = DVec3::new(b[0], b[1], b[2]);
        let axes = [
            DVec3::new(b[3], b[4], b[5]),
            DVec3::new(b[6], b[7], b[8]),
            DVec3::new(b[9], b[10], b[11]),
        ];
        let corners = (0..8).map(|corner: u32| {
            let sign = |bit: u32| if corner >> bit & 1 == 1 { 1.0 } else { -1.0 };
            transform.transform_point3(
                centre + axes[0] * sign(0) + axes[1] * sign(1) + axes[2] * sign(2),
            )
        });
        return Some(Region::of_points(corners));
    }
    if let Some(s) = numbers("sphere").filter(|s| s.len() == 4) {
        let centre = transform.transform_point3(DVec3::new(s[0], s[1], s[2]));
        let radius = s[3];
        let corners = (0..8).map(|corner: u32| {
            let sign = |bit: u32| {
                if corner >> bit & 1 == 1 {
                    radius
                } else {
                    -radius
                }
            };
            centre + DVec3::new(sign(0), sign(1), sign(2))
        });
        return Some(Region::of_points(corners));
    }
    None
}

/// Where the camera is, as the tiles are chosen for it: over the ground under it.
#[derive(Clone, Copy, Debug)]
pub struct Eye {
    pub lat: f64,
    pub lon: f64,
    /// Over the ground (metres).
    pub height_m: f64,
    pub heading_deg: f64,
    pub tilt_deg: f64,
    /// Tiles farther than this on the ground are left out (metres).
    pub range_m: f64,
}

/// Screen-space error (points) above which a tile's children are read.
pub(super) const MAX_SCREEN_ERROR_POINTS: f64 = 16.0;
/// The screen's height the error is measured against (points): a typical window.
const SCREEN_POINTS: f64 = 1_000.0;
/// Seen from less tilted than this, every direction is in view.
const TOP_DOWN_TILT_DEG: f64 = 25.0;
/// The view's half-width to either side of the heading, with a margin (degrees).
const HALF_VIEW_DEG: f64 = 70.0;
const METRES_PER_DEGREE: f64 = globecraft_core::METERS_PER_DEGREE;
/// The share of the distance to the view's bottom edge a region must reach past:
/// buildings standing nearer still rise into the view.
const BOTTOM_EDGE_SHARE: f64 = 0.6;
/// A tile seen from nearer than this counts as this near (metres).
const NEAREST_M: f64 = 1.0;

impl Eye {
    /// The camera of a view: `altitude_km` back from what it looks at along its tilt.
    pub fn of(view: crate::ViewQuery, range_m: f64) -> Self {
        let distance_m = view.altitude_km * 1000.0;
        let tilt = view.tilt_deg.clamp(0.0, 90.0).to_radians();
        let back_m = distance_m * tilt.sin();
        let heading = view.heading_deg.to_radians();
        let lat = view.latitude - back_m * heading.cos() / METRES_PER_DEGREE;
        let lon = view.longitude
            - back_m * heading.sin()
                / (METRES_PER_DEGREE * view.latitude.to_radians().cos().max(0.01));
        Self {
            lat,
            lon,
            height_m: distance_m * tilt.cos(),
            heading_deg: view.heading_deg,
            tilt_deg: view.tilt_deg,
            range_m,
        }
    }

    /// On the ground, the metres east and north from the eye to (`lat`, `lon`).
    fn offset(&self, lat: f64, lon: f64) -> (f64, f64) {
        (
            (lon - self.lon) * METRES_PER_DEGREE * self.lat.to_radians().cos(),
            (lat - self.lat) * METRES_PER_DEGREE,
        )
    }

    /// The distance on the ground to the nearest point of `region` (0 inside it).
    fn ground_distance(&self, region: &Region) -> f64 {
        let lat = self.lat.clamp(region.south, region.north);
        let lon = self.lon.clamp(region.west, region.east);
        let (east, north) = self.offset(lat, lon);
        east.hypot(north)
    }

    /// The distance from the eye to `region`, its buildings standing on the ground.
    fn distance(&self, region: &Region) -> f64 {
        let above = (self.height_m - (region.high_m - region.low_m).max(0.0)).max(0.0);
        self.ground_distance(region).hypot(above).max(NEAREST_M)
    }

    /// Whether some of `region` is in range and in front of the camera.
    fn sees(&self, region: &Region) -> bool {
        let ground = self.ground_distance(region);
        if ground > self.range_m {
            return false;
        }
        if self.tilt_deg < TOP_DOWN_TILT_DEG {
            return true;
        }
        // Tilted, the view's bottom edge meets the ground this far ahead: a region
        // wholly nearer (under or behind the camera) is out of view.
        let bottom_tilt = self.tilt_deg.to_radians() - VERTICAL_FOV_HALF_TAN.atan();
        if bottom_tilt > 0.0 {
            let bottom_m = self.height_m * bottom_tilt.tan() * BOTTOM_EDGE_SHARE;
            let farthest = [
                (region.south, region.west),
                (region.south, region.east),
                (region.north, region.west),
                (region.north, region.east),
            ]
            .iter()
            .map(|&(lat, lon)| {
                let (east, north) = self.offset(lat, lon);
                east.hypot(north)
            })
            .fold(0.0, f64::max);
            if farthest < bottom_m {
                return false;
            }
        }
        if ground == 0.0 {
            return true;
        }
        // The bearings of its corners from the heading. It is in view when a corner
        // is, or when its span of directions holds the heading: the heading is not in
        // the widest gap between its corners' bearings.
        let relative = |lat: f64, lon: f64| {
            let (east, north) = self.offset(lat, lon);
            let bearing = east.atan2(north).to_degrees();
            (bearing - self.heading_deg + 540.0).rem_euclid(360.0) - 180.0
        };
        let mut angles = [
            relative(region.south, region.west),
            relative(region.south, region.east),
            relative(region.north, region.west),
            relative(region.north, region.east),
        ];
        if angles.iter().any(|a| a.abs() <= HALF_VIEW_DEG) {
            return true;
        }
        angles.sort_by(f64::total_cmp);
        // The widest gap, from one corner's bearing round to the next.
        let mut gap = (angles[3], angles[0] + 360.0);
        for pair in angles.windows(2) {
            if pair[1] - pair[0] > gap.1 - gap.0 {
                gap = (pair[0], pair[1]);
            }
        }
        let heading_in_gap = (gap.0 < 0.0 && gap.1 > 0.0) || (gap.0 < 360.0 && gap.1 > 360.0);
        !heading_in_gap
    }

    /// A tile's screen-space error seen from here (points).
    fn screen_error(&self, tile: &Tile) -> f64 {
        tile.geometric_error * SCREEN_POINTS
            / (2.0 * self.distance(&tile.region) * VERTICAL_FOV_HALF_TAN)
    }
}

/// What a view needs of a tileset.
#[derive(Debug, Default, PartialEq)]
pub struct Selection {
    /// The model contents to draw (tile index), nearest first.
    pub shown: Vec<usize>,
    /// Contents and external tilesets to load (tile index, distance in metres).
    pub wanted: Vec<(usize, f64)>,
}

impl Tileset {
    /// The tiles `eye` needs; `ready` says whether a tile's model content is loaded.
    /// A tile whose children replace it stays shown until all of theirs are ready.
    pub fn select(&self, eye: &Eye, ready: &dyn Fn(usize) -> bool) -> Selection {
        let mut selection = Selection::default();
        if !self.tiles.is_empty() {
            self.visit(0, eye, ready, &mut selection);
        }
        selection.shown.sort_by(|&a, &b| {
            eye.distance(&self.tiles[a].region)
                .total_cmp(&eye.distance(&self.tiles[b].region))
        });
        selection.wanted.sort_by(|a, b| a.1.total_cmp(&b.1));
        selection
    }

    /// Visits tile `index`: whether everything it needs to show is ready.
    fn visit(
        &self,
        index: usize,
        eye: &Eye,
        ready: &dyn Fn(usize) -> bool,
        out: &mut Selection,
    ) -> bool {
        let tile = &self.tiles[index];
        if !eye.sees(&tile.region) {
            return true;
        }
        let distance = eye.distance(&tile.region);
        let refine = eye.screen_error(tile) > MAX_SCREEN_ERROR_POINTS;
        // Its own model, shown and asked for.
        let own = |out: &mut Selection| -> bool {
            match tile.content {
                Content::Model(_) if ready(index) => {
                    out.shown.push(index);
                    true
                }
                Content::Model(_) => {
                    out.wanted.push((index, distance));
                    false
                }
                _ => true,
            }
        };
        // An external tileset is the tile's content: read when the tile is reached
        // (its parent refined), and gone through as its child.
        if matches!(tile.content, Content::Tileset(_)) {
            if tile.children.is_empty() {
                out.wanted.push((index, distance));
                return false;
            }
            let mut theirs = true;
            for &child in &tile.children {
                theirs &= self.visit(child, eye, ready, out);
            }
            return theirs;
        }
        if !refine || tile.children.is_empty() {
            return own(out);
        }
        if tile.adds {
            let mine = own(out);
            let mut theirs = true;
            for &child in &tile.children {
                theirs &= self.visit(child, eye, ready, out);
            }
            return mine && theirs;
        }
        // Replaced by its children: they show when all are ready, it until then.
        let shown_before = out.shown.len();
        let mut theirs = true;
        for &child in &tile.children {
            theirs &= self.visit(child, eye, ready, out);
        }
        if theirs {
            return true;
        }
        if matches!(tile.content, Content::Model(_)) && ready(index) {
            out.shown.truncate(shown_before);
            out.shown.push(index);
            return true;
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A 3D BAG-like tree: a root over two 800 m boxes, each replaced by two leaves.
    fn tree() -> Tileset {
        let region = |west: f64, east: f64, error: f64, content: &str, children: &str| {
            let rad = |deg: f64| deg.to_radians();
            format!(
                r#"{{"boundingVolume":{{"region":[{},{},{},{},0,30]}},"geometricError":{error},{content}"children":[{children}]}}"#,
                rad(west),
                rad(52.0),
                rad(east),
                rad(52.01),
            )
        };
        let leaf = |west: f64, name: &str| {
            region(
                west,
                west + 0.005,
                0.0,
                &format!(r#""content":{{"uri":"t/{name}.glb"}},"#),
                "",
            )
        };
        let json = format!(
            r#"{{"asset":{{"version":"1.1"}},"root":{{"boundingVolume":{{"region":[{},{},{},{},0,30]}},"geometricError":500,"refine":"REPLACE","content":{{"uri":"coarse.glb"}},"children":[{},{}]}}}}"#,
            4.0f64.to_radians(),
            52.0f64.to_radians(),
            4.02f64.to_radians(),
            52.01f64.to_radians(),
            region(
                4.0,
                4.01,
                20.0,
                "",
                &[leaf(4.0, "a"), leaf(4.005, "b")].join(",")
            ),
            region(
                4.01,
                4.02,
                20.0,
                r#""content":{"uri":"sub/tileset.json"},"#,
                ""
            ),
        );
        Tileset::parse(json.as_bytes(), "https://example.org/bag/tileset.json").unwrap()
    }

    fn eye_over(lat: f64, lon: f64, height_m: f64) -> Eye {
        Eye {
            lat,
            lon,
            height_m,
            heading_deg: 0.0,
            tilt_deg: 0.0,
            range_m: 5_000.0,
        }
    }

    #[test]
    fn addresses_resolve_against_the_tileset() {
        let tileset = tree();
        assert_eq!(
            tileset.tiles[0].content,
            Content::Model("https://example.org/bag/coarse.glb".into())
        );
        assert!(
            tileset
                .tiles
                .iter()
                .any(|t| t.content == Content::Model("https://example.org/bag/t/a.glb".into()))
        );
        assert!(
            tileset.tiles.iter().any(|t| t.content
                == Content::Tileset("https://example.org/bag/sub/tileset.json".into()))
        );
    }

    #[test]
    fn the_root_shows_until_every_child_is_ready_then_the_leaves() {
        let mut tileset = tree();
        let leaf = |tileset: &Tileset, name: &str| {
            tileset
                .tiles
                .iter()
                .position(|t| {
                    t.content == Content::Model(format!("https://example.org/bag/{name}"))
                })
                .unwrap()
        };
        // From 100 km up the root's error is small: it alone.
        let far = tileset.select(&eye_over(52.005, 4.01, 100_000.0), &|_| true);
        assert_eq!(far.shown, [0]);
        // From 300 m over the middle: the second box's tileset is not read, so the
        // root stays shown, and that tileset and the leaves are asked for.
        let near = eye_over(52.005, 4.008, 300.0);
        let waiting = tileset.select(&near, &|_| true);
        assert_eq!(waiting.shown, [0]);
        let host = tileset
            .tiles
            .iter()
            .position(|t| matches!(t.content, Content::Tileset(_)))
            .unwrap();
        assert!(waiting.wanted.iter().any(|&(t, _)| t == host));
        // Its tileset read, hanging under its tile: the leaves of both boxes show.
        let sub = format!(
            r#"{{"root":{{"boundingVolume":{{"region":[{},{},{},{},0,30]}},"geometricError":0,"content":{{"uri":"c.glb"}}}}}}"#,
            4.01f64.to_radians(),
            52.0f64.to_radians(),
            4.02f64.to_radians(),
            52.01f64.to_radians(),
        );
        let root = tileset
            .graft(
                sub.as_bytes(),
                "https://example.org/bag/sub/tileset.json",
                host,
            )
            .unwrap();
        assert_eq!(tileset.tiles[host].children, [root]);
        assert_eq!(
            tileset.tiles[root].content,
            Content::Model("https://example.org/bag/sub/c.glb".into())
        );
        let ready = tileset.select(&near, &|_| true);
        let mut shown = ready.shown.clone();
        shown.sort();
        let mut expected = vec![leaf(&tileset, "t/a.glb"), leaf(&tileset, "t/b.glb"), root];
        expected.sort();
        assert_eq!(shown, expected);
        // A leaf not ready: the root again, and the leaf asked for.
        let a = leaf(&tileset, "t/a.glb");
        let loading = tileset.select(&near, &|tile| tile != a);
        assert_eq!(loading.shown, [0]);
        assert!(loading.wanted.iter().any(|&(t, _)| t == a));
    }

    #[test]
    fn tiles_behind_a_tilted_camera_are_skipped() {
        let tileset = tree();
        // Looking north, tilted, from just north of everything: nothing is in front.
        let behind = Eye {
            lat: 52.0115,
            lon: 4.01,
            height_m: 100.0,
            heading_deg: 0.0,
            tilt_deg: 70.0,
            range_m: 5_000.0,
        };
        assert_eq!(
            tileset.select(&behind, &|_| true).shown,
            Vec::<usize>::new()
        );
        let facing = Eye {
            heading_deg: 180.0,
            ..behind
        };
        assert!(!tileset.select(&facing, &|_| true).shown.is_empty());
    }

    #[test]
    fn boxes_become_regions() {
        // A 3D BAG box round Delft (Earth-centred, half-axes of about 1.5 km).
        let volume: Value = serde_json::from_str(
            r#"{"box":[3922553.6,301253.8,5000578.6,-1531.6,19070.5,336.5,-14860.3,-1404.7,11972.7,169.2,9.9,209.7]}"#,
        )
        .unwrap();
        let region = bounds(&volume, DMat4::IDENTITY).unwrap();
        assert!(region.contains(51.95, 4.4, 0.0), "{region:?}");
        assert!(region.west < region.east && region.south < region.north);
    }
}
