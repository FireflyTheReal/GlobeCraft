//! The grid a file's coordinates are in, from its description as WKT 1 (a Shapefile's
//! `.prj`, written by ESRI's or other programs), and from it to latitude and longitude.
//! `proj4rs` does the sums; it takes PROJ's own notation, which is written here.
use proj4rs::Proj;
use std::fmt::Write as _;

/// Nesting deeper than this is no description of a grid.
const MAX_DEPTH: usize = 16;

/// `NAME["text", 1.0, CHILD[…]]`.
#[derive(Debug, Default)]
struct Node {
    name: String,
    texts: Vec<String>,
    numbers: Vec<f64>,
    children: Vec<Node>,
}

impl Node {
    fn child(&self, names: &[&str]) -> Option<&Self> {
        self.children
            .iter()
            .find(|child| names.contains(&child.name.as_str()))
    }

    fn title(&self) -> String {
        self.texts
            .first()
            .map(|text| plain(text))
            .unwrap_or_default()
    }

    /// Reads one node, `text` beginning with its name; what follows it too.
    fn read(text: &str, depth: usize) -> Option<(Self, &str)> {
        if depth > MAX_DEPTH {
            return None;
        }
        let open = text.find(['[', '('])?;
        let mut node = Self {
            name: text[..open].trim().to_ascii_uppercase(),
            ..Self::default()
        };
        if !node
            .name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_')
        {
            return None;
        }
        let mut rest = &text[open + 1..];
        loop {
            rest = rest.trim_start_matches(|c: char| c == ',' || c.is_whitespace());
            if let Some(after) = rest.strip_prefix([']', ')']) {
                return Some((node, after));
            }
            if let Some(quoted) = rest.strip_prefix('"') {
                let end = quoted.find('"')?;
                node.texts.push(quoted[..end].to_owned());
                rest = &quoted[end + 1..];
                continue;
            }
            let end = rest.find([',', ']', ')', '[', '('])?;
            if rest[end..].starts_with(['[', '(']) {
                let (child, after) = Self::read(rest, depth + 1)?;
                node.children.push(child);
                rest = after;
            } else {
                // A bare word (an axis' direction) says nothing needed here.
                node.numbers.extend(rest[..end].trim().parse::<f64>().ok());
                rest = &rest[end..];
            }
        }
    }
}

/// A name as compared: lower case, words joined by one `_`.
fn plain(name: &str) -> String {
    name.to_ascii_lowercase()
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>()
        .join("_")
}

/// From older national datums to WGS 84 (PROJ's `towgs84`: metres, arc seconds, parts per
/// million), as the EPSG register gives them for the whole country: good to a few
/// metres, where leaving them out is 100 m off and more. By a part of the datum's name.
const SHIFTS: [(&str, &str); 16] = [
    (
        "deutsches_hauptdreiecksnetz",
        "598.1,73.7,418.2,0.202,0.045,-2.455,6.7",
    ),
    (
        "osgb_1936",
        "446.448,-125.157,542.06,0.1502,0.247,0.8421,-20.4894",
    ),
    (
        "amersfoort",
        "565.417,50.3319,465.552,-0.398957,0.343988,-1.8774,4.0725",
    ),
    // The same two as GDAL calls them.
    (
        "great_britain_1936",
        "446.448,-125.157,542.06,0.1502,0.247,0.8421,-20.4894",
    ),
    (
        "unified_trigonometrical_cadastral_network",
        "570.8,85.7,462.8,4.998,1.587,5.261,3.56",
    ),
    ("european_1950", "-87,-98,-121"),
    ("european_datum_1950", "-87,-98,-121"),
    ("ch1903", "674.374,15.056,405.346"),
    ("mgi", "577.326,90.129,463.919,5.137,1.474,5.297,2.4232"),
    (
        "militar_geographische",
        "577.326,90.129,463.919,5.137,1.474,5.297,2.4232",
    ),
    ("s_jtsk", "570.8,85.7,462.8,4.998,1.587,5.261,3.56"),
    ("nouvelle_triangulation_francaise", "-168,-60,320"),
    ("ntf", "-168,-60,320"),
    (
        "belge_1972",
        "-106.8686,52.2978,-103.7239,0.3366,-0.457,1.8422,-1.2747",
    ),
    ("tokyo", "-146.414,507.337,680.507"),
    ("north_american_1927", "-8,160,176"),
];

