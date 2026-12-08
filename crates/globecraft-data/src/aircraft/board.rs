//! An airport's board (F8): the planes of the live feed near it, low, that are coming
//! to it or have just left it, by ADSB.lol's route lookup (one request for all of
//! them; ODbL). Planes whose route is unknown, or that only fly past, are left out.
use super::Aircraft;
use super::route::{MAX_SMALL_BYTES, ROUTESET, RouteAirport, json_body, route_of};
use globecraft_core::math::haversine_km;

/// Planes this close to the airport are asked about.
pub const BOARD_RADIUS_KM: f64 = 250.0;
/// ...and this low: climbing out or coming down (cruise is higher).
const MAX_BOARD_ALTITUDE_FEET: f64 = 25_000.0;
/// The most planes asked about at once, the nearest first.
const MAX_BOARD_PLANES: usize = 100;

/// The airport a board is for: its codes (IATA and ICAO, as routes name it either
/// way) and place.
#[derive(Clone, Debug, PartialEq)]
pub struct BoardAirport {
    pub codes: Vec<String>,
    pub lat: f64,
    pub lon: f64,
}

/// One line of a board.
#[derive(Clone, Debug, PartialEq)]
pub struct BoardFlight {
    pub hex: String,
    pub callsign: String,
    /// Coming to the airport (else it has left it).
    pub arriving: bool,
    /// Where it comes from or goes to.
    pub other: RouteAirport,
    /// `None` on the ground.
    pub altitude_feet: Option<f64>,
    pub distance_km: f64,
}

/// The planes of `aircraft` a board for `airport` asks about: with a callsign, within
/// [`BOARD_RADIUS_KM`] and below [`MAX_BOARD_ALTITUDE_FEET`] (or on the ground),
/// the nearest [`MAX_BOARD_PLANES`], nearest first, with their distance.
pub fn near(airport: &BoardAirport, aircraft: &[Aircraft]) -> Vec<(Aircraft, f64)> {
    let mut near: Vec<(Aircraft, f64)> = aircraft
        .iter()
        .filter(|plane| !plane.callsign.trim().is_empty())
        .filter(|plane| {
            plane
                .altitude_feet
                .is_none_or(|feet| feet <= MAX_BOARD_ALTITUDE_FEET)
        })
        .map(|plane| {
            let km = haversine_km(
                (airport.lat, airport.lon),
                (plane.latitude, plane.longitude),
            );
            (plane.clone(), km)
        })
        .filter(|(_, km)| *km <= BOARD_RADIUS_KM)
        .collect();
    near.sort_by(|a, b| a.1.total_cmp(&b.1));
    near.truncate(MAX_BOARD_PLANES);
    near
}

/// The board from a `routeset` answer for `near` (entries by callsign): each plane
/// whose route starts or ends at `airport`, arrivals and departures nearest first.
pub fn parse_board(
    json: &serde_json::Value,
    airport: &BoardAirport,
    near: &[(Aircraft, f64)],
    airports: Option<&crate::airports::Airports>,
) -> Vec<BoardFlight> {
    let ours = |code: &str| airport.codes.iter().any(|ours| ours == code);
    let entries = json.as_array().into_iter().flatten();
    let mut board: Vec<BoardFlight> = entries
        .filter_map(|entry| {
            let callsign = entry.get("callsign")?.as_str()?.trim();
            let (plane, km) = near
                .iter()
                .find(|(plane, _)| plane.callsign.trim() == callsign)?;
            let route = route_of(entry, airports)?;
            let (arriving, other) = if ours(&route.destination.code) {
                (true, route.origin)
            } else if ours(&route.origin.code) {
                (false, route.destination)
            } else {
                return None;
            };
            Some(BoardFlight {
                hex: plane.hex.to_string(),
                callsign: callsign.to_owned(),
                arriving,
                other,
                altitude_feet: plane.altitude_feet,
                distance_km: *km,
            })
        })
        .collect();
    board.sort_by(|a, b| a.distance_km.total_cmp(&b.distance_km));
    board
}

