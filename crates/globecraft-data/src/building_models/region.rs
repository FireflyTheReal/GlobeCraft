//! The national models' files a place needs, for an offline region
//! (`tiles::packs::models`): each source's tilesets there and the contents of every level
//! of detail, so the view shows the same buildings from them as from the servers.
use super::disk::{Files, Order};
use super::tileset::{Content, Tileset};
use super::{SOURCES, plateau, read_root, read_tileset};
use std::collections::HashMap;

/// A place: west, south, east and north (degrees).
pub(crate) type Place = [f64; 4];

/// Tilesets within tilesets deeper than this are a broken file.
const MAX_NESTING: usize = 16;

/// The roots with buildings in `place`: source and root.
fn roots(place: Place) -> impl Iterator<Item = (usize, usize)> {
    SOURCES.iter().enumerate().flat_map(move |(source, spec)| {
        let covered = spec.coverage.iter().any(|&covered| meet(place, covered));
        let near = move |&root: &usize| covered && plateau::meets(spec, root, place);
        (0..spec.roots.len())
            .filter(near)
            .map(move |root| (source, root))
    })
}

/// Whether any model may have buildings in `place`.
pub(crate) fn any(place: Place) -> bool {
    roots(place).next().is_some()
}

/// The sources that may have buildings in `place`.
pub(super) fn sources(place: Place) -> std::collections::BTreeSet<usize> {
    roots(place).map(|(source, _)| source).collect()
}

fn meet(a: Place, b: Place) -> bool {
    a[0] <= b[2] && a[2] >= b[0] && a[1] <= b[3] && a[3] >= b[1]
}

/// A content of `place`: its address, and how far it lies from the place's middle
/// (degrees): nearest first, a stopped download has the middle whole.
#[derive(Debug, PartialEq)]
pub(crate) struct Wanted {
    pub(crate) source: usize,
    pub(crate) address: String,
    distance: f64,
}

/// The contents in `place`, nearest its middle first. Reads (and so keeps) the tilesets
/// through `files`; a tileset that fails is left out and counted.
pub(crate) async fn contents(place: Place, files: &Files) -> (Vec<Wanted>, usize) {
    let (mut wanted, mut failed) = (Vec::new(), 0);
    let mut lod2: HashMap<usize, Tileset> = HashMap::new();
    for (source, root) in roots(place) {
        let spec = &SOURCES[source];
        // Without photographs: PLATEAU's take many times the room.
        let mut tileset = match read_root(files, source, spec.roots[root].to_owned()).await {
            Ok(tileset) => tileset,
            Err(error) => {
                crate::log_line!("Offline region: {}: {error}", spec.code);
                failed += 1;
                continue;
            }
        };
        if let Some(lod2) = plateau::lod2_of(spec, root).and_then(|pair| lod2.get(&pair)) {
            plateau::lod1_fill(&mut tileset, lod2);
        }
        let mut nested = walk(&tileset, 0, source, place, &mut wanted);
        if spec.code == plateau::CODE {
            lod2.insert(root, tileset);
        }
        let mut depth = 0;
        while !nested.is_empty() && depth < MAX_NESTING {
            depth += 1;
            for (address, frame, adds) in std::mem::take(&mut nested) {
                match read_tileset(files, address, frame, adds, Order::DiskFirst).await {
                    Ok(tileset) => {
                        nested.extend(walk(&tileset, 0, source, place, &mut wanted));
                    }
                    Err(error) => {
                        crate::log_line!("Offline region: {}: {error}", spec.code);
                        failed += 1;
                    }
                }
            }
        }
    }
    wanted.sort_by(|a, b| a.distance.total_cmp(&b.distance));
    (wanted, failed)
}

