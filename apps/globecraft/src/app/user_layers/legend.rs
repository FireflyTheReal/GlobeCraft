//! The legends of web-map layers served by a WMS (GetLegendGraphic), NASA GIBS or an
//! ArcGIS service, fetched once per layer in the background and kept as textures for the Layers
//! pane and the Legend.
use eframe::egui::{self, ColorImage, TextureHandle};
use globecraft_data::user_data::{LegendPicture, UserLayer, UserSource, legend};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

/// A symbol of a service's legend is drawn at most this large.
const MAX_SYMBOL_POINTS: f32 = 48.0;

type Answer = Arc<Mutex<Option<Result<Pictures, String>>>>;

/// A legend as it came: one picture, or symbols with their names.
enum Pictures {
    Whole(ColorImage),
    Entries(Vec<(ColorImage, String)>),
}

enum Legend {
    Loading(Answer),
    Ready(TextureHandle),
    Entries(Arc<[(TextureHandle, String)]>),
    /// No legend to show (the reason went to the log).
    Failed,
}

/// Where a layer's legend image stands, for the Legend to show it or say why not.
pub(in crate::app) enum LegendImage {
    Loading,
    Ready(TextureHandle),
    /// Symbols with their names.
    Entries(Arc<[(TextureHandle, String)]>),
    /// The service gave none (the reason is in the log).
    Failed,
}

#[derive(Default)]
pub(in crate::app) struct Legends {
    by_layer: HashMap<(u64, String), Legend>,
}

impl Legends {
    /// Drops the legends of layers no longer there (or whose address changed).
    pub(super) fn retain(&mut self, layers: &[UserLayer]) {
        self.by_layer.retain(|(id, url), _| {
            layers
                .iter()
                .any(|layer| layer.id == *id && legend_url(layer).as_deref() == Some(url))
        });
    }

    /// The legend of `layer`, when its service has one (`legend_url`): loading, loaded or
    /// failed; asks for it the first time.
    pub(in crate::app) fn get(
        &mut self,
        ctx: &egui::Context,
        runtime: &globecraft_data::runtime::ServiceRuntime,
        layer: &UserLayer,
    ) -> Option<LegendImage> {
        let url = legend_url(layer)?;
        let key = (layer.id, url.clone());
        let legend = self.by_layer.entry(key).or_insert_with(|| {
            let answer: Answer = Arc::default();
            let slot = answer.clone();
            let wake = ctx.clone();
            runtime.spawn(async move {
                let result =
                    legend(url)
                        .await
                        .map_err(|e| e.to_string())
                        .map(|legend| match legend {
                            LegendPicture::Whole(image) => Pictures::Whole(picture(&image)),
                            LegendPicture::Entries(entries) => Pictures::Entries(
                                entries
                                    .into_iter()
                                    .map(|entry| (picture(&entry.symbol), entry.label))
                                    .collect(),
                            ),
                        });
                if let Ok(mut slot) = slot.lock() {
                    *slot = Some(result);
                }
                wake.request_repaint();
            });
            Legend::Loading(answer)
        });
        if let Legend::Loading(answer) = legend {
            let done = answer.lock().ok().and_then(|mut slot| slot.take());
            match done {
                Some(Ok(pictures)) => {
                    let name = format!("user-layer-legend-{}", layer.id);
                    let load = |image| ctx.load_texture(&name, image, Default::default());
                    *legend = match pictures {
                        Pictures::Whole(image) => Legend::Ready(load(image)),
                        Pictures::Entries(entries) => Legend::Entries(
                            entries
                                .into_iter()
                                .map(|(image, label)| (load(image), label))
                                .collect(),
                        ),
                    };
                }
                Some(Err(error)) => {
                    globecraft_data::log_line!(
                        "Legend of layer {} not loaded: {error}",
                        layer.name
                    );
                    *legend = Legend::Failed;
                }
                None => {}
            }
        }
        Some(match legend {
            Legend::Loading(_) => LegendImage::Loading,
            Legend::Ready(texture) => LegendImage::Ready(texture.clone()),
            Legend::Entries(entries) => LegendImage::Entries(entries.clone()),
            Legend::Failed => LegendImage::Failed,
        })
    }
}

fn picture(image: &image::RgbaImage) -> ColorImage {
    let size = [image.width() as usize, image.height() as usize];
    ColorImage::from_rgba_unmultiplied(size, image.as_raw())
}

/// A service's legend. Many are black words on nothing: in the dark theme they need paper
/// under them.
pub(in crate::app) fn legend_picture(ui: &mut egui::Ui, texture: &TextureHandle, size: egui::Vec2) {
    const PAPER: egui::Color32 = egui::Color32::from_rgb(0xEC, 0xEE, 0xF1);
    const EDGE_POINTS: f32 = 3.0;
    if !ui.visuals().dark_mode {
        ui.image((texture.id(), size));
        return;
    }
    let (picture, _) = ui.allocate_exact_size(size, egui::Sense::hover());
    ui.painter()
        .rect_filled(picture.expand(EDGE_POINTS), 4.0, PAPER);
    let whole = egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0));
    (ui.painter()).image(texture.id(), picture, whole, egui::Color32::WHITE);
}

/// The symbols of a service's legend with their names, one under the other.
pub(in crate::app) fn legend_entries(ui: &mut egui::Ui, entries: &[(TextureHandle, String)]) {
    for (symbol, label) in entries {
        ui.horizontal(|ui| {
            let size = symbol.size_vec2();
            let fit = (MAX_SYMBOL_POINTS / size.max_elem()).min(1.0);
            ui.image((symbol.id(), size * fit));
            ui.add(egui::Label::new(label).wrap());
        });
    }
}

fn legend_url(layer: &UserLayer) -> Option<String> {
    match &layer.source {
        UserSource::Tiles { template, .. } => globecraft_data::user_data::legend_url(template),
        UserSource::Features { .. } => None,
    }
}
