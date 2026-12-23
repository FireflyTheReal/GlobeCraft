//! The words of the selected ship's tab: where it comes from and goes to, what it is,
//! what it reports and how far it has come.
use super::super::live_layers::VesselClass;
use globecraft_core::{
    compass::heading_text,
    language::Lang,
    units::{DistanceUnits, KMH_PER_KNOT},
};
use globecraft_data::vessels::{Vessel, sea_route::length_km, voyage::SelectedShip};

const KM_PER_MILE: f64 = 1.609_344;
/// Below this distance to go, tenths are told.
const NEAR_KM: f64 = 10.0;
/// The AIS statuses with words of their own; the others say nothing.
const STATUSES: [&str; 9] = [
    "ship-status-engine",
    "ship-status-anchor",
    "ship-status-not-under-command",
    "ship-status-restricted",
    "ship-status-draught",
    "ship-status-moored",
    "ship-status-aground",
    "ship-status-fishing",
    "ship-status-sailing",
];

pub(super) struct CardLines {
    pub title: String,
    pub route: String,
    pub details: Vec<String>,
}

fn duration_text(lang: Lang, secs: f64) -> String {
    let minutes = (secs / 60.0).round().max(0.0) as u64;
    match minutes / 60 {
        0 if secs < 90.0 => {
            let seconds = secs.round().max(0.0) as u64;
            lang.format("ship-card-seconds", &[("seconds", seconds.into())])
        }
        0 => lang.format("ship-card-minutes", &[("minutes", minutes.into())]),
        hours @ 1..48 => lang.format(
            "ship-card-hours",
            &[("hours", hours.into()), ("minutes", (minutes % 60).into())],
        ),
        hours => lang.format(
            "ship-card-days",
            &[
                ("days", (hours / 24).into()),
                ("hours", (hours % 24).into()),
            ],
        ),
    }
}

fn distance_text(km: f64, units: DistanceUnits) -> String {
    let (value, unit) = match units {
        DistanceUnits::Metric => (km, "km"),
        DistanceUnits::Imperial => (km / KM_PER_MILE, "mi"),
    };
    let decimals = usize::from(value < NEAR_KM);
    format!("{value:.decimals$} {unit}")
}

/// Lines of whole messages, each joined with " · ".
fn join(parts: impl IntoIterator<Item = Option<String>>) -> Option<String> {
    let parts: Vec<String> = parts.into_iter().flatten().collect();
    (!parts.is_empty()).then(|| parts.join(" · "))
}

/// "300 × 45 m".
fn dimensions(ship: &Vessel, units: DistanceUnits) -> Option<String> {
    let length = ship.length_m.map(|length| units.length(length, 0));
    let beam = ship.beam_m.map(|beam| units.length(beam, 0));
    match (length, beam) {
        (Some(length), Some(beam)) => {
            let number = length.split_once(' ').map_or(length.as_str(), |(n, _)| n);
            Some(format!("{number} × {beam}"))
        }
        (length, beam) => length.or(beam),
    }
}

