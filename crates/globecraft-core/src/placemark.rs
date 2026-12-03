#[derive(Clone, Debug, PartialEq)]
pub struct Placemark {
    pub name: String,
    pub desc: String,
    pub lat: f64,
    pub lon: f64,
    /// When the place is (KML `TimeStamp` or `TimeSpan`): it shows on the timeline
    /// then only.
    pub time: Option<crate::time::PlaceTime>,
}

/// A path or a polygon kept as a place (E4, KML `LineString` and `Polygon`): its points
/// as (lat, lon) and how it is drawn.
#[derive(Clone, Debug, PartialEq)]
pub struct PlacePath {
    pub name: String,
    pub desc: String,
    pub points: Vec<(f64, f64)>,
    /// A polygon: its last point joins its first, and it is filled.
    pub closed: bool,
    pub style: PathStyle,
}

/// How a path place is drawn: its line's colour and width, and a polygon's fill.
/// Colours are sRGB with straight (not premultiplied) alpha, as KML keeps them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PathStyle {
    pub line: [u8; 4],
    pub width_points: f32,
    pub fill: [u8; 4],
}

/// A new path's line: the placemarks' yellow, solid.
const DEFAULT_LINE_RGBA: [u8; 4] = [255, 200, 0, 255];
const DEFAULT_LINE_WIDTH_POINTS: f32 = 3.0;
/// A new polygon's fill: the same yellow, a quarter opaque.
const DEFAULT_FILL_RGBA: [u8; 4] = [255, 200, 0, 64];

impl Default for PathStyle {
    fn default() -> Self {
        Self {
            line: DEFAULT_LINE_RGBA,
            width_points: DEFAULT_LINE_WIDTH_POINTS,
            fill: DEFAULT_FILL_RGBA,
        }
    }
}

impl PlacePath {
    /// Whether it is drawn and measured as a polygon: closed, with three points or more.
    pub fn is_polygon(&self) -> bool {
        self.closed && self.points.len() >= 3
    }
    /// Its legs, the closing one of a polygon included.
    pub fn legs(&self) -> Vec<[(f64, f64); 2]> {
        let mut legs: Vec<[(f64, f64); 2]> = self.points.array_windows::<2>().copied().collect();
        if self.is_polygon() {
            legs.push([self.points[self.points.len() - 1], self.points[0]]);
        }
        legs
    }
    /// Its length along the model's surface, km (a polygon's perimeter).
    pub fn length_km(&self, model: crate::earth_model::EarthModel) -> f64 {
        self.legs()
            .iter()
            .map(|leg| model.distance_km(leg[0], leg[1]))
            .sum()
    }
    /// A polygon's area on the model's surface, km²; `None` for a path.
    pub fn area_km2(&self, model: crate::earth_model::EarthModel) -> Option<f64> {
        self.is_polygon()
            .then(|| crate::ruler::polygon_area_km2(&self.points, model))
    }
    /// The middle of its bounding box (longitudes unwrapped around the first point,
    /// so a path across the date line is not centred on the far side) and the box's
    /// larger side, km.
    pub fn extent(&self) -> Option<((f64, f64), f64)> {
        let &(_, first_lon) = self.points.first()?;
        let unwrapped = |lon: f64| first_lon + (lon - first_lon + 180.0).rem_euclid(360.0) - 180.0;
        let (mut south, mut north, mut west, mut east) = (90.0_f64, -90.0_f64, f64::MAX, f64::MIN);
        for &(lat, lon) in &self.points {
            let lon = unwrapped(lon);
            south = south.min(lat);
            north = north.max(lat);
            west = west.min(lon);
            east = east.max(lon);
        }
        let middle = ((south + north) / 2.0, (west + east) / 2.0);
        let km_per_degree = crate::KM_PER_DEGREE;
        let across = (east - west) * km_per_degree * middle.0.to_radians().cos();
        let along = (north - south) * km_per_degree;
        let lon = (middle.1 + 180.0).rem_euclid(360.0) - 180.0;
        Some(((middle.0, lon), across.max(along)))
    }
}

mod overlay;
mod tree;

/// A KML `NetworkLink` (E6): where its places are loaded from and how often again.
#[derive(Clone, Debug, PartialEq)]
pub struct NetworkLink {
    /// A web address, a file's path, or a KML or KMZ inside a KMZ (`archive.kmz#entry`).
    pub href: String,
    /// Seconds between loads (`refreshMode` `onInterval`); `None` loads it once.
    pub refresh_secs: Option<f64>,
    /// Loaded again for the view once it rests (`viewRefreshMode` `onStop`).
    pub view: Option<ViewRefresh>,
}