/// Lists the contents of `tileset` from tile `from` down that lie in `place`, and returns
/// the tilesets there still to be read, with the frame and refinement each hangs under.
fn walk(
    tileset: &Tileset,
    from: usize,
    source: usize,
    place: Place,
    wanted: &mut Vec<Wanted>,
) -> Vec<(String, glam::DMat4, bool)> {
    let middle = [0.5 * (place[0] + place[2]), 0.5 * (place[1] + place[3])];
    let (mut nested, mut stack) = (Vec::new(), Vec::new());
    stack.extend((from < tileset.tiles.len()).then_some(from));
    while let Some(index) = stack.pop() {
        let tile = &tileset.tiles[index];
        let region = &tile.region;
        if !meet(
            place,
            [region.west, region.south, region.east, region.north],
        ) {
            continue;
        }
        stack.extend(&tile.children);
        match &tile.content {
            Content::Model(address) => {
                let shrink = middle[1].to_radians().cos();
                let east = middle[0] - middle[0].clamp(region.west, region.east);
                let north = middle[1] - middle[1].clamp(region.south, region.north);
                wanted.push(Wanted {
                    source,
                    address: address.clone(),
                    distance: (east * shrink).hypot(north),
                });
            }
            Content::Tileset(address) => {
                nested.push((address.clone(), tile.transform, tile.adds));
            }
            Content::None => {}
        }
    }
    nested
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    #[test]
    fn only_countries_with_models_have_any() {
        let round = |lat: f64, lon: f64| [lon - 0.05, lat - 0.05, lon + 0.05, lat + 0.05];
        for (lat, lon, code) in [
            (50.73, 7.1, "models_basemap_de"),
            (47.27, 10.2, "models_basemap_de"),
            (47.377, 8.54, "models_swisstopo"),
            (50.85, 5.69, "models_3dbag"),
            (53.22, 6.57, "models_3dbag"),
            (59.44, 24.75, "models_estonia"),
        ] {
            let sources = super::super::sources_in(round(lat, lon));
            let codes: Vec<&str> = sources.iter().map(|source| source.code).collect();
            assert!(codes.contains(&code), "{code}: {codes:?}");
        }
        assert_eq!(super::super::sources_in(round(50.73, 7.1)).len(), 1);
        assert_eq!(super::super::sources_in(round(47.377, 8.54)).len(), 1);
        assert!(!any(round(48.85, 2.35)) && !any(round(-23.5, -46.6)));
        // Japan, but no city of PLATEAU's near.
        assert!(!any(round(39.0, 134.5)));
    }

    #[tokio::test]
    async fn a_place_wants_every_level_there_through_nested_tilesets() {
        // Bonn's middle in one leaf; another leaf 50 km east; the coarse tile over both;
        // the near leaf's finer tiles in a tileset of their own.
        let tile = |west: f64, east: f64, uri: &str, children: &str| {
            let rad = |deg: f64| deg.to_radians();
            format!(
                r#"{{"boundingVolume":{{"region":[{},{},{},{},0,30]}},"geometricError":9,"content":{{"uri":"{uri}"}},"children":[{children}]}}"#,
                rad(west),
                rad(50.7),
                rad(east),
                rad(50.8)
            )
        };
        let leaves = format!(
            "{},{}",
            tile(7.05, 7.15, "near/tileset.json", ""),
            tile(7.8, 7.9, "far.glb", "")
        );
        let root = format!(r#"{{"root":{}}}"#, tile(7.0, 8.0, "coarse.glb", &leaves));
        let near = format!(r#"{{"root":{}}}"#, tile(7.05, 7.12, "a.glb", ""));
        let files: Files = Arc::new(move |address, _| {
            let answer = if address.ends_with("near/tileset.json") {
                Ok(near.clone().into_bytes())
            } else if address.contains("gdz_basemapde") {
                Ok(root.clone().into_bytes())
            } else {
                Err(crate::Error::msg("not there"))
            };
            Box::pin(async move { answer })
        });
        let (wanted, failed) = contents([7.08, 50.72, 7.12, 50.74], &files).await;
        let names: Vec<&str> = wanted
            .iter()
            .map(|wanted| wanted.address.rsplit('/').next().unwrap())
            .collect();
        assert_eq!(
            (names.as_slice(), failed),
            (&["coarse.glb", "a.glb"][..], 0)
        );
    }

    /// What places take (network): the models' files and a sample's average size.
    #[tokio::test]
    #[ignore = "live: lists the national models' files round cities"]
    async fn live_sizes_of_places() {
        const SAMPLE: usize = 24;
        for (name, lat, lon, radius_km) in [
            ("Bonn", 50.73, 7.1, 5.0),
            ("Berlin", 52.52, 13.4, 15.0),
            ("Allgäu", 47.7, 10.3, 15.0),
            ("Delft", 52.01, 4.36, 5.0),
            ("Amsterdam", 52.37, 4.9, 15.0),
            ("Zurich", 47.377, 8.54, 5.0),
            ("Zurich", 47.377, 8.54, 15.0),
            ("Minato", 35.66, 139.745, 5.0),
            ("Tokyo", 35.68, 139.7, 15.0),
            ("Obihiro", 42.92, 143.2, 10.0),
            ("Tallinn", 59.437, 24.745, 15.0),
        ] {
            let half = radius_km / 111.2;
            let wide = half / f64::to_radians(lat).cos();
            let place = [lon - wide, lat - half, lon + wide, lat + half];
            let read = Arc::new(std::sync::Mutex::new((0usize, 0usize)));
            let count = read.clone();
            let files: Files = Arc::new(move |address, _| {
                let count = count.clone();
                Box::pin(async move {
                    let bytes = super::super::fetch(&address).await?;
                    let mut count = count.lock().unwrap();
                    *count = (count.0 + 1, count.1 + bytes.len());
                    Ok(bytes)
                })
            });
            let started = std::time::Instant::now();
            let (wanted, failed) = contents(place, &files).await;
            let tilesets = *read.lock().unwrap();
            let took = started.elapsed();
            let mut sizes = Vec::new();
            for wanted in wanted.iter().step_by(wanted.len().div_ceil(SAMPLE).max(1)) {
                if let Ok(bytes) = super::super::fetch(&wanted.address).await {
                    sizes.push(bytes.len());
                }
            }
            let average = sizes.iter().sum::<usize>() / sizes.len().max(1);
            let total_mb = average as f64 * wanted.len() as f64 / 1e6;
            println!(
                "{name} {radius_km} km: {} files of {average} bytes, {total_mb:.0} MB, {:.2} MB/km²; {} tilesets, {:.1} MB in {took:.1?}; {failed} failed; {:?}",
                wanted.len(),
                total_mb / (4.0 * radius_km * radius_km),
                tilesets.0,
                tilesets.1 as f64 / 1e6,
                wanted
                    .iter()
                    .map(|w| SOURCES[w.source].code)
                    .collect::<std::collections::BTreeSet<_>>(),
            );
        }
    }
}
