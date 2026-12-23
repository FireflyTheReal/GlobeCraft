//! PLATEAU (Japan's MLIT): one composite tileset per prefecture and level of detail,
//! from the data catalogue (`api.plateauview.mlit.go.jp/datacatalog/plateau-datasets`,
//! checked 2026-12-09): LoD2 (44 prefectures; with photographs of walls and roofs or
//! without, `root_address`), then LoD1 (45), whose cities with LoD2 are left out once
//! both are read (`lod1_fill`). Their `latest`
//! addresses stay as the cities' data is renewed each year.
use super::{ModelSource, tileset::Eye};

/// The prefectures' roots: LoD2 first, then LoD1.
/// PLATEAU's source code (`ModelSource::code`).
pub(super) const CODE: &str = "models_plateau";

pub(super) const ROOTS: &[&str] = &[
    "https://api.plateauview.mlit.go.jp/datacatalog/3dtiles/01-bldg-lod2-notexture-latest/tileset.json",
    "https://api.plateauview.mlit.go.jp/datacatalog/3dtiles/02-bldg-lod2-notexture-latest/tileset.json",
    "https://api.plateauview.mlit.go.jp/datacatalog/3dtiles/03-bldg-lod2-notexture-latest/tileset.json",
    "https://api.plateauview.mlit.go.jp/datacatalog/3dtiles/04-bldg-lod2-notexture-latest/tileset.json",
    "https://api.plateauview.mlit.go.jp/datacatalog/3dtiles/05-bldg-lod2-notexture-latest/tileset.json",
    "https://api.plateauview.mlit.go.jp/datacatalog/3dtiles/07-bldg-lod2-notexture-latest/tileset.json",
    "https://api.plateauview.mlit.go.jp/datacatalog/3dtiles/08-bldg-lod2-notexture-latest/tileset.json",
    "https://api.plateauview.mlit.go.jp/datacatalog/3dtiles/09-bldg-lod2-notexture-latest/tileset.json",
    "https://api.plateauview.mlit.go.jp/datacatalog/3dtiles/10-bldg-lod2-notexture-latest/tileset.json",
    "https://api.plateauview.mlit.go.jp/datacatalog/3dtiles/11-bldg-lod2-notexture-latest/tileset.json",
    "https://api.plateauview.mlit.go.jp/datacatalog/3dtiles/12-bldg-lod2-notexture-latest/tileset.json",
    "https://api.plateauview.mlit.go.jp/datacatalog/3dtiles/13-bldg-lod2-notexture-latest/tileset.json",
    "https://api.plateauview.mlit.go.jp/datacatalog/3dtiles/14-bldg-lod2-notexture-latest/tileset.json",
    "https://api.plateauview.mlit.go.jp/datacatalog/3dtiles/15-bldg-lod2-notexture-latest/tileset.json",
    "https://api.plateauview.mlit.go.jp/datacatalog/3dtiles/16-bldg-lod2-notexture-latest/tileset.json",
    "https://api.plateauview.mlit.go.jp/datacatalog/3dtiles/17-bldg-lod2-notexture-latest/tileset.json",
    "https://api.plateauview.mlit.go.jp/datacatalog/3dtiles/19-bldg-lod2-notexture-latest/tileset.json",
    "https://api.plateauview.mlit.go.jp/datacatalog/3dtiles/20-bldg-lod2-notexture-latest/tileset.json",
    "https://api.plateauview.mlit.go.jp/datacatalog/3dtiles/21-bldg-lod2-notexture-latest/tileset.json",
    "https://api.plateauview.mlit.go.jp/datacatalog/3dtiles/22-bldg-lod2-notexture-latest/tileset.json",
    "https://api.plateauview.mlit.go.jp/datacatalog/3dtiles/23-bldg-lod2-notexture-latest/tileset.json",
    "https://api.plateauview.mlit.go.jp/datacatalog/3dtiles/24-bldg-lod2-notexture-latest/tileset.json",
    "https://api.plateauview.mlit.go.jp/datacatalog/3dtiles/25-bldg-lod2-notexture-latest/tileset.json",
    "https://api.plateauview.mlit.go.jp/datacatalog/3dtiles/26-bldg-lod2-notexture-latest/tileset.json",
    "https://api.plateauview.mlit.go.jp/datacatalog/3dtiles/27-bldg-lod2-notexture-latest/tileset.json",
    "https://api.plateauview.mlit.go.jp/datacatalog/3dtiles/28-bldg-lod2-notexture-latest/tileset.json",
    "https://api.plateauview.mlit.go.jp/datacatalog/3dtiles/29-bldg-lod2-notexture-latest/tileset.json",
    "https://api.plateauview.mlit.go.jp/datacatalog/3dtiles/30-bldg-lod2-notexture-latest/tileset.json",
    "https://api.plateauview.mlit.go.jp/datacatalog/3dtiles/31-bldg-lod2-notexture-latest/tileset.json",
    "https://api.plateauview.mlit.go.jp/datacatalog/3dtiles/32-bldg-lod2-notexture-latest/tileset.json",
    "https://api.plateauview.mlit.go.jp/datacatalog/3dtiles/33-bldg-lod2-notexture-latest/tileset.json",
    "https://api.plateauview.mlit.go.jp/datacatalog/3dtiles/34-bldg-lod2-notexture-latest/tileset.json",
    "https://api.plateauview.mlit.go.jp/datacatalog/3dtiles/35-bldg-lod2-notexture-latest/tileset.json",
    "https://api.plateauview.mlit.go.jp/datacatalog/3dtiles/36-bldg-lod2-notexture-latest/tileset.json",
    "https://api.plateauview.mlit.go.jp/datacatalog/3dtiles/37-bldg-lod2-notexture-latest/tileset.json",
    "https://api.plateauview.mlit.go.jp/datacatalog/3dtiles/38-bldg-lod2-notexture-latest/tileset.json",
    "https://api.plateauview.mlit.go.jp/datacatalog/3dtiles/39-bldg-lod2-notexture-latest/tileset.json",
    "https://api.plateauview.mlit.go.jp/datacatalog/3dtiles/40-bldg-lod2-notexture-latest/tileset.json",
    "https://api.plateauview.mlit.go.jp/datacatalog/3dtiles/41-bldg-lod2-notexture-latest/tileset.json",
    "https://api.plateauview.mlit.go.jp/datacatalog/3dtiles/42-bldg-lod2-notexture-latest/tileset.json",
    "https://api.plateauview.mlit.go.jp/datacatalog/3dtiles/43-bldg-lod2-notexture-latest/tileset.json",
    "https://api.plateauview.mlit.go.jp/datacatalog/3dtiles/44-bldg-lod2-notexture-latest/tileset.json",
    "https://api.plateauview.mlit.go.jp/datacatalog/3dtiles/46-bldg-lod2-notexture-latest/tileset.json",
    "https://api.plateauview.mlit.go.jp/datacatalog/3dtiles/47-bldg-lod2-notexture-latest/tileset.json",
    "https://api.plateauview.mlit.go.jp/datacatalog/3dtiles/01-bldg-lod1-latest/tileset.json",
    "https://api.plateauview.mlit.go.jp/datacatalog/3dtiles/02-bldg-lod1-latest/tileset.json",
    "https://api.plateauview.mlit.go.jp/datacatalog/3dtiles/03-bldg-lod1-latest/tileset.json",
    "https://api.plateauview.mlit.go.jp/datacatalog/3dtiles/04-bldg-lod1-latest/tileset.json",
    "https://api.plateauview.mlit.go.jp/datacatalog/3dtiles/05-bldg-lod1-latest/tileset.json",
    "https://api.plateauview.mlit.go.jp/datacatalog/3dtiles/07-bldg-lod1-latest/tileset.json",
    "https://api.plateauview.mlit.go.jp/datacatalog/3dtiles/08-bldg-lod1-latest/tileset.json",
    "https://api.plateauview.mlit.go.jp/datacatalog/3dtiles/09-bldg-lod1-latest/tileset.json",
    "https://api.plateauview.mlit.go.jp/datacatalog/3dtiles/10-bldg-lod1-latest/tileset.json",
    "https://api.plateauview.mlit.go.jp/datacatalog/3dtiles/11-bldg-lod1-latest/tileset.json",
    "https://api.plateauview.mlit.go.jp/datacatalog/3dtiles/12-bldg-lod1-latest/tileset.json",
    "https://api.plateauview.mlit.go.jp/datacatalog/3dtiles/13-bldg-lod1-latest/tileset.json",
    "https://api.plateauview.mlit.go.jp/datacatalog/3dtiles/14-bldg-lod1-latest/tileset.json",
    "https://api.plateauview.mlit.go.jp/datacatalog/3dtiles/15-bldg-lod1-latest/tileset.json",
    "https://api.plateauview.mlit.go.jp/datacatalog/3dtiles/16-bldg-lod1-latest/tileset.json",
    "https://api.plateauview.mlit.go.jp/datacatalog/3dtiles/17-bldg-lod1-latest/tileset.json",
    "https://api.plateauview.mlit.go.jp/datacatalog/3dtiles/19-bldg-lod1-latest/tileset.json",
    "https://api.plateauview.mlit.go.jp/datacatalog/3dtiles/20-bldg-lod1-latest/tileset.json",
    "https://api.plateauview.mlit.go.jp/datacatalog/3dtiles/21-bldg-lod1-latest/tileset.json",
    "https://api.plateauview.mlit.go.jp/datacatalog/3dtiles/22-bldg-lod1-latest/tileset.json",
    "https://api.plateauview.mlit.go.jp/datacatalog/3dtiles/23-bldg-lod1-latest/tileset.json",
    "https://api.plateauview.mlit.go.jp/datacatalog/3dtiles/24-bldg-lod1-latest/tileset.json",
    "https://api.plateauview.mlit.go.jp/datacatalog/3dtiles/25-bldg-lod1-latest/tileset.json",
    "https://api.plateauview.mlit.go.jp/datacatalog/3dtiles/26-bldg-lod1-latest/tileset.json",
    "https://api.plateauview.mlit.go.jp/datacatalog/3dtiles/27-bldg-lod1-latest/tileset.json",
    "https://api.plateauview.mlit.go.jp/datacatalog/3dtiles/28-bldg-lod1-latest/tileset.json",
    "https://api.plateauview.mlit.go.jp/datacatalog/3dtiles/29-bldg-lod1-latest/tileset.json",
    "https://api.plateauview.mlit.go.jp/datacatalog/3dtiles/30-bldg-lod1-latest/tileset.json",
    "https://api.plateauview.mlit.go.jp/datacatalog/3dtiles/31-bldg-lod1-latest/tileset.json",
    "https://api.plateauview.mlit.go.jp/datacatalog/3dtiles/32-bldg-lod1-latest/tileset.json",
    "https://api.plateauview.mlit.go.jp/datacatalog/3dtiles/33-bldg-lod1-latest/tileset.json",
    "https://api.plateauview.mlit.go.jp/datacatalog/3dtiles/34-bldg-lod1-latest/tileset.json",
    "https://api.plateauview.mlit.go.jp/datacatalog/3dtiles/35-bldg-lod1-latest/tileset.json",
    "https://api.plateauview.mlit.go.jp/datacatalog/3dtiles/36-bldg-lod1-latest/tileset.json",
    "https://api.plateauview.mlit.go.jp/datacatalog/3dtiles/37-bldg-lod1-latest/tileset.json",
    "https://api.plateauview.mlit.go.jp/datacatalog/3dtiles/38-bldg-lod1-latest/tileset.json",
    "https://api.plateauview.mlit.go.jp/datacatalog/3dtiles/39-bldg-lod1-latest/tileset.json",
    "https://api.plateauview.mlit.go.jp/datacatalog/3dtiles/40-bldg-lod1-latest/tileset.json",
    "https://api.plateauview.mlit.go.jp/datacatalog/3dtiles/41-bldg-lod1-latest/tileset.json",
    "https://api.plateauview.mlit.go.jp/datacatalog/3dtiles/42-bldg-lod1-latest/tileset.json",
    "https://api.plateauview.mlit.go.jp/datacatalog/3dtiles/43-bldg-lod1-latest/tileset.json",
    "https://api.plateauview.mlit.go.jp/datacatalog/3dtiles/44-bldg-lod1-latest/tileset.json",
    "https://api.plateauview.mlit.go.jp/datacatalog/3dtiles/45-bldg-lod1-latest/tileset.json",
    "https://api.plateauview.mlit.go.jp/datacatalog/3dtiles/46-bldg-lod1-latest/tileset.json",
    "https://api.plateauview.mlit.go.jp/datacatalog/3dtiles/47-bldg-lod1-latest/tileset.json",
];

