//! Where callsigns fly from and to. ADSB.lol's `routeset` answers for a hundred planes
//! at once; when it is down (24 Dec 2026: 201 with nothing in it) the same data is read
//! from the files it publishes, one per callsign (VRS standing data, CC0).
use super::route::{MAX_SMALL_BYTES, ROUTESET, json_body};
use globecraft_core::math::haversine_km;
use serde_json::Value;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const FILES: &str = "https://vrs-standing-data.adsb.lol/routes";
/// Files read at once.
const FILES_AT_ONCE: usize = 8;
/// `routeset` is left alone this long after it failed.
const ROUTESET_REST: Duration = Duration::from_secs(10 * 60);
/// Callsigns remembered at most, with or without a route.
const MAX_REMEMBERED: usize = 5_000;
/// A plane this much farther round than its route's direct way is flying another one.
const DETOUR: f64 = 1.25;
const DETOUR_KM: f64 = 200.0;

static ROUTESET_DOWN: Mutex<Option<Instant>> = Mutex::new(None);
/// The published entry of each callsign read; `None`: it has none.
static KNOWN: Mutex<Option<HashMap<String, Option<Value>>>> = Mutex::new(None);

/// A plane whose route is asked for.
#[derive(Clone, Debug)]
pub(super) struct Asked {
    pub(super) callsign: String,
    pub(super) lat: f64,
    pub(super) lon: f64,
}

/// The `routeset` entries of `planes` (see [`super::route::parse_route`]), those with a
/// known route.
pub(super) async fn entries(planes: Vec<Asked>) -> Result<Value, crate::Error> {
    let resting = ROUTESET_DOWN
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .is_some_and(|since| since.elapsed() < ROUTESET_REST);
    if !resting {
        match routeset(&planes).await {
            Ok(answer) => return Ok(answer),
            Err(crate::Error::Offline) => return Err(crate::Error::Offline),
            Err(error) => {
                crate::log_line!("ADSB.lol routes: {error}; its files are read");
                *ROUTESET_DOWN
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(Instant::now());
            }
        }
    }
    published(planes).await
}

async fn routeset(planes: &[Asked]) -> Result<Value, crate::Error> {
    let planes: Vec<Value> = planes
        .iter()
        .map(|p| serde_json::json!({"callsign": p.callsign, "lat": p.lat, "lng": p.lon}))
        .collect();
    let client = crate::http::client(crate::http::Policy::Aircraft)?;
    // Not `adsb_lol`: this service being down is no reason to leave the others alone.
    let request = client
        .post(ROUTESET)
        .json(&serde_json::json!({ "planes": planes }));
    let answer = json_body(&crate::http::body(request, MAX_SMALL_BYTES).await?)?;
    if answer.is_array() {
        Ok(answer)
    } else {
        Err(crate::Error::msg("the route service sent no list"))
    }
}

/// The published files' entries. An error only when nothing at all could be read.
async fn published(planes: Vec<Asked>) -> Result<Value, crate::Error> {
    let room = Arc::new(tokio::sync::Semaphore::new(FILES_AT_ONCE));
    let mut jobs = tokio::task::JoinSet::new();
    for plane in planes {
        let room = room.clone();
        jobs.spawn(async move {
            let _slot = room.acquire_owned().await;
            let entry = file(&plane.callsign).await;
            (plane, entry)
        });
    }
    let (mut found, mut answered, mut failed) = (Vec::new(), false, None);
    while let Some(done) = jobs.join_next().await {
        match done? {
            (plane, Ok(entry)) => {
                answered = true;
                if let Some(mut entry) = entry {
                    entry["plausible"] = plausible(&entry, plane.lat, plane.lon).into();
                    found.push(entry);
                }
            }
            (_, Err(error)) => failed = Some(error),
        }
    }
    match failed {
        Some(error) if !answered => Err(error),
        _ => Ok(Value::Array(found)),
    }
}

/// Where a callsign's file is; `None` for what no file can be named after.
fn address(callsign: &str) -> Option<String> {
    let callsign = callsign.trim().to_ascii_uppercase();
    let plain =
        (3..=8).contains(&callsign.len()) && callsign.bytes().all(|b| b.is_ascii_alphanumeric());
    plain.then(|| format!("{FILES}/{}/{callsign}.json", &callsign[..2]))
}

async fn file(callsign: &str) -> Result<Option<Value>, crate::Error> {
    let Some(url) = address(callsign) else {
        return Ok(None);
    };
    let known = |entry: Option<Value>| {
        let mut known = KNOWN
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let known = known.get_or_insert_default();
        if known.len() >= MAX_REMEMBERED {
            known.clear();
        }
        known.insert(callsign.to_owned(), entry.clone());
        entry
    };
    if let Some(entry) = KNOWN
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .as_ref()
        .and_then(|known| known.get(callsign))
    {
        return Ok(entry.clone());
    }
    let client = crate::http::client(crate::http::Policy::Aircraft)?;
    match crate::http::body(client.get(url), MAX_SMALL_BYTES).await {
        Ok(bytes) => Ok(known(Some(json_body(&bytes)?))),
        Err(error) if error.is_not_found() => Ok(known(None)),
        Err(error) => Err(error),
    }
}

/// Whether a plane at (`lat`, `lon`) can be on the entry's route: no farther round than
/// a normal detour. The files know the callsign, not today's flight.
fn plausible(entry: &Value, lat: f64, lon: f64) -> bool {
    let stops: Vec<(f64, f64)> = entry
        .get("_airports")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|a| Some((a.get("lat")?.as_f64()?, a.get("lon")?.as_f64()?)))
        .collect();
    stops.len() < 2
        || stops.windows(2).any(|leg| {
            let round = haversine_km(leg[0], (lat, lon)) + haversine_km((lat, lon), leg[1]);
            round <= haversine_km(leg[0], leg[1]) * DETOUR + DETOUR_KM
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_callsign_names_its_file() {
        assert_eq!(
            address(" dlh400 ").as_deref(),
            Some("https://vrs-standing-data.adsb.lol/routes/DL/DLH400.json")
        );
        assert_eq!(address("../../x"), None);
        assert_eq!(address("A"), None);
    }

    #[test]
    fn a_plane_far_off_its_published_route_is_not_on_it() {
        let entry = serde_json::json!({"_airports": [
            {"lat": 50.03, "lon": 8.57}, {"lat": 40.64, "lon": -73.78}
        ]});
        assert!(plausible(&entry, 55.0, -30.0), "over the Atlantic");
        assert!(plausible(&entry, 50.1, 8.6), "just taken off");
        assert!(!plausible(&entry, -33.9, 151.2), "over Sydney");
        assert!(plausible(&serde_json::json!({}), 0.0, 0.0));
    }

    /// `cargo test -p globecraft-data --lib standing -- --ignored --nocapture`
    #[tokio::test]
    #[ignore = "asks ADSB.lol"]
    async fn live_routes_of_two_callsigns() {
        let asked = |callsign: &str| Asked {
            callsign: callsign.into(),
            lat: 50.1,
            lon: 8.6,
        };
        let entries = entries(vec![asked("DLH400"), asked("ZZZ999")])
            .await
            .unwrap();
        println!("{entries}");
        let route = super::super::route::parse_route(&entries, None).unwrap();
        assert_eq!(
            (&*route.origin.code, &*route.destination.code),
            ("FRA", "JFK")
        );
    }
}
