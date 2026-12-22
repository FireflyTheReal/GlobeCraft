//! The Living Atlas tab of the Data Sources window: a search of Esri's list of map and
//! image services, each result with its publisher, its terms and a button that adds it
//! as a layer (`data.add`).
use super::add_data::Pending;
use crate::app::App;
use eframe::egui::{self, RichText, Ui};
use globecraft_data::user_data::{AtlasItem, UserSource, search_atlas};
use serde_json::json;

const SMALL_PRINT_POINTS: f32 = 11.0;
const SEARCH_FIELD_POINTS: f32 = 380.0;
/// Room for a row's button beside its text (points).
const BUTTON_COLUMN_POINTS: f32 = 90.0;
/// Searches offered before one was made.
const SUGGESTIONS: [&str; 8] = [
    "atlas-suggestion-land-cover",
    "atlas-suggestion-drought",
    "atlas-suggestion-soil",
    "atlas-suggestion-population",
    "atlas-suggestion-ocean",
    "atlas-suggestion-geology",
    "atlas-suggestion-forest",
    "atlas-suggestion-hillshade",
];

#[derive(Default)]
pub(in crate::app) struct AtlasSearch {
    query: String,
    /// A search to make when the page is next shown.
    due: bool,
    results: Pending<Vec<AtlasItem>>,
}

impl AtlasSearch {
    pub(in crate::app) fn about(query: &str) -> Self {
        Self {
            query: query.to_owned(),
            due: !query.trim().is_empty(),
            ..Self::default()
        }
    }
}

impl App {
    /// The Living Atlas tab.
    pub(super) fn atlas_page(&mut self, ui: &mut Ui, search: &mut AtlasSearch) {
        let lang = self.lang;
        search.results.poll();
        ui.weak(lang.text("atlas-intro"));
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            let field = ui.add(
                egui::TextEdit::singleline(&mut search.query)
                    .hint_text(lang.text("atlas-search-hint"))
                    .desired_width(SEARCH_FIELD_POINTS),
            );
            let entered = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            let clicked = ui.button(lang.text("atlas-search-action")).clicked();
            if (entered || clicked) && !search.query.trim().is_empty() {
                search.due = true;
            }
            if search.results.running() {
                ui.spinner();
            }
        });
        if search.results.result.is_none() && !search.results.running() {
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                for key in SUGGESTIONS {
                    if ui.small_button(lang.text(key)).clicked() {
                        // Searched in English, as nearly every service is described.
                        search.query = globecraft_core::language::Lang::En.text(key).to_owned();
                        search.due = true;
                    }
                }
            });
        }
        if std::mem::take(&mut search.due) {
            let query = search.query.clone();
            search.results.start(&self.runtime, ui.ctx(), async move {
                search_atlas(query).await.map_err(|error| error.to_string())
            });
        }
        ui.add_space(8.0);
        match &search.results.result {
            Some(Ok(items)) if items.is_empty() => {
                ui.label(lang.text("atlas-nothing-found"));
            }
            Some(Ok(items)) => {
                for item in items {
                    self.atlas_row(ui, item);
                }
            }
            Some(Err(error)) => {
                ui.colored_label(
                    ui.visuals().error_fg_color,
                    lang.format("add-data-test-failed", &[("error", error.as_str().into())]),
                );
            }
            None => {}
        }
    }

    /// Whether a layer shows the service at `address`.
    fn shows_service(&self, address: &str) -> bool {
        self.settings.user_layers.iter().any(|layer| {
            matches!(&layer.source, UserSource::Tiles { template, .. }
                if template.strip_prefix(address).is_some_and(|rest| rest.starts_with('/')))
        })
    }

    fn atlas_row(&mut self, ui: &mut Ui, item: &AtlasItem) {
        let lang = self.lang;
        let small = |text: &str| RichText::new(text).size(SMALL_PRINT_POINTS).weak();
        let mut add = false;
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width((ui.available_width() - BUTTON_COLUMN_POINTS).max(120.0));
                ui.label(RichText::new(&item.title).strong());
                if !item.summary.is_empty() {
                    ui.label(&item.summary);
                }
                if !item.credit.is_empty() {
                    ui.label(small(&item.credit));
                }
                let terms = if item.licence.is_empty() {
                    lang.text("atlas-no-terms")
                } else {
                    &item.licence
                };
                ui.label(small(
                    &lang.format("atlas-terms", &[("terms", terms.into())]),
                ));
                ui.hyperlink_to(
                    RichText::new(lang.text("atlas-item-page")).size(SMALL_PRINT_POINTS),
                    item.page(),
                );
            });
            if self.user_layers.arcgis.asks(&item.url) {
                ui.spinner();
            } else if self.shows_service(&item.url) {
                ui.label(lang.text("add-data-added-label"));
            } else {
                add = ui.button(lang.text("add-data-add-action")).clicked();
            }
        });
        if add {
            self.run_reporting(
                "data.add",
                json!({"kind": "arcgis", "url": item.url, "name": item.title,
                       "attribution": item.credit}),
            );
        }
        ui.separator();
    }
}
