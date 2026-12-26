//! Tile sources as data (roadmap 1.2): where a source's tiles come from, what they
//! show, their zoom range and attribution. The built-in sources are read from
//! `sources.json`; a new source is a new entry there, not new code.
use serde::Deserialize;
use std::sync::LazyLock;

/// What a source's tiles are.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum SourceKind {
    /// Photographs: faded smoothly between zoom levels.
    Imagery,
    /// Drawn maps with text: switched with a short fade at the end of a level.
    Map,
    /// Terrarium-encoded heights.
    Elevation,
    /// Drawn over the basemap (night lights).
    Overlay,
    /// Finer heights for a region, laid over the elevation tiles it covers
    /// (`regional.rs`): national LiDAR terrain models.
    RegionalElevation,
    /// Terrarium depths laid under the sea in the elevation tiles while the Seafloor is
    /// shown (`regional::set_seafloor`).
    Bathymetry,
}

/// How a tile's address is built.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Access {
    /// A URL template with `{z}`, `{x}` and `{y}` (XYZ or WMTS REST in Web Mercator).
    Xyz { template: String },
    /// Esri Wayback: the release's own address, from the release list.
    Wayback,
    /// A map service asked for one tile's box in Web Mercator metres: `{xmin}`,
    /// `{ymin}`, `{xmax}` and `{ymax}` are its edges and `{size}` its pixels per side
    /// (WCS `GetCoverage`, ArcGIS `exportImage`). Answers are float GeoTIFFs.
    Bbox { template: String },
    /// Cloud-optimised GeoTIFF sheets on a national grid, each map tile resampled
    /// from the sheets under it (`sheets.rs`): `{sheet}` is a sheet's name.
    Sheets {
        template: String,
        grid: super::sheets::SheetGrid,
    },
    /// No downloads: every tile is one colour, made at once (`Tile::plain`), so the
    /// relief shows in the sun's light and shadows without imagery (Julien,
    /// 2026-12-02).
    Plain { colour: [u8; 3] },
    /// Made from the maps of another world (`worlds.rs`).
    Worlds,
}

/// Whether tiles may be loaded ahead of need.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Prefetch {
    Allowed,
    /// Only what is shown (the OpenStreetMap tile usage policy).
    OnDemand,
}

/// One tile source.
#[derive(Clone, Debug, Deserialize)]
pub struct TileSource {
    /// Stable identifier inside tile keys and the disk cache.
    pub id: u8,
    /// Identifier in settings and commands.
    pub code: String,
    /// Display name, and its translation key when the interface has one.
    pub name: String,
    #[serde(default)]
    pub name_key: Option<String>,
    pub kind: SourceKind,
    /// Offered as a basemap.
    pub basemap: bool,
    pub access: Access,
    #[serde(default)]
    pub min_zoom: u8,
    pub max_zoom: u8,
    /// Pixels per tile side.
    #[serde(default = "default_tile_px")]
    pub tile_px: u16,
    /// Folder of the source's disk cache (inside the tile cache folder).
    pub cache_dir: String,
    pub attribution: String,
    #[serde(default)]
    pub attribution_key: Option<String>,
    pub prefetch: Prefetch,
    /// Its terms allow a region of it to be downloaded and kept (`packs`).
    #[serde(default)]
    pub offline: bool,
    /// Downloads from this source at once.
    #[serde(default = "default_max_parallel")]
    pub max_parallel: u8,
    /// A regional terrain model left off until switched on (Data Sources): an
    /// alternative to the default model there, such as a surface model over a
    /// bare-earth one.
    #[serde(default)]
    pub opt_in: bool,
    /// Tiles kept on disk longer than this are shown and asked for again in the
    /// background, with their `ETag` or date so an unchanged tile costs no download
    /// (roadmap 1.3). None for sources whose tiles never change (dated editions,
    /// Wayback releases, elevation).
    #[serde(default)]
    pub revalidate_days: Option<u32>,
    /// Dated editions (`YYYY-MM-DD`, newest first) that `{date}` in the template
    /// stands for; a tile key's release index picks one. Empty for undated sources.
    #[serde(default)]
    pub editions: Vec<String>,
    /// `{date}` is the day a tile key's release index counts from 2000-01-01 (a GIBS
    /// daily layer, `daily_edition`) instead of one of `editions`.
    #[serde(default)]
    pub daily: bool,
    /// Where a regional source has heights, as boxes of degrees `[west, south, east,
    /// north]`; tiles outside them never ask it. Empty for the others.
    #[serde(default)]
    pub coverage: Vec<[f64; 4]>,
    /// The value a source writes where it has no height, besides NaN and the GeoTIFF's
    /// own `GDAL_NODATA`.
    #[serde(default)]
    pub nodata: Option<f32>,
    /// For a regional source whose heights are over the ellipsoid (ArcticDEM, REMA):
    /// the geoid's height in the same box, as a `bbox` template answered at
    /// `GEOID_SIDE` pixels, taken off its heights so they are over the sea like the
    /// base's.
    #[serde(default)]
    pub geoid: Option<String>,
    /// For a regional source that also has a surface model (DSM: roofs, trees and
    /// bridges as measured): its `bbox` template, used while the surface is shown
    /// (`regional::set_surface`).
    #[serde(default)]
    pub surface: Option<String>,
    /// For a regional source that answers beyond the country it measures with a fill
    /// of its own (IGN outside France): the country outline (`tiles/outlines/`) its
    /// heights are kept inside.
    #[serde(default)]
    pub outline: Option<String>,
}

