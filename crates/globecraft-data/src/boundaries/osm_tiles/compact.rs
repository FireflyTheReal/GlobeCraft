//! What GlobeCraft keeps of an OpenMapTiles tile, and how it is stored on disk.
//!
//! A downloaded tile is a whole basemap tile (roads, buildings, land use); only its land
//! border lines, the sea's outline (coast) and place names are kept. Lines are cut at the tile's edge, so edge
//! points of neighbouring tiles coincide, and stored with their raw `admin_level` and
//! disputed flags, so a later change in how levels are drawn needs no new download.
//! Coordinates are integer tile units, stored as zig-zag varint deltas.
use super::mvt::{self, GeomType, Reader, Value};
use globecraft_core::language::Lang;

/// Tile units across a tile in this format (OpenMapTiles' usual extent).
pub(super) const EXTENT: i32 = 4096;
/// Bumped when the stored layout changes; rows of other versions are ignored.
/// 4: coast lines; state names keep their class on disk.
/// 9: names in every language of the interface, never in letters its readers cannot read.
pub(super) const FORMAT_VERSION: u8 = 9;
/// How close to a tile's edge (tile units, of `EXTENT`) a coast segment along it is
/// taken as the edge: the polygon's cut, not the coast.
const EDGE_SLACK_UNITS: i32 = 2;
/// `FilteredLine::level` of a coast line: the outline of the `water` layer's ocean,
/// without the tile's edges. Administrative levels start at 1.
pub(super) const COAST_LEVEL: u8 = 0;

/// `FilteredLine::flags`: OpenMapTiles marks the line `disputed=1`.
pub(super) const DISPUTED: u8 = 1;
/// `FilteredLine::flags`: the line belongs to a claim (`claimed_by` is set).
pub(super) const CLAIM: u8 = 2;
/// `FilteredLine::flags`: the line is part of a country's actual border (OpenMapTiles
/// names the countries either side, `adm0_l`/`adm0_r`). OpenMapTiles merges each
/// OpenStreetMap way into one feature, so the line where a disputed border actually
/// runs carries `claimed_by` too; this flag tells it from a claim-only line.
pub(super) const COUNTRY_EDGE: u8 = 4;

/// Place kinds kept from the `place` layer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PlaceClass {
    City,
    Town,
    Village,
    Hamlet,
    Island,
    /// States and provinces.
    State,
    Suburb,
    /// Quarters and neighbourhoods.
    Neighbourhood,
    /// Named localities and isolated dwellings.
    Locality,
}

