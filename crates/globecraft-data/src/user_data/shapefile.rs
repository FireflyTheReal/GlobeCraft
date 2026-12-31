//! Shapefiles: the shapes (`.shp`), their table (`.dbf`) and the grid they are in
//! (`.prj`). They travel as one ZIP file; a `.shp` on disk is packed together with the
//! files beside it first.
use super::dbf::{Cell, Table};
use super::projection::ToWgs84;
use super::properties::{PointProperties, PropertyReader, Scalar};
use super::vector::FeatureSet;
use shapefile::record::traits::HasXY;
use shapefile::{Shape, ShapeReader};
use std::io::{Cursor, Read, Write};
use std::path::Path;

/// The files read of a Shapefile, by their endings.
const PARTS: [&str; 3] = ["shp", "dbf", "prj"];
/// The names a table gives a feature by, the first found.
const NAMES: [&str; 8] = [
    "name",
    "nam",
    "title",
    "label",
    "bezeichnun",
    "gen",
    "nom",
    "nombre",
];

/// The Shapefile at `path` with the files beside it, as one ZIP file of at most
/// `max_bytes`.
pub(super) fn packed(path: &Path, max_bytes: u64) -> Result<Vec<u8>, crate::Error> {
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let stored =
        zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    let mut left = max_bytes;
    for part in PARTS {
        // Written in capitals by some programs, which matters on Linux.
        let beside = [part.to_owned(), part.to_ascii_uppercase()]
            .map(|ending| path.with_extension(ending))
            .into_iter()
            .find(|file| file.is_file());
        let Some(beside) = beside else {
            if part == "shp" {
                return Err(std::io::Error::from(std::io::ErrorKind::NotFound).into());
            }
            continue;
        };
        let mut bytes = Vec::new();
        std::fs::File::open(beside)?
            .take(left + 1)
            .read_to_end(&mut bytes)?;
        left = (left.checked_sub(bytes.len() as u64))
            .ok_or_else(|| crate::Error::msg("the Shapefile is too large for a layer"))?;
        zip.start_file(format!("layer.{part}"), stored)
            .and_then(|()| Ok(zip.write_all(&bytes)?))
            .map_err(zip_error)?;
    }
    Ok(zip.finish().map_err(zip_error)?.into_inner())
}

fn zip_error(error: zip::result::ZipError) -> crate::Error {
    crate::Error::msg(format!("the ZIP file could not be read: {error}"))
}

/// The files of the first Shapefile in a ZIP file, each unpacked to at most `max_bytes`.
fn unpacked(bytes: &[u8], max_bytes: u64) -> Result<[Option<Vec<u8>>; 3], crate::Error> {
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).map_err(zip_error)?;
    let names: Vec<String> = (zip.file_names())
        .filter_map(|name| Some(name.ok()?.into_owned()))
        .collect();
    let ending = |name: &str, part: &str| {
        Path::new(name)
            .extension()
            .is_some_and(|ending| ending.eq_ignore_ascii_case(part))
    };
    let mut shapes: Vec<&String> = (names.iter())
        // macOS puts a shadow of every file beside it.
        .filter(|name| ending(name, "shp") && !name.starts_with("__MACOSX"))
        .collect();
    shapes.sort();
    let shape = shapes
        .first()
        .ok_or_else(|| crate::Error::msg("the ZIP file holds no Shapefile"))?;
    let stem = |name: &str| Path::new(name).with_extension("");
    let wanted = stem(shape);
    let mut parts = [None, None, None];
    for (part, slot) in PARTS.iter().zip(&mut parts) {
        let Some(name) = names
            .iter()
            .find(|name| ending(name, part) && stem(name) == wanted)
        else {
            continue;
        };
        let mut bytes = Vec::new();
        let mut file = zip.by_name(name).map_err(zip_error)?;
        file.by_ref().take(max_bytes + 1).read_to_end(&mut bytes)?;
        if bytes.len() as u64 > max_bytes {
            return Err(crate::Error::msg("the Shapefile is too large for a layer"));
        }
        *slot = Some(bytes);
    }
    Ok(parts)
}

