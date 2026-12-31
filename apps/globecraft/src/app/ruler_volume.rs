//! Earth to dig away and to fill in the shape drawn with the ruler (`ruler.volume`), in
//! the Measure pane: against its edge's plane or a level, from the app's own relief.
use super::App;
use eframe::egui;
use globecraft_core::commands::params::RulerVolume;
use globecraft_core::earth_model::EarthModel;
use globecraft_core::volume::{self, Base, Grid, Volume};
use globecraft_data::tiles::Provider;
use serde_json::{Value, json};

/// A level is dragged by so many metres a point.
const LEVEL_SPEED_M: f64 = 0.25;
/// Tiles of the elevation data are this many samples wide.
const DEM_TILE_SAMPLES: f64 = 256.0;
const EARTH_CIRCUMFERENCE_M: f64 = 40_075_000.0;

/// The volume shown, and what it was worked out from.
#[derive(Default)]
pub(super) struct VolumeState {
    /// Against what; `None`: not shown.
    base: Option<Base>,
    known: Option<Known>,
}

struct Known {
    ring: Vec<(f64, f64)>,
    model: EarthModel,
    grid: Option<Grid>,
    /// The relief loaded, the base, and what they gave.
    from: Option<(u64, Base)>,
    volume: Option<Volume>,
}

/// The elevation level whose samples lie at most `step_m` apart.
fn zoom_for(step_m: f64, lat: f64) -> u8 {
    let around = EARTH_CIRCUMFERENCE_M * lat.to_radians().cos().max(0.01);
    let level = (around / (step_m.max(0.1) * DEM_TILE_SAMPLES))
        .log2()
        .ceil();
    level.clamp(0.0, f64::from(Provider::TerrainDem.max_zoom())) as u8
}

impl VolumeState {
    pub(super) fn on(&self) -> bool {
        self.base.is_some()
    }
}

impl App {
    /// The ruler's shape: the points of its first path that is one.
    fn ruler_shape(&self) -> Option<Vec<(f64, f64)>> {
        let mut paths = self.measure.paths.paths();
        let ring = paths.find(|path| path.len() >= 3)?;
        (self.measure.paths.closed() && self.explorer.on_globe()).then(|| ring.to_vec())
    }

    /// The volume in the ruler's shape, asking for the relief it still needs.
    fn ruler_volume(&mut self) -> Option<Volume> {
        let base = self.measure.volume.base?;
        let ring = self.ruler_shape()?;
        let model = self.active_earth_model();
        let generation = self.tiles.cache.elevation_generation();
        let known = &mut self.measure.volume.known;
        if known
            .as_ref()
            .is_none_or(|known| known.ring != ring || known.model != model)
        {
            *known = Some(Known {
                grid: volume::grid(&ring, model),
                ring,
                model,
                from: None,
                volume: None,
            });
        }
        let known = known.as_mut()?;
        if known.from == Some((generation, base)) {
            return known.volume;
        }
        let grid = known.grid.as_ref()?;
        let zoom = zoom_for(grid.step_m, grid.inside.first()?.0);
        let heights = |places: &[(f64, f64)]| -> Vec<Option<f32>> {
            let cache = &self.tiles.cache;
            (places.iter())
                .map(|&(lat, lon)| cache.elevation_m(lat, lon, zoom))
                .collect()
        };
        let (inside, edge) = (heights(&grid.inside), heights(&grid.edge));
        known.volume = volume::volume(grid, &inside, &edge, base);
        known.from = Some((generation, base));
        known.volume
    }

    /// `ruler.volume`: shows the volume in the ruler's shape, against its edge or a level;
    /// without parameters while it shows, puts it away.
    pub(super) fn show_ruler_volume(&mut self, p: RulerVolume) -> Result<Value, String> {
        let bare = p.base.is_none() && p.level_m.is_none();
        if bare && self.measure.volume.base.take().is_some() {
            return Ok(json!({"on": false}));
        }
        if self.ruler_shape().is_none() {
            return Err("draw a closed shape of three points or more with the ruler first".into());
        }
        let level = || {
            let level = p.level_m.ok_or("level_m is missing")?;
            (level.is_finite().then_some(Base::Level(level))).ok_or("level_m must be a number")
        };
        self.measure.volume.base = Some(match p.base.as_deref() {
            None if p.level_m.is_some() => level()?,
            None | Some("edge") => Base::Edge,
            Some("level") => level()?,
            Some(other) => return Err(format!("unknown base '{other}'")),
        });
        self.measure.reveal_requested = true;
        // Another world's metres are its own.
        let scale = self.world_scale();
        Ok(match self.ruler_volume() {
            Some(volume) => json!({"on": true,
                "cut_m3": (volume.cut_m3 * scale.powi(3)).round(),
                "fill_m3": (volume.fill_m3 * scale.powi(3)).round(),
                "area_m2": (volume.area_m2 * scale.powi(2)).round(),
                "lowest_m": volume.lowest_m * scale, "highest_m": volume.highest_m * scale,
                "edge_mean_m": volume.edge_m * scale}),
            None => json!({"on": true, "note": "the relief is still loading; ask again"}),
        })
    }

    /// The volume's part of the Measure pane, for a closed shape.
    pub(in crate::app) fn volume_section(&mut self, ui: &mut egui::Ui) {
        if self.ruler_shape().is_none() {
            return;
        }
        super::ui::widgets::small(ui, self, "ruler.volume", Value::Null);
        let Some(base) = self.measure.volume.base else {
            return;
        };
        let lang = self.lang;
        let volume = self.ruler_volume();
        let scale = self.world_scale();
        let mut now = base;
        ui.horizontal_wrapped(|ui| {
            let edge = ui.selectable_label(base == Base::Edge, lang.text("volume-edge"));
            if edge.on_hover_text(lang.text("volume-edge-help")).clicked() {
                now = Base::Edge;
            }
            let is_level = matches!(base, Base::Level(_));
            let level = ui.selectable_label(is_level, lang.text("volume-level"));
            if level
                .on_hover_text(lang.text("volume-level-help"))
                .clicked()
                && !is_level
            {
                let mean = volume.map_or(0.0, |volume| volume.edge_m);
                now = Base::Level(mean.round());
            }
            if let Base::Level(level) = &mut now {
                let mut metres = *level * scale;
                let drag = egui::DragValue::new(&mut metres)
                    .speed(LEVEL_SPEED_M)
                    .max_decimals(1)
                    .suffix(" m");
                if ui.add(drag).changed() {
                    *level = metres / scale;
                }
            }
        });
        if now != base {
            self.measure.volume.base = Some(now);
        }
        let Some(volume) = volume else {
            ui.label(lang.text("measure-profile-loading"));
            return;
        };
        let units = self.distance_units();
        let says = |id: &str, m3: f64| {
            let volume = units.volume(m3 * scale.powi(3));
            lang.format(id, &[("volume", volume.into())])
        };
        ui.label(says("volume-cut", volume.cut_m3));
        ui.label(says("volume-fill", volume.fill_m3));
        let heights = [
            ("low", units.elevation(volume.lowest_m * scale).into()),
            ("high", units.elevation(volume.highest_m * scale).into()),
        ];
        ui.label(lang.format("volume-heights", &heights));
        ui.weak(lang.text("volume-exact"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_small_shape_reads_the_finest_relief() {
        let finest = Provider::TerrainDem.max_zoom();
        assert_eq!(zoom_for(0.5, 50.0), finest);
        assert!(zoom_for(1_000.0, 50.0) < finest);
    }
}
