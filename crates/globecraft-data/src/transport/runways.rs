//! Where one can take off (`camera.fly` from a runway). Close to the ground the map loads
//! only the tiles nearby, so the runways of the airports around are read from coarser
//! tiles. Tiles cut a runway at their edges: its pieces are put together again.
use super::{LineKind, TransportSnapshot, TransportTiles};
use globecraft_core::METERS_PER_KM;
use globecraft_core::earth_model::EarthModel;

/// A runway's middle lies at most this far away, and it is at least this long (km).
const WITHIN_KM: f64 = 20.0;
const LEAST_KM: f64 = 0.6;
/// Pieces belong together when their ends are this close (m) and they point the same way
/// but for this (degrees).
const TOUCH_M: f64 = 40.0;
const SAME_WAY_DEG: f64 = 5.0;
/// Runways are in the tiles from zoom 10 on: the view from here takes those, for
/// `WITHIN_KM` around.
const LOOK_FROM_KM: f64 = 30.0;

/// Both ends, in latitude and longitude.
pub type Runway = [(f64, f64); 2];

impl TransportTiles {
    /// Loads the tiles with the runways around a place, while `around` is given.
    pub fn look_for_runways(
        &mut self,
        runtime: &crate::runtime::ServiceRuntime,
        around: Option<(f64, f64)>,
        repaint: impl Fn() + Send + Sync + Clone + 'static,
    ) {
        let (latitude, longitude) = around.unwrap_or_default();
        self.layer.update_from(
            runtime,
            around.is_some(),
            look_from(latitude, longitude),
            super::SPEC.min_zoom,
            repaint,
        );
    }
}

fn look_from(latitude: f64, longitude: f64) -> crate::ViewQuery {
    crate::ViewQuery {
        latitude,
        longitude,
        altitude_km: LOOK_FROM_KM,
        tilt_deg: 0.0,
        heading_deg: 0.0,
    }
}

/// The nearest runway around `from` in the loaded tiles.
pub fn nearest(tiles: &TransportSnapshot, from: (f64, f64), model: EarthModel) -> Option<Runway> {
    let middle = |[a, b]: Runway| ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0);
    let pieces = (tiles.tiles.iter())
        .flat_map(|tile| &tile.lines)
        .filter(|line| line.kind == LineKind::Runway)
        .filter_map(|line| Some([*line.points.first()?, *line.points.last()?]))
        .filter(|&piece| model.distance_km(from, middle(piece)) <= WITHIN_KM)
        .collect();
    joined(pieces, model)
        .into_iter()
        .filter(|&[a, b]| model.distance_km(a, b) >= LEAST_KM)
        .min_by(|&a, &b| {
            let away = |runway| model.distance_km(from, middle(runway));
            away(a).total_cmp(&away(b))
        })
}

fn joined(mut pieces: Vec<Runway>, model: EarthModel) -> Vec<Runway> {
    let mut whole = Vec::new();
    while let Some(mut runway) = pieces.pop() {
        while let Some((index, longer)) = pieces
            .iter()
            .enumerate()
            .find_map(|(index, &piece)| Some((index, together(runway, piece, model)?)))
        {
            pieces.swap_remove(index);
            runway = longer;
        }
        whole.push(runway);
    }
    whole
}

/// Two pieces as one, when one goes on where the other ends.
fn together(a: Runway, b: Runway, model: EarthModel) -> Option<Runway> {
    let turned = |[first, last]: Runway| [last, first];
    [
        (a, b),
        (a, turned(b)),
        (turned(a), b),
        (turned(a), turned(b)),
    ]
    .into_iter()
    .find_map(|([start, end], [next, far])| {
        let gap_m = model.distance_km(end, next) * METERS_PER_KM;
        let way = model.initial_bearing(start, end)?;
        let on = model.initial_bearing(next, far)?;
        let turn = (on - way + 180.0).rem_euclid(360.0) - 180.0;
        (gap_m <= TOUCH_M && turn.abs() <= SAME_WAY_DEG).then_some([start, far])
    })
}

#[cfg(test)]
mod tests {
    use super::super::{TransportLine, TransportTile};
    use super::*;
    use std::sync::Arc;

    const MODEL: EarthModel = EarthModel::PerfectSphere;

    fn tile(lines: &[Runway]) -> Arc<TransportTile> {
        Arc::new(TransportTile {
            lines: (lines.iter())
                .map(|ends| TransportLine {
                    kind: LineKind::Runway,
                    tunnel: false,
                    points: ends.to_vec(),
                })
                .collect(),
            airports: Vec::new(),
        })
    }

    fn snapshot(tiles: Vec<Arc<TransportTile>>) -> TransportSnapshot {
        TransportSnapshot {
            tiles,
            zoom: 10,
            fades: Vec::new(),
        }
    }

    #[test]
    fn a_runway_cut_at_tile_edges_is_whole_again() {
        // Three pieces along a parallel, each under the least length, one drawn backwards;
        // and a runway across the first that must not be taken for its continuation.
        let tiles = snapshot(vec![
            tile(&[[(50.0, 8.500), (50.0, 8.506)]]),
            tile(&[[(50.0, 8.512), (50.0, 8.506)]]),
            tile(&[
                [(50.0, 8.512), (50.0, 8.518)],
                [(50.0, 8.518), (50.02, 8.519)],
            ]),
        ]);
        let [a, b] = nearest(&tiles, (50.0, 8.509), MODEL).unwrap();
        let (west, east) = if a.1 < b.1 { (a, b) } else { (b, a) };
        assert_eq!((west, east), ((50.0, 8.500), (50.0, 8.518)));
    }

    #[test]
    fn the_nearest_long_enough_runway_within_reach_is_taken() {
        let near_but_short = [(50.0, 8.500), (50.0, 8.505)];
        let near = [(50.05, 8.50), (50.05, 8.53)];
        let far = [(50.10, 8.50), (50.10, 8.53)];
        let out_of_reach = [(51.0, 8.50), (51.0, 8.53)];
        let from = (50.0, 8.5);
        let tiles = snapshot(vec![tile(&[far, out_of_reach, near, near_but_short])]);
        let mut found = nearest(&tiles, from, MODEL).unwrap();
        found.sort_by(|a, b| a.1.total_cmp(&b.1));
        assert_eq!(found, near);
        let tiles = snapshot(vec![tile(&[out_of_reach, near_but_short])]);
        assert_eq!(nearest(&tiles, from, MODEL), None);
    }

    #[test]
    fn it_looks_in_tiles_that_hold_runways_and_reach_far_enough() {
        for (lat, lon) in [(0.0, 20.0), (50.03, 8.57), (69.7, 18.9)] {
            let view = crate::vector_tiles::View {
                at: look_from(lat, lon),
                floor: super::super::SPEC.min_zoom,
            };
            let (zoom, tiles) = crate::vector_tiles::wanted(&super::super::SPEC, view);
            assert!((10..=12).contains(&zoom), "{lat}: zoom {zoom}");
            let reach = WITHIN_KM / 111.2;
            for (north, east) in [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)] {
                let at = (
                    lat + north * reach,
                    lon + east * reach / lat.to_radians().cos(),
                );
                let holds = |tile: &crate::tile_grid::TileKey| {
                    let bounds = tile.bounds();
                    (bounds.south..=bounds.north).contains(&at.0)
                        && (bounds.west..=bounds.east).contains(&at.1)
                };
                assert!(
                    tiles.iter().any(holds),
                    "{lat}: nothing at {at:?}, zoom {zoom}"
                );
            }
        }
    }
}
