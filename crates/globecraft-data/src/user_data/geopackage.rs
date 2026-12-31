//! GeoPackages: a database file (SQLite) with tables of features, each with the grid it
//! is in. QGIS, ArcGIS and many offices write them. Their tables of pictures are left out.
use super::dbf::Cell;
use super::projection::ToWgs84;
use super::properties::PropertyReader;
use super::shapefile::described;
use super::vector::FeatureSet;
use rusqlite::types::ValueRef;
use rusqlite::{Connection, OpenFlags};
use std::path::Path;

/// Geometries in geometries deeper than this are refused.
const MAX_DEPTH: usize = 8;
/// A quarter circle of an arc is drawn in this many pieces.
const ARC_PIECES_PER_QUARTER: f64 = 8.0;
/// WGS 84 in degrees, and the standard's number for "degrees, nothing more known".
const DEGREES: [i64; 2] = [4326, 0];
/// Where a database says it keeps its last changes in a second file, and what it says then.
const JOURNAL: std::ops::Range<usize> = 18..20;
const JOURNAL_BESIDE: [u8; 2] = [2, 2];

fn failed(error: &rusqlite::Error) -> crate::Error {
    crate::Error::msg(format!("the GeoPackage could not be read: {error}"))
}

/// Reads the GeoPackage at `path`; its size does not matter, only what is drawn of it is
/// kept.
pub(super) fn read_file(
    path: &Path,
    reader: &mut PropertyReader,
) -> Result<FeatureSet, crate::Error> {
    // Told as any other missing file is.
    std::fs::metadata(path)?;
    let only_read = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let file = Connection::open_with_flags(path, only_read).map_err(|error| failed(&error))?;
    read(&file, reader)
}

/// Reads a GeoPackage held in memory.
pub(super) fn read_bytes(
    bytes: &[u8],
    reader: &mut PropertyReader,
) -> Result<FeatureSet, crate::Error> {
    let mut bytes = bytes.to_vec();
    // Without that second file, what is in this one counts.
    if bytes.get(JOURNAL) == Some(&JOURNAL_BESIDE) {
        bytes[JOURNAL].fill(1);
    }
    let mut file = Connection::open_in_memory().map_err(|error| failed(&error))?;
    file.deserialize_read_exact("main", bytes.as_slice(), bytes.len(), true)
        .map_err(|error| failed(&error))?;
    read(&file, reader)
}

/// A name as SQL takes it, whatever is in it.
fn quoted(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\"\""))
}

/// A table of features: its name, the column of the geometries and its grid.
struct Layer {
    table: String,
    column: String,
    grid_id: i64,
    definition: Option<String>,
}

fn layers(file: &Connection) -> rusqlite::Result<Vec<Layer>> {
    let mut query = file.prepare(
        "SELECT c.table_name, g.column_name, g.srs_id, s.definition \
         FROM gpkg_contents c JOIN gpkg_geometry_columns g ON g.table_name = c.table_name \
         LEFT JOIN gpkg_spatial_ref_sys s ON s.srs_id = g.srs_id \
         WHERE c.data_type = 'features' ORDER BY c.table_name",
    )?;
    query
        .query_map([], |row| {
            Ok(Layer {
                table: row.get(0)?,
                column: row.get(1)?,
                grid_id: row.get(2)?,
                definition: row.get(3)?,
            })
        })?
        .collect()
}

fn read(file: &Connection, reader: &mut PropertyReader) -> Result<FeatureSet, crate::Error> {
    // The file comes from anywhere: functions named in it are not to be run.
    file.pragma_update(None, "trusted_schema", false)
        .map_err(|error| failed(&error))?;
    let layers = layers(file).map_err(|error| failed(&error))?;
    if layers.is_empty() {
        return Err(crate::Error::msg(
            "the GeoPackage holds no table of points, lines or areas",
        ));
    }
    let mut set = FeatureSet::default();
    let (mut read, mut refused) = (0, None);
    for layer in &layers {
        // One table in an unknown grid does not keep the others away.
        match table(file, layer, &mut set, reader) {
            Ok(()) => read += 1,
            Err(error) => {
                crate::log_line!("GeoPackage: the table {} is left out: {error}", layer.table);
                refused = Some(error);
            }
        }
    }
    match refused {
        Some(error) if read == 0 => Err(error),
        _ => Ok(set),
    }
}

