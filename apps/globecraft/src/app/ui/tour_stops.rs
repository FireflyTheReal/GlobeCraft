//! A selected tour's stops in Places, each editable in place: go to it, give it the
//! view now, its flight and pause, earlier or later, remove it; and a stop added from
//! the view now. Every change is a `tour.*` command.
use super::widgets::icon_button;
use crate::app::App;
use eframe::egui;
use globecraft_core::tour::{MAX_FLY_SECS, MAX_WAIT_SECS, MIN_FLY_SECS, TourStop};
use serde_json::{Value, json};

/// One stop's two rows.
pub(in crate::app) const TOUR_STOP_ROWS_POINTS: f32 = 58.0;
/// The stops listed take at most this height; more scroll.
pub(in crate::app) const TOUR_STOPS_MAX_HEIGHT_POINTS: f32 = 240.0;
/// The Add Stop row under them.
pub(in crate::app) const TOUR_ADD_STOP_ROW_POINTS: f32 = 30.0;
/// A drag over a time field moves it this many seconds per point.
const SECONDS_PER_DRAG_POINT: f64 = 0.05;
const TIME_FIELD_WIDTH_POINTS: f32 = 48.0;

/// The height the stops take in the pane, with the Add Stop row.
pub(in crate::app) fn tour_stops_height(stops: usize) -> f32 {
    (stops as f32 * TOUR_STOP_ROWS_POINTS).min(TOUR_STOPS_MAX_HEIGHT_POINTS)
        + TOUR_ADD_STOP_ROW_POINTS
}

impl App {
    pub(in crate::app) fn tour_stops(&mut self, ui: &mut egui::Ui, stops: &[TourStop]) {
        let lang = self.lang;
        let units = self.distance_units();
        let mut run: Option<(&str, Value)> = None;
        egui::ScrollArea::vertical()
            .id_salt("tour-stops")
            .max_height(TOUR_STOPS_MAX_HEIGHT_POINTS)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                let last = stops.len();
                for (index, stop) in stops.iter().enumerate() {
                    let number = index + 1;
                    let mut place = self
                        .settings
                        .coordinate_display
                        .format(stop.cam.lat, stop.cam.lon)
                        .unwrap_or_default();
                    place = format!("{number}. {place} · {}", units.altitude(stop.cam.alt));
                    if let Some(time) = stop.time {
                        place = format!("{place} · {}", globecraft_core::time::format_utc(time));
                    }
                    let go = ui
                        .add(egui::Button::selectable(false, place).truncate())
                        .on_hover_text(lang.text("cmd-tour-go-to-stop-help"));
                    if go.clicked() {
                        run = Some(("tour.goToStop", json!({"stop": number})));
                    }
                    ui.horizontal(|ui| {
                        let mut fly = stop.fly_secs;
                        let mut wait = stop.wait_secs;
                        ui.label(lang.text("tour-stop-fly-label"));
                        let flown = ui
                            .add_sized(
                                [TIME_FIELD_WIDTH_POINTS, ui.spacing().interact_size.y],
                                egui::DragValue::new(&mut fly)
                                    .range(MIN_FLY_SECS..=MAX_FLY_SECS)
                                    .speed(SECONDS_PER_DRAG_POINT)
                                    .max_decimals(1)
                                    .suffix(" s"),
                            )
                            .on_hover_text(lang.text("cmd-tour-time-stop-help"));
                        ui.label(lang.text("tour-stop-wait-label"));
                        let waited = ui
                            .add_sized(
                                [TIME_FIELD_WIDTH_POINTS, ui.spacing().interact_size.y],
                                egui::DragValue::new(&mut wait)
                                    .range(0.0..=MAX_WAIT_SECS)
                                    .speed(SECONDS_PER_DRAG_POINT)
                                    .max_decimals(1)
                                    .suffix(" s"),
                            )
                            .on_hover_text(lang.text("cmd-tour-time-stop-help"));
                        if flown.changed() || waited.changed() {
                            run = Some((
                                "tour.timeStop",
                                json!({"stop": number, "fly_secs": fly, "wait_secs": wait}),
                            ));
                        }
                        let buttons: [(&str, &str, &str, Value, bool); 4] = [
                            (
                                "camera",
                                "cmd-tour-update-stop",
                                "tour.updateStop",
                                json!({"stop": number}),
                                true,
                            ),
                            (
                                "up",
                                "tour-stop-earlier",
                                "tour.moveStop",
                                json!({"stop": number, "to": number - 1}),
                                number > 1,
                            ),
                            (
                                "down",
                                "tour-stop-later",
                                "tour.moveStop",
                                json!({"stop": number, "to": number + 1}),
                                number < last,
                            ),
                            (
                                "delete",
                                "cmd-tour-remove-stop",
                                "tour.removeStop",
                                json!({"stop": number}),
                                true,
                            ),
                        ];
                        for (icon, hover, id, params, enabled) in buttons {
                            let clicked = ui
                                .add_enabled_ui(enabled, |ui| {
                                    icon_button(ui, icon, lang.text(hover))
                                })
                                .inner
                                .clicked();
                            if clicked {
                                run = Some((id, params));
                            }
                        }
                    });
                    ui.add_space(4.0);
                }
            });
        super::widgets::small(ui, self, "tour.addStop", Value::Null);
        if let Some((id, params)) = run {
            self.run_reporting(id, params);
        }
    }
}
