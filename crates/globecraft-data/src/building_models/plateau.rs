//! PLATEAU (Japan's MLIT): one composite tileset per prefecture, LoD2 without textures
//! where it has one (Miyazaki only LoD1), from the data catalogue
//! (`api.plateauview.mlit.go.jp/datacatalog/plateau-datasets`, checked 2026-12-09).
//! Their `latest` addresses stay as the cities' data is renewed each year.
use super::{ModelSource, tileset::Eye};

/// The prefectures' roots, and below the same order their boxes.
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
    "https://api.plateauview.mlit.go.jp/datacatalog/3dtiles/45-bldg-lod1-latest/tileset.json",
    "https://api.plateauview.mlit.go.jp/datacatalog/3dtiles/46-bldg-lod2-notexture-latest/tileset.json",
    "https://api.plateauview.mlit.go.jp/datacatalog/3dtiles/47-bldg-lod2-notexture-latest/tileset.json",
];

/// Each root's buildings' box (west, south, east, north in degrees), from its root tile.
const BOXES: [[f64; 4]; ROOTS.len()] = [
    [141.15, 43.0, 141.46, 43.19],  // 01
    [140.07, 40.43, 140.34, 40.8],  // 02
    [141.0, 39.44, 142.07, 39.93],  // 03
    [140.56, 38.23, 141.07, 38.45], // 04
    [140.33, 40.05, 140.74, 40.49], // 05
    [140.04, 36.86, 141.04, 37.98], // 07
    [139.76, 35.95, 140.61, 36.28], // 08
    [139.74, 36.47, 140.01, 36.73], // 09
    [139.0, 36.21, 139.63, 36.6],   // 10
    [138.71, 35.75, 139.9, 36.28],  // 11
    [139.87, 35.31, 140.55, 35.94], // 12
    [139.14, 35.5, 139.92, 35.85],  // 13
    [139.07, 35.17, 139.84, 35.67], // 14
    [138.07, 36.94, 139.68, 38.05], // 15
    [136.83, 36.66, 137.1, 36.83],  // 16
    [136.24, 36.14, 136.5, 36.38],  // 17
    [138.52, 35.5, 138.66, 35.88],  // 19
    [137.55, 35.57, 138.52, 37.03], // 20
    [136.38, 35.22, 137.09, 35.55], // 21
    [137.94, 34.64, 138.92, 35.65], // 22
    [136.71, 34.65, 137.58, 35.34], // 23
    [136.41, 34.38, 136.82, 35.07], // 24
    [136.0, 35.07, 136.36, 35.7],   // 25
    [135.03, 34.87, 135.88, 35.61], // 26
    [135.34, 34.5, 135.68, 34.98],  // 27
    [134.42, 34.59, 135.17, 35.42], // 28
    [135.65, 34.52, 135.73, 34.62], // 29
    [135.46, 33.5, 135.67, 33.64],  // 30
    [133.2, 35.27, 134.44, 35.57],  // 31
    [131.68, 34.45, 133.39, 37.25], // 32
    [133.6, 34.42, 134.38, 35.31],  // 33
    [132.4, 34.3, 133.47, 35.0],    // 34
    [131.63, 33.97, 132.03, 34.36], // 35
    [134.39, 33.68, 134.68, 34.13], // 36
    [133.92, 34.11, 134.18, 34.43], // 37
    [132.26, 33.02, 133.02, 34.07], // 38
    [133.16, 33.46, 133.63, 33.83], // 39
    [130.35, 33.0, 130.93, 34.01],  // 40
    [129.9, 33.11, 130.54, 33.43],  // 41
    [129.06, 33.05, 129.96, 33.47], // 42
    [130.41, 32.56, 130.89, 33.01], // 43
    [130.82, 32.95, 131.91, 33.46], // 44
    [131.43, 32.49, 131.89, 32.84], // 45
    [129.41, 30.83, 130.45, 31.49], // 46
    [127.63, 26.18, 127.74, 26.25], // 47
];

/// Whether root `root` of `spec` is within the eye's range: PLATEAU's prefectures by
/// their boxes; the other sources have one root, always.
pub(super) fn in_range(spec: &ModelSource, root: usize, eye: &Eye) -> bool {
    if spec.roots.len() != ROOTS.len() {
        return true;
    }
    let margin = eye.range_m / globecraft_core::METERS_PER_DEGREE;
    BOXES.get(root).is_none_or(|&[west, south, east, north]| {
        eye.lat >= south - margin
            && eye.lat <= north + margin
            && eye.lon >= west - margin
            && eye.lon <= east + margin
    })
}
