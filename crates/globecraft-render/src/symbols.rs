//! The symbols of aircraft, ships and satellites, shared by the desktop and the phone:
//! one simple shape per kind, in a box 24 units across with its nose or bow up. Each
//! frontend draws the polygons its own way.
use emath::Vec2;
use globecraft_data::aircraft::AircraftClass;
use globecraft_data::satellites::SatelliteGroup;
use globecraft_data::vessels::class::VesselClass;
use std::sync::OnceLock;

/// The middle of the symbols' box, in its units.
pub const CENTER: f32 = 12.0;
/// Points to each unit of an airliner's symbol.
pub const AIRCRAFT_UNIT_POINTS: f32 = 0.78;
/// Half a usual ship's length, points: its symbol's box is twice this across.
pub const SHIP_HALF_POINTS: f32 = 8.0 * 1.3;
/// Half a satellite's symbol, points.
pub const SATELLITE_POINTS: f32 = 5.0;
/// The dark edge: the same shape this much larger beneath.
pub const OUTLINE_SCALE: f32 = 1.11;
pub const AIRCRAFT_FILL: [u8; 3] = [243, 250, 255];
pub const AIRCRAFT_OUTLINE: [u8; 3] = [22, 52, 72];
/// What is picked: amber and larger than the others.
pub const SELECTED_FILL: [u8; 3] = [255, 196, 61];
pub const SELECTED_OUTLINE: [u8; 3] = [46, 28, 0];
pub const SELECTED_SCALE: f32 = 1.35;
/// A satellite in the Earth's shadow is drawn this much fainter (F2), so the sunlit
/// ones (the ones seen at dusk) stand out.
pub const SHADOWED_ALPHA: f32 = 0.3;
/// Ships are drawn larger the longer they are, between these sizes (a 120 m ship is
/// drawn at the usual size).
const SHIP_REFERENCE_LENGTH_M: f32 = 120.0;
const SHIP_SIZE_RANGE: (f32, f32) = (0.7, 1.6);

const AIRPLANE_SVG: &str = include_str!("../assets/airplane.svg");
/// The other kinds of aircraft, and their size next to the airliner's.
const CLASS_SVGS: [(AircraftClass, &str, f32); 8] = [
    (
        AircraftClass::Heavy,
        include_str!("../assets/aircraft/heavy.svg"),
        1.25,
    ),
    (
        AircraftClass::Light,
        include_str!("../assets/aircraft/light.svg"),
        0.8,
    ),
    (
        AircraftClass::Fast,
        include_str!("../assets/aircraft/fast.svg"),
        0.95,
    ),
    (
        AircraftClass::Helicopter,
        include_str!("../assets/aircraft/helicopter.svg"),
        0.85,
    ),
    (
        AircraftClass::Glider,
        include_str!("../assets/aircraft/glider.svg"),
        0.9,
    ),
    (
        AircraftClass::Balloon,
        include_str!("../assets/aircraft/balloon.svg"),
        0.75,
    ),
    (
        AircraftClass::Ultralight,
        include_str!("../assets/aircraft/ultralight.svg"),
        0.75,
    ),
    (
        AircraftClass::Drone,
        include_str!("../assets/aircraft/drone.svg"),
        0.7,
    ),
];

/// A symbol's convex polygons, in the units of its box.
pub struct Symbol {
    pub polygons: Vec<Vec<Vec2>>,
    /// Its size next to the usual one.
    pub scale: f32,
}

/// The symbol of a kind of aircraft; an airliner's when the kind is not known.
pub fn aircraft(class: AircraftClass) -> &'static Symbol {
    static SYMBOLS: OnceLock<Vec<(AircraftClass, Symbol)>> = OnceLock::new();
    static AIRLINER: OnceLock<Symbol> = OnceLock::new();
    SYMBOLS
        .get_or_init(|| {
            CLASS_SVGS
                .iter()
                .map(|(class, svg, scale)| (*class, parse(svg, *scale)))
                .collect()
        })
        .iter()
        .find(|(kind, _)| *kind == class)
        .map(|(_, symbol)| symbol)
        .unwrap_or_else(|| AIRLINER.get_or_init(|| parse(AIRPLANE_SVG, 1.0)))
}

/// The symbol of a kind of ship: a hull for most, and its own for passenger ships,
/// fishing boats with their booms, sailing boats, tugs, catamarans and warships.
pub fn ship(class: VesselClass) -> &'static Symbol {
    static SYMBOLS: OnceLock<[Symbol; 7]> = OnceLock::new();
    let symbols = SYMBOLS.get_or_init(|| {
        [
            include_str!("../assets/ships/ship.svg"),
            include_str!("../assets/ships/passenger.svg"),
            include_str!("../assets/ships/fishing.svg"),
            include_str!("../assets/ships/sailing.svg"),
            include_str!("../assets/ships/tug.svg"),
            include_str!("../assets/ships/fast.svg"),
            include_str!("../assets/ships/military.svg"),
        ]
        .map(|svg| parse(svg, 1.0))
    });
    &symbols[match class {
        VesselClass::Passenger => 1,
        VesselClass::Fishing => 2,
        VesselClass::Pleasure => 3,
        VesselClass::Tug => 4,
        VesselClass::HighSpeed => 5,
        VesselClass::Military => 6,
        VesselClass::Cargo
        | VesselClass::Tanker
        | VesselClass::Service
        | VesselClass::Other
        | VesselClass::Unknown => 0,
    }]
}