/// 2000-01-01 in days since 1970: the first day a daily source's release index counts.
const DAILY_EPOCH_DAYS: i64 = 10_957;

/// A daily source's release index for the day holding `unix` (UTC).
pub fn daily_edition(unix: f64) -> u16 {
    let day = (unix / globecraft_core::time::DAY_SECS).floor() as i64 - DAILY_EPOCH_DAYS;
    u16::try_from(day.max(0)).unwrap_or(u16::MAX)
}

/// A `bbox` template filled for tile `z/x/y` at `size` pixels a side.
pub fn fill_box(template: &str, (z, x, y): (u8, u32, u32), size: u16) -> String {
    let [xmin, ymin, xmax, ymax] = mercator_box(z, x, y);
    // A pixel's width, and the box of the pixels' centres: what a WCS 1.1 grid asks for
    // (its samples sit on the box's edges, so the tile's own box gives one too many).
    let res = (xmax - xmin) / f64::from(size);
    let half = res / 2.0;
    template
        .replace("{xmin}", &format!("{xmin:.3}"))
        .replace("{ymin}", &format!("{ymin:.3}"))
        .replace("{xmax}", &format!("{xmax:.3}"))
        .replace("{ymax}", &format!("{ymax:.3}"))
        .replace("{cxmin}", &format!("{:.3}", xmin + half))
        .replace("{cymin}", &format!("{:.3}", ymin + half))
        .replace("{cxmax}", &format!("{:.3}", xmax - half))
        .replace("{cymax}", &format!("{:.3}", ymax - half))
        .replace("{res}", &format!("{res:.9}"))
        .replace("{size}", &size.to_string())
}

/// Half the Web Mercator world's width, in metres (EPSG:3857).
const MERCATOR_HALF_WIDTH_M: f64 = 20_037_508.342_789_244;

/// Tile `z/x/y`'s edges in Web Mercator metres: `[xmin, ymin, xmax, ymax]`.
pub fn mercator_box(z: u8, x: u32, y: u32) -> [f64; 4] {
    let side = 2.0 * MERCATOR_HALF_WIDTH_M / f64::from(1u32 << z);
    let xmin = -MERCATOR_HALF_WIDTH_M + f64::from(x) * side;
    let ymax = MERCATOR_HALF_WIDTH_M - f64::from(y) * side;
    [xmin, ymax - side, xmin + side, ymax]
}

/// Tile `z/x/y`'s edges in degrees: `[west, south, east, north]`.
pub fn tile_degrees(z: u8, x: u32, y: u32) -> [f64; 4] {
    let n = f64::from(1u32 << z);
    let lon = |x: f64| x / n * 360.0 - 180.0;
    let lat = |y: f64| {
        (std::f64::consts::PI * (1.0 - 2.0 * y / n))
            .sinh()
            .atan()
            .to_degrees()
    };
    [
        lon(f64::from(x)),
        lat(f64::from(y) + 1.0),
        lon(f64::from(x) + 1.0),
        lat(f64::from(y)),
    ]
}

fn default_max_parallel() -> u8 {
    4
}

fn default_tile_px() -> u16 {
    256
}

#[derive(Deserialize)]
struct SourceFile {
    sources: Vec<TileSource>,
}

/// Tile keys hold source ids in five bits.
pub(super) const MAX_SOURCES: usize = 32;