/// `at`: where the ship is now; `now`: that time (Unix seconds).
pub(super) fn lines(
    selected: &SelectedShip,
    at: Option<(f64, f64)>,
    now: f64,
    lang: Lang,
    units: DistanceUnits,
    loading: bool,
) -> CardLines {
    let message =
        |id: &str, name: &'static str, value: String| lang.format(id, &[(name, value.into())]);
    let details = &selected.details;
    let ship = selected.ship.as_ref();
    let title = match ship.map(|ship| ship.name.as_str()) {
        Some(name) if !name.is_empty() => name.to_owned(),
        _ => lang.text("vessels-unnamed").to_owned(),
    };
    let reported = ship.and_then(|ship| ship.destination.as_deref());
    let from = selected.origin.map(|port| port.name(lang));
    let to = selected
        .destination
        .map(|port| port.name(lang))
        .or(reported);
    let route = match (from, to) {
        (Some(from), Some(to)) => lang.format(
            "flight-card-route",
            &[("from", from.into()), ("to", to.into())],
        ),
        (None, Some(to)) => message("ship-card-bound", "destination", to.to_owned()),
        (Some(from), None) => message("ship-card-left", "port", from.to_owned()),
        (None, None) => lang.text("ship-details-unknown").to_owned(),
    };

    let mut lines = Vec::new();
    lines.extend(join([
        ship.map(|ship| {
            lang.text(VesselClass::from_code(ship.ship_type).label_key())
                .to_owned()
        }),
        details
            .status
            .and_then(|status| STATUSES.get(usize::from(status)))
            .map(|id| lang.text(id).to_owned()),
    ]));
    lines.extend(join([
        ship.and_then(|ship| ship.speed_knots)
            .map(|knots| format!("{} ({knots:.1} kn)", units.speed(knots * KMH_PER_KNOT))),
        ship.map(|ship| heading_text(ship.course, lang)),
    ]));
    if let Some((port, since)) = selected.in_port {
        lines.push(lang.format(
            "ship-card-in-port",
            &[
                ("port", port.name(lang).into()),
                ("time", duration_text(lang, now - since).into()),
            ],
        ));
    }
    let left = selected.track.first().filter(|_| {
        selected.origin.is_some() && selected.in_port.is_none() && selected.track.len() > 1
    });
    let to_go = at.map(|at| length_km(&selected.ahead_from(at)));
    lines.extend(join([
        left.map(|left| {
            message(
                "ship-card-under-way",
                "time",
                duration_text(lang, now - left.unix),
            )
        }),
        to_go
            .filter(|km| *km > 0.0)
            .map(|km| message("ship-card-to-go", "distance", distance_text(km, units))),
    ]));
    if let Some(eta) = ship.and_then(|ship| ship.eta.as_deref()) {
        lines.push(message("ship-details-eta", "eta", eta.to_owned()));
    }
    // What the crew typed, where a port's name stands for it above.
    if let Some(reported) = reported.filter(|_| selected.destination.is_some()) {
        lines.push(message(
            "ship-card-reported",
            "destination",
            reported.to_owned(),
        ));
    }
    lines.extend(join([
        ship.and_then(|ship| dimensions(ship, units)),
        ship.and_then(|ship| ship.draught_m)
            .map(|draught| message("ship-card-draught", "draught", units.length(draught, 1))),
        details
            .gross_tonnage
            .map(|tonnage| message("ship-card-tonnage", "tonnage", tonnage.to_string())),
    ]));
    lines.extend(join([
        details
            .year_built
            .map(|year| message("flight-card-built", "year", year.to_string())),
        details.builder.clone(),
        details
            .flag
            .clone()
            .map(|flag| message("ship-card-flag", "flag", flag)),
    ]));
    lines.extend(join([
        details.callsign.clone(),
        details.imo.map(|imo| format!("IMO {imo}")),
        Some(format!("MMSI {}", selected.mmsi)),
    ]));
    if let Some(ship) = ship {
        let age = (now - ship.observed_unix).max(0.0);
        lines.push(message(
            "ship-card-report",
            "time",
            duration_text(lang, age),
        ));
    }
    if !selected.track_known {
        if let Some(error) = &selected.error {
            lines.push(message("flight-card-error", "error", error.clone()));
        } else if loading {
            lines.push(lang.text("flight-card-track-loading").to_owned());
        }
    }
    CardLines {
        title,
        route,
        details: lines,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use globecraft_data::vessels::{
        ports,
        voyage::{ShipDetails, ShipPoint},
    };

    #[test]
    fn the_card_tells_the_voyage_and_the_ship() {
        let point = |unix: f64, lat: f64, lon: f64| ShipPoint {
            unix,
            lat,
            lon,
            speed_knots: Some(12.0),
            after_gap: false,
        };
        let ship = SelectedShip {
            mmsi: "219542000".into(),
            ship: Some(Vessel {
                mmsi: "219542000".into(),
                name: "MAERSK LABERINTO".into(),
                lat: 51.0,
                lon: 1.5,
                course: 224.0,
                speed_knots: Some(10.0),
                ship_type: Some(70),
                destination: Some("BEANT>MAPTM".into()),
                eta: Some("12-27 12:30".into()),
                draught_m: Some(12.7),
                length_m: Some(300.0),
                beam_m: Some(45.0),
                observed_unix: 200_000.0,
            }),
            details: ShipDetails {
                imo: Some(9_526_978),
                status: Some(0),
                year_built: Some(2012),
                flag: Some("DK".into()),
                ..ShipDetails::default()
            },
            track: vec![point(0.0, 51.27, 4.34), point(200_000.0, 51.0, 1.5)].into(),
            origin: ports::destination("BEANR", (51.0, 1.5), None),
            destination: ports::destination("MAPTM", (51.0, 1.5), None),
            ahead: vec![(51.0, 1.5), (48.9, -5.8), (35.9, -5.5)].into(),
            track_known: true,
            ..SelectedShip::default()
        };
        let at = Some((51.0, 1.5));
        let card = lines(&ship, at, 200_030.0, Lang::En, DistanceUnits::Metric, false);
        assert_eq!(card.title, "MAERSK LABERINTO");
        assert_eq!(card.route, "Antwerp → Tanger-Med");
        let text = card.details.join("\n");
        for part in [
            "19 km/h (10.0 kn)",
            "Under way for 2 d 7 h",
            "km to go",
            "300 × 45 m",
            "built 2012",
            "IMO 9526978",
            "BEANT>MAPTM",
            "30 s",
        ] {
            assert!(text.contains(part), "{part} in\n{text}");
        }
        for lang in Lang::ALL {
            let card = lines(&ship, at, 200_030.0, lang, DistanceUnits::Imperial, false);
            assert!(card.details.iter().all(|line| !line.contains("ship-")));
        }
        let unknown = SelectedShip::default();
        let card = lines(&unknown, None, 0.0, Lang::En, DistanceUnits::Metric, true);
        assert_eq!(card.route, "No destination reported");
    }
}