/// A feature's name and properties out of its row.
pub(super) fn described(
    cells: &[(&str, Cell)],
    reader: &mut PropertyReader,
) -> (String, PointProperties) {
    let name = NAMES.iter().find_map(|name| {
        cells.iter().find_map(|(column, cell)| match cell {
            Cell::Text(text) if column.eq_ignore_ascii_case(name) => Some(text.clone()),
            _ => None,
        })
    });
    let scalars = cells.iter().map(|(column, cell)| {
        let value = match cell {
            Cell::Text(text) => Scalar::Text(text),
            Cell::Number(number) => Scalar::Number(*number),
        };
        (*column, value)
    });
    (name.unwrap_or_default(), reader.read(scalars))
}

/// Reads a zipped Shapefile, unpacked to at most `max_bytes` a file.
pub(super) fn read(
    bytes: &[u8],
    max_bytes: u64,
    reader: &mut PropertyReader,
) -> Result<FeatureSet, crate::Error> {
    let [shapes, table, grid] = unpacked(bytes, max_bytes)?;
    let failed = |error: &dyn std::fmt::Display| {
        crate::Error::msg(format!("the Shapefile could not be read: {error}"))
    };
    let shapes = shapes.unwrap_or_default();
    let mut shapes = ShapeReader::new(Cursor::new(shapes)).map_err(|error| failed(&error))?;
    let grid = match grid {
        Some(wkt) => ToWgs84::from_wkt(&String::from_utf8_lossy(&wkt))?,
        None => {
            let within = shapes.header().bbox;
            let degrees = within.x_range()[0] >= -180.0
                && within.x_range()[1] <= 180.0
                && within.y_range()[0] >= -90.0
                && within.y_range()[1] <= 90.0;
            if !degrees {
                return Err(crate::Error::msg(
                    "the Shapefile's .prj file is missing, so its grid is unknown",
                ));
            }
            ToWgs84::degrees()
        }
    };
    let table = table.as_deref().and_then(Table::new);
    let mut set = FeatureSet::default();
    for (index, shape) in shapes.iter_shapes().enumerate() {
        let shape = shape.map_err(|error| failed(&error))?;
        if !set.room() {
            set.truncated = true;
            break;
        }
        add(&shape, &grid, &mut set, || {
            let cells = table.as_ref().map(|table| table.row(index));
            described(&cells.unwrap_or_default(), reader)
        });
    }
    Ok(set)
}