/// Each root's buildings' box (west, south, east, north in degrees), from its root tile.
const BOXES: [[f64; 4]; ROOTS.len()] = [
    [141.15, 43.0, 141.46, 43.19],  // 01 lod2
    [140.07, 40.43, 140.34, 40.8],  // 02 lod2
    [141.0, 39.44, 142.07, 39.93],  // 03 lod2
    [140.56, 38.23, 141.07, 38.45], // 04 lod2
    [140.33, 40.05, 140.74, 40.49], // 05 lod2
    [140.04, 36.86, 141.04, 37.98], // 07 lod2
    [139.76, 35.95, 140.61, 36.28], // 08 lod2
    [139.74, 36.47, 140.01, 36.73], // 09 lod2
    [139.0, 36.21, 139.63, 36.6],   // 10 lod2
    [138.71, 35.75, 139.9, 36.28],  // 11 lod2
    [139.87, 35.31, 140.55, 35.94], // 12 lod2
    [139.14, 35.5, 139.92, 35.85],  // 13 lod2
    [139.07, 35.17, 139.84, 35.67], // 14 lod2
    [138.07, 36.94, 139.68, 38.05], // 15 lod2
    [136.83, 36.66, 137.1, 36.83],  // 16 lod2
    [136.24, 36.14, 136.5, 36.38],  // 17 lod2
    [138.52, 35.5, 138.66, 35.88],  // 19 lod2
    [137.55, 35.57, 138.52, 37.03], // 20 lod2
    [136.38, 35.22, 137.09, 35.55], // 21 lod2
    [137.94, 34.64, 138.92, 35.65], // 22 lod2
    [136.71, 34.65, 137.58, 35.34], // 23 lod2
    [136.41, 34.38, 136.82, 35.07], // 24 lod2
    [136.0, 35.07, 136.36, 35.7],   // 25 lod2
    [135.03, 34.87, 135.88, 35.61], // 26 lod2
    [135.34, 34.5, 135.68, 34.98],  // 27 lod2
    [134.42, 34.59, 135.17, 35.42], // 28 lod2
    [135.65, 34.52, 135.73, 34.62], // 29 lod2
    [135.46, 33.5, 135.67, 33.64],  // 30 lod2
    [133.2, 35.27, 134.44, 35.57],  // 31 lod2
    [131.68, 34.45, 133.39, 37.25], // 32 lod2
    [133.6, 34.42, 134.38, 35.31],  // 33 lod2
    [132.4, 34.3, 133.47, 35.0],    // 34 lod2
    [131.63, 33.97, 132.03, 34.36], // 35 lod2
    [134.39, 33.68, 134.68, 34.13], // 36 lod2
    [133.92, 34.11, 134.18, 34.43], // 37 lod2
    [132.26, 33.02, 133.02, 34.07], // 38 lod2
    [133.16, 33.46, 133.63, 33.83], // 39 lod2
    [130.35, 33.0, 130.93, 34.01],  // 40 lod2
    [129.9, 33.11, 130.54, 33.43],  // 41 lod2
    [129.06, 33.05, 129.96, 33.47], // 42 lod2
    [130.41, 32.56, 130.89, 33.01], // 43 lod2
    [130.82, 32.95, 131.91, 33.46], // 44 lod2
    [129.41, 30.83, 130.45, 31.49], // 46 lod2
    [127.63, 26.18, 127.74, 26.25], // 47 lod2
    [140.91, 42.3, 143.3, 43.19],   // 01 lod1
    [140.07, 40.43, 141.34, 41.46], // 02 lod1
    [141.0, 39.44, 142.07, 39.93],  // 03 lod1
    [140.47, 38.17, 141.07, 38.45], // 04 lod1
    [140.33, 40.05, 140.74, 40.49], // 05 lod1
    [140.04, 36.86, 141.04, 37.98], // 07 lod1
    [139.76, 35.95, 140.61, 36.28], // 08 lod1
    [139.74, 36.47, 140.01, 36.73], // 09 lod1
    [139.0, 36.21, 139.63, 36.6],   // 10 lod1
    [138.71, 35.75, 139.9, 36.28],  // 11 lod1
    [139.87, 35.31, 140.55, 35.94], // 12 lod1
    [136.07, 20.42, 153.99, 35.9],  // 13 lod1
    [138.97, 35.17, 139.84, 35.67], // 14 lod1
    [138.07, 36.94, 139.68, 38.05], // 15 lod1
    [136.83, 36.65, 137.32, 36.83], // 16 lod1
    [136.24, 36.14, 136.82, 36.67], // 17 lod1
    [138.52, 35.5, 138.66, 35.88],  // 19 lod1
    [137.55, 35.57, 138.64, 37.03], // 20 lod1
    [136.38, 35.22, 137.09, 35.55], // 21 lod1
    [137.47, 34.57, 139.18, 35.65], // 22 lod1
    [136.71, 34.65, 137.58, 35.34], // 23 lod1
    [135.85, 33.78, 136.82, 35.07], // 24 lod1
    [136.0, 35.07, 136.36, 35.7],   // 25 lod1
    [135.03, 34.87, 135.88, 35.71], // 26 lod1
    [135.34, 34.34, 135.68, 34.98], // 27 lod1
    [134.42, 34.59, 135.17, 35.42], // 28 lod1
    [135.65, 34.52, 135.73, 34.62], // 29 lod1
    [135.0, 33.5, 135.97, 34.32],   // 30 lod1
    [133.2, 35.27, 134.44, 35.57],  // 31 lod1
    [131.68, 34.45, 133.39, 37.25], // 32 lod1
    [133.6, 34.42, 134.38, 35.31],  // 33 lod1
    [132.18, 34.03, 133.47, 35.0],  // 34 lod1
    [131.63, 33.97, 132.03, 34.36], // 35 lod1
    [134.39, 33.68, 134.68, 34.13], // 36 lod1
    [133.92, 34.11, 134.29, 34.43], // 37 lod1
    [132.26, 33.02, 133.02, 34.07], // 38 lod1
    [133.16, 33.46, 133.63, 33.83], // 39 lod1
    [130.03, 33.0, 131.04, 34.25],  // 40 lod1
    [129.9, 33.11, 130.54, 33.43],  // 41 lod1
    [129.06, 33.05, 129.96, 33.47], // 42 lod1
    [130.41, 32.56, 130.89, 33.01], // 43 lod1
    [130.82, 32.95, 131.91, 33.46], // 44 lod1
    [131.43, 32.49, 131.89, 32.84], // 45 lod1
    [129.41, 30.83, 130.45, 31.49], // 46 lod1
    [127.63, 26.18, 127.74, 26.25], // 47 lod1
];