impl PlaceClass {
    /// In the order of their codes in the compact format: new classes go at the end.
    const ALL: [Self; 9] = [
        Self::City,
        Self::Town,
        Self::Village,
        Self::Hamlet,
        Self::Island,
        Self::State,
        Self::Suburb,
        Self::Neighbourhood,
        Self::Locality,
    ];
    fn parse(class: &str) -> Option<Self> {
        Some(match class {
            "city" => Self::City,
            "town" => Self::Town,
            "village" => Self::Village,
            "hamlet" => Self::Hamlet,
            "island" => Self::Island,
            "state" | "province" => Self::State,
            "suburb" => Self::Suburb,
            "quarter" | "neighbourhood" => Self::Neighbourhood,
            "locality" | "isolated_dwelling" => Self::Locality,
            _ => return None,
        })
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct FilteredLine {
    /// OpenStreetMap `admin_level`: the lowest level this line bounds.
    pub(super) level: u8,
    pub(super) flags: u8,
    /// Tile units, 0..=`EXTENT` (cut at the tile's edge).
    pub(super) points: Vec<(i32, i32)>,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct FilteredPlace {
    pub(super) class: PlaceClass,
    /// Tile units, inside the tile.
    pub(super) x: i32,
    pub(super) y: i32,
    /// OpenMapTiles' importance rank (1 most important; 0 when absent).
    pub(super) rank: u8,
    pub(super) name: String,
    pub(super) name_en: Option<String>,
    pub(super) name_pt: Option<String>,
    pub(super) name_de: Option<String>,
    pub(super) name_es: Option<String>,
    pub(super) name_fr: Option<String>,
    pub(super) name_ja: Option<String>,
}

/// The kept part of one tile.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Filtered {
    pub(super) lines: Vec<FilteredLine>,
    pub(super) places: Vec<FilteredPlace>,
}

impl Filtered {
    /// Keeps the land borders and places of a vector tile. `None` when it is malformed.
    pub(crate) fn from_mvt(bytes: &[u8]) -> Option<Self> {
        let layers = mvt::decode(bytes, |name| {
            name == "boundary" || name == "place" || name == "water"
        })?;
        let mut out = Self::default();
        for layer in &layers {
            let scale = f64::from(EXTENT) / f64::from(layer.extent.max(1));
            for feature in &layer.features {
                let number = |tag: &str| layer.tag(feature, tag).and_then(Value::as_number);
                let text = |tag: &str| {
                    layer
                        .tag(feature, tag)
                        .and_then(Value::as_text)
                        .filter(|t| !t.trim().is_empty())
                };
                match (layer.name.as_str(), feature.kind) {
                    ("boundary", GeomType::Line) => {
                        if number("maritime").unwrap_or(0.0) != 0.0 {
                            continue;
                        }
                        let Some(level) = number("admin_level")
                            .filter(|l| (1.0..=15.0).contains(l))
                            .map(|l| l as u8)
                        else {
                            continue;
                        };
                        let mut flags = 0;
                        if number("disputed").unwrap_or(0.0) != 0.0 {
                            flags |= DISPUTED;
                        }
                        if text("claimed_by").is_some() {
                            flags |= CLAIM;
                        }
                        if text("adm0_l").is_some() || text("adm0_r").is_some() {
                            flags |= COUNTRY_EDGE;
                        }
                        for part in &feature.parts {
                            let scaled: Vec<(f64, f64)> =
                                part.iter().map(|&(x, y)| (x * scale, y * scale)).collect();
                            for clipped in clip_to_tile(&scaled) {
                                out.lines.push(FilteredLine {
                                    level,
                                    flags,
                                    points: clipped,
                                });
                            }
                        }
                    }
                    ("water", GeomType::Polygon) if text("class") == Some("ocean") => {
                        for ring in &feature.parts {
                            let scaled: Vec<(f64, f64)> =
                                ring.iter().map(|&(x, y)| (x * scale, y * scale)).collect();
                            for clipped in clip_to_tile(&scaled) {
                                for points in without_tile_edges(clipped) {
                                    out.lines.push(FilteredLine {
                                        level: COAST_LEVEL,
                                        flags: 0,
                                        points,
                                    });
                                }
                            }
                        }
                    }
                    ("place", GeomType::Point) => {
                        let (Some(class), Some(name)) =
                            (text("class").and_then(PlaceClass::parse), text("name"))
                        else {
                            continue;
                        };
                        // English, else OpenMapTiles' international (usually Latin)
                        // spelling, so a name in another script has a readable form.
                        let name_en = text("name:en")
                            .or_else(|| text("name_en"))
                            .or_else(|| text("name_int"))
                            .or_else(|| text("name:latin"));
                        for part in &feature.parts {
                            let Some(&(px, py)) = part.first() else {
                                continue;
                            };
                            let (x, y) = ((px * scale).round() as i32, (py * scale).round() as i32);
                            // Points in the tile's buffer belong to the neighbour.
                            if !(0..EXTENT).contains(&x) || !(0..EXTENT).contains(&y) {
                                continue;
                            }
                            out.places.push(FilteredPlace {
                                class,
                                x,
                                y,
                                rank: number("rank").map_or(0, |r| r.clamp(0.0, 255.0) as u8),
                                name: name.to_owned(),
                                name_en: name_en.filter(|en| *en != name).map(str::to_owned),
                                name_pt: text("name:pt").map(str::to_owned),
                                name_de: crate::map_names::own(Lang::De, text).map(str::to_owned),
                                name_es: crate::map_names::own(Lang::Es, text).map(str::to_owned),
                                name_fr: crate::map_names::own(Lang::Fr, text).map(str::to_owned),
                                name_ja: crate::map_names::own(Lang::Ja, text).map(str::to_owned),
                            });
                        }
                    }
                    _ => {}
                }
            }
        }
        Some(out)
    }

    /// Vertices held, for the memory budget.
    pub(super) fn points(&self) -> usize {
        self.lines.iter().map(|l| l.points.len()).sum::<usize>() + self.places.len()
    }

    pub(crate) fn encode(&self) -> Vec<u8> {
        let mut out = vec![FORMAT_VERSION];
        varint(self.lines.len() as u64, &mut out);
        for line in &self.lines {
            out.push(line.level);
            out.push(line.flags);
            varint(line.points.len() as u64, &mut out);
            let mut last = (0, 0);
            for &(x, y) in &line.points {
                varint(zigzag(x - last.0), &mut out);
                varint(zigzag(y - last.1), &mut out);
                last = (x, y);
            }
        }
        varint(self.places.len() as u64, &mut out);
        for place in &self.places {
            let class = PlaceClass::ALL.iter().position(|c| *c == place.class);
            out.push(class.unwrap_or(0) as u8);
            varint(zigzag(place.x), &mut out);
            varint(zigzag(place.y), &mut out);
            out.push(place.rank);
            text(&place.name, &mut out);
            for optional in [
                &place.name_en,
                &place.name_pt,
                &place.name_de,
                &place.name_es,
                &place.name_fr,
                &place.name_ja,
            ] {
                match optional {
                    Some(name) => {
                        out.push(1);
                        text(name, &mut out);
                    }
                    None => out.push(0),
                }
            }
        }
        out
    }

    /// `None` for data of another format version or damaged data.
    pub(crate) fn decode(bytes: &[u8]) -> Option<Self> {
        let (&version, rest) = bytes.split_first()?;
        if version != FORMAT_VERSION {
            return None;
        }
        let mut r = Reader::new(rest);
        let count = |r: &mut Reader<'_>| usize::try_from(r.varint()?).ok();
        let byte = |r: &mut Reader<'_>| r.take(1).map(|b| b[0]);
        // Everything kept of a tile lies in it (lines are cut at its edge), so a
        // coordinate elsewhere is damage; refusing it also keeps the sums below, and
        // the differences `encode` writes, from overflowing.
        let inside = |value: i32| (0..=EXTENT).contains(&value).then_some(value);
        let step = |r: &mut Reader<'_>, from: i32| {
            from.checked_add(unzigzag(r.varint()?)).and_then(inside)
        };
        let mut out = Self::default();
        let lines = count(&mut r)?;
        for _ in 0..lines {
            let (level, flags) = (byte(&mut r)?, byte(&mut r)?);
            let n = count(&mut r)?;
            // A corrupt count must not allocate gigabytes.
            let mut points = Vec::with_capacity(n.min(rest.len()));
            let mut last = (0, 0);
            for _ in 0..n {
                last = (step(&mut r, last.0)?, step(&mut r, last.1)?);
                points.push(last);
            }
            out.lines.push(FilteredLine {
                level,
                flags,
                points,
            });
        }
        let places = count(&mut r)?;
        for _ in 0..places {
            let class = *PlaceClass::ALL.get(usize::from(byte(&mut r)?))?;
            let (x, y) = (step(&mut r, 0)?, step(&mut r, 0)?);
            let rank = byte(&mut r)?;
            let read_text =
                |r: &mut Reader<'_>| Some(String::from_utf8_lossy(r.bytes()?).into_owned());
            let name = read_text(&mut r)?;
            let mut optional = || -> Option<Option<String>> {
                match byte(&mut r)? {
                    0 => Some(None),
                    _ => Some(Some(read_text(&mut r)?)),
                }
            };
            let (name_en, name_pt) = (optional()?, optional()?);
            let (name_de, name_es) = (optional()?, optional()?);
            let (name_fr, name_ja) = (optional()?, optional()?);
            out.places.push(FilteredPlace {
                class,
                x,
                y,
                rank,
                name,
                name_en,
                name_pt,
                name_de,
                name_es,
                name_fr,
                name_ja,
            });
        }
        r.done().then_some(out)
    }
}

fn varint(mut value: u64, out: &mut Vec<u8>) {
    loop {
        let byte = (value & 0x7f) as u8;
        value >>= 7;
        if value == 0 {
            out.push(byte);
            return;
        }
        out.push(byte | 0x80);
    }
}
fn zigzag(value: i32) -> u64 {
    u64::from(((value << 1) ^ (value >> 31)) as u32)
}
fn unzigzag(value: u64) -> i32 {
    let value = value as u32;
    ((value >> 1) as i32) ^ -((value & 1) as i32)
}
fn text(value: &str, out: &mut Vec<u8>) {
    varint(value.len() as u64, out);
    out.extend_from_slice(value.as_bytes());
}

/// The parts of a polyline (tile units) inside the tile, rounded to whole units. Cut
/// points lie exactly on the edge (0 or `EXTENT`), so a line crossing into the next
/// tile ends where that tile's copy starts (up to the tiles' separate simplification).
/// Splits a clipped ring outline where it runs along the tile's edge: there the
/// polygon was cut, not the coast. Within `EDGE_SLACK_UNITS` of it counts: the world
/// tile's ocean is cut at the antimeridian one unit inside its edge, which was drawn
/// as a coast from Antarctica past New Zealand (Julien's recording, 2026-12-02). Also
/// run on stored tiles as they are read (`TileContent::from_filtered`).
pub(super) fn without_tile_edges(points: Vec<(i32, i32)>) -> Vec<Vec<(i32, i32)>> {
    let near = |v: i32| v <= EDGE_SLACK_UNITS || v >= EXTENT - EDGE_SLACK_UNITS;
    let on_edge = |a: (i32, i32), b: (i32, i32)| {
        (near(a.0) && near(b.0) && (a.0 - b.0).abs() <= EDGE_SLACK_UNITS)
            || (near(a.1) && near(b.1) && (a.1 - b.1).abs() <= EDGE_SLACK_UNITS)
    };
    let mut runs: Vec<Vec<(i32, i32)>> = Vec::new();
    let mut run: Vec<(i32, i32)> = Vec::new();
    for pair in points.windows(2) {
        if on_edge(pair[0], pair[1]) {
            if run.len() >= 2 {
                runs.push(std::mem::take(&mut run));
            }
            run.clear();
            continue;
        }
        if run.is_empty() {
            run.push(pair[0]);
        }
        run.push(pair[1]);
    }
    if run.len() >= 2 {
        runs.push(run);
    }
    runs
}

fn clip_to_tile(line: &[(f64, f64)]) -> Vec<Vec<(i32, i32)>> {
    let max = f64::from(EXTENT);
    let bounds = crate::tile_grid::TileBounds {
        south: 0.0,
        north: max,
        west: 0.0,
        east: max,
    };
    // `clip` works on (lat, lon); tile units are (x, y), so swap in and out.
    let swapped: Vec<(f64, f64)> = line.iter().map(|&(x, y)| (y, x)).collect();
    crate::tile_grid::clip(&swapped, bounds)
        .into_iter()
        .map(|part| {
            let mut points: Vec<(i32, i32)> = part
                .into_iter()
                .map(|(y, x)| (x.round() as i32, y.round() as i32))
                .collect();
            points.dedup();
            points
        })
        .filter(|points| points.len() >= 2)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::super::mvt::encode::{TestFeature, TestValue, layer, tile};
    use super::*;

    fn sample() -> Vec<u8> {
        let line = |level: i64, maritime: i64, extra: Vec<(&'static str, TestValue<'static>)>| {
            let mut tags = vec![
                ("admin_level", TestValue::Int(level)),
                ("maritime", TestValue::Int(maritime)),
            ];
            tags.extend(extra);
            TestFeature {
                tags,
                kind: 2,
                parts: vec![vec![(-100, 1000), (2048, 1000), (5000, 1000)]],
            }
        };
        tile(&[
            layer(
                "boundary",
                4096,
                &[
                    line(2, 0, vec![("adm0_l", TestValue::Text("Germany"))]),
                    line(8, 0, vec![]),
                    line(2, 1, vec![]),
                    line(
                        2,
                        0,
                        vec![
                            ("disputed", TestValue::Int(1)),
                            ("claimed_by", TestValue::Text("CN")),
                        ],
                    ),
                ],
            ),
            layer(
                "place",
                4096,
                &[
                    TestFeature {
                        tags: vec![
                            ("class", TestValue::Text("island")),
                            ("name", TestValue::Text("Fais")),
                        ],
                        kind: 1,
                        parts: vec![vec![(1000, 1000)]],
                    },
                    TestFeature {
                        tags: vec![
                            ("class", TestValue::Text("town")),
                            ("name", TestValue::Text("München")),
                            ("name:en", TestValue::Text("Munich")),
                            ("name:pt", TestValue::Text("Munique")),
                            ("name:de", TestValue::Text("München")),
                            ("name:es", TestValue::Text("Múnich")),
                            ("name:fr", TestValue::Text("Munich (Bavière)")),
                            ("name:ja", TestValue::Text("ミュンヘン")),
                        ],
                        kind: 1,
                        parts: vec![vec![(10, 4000)]],
                    },
                    TestFeature {
                        tags: vec![
                            ("class", TestValue::Text("village")),
                            ("name", TestValue::Text("Outside")),
                        ],
                        kind: 1,
                        parts: vec![vec![(-20, 1000)]],
                    },
                    TestFeature {
                        tags: vec![
                            ("class", TestValue::Text("continent")),
                            ("name", TestValue::Text("Not kept")),
                        ],
                        kind: 1,
                        parts: vec![vec![(20, 1000)]],
                    },
                ],
            ),
        ])
    }

    #[test]
    fn keeps_land_borders_with_levels_and_flags_cut_at_the_edge() {
        let filtered = Filtered::from_mvt(&sample()).unwrap();
        let summary: Vec<(u8, u8)> = filtered.lines.iter().map(|l| (l.level, l.flags)).collect();
        assert_eq!(
            summary,
            vec![(2, COUNTRY_EDGE), (8, 0), (2, DISPUTED | CLAIM)]
        );
        assert_eq!(
            filtered.lines[0].points,
            vec![(0, 1000), (2048, 1000), (EXTENT, 1000)]
        );
        let names: Vec<&str> = filtered.places.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, ["Fais", "München"]);
        assert_eq!(filtered.places[1].name_en.as_deref(), Some("Munich"));
        assert_eq!(filtered.places[1].name_de.as_deref(), Some("München"));
        assert_eq!(filtered.places[1].name_es.as_deref(), Some("Múnich"));
        assert_eq!(filtered.places[1].name_ja.as_deref(), Some("ミュンヘン"));
        assert_eq!(
            filtered.places[1].name_fr.as_deref(),
            Some("Munich (Bavière)")
        );
        assert_eq!(filtered.places[1].name_pt.as_deref(), Some("Munique"));
    }

