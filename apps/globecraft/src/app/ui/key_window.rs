//! The window that asks for a service's key when something that uses one is switched on
//! without it (Julien, 2026-12-29). Where a free source works alone it says what each
//! gives, and that choice is kept; a layer that shows nothing without its key goes off
//! again when none is typed. `ui.key` opens it for any service.
use super::surface::{Surface, Width};
use super::theme::semibold;
use crate::app::App;
use eframe::egui::{self, RichText};
use globecraft_core::layers::MapLayer;
use globecraft_data::keys::{self, KeyedService};

/// An open question for a key.
pub(in crate::app) struct KeyAsk {
    service: &'static KeyedService,
    /// The layer switched on, when it shows nothing without the key.
    only_with_key: Option<MapLayer>,
    /// What shows without the key: a translation key.
    free: Option<&'static str>,
    typed: String,
    /// The field has had the keyboard's focus once.
    focused: bool,
}

/// What became of the question this frame.
enum Answer {
    Use,
    WithoutKey,
    Close,
}

/// The service whose key `layer` can use, and what it shows without one (`None`:
/// nothing).
fn wanted(layer: MapLayer) -> Option<(&'static str, Option<&'static str>)> {
    match layer {
        MapLayer::Traffic => Some((keys::TOMTOM, None)),
        MapLayer::AirQuality => Some((keys::OPENAQ, None)),
        MapLayer::StreetPhotos => Some((keys::MAPILLARY, Some("key-free-street-photos"))),
        MapLayer::Lightning => Some((keys::EUMETSAT, Some("key-free-lightning"))),
        MapLayer::Webcams => Some((keys::WINDY, Some("key-free-webcams"))),
        _ => None,
    }
}

/// What a service's key brings, for the ones a layer asks for; the others say it in
/// their line in Settings.
fn gain(service: &KeyedService) -> &'static str {
    match service.id {
        keys::TOMTOM => "key-gain-tomtom",
        keys::OPENAQ => "key-gain-openaq",
        keys::MAPILLARY => "key-gain-mapillary",
        keys::EUMETSAT => "key-gain-eumetsat",
        keys::WINDY => "key-gain-windy",
        _ => service.help_key,
    }
}

impl App {
    /// Asks for `service`'s key.
    pub(in crate::app) fn ask_for_key(&mut self, service: &'static KeyedService) {
        self.windows.key = Some(KeyAsk {
            service,
            only_with_key: None,
            free: None,
            typed: self.keys.get(service.id).to_owned(),
            focused: false,
        });
    }

    /// `layer` was switched on: asks for the key it can use when there is none, unless
    /// the user chose to go without. Returns the service asked for.
    pub(in crate::app) fn ask_for_layer_key(&mut self, layer: MapLayer) -> Option<&'static str> {
        let (id, free) = wanted(layer)?;
        let declined = free.is_some() && self.settings.without_keys.iter().any(|kept| kept == id);
        if declined || keys::get(id).is_some() {
            return None;
        }
        self.ask_for_key(keys::service(id)?);
        if let Some(ask) = &mut self.windows.key {
            ask.free = free;
            ask.only_with_key = free.is_none().then_some(layer);
        }
        Some(id)
    }

    pub(in crate::app) fn key_window(&mut self, ctx: &egui::Context) {
        let Some(mut ask) = self.windows.key.take() else {
            return;
        };
        let lang = self.lang;
        let service = lang.text(ask.service.name_key);
        let title = lang.format("key-window-title", &[("service", service.into())]);
        let (open, answer) =
            Surface::dialog("service-key", &title, Width::Medium).show(ctx, lang, |ui| {
                let mut answer = None;
                if let Some(free) = ask.free {
                    ui.label(RichText::new(lang.text("key-window-without")).font(semibold(13.0)));
                    ui.label(lang.text(free));
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new(
                            lang.format("key-window-with", &[("service", service.into())]),
                        )
                        .font(semibold(13.0)),
                    );
                    ui.label(lang.text(gain(ask.service)));
                } else {
                    ui.label(lang.text(gain(ask.service)));
                    ui.label(lang.format("key-window-needed", &[("service", service.into())]));
                }
                ui.add_space(8.0);
                ui.hyperlink_to(lang.text("settings-keys-get-one"), ask.service.signup_url);
                ui.add_space(4.0);
                let field = ui.add(
                    egui::TextEdit::singleline(&mut ask.typed)
                        .password(true)
                        .hint_text(lang.text("settings-keys-hint"))
                        .desired_width(f32::INFINITY),
                );
                super::widgets::name_widget(&field, lang.text("settings-keys-hint"));
                if !std::mem::replace(&mut ask.focused, true) {
                    field.request_focus();
                }
                let ready = !ask.typed.trim().is_empty();
                if ready
                    && field.lost_focus()
                    && ui.input(|input| input.key_pressed(egui::Key::Enter))
                {
                    answer = Some(Answer::Use);
                }
                ui.add_space(4.0);
                ui.weak(lang.format("key-window-kept", &[("service", service.into())]));
                ui.separator();
                let row = egui::vec2(ui.available_width(), ui.spacing().interact_size.y);
                let from_the_right = egui::Layout::right_to_left(egui::Align::Center);
                ui.allocate_ui_with_layout(row, from_the_right, |ui| {
                    let use_key = egui::Button::new(lang.text("key-window-use"));
                    if ui.add_enabled(ready, use_key).clicked() {
                        answer = Some(Answer::Use);
                    }
                    let (label, meaning) = match ask.free {
                        Some(_) => ("key-window-go-without", Answer::WithoutKey),
                        None => ("key-window-not-now", Answer::Close),
                    };
                    if ui.button(lang.text(label)).clicked() {
                        answer = Some(meaning);
                    }
                });
                answer
            });
        match answer.flatten() {
            Some(Answer::Use) => {
                let id = ask.service.id;
                ask.typed.trim().clone_into(self.keys.edit(id));
                self.store_key(id);
            }
            Some(Answer::WithoutKey) => {
                self.settings.without_keys.push(ask.service.id.to_owned());
            }
            None if open => self.windows.key = Some(ask),
            Some(Answer::Close) | None => {
                if let Some(layer) = ask.only_with_key {
                    self.settings.set_layer_visible(layer, false);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every layer that names a service asks for one that takes a key, with its texts.
    #[test]
    fn layers_ask_for_services_that_exist() {
        let mut asking = 0;
        for layer in MapLayer::ALL {
            let Some((id, free)) = wanted(layer) else {
                continue;
            };
            asking += 1;
            let service = keys::service(id).expect("a service that takes a key");
            for key in [Some(gain(service)), free].into_iter().flatten() {
                for lang in globecraft_core::language::Lang::ALL {
                    assert_ne!(lang.text(key), key, "{} in {}", key, lang.code());
                }
            }
        }
        assert_eq!(asking, 5);
    }
}