/// Asks ADSB.lol where `near`'s planes fly from and to, and makes `airport`'s board.
pub async fn board(
    airport: BoardAirport,
    near: Vec<(Aircraft, f64)>,
    airports: Option<std::sync::Arc<crate::airports::Airports>>,
) -> Result<Vec<BoardFlight>, crate::Error> {
    if near.is_empty() {
        return Ok(Vec::new());
    }
    let planes: Vec<serde_json::Value> = near
        .iter()
        .map(|(plane, _)| {
            serde_json::json!({
                "callsign": plane.callsign.trim(),
                "lat": plane.latitude,
                "lng": plane.longitude,
            })
        })
        .collect();
    let client = crate::http::client(crate::http::Policy::Aircraft)?;
    let request = client
        .post(ROUTESET)
        .json(&serde_json::json!({ "planes": planes }));
    let bytes = super::decode::adsb_lol(request, MAX_SMALL_BYTES).await?;
    let json = json_body(&bytes)?;
    Ok(parse_board(&json, &airport, &near, airports.as_deref()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plane(hex: &str, callsign: &str, lat: f64, lon: f64, feet: Option<f64>) -> Aircraft {
        Aircraft {
            hex: hex.into(),
            callsign: callsign.into(),
            latitude: lat,
            longitude: lon,
            heading_deg: 0.0,
            speed_knots: None,
            altitude_feet: feet,
            vertical_rate_fpm: None,
            turn_rate_deg_s: None,
            observed_unix: 0.0,
            details: None,
            class: Default::default(),
        }
    }

    fn airport_json(iata: &str, icao: &str, place: &str) -> serde_json::Value {
        serde_json::json!({"iata": iata, "icao": icao, "lat": 50.0, "lon": 8.0, "location": place, "name": place})
    }

    #[test]
    fn frankfurts_board_lists_arrivals_and_departures_nearest_first() {
        let frankfurt = BoardAirport {
            codes: vec!["FRA".into(), "EDDF".into()],
            lat: 50.033,
            lon: 8.570,
        };
        let planes = [
            plane("a1", "DLH400 ", 50.10, 8.60, Some(4_000.0)),
            plane("a2", "BAW903", 50.40, 8.20, Some(12_000.0)),
            plane("a3", "UAE45", 50.05, 8.55, None),
            // Cruising over it, and too far: not asked about.
            plane("a4", "RYR1", 50.03, 8.57, Some(37_000.0)),
            plane("a5", "AFR2", 45.0, 2.0, Some(3_000.0)),
            plane("a6", "", 50.03, 8.57, Some(3_000.0)),
            // Asked about, but only passing between two other airports.
            plane("a7", "EWG9", 50.2, 8.9, Some(20_000.0)),
        ];
        let near = near(&frankfurt, &planes);
        let asked: Vec<&str> = near.iter().map(|(p, _)| p.callsign.trim()).collect();
        assert_eq!(asked, ["UAE45", "DLH400", "EWG9", "BAW903"]);
        let answer = serde_json::json!([
            {"callsign": "DLH400", "_airports": [airport_json("FRA", "EDDF", "Frankfurt"), airport_json("JFK", "KJFK", "New York")]},
            {"callsign": "BAW903", "_airports": [airport_json("LHR", "EGLL", "London"), airport_json("FRA", "EDDF", "Frankfurt")]},
            {"callsign": "UAE45", "_airports": [airport_json("DXB", "OMDB", "Dubai"), airport_json("FRA", "EDDF", "Frankfurt")]},
            {"callsign": "EWG9", "_airports": [airport_json("CGN", "EDDK", "Cologne"), airport_json("MUC", "EDDM", "Munich")]},
            null
        ]);
        let board = parse_board(&answer, &frankfurt, &near, None);
        let lines: Vec<(&str, bool, &str)> = board
            .iter()
            .map(|f| (f.callsign.as_str(), f.arriving, f.other.code.as_str()))
            .collect();
        assert_eq!(
            lines,
            [
                ("UAE45", true, "DXB"),
                ("DLH400", false, "JFK"),
                ("BAW903", true, "LHR")
            ]
        );
        assert_eq!(board[0].hex, "a3");
        assert!(board[0].altitude_feet.is_none());
    }
}
