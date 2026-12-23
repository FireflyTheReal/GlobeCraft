//! The way by sea between two places, for the rest of a selected ship's voyage and the
//! stretches nobody heard it on: the shortest one over a tenth-of-a-degree map of the
//! sea (`sea.bin.gz`, built by `scripts/build_ship_routes.py`) that keeps off the coasts,
//! through the canals the ship fits. An estimate to look at, never to sail by.
use globecraft_core::math::haversine_km;
use std::cmp::Reverse;
use std::collections::BinaryHeap;
use std::sync::OnceLock;

const COLUMNS: usize = 3600;
const ROWS: usize = 1800;
const CELLS_A_DEGREE: f64 = 10.0;
static SEA: &[u8] = include_bytes!("sea.bin.gz");
/// A port or ship on land in the map is taken to the sea at most this many cells away.
const SHORE_CELLS: i32 = 6;
/// A cell beside land, and one a cell further out, cost this much more…
const BESIDE_LAND: f32 = 1.7;
const NEAR_LAND: f32 = 1.25;
/// …and the ice this much, so that nothing goes over the poles.
const ICE: f32 = 6.0;
const ICE_NORTH: f64 = 70.0;
const ICE_SOUTH: f64 = -60.0;
/// The way is straightened where a great circle between two of its points stays at sea,
/// looked at every this many km.
const LOOK_KM: f64 = 5.0;
/// Within this of its ends a straightened piece may pass beside land.
const HARBOUR_KM: f64 = 40.0;
/// How many points further on are tried after one that cannot be reached straight.
const MISSES: usize = 40;

/// A ship's size, as far as it is known.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ShipSize {
    pub length_m: Option<f64>,
    pub beam_m: Option<f64>,
    pub draught_m: Option<f64>,
}

struct Canal {
    /// The largest ship: length, beam, draught.
    most: (f64, f64, f64),
    way: &'static [(f64, f64)],
}

const CANALS: [Canal; 3] = [
    // Panama, its new locks.
    Canal {
        most: (370.0, 51.3, 15.3),
        way: &[
            (9.6, -79.92),
            (9.27, -79.91),
            (9.12, -79.75),
            (8.97, -79.57),
            (8.7, -79.5),
        ],
    },
    // Suez.
    Canal {
        most: (400.5, 77.5, 20.2),
        way: &[
            (31.6, 32.35),
            (30.9, 32.32),
            (30.6, 32.28),
            (30.3, 32.4),
            (29.93, 32.55),
            (29.4, 32.6),
        ],
    },
    // Kiel.
    Canal {
        most: (235.5, 32.6, 9.5),
        way: &[
            (53.87, 9.1),
            (53.95, 9.25),
            (54.2, 9.4),
            (54.35, 9.7),
            (54.37, 10.15),
            (54.55, 10.3),
        ],
    },
];

impl Canal {
    fn fits(&self, ship: ShipSize) -> bool {
        let fits = |size: Option<f64>, most: f64| size.is_none_or(|size| size <= most);
        fits(ship.length_m, self.most.0)
            && fits(ship.beam_m, self.most.1)
            && fits(ship.draught_m, self.most.2)
    }

    /// The cells of its way, each beside the last by a side.
    fn cells(&self) -> Vec<usize> {
        let mut cells: Vec<usize> = Vec::new();
        for pair in self.way.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            let steps = ((b.0 - a.0).abs().max((b.1 - a.1).abs()) * 40.0).ceil();
            for i in 0..=steps as usize {
                let t = i as f64 / steps;
                let next = cell(a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t);
                if let Some(&last) = cells.last()
                    && last / COLUMNS != next / COLUMNS
                    && last % COLUMNS != next % COLUMNS
                {
                    cells.push(last / COLUMNS * COLUMNS + next % COLUMNS);
                }
                if cells.last() != Some(&next) {
                    cells.push(next);
                }
            }
        }
        cells
    }
}