/// PROJ's name for a projection; `None` for one that is not read.
fn projection(name: &str, azimuth: Option<f64>) -> Option<&'static str> {
    Some(match name {
        "transverse_mercator" | "gauss_kruger" | "transverse_mercator_complex" => "tmerc",
        "mercator" | "mercator_1sp" | "mercator_2sp" => "merc",
        "lambert_conformal_conic"
        | "lambert_conformal_conic_1sp"
        | "lambert_conformal_conic_2sp" => "lcc",
        "albers" | "albers_conic_equal_area" => "aea",
        "lambert_azimuthal_equal_area" => "laea",
        "polar_stereographic"
        | "stereographic"
        | "stereographic_north_pole"
        | "stereographic_south_pole" => "stere",
        "double_stereographic" | "oblique_stereographic" => "sterea",
        "krovak" => "krovak",
        "swiss_oblique_cylindrical" => "somerc",
        // Switzerland's grid is written as an oblique Mercator along the parallel.
        "hotine_oblique_mercator_azimuth_center"
        | "hotine_oblique_mercator"
        | "oblique_mercator"
            if azimuth == Some(90.0) =>
        {
            "somerc"
        }
        "equidistant_cylindrical" | "equirectangular" | "plate_carree" => "eqc",
        "cylindrical_equal_area" => "cea",
        "azimuthal_equidistant" => "aeqd",
        "equidistant_conic" => "eqdc",
        "cassini" | "cassini_soldner" => "cass",
        "sinusoidal" => "sinu",
        "mollweide" => "moll",
        "robinson" => "robin",
        _ => return None,
    })
}

/// PROJ's notation of a parameter; angles stay in degrees.
fn parameter(name: &str) -> Option<&'static str> {
    Some(match name {
        "central_meridian" | "longitude_of_center" | "longitude_of_origin" => "lon_0",
        "latitude_of_origin" | "latitude_of_center" | "central_parallel" => "lat_0",
        "standard_parallel_1" => "lat_1",
        "standard_parallel_2" => "lat_2",
        "scale_factor" => "k_0",
        "false_easting" => "x_0",
        "false_northing" => "y_0",
        _ => return None,
    })
}

/// The datum of a `GEOGCS` in PROJ's notation.
fn datum(geographic: &Node) -> Result<String, crate::Error> {
    let datum = geographic
        .child(&["DATUM"])
        .ok_or_else(|| crate::Error::msg("the grid's description names no datum"))?;
    let spheroid = datum
        .child(&["SPHEROID", "ELLIPSOID"])
        .filter(|spheroid| spheroid.numbers.len() >= 2)
        .ok_or_else(|| crate::Error::msg("the grid's description names no ellipsoid"))?;
    let (a, flattening) = (spheroid.numbers[0], spheroid.numbers[1]);
    let mut out = if flattening == 0.0 {
        format!(" +a={a} +b={a}")
    } else {
        format!(" +a={a} +rf={flattening}")
    };
    let told = datum
        .child(&["TOWGS84"])
        .filter(|shift| matches!(shift.numbers.len(), 3 | 7))
        .map(|shift| {
            let numbers: Vec<String> = shift.numbers.iter().map(f64::to_string).collect();
            numbers.join(",")
        });
    let title = datum.title();
    let known = (SHIFTS.iter())
        .find(|(name, _)| title.contains(name))
        .map(|(_, shift)| (*shift).to_owned());
    // Every other datum in use today lies within a metre or two of WGS 84.
    let shift = told.or(known).unwrap_or_else(|| "0,0,0".into());
    let _ = write!(out, " +towgs84={shift}");
    if let Some(meridian) = geographic
        .child(&["PRIMEM"])
        .and_then(|meridian| meridian.numbers.first())
        .filter(|meridian| **meridian != 0.0)
    {
        let _ = write!(out, " +pm={meridian}");
    }
    Ok(out)
}