fn table(
    file: &Connection,
    layer: &Layer,
    set: &mut FeatureSet,
    reader: &mut PropertyReader,
) -> Result<(), crate::Error> {
    let grid = if DEGREES.contains(&layer.grid_id) {
        ToWgs84::degrees()
    } else {
        let definition = layer.definition.as_deref().unwrap_or_default();
        ToWgs84::from_wkt(definition)?
    };
    let mut query = file
        .prepare(&format!("SELECT * FROM {}", quoted(&layer.table)))
        .map_err(|error| failed(&error))?;
    let columns: Vec<String> = query.column_names().map(str::to_owned).collect();
    let shape = (columns.iter())
        .position(|name| name.eq_ignore_ascii_case(&layer.column))
        .ok_or_else(|| crate::Error::msg("the GeoPackage's table has no geometry"))?;
    let mut rows = query.query([]).map_err(|error| failed(&error))?;
    while let Some(row) = rows.next().map_err(|error| failed(&error))? {
        if !set.room() {
            set.truncated = true;
            break;
        }
        let Ok(ValueRef::Blob(blob)) = row.get_ref(shape) else {
            continue;
        };
        let Some(mut shapes) = Shapes::new(blob) else {
            continue;
        };
        let mut dots = Vec::new();
        // What was read before a broken end is kept.
        let _ = shapes.geometry(0, &mut |part| match part {
            Part::Dot(x, y) => dots.extend(grid.place(x, y)),
            Part::Line(line) => {
                let line = line.iter().filter_map(|&(x, y)| grid.place(x, y));
                set.line(line.collect());
            }
        });
        if dots.is_empty() {
            continue;
        }
        // The row is only looked at for points, which show what it says.
        let cells: Vec<(&str, Cell)> = (columns.iter().enumerate())
            .filter(|(index, _)| *index != shape)
            .filter_map(|(index, name)| Some((name.as_str(), cell(row.get_ref(index).ok()?)?)))
            .collect();
        let (name, properties) = described(&cells, reader);
        for (lat, lon) in dots {
            set.point(lat, lon, name.clone(), properties.clone());
        }
    }
    Ok(())
}

fn cell(value: ValueRef<'_>) -> Option<Cell> {
    match value {
        ValueRef::Integer(number) => Some(Cell::Number(number as f64)),
        ValueRef::Real(number) => Some(Cell::Number(number)),
        ValueRef::Text(text) => {
            let text = String::from_utf8_lossy(text).trim().to_owned();
            (!text.is_empty()).then_some(Cell::Text(text))
        }
        ValueRef::Null | ValueRef::Blob(_) => None,
    }
}

/// A piece of a geometry, in the grid's coordinates.
enum Part {
    Dot(f64, f64),
    Line(Vec<(f64, f64)>),
}

/// Reads geometries as "well-known binary".
struct Shapes<'a> {
    rest: &'a [u8],
    little: bool,
}

impl<'a> Shapes<'a> {
    /// The geometry of a GeoPackage's cell: its own header comes first. `None` for
    /// something else, or an empty one.
    fn new(blob: &'a [u8]) -> Option<Self> {
        /// "GP", the version, the flags and the grid's number.
        const HEADER: usize = 8;
        let flags = *blob.get(3)?;
        if !blob.starts_with(b"GP") || flags & 0b1_0000 != 0 {
            return None;
        }
        let bounds = match flags >> 1 & 0b111 {
            0 => 0,
            1 => 32,
            2 | 3 => 48,
            4 => 64,
            _ => return None,
        };
        Some(Self {
            rest: blob.get(HEADER + bounds..)?,
            little: true,
        })
    }