fn cell(lat: f64, lon: f64) -> usize {
    let row = (((90.0 - lat) * CELLS_A_DEGREE) as usize).min(ROWS - 1);
    let column = ((lon + 180.0).rem_euclid(360.0) * CELLS_A_DEGREE) as usize % COLUMNS;
    row * COLUMNS + column
}

fn centre(cell: usize) -> (f64, f64) {
    let (row, column) = (cell / COLUMNS, cell % COLUMNS);
    (
        90.0 - (row as f64 + 0.5) / CELLS_A_DEGREE,
        (column as f64 + 0.5) / CELLS_A_DEGREE - 180.0,
    )
}

/// The cell `down` rows and `right` columns from `cell`.
fn beside(cell: usize, down: i32, right: i32) -> Option<usize> {
    let row = (cell / COLUMNS) as i32 + down;
    let column = ((cell % COLUMNS) as i32 + right).rem_euclid(COLUMNS as i32);
    (0..ROWS as i32)
        .contains(&row)
        .then(|| row as usize * COLUMNS + column as usize)
}

/// What sailing through each cell costs: 0 on land, 1 at sea, more near land and ice.
struct Sea(Vec<f32>);

impl Sea {
    fn all() -> Option<&'static Sea> {
        static LOADED: OnceLock<Option<Sea>> = OnceLock::new();
        LOADED.get_or_init(Self::load).as_ref()
    }

    fn load() -> Option<Self> {
        let bits = crate::bounded::gunzip(SEA, (COLUMNS * ROWS / 8) as u64).ok()?;
        let water: Vec<bool> = (0..COLUMNS * ROWS)
            .map(|cell| {
                bits.get(cell / 8)
                    .is_some_and(|byte| byte & (0x80 >> (cell % 8)) != 0)
            })
            .collect();
        let land_within = |cell: usize, reach: i32| {
            (-reach..=reach).any(|down| {
                (-reach..=reach)
                    .any(|right| beside(cell, down, right).is_some_and(|other| !water[other]))
            })
        };
        let cost = (0..COLUMNS * ROWS).map(|cell| {
            if !water[cell] {
                return 0.0;
            }
            let coast = if land_within(cell, 1) {
                BESIDE_LAND
            } else if land_within(cell, 2) {
                NEAR_LAND
            } else {
                1.0
            };
            let lat = centre(cell).0;
            let ice = !(ICE_SOUTH..=ICE_NORTH).contains(&lat);
            coast * if ice { ICE } else { 1.0 }
        });
        Some(Self(cost.collect()))
    }
}

/// The sea with the canals `ship` fits.
struct Chart {
    sea: &'static Sea,
    canals: Vec<usize>,
}

impl Chart {
    fn cost(&self, cell: usize) -> f32 {
        match self.sea.0[cell] {
            0.0 if self.canals.binary_search(&cell).is_ok() => BESIDE_LAND,
            cost => cost,
        }
    }

    /// The nearest cell at sea, within reach of a harbour.
    fn nearest(&self, at: (f64, f64)) -> Option<usize> {
        let here = cell(at.0, at.1);
        (-SHORE_CELLS..=SHORE_CELLS)
            .flat_map(|down| (-SHORE_CELLS..=SHORE_CELLS).map(move |right| (down, right)))
            .filter_map(|(down, right)| beside(here, down, right))
            .filter(|&cell| self.cost(cell) > 0.0)
            .min_by(|&a, &b| haversine_km(at, centre(a)).total_cmp(&haversine_km(at, centre(b))))
    }