/// The built-in sources by id, and the order they are listed in (the file's).
pub(super) struct Registry {
    pub(super) by_id: Vec<Option<TileSource>>,
    pub(super) order: Vec<u8>,
}

pub(super) static REGISTRY: LazyLock<Registry> = LazyLock::new(|| {
    let file: SourceFile = serde_json::from_str(include_str!("sources.json"))
        .expect("the bundled tile sources are valid");
    let mut by_id: Vec<Option<TileSource>> = vec![None; MAX_SOURCES];
    let mut order = Vec::new();
    for source in file.sources {
        let slot = &mut by_id[usize::from(source.id)];
        assert!(slot.is_none(), "tile source id {} is used twice", source.id);
        order.push(source.id);
        *slot = Some(source);
    }
    Registry { by_id, order }
});

/// Downloads are limited per host as well as per source (roadmap 1.3): sources on one
/// host share the largest of their limits, and a throttling answer pauses all of them.
pub(super) struct HostSlots {
    /// By source id: the smallest id among the sources on its host.
    pub(super) group: [u8; MAX_SOURCES],
    /// By source id: the downloads its host takes at once.
    pub(super) limit: [usize; MAX_SOURCES],
    /// By source id: another source shares its host.
    pub(super) shared: [bool; MAX_SOURCES],
}

pub(super) static HOST_SLOTS: LazyLock<HostSlots> = LazyLock::new(|| {
    let mut slots = HostSlots {
        group: std::array::from_fn(|id| id as u8),
        limit: [1; MAX_SOURCES],
        shared: [false; MAX_SOURCES],
    };
    let sources: Vec<&TileSource> = REGISTRY.by_id.iter().flatten().collect();
    for source in &sources {
        let id = usize::from(source.id);
        let peers: Vec<&&TileSource> = sources
            .iter()
            .filter(|other| other.host().is_some() && other.host() == source.host())
            .collect();
        slots.group[id] = peers.iter().map(|peer| peer.id).min().unwrap_or(source.id);
        slots.limit[id] = peers
            .iter()
            .map(|peer| usize::from(peer.max_parallel))
            .max()
            .unwrap_or(usize::from(source.max_parallel));
        slots.shared[id] = peers.len() > 1;
    }
    slots
});

impl TileSource {
    /// The host its tiles come from (with a port when the template names one).
    pub fn host(&self) -> Option<&str> {
        match &self.access {
            Access::Xyz { template }
            | Access::Bbox { template }
            | Access::Sheets { template, .. } => crate::network::host_of_url(template),
            Access::Wayback => Some(crate::network::WAYBACK_TILE_HOST),
            Access::Worlds => Some("trek.nasa.gov"),
            Access::Plain { .. } => None,
        }
    }

    /// The address of tile `z/x/y`, for template sources.
    /// The edition shown on `date` (`YYYY-MM-DD`): the newest on or before it, the
    /// oldest for days before all of them; 0 for undated sources.
    pub fn edition_for(&self, date: &str) -> u16 {
        let index = self
            .editions
            .iter()
            .position(|edition| edition.as_str() <= date)
            .unwrap_or(self.editions.len().saturating_sub(1));
        u16::try_from(index).unwrap_or(0)
    }

    /// The year of an edition, for credits (`None` for undated sources).
    pub fn edition_year(&self, edition: u16) -> Option<&str> {
        self.editions
            .get(usize::from(edition))
            .map(|date| &date[..4])
    }

    pub fn tile_url(&self, z: u8, x: u32, y: u32, edition: u16) -> Option<String> {
        match &self.access {
            Access::Xyz { template } => {
                let mut url = template
                    .replace("{z}", &z.to_string())
                    .replace("{x}", &x.to_string())
                    .replace("{y}", &y.to_string());
                if self.daily {
                    let unix = (DAILY_EPOCH_DAYS + i64::from(edition)) as f64
                        * globecraft_core::time::DAY_SECS;
                    let date = globecraft_core::time::date_utc(unix);
                    url = url
                        .replace("{true_colour}", crate::user_data::true_colour_layer(&date))
                        .replace("{date}", &date);
                } else if let Some(date) = self.editions.get(usize::from(edition)) {
                    url = url.replace("{date}", date);
                }
                Some(url)
            }
            Access::Bbox { template } => Some(fill_box(template, (z, x, y), self.tile_px)),
            // Several sheets per tile: no one address.
            Access::Wayback | Access::Sheets { .. } | Access::Worlds | Access::Plain { .. } => None,
        }
    }

