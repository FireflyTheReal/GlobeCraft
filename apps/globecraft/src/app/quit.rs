//! Quitting with unsaved places (E1). The window's close button, ⌘Q and `app.quit` all
//! end in one close request; while the places differ from what their file holds, the
//! request is cancelled and the user is asked: Save, Don't Save or Cancel. Save writes
//! them to their file as `places.save` does, and the app closes once that write landed.
use super::App;
use super::ui::theme::{Tokens, semibold};
use eframe::egui;
use serde_json::{Value, json};

/// Where a quit stands.
#[derive(Debug, Default, PartialEq)]
pub(super) enum QuitAsk {
    /// No quit under way.
    #[default]
    Idle,
    /// The dialog is open; `error` holds why a save for it failed.
    Asking { error: Option<String> },
    /// The places are being saved; the app closes when the write lands.
    Saving,
    /// Decided: the next close request goes through.
    Leaving,
}

/// What a close request does.
#[derive(Debug, PartialEq)]
pub(super) enum OnClose {
    Close,
    Ask,
}

impl QuitAsk {
    /// A close request arrived; `unsaved` says whether the places differ from their file.
    pub(super) fn on_close(&mut self, unsaved: impl FnOnce() -> bool) -> OnClose {
        match self {
            QuitAsk::Leaving => OnClose::Close,
            QuitAsk::Saving | QuitAsk::Asking { .. } => OnClose::Ask,
            QuitAsk::Idle if unsaved() => {
                *self = QuitAsk::Asking { error: None };
                OnClose::Ask
            }
            QuitAsk::Idle => OnClose::Close,
        }
    }

    /// A places save finished; `queue_empty` when no other save is still running.
    /// Whether the app should close now.
    pub(super) fn save_landed(&mut self, result: Result<(), String>, queue_empty: bool) -> bool {
        if *self != QuitAsk::Saving {
            return false;
        }
        match result {
            Err(error) => {
                *self = QuitAsk::Asking { error: Some(error) };
                false
            }
            Ok(()) if queue_empty => {
                *self = QuitAsk::Leaving;
                true
            }
            Ok(()) => false,
        }
    }
}

impl App {
    /// Cancels a close request while the places have unsaved changes, and asks.
    /// An update's restart has saved them already and closes as it is.
    pub(super) fn guard_close(&mut self, ctx: &egui::Context) {
        if !ctx.input(|i| i.viewport().close_requested())
            || self
                .updates
                .restart
                .request
                .requested
                .load(std::sync::atomic::Ordering::Acquire)
        {
            return;
        }
        let places = &mut self.places;
        let (items, saved) = (&places.items, &places.saved);
        if places.quit.on_close(|| items != saved) == OnClose::Ask {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
        }
    }

    /// `app.quit`: closes the window (asked first when places are unsaved); `places`
    /// answers that question beforehand: `save` or `discard`.
    pub(super) fn quit(&mut self, places: Option<&str>) -> Result<Value, String> {
        let close = |app: &App| app.ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        match places {
            None => {
                close(self);
                Ok(json!({}))
            }
            Some("discard") => {
                self.places.quit = QuitAsk::Leaving;
                close(self);
                Ok(json!({"places": "discarded"}))
            }
            Some("save") if !self.places.unsaved() => {
                self.places.quit = QuitAsk::Leaving;
                close(self);
                Ok(json!({"places": "unchanged"}))
            }
            Some("save") => {
                let path = self.resolve_kml_path(&self.places.kml_path.clone());
                if let Err(error) = self.submit_kml_save(path.clone()) {
                    let error = error.to_string();
                    self.places.quit = QuitAsk::Asking {
                        error: Some(error.clone()),
                    };
                    return Err(error);
                }
                self.places.quit = QuitAsk::Saving;
                Ok(json!({"saving": path}))
            }
            Some(other) => Err(format!("places must be save or discard, not '{other}'")),
        }
    }