/// For a LoD1 root, the same prefecture's LoD2 root, whose cities it leaves out.
const LOD2_OF: [Option<usize>; ROOTS.len()] = [
    None,
    None,
    None,
    None,
    None,
    None,
    None,
    None,
    None,
    None,
    None,
    None,
    None,
    None,
    None,
    None,
    None,
    None,
    None,
    None,
    None,
    None,
    None,
    None,
    None,
    None,
    None,
    None,
    None,
    None,
    None,
    None,
    None,
    None,
    None,
    None,
    None,
    None,
    None,
    None,
    None,
    None,
    None,
    None,
    Some(0),
    Some(1),
    Some(2),
    Some(3),
    Some(4),
    Some(5),
    Some(6),
    Some(7),
    Some(8),
    Some(9),
    Some(10),
    Some(11),
    Some(12),
    Some(13),
    Some(14),
    Some(15),
    Some(16),
    Some(17),
    Some(18),
    Some(19),
    Some(20),
    Some(21),
    Some(22),
    Some(23),
    Some(24),
    Some(25),
    Some(26),
    Some(27),
    Some(28),
    Some(29),
    Some(30),
    Some(31),
    Some(32),
    Some(33),
    Some(34),
    Some(35),
    Some(36),
    Some(37),
    Some(38),
    Some(39),
    Some(40),
    Some(41),
    None,
    Some(42),
    Some(43),
];

