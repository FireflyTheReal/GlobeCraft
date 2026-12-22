//! The ship picked on the globe (F1): enlarged and ringed, with the track it has
//! sailed since it was picked (each report kept, the last sailed on to now), and a
//! Ship tab with what it is, where it is bound and when it means to arrive.
use super::App;
use super::live_layers::{VesselClass, vessel_symbol};
use eframe::egui::{self, Color32, Pos2, Rect, Shape, Stroke};
use globecraft_core::{camera::Basis, commands::VesselCommand};
use globecraft_data::vessels::Vessel;
use serde_json::{Value, json};

/// Clicks this close to a ship pick it.
const PICK_RADIUS_POINTS: f32 = 13.0;
/// The selected ship's symbol, this much larger than the others.
const SELECTED_SCALE: f32 = 1.8;
const SYMBOL_POINTS: f32 = 6.0;
const RING_POINTS: f32 = 14.0;
const TRACK_POINTS: f32 = 2.0;
const TRACK_COLOUR: Color32 = Color32::from_rgb(120, 220, 255);
const CASING: Color32 = Color32::from_rgba_premultiplied(8, 10, 16, 200);
/// A report is sailed on along its course for at most this long.
const MAX_SAIL_ON_SECS: f64 = 30.0 * 60.0;
const KM_PER_NAUTICAL_MILE: f64 = 1.852;
/// Reports this close in time are one: tiles tell a report's age to about 10 s.
const SAME_REPORT_SECS: f64 = 15.0;
/// The most reports kept in a ship's track.
const MAX_TRACK_REPORTS: usize = 2000;

/// Which ship is selected, its track, and where the ships were drawn last (to pick).
#[derive(Default)]
pub(super) struct VesselSelection {
    mmsi: Option<String>,
    /// Reports since it was picked: latitude, longitude, time.
    track: Vec<(f64, f64, f64)>,
    drawn: Vec<(Pos2, String)>,
}

impl VesselSelection {
    pub(super) fn selected(&self) -> Option<&str> {
        self.mmsi.as_deref()
    }

    pub(super) fn clear(&mut self) {
        self.mmsi = None;
        self.track.clear();
    }

    pub(super) fn set_drawn(&mut self, drawn: impl IntoIterator<Item = (Pos2, String)>) {
        self.drawn.clear();
        self.drawn.extend(drawn);
    }

    /// The ship drawn nearest `point`, within reach.
    pub(super) fn at(&self, point: Pos2, map_scale: f32) -> Option<&str> {
        let reach = (PICK_RADIUS_POINTS * map_scale).powi(2);
        self.drawn
            .iter()
            .map(|(at, mmsi)| ((point - *at).length_sq(), mmsi))
            .filter(|(distance, _)| *distance < reach)
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, mmsi)| mmsi.as_str())
    }

    /// Keeps `ship`'s report in the track when it is a new one.
    fn keep(&mut self, ship: &Vessel) {
        if self
            .track
            .last()
            .is_none_or(|last| last.2 + SAME_REPORT_SECS < ship.observed_unix)
        {
            self.track.push((ship.lat, ship.lon, ship.observed_unix));
            if self.track.len() > MAX_TRACK_REPORTS {
                self.track.remove(0);
            }
        }
    }
}

/// Where `ship` is at `unix`: its report sailed on along its course at its speed.
pub(super) fn sailed_on(ship: &Vessel, unix: f64) -> (f64, f64) {
    let age = (unix - ship.observed_unix).clamp(0.0, MAX_SAIL_ON_SECS);
    let km = ship.speed_knots.unwrap_or_default() * KM_PER_NAUTICAL_MILE * age / 3600.0;
    if km <= 0.0 {
        return (ship.lat, ship.lon);
    }
    globecraft_core::math::destination(ship.lat, ship.lon, ship.course, km)
}

impl App {
    pub(super) fn run_vessel(&mut self, command: VesselCommand) -> Result<Value, String> {
        match command {
            VesselCommand::Select(p) => {
                let mmsi = p.mmsi.0;
                let Some(ship) = self
                    .live
                    .vessels
                    .snapshot()
                    .iter()
                    .find(|ship| ship.mmsi == mmsi)
                    .cloned()
                else {
                    return Err(format!("no ship {mmsi} is loaded"));
                };
                self.close_other_cards(super::here::Card::Ship);
                let selection = &mut self.picked.vessel;
                selection.clear();
                selection.mmsi = Some(mmsi.clone());
                selection.keep(&ship);
                Ok(json!({"mmsi": mmsi, "name": ship.name}))
            }
            VesselCommand::Clear => {
                self.picked.vessel.clear();
                Ok(json!({"cleared": true}))
            }
        }
    }