/// Adds one shape; its row is only looked at for points, which show what it says.
fn add(
    shape: &Shape,
    grid: &ToWgs84,
    set: &mut FeatureSet,
    row: impl FnOnce() -> (String, PointProperties),
) {
    fn line<P: HasXY>(points: &[P], grid: &ToWgs84, set: &mut FeatureSet) {
        let line = points.iter().filter_map(|at| grid.place(at.x(), at.y()));
        set.line(line.collect());
    }
    fn dots<P: HasXY>(
        points: &[P],
        grid: &ToWgs84,
        set: &mut FeatureSet,
        row: impl FnOnce() -> (String, PointProperties),
    ) {
        let (name, properties) = row();
        for at in points {
            if let Some((lat, lon)) = grid.place(at.x(), at.y()) {
                set.point(lat, lon, name.clone(), properties.clone());
            }
        }
    }
    match shape {
        Shape::NullShape => {}
        Shape::Point(at) => dots(std::slice::from_ref(at), grid, set, row),
        Shape::PointM(at) => dots(std::slice::from_ref(at), grid, set, row),
        Shape::PointZ(at) => dots(std::slice::from_ref(at), grid, set, row),
        Shape::Multipoint(points) => dots(points.points(), grid, set, row),
        Shape::MultipointM(points) => dots(points.points(), grid, set, row),
        Shape::MultipointZ(points) => dots(points.points(), grid, set, row),
        Shape::Polyline(lines) => lines.parts().iter().for_each(|part| line(part, grid, set)),
        Shape::PolylineM(lines) => lines.parts().iter().for_each(|part| line(part, grid, set)),
        Shape::PolylineZ(lines) => lines.parts().iter().for_each(|part| line(part, grid, set)),
        Shape::Polygon(area) => {
            (area.rings().iter()).for_each(|ring| line(ring.points(), grid, set))
        }
        Shape::PolygonM(area) => {
            (area.rings().iter()).for_each(|ring| line(ring.points(), grid, set))
        }
        Shape::PolygonZ(area) => {
            (area.rings().iter()).for_each(|ring| line(ring.points(), grid, set))
        }
        Shape::Multipatch(body) => {
            (body.patches().iter()).for_each(|patch| line(patch.points(), grid, set))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::dbf::table;
    use super::super::vector::parse_features;
    use super::*;
    use crate::user_data::FeatureFormat;
    use shapefile::{Point, Polygon, PolygonRing, ShapeWriter};

    const DUTCH: &str = r#"PROJCS["RD_New",GEOGCS["GCS_Amersfoort",DATUM["D_Amersfoort",SPHEROID["Bessel_1841",6377397.155,299.1528128]],PRIMEM["Greenwich",0.0],UNIT["Degree",0.0174532925199433]],PROJECTION["Double_Stereographic"],PARAMETER["False_Easting",155000.0],PARAMETER["False_Northing",463000.0],PARAMETER["Central_Meridian",5.38763888888889],PARAMETER["Scale_Factor",0.9999079],PARAMETER["Latitude_Of_Origin",52.15616055555555],UNIT["Meter",1.0]]"#;

    fn folder(name: &str) -> std::path::PathBuf {
        let folder = std::env::temp_dir().join(format!("gc-shp-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        folder
    }

    #[test]
    fn a_shapefile_lands_on_the_map_with_its_table() {
        let folder = folder("points");
        let path = folder.join("Towers.shp");
        let places = [
            Point::new(155_000.0, 463_000.0),
            Point::new(121_000.0, 487_000.0),
        ];
        ShapeWriter::from_path(&path)
            .unwrap()
            .write_shapes(&places.to_vec())
            .unwrap();
        // Capital endings, as some programs write them.
        std::fs::write(folder.join("Towers.PRJ"), DUTCH).unwrap();
        let rows: &[&[&[u8]]] = &[
            &[b"Onze-Lieve-Vrouwetoren", b"98"],
            &[b"Westertoren", b"87"],
        ];
        let table = table(&[("NAME", b'C', 30), ("POPULATION", b'N', 6)], rows);
        std::fs::write(folder.join("Towers.DBF"), table).unwrap();
        let zipped = packed(&path, 1 << 20).unwrap();
        let set = parse_features(FeatureFormat::Shapefile, &zipped, None).unwrap();
        assert_eq!(set.points.len(), 2);
        let tower = &set.points[0];
        assert_eq!(
            (tower.name.as_str(), tower.value),
            ("Onze-Lieve-Vrouwetoren", Some(98.0))
        );
        assert!((tower.lat - 52.15517).abs() < 3e-5 && (tower.lon - 5.38720).abs() < 3e-5);
        // Without its grid nobody knows where metres are.
        std::fs::remove_file(folder.join("Towers.PRJ")).unwrap();
        let lost = packed(&path, 1 << 20).unwrap();
        let error = parse_features(FeatureFormat::Shapefile, &lost, None).unwrap_err();
        assert!(error.to_string().contains(".prj"), "{error}");
        assert!(packed(&path, 10).is_err());
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn areas_are_drawn_by_their_rings_and_broken_files_are_refused() {
        let folder = folder("areas");
        let path = folder.join("area.shp");
        let ring = |points: &[(f64, f64)]| points.iter().map(|&(x, y)| Point::new(x, y)).collect();
        let area = Polygon::with_rings(vec![
            PolygonRing::Outer(ring(&[
                (10.0, 50.0),
                (10.0, 51.0),
                (11.0, 51.0),
                (10.0, 50.0),
            ])),
            PolygonRing::Inner(ring(&[
                (10.2, 50.7),
                (10.3, 50.8),
                (10.2, 50.8),
                (10.2, 50.7),
            ])),
        ]);
        ShapeWriter::from_path(&path)
            .unwrap()
            .write_shapes(&vec![area])
            .unwrap();
        // In degrees no `.prj` is needed.
        let zipped = packed(&path, 1 << 20).unwrap();
        let set = parse_features(FeatureFormat::Shapefile, &zipped, None).unwrap();
        assert_eq!(set.lines.len(), 2);
        assert_eq!(set.bounds, Some([50.0, 10.0, 51.0, 11.0]));
        let whole = std::fs::read(&path).unwrap();
        for length in (0..whole.len()).step_by(7) {
            std::fs::write(&path, &whole[..length]).unwrap();
            let cut = packed(&path, 1 << 20).unwrap();
            let _ = parse_features(FeatureFormat::Shapefile, &cut, None);
        }
        assert!(parse_features(FeatureFormat::Shapefile, b"PK", None).is_err());
        std::fs::remove_dir_all(folder).unwrap();
    }
}
