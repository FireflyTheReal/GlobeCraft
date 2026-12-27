//! The Services tab of the Data Sources window: any open service or data portal by its
//! address, or one of those listed, and what it has, each with a button that adds it as
//! a layer or looks further into it (`data.services`).
use super::add_data::Pending;
use crate::app::App;
use eframe::egui::{self, RichText, Ui};
use globecraft_data::user_data::services::{CATALOGUES, Gives, Listing, Offer, look};
use globecraft_data::user_data::{UserLayer, UserSource};

const SMALL_PRINT_POINTS: f32 = 11.0;
const ADDRESS_FIELD_POINTS: f32 = 430.0;
const WORDS_FIELD_POINTS: f32 = 240.0;
/// Room for a row's button beside its text (points).
const BUTTON_COLUMN_POINTS: f32 = 100.0;
/// Offers drawn at most: more words make fewer of them.
const MOST_ROWS: usize = 80;

#[derive(Default)]
pub(in crate::app) struct ServiceSearch {
    address: String,
    words: String,
    /// Looked at when the page is next shown.
    due: bool,
    found: Pending<Listing>,
    /// The addresses looked at before this one, to go back to.
    before: Vec<String>,
}

impl ServiceSearch {
    pub(in crate::app) fn at(address: &str, words: &str) -> Self {
        Self {
            address: address.to_owned(),
            words: words.to_owned(),
            due: !address.trim().is_empty(),
            ..Self::default()
        }
    }

    fn go_to(&mut self, address: &str) {
        let left = std::mem::replace(&mut self.address, address.to_owned());
        if !left.trim().is_empty() && self.found.result.is_some() {
            self.before.push(left);
        }
        self.due = true;
    }

    /// The offers that answer the words, unless the service searched for them itself.
    fn answers(&self) -> Vec<&Offer> {
        let Some(Ok(listing)) = &self.found.result else {
            return Vec::new();
        };
        (listing.offers.iter())
            .filter(|offer| listing.searched || offer.is_about(&self.words))
            .collect()
    }
}

/// What a click in a row asks for.
enum Chosen {
    Add(Offer),
    Look(String),
}

impl App {
    /// The Services tab; the layer added in it.
    pub(super) fn services_page(
        &mut self,
        ui: &mut Ui,
        search: &mut ServiceSearch,
    ) -> Option<UserLayer> {
        let lang = self.lang;
        search.found.poll();
        ui.weak(lang.text("services-intro"));
        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            for (name, address) in CATALOGUES {
                let chosen = search.address == address;
                if ui.selectable_label(chosen, name).clicked() {
                    search.go_to(address);
                }
            }
        });
        ui.add_space(6.0);
        let enter = ui.input(|input| input.key_pressed(egui::Key::Enter));
        ui.horizontal(|ui| {
            let back = !search.before.is_empty()
                && ui
                    .button("‹")
                    .on_hover_text(lang.text("services-back"))
                    .clicked();
            if back && let Some(before) = search.before.pop() {
                search.address = before;
                search.due = true;
            }
            let field = ui.add(
                egui::TextEdit::singleline(&mut search.address)
                    .hint_text(lang.text("services-address-hint"))
                    .desired_width(ADDRESS_FIELD_POINTS),
            );
            search.due |= field.lost_focus() && enter;
        });
        ui.horizontal(|ui| {
            let field = ui.add(
                egui::TextEdit::singleline(&mut search.words)
                    .hint_text(lang.text("services-words-hint"))
                    .desired_width(WORDS_FIELD_POINTS),
            );
            search.due |= field.lost_focus() && enter;
            search.due |= ui.button(lang.text("atlas-search-action")).clicked();
            if search.found.running() {
                ui.spinner();
            }
        });
        if std::mem::take(&mut search.due) && !search.address.trim().is_empty() {
            let (address, words) = (search.address.clone(), search.words.clone());
            let near = self.view_box();
            search.found.start(&self.runtime, ui.ctx(), async move {
                let found = look(address, words, near).await;
                found.map_err(|error| error.to_string())
            });
        }
        ui.add_space(8.0);
        if let Some(Err(error)) = &search.found.result {
            ui.colored_label(
                ui.visuals().error_fg_color,
                lang.format("add-data-test-failed", &[("error", error.as_str().into())]),
            );
        }
        let answers = search.answers();
        let mut chosen = None;
        for offer in answers.iter().take(MOST_ROWS) {
            if let Some(choice) = self.offer_row(ui, offer) {
                chosen = Some(choice);
            }
        }
        if answers.len() > MOST_ROWS {
            let more = (answers.len() - MOST_ROWS).to_string();
            ui.weak(lang.format("services-more", &[("count", more.into())]));
        } else if answers.is_empty() && matches!(search.found.result, Some(Ok(_))) {
            ui.label(lang.text("services-nothing"));
        }
        match chosen? {
            Chosen::Look(address) => {
                search.go_to(&address);
                None
            }
            Chosen::Add(offer) => {
                let Gives::Layer(source) = offer.gives else {
                    return None;
                };
                Some(UserLayer {
                    id: 0,
                    name: offer.title,
                    source,
                    visible: true,
                    opacity: 1.0,
                    attribution: offer.credit,
                    color: "#ffb000".into(),
                    preset: None,
                })
            }
        }
    }

    fn offer_row(&self, ui: &mut Ui, offer: &Offer) -> Option<Chosen> {
        let lang = self.lang;
        let small = |text: &str| RichText::new(text).size(SMALL_PRINT_POINTS).weak();
        let mut chosen = None;
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width((ui.available_width() - BUTTON_COLUMN_POINTS).max(120.0));
                ui.label(RichText::new(&offer.title).strong());
                if !offer.summary.is_empty() {
                    ui.label(&offer.summary);
                }
                let kind = lang.text(match &offer.gives {
                    Gives::Layer(UserSource::Tiles { .. }) => "services-kind-map",
                    Gives::Layer(UserSource::Features { .. }) => "services-kind-features",
                    Gives::Service(_) => "services-kind-service",
                });
                let credit = (!offer.credit.is_empty()).then_some(offer.credit.as_str());
                let told: Vec<&str> = std::iter::once(kind).chain(credit).collect();
                ui.label(small(&told.join(" · ")));
                if !offer.licence.is_empty() {
                    let terms = [("terms", offer.licence.as_str().into())];
                    ui.label(small(&lang.format("atlas-terms", &terms)));
                }
            });
            match &offer.gives {
                Gives::Service(address) => {
                    if ui.button(lang.text("services-open-action")).clicked() {
                        chosen = Some(Chosen::Look(address.clone()));
                    }
                }
                Gives::Layer(source) => {
                    let mut layers = self.settings.user_layers.iter();
                    if layers.any(|layer| layer.source == *source) {
                        ui.label(lang.text("add-data-added-label"));
                    } else if ui.button(lang.text("add-data-add-action")).clicked() {
                        chosen = Some(Chosen::Add(offer.clone()));
                    }
                }
            }
        });
        ui.separator();
        chosen
    }
}