    fn take<const N: usize>(&mut self) -> Option<[u8; N]> {
        let (bytes, rest) = self.rest.split_first_chunk::<N>()?;
        self.rest = rest;
        Some(*bytes)
    }

    fn number(&mut self) -> Option<u32> {
        let bytes = self.take()?;
        Some(if self.little {
            u32::from_le_bytes(bytes)
        } else {
            u32::from_be_bytes(bytes)
        })
    }

    fn position(&mut self, size: usize) -> Option<(f64, f64)> {
        let mut at = [0.0; 2];
        for index in 0..size {
            let bytes = self.take()?;
            let value = if self.little {
                f64::from_le_bytes(bytes)
            } else {
                f64::from_be_bytes(bytes)
            };
            // Heights and measures follow the two that count.
            if let Some(slot) = at.get_mut(index) {
                *slot = value;
            }
        }
        Some((at[0], at[1]))
    }

    fn line(&mut self, size: usize) -> Option<Vec<(f64, f64)>> {
        let count = self.number()? as usize;
        // A count beyond what follows is a lie, and memory is not taken for it.
        if count > self.rest.len() / (size * 8) {
            return None;
        }
        (0..count).map(|_| self.position(size)).collect()
    }

    fn geometry(&mut self, depth: usize, add: &mut dyn FnMut(Part)) -> Option<()> {
        if depth > MAX_DEPTH {
            return None;
        }
        self.little = self.take::<1>()?[0] == 1;
        let kind = self.number()?;
        // Heights and measures: the standard counts thousands, PostGIS sets bits.
        let extra = match (kind & 0x0fff_ffff) / 1000 {
            0 => (kind >> 31) + (kind >> 30 & 1),
            1 | 2 => 1,
            3 => 2,
            _ => return None,
        };
        let size = 2 + extra as usize;
        match (kind & 0x0fff_ffff) % 1000 {
            1 => {
                let (x, y) = self.position(size)?;
                add(Part::Dot(x, y));
            }
            2 => add(Part::Line(self.line(size)?)),
            8 => add(Part::Line(arcs(&self.line(size)?))),
            // An area's rings, and a triangle's.
            3 | 17 => {
                for _ in 0..self.number()? {
                    add(Part::Line(self.line(size)?));
                }
            }
            // Several of anything, and curves and areas made of several.
            4..=7 | 9..=12 | 15 | 16 => {
                for _ in 0..self.number()? {
                    self.geometry(depth + 1, add)?;
                }
            }
            _ => return None,
        }
        Some(())
    }
}

/// Arcs through three points each, the last of one being the first of the next, as
/// straight pieces.
fn arcs(points: &[(f64, f64)]) -> Vec<(f64, f64)> {
    use std::f64::consts::{FRAC_PI_2, TAU};
    let mut line: Vec<(f64, f64)> = points.first().copied().into_iter().collect();
    for three in points.windows(3).step_by(2) {
        let [a, b, c] = [three[0], three[1], three[2]];
        // The circle's centre, measured from `a` to keep the digits of large numbers.
        let ((bx, by), (cx, cy)) = ((b.0 - a.0, b.1 - a.1), (c.0 - a.0, c.1 - a.1));
        let whole = a == c;
        let (x, y) = if whole {
            (bx / 2.0, by / 2.0)
        } else {
            let twice = 2.0 * (bx * cy - by * cx);
            let (bb, cc) = (bx * bx + by * by, cx * cx + cy * cy);
            ((cy * bb - by * cc) / twice, (bx * cc - cx * bb) / twice)
        };
        let radius = x.hypot(y);
        if !radius.is_finite() || radius == 0.0 {
            // On one line, or all in one place.
            line.extend([b, c]);
            continue;
        }
        let angle = |px: f64, py: f64| (py - y).atan2(px - x);
        let start = angle(0.0, 0.0);
        let to = |angle: f64| (angle - start).rem_euclid(TAU);
        let (middle, end) = (to(angle(bx, by)), to(angle(cx, cy)));
        let turn = match (whole, middle <= end) {
            (true, _) => TAU,
            (false, true) => end,
            (false, false) => end - TAU,
        };
        let pieces = (turn.abs() / FRAC_PI_2 * ARC_PIECES_PER_QUARTER).ceil();
        for piece in 1..pieces as usize {
            let at = start + turn * piece as f64 / pieces;
            line.push((a.0 + x + radius * at.cos(), a.1 + y + radius * at.sin()));
        }
        line.push(c);
    }
    line
}