    /// A places save finished: closes the app when it was the quit's.
    pub(super) fn quit_save_landed(&mut self, result: Result<(), String>) {
        let queue_empty = self.places.pending_saves.is_empty();
        if self.places.quit.save_landed(result, queue_empty) {
            self.ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }

    /// The question asked before quitting with unsaved places.
    pub(super) fn quit_dialog(&mut self, ctx: &egui::Context) {
        let (saving, error) = match &self.places.quit {
            QuitAsk::Asking { error } => (false, error.clone()),
            QuitAsk::Saving => (true, None),
            QuitAsk::Idle | QuitAsk::Leaving => return,
        };
        let lang = self.lang;
        let t = Tokens::get(ctx);
        let file = std::path::Path::new(&self.places.kml_path)
            .file_name()
            .map_or_else(
                || self.places.kml_path.clone(),
                |name| name.to_string_lossy().into_owned(),
            );
        let mut choice: Option<&str> = None;
        let mut cancel = false;
        let modal = egui::Modal::new(egui::Id::new("quit_places")).show(ctx, |ui| {
            ui.set_width(360.0);
            ui.label(
                egui::RichText::new(lang.text("quit-places-title"))
                    .font(semibold(14.0))
                    .color(t.text),
            );
            ui.add_space(6.0);
            ui.label(lang.format("quit-places-body", &[("file", file.as_str().into())]));
            if let Some(error) = &error {
                ui.add_space(4.0);
                ui.label(
                    egui::RichText::new(
                        lang.format("quit-places-error", &[("error", error.as_str().into())]),
                    )
                    .color(t.accent),
                );
            }
            ui.add_space(10.0);
            ui.add_enabled_ui(!saving, |ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let save = if saving {
                        lang.text("quit-places-saving")
                    } else {
                        lang.text("quit-places-save")
                    };
                    if ui.button(save).clicked() {
                        choice = Some("save");
                    }
                    if ui.button(lang.text("quit-places-cancel")).clicked() {
                        cancel = true;
                    }
                    ui.add_space(12.0);
                    if ui.button(lang.text("quit-places-discard")).clicked() {
                        choice = Some("discard");
                    }
                });
            });
        });
        if modal.should_close() && !saving {
            cancel = true;
        }
        if let Some(places) = choice {
            self.run_reporting("app.quit", json!({ "places": places }));
        } else if cancel {
            self.places.quit = QuitAsk::Idle;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quitting_with_a_change_asks_and_without_one_does_not() {
        let mut quit = QuitAsk::Idle;
        assert_eq!(quit.on_close(|| false), OnClose::Close);
        assert_eq!(quit, QuitAsk::Idle);
        assert_eq!(quit.on_close(|| true), OnClose::Ask);
        assert_eq!(quit, QuitAsk::Asking { error: None });
        // A second ⌘Q while the question is open keeps asking.
        assert_eq!(quit.on_close(|| true), OnClose::Ask);
        // Don't Save: the next request closes, unsaved or not.
        quit = QuitAsk::Leaving;
        assert_eq!(quit.on_close(|| panic!("not asked")), OnClose::Close);
    }

    #[test]
    fn a_quit_save_closes_once_its_write_lands_and_asks_again_when_it_fails() {
        let mut quit = QuitAsk::Saving;
        // Closing while saving waits for the write.
        assert_eq!(quit.on_close(|| true), OnClose::Ask);
        assert!(!quit.save_landed(Ok(()), false), "another save still runs");
        assert!(quit.save_landed(Ok(()), true));
        assert_eq!(quit, QuitAsk::Leaving);

        let mut quit = QuitAsk::Saving;
        assert!(!quit.save_landed(Err("disk full".into()), true));
        assert_eq!(
            quit,
            QuitAsk::Asking {
                error: Some("disk full".into())
            }
        );
        // A save the user started (⌘S) without quitting closes nothing.
        let mut quit = QuitAsk::Idle;
        assert!(!quit.save_landed(Ok(()), true));
        assert_eq!(quit, QuitAsk::Idle);
    }
}