    #[test]
    fn keeps_the_ocean_outline_without_the_tile_edges_and_state_names_survive_the_disk() {
        let polygon = |class: &'static str, ring: Vec<(i32, i32)>| TestFeature {
            tags: vec![("class", TestValue::Text(class))],
            kind: 3,
            parts: vec![ring],
        };
        let raw = tile(&[
            layer(
                "water",
                4096,
                &[
                    // Runs out of the tile: only the two sides inside are coast.
                    polygon(
                        "ocean",
                        vec![(2000, 5000), (2000, 2000), (5000, 2000), (5000, 5000)],
                    ),
                    // Two sides lie on the tile's edge: cut there.
                    polygon("ocean", vec![(0, 0), (1000, 0), (1000, 1000), (0, 1000)]),
                    polygon("lake", vec![(100, 100), (200, 100), (200, 200)]),
                ],
            ),
            layer(
                "place",
                4096,
                &[TestFeature {
                    tags: vec![
                        ("class", TestValue::Text("state")),
                        ("name", TestValue::Text("Bayern")),
                    ],
                    kind: 1,
                    parts: vec![vec![(500, 500)]],
                }],
            ),
        ]);
        let filtered = Filtered::from_mvt(&raw).unwrap();
        let coasts: Vec<&Vec<(i32, i32)>> = filtered
            .lines
            .iter()
            .filter(|l| l.level == COAST_LEVEL)
            .map(|l| &l.points)
            .collect();
        assert_eq!(
            coasts,
            [
                &vec![(2000, EXTENT), (2000, 2000), (EXTENT, 2000)],
                &vec![(1000, 0), (1000, 1000), (0, 1000)],
            ]
        );
        let restored = Filtered::decode(&filtered.encode()).unwrap();
        assert_eq!(restored.places[0].class, PlaceClass::State);
    }

    /// The world tile's ocean is cut at the antimeridian a unit inside the tile's edge
    /// (OpenMapTiles, zoom 0: (1, 4054) → (0, 2239)): that seam is no coast.
    #[test]
    fn an_ocean_cut_just_inside_the_tile_edge_is_no_coast() {
        let ring = vec![(1, 4054), (0, 2239), (300, 2000), (600, 2400)];
        assert_eq!(
            without_tile_edges(ring),
            [vec![(0, 2239), (300, 2000), (600, 2400)]]
        );
        // A coast that only touches the edge stays whole.
        let coast = vec![(0, 100), (40, 900), (1, 1700)];
        assert_eq!(without_tile_edges(coast.clone()), [coast]);
    }

    /// The close-up place set's classes are kept, and survive the cache format, after
    /// the classes stored before them.
    #[test]
    fn close_up_place_classes_are_kept() {
        assert_eq!(PlaceClass::parse("suburb"), Some(PlaceClass::Suburb));
        assert_eq!(
            PlaceClass::parse("quarter"),
            Some(PlaceClass::Neighbourhood)
        );
        assert_eq!(
            PlaceClass::parse("neighbourhood"),
            Some(PlaceClass::Neighbourhood)
        );
        assert_eq!(
            PlaceClass::parse("isolated_dwelling"),
            Some(PlaceClass::Locality)
        );
        assert_eq!(PlaceClass::parse("continent"), None);
        assert_eq!(
            PlaceClass::ALL[5],
            PlaceClass::State,
            "cached codes keep their meaning"
        );
    }

    #[test]
    fn the_cache_format_round_trips_and_is_much_smaller() {
        let raw = sample();
        let filtered = Filtered::from_mvt(&raw).unwrap();
        let encoded = filtered.encode();
        assert_eq!(Filtered::decode(&encoded), Some(filtered));
        assert!(
            encoded.len() < raw.len() / 2,
            "{} vs {}",
            encoded.len(),
            raw.len()
        );
        // Damaged, truncated or foreign data is rejected, never a panic.
        for cut in 0..encoded.len() {
            assert!(Filtered::decode(&encoded[..cut]).is_none());
        }
        let mut other = encoded.clone();
        other[0] = FORMAT_VERSION + 1;
        assert!(Filtered::decode(&other).is_none());
    }

    /// Found by the `compact_tile` fuzz target: coordinates are stored as differences,
    /// and a damaged row's sums overflowed.
    #[test]
    fn stored_coordinates_outside_the_tile_are_damage() {
        // One line of two points: (4096, 0), then `dx` further east.
        let line = |dx: i32| {
            let mut bytes = vec![FORMAT_VERSION];
            varint(1, &mut bytes);
            bytes.extend([2, 0]);
            varint(2, &mut bytes);
            for delta in [EXTENT, 0, dx, 0] {
                varint(zigzag(delta), &mut bytes);
            }
            varint(0, &mut bytes);
            bytes
        };
        let on_the_edge = Filtered::decode(&line(0)).unwrap();
        assert_eq!(on_the_edge.lines[0].points, [(EXTENT, 0), (EXTENT, 0)]);
        assert_eq!(Filtered::decode(&on_the_edge.encode()), Some(on_the_edge));
        assert!(Filtered::decode(&line(-EXTENT)).is_some());
        assert_eq!(Filtered::decode(&line(1)), None);
        assert_eq!(Filtered::decode(&line(-EXTENT - 1)), None);
        assert_eq!(Filtered::decode(&line(i32::MAX)), None);
        assert_eq!(Filtered::decode(&line(i32::MIN)), None);
    }

    #[test]
    fn damaged_tiles_are_refused_without_panicking() {
        let raw = sample();
        let encoded = Filtered::from_mvt(&raw).unwrap().encode();
        let mut inputs = crate::test_inputs::Inputs::new(12);
        for _ in 0..20_000 {
            let _ = Filtered::decode(&inputs.mutate(&encoded));
            let _ = Filtered::from_mvt(&inputs.mutate(&raw));
        }
    }
}