    /// The cheapest way from cell to cell (A*).
    fn search(&self, from: usize, to: usize) -> Option<Vec<usize>> {
        const STEPS: [(i32, i32); 8] = [
            (-1, 0),
            (1, 0),
            (0, -1),
            (0, 1),
            (-1, -1),
            (-1, 1),
            (1, -1),
            (1, 1),
        ];
        const UNSEEN: u8 = u8::MAX;
        let goal = centre(to);
        // Thousandths of a km, so that they order as whole numbers.
        let left = |cell: usize| (haversine_km(centre(cell), goal) * 1000.0) as u64;
        let mut best = vec![u64::MAX; COLUMNS * ROWS];
        let mut came = vec![UNSEEN; COLUMNS * ROWS];
        let mut open = BinaryHeap::new();
        best[from] = 0;
        open.push(Reverse((left(from), from)));
        let mut done = vec![false; COLUMNS * ROWS];
        while let Some(Reverse((_, here))) = open.pop() {
            if here == to {
                let mut way = vec![to];
                let mut at = to;
                while at != from {
                    let (down, right) = STEPS[usize::from(came[at])];
                    at = beside(at, -down, -right)?;
                    way.push(at);
                }
                way.reverse();
                return Some(way);
            }
            if std::mem::replace(&mut done[here], true) {
                continue;
            }
            let place = centre(here);
            for (index, &(down, right)) in STEPS.iter().enumerate() {
                let Some(next) = beside(here, down, right) else {
                    continue;
                };
                let cost = self.cost(next);
                if cost <= 0.0 || done[next] {
                    continue;
                }
                // Not between two pieces of land that touch at a corner.
                let corner = |cell: Option<usize>| cell.is_some_and(|c| self.cost(c) > 0.0);
                if down != 0
                    && right != 0
                    && !(corner(beside(here, down, 0)) && corner(beside(here, 0, right)))
                {
                    continue;
                }
                let km = haversine_km(place, centre(next)) * f64::from(cost);
                let total = best[here] + (km * 1000.0) as u64;
                if total < best[next] {
                    best[next] = total;
                    came[next] = index as u8;
                    open.push(Reverse((total + left(next), next)));
                }
            }
        }
        None
    }

    /// Whether the great circle from `a` to `b` stays at sea, off the coasts except
    /// near its ends.
    fn straight(&self, a: (f64, f64), b: (f64, f64)) -> bool {
        let km = haversine_km(a, b);
        let steps = ((km / LOOK_KM).ceil() as usize).max(1);
        let ice = |lat: f64| !(ICE_SOUTH..=ICE_NORTH).contains(&lat);
        let may_ice = ice(a.0) || ice(b.0);
        globecraft_core::math::great_circle(a, b, steps)
            .into_iter()
            .enumerate()
            .all(|(i, point)| {
                let (lat, lon) = globecraft_core::math::v3_to_ll(point);
                let along = km * i as f64 / steps as f64;
                let cost = self.cost(cell(lat, lon));
                let harbour = along.min(km - along) < HARBOUR_KM;
                cost > 0.0 && (harbour || cost < BESIDE_LAND) && (may_ice || !ice(lat))
            })
    }

    fn straighten(&self, way: Vec<(f64, f64)>) -> Vec<(f64, f64)> {
        let mut kept = vec![way[0]];
        let mut here = 0;
        while here + 1 < way.len() {
            let mut next = here + 1;
            let mut misses = 0;
            for further in here + 2..way.len() {
                if self.straight(way[here], way[further]) {
                    next = further;
                    misses = 0;
                } else {
                    misses += 1;
                    if misses > MISSES {
                        break;
                    }
                }
            }
            kept.push(way[next]);
            here = next;
        }
        kept
    }
}

/// The way by sea from `from` to `to` (latitude, longitude) for a ship of this size:
/// its corners with both ends, great circles between them. `None` when either is far
/// from the sea or no way is known.
pub fn route(from: (f64, f64), to: (f64, f64), ship: ShipSize) -> Option<Vec<(f64, f64)>> {
    let mut canals: Vec<usize> = CANALS
        .iter()
        .filter(|canal| canal.fits(ship))
        .flat_map(Canal::cells)
        .collect();
    canals.sort_unstable();
    let chart = Chart {
        sea: Sea::all()?,
        canals,
    };
    let (start, end) = (chart.nearest(from)?, chart.nearest(to)?);
    let way = chart.search(start, end)?;
    let mut line = chart.straighten(way.into_iter().map(centre).collect());
    // From where the ship is to the first corner ahead, not back to its cell's middle.
    line[0] = from;
    match line.len() {
        1 => line.push(to),
        last => line[last - 1] = to,
    }
    Some(line)
}

