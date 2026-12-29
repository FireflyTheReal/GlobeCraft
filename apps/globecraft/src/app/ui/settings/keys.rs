//! Settings -> Keys (roadmap adapter D): one field per service that needs a key, with
//! what it is for and where a free one is had. Keys are saved apart from the
//! settings, readable by the user only (`globecraft_data::keys`).
use crate::app::App;
use eframe::egui;
use globecraft_data::keys::{self, SERVICES};

impl App {
    /// The typed key of a service.
    pub(in crate::app) fn key_buffer(&mut self, id: &'static str) -> &mut String {
        self.keys.edit(id)
    }

    /// Settings reset or imported: where the keys live (keychain or files) is this
    /// machine's state, not a preference to carry over. Taking the new value without
    /// moving them lost every key at the next start (audit 2026-12-01).
    pub(in crate::app) fn replace_settings(
        &mut self,
        mut settings: globecraft_data::settings::Settings,
    ) {
        settings.keys_in_keychain = self.settings.keys_in_keychain;
        self.settings = settings;
    }

    /// Takes a typed key into use and saves the keys in the background.
    pub(in crate::app) fn store_key(&mut self, id: &'static str) {
        let value = self.key_buffer(id).clone();
        keys::set(id, &value);
        self.runtime.handle().spawn_blocking(move || {
            if let Err(error) = keys::save() {
                globecraft_data::log_line!("Saving the service keys failed: {error}");
            }
        });
    }

    pub(in crate::app) fn settings_keys(&mut self, ui: &mut egui::Ui) {
        let lang = self.lang;
        ui.weak(lang.text("settings-keys-intro"));
        if globecraft_data::secret_store::available() {
            let mut on = self.settings.keys_in_keychain;
            if ui
                .checkbox(&mut on, lang.text("settings-keys-keychain"))
                .on_hover_text(lang.text("settings-keys-keychain-help"))
                .changed()
            {
                self.settings.keys_in_keychain = on;
                self.runtime.handle().spawn_blocking(move || {
                    if let Err(error) = keys::move_to_keychain(on) {
                        globecraft_data::log_line!("Moving the keys failed: {error}");
                    }
                });
            }
        }
        for service in SERVICES {
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                ui.label(egui::RichText::new(lang.text(service.name_key)).strong());
                ui.hyperlink_to(lang.text("settings-keys-get-one"), service.signup_url);
            });
            ui.weak(lang.text(service.help_key));
            if keys::from_environment(service.id) {
                ui.weak(lang.format(
                    "settings-keys-from-environment",
                    &[(
                        "variable",
                        format!("GLOBECRAFT_{}_KEY", service.id.to_ascii_uppercase()).into(),
                    )],
                ));
                continue;
            }
            if keys::own(service.id).is_none() && keys::built_in(service.id).is_some() {
                ui.weak(lang.text("settings-keys-built-in"));
            }
            let changed = ui
                .add(
                    egui::TextEdit::singleline(self.key_buffer(service.id))
                        .password(true)
                        .hint_text(lang.text("settings-keys-hint"))
                        .desired_width(320.0),
                )
                .changed();
            if changed {
                self.store_key(service.id);
            }
        }
    }
}