/// Whether root `root` of `spec` is within the eye's range: PLATEAU's prefectures by
/// their boxes; the other sources have one root, always.
pub(super) fn in_range(spec: &ModelSource, root: usize, eye: &Eye) -> bool {
    let margin = eye.range_m / globecraft_core::METERS_PER_DEGREE;
    meets(
        spec,
        root,
        [
            eye.lon - margin,
            eye.lat - margin,
            eye.lon + margin,
            eye.lat + margin,
        ],
    )
}

/// Whether root `root` of `spec` has buildings in a box (west, south, east, north), or is
/// the LoD2 root that a LoD1 root there waits for (`lod2_of`): Hokkaido's LoD2 is Sapporo
/// alone, its LoD1 other cities too.
pub(super) fn meets(spec: &ModelSource, root: usize, place: [f64; 4]) -> bool {
    let meets = |root: usize| {
        BOXES.get(root).is_none_or(|&[west, south, east, north]| {
            place[0] <= east && place[2] >= west && place[1] <= north && place[3] >= south
        })
    };
    let mut lod1 = (0..ROOTS.len()).filter(|&lod1| LOD2_OF[lod1] == Some(root));
    !is_plateau(spec) || meets(root) || lod1.any(meets)
}

/// Where the root `address` is read: PLATEAU publishes its LoD2 with photographs too.
pub(super) fn root_address(address: &str, photos: bool) -> String {
    if photos {
        address.replace("-lod2-notexture-", "-lod2-texture-")
    } else {
        address.to_owned()
    }
}