/// How many degrees the angles of a `GEOGCS` are in: one, or 0.9 for France's grads.
fn degrees_per_unit(geographic: &Node) -> f64 {
    let radians = geographic
        .child(&["UNIT", "ANGLEUNIT"])
        .and_then(|unit| unit.numbers.first());
    radians
        .map(|radians| radians.to_degrees())
        // One to all digits given: a degree.
        .filter(|degrees| (degrees - 1.0).abs() > 1e-6)
        .unwrap_or(1.0)
}

/// Whether the grid is the web's Mercator, in the ways programs write it: a projection of
/// its own, or a plain Mercator with a note.
fn is_the_webs(node: &Node, projection: &str) -> bool {
    let titled = |words: &str| node.title().contains(words);
    matches!(
        projection,
        "mercator_auxiliary_sphere" | "popular_visualisation_pseudo_mercator"
    ) || (projection.starts_with("mercator")
        && (titled("pseudo_mercator") || titled("web_mercator")))
}

/// The grid of the description `wkt` in PROJ's notation, and how many degrees the unit of
/// coordinates that are angles is.
fn proj_string(wkt: &str) -> Result<(String, f64), crate::Error> {
    let unread = || crate::Error::msg("the grid's description (.prj) could not be read");
    let (mut node, _) =
        Node::read(wkt.trim_start_matches('\u{feff}').trim(), 0).ok_or_else(unread)?;
    // With heights: the horizontal part is what counts.
    if node.name == "COMPD_CS" {
        let part = node
            .children
            .iter()
            .position(|child| matches!(child.name.as_str(), "PROJCS" | "GEOGCS"));
        node = node.children.swap_remove(part.ok_or_else(unread)?);
    }
    if node.name == "GEOGCS" {
        let proj = format!("+proj=longlat{}", datum(&node)?);
        return Ok((proj, degrees_per_unit(&node)));
    }
    if node.name != "PROJCS" {
        return Err(unread());
    }
    let geographic = node.child(&["GEOGCS"]).ok_or_else(unread)?;
    let name = (node.child(&["PROJECTION"]))
        .map(Node::title)
        .ok_or_else(unread)?;
    let parameters: Vec<(String, f64)> = (node.children.iter())
        .filter(|child| child.name == "PARAMETER")
        .filter_map(|child| Some((child.title(), *child.numbers.first()?)))
        .collect();
    let number = |wanted: &str| {
        (parameters.iter())
            .find(|(name, _)| name == wanted)
            .map(|(_, value)| *value)
    };
    let to_metres = node
        .child(&["UNIT", "LENGTHUNIT"])
        .and_then(|unit| unit.numbers.first().copied())
        .unwrap_or(1.0);
    // The web's Mercator takes the ellipsoid's latitudes on a sphere.
    if is_the_webs(&node, &name) {
        return Ok((
            "+proj=merc +a=6378137 +b=6378137 +units=m +no_defs".into(),
            1.0,
        ));
    }
    let proj = projection(&name, number("azimuth"))
        .ok_or_else(|| crate::Error::msg(format!("the projection {name} is not supported")))?;
    let mut out = format!("+proj={proj}{}", datum(geographic)?);
    let angle = degrees_per_unit(geographic);
    for (name, value) in &parameters {
        let Some(key) = parameter(name) else {
            continue;
        };
        // PROJ takes the false origin in metres whatever the grid's own unit, and
        // angles in degrees.
        let value = match key {
            "x_0" | "y_0" => value * to_metres,
            "k_0" => *value,
            _ => value * angle,
        };
        // A Mercator's and a polar grid's parallel is the one true to scale; GDAL
        // gives a polar one's as its origin.
        let key = match (proj, key) {
            ("merc" | "stere" | "eqc" | "cea", "lat_1") => "lat_ts",
            ("stere", "lat_0") if value.abs() < 90.0 => "lat_ts",
            _ => key,
        };
        let _ = write!(out, " +{key}={value}");
    }
    let polar = number("latitude_of_origin").or(number("standard_parallel_1"));
    if proj == "stere"
        && let Some(parallel) = polar
        && !out.contains(" +lat_0=")
    {
        // The parallel alone: its sign says which pole.
        let _ = write!(out, " +lat_0={}", if parallel < 0.0 { -90 } else { 90 });
    }
    // One parallel: the cone touches at the origin.
    if proj == "lcc" && number("standard_parallel_1").is_none() {
        let _ = write!(
            out,
            " +lat_1={}",
            number("latitude_of_origin").unwrap_or(0.0) * angle
        );
    }
    let _ = write!(out, " +to_meter={to_metres} +no_defs");
    Ok((out, 1.0))
}

