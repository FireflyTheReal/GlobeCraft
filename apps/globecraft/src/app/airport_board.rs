//! An airport's board (F8): a click on an airport (or `airport.board` with its code)
//! opens an Airport tab listing the planes of the live feed coming to it and leaving
//! it, nearest first, asked again every minute while the tab is open. A line picks
//! its plane. The board stays open beside a picked flight.
use super::App;
use eframe::egui::{self, Pos2, Rect};
use globecraft_core::{camera::Basis, commands::AirportCommand, layers::MapLayer};
use globecraft_data::aircraft::board::{BoardAirport, BoardFlight, board, near};
use globecraft_data::airports::{Airport, AirportKind};
use serde_json::{Value, json};
use std::sync::mpsc;
use std::time::{Duration, Instant};

/// The board is asked again this often while it shows.
const REFRESH: Duration = Duration::from_secs(60);
/// Clicks this close to an airport open its board.
const PICK_RADIUS_POINTS: f32 = 10.0;
/// Airports are picked from this close only (their symbols show from there).
const MAX_PICK_ALTITUDE_KM: f64 = 400.0;
const FEET_PER_METRE: f64 = 3.280_84;
const KM_PER_MILE: f64 = 1.609_344;

/// How far out a plane is: whole kilometres or miles.
fn how_far(units: globecraft_core::units::DistanceUnits, km: f64) -> String {
    match units {
        globecraft_core::units::DistanceUnits::Metric => format!("{km:.0} km"),
        globecraft_core::units::DistanceUnits::Imperial => format!("{:.0} mi", km / KM_PER_MILE),
    }
}

/// The airport whose board shows, and the board.
#[derive(Default)]
pub(super) struct AirportBoardState {
    /// Its code, as asked for (the airport list may still be loading).
    code: Option<String>,
    flights: Option<Result<Vec<BoardFlight>, String>>,
    asked: Option<Instant>,
    coming: Option<mpsc::Receiver<Result<Vec<BoardFlight>, String>>>,
}

impl AirportBoardState {
    pub(super) fn shown(&self) -> bool {
        self.code.is_some()
    }

    fn clear(&mut self) {
        *self = Self::default();
    }

    /// Shows `flights` as the board's answer, asked just now (tests and screenshots).
    #[cfg(test)]
    pub(super) fn show_recorded(&mut self, flights: Vec<BoardFlight>) {
        self.flights = Some(Ok(flights));
        self.asked = Some(Instant::now());
    }
}

/// What a board asks about: the airport's codes and place.
fn board_airport(airport: &Airport) -> BoardAirport {
    BoardAirport {
        codes: [&airport.iata, &airport.icao]
            .into_iter()
            .flatten()
            .map(|code| code.to_string())
            .collect(),
        lat: airport.lat,
        lon: airport.lon,
    }
}

impl App {
    pub(super) fn run_airport(&mut self, command: AirportCommand) -> Result<Value, String> {
        match command {
            AirportCommand::Board(p) => {
                let code = p.code.trim().to_ascii_uppercase();
                if !(3..=4).contains(&code.len())
                    || !code.chars().all(|c| c.is_ascii_alphanumeric())
                {
                    return Err(format!("{code} is not an airport code"));
                }
                let board = &mut self.picked.airport;
                board.clear();
                board.code = Some(code.clone());
                self.settings
                    .workspace
                    .open_right(globecraft_data::settings::workspace::PaneTab::Airport);
                Ok(json!({"code": code}))
            }
            AirportCommand::Clear => {
                self.picked.airport.clear();
                Ok(json!({"cleared": true}))
            }
        }
    }

    /// The airport shown, once the airport list has it.
    fn board_airport(&self) -> Option<Airport> {
        let code = self.picked.airport.code.as_deref()?;
        self.live.airports.airports()?.by_code(code).cloned()
    }