    /// Whether this source has heights somewhere in tile `z/x/y`.
    pub fn covers(&self, z: u8, x: u32, y: u32) -> bool {
        let [west, south, east, north] = tile_degrees(z, x, y);
        self.coverage
            .iter()
            .any(|&[w, s, e, n]| west < e && east > w && south < n && north > s)
            && self
                .outline
                .as_ref()
                .is_none_or(|name| super::outline::reaches(name, (z, x, y)))
    }

    /// A plain source's colour: its tiles are made, not downloaded.
    pub fn plain_colour(&self) -> Option<[u8; 3]> {
        match self.access {
            Access::Plain { colour } => Some(colour),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A daily source's release index is its day: Earth Yesterday's day in the
    /// polar caps' projection.
    #[test]
    fn a_box_template_gets_the_pixels_centres_and_width() {
        let filled = fill_box("{cxmin} {cymax} {res} {xmin}", (0, 0, 0), 512);
        let res = 2.0 * MERCATOR_HALF_WIDTH_M / 512.0;
        let expected = format!(
            "{:.3} {:.3} {res:.9} {:.3}",
            -MERCATOR_HALF_WIDTH_M + res / 2.0,
            MERCATOR_HALF_WIDTH_M - res / 2.0,
            -MERCATOR_HALF_WIDTH_M
        );
        assert_eq!(filled, expected);
    }

    #[test]
    fn a_daily_source_takes_its_day_from_the_release_index() {
        assert_eq!(
            globecraft_core::time::days_from_civil(2000, 1, 1),
            DAILY_EPOCH_DAYS
        );
        let day = globecraft_core::time::days_from_civil(2026, 11, 12) as f64
            * globecraft_core::time::DAY_SECS;
        let edition = daily_edition(day + 3_600.0);
        let north = super::super::Provider::PolarNorthDay.source();
        assert!(north.daily);
        assert_eq!(
            north.tile_url(3, 7, 6, edition).unwrap(),
            "https://gibs.earthdata.nasa.gov/wmts/epsg3413/best/MODIS_Terra_CorrectedReflectance_TrueColor/default/2026-11-12/250m/3/6/7.jpeg"
        );
        // Terra stopped observing on 1 December 2026: VIIRS on NOAA-20 from then on.
        let december = globecraft_core::time::days_from_civil(2026, 12, 10) as f64
            * globecraft_core::time::DAY_SECS;
        assert_eq!(
            north.tile_url(3, 7, 6, daily_edition(december)).unwrap(),
            "https://gibs.earthdata.nasa.gov/wmts/epsg3413/best/VIIRS_NOAA20_CorrectedReflectance_TrueColor/default/2026-12-10/250m/3/6/7.jpeg"
        );
    }

    #[test]
    fn bundled_sources_are_complete_and_their_ids_unique() {
        let sources: Vec<&TileSource> = REGISTRY
            .order
            .iter()
            .map(|id| REGISTRY.by_id[usize::from(*id)].as_ref().unwrap())
            .collect();
        assert!(sources.len() >= 6);
        let mut codes: Vec<&str> = sources.iter().map(|s| s.code.as_str()).collect();
        codes.sort_unstable();
        codes.dedup();
        assert_eq!(codes.len(), sources.len());
        for source in sources {
            assert!(
                source.max_zoom >= source.min_zoom && source.max_zoom <= 20 /* what a tile key holds */
            );
            assert!(source.tile_px.is_power_of_two());
            assert!(source.max_parallel >= 1);
            if let Access::Xyz { template } = &source.access {
                assert!(template.starts_with("https://"), "{}", source.code);
                for part in ["{z}", "{x}", "{y}"] {
                    assert!(template.contains(part), "{}: {part}", source.code);
                }
            }
            if let Access::Bbox { template } = &source.access {
                assert!(template.starts_with("https://"), "{}", source.code);
                // The tile's box and its size in pixels, or its pixels' centres and a
                // pixel's width (WCS 1.1).
                let parts: &[&str] = if template.contains("{cxmin}") {
                    &["{cxmin}", "{cymin}", "{cxmax}", "{cymax}", "{res}"]
                } else {
                    &["{xmin}", "{ymin}", "{xmax}", "{ymax}", "{size}"]
                };
                for part in parts {
                    assert!(template.contains(part), "{}: {part}", source.code);
                }
            }
            assert_eq!(
                source.kind == SourceKind::RegionalElevation,
                !source.coverage.is_empty(),
                "{}: only regional sources have a coverage",
                source.code
            );
            if source.kind == SourceKind::RegionalElevation {
                assert!(matches!(
                    source.access,
                    Access::Bbox { .. } | Access::Sheets { .. }
                ));
                assert_eq!(source.tile_px, 512, "{}: the base tiles' size", source.code);
            }
        }
    }

    #[test]
    fn sources_on_one_host_share_its_downloads() {
        let sources: Vec<&TileSource> = REGISTRY.by_id.iter().flatten().collect();
        for a in &sources {
            for b in &sources {
                let (ia, ib) = (usize::from(a.id), usize::from(b.id));
                assert_eq!(
                    HOST_SLOTS.group[ia] == HOST_SLOTS.group[ib],
                    a.host() == b.host(),
                    "{} and {}",
                    a.code,
                    b.code
                );
            }
            let id = usize::from(a.id);
            assert!(HOST_SLOTS.limit[id] >= usize::from(a.max_parallel));
        }
        // NASA GIBS serves the night lights and both polar caps.
        let gibs: Vec<_> = sources
            .iter()
            .filter(|source| source.host() == Some("gibs.earthdata.nasa.gov"))
            .collect();
        assert!(gibs.len() >= 3);
        assert!(
            gibs.iter()
                .all(|source| HOST_SLOTS.shared[usize::from(source.id)])
        );
        let satellite = usize::from(crate::tiles::Provider::Satellite.id() as u8);
        assert!(!HOST_SLOTS.shared[satellite]);
    }

    #[test]
    fn templates_fill_the_tile_address() {
        let source = TileSource {
            id: 9,
            code: "test".into(),
            name: "Test".into(),
            name_key: None,
            kind: SourceKind::Overlay,
            basemap: false,
            access: Access::Xyz {
                template: "https://example.org/{z}/{y}/{x}.png".into(),
            },
            min_zoom: 0,
            max_zoom: 8,
            tile_px: 256,
            cache_dir: "test".into(),
            attribution: String::new(),
            attribution_key: None,
            prefetch: Prefetch::Allowed,
            offline: false,
            max_parallel: 4,
            opt_in: false,
            revalidate_days: None,
            editions: Vec::new(),
            daily: false,
            coverage: Vec::new(),
            nodata: None,
            geoid: None,
            surface: None,
            outline: None,
        };
        assert_eq!(
            source.tile_url(3, 5, 2, 0).as_deref(),
            Some("https://example.org/3/2/5.png")
        );
        let boxed = TileSource {
            access: Access::Bbox {
                template: "https://example.org/wcs?BBOX={xmin},{ymin},{xmax},{ymax}&W={size}"
                    .into(),
            },
            tile_px: 512,
            coverage: vec![[3.2, 50.7, 7.3, 53.7]],
            ..source
        };
        // Zoom 1, tile 1/0: the north-east quarter of the world.
        assert_eq!(
            boxed.tile_url(1, 1, 0, 0).as_deref(),
            Some("https://example.org/wcs?BBOX=0.000,0.000,20037508.343,20037508.343&W=512")
        );
        // Amsterdam's zoom-14 tile is in the box, Paris's is not.
        assert!(boxed.covers(14, 8414, 5384));
        assert!(!boxed.covers(14, 8299, 5636));
        let [west, south, east, north] = tile_degrees(14, 8414, 5384);
        assert!(west < 4.9 && east > 4.87 && south < 52.38 && north > 52.36);
    }

    #[test]
    fn dated_sources_pick_the_edition_for_the_day() {
        let lights = super::super::Provider::NightLights.source();
        assert_eq!(lights.editions, ["2016-01-01", "2012-01-01"]);
        assert_eq!(lights.edition_for("2026-11-04"), 0);
        assert_eq!(lights.edition_for("2016-01-01"), 0);
        assert_eq!(lights.edition_for("2015-12-31"), 1);
        assert_eq!(lights.edition_for("1990-06-01"), 1);
        assert_eq!(lights.edition_year(1), Some("2012"));
        let url = lights.tile_url(2, 1, 2, 1).unwrap();
        assert!(
            url.contains("/2012-01-01/GoogleMapsCompatible_Level8/2/2/1.png"),
            "{url}"
        );
        assert!(!lights.tile_url(2, 1, 2, 0).unwrap().contains("{date}"));
    }
}
