//! The Tour panel (Capture › Tour): the tour being made or edited, recorded straight
//! into its stops, played, stopped and resumed; each stop editable in place: go to it,
//! play from it, give it the view now, its flight and pause, earlier or later, remove
//! it; and a stop added from the view now. Every change is a `tour.*` command.
use super::widgets::{Look, icon_button, small, small_with};
use crate::app::App;
use eframe::egui;
use globecraft_core::placemark::PlaceItem;
use globecraft_core::tour::{MAX_FLY_SECS, MAX_WAIT_SECS, MIN_FLY_SECS, TourStop};
use serde_json::{Value, json};

/// A drag over a time field moves it this many seconds per point.
const SECONDS_PER_DRAG_POINT: f64 = 0.05;
const TIME_FIELD_WIDTH_POINTS: f32 = 48.0;
const TOUR_CHOOSER_WIDTH_POINTS: f32 = 180.0;

impl App {
    pub(in crate::app) fn tour_pane(&mut self, ui: &mut egui::Ui) {
        let lang = self.lang;
        let mut tours: Vec<(u64, String)> = Vec::new();
        self.places.items.walk(|_, node| {
            if let PlaceItem::Tour(tour) = &node.item {
                tours.push((node.id(), tour.name.clone()));
            }
        });
        let selected = self.tour_named_id();
        ui.horizontal_wrapped(|ui| {
            small(ui, self, "tour.new", Value::Null);
            small(ui, self, "tour.record", Value::Null);
        });
        if tours.is_empty() {
            ui.weak(lang.text("tour-pane-none"));
            return;
        }
        ui.horizontal(|ui| {
            ui.label(lang.text("tour-pane-choose"));
            let shown = selected
                .and_then(|id| tours.iter().find(|(tour, _)| *tour == id))
                .map_or("—", |(_, name)| name.as_str());
            egui::ComboBox::from_id_salt("tour-chooser")
                .width(TOUR_CHOOSER_WIDTH_POINTS)
                .selected_text(shown)
                .show_ui(ui, |ui| {
                    for (id, name) in &tours {
                        if ui.selectable_label(selected == Some(*id), name).clicked() {
                            self.places.selection = Some(*id);
                        }
                    }
                });
            // The chosen tour is the selected place: removed as Places removes it
            // (Edit › Undo brings it back).
            if selected.is_some() {
                small_with(
                    ui,
                    self,
                    "places.remove",
                    Value::Null,
                    Look {
                        label: Some(lang.text("tour-pane-delete")),
                        help: Some(lang.text("tour-pane-delete-help")),
                        ..Look::default()
                    },
                );
            }
        });
        let Some(id) = selected else {
            return;
        };
        let Some((name, stops, seconds)) = self.places.items.find_mut(id).and_then(|node| {
            let PlaceItem::Tour(tour) = &mut node.item else {
                return None;
            };
            let edit =
                ui.add(egui::TextEdit::singleline(&mut tour.name).desired_width(f32::INFINITY));
            super::widgets::name_widget(&edit, lang.text("placemarks-name-placeholder"));
            Some((tour.name.clone(), tour.stops.clone(), tour.duration_secs()))
        }) else {
            return;
        };
        let _ = name;
        ui.label(lang.format(
            "tour-stops-label",
            &[
                ("count", stops.len().into()),
                ("seconds", format!("{seconds:.0}").into()),
            ],
        ));
        ui.horizontal_wrapped(|ui| {
            small(ui, self, "tour.play", Value::Null);
            small(ui, self, "tour.stop", Value::Null);
            small(ui, self, "tour.resume", Value::Null);
            small(ui, self, "tour.prerender", Value::Null);
            small(ui, self, "tour.exportMovie", Value::Null);
        });
        match self.prerender_progress() {
            Some((tour, done, movie)) if tour == id => {
                let message = if movie {
                    "tour-pane-movie-progress"
                } else {
                    "tour-pane-prerendering"
                };
                ui.add(egui::ProgressBar::new(done).text(lang.format(
                    message,
                    &[("percent", format!("{:.0}", done * 100.0).into())],
                )));
            }
            _ => {
                if self.selected_tour_prerendered() {
                    ui.label(lang.text("tour-pane-prerendered"));
                }
            }
        }
        if self
            .places
            .recording
            .as_ref()
            .is_some_and(|(tour, _)| *tour == id)
        {
            ui.colored_label(ui.visuals().warn_fg_color, lang.text("tour-pane-recording"));
        }
        ui.separator();
        self.tour_stops(ui, id, &stops);
    }

    /// The selected tour's node, if a tour is selected.
    fn tour_named_id(&self) -> Option<u64> {
        let id = self.places.selection?;
        matches!(
            self.places.items.find(id).map(|node| &node.item),
            Some(PlaceItem::Tour(_))
        )
        .then_some(id)
    }

    /// The stops of tour `id`, the one played or recorded marked.
    fn tour_stops(&mut self, ui: &mut egui::Ui, id: u64, stops: &[TourStop]) {
        let lang = self.lang;
        let units = self.distance_units();
        let mut run: Option<(&str, Value)> = None;
        let current = match (&self.places.playing, &self.places.recording) {
            (Some(playing), _) if playing.id == id => Some(playing.stop_index()),
            (_, Some((tour, _))) if *tour == id => stops.len().checked_sub(1),
            _ => None,
        };
        ui.scope(|ui| {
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
                    .add(egui::Button::selectable(current == Some(index), place).truncate())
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
                    let buttons: [(&str, &str, &str, Value, bool); 5] = [
                        (
                            "run",
                            "tour-stop-play-from",
                            "tour.play",
                            json!({"from": number}),
                            true,
                        ),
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
                            .add_enabled_ui(enabled, |ui| icon_button(ui, icon, lang.text(hover)))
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
