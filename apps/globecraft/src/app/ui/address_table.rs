//! A table with addresses made into places (`places.addAddresses`): which columns hold
//! the address, the slow asking for each row with its progress, and what was not found.
use super::surface::{Surface, Width};
use super::theme::semibold;
use crate::app::App;
use eframe::egui::{self, RichText};
use globecraft_core::commands::params::AddAddresses;
use globecraft_core::placemark::{PlaceNode, Placemark};
use globecraft_data::addresses::{AddressTable, Columns, Lookup, MAX_ROWS, Progress};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

/// Addresses shown before the start, and those listed as not found.
const EXAMPLES: usize = 3;
const MAX_LISTED: usize = 200;
const LIST_POINTS: f32 = 160.0;

pub(in crate::app) struct AddressDialog {
    file: PathBuf,
    table: AddressTable,
    columns: Columns,
    lookup: Option<Lookup>,
    /// What came of it, once its places are there.
    done: Option<Done>,
}

struct Done {
    folder: String,
    found: usize,
    missing: Vec<String>,
    /// Rows not asked for.
    open: usize,
    error: Option<String>,
}

impl AddressDialog {
    fn title(&self) -> String {
        let stem = self.file.file_stem().unwrap_or(self.file.as_os_str());
        stem.to_string_lossy().into_owned()
    }
}

/// Whether the table at `path` has addresses and no coordinates.
pub(in crate::app) fn has_addresses(path: &Path) -> bool {
    AddressTable::read(path)
        .is_ok_and(|table| !table.has_coordinates() && !table.guess().address.is_empty())
}

impl App {
    /// `places.addAddresses`: opens the window with the table at `path` (chosen in a
    /// dialog without one), and begins at once when asked to.
    pub(in crate::app) fn add_addresses(&mut self, p: AddAddresses) -> Result<Value, String> {
        let file = match p.path.filter(|path| !path.trim().is_empty()) {
            Some(path) => PathBuf::from(path.trim()),
            None => {
                let dialog = rfd::FileDialog::new()
                    .set_title(self.lang.text("cmd-places-add-addresses"))
                    .add_filter("CSV", &["csv", "tsv", "txt"]);
                match dialog.pick_file() {
                    Some(file) => file,
                    None => return Ok(json!({"opened": false})),
                }
            }
        };
        let table = AddressTable::read(&file).map_err(|error| error.to_string())?;
        let mut columns = table.guess();
        if let Some(names) = p.columns.filter(|names| !names.trim().is_empty()) {
            columns.address = table.named(&names)?;
        }
        if let Some(name) = p.name_column.filter(|name| !name.trim().is_empty()) {
            columns.name = table.named(&name)?.first().copied();
        }
        let told = json!({"rows": table.rows.len(), "columns": table.columns,
            "address": columns.address.iter().map(|&i| &table.columns[i]).collect::<Vec<_>>()});
        self.finish_addresses();
        self.windows.addresses = Some(AddressDialog {
            file,
            table,
            columns,
            lookup: None,
            done: None,
        });
        if p.start.unwrap_or(false) {
            self.start_addresses()?;
        }
        Ok(told)
    }

    fn start_addresses(&mut self) -> Result<(), String> {
        let dialog = self.windows.addresses.as_mut().ok_or("no table is open")?;
        if dialog.columns.address.is_empty() {
            return Err("name the columns that hold the address".into());
        }
        let addresses = (0..dialog.table.rows.len())
            .map(|row| dialog.table.address(row, &dialog.columns))
            .collect();
        let ctx = self.ctx.clone();
        let lang = self.lang.code().to_owned();
        let repaint = move || ctx.request_repaint();
        dialog.lookup = Some(Lookup::start(&self.runtime, addresses, lang, repaint));
        Ok(())
    }

    /// Puts what was found so far into Places, and ends the asking.
    fn finish_addresses(&mut self) {
        let Some(dialog) = &mut self.windows.addresses else {
            return;
        };
        let Some(lookup) = dialog.lookup.take() else {
            return;
        };
        let Progress { found, error, .. } = lookup.progress();
        let (table, columns) = (&dialog.table, &dialog.columns);
        let mut nodes = Vec::new();
        let (mut missing, mut open) = (Vec::new(), 0);
        for (row, found) in found.into_iter().enumerate() {
            match found {
                Some(Some(place)) => nodes.push(PlaceNode::marker(Placemark {
                    name: table.name(row, columns),
                    desc: table.details(row, columns),
                    lat: place.lat,
                    lon: place.lon,
                    ..Default::default()
                })),
                Some(None) => missing.push(table.address(row, columns)),
                None => open += 1,
            }
        }
        let folder = dialog.title();
        dialog.done = Some(Done {
            folder: folder.clone(),
            found: nodes.len(),
            missing,
            open,
            error,
        });
        if nodes.is_empty() {
            return;
        }
        let node = PlaceNode::folder(folder, String::new(), false, nodes);
        self.places.selection = Some(node.id());
        self.places.items.insert(None, node);
        self.reveal_places();
    }