#[cfg(test)]
mod tests {
    use super::super::vector::parse_features;
    use super::super::{FeatureFormat, vector};
    use super::*;

    /// The Netherlands' grid as GDAL writes it into a GeoPackage.
    const DUTCH: &str = r#"PROJCS["Amersfoort / RD New",GEOGCS["Amersfoort",DATUM["Amersfoort",SPHEROID["Bessel 1841",6377397.155,299.1528128,AUTHORITY["EPSG","7004"]],AUTHORITY["EPSG","6289"]],PRIMEM["Greenwich",0,AUTHORITY["EPSG","8901"]],UNIT["degree",0.0174532925199433,AUTHORITY["EPSG","9122"]],AUTHORITY["EPSG","4289"]],PROJECTION["Oblique_Stereographic"],PARAMETER["latitude_of_origin",52.1561605555556],PARAMETER["central_meridian",5.38763888888889],PARAMETER["scale_factor",0.9999079],PARAMETER["false_easting",155000],PARAMETER["false_northing",463000],UNIT["metre",1,AUTHORITY["EPSG","9001"]],AXIS["Easting",EAST],AXIS["Northing",NORTH],AUTHORITY["EPSG","28992"]]"#;

    fn header(flags: u8, bounds: usize) -> Vec<u8> {
        let mut blob = vec![b'G', b'P', 0, flags];
        blob.extend(28992_i32.to_le_bytes());
        blob.extend(vec![0; bounds]);
        blob
    }

    fn wkb(kind: u32, count: Option<u32>, numbers: &[f64]) -> Vec<u8> {
        let mut out = vec![1];
        out.extend(kind.to_le_bytes());
        out.extend(count.into_iter().flat_map(u32::to_le_bytes));
        out.extend(numbers.iter().flat_map(|number| number.to_le_bytes()));
        out
    }

