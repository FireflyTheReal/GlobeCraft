//! Undo and Redo of ruler edits and deleted places, and their keyboard routing; text edits
//! keep their own history.
use super::App;
use eframe::egui::{self, Key, Modifiers};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum HistoryCommand {
    Undo,
    Redo,
}

#[cfg(any(target_os = "macos", test))]
pub(super) fn text_shortcut_event(command: HistoryCommand) -> egui::Event {
    egui::Event::Key {
        // egui 0.27's text undo matcher also accepts Shift+Command+Z.
        // Use its distinct redo event when forwarding a native Redo command.
        key: if command == HistoryCommand::Redo {
            Key::Y
        } else {
            Key::Z
        },
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::COMMAND,
    }
}

fn consume_shortcut(ctx: &egui::Context) -> Option<HistoryCommand> {
    if ctx.egui_wants_keyboard_input() {
        return None;
    }
    // The keys Undo and Redo have now (the user may have given them others: the fixed
    // ⌘Z went on undoing while the menu showed the new keys; audit 2026-12-01). ⌘Y
    // redoes too, as on Windows.
    let (undo, redo) = (
        crate::app::commands::shortcut("edit.undo"),
        crate::app::commands::shortcut("edit.redo"),
    );
    ctx.input_mut(|input| {
        let mut take = |keys: Option<egui::KeyboardShortcut>| {
            keys.is_some_and(|keys| input.consume_shortcut(&keys))
        };
        if take(redo)
            || take(Some(egui::KeyboardShortcut::new(
                Modifiers::COMMAND,
                Key::Y,
            )))
        {
            Some(HistoryCommand::Redo)
        } else if take(undo) {
            Some(HistoryCommand::Undo)
        } else {
            None
        }
    })
}

impl App {
    pub(super) fn apply_ruler_history(&mut self, command: HistoryCommand, ctx: &egui::Context) {
        if self.apply_place_history(command) {
            ctx.request_repaint();
            return;
        }
        let changed = match command {
            HistoryCommand::Undo => self.measure.paths.undo(),
            HistoryCommand::Redo => self.measure.paths.redo(),
        };
        if changed {
            self.measure.drag = None;
            ctx.request_repaint();
        }
    }
    /// Takes back (or redoes) a place deletion when it is the newest step: when the ruler
    /// has not recorded more steps since. Whether it did. Only the deleted node moves, so
    /// places added or opened in between stay.
    fn apply_place_history(&mut self, command: HistoryCommand) -> bool {
        let ruler = &self.measure.paths;
        let (undo_steps, redo_steps) = (ruler.undo_steps(), ruler.redo_steps());
        match command {
            HistoryCommand::Undo => {
                if self
                    .places
                    .undo
                    .last()
                    .is_none_or(|(_, at)| undo_steps > *at)
                {
                    return false;
                }
                if let Some(redo) = self.places.restore() {
                    self.places.redo.push((redo, redo_steps));
                }
            }
            HistoryCommand::Redo => {
                if self
                    .places
                    .redo
                    .last()
                    .is_none_or(|(_, at)| redo_steps > *at)
                {
                    return false;
                }
                match self.places.redo.pop() {
                    Some((super::places::PlaceRedo::Delete(id), _)) => {
                        self.places.delete(id, undo_steps, true);
                    }
                    Some((super::places::PlaceRedo::Move { id, to }, _)) => {
                        if let Some(from) = self.places.place_at(id, to) {
                            self.places.moved(id, from, undo_steps, true);
                        }
                    }
                    None => {}
                }
            }
        }
        self.places.selection = None;
        true
    }
    pub(super) fn can_undo(&self) -> bool {
        self.measure.paths.can_undo() || !self.places.undo.is_empty()
    }
    pub(super) fn can_redo(&self) -> bool {
        self.measure.paths.can_redo() || !self.places.redo.is_empty()
    }
    pub(super) fn ruler_shortcuts(&mut self, ctx: &egui::Context) {
        // AppKit dispatches native accelerators through the menu event queue.
        #[cfg(target_os = "macos")]
        if self.chrome.native_menu.is_some() {
            return;
        }
        // The shortcut is taken only while no text edit has the focus (which keeps its own
        // history), so it always means the ruler's.
        if let Some(command) = consume_shortcut(ctx) {
            self.apply_ruler_history(command, ctx);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn native_history_events_reach_text_edits_own_undo_and_redo() {
        let ctx = egui::Context::default();
        let mut text = String::new();
        let frame = |time, events, text: &mut String| {
            let _ = crate::app::test_ui::run(
                &ctx,
                egui::RawInput {
                    time: Some(time),
                    events,
                    ..Default::default()
                },
                |ui| {
                    egui::CentralPanel::default().show(ui, |ui| {
                        ui.text_edit_singleline(text).request_focus();
                    });
                },
            );
        };
        frame(0.0, vec![], &mut text);
        frame(1.0, vec![egui::Event::Text("hello".into())], &mut text);
        frame(2.0, vec![], &mut text);
        assert_eq!(text, "hello");
        frame(
            3.0,
            vec![text_shortcut_event(HistoryCommand::Undo)],
            &mut text,
        );
        assert_eq!(text, "");
        frame(
            4.0,
            vec![text_shortcut_event(HistoryCommand::Redo)],
            &mut text,
        );
        assert_eq!(text, "hello");
    }
    #[test]
    fn shortcuts_respect_text_focus_and_distinguish_redo() {
        for (key, modifiers, expected) in [
            (Key::Z, Modifiers::COMMAND, HistoryCommand::Undo),
            (
                Key::Z,
                Modifiers::COMMAND | Modifiers::SHIFT,
                HistoryCommand::Redo,
            ),
            (Key::Y, Modifiers::COMMAND, HistoryCommand::Redo),
        ] {
            for text_focus in [false, true] {
                let ctx = egui::Context::default();
                let mut text = "text".to_string();
                let frame = |events, text: &mut String| {
                    let mut command = None;
                    let _ = crate::app::test_ui::run(
                        &ctx,
                        egui::RawInput {
                            events,
                            ..Default::default()
                        },
                        |ui| {
                            let ctx: &egui::Context = ui;
                            command = consume_shortcut(ctx);
                            if text_focus {
                                egui::CentralPanel::default().show(ui, |ui| {
                                    ui.text_edit_singleline(text).request_focus();
                                });
                            }
                        },
                    );
                    command
                };
                let _ = frame(vec![], &mut text);
                let command = frame(
                    vec![egui::Event::Key {
                        key,
                        physical_key: None,
                        pressed: true,
                        repeat: false,
                        modifiers,
                    }],
                    &mut text,
                );
                assert_eq!(command, if text_focus { None } else { Some(expected) });
            }
        }
    }
}