/// A ship's size on the map against the usual one, from its length.
pub fn ship_size(length_m: Option<f64>) -> f32 {
    length_m.map_or(1.0, |length| {
        (length as f32 / SHIP_REFERENCE_LENGTH_M)
            .sqrt()
            .clamp(SHIP_SIZE_RANGE.0, SHIP_SIZE_RANGE.1)
    })
}

/// The dark edge around a symbol of this colour.
pub fn edge(colour: [u8; 3]) -> [u8; 3] {
    colour.map(|channel| channel / 5)
}

/// Each group of satellites its colour…
pub fn satellite_rgb(group: SatelliteGroup) -> [u8; 3] {
    match group {
        SatelliteGroup::Station => [255, 212, 92],
        SatelliteGroup::Navigation => [118, 232, 140],
        SatelliteGroup::Weather => [112, 200, 255],
        SatelliteGroup::Bright => [207, 159, 255],
        SatelliteGroup::Train => [255, 150, 120],
    }
}

/// …and its symbol, in halves of its size: a station with its solar panels, a
/// navigation satellite's diamond, a weather satellite's disc, a bright satellite's
/// four-pointed star, and a small square for each of a train. Every corner of an outline sees its middle.
pub fn satellite(group: SatelliteGroup) -> Vec<Vec<Vec2>> {
    let ring = |corners: usize, radius: &dyn Fn(usize) -> f32| {
        (0..corners)
            .map(|i| {
                let angle = i as f32 / corners as f32 * std::f32::consts::TAU;
                Vec2::new(angle.sin(), -angle.cos()) * radius(i)
            })
            .collect::<Vec<Vec2>>()
    };
    let block = |x: (f32, f32), y: f32| {
        vec![
            Vec2::new(x.0, -y),
            Vec2::new(x.1, -y),
            Vec2::new(x.1, y),
            Vec2::new(x.0, y),
        ]
    };
    match group {
        SatelliteGroup::Station => vec![
            block((-1.7, -0.55), 0.45),
            block((0.55, 1.7), 0.45),
            block((-0.55, 0.55), 0.7),
        ],
        SatelliteGroup::Navigation => vec![ring(4, &|_| 1.0)],
        SatelliteGroup::Weather => vec![ring(20, &|_| 0.8)],
        SatelliteGroup::Bright => vec![ring(8, &|i| if i % 2 == 0 { 1.1 } else { 0.4 })],
        SatelliteGroup::Train => vec![block((-0.5, 0.5), 0.5)],
    }
}

/// The convex polygons of a bundled SVG.
fn parse(svg: &str, scale: f32) -> Symbol {
    let polygons = svg
        .split("<polygon")
        .skip(1)
        .map(|element| {
            let points = element
                .split_once("points=\"")
                .and_then(|(_, rest)| rest.split_once('"'))
                .expect("a bundled polygon has points")
                .0;
            points
                .split_ascii_whitespace()
                .map(|pair| {
                    let (x, y) = pair.split_once(',').expect("a bundled point is x,y");
                    Vec2::new(
                        x.parse().expect("a bundled x is a number"),
                        y.parse().expect("a bundled y is a number"),
                    )
                })
                .collect()
        })
        .collect();
    Symbol { polygons, scale }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bundled_svg_contains_real_airplane_wings_and_fuselage() {
        let symbol = aircraft(AircraftClass::Unknown);
        assert_eq!(symbol.polygons.len(), 5);
        assert!(symbol.polygons.iter().all(|polygon| polygon.len() >= 4));
        assert!(std::ptr::eq(symbol, aircraft(AircraftClass::Airliner)));
    }

    /// Every kind of aircraft has its own symbol, inside the 24-unit box, and every
    /// polygon is convex (they are drawn as triangle fans).
    #[test]
    fn every_aircraft_class_has_a_convex_symbol() {
        for class in AircraftClass::ALL {
            let symbol = aircraft(class);
            if class != AircraftClass::Airliner {
                assert!(
                    !std::ptr::eq(symbol, aircraft(AircraftClass::Unknown)),
                    "{class:?}"
                );
            }
            for polygon in &symbol.polygons {
                assert!(polygon.len() >= 3, "{class:?}");
                assert!(
                    polygon
                        .iter()
                        .all(|p| (0.0..=24.0).contains(&p.x) && (0.0..=24.0).contains(&p.y)),
                    "{class:?}"
                );
                let turns: Vec<f32> = (0..polygon.len())
                    .map(|i| {
                        let [a, b, c] = [0, 1, 2].map(|k| polygon[(i + k) % polygon.len()]);
                        (b - a).x * (c - b).y - (b - a).y * (c - b).x
                    })
                    .filter(|turn| turn.abs() > 1e-4)
                    .collect();
                assert!(
                    turns.iter().all(|t| *t > 0.0) || turns.iter().all(|t| *t < 0.0),
                    "{class:?}: {polygon:?}"
                );
            }
        }
    }
}