/// The length of a line of places.
pub fn length_km(line: &[(f64, f64)]) -> f64 {
    line.windows(2)
        .map(|pair| haversine_km(pair[0], pair[1]))
        .sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROTTERDAM: (f64, f64) = (51.95, 4.05);
    const SINGAPORE: (f64, f64) = (1.25, 103.8);
    const SHANGHAI: (f64, f64) = (31.35, 121.65);
    const NEW_YORK: (f64, f64) = (40.6, -74.05);
    const LOS_ANGELES: (f64, f64) = (33.7, -118.25);

    fn km(from: (f64, f64), to: (f64, f64), ship: ShipSize) -> f64 {
        let started = std::time::Instant::now();
        let line = route(from, to, ship).expect("a way by sea");
        assert_eq!((line[0], line[line.len() - 1]), (from, to));
        let km = length_km(&line);
        println!(
            "{km:.0} km, {} corners, {:?}",
            line.len(),
            started.elapsed()
        );
        km
    }

    #[test]
    fn the_great_sea_routes_are_as_long_as_they_are() {
        let any = ShipSize::default();
        // Distances as tables of sea routes give them, within a few in a hundred.
        for (name, from, to, nautical_miles) in [
            (
                "Rotterdam to Singapore by Suez",
                ROTTERDAM,
                SINGAPORE,
                8_290.0,
            ),
            ("Rotterdam to New York", ROTTERDAM, NEW_YORK, 3_330.0),
            (
                "New York to Los Angeles by Panama",
                NEW_YORK,
                LOS_ANGELES,
                4_930.0,
            ),
            ("Shanghai to Los Angeles", SHANGHAI, LOS_ANGELES, 5_700.0),
        ] {
            let found = km(from, to, any) / 1.852;
            let off = found / nautical_miles;
            assert!(
                (0.94..1.06).contains(&off),
                "{name}: {found:.0} nautical miles"
            );
        }
    }

    #[test]
    fn a_ship_too_wide_for_panama_goes_round() {
        let wide = ShipSize {
            beam_m: Some(60.0),
            ..ShipSize::default()
        };
        assert!(km(NEW_YORK, LOS_ANGELES, wide) > 20_000.0);
    }

    #[test]
    fn rivers_and_straits_lead_to_their_ports() {
        let any = ShipSize::default();
        let sea = (54.2, 7.0);
        for (name, port) in [
            ("Hamburg", (53.54, 9.98)),
            ("Antwerp", (51.27, 4.34)),
            ("Istanbul", (41.0, 28.95)),
            ("Odesa", (46.5, 30.75)),
            ("Saint Petersburg", (59.9, 30.2)),
            ("Houston", (29.73, -95.2)),
            ("Montreal", (45.55, -73.5)),
            ("Chicago", (41.9, -87.5)),
            ("Buenos Aires", (-34.58, -58.35)),
            ("Kolkata", (22.5, 88.3)),
            ("Nanjing", (32.1, 118.75)),
            ("Vancouver", (49.3, -123.1)),
            ("Melbourne", (-37.85, 144.9)),
            ("Tokyo", (35.6, 139.8)),
            ("Osaka", (34.65, 135.4)),
            ("Kuwait", (29.4, 47.95)),
        ] {
            let line = route(sea, port, any);
            assert!(line.is_some(), "no way to {name}");
        }
        assert!(
            route(sea, (48.2, 16.4), any).is_none(),
            "Vienna is no sea port"
        );
    }
}