/// A network link loaded for the view (`viewRefreshMode` `onStop`): again once the
/// view has rested `delay_secs`, its box written into `format` and added to the
/// address.
#[derive(Clone, Debug, PartialEq)]
pub struct ViewRefresh {
    pub delay_secs: f64,
    /// `viewFormat`: the query with `[bboxWest]`, `[bboxSouth]`, `[bboxEast]`,
    /// `[bboxNorth]`, `[lookatLon]` and `[lookatLat]` to fill in.
    pub format: String,
}

impl ViewRefresh {
    /// Google Earth's `viewFormat` when a link gives none.
    pub const DEFAULT_FORMAT: &str = "BBOX=[bboxWest],[bboxSouth],[bboxEast],[bboxNorth]";

    /// `href` asked for the view of the box (west, south, east, north) around the
    /// ground seen and the point looked at (latitude, longitude), all in degrees.
    pub fn href_for(&self, href: &str, view_box: [f64; 4], look_at: (f64, f64)) -> String {
        let [west, south, east, north] = view_box;
        let mut query = self.format.clone();
        for (name, value) in [
            ("[bboxWest]", west),
            ("[bboxSouth]", south),
            ("[bboxEast]", east),
            ("[bboxNorth]", north),
            ("[lookatLat]", look_at.0),
            ("[lookatLon]", look_at.1),
        ] {
            query = query.replace(name, &format!("{value:.6}"));
        }
        if query.is_empty() {
            return href.to_owned();
        }
        let join = if href.contains('?') { '&' } else { '?' };
        format!("{href}{join}{query}")
    }
}
pub use overlay::{GroundOverlay, KMZ_ENTRY_MARK};
pub use tree::{PlaceItem, PlaceNode, Places};

#[cfg(test)]
mod tests {
    #[test]
    fn a_view_link_is_asked_for_its_box() {
        let view = super::ViewRefresh {
            delay_secs: 4.0,
            format: super::ViewRefresh::DEFAULT_FORMAT.into(),
        };
        assert_eq!(
            view.href_for("https://x.org/q", [7.0, 46.0, 9.5, 47.25], (46.5, 8.0)),
            "https://x.org/q?BBOX=7.000000,46.000000,9.500000,47.250000"
        );
        let view = super::ViewRefresh {
            delay_secs: 4.0,
            format: "c=[lookatLon],[lookatLat]".into(),
        };
        assert_eq!(
            view.href_for("https://x.org/q?k=1", [0.0; 4], (1.0, 2.0)),
            "https://x.org/q?k=1&c=2.000000,1.000000"
        );
    }

    use super::*;
    use crate::earth_model::EarthModel;

    fn square(closed: bool) -> PlacePath {
        PlacePath {
            name: "Square".into(),
            desc: String::new(),
            points: vec![(0.0, 0.0), (0.0, 1.0), (1.0, 1.0), (1.0, 0.0)],
            closed,
            style: PathStyle::default(),
        }
    }

    #[test]
    fn a_polygon_measures_its_closing_leg_and_its_area_a_path_neither() {
        let (path, polygon) = (square(false), square(true));
        assert_eq!(path.legs().len(), 3);
        assert_eq!(polygon.legs().len(), 4);
        let closing = EarthModel::PerfectSphere.distance_km((1.0, 0.0), (0.0, 0.0));
        let difference = polygon.length_km(EarthModel::PerfectSphere)
            - path.length_km(EarthModel::PerfectSphere);
        assert!((difference - closing).abs() < 1e-9);
        assert!(path.area_km2(EarthModel::Wgs84).is_none());
        // The ruler's one-degree square at the equator: 12,308 km² on WGS 84.
        let area = polygon.area_km2(EarthModel::Wgs84).unwrap();
        assert!((area - 12_308.8).abs() < 1.0, "{area}");
    }

    #[test]
    fn the_extent_of_a_path_across_the_date_line_is_centred_on_it() {
        let mut path = square(false);
        path.points = vec![(10.0, 179.0), (10.0, -179.0)];
        let ((lat, lon), km) = path.extent().unwrap();
        assert!((lat - 10.0).abs() < 1e-9);
        assert!(lon.abs() > 179.9, "{lon}");
        assert!((km - 2.0 * crate::KM_PER_DEGREE * 10.0_f64.to_radians().cos()).abs() < 1e-6);
    }
}