    pub(in crate::app) fn address_window(&mut self, ctx: &egui::Context) {
        let Some(dialog) = &mut self.windows.addresses else {
            return;
        };
        let lang = self.lang;
        let progress = dialog.lookup.as_ref().map(Lookup::progress);
        let ended = progress.as_ref().is_some_and(|progress| progress.finished);
        let (mut start, mut stop) = (false, false);
        let title = lang.text("addresses-title");
        let (open, _) = Surface::dialog("addresses", title, Width::Medium).show(ctx, lang, |ui| {
            ui.weak(dialog.file.display().to_string());
            if let Some(done) = &dialog.done {
                told(ui, done, lang);
                return;
            }
            if let Some(progress) = &progress {
                let (asked, all) = (progress.asked(), progress.found.len());
                let found = progress.found.iter().flatten().flatten().count();
                let says = [
                    ("asked", asked.into()),
                    ("all", all.into()),
                    ("found", found.into()),
                ];
                ui.add_space(6.0);
                let share = asked as f32 / all.max(1) as f32;
                ui.add(
                    egui::ProgressBar::new(share).text(lang.format("addresses-progress", &says)),
                );
                stop = ui.button(lang.text("addresses-stop")).clicked();
                return;
            }
            start = choose(ui, dialog, lang);
        });
        if start && let Err(error) = self.start_addresses() {
            self.status = error;
        }
        if stop || ended || !open {
            self.finish_addresses();
        }
        if !open {
            self.windows.addresses = None;
        }
    }
}

/// The columns, a few addresses as they will be asked, and the start.
fn choose(
    ui: &mut egui::Ui,
    dialog: &mut AddressDialog,
    lang: globecraft_core::language::Lang,
) -> bool {
    let AddressDialog { table, columns, .. } = dialog;
    ui.add_space(6.0);
    let heading = |key: &str| RichText::new(lang.text(key)).font(semibold(13.0));
    ui.label(heading("addresses-columns"));
    ui.label(lang.text("addresses-columns-help"));
    ui.horizontal_wrapped(|ui| {
        for (index, name) in table.columns.iter().enumerate() {
            let place = columns.address.iter().position(|column| *column == index);
            let label = match place {
                Some(place) => format!("{}. {name}", place + 1),
                None => name.clone(),
            };
            if ui.selectable_label(place.is_some(), label).clicked() {
                match place {
                    Some(place) => {
                        columns.address.remove(place);
                    }
                    None => columns.address.push(index),
                }
            }
        }
    });
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        ui.label(lang.text("addresses-name"));
        let own = lang.text("addresses-name-address");
        let shown = columns
            .name
            .map_or(own, |column| table.columns[column].as_str());
        egui::ComboBox::from_id_salt("addresses-name")
            .selected_text(shown)
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut columns.name, None, own);
                for (index, name) in table.columns.iter().enumerate() {
                    ui.selectable_value(&mut columns.name, Some(index), name);
                }
            });
    });
    ui.add_space(6.0);
    let examples: Vec<String> = (0..table.rows.len())
        .map(|row| table.address(row, columns))
        .filter(|address| !address.is_empty())
        .take(EXAMPLES)
        .collect();
    for example in &examples {
        ui.weak(example);
    }
    ui.add_space(6.0);
    let minutes = table.rows.len().div_ceil(55);
    let says = [
        ("count", table.rows.len().into()),
        ("minutes", minutes.into()),
    ];
    ui.label(lang.format("addresses-slow", &says));
    if table.left_out > 0 {
        let says = [("count", table.left_out.into()), ("most", MAX_ROWS.into())];
        ui.label(lang.format("addresses-left-out", &says));
    }
    let button = egui::Button::new(lang.text("addresses-start"));
    ui.add_enabled(!examples.is_empty(), button).clicked()
}

/// What came of it.
fn told(ui: &mut egui::Ui, done: &Done, lang: globecraft_core::language::Lang) {
    ui.add_space(6.0);
    let says = [
        ("count", done.found.into()),
        ("folder", done.folder.as_str().into()),
    ];
    ui.label(lang.format("addresses-found", &says));
    if let Some(error) = &done.error {
        ui.colored_label(
            ui.visuals().error_fg_color,
            lang.format("addresses-error", &[("error", error.as_str().into())]),
        );
    }
    if done.open > 0 {
        ui.label(lang.format("addresses-open", &[("count", done.open.into())]));
    }
    if done.missing.is_empty() {
        return;
    }
    ui.add_space(4.0);
    ui.label(lang.format("addresses-missing", &[("count", done.missing.len().into())]));
    egui::ScrollArea::vertical()
        .max_height(LIST_POINTS)
        .auto_shrink([false, true])
        .show(ui, |ui| {
            for address in done.missing.iter().take(MAX_LISTED) {
                ui.weak(if address.is_empty() { "–" } else { address });
            }
        });
}