    /// The selected ship's newest report, kept in its track as it comes.
    pub(super) fn selected_vessel(&mut self) -> Option<Vessel> {
        let mmsi = self.picked.vessel.selected()?;
        let ship = self
            .live
            .vessels
            .snapshot()
            .iter()
            .find(|ship| ship.mmsi == mmsi)
            .cloned()?;
        self.picked.vessel.keep(&ship);
        Some(ship)
    }

    /// The selected ship's track and enlarged, ringed symbol, above the others.
    pub(super) fn paint_selected_vessel(
        &mut self,
        painter: &egui::Painter,
        basis: &Basis,
        rect: Rect,
    ) {
        let Some(ship) = self.selected_vessel() else {
            return;
        };
        let scale = self.settings.map_scale;
        let now = globecraft_core::math::now_unix();
        let at = sailed_on(&ship, now);
        let on_screen = |lat: f64, lon: f64| basis.project(basis.surface_position(lat, lon), rect);
        let track: Vec<Pos2> = self
            .picked
            .vessel
            .track
            .iter()
            .map(|(lat, lon, _)| (*lat, *lon))
            .chain(std::iter::once(at))
            .filter_map(|(lat, lon)| on_screen(lat, lon))
            .collect();
        let mut shapes = Vec::new();
        if track.len() >= 2 {
            let width = TRACK_POINTS * scale;
            shapes.push(Shape::line(
                track.clone(),
                Stroke::new(width + 2.0 * scale, CASING),
            ));
            shapes.push(Shape::line(track, Stroke::new(width, TRACK_COLOUR)));
        }
        if let Some(centre) = on_screen(at.0, at.1) {
            shapes.push(Shape::circle_stroke(
                centre,
                RING_POINTS * scale,
                Stroke::new(1.5 * scale, TRACK_COLOUR),
            ));
            shapes.push(vessel_symbol(
                VesselClass::from_code(ship.ship_type),
                centre,
                SYMBOL_POINTS * SELECTED_SCALE * scale,
            ));
        }
        painter.extend(shapes);
    }

    /// The selected ship's details, in its tab of the side pane.
    pub(super) fn vessel_details(&mut self, ui: &mut egui::Ui) {
        let Some(ship) = self.selected_vessel() else {
            return;
        };
        let lang = self.lang;
        let name = if ship.name.is_empty() {
            lang.text("vessels-unnamed").to_owned()
        } else {
            ship.name.clone()
        };
        let route = ship.destination.as_deref().map_or_else(
            || lang.text("ship-details-unknown").to_owned(),
            |destination| lang.format("ship-details-route", &[("destination", destination.into())]),
        );
        super::selected_flight::details_heading(ui, &name, Some(&route));
        ui.horizontal(|ui| {
            super::ui::widgets::small(ui, self, "camera.follow", json!({}));
            super::ui::widgets::small_with(
                ui,
                self,
                "camera.follow",
                json!({"view": "cockpit"}),
                super::ui::widgets::Look {
                    label: Some(lang.text("follow-bridge")),
                    checked: Some(false),
                    ..super::ui::widgets::Look::default()
                },
            );
        });
        if let Some(eta) = &ship.eta {
            ui.label(lang.format("ship-details-eta", &[("eta", eta.as_str().into())]));
        }
        let tooltip = super::live_layers::vessel_tooltip(lang, &ship, self.distance_units());
        for line in tooltip.lines().skip(1) {
            ui.label(line);
        }
        ui.add_space(4.0);
        ui.small(lang.format(
            "ship-details-track",
            &[("points", self.picked.vessel.track.len().into())],
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_report_is_sailed_on_along_its_course() {
        let ship = Vessel {
            mmsi: "1".into(),
            name: String::new(),
            lat: 0.0,
            lon: 0.0,
            course: 90.0,
            speed_knots: Some(10.0),
            ship_type: None,
            destination: None,
            eta: None,
            draught_m: None,
            length_m: None,
            beam_m: None,
            observed_unix: 0.0,
        };
        // Half an hour at 10 knots: 9.26 km east.
        let (lat, lon) = sailed_on(&ship, 1800.0);
        assert!(lat.abs() < 1e-6);
        assert!(
            (lon * globecraft_core::KM_PER_DEGREE - 9.26).abs() < 0.05,
            "{lon}"
        );
        // At most half an hour on.
        assert_eq!(sailed_on(&ship, 86_400.0), (lat, lon));
        let mut selection = VesselSelection::default();
        selection.keep(&ship);
        selection.keep(&ship);
        assert_eq!(selection.track.len(), 1, "a report is kept once");
    }
}