    fn package(path: &Path) -> Connection {
        let file = Connection::open(path).unwrap();
        file.execute_batch(
            "CREATE TABLE gpkg_spatial_ref_sys (srs_name TEXT, srs_id INTEGER, organization TEXT,
                organization_coordsys_id INTEGER, definition TEXT);
             CREATE TABLE gpkg_contents (table_name TEXT, data_type TEXT, srs_id INTEGER);
             CREATE TABLE gpkg_geometry_columns (table_name TEXT, column_name TEXT, srs_id INTEGER);
             INSERT INTO gpkg_contents VALUES ('towers \"old\"', 'features', 28992),
                ('odd', 'features', 7), ('pictures', 'tiles', 3857);
             INSERT INTO gpkg_geometry_columns VALUES ('towers \"old\"', 'geom', 28992),
                ('odd', 'geom', 7);
             INSERT INTO gpkg_spatial_ref_sys VALUES ('odd', 7, 'NONE', 7, 'undefined');
             CREATE TABLE odd (geom BLOB);
             CREATE TABLE \"towers \"\"old\"\"\" (fid INTEGER PRIMARY KEY, geom BLOB, Name TEXT, population REAL);",
        )
        .unwrap();
        file.execute(
            "INSERT INTO gpkg_spatial_ref_sys VALUES ('RD', 28992, 'EPSG', 28992, ?1)",
            [DUTCH],
        )
        .unwrap();
        file
    }

    fn insert(file: &Connection, blob: &[u8], name: &str, value: f64) {
        file.execute(
            "INSERT INTO \"towers \"\"old\"\"\" (geom, Name, population) VALUES (?1, ?2, ?3)",
            rusqlite::params![blob, name, value],
        )
        .unwrap();
    }

    #[test]
    fn a_geopackage_lands_on_the_map_from_a_file_and_from_memory() {
        let folder = std::env::temp_dir().join(format!("gc-gpkg-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.join("Towers.gpkg");
        let file = package(&path);
        // A point with a height, its bounds before it.
        let mut tower = header(0b0011, 32);
        tower.extend(wkb(1001, None, &[155_000.0, 463_000.0, 98.0]));
        insert(&file, &tower, "Onze-Lieve-Vrouwetoren", 98.0);
        // Two areas in one.
        let ring = [0.0, 0.0, 1000.0, 0.0, 1000.0, 1000.0, 0.0, 0.0];
        let mut areas = header(1, 0);
        areas.extend(wkb(6, Some(2), &[]));
        for shift in [155_000.0, 121_000.0] {
            let ring: Vec<f64> = (ring.chunks(2))
                .flat_map(|at| [at[0] + shift, at[1] + 463_000.0])
                .collect();
            areas.extend(wkb(3, Some(1), &[]));
            areas.extend(4_u32.to_le_bytes());
            areas.extend(ring.iter().flat_map(|number| number.to_le_bytes()));
        }
        insert(&file, &areas, "Areas", 0.0);
        // An empty one, a broken one and none.
        insert(&file, &header(0b1_0001, 0), "Empty", 0.0);
        insert(&file, &areas[..60], "Broken", 0.0);
        insert(&file, b"", "None", 0.0);
        drop(file);

        let check = |set: &FeatureSet| {
            assert_eq!((set.points.len(), set.lines.len()), (1, 2));
            let tower = &set.points[0];
            assert_eq!(
                (tower.name.as_str(), tower.value),
                ("Onze-Lieve-Vrouwetoren", Some(98.0))
            );
            assert!((tower.lat - 52.15517).abs() < 3e-5 && (tower.lon - 5.38720).abs() < 3e-5);
        };
        let whole = std::fs::read(&path).unwrap();
        check(&parse_features(FeatureFormat::GeoPackage, &whole, None).unwrap());
        // As QGIS leaves it: the changes are kept beside it, and that file is not here.
        let mut beside = whole.clone();
        beside[JOURNAL].copy_from_slice(&JOURNAL_BESIDE);
        check(&parse_features(FeatureFormat::GeoPackage, &beside, None).unwrap());
        let loaded = vector::load(
            path.to_str().unwrap().to_owned(),
            FeatureFormat::GeoPackage,
            None,
        );
        check(&pollster_block(loaded).unwrap());
        for length in (0..whole.len()).step_by(997) {
            let _ = parse_features(FeatureFormat::GeoPackage, &whole[..length], None);
        }
        std::fs::remove_dir_all(folder).unwrap();
    }

    fn pollster_block<T>(future: impl Future<Output = T>) -> T {
        tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(future)
    }

    #[test]
    fn arcs_become_lines_on_their_circle() {
        let half = arcs(&[(1001.0, 0.0), (1000.0, 1.0), (999.0, 0.0)]);
        assert_eq!(half.len(), 17);
        assert!(
            half.iter()
                .all(|&(x, y)| { ((x - 1000.0).hypot(y) - 1.0).abs() < 1e-9 && y > -1e-9 })
        );
        // Below, the other way round, and the whole circle.
        let below = arcs(&[(1.0, 0.0), (0.0, -1.0), (-1.0, 0.0)]);
        assert!(below.iter().all(|&(_, y)| y < 1e-9));
        let whole = arcs(&[(1.0, 0.0), (-1.0, 0.0), (1.0, 0.0)]);
        assert!(whole.iter().any(|&(_, y)| y > 0.9) && whole.iter().any(|&(_, y)| y < -0.9));
        assert_eq!(arcs(&[(0.0, 0.0), (1.0, 1.0), (2.0, 2.0)]).len(), 3);
    }
}