/// From a grid's coordinates to latitude and longitude on WGS 84.
pub(super) struct ToWgs84 {
    /// `None`: they are longitude and latitude already.
    grid: Option<(Proj, Proj)>,
    /// How many degrees the unit of coordinates that are angles is.
    angle: f64,
}

impl ToWgs84 {
    /// Coordinates that are longitude and latitude.
    pub(super) fn degrees() -> Self {
        Self {
            grid: None,
            angle: 1.0,
        }
    }

    /// The grid of the description `wkt`.
    pub(super) fn from_wkt(wkt: &str) -> Result<Self, crate::Error> {
        let (from, angle) = proj_string(wkt)?;
        let proj = |text: &str| {
            Proj::from_proj_string(text)
                .map_err(|error| crate::Error::msg(format!("the grid is not supported: {error}")))
        };
        let grid = proj(&from)?;
        if !grid.has_inverse() && !grid.is_latlong() {
            return Err(crate::Error::msg("the grid is not supported"));
        }
        let to = proj("+proj=longlat +datum=WGS84 +no_defs")?;
        Ok(Self {
            grid: Some((grid, to)),
            angle,
        })
    }

    /// The place at `x`, `y`: latitude and longitude, degrees.
    pub(super) fn place(&self, x: f64, y: f64) -> Option<(f64, f64)> {
        let Some((from, to)) = &self.grid else {
            return Some((y, x));
        };
        let mut at = if from.is_latlong() {
            let angle = self.angle.to_radians();
            (x * angle, y * angle, 0.0)
        } else {
            (x, y, 0.0)
        };
        proj4rs::transform::transform(from, to, &mut at).ok()?;
        Some((at.1.to_degrees(), at.0.to_degrees()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Within `metres` of the place the country's survey gives.
    fn assert_place(wkt: &str, at: (f64, f64), wanted: (f64, f64), metres: f64) {
        let (lat, lon) = ToWgs84::from_wkt(wkt).unwrap().place(at.0, at.1).unwrap();
        let off = globecraft_core::math::haversine_km((lat, lon), wanted) * 1000.0;
        assert!(off < metres, "{off} m off: {lat}, {lon}");
    }

    const WGS84: &str = r#"GEOGCS["GCS_WGS_1984",DATUM["D_WGS_1984",SPHEROID["WGS_1984",6378137.0,298.257223563]],PRIMEM["Greenwich",0.0],UNIT["Degree",0.0174532925199433]]"#;

    #[test]
    fn grids_with_the_web_s_datum_are_read() {
        assert_place(WGS84, (11.5, 50.9), (50.9, 11.5), 0.01);
        let utm = format!(
            r#"PROJCS["WGS_1984_UTM_Zone_32N",{WGS84},PROJECTION["Transverse_Mercator"],PARAMETER["False_Easting",500000.0],PARAMETER["False_Northing",0.0],PARAMETER["Central_Meridian",9.0],PARAMETER["Scale_Factor",0.9996],PARAMETER["Latitude_Of_Origin",0.0],UNIT["Meter",1.0]]"#
        );
        // On the middle meridian, a quarter of the way to the pole: 0.9996 of the arc
        // from the equator to 45° N (4,984,944.378 m).
        assert_place(&utm, (500_000.0, 4_982_950.4), (45.0, 9.0), 0.5);
        let web = format!(
            r#"PROJCS["WGS_1984_Web_Mercator_Auxiliary_Sphere",{WGS84},PROJECTION["Mercator_Auxiliary_Sphere"],PARAMETER["False_Easting",0.0],PARAMETER["Central_Meridian",0.0],PARAMETER["Standard_Parallel_1",0.0],PARAMETER["Auxiliary_Sphere_Type",0.0],UNIT["Meter",1.0]]"#
        );
        // 45° N on the web's Mercator lies at y = 5,621,521.486 m.
        assert_place(&web, (1_113_194.908, 5_621_521.486), (45.0, 10.0), 0.5);
    }

    #[test]
    fn national_grids_land_where_their_surveys_say() {
        // The Netherlands: the tower in Amersfoort.
        let dutch = r#"PROJCS["RD_New",GEOGCS["GCS_Amersfoort",DATUM["D_Amersfoort",SPHEROID["Bessel_1841",6377397.155,299.1528128]],PRIMEM["Greenwich",0.0],UNIT["Degree",0.0174532925199433]],PROJECTION["Double_Stereographic"],PARAMETER["False_Easting",155000.0],PARAMETER["False_Northing",463000.0],PARAMETER["Central_Meridian",5.38763888888889],PARAMETER["Scale_Factor",0.9999079],PARAMETER["Latitude_Of_Origin",52.15616055555555],UNIT["Meter",1.0]]"#;
        assert_place(dutch, (155_000.0, 463_000.0), (52.155_173, 5.387_204), 2.0);
        // Great Britain: the Ordnance Survey's own worked example, at Caister.
        let british = r#"PROJCS["British_National_Grid",GEOGCS["GCS_OSGB_1936",DATUM["D_OSGB_1936",SPHEROID["Airy_1830",6377563.396,299.3249646]],PRIMEM["Greenwich",0.0],UNIT["Degree",0.0174532925199433]],PROJECTION["Transverse_Mercator"],PARAMETER["False_Easting",400000.0],PARAMETER["False_Northing",-100000.0],PARAMETER["Central_Meridian",-2.0],PARAMETER["Scale_Factor",0.9996012717],PARAMETER["Latitude_Of_Origin",49.0],UNIT["Meter",1.0]]"#;
        assert_place(
            british,
            (651_409.903, 313_177.270),
            (52.657_977, 1.716_074),
            6.0,
        );
        // Switzerland: the old observatory in Bern.
        let swiss = r#"PROJCS["CH1903+_LV95",GEOGCS["GCS_CH1903+",DATUM["D_CH1903+",SPHEROID["Bessel_1841",6377397.155,299.1528128]],PRIMEM["Greenwich",0.0],UNIT["Degree",0.0174532925199433]],PROJECTION["Hotine_Oblique_Mercator_Azimuth_Center"],PARAMETER["False_Easting",2600000.0],PARAMETER["False_Northing",1200000.0],PARAMETER["Scale_Factor",1.0],PARAMETER["Azimuth",90.0],PARAMETER["Longitude_Of_Center",7.439583333333333],PARAMETER["Latitude_Of_Center",46.95240555555556],UNIT["Meter",1.0]]"#;
        assert_place(
            swiss,
            (2_600_000.0, 1_200_000.0),
            (46.951_083, 7.438_632),
            2.0,
        );
    }

    /// Grids as PROJ 9 writes them, for ESRI's programs and for GDAL, with a place in each
    /// as PROJ puts it (`grids.tsv`: code, notation, description, x, y, lat, lon).
    #[test]
    fn grids_of_many_countries_agree_with_proj() {
        let table = include_str!("grids.tsv");
        let mut read = 0;
        for line in table.lines().filter(|line| !line.starts_with('#')) {
            let fields: Vec<&str> = line.split('\t').collect();
            let number = |index: usize| fields[index].parse::<f64>().unwrap();
            let grid = ToWgs84::from_wkt(fields[2]).unwrap();
            let at = grid.place(number(3), number(4)).unwrap();
            let off = globecraft_core::math::haversine_km(at, (number(5), number(6))) * 1000.0;
            // Older datums have several shifts, some metres apart.
            assert!(off < 10.0, "{} {}: {off} m off", fields[0], fields[1]);
            read += 1;
        }
        assert_eq!(read, 66);
    }

    #[test]
    fn what_is_no_grid_is_refused() {
        for wkt in [
            "",
            "PROJCS[",
            "LOCAL_CS[\"here\"]",
            &"A[".repeat(1000),
            "GEOGCS[\"x\"]",
            r#"PROJCS["x",GEOGCS["g",DATUM["d",SPHEROID["s",6378137,298.2]]],PROJECTION["Bonne"]]"#,
        ] {
            assert!(ToWgs84::from_wkt(wkt).is_err(), "{wkt:.40}");
        }
    }
}
