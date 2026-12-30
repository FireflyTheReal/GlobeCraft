//! Which photos show (`photo.filter`), chosen under their layer; and one's own photos.
use crate::app::App;
use eframe::egui;
use serde_json::json;

/// The years offered go back to here.
const FIRST_YEAR: i32 = 2014;
const INDENT_POINTS: f32 = 64.0;

impl App {
    pub(in crate::app) fn photo_filter_choice(&mut self, ui: &mut egui::Ui) {
        let lang = self.lang;
        let filter = self.settings.street_view.filter;
        let mut chosen = None;
        ui.horizontal(|ui| {
            ui.add_space(INDENT_POINTS);
            let mut round = filter.round_only;
            ui.checkbox(&mut round, lang.text("photo-filter-round"))
                .on_hover_text(lang.text("cmd-photo-filter-help"));
            if round != filter.round_only {
                chosen = Some(("photo.filter", json!({"round_only": round})));
            }
        });
        ui.horizontal(|ui| {
            ui.add_space(INDENT_POINTS);
            ui.label(lang.text("photo-filter-since"));
            let any = lang.text("photo-filter-any");
            let shown = (filter.since_year).map_or_else(|| any.to_owned(), |year| year.to_string());
            egui::ComboBox::from_id_salt("photos-since")
                .selected_text(shown)
                .show_ui(ui, |ui| {
                    let this_year = chrono::Datelike::year(&chrono::Local::now());
                    if ui
                        .selectable_label(filter.since_year.is_none(), any)
                        .clicked()
                    {
                        chosen = Some(("photo.filter", json!({"since_year": 0})));
                    }
                    for year in (FIRST_YEAR..=this_year).rev() {
                        let on = filter.since_year == Some(year);
                        if ui.selectable_label(on, year.to_string()).clicked() {
                            chosen = Some(("photo.filter", json!({"since_year": year})));
                        }
                    }
                });
        });
        ui.horizontal(|ui| {
            ui.add_space(INDENT_POINTS);
            if ui.button(lang.text("cmd-photo-own")).clicked() {
                chosen = Some(("photo.own", json!({"on": true})));
            }
        });
        if let Some((id, params)) = chosen {
            self.run_reporting(id, params);
        }
    }
}