fn is_plateau(spec: &ModelSource) -> bool {
    spec.code == CODE
}

/// For a LoD1 root of PLATEAU's, the LoD2 root it waits for: its cities with LoD2
/// are left out once both are read.
pub(super) fn lod2_of(spec: &ModelSource, root: usize) -> Option<usize> {
    is_plateau(spec)
        .then(|| LOD2_OF.get(root).copied().flatten())
        .flatten()
}

/// A city tileset's municipality code: the five digits before the first `_` of a
/// path segment (`…/13116_toshima-ku_pref_2025_…/tileset.json`).
pub(super) fn city_code(address: &str) -> Option<&str> {
    address.split('/').find_map(|segment| {
        let (code, _) = segment.split_once('_')?;
        (code.len() == 5 && code.bytes().all(|b| b.is_ascii_digit())).then_some(code)
    })
}

/// Leaves out of `lod1`'s root the cities whose tilesets `lod2`'s root has.
pub(super) fn lod1_fill(lod1: &mut super::tileset::Tileset, lod2: &super::tileset::Tileset) {
    use super::tileset::Content;
    let address = |content: &Content| match content {
        Content::Tileset(address) | Content::Model(address) => Some(address.clone()),
        Content::None => None,
    };
    let with_lod2: std::collections::HashSet<String> = lod2
        .tiles
        .first()
        .into_iter()
        .flat_map(|root| &root.children)
        .filter_map(|&child| address(&lod2.tiles[child].content))
        .filter_map(|address| city_code(&address).map(str::to_owned))
        .collect();
    let Some((root, rest)) = lod1.tiles.split_first_mut() else {
        return;
    };
    let offset = 1;
    root.children.retain(|&child| {
        let content = &rest[child - offset].content;
        address(content)
            .and_then(|address| city_code(&address).map(str::to_owned))
            .is_none_or(|code| !with_lod2.contains(&code))
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_lod1_city_far_from_its_prefecture_s_lod2_has_both_read() {
        let plateau = &super::super::SOURCES[3];
        // Obihiro: in Hokkaido's LoD1 (root 44), 150 km from Sapporo's LoD2 (root 0).
        let obihiro = [143.1, 42.85, 143.2, 42.95];
        let read: Vec<usize> = (0..ROOTS.len())
            .filter(|&root| meets(plateau, root, obihiro))
            .collect();
        assert_eq!(read, [0, 44]);
        assert!(!meets(plateau, 0, [139.7, 35.6, 139.8, 35.7]));
    }

    #[test]
    fn cities_with_lod2_are_left_out_of_lod1() {
        assert_eq!(
            city_code(
                "https://a/00/x/13116_toshima-ku_pref_2025_citygml_1_op_bldg_3dtiles_13116_toshima-ku_lod1/tileset.json"
            ),
            Some("13116")
        );
        assert_eq!(city_code("https://a/tileset.json"), None);
        let composite = |cities: &[&str]| {
            let children: Vec<String> = cities
                .iter()
                .map(|city| format!(r#"{{"boundingVolume":{{"region":[2.4,0.6,2.5,0.7,0,10]}},"geometricError":10,"content":{{"uri":"https://a/{city}_x/tileset.json"}}}}"#))
                .collect();
            let json = format!(
                r#"{{"root":{{"boundingVolume":{{"region":[2.4,0.6,2.5,0.7,0,10]}},"geometricError":100,"children":[{}]}}}}"#,
                children.join(",")
            );
            super::super::tileset::Tileset::parse(json.as_bytes(), "https://a/c.json").unwrap()
        };
        let lod2 = composite(&["13116", "13118"]);
        let mut lod1 = composite(&["13114", "13116", "13118", "13120"]);
        lod1_fill(&mut lod1, &lod2);
        let mut left: Vec<&str> = lod1.tiles[0]
            .children
            .iter()
            .map(|&child| match &lod1.tiles[child].content {
                super::super::tileset::Content::Tileset(address) => city_code(address).unwrap(),
                _ => "",
            })
            .collect();
        left.sort_unstable();
        assert_eq!(left, ["13114", "13120"]);
        // Okinawa's LoD1 waits for its LoD2; Miyazaki has LoD1 alone; the other
        // sources are not PLATEAU's.
        let plateau = &super::super::SOURCES[3];
        assert_eq!(lod2_of(plateau, ROOTS.len() - 1), Some(43));
        assert_eq!(lod2_of(plateau, ROOTS.len() - 3), None);
        assert_eq!(lod2_of(&super::super::SOURCES[0], 0), None);
    }
}