    /// Asks for the board when it is due, and takes the answer when it comes.
    fn update_board(&mut self, ctx: &egui::Context) {
        let state = &mut self.picked.airport;
        if let Some(answer) = state.coming.as_ref().and_then(|rx| rx.try_recv().ok()) {
            state.flights = Some(answer);
            state.coming = None;
        }
        if state.coming.is_some() || state.asked.is_some_and(|asked| asked.elapsed() < REFRESH) {
            return;
        }
        let Some(airport) = self.board_airport() else {
            return;
        };
        let airport = board_airport(&airport);
        let snapshot = self.live.aircraft.snapshot();
        let planes = near(&airport, &snapshot.aircraft);
        let (tx, rx) = mpsc::channel();
        let (wake, airports) = (ctx.clone(), self.live.airports.airports());
        self.runtime.spawn(async move {
            let answer = board(airport, planes, airports)
                .await
                .map_err(|error| error.to_string());
            let _ = tx.send(answer);
            wake.request_repaint();
        });
        let state = &mut self.picked.airport;
        state.coming = Some(rx);
        state.asked = Some(Instant::now());
        ctx.request_repaint_after(REFRESH);
    }

    /// The airport drawn nearest `point` (large and medium ones, with a code), within
    /// reach, while the Airports layer shows and the camera is close enough.
    pub(super) fn airport_at(&self, basis: &Basis, rect: Rect, point: Pos2) -> Option<String> {
        if !self.layer(MapLayer::Airports) || self.cam.alt > MAX_PICK_ALTITUDE_KM {
            return None;
        }
        let airports = self.live.airports.airports()?;
        let reach = (PICK_RADIUS_POINTS * self.settings.map_scale).powi(2);
        airports
            .iter()
            .filter(|airport| airport.kind != AirportKind::Small)
            .filter_map(|airport| {
                let surface = basis.surface_position(airport.lat, airport.lon);
                let seen = basis.project_precise(surface, rect)?;
                let distance = (point - Pos2::new(seen.x as f32, seen.y as f32)).length_sq();
                (distance < reach).then_some((distance, airport.code()))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, code)| code.to_owned())
    }

    /// The Airport tab: the planes coming and going.
    pub(super) fn airport_details(&mut self, ui: &mut egui::Ui) {
        self.update_board(ui.ctx());
        let lang = self.lang;
        let Some(code) = self.picked.airport.code.clone() else {
            return;
        };
        let airport = self.board_airport();
        let title = airport
            .as_ref()
            .map_or_else(|| code.clone(), super::live_layers::airport_label);
        super::selected_flight::details_heading(ui, &title, None);
        if airport.is_none() {
            ui.label(lang.text("airport-board-loading"));
            return;
        }
        if !self.layer(MapLayer::Flights) {
            ui.label(lang.text("airport-board-no-flights"));
            return;
        }
        let flights = match &self.picked.airport.flights {
            None => {
                ui.label(lang.text("airport-board-loading"));
                return;
            }
            Some(Err(error)) => {
                ui.label(lang.format("airport-board-error", &[("error", error.clone().into())]));
                return;
            }
            Some(Ok(flights)) => flights.clone(),
        };
        let units = self.distance_units();
        let mut picked = None;
        for (arriving, heading) in [
            (true, "airport-board-arrivals"),
            (false, "airport-board-departures"),
        ] {
            ui.add_space(6.0);
            ui.strong(lang.text(heading));
            let lines: Vec<&BoardFlight> = flights
                .iter()
                .filter(|flight| flight.arriving == arriving)
                .collect();
            if lines.is_empty() {
                ui.label(lang.text("airport-board-none"));
            }
            for flight in lines {
                let height = flight.altitude_feet.map_or_else(
                    || lang.text("airport-board-on-ground").to_owned(),
                    |feet| units.elevation(feet / FEET_PER_METRE),
                );
                let line = lang.format(
                    if arriving {
                        "airport-board-arrival"
                    } else {
                        "airport-board-departure"
                    },
                    &[
                        ("callsign", flight.callsign.clone().into()),
                        ("code", flight.other.code.clone().into()),
                        ("place", flight.other.name.clone().into()),
                        ("distance", how_far(units, flight.distance_km).into()),
                        ("height", height.into()),
                    ],
                );
                if ui.link(line).clicked() {
                    picked = Some(flight.clone());
                }
            }
        }
        ui.add_space(4.0);
        ui.small(lang.text("airport-board-source"));
        if let Some(flight) = picked {
            self.run_reporting(
                "flight.select",
                json!({"hex": flight.hex, "callsign": flight.callsign}),
            );
        }
    }
}
