//! The 3D models kept as places: their files read on the file service when a model shows,
//! and the models stood on the globe among the buildings.
use super::App;
use globecraft_core::commands::params::{AddModel, TransformModel};
use globecraft_core::placemark::{HeightFrom, PlaceItem, PlaceModel, PlaceNode};
use globecraft_data::building_models::{ModelSnapshot, ModelTile};
use globecraft_data::place_models::{EXTENSIONS, ModelShape};
use serde_json::{Value, json};
use std::sync::Arc;

/// Triangles of all models shown at most: as many as the national models show.
const MAX_SHOWN_TRIANGLES: usize = 700_000;
/// A new model is moved up to here when it is seen from farther (km): it would be a dot.
const NEW_MODEL_VIEW_KM: f64 = 0.5;
/// Seen from this many times its size (km a metre).
const VIEW_KM_PER_M: f64 = 0.004;

enum Loaded {
    Asked,
    Ready(Arc<ModelShape>),
    /// Not asked for again while its place shows.
    Failed,
}

/// The models shown.
#[derive(Default)]
pub(super) struct PlacedModels {
    /// Each file with its pictures once, as one of its places names it.
    files: Vec<(PlaceModel, Loaded)>,
    /// The places as they stand.
    standing: Vec<(PlaceModel, Vec<Arc<ModelTile>>)>,
    /// All their tiles with the national models', and those these were joined with.
    joined: Option<(Option<Arc<ModelSnapshot>>, Arc<ModelSnapshot>)>,
}

/// Whether two places show the same file.
fn same_file(a: &PlaceModel, b: &PlaceModel) -> bool {
    a.href == b.href && a.pictures == b.pictures
}

impl PlacedModels {
    pub(super) fn is_empty(&self) -> bool {
        self.standing.is_empty()
    }

    /// The farthest point of the model `place` from where it stands (metres), once read.
    pub(super) fn radius_m(&self, place: &PlaceModel) -> Option<f64> {
        let (_, loaded) = (self.files.iter()).find(|(model, _)| same_file(model, place))?;
        match loaded {
            Loaded::Ready(shape) => Some(shape.radius_m(place)),
            Loaded::Asked | Loaded::Failed => None,
        }
    }

    /// The models with the national ones there are.
    pub(super) fn among(
        &self,
        national: Option<&Arc<ModelSnapshot>>,
    ) -> Option<Arc<ModelSnapshot>> {
        match &self.joined {
            Some((_, joined)) => Some(joined.clone()),
            None => national.cloned(),
        }
    }

    fn join(&mut self, national: Option<&Arc<ModelSnapshot>>) {
        if self.standing.is_empty() {
            self.joined = None;
            return;
        }
        let same = |with: &Option<Arc<ModelSnapshot>>| match (with, national) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            (None, None) => true,
            _ => false,
        };
        if self.joined.as_ref().is_some_and(|(with, _)| same(with)) {
            return;
        }
        let tiles: Vec<Arc<ModelTile>> = (self.standing.iter())
            .flat_map(|(_, tiles)| tiles.iter().cloned())
            .collect();
        let joined = match national {
            Some(national) => national.with_placed(&tiles),
            None => ModelSnapshot::default().with_placed(&tiles),
        };
        self.joined = Some((national.cloned(), Arc::new(joined)));
    }
}

/// A model's file chosen in a dialog.
fn pick_model() -> Option<String> {
    let dialog = rfd::FileDialog::new().add_filter("COLLADA, glTF", &EXTENSIONS);
    Some(dialog.pick_file()?.to_string_lossy().into_owned())
}

impl App {
    /// Asks for the models shown, stands those that are here, and lets go of the others.
    pub(super) fn update_placed_models(&mut self) {
        let shown: Vec<PlaceModel> = if self.explorer.on_earth() && !self.flat_earth.open {
            let world = self.explorer.active;
            let models = self.places.items.models_on(world);
            models.map(|(_, model)| model.clone()).collect()
        } else {
            Vec::new()
        };
        let models = &mut self.places.models;
        if shown.is_empty() && models.files.is_empty() {
            return;
        }
        (models.files).retain(|(file, _)| shown.iter().any(|model| same_file(model, file)));
        for model in &shown {
            if !models.files.iter().any(|(file, _)| same_file(file, model))
                // A full file queue asks again on a later frame.
                && self.files.jobs.load_model(model.clone()).is_ok()
            {
                models.files.push((model.clone(), Loaded::Asked));
            }
        }
        let same = models.standing.len() == shown.len()
            && (models.standing.iter().zip(&shown)).all(|((stood, _), model)| stood == model);
        if !same {
            let mut before = std::mem::take(&mut models.standing);
            let mut triangles = 0;
            let mut changed = false;
            for model in shown {
                let kept = before.iter().position(|(stood, _)| *stood == model);
                if let Some(kept) = kept {
                    let kept = before.swap_remove(kept);
                    triangles += kept.1.iter().map(|tile| tile.triangles).sum::<usize>();
                    models.standing.push(kept);
                    continue;
                }
                let found = models
                    .files
                    .iter()
                    .find(|(file, _)| same_file(file, &model));
                let Some((_, Loaded::Ready(shape))) = found else {
                    continue;
                };
                changed = true;
                triangles += shape.triangles();
                let tiles = if triangles <= MAX_SHOWN_TRIANGLES {
                    shape.stand(&model)
                } else {
                    globecraft_data::log_line!("3D model {}: too many are shown", model.name);
                    Vec::new()
                };
                models.standing.push((model, tiles));
            }
            if changed || !before.is_empty() {
                models.joined = None;
            }
        }
        models.join(self.map_data.buildings.models_current.as_ref());
    }

    /// The model of `place` as read, or why it could not be.
    pub(super) fn placed_model_loaded(
        &mut self,
        place: &PlaceModel,
        shape: Result<Arc<ModelShape>, globecraft_data::Error>,
    ) {
        let files = &mut self.places.models.files;
        let Some((_, loaded)) = files.iter_mut().find(|(file, _)| same_file(file, place)) else {
            return;
        };
        let name = place.name.as_str();
        *loaded = match shape {
            Ok(shape) => {
                if shape.missing > 0 {
                    let says = [("name", name.into()), ("count", shape.missing.into())];
                    self.status = self.lang.format("places-model-pictures-missing", &says);
                }
                Loaded::Ready(shape)
            }
            Err(error) => {
                globecraft_data::log_line!("3D model {} could not be read: {error}", place.href);
                let says = [("name", name.into()), ("error", error.to_string().into())];
                self.status = self.lang.format("places-model-error", &says);
                Loaded::Failed
            }
        };
    }

    /// `places.addModel`: a 3D model at the centre of the view, into the selected folder;
    /// without a path, a file chosen in a dialog.
    pub(super) fn add_model(&mut self, p: AddModel) -> Result<Value, String> {
        if !self.explorer.on_earth() {
            return Err("3D models stand on the Earth".into());
        }
        let href = match p.path.filter(|path| !path.trim().is_empty()) {
            Some(path) => path.trim().to_owned(),
            None => match pick_model() {
                Some(path) => path,
                None => return Ok(json!({"added": false})),
            },
        };
        let name = p
            .name
            .filter(|name| !name.trim().is_empty())
            .or_else(|| {
                let last = href.rsplit(['/', '\\']).next()?;
                let stem = last.rsplit_once('.').map_or(last, |(stem, _)| stem);
                (!stem.is_empty()).then(|| stem.to_owned())
            })
            .unwrap_or_else(|| self.lang.text("places-model-fallback-name").into());
        let node = PlaceNode::model(PlaceModel {
            name: name.clone(),
            href,
            lat: self.cam.lat,
            lon: self.cam.lon,
            ..Default::default()
        });
        let parent = self.places.selection.filter(|id| {
            (self.places.items.find(*id))
                .is_some_and(|node| matches!(node.item, PlaceItem::Folder { link: None, .. }))
        });
        let id = node.id();
        self.places.items.insert(parent, node);
        self.places.selection = Some(id);
        self.reveal_places();
        if self.cam.alt > NEW_MODEL_VIEW_KM {
            self.fly_to(self.cam.lat, self.cam.lon, NEW_MODEL_VIEW_KM);
        }
        Ok(json!({"added": name}))
    }

    /// `places.transformModel`: the named or selected model moved, turned, scaled or
    /// raised.
    pub(super) fn transform_model(&mut self, p: TransformModel) -> Result<Value, String> {
        let is_model = |item: &PlaceItem| matches!(item, PlaceItem::Model(_));
        let Some(PlaceNode {
            item: PlaceItem::Model(model),
            ..
        }) = (self.named_or_selected(p.name.as_deref(), is_model))
            .and_then(|id| self.places.items.find_mut(id))
        else {
            return Err("select a 3D model in Places first".into());
        };
        let given = [
            p.lat,
            p.lon,
            p.heading_deg,
            p.tilt_deg,
            p.roll_deg,
            p.scale,
            p.height_m,
        ];
        if given.iter().flatten().any(|value| !value.is_finite()) {
            return Err("every number must be finite".into());
        }
        let (lat, lon) = (p.lat.unwrap_or(model.lat), p.lon.unwrap_or(model.lon));
        let (lat, lon) = globecraft_core::coordinates::validate_coordinates(lat, lon)
            .map_err(|error| error.to_string())?;
        if p.scale.is_some_and(|scale| scale <= 0.0) {
            return Err("scale must be above 0".into());
        }
        (model.lat, model.lon) = (lat, lon);
        model.heading_deg = p
            .heading_deg
            .map_or(model.heading_deg, |deg| deg.rem_euclid(360.0));
        model.tilt_deg = p.tilt_deg.unwrap_or(model.tilt_deg);
        model.roll_deg = p.roll_deg.unwrap_or(model.roll_deg);
        if let Some(scale) = p.scale {
            // Of a file's own proportions, the first stands for all.
            let first = if model.scale[0] == 0.0 {
                1.0
            } else {
                model.scale[0]
            };
            model.scale = model.scale.map(|own| own / first * scale);
        }
        model.height_m = p.height_m.unwrap_or(model.height_m);
        model.from = match p.height_from.as_deref() {
            None if p.height_m.is_some() && model.from == HeightFrom::OnGround => {
                HeightFrom::Ground
            }
            None => model.from,
            Some("on_ground") => HeightFrom::OnGround,
            Some("ground") => HeightFrom::Ground,
            Some("sea") => HeightFrom::Sea,
            Some(other) => return Err(format!("unknown height_from '{other}'")),
        };
        Ok(model_json(model))
    }
}

/// A model for the assistant and command results.
pub(super) fn model_json(model: &PlaceModel) -> Value {
    json!({"name": model.name, "file": model.href, "lat": model.lat, "lon": model.lon,
        "heading_deg": model.heading_deg, "tilt_deg": model.tilt_deg, "roll_deg": model.roll_deg,
        "scale": model.scale, "height_m": model.height_m, "height_from": model.from.code()})
}

/// Where a model `radius_m` large is seen from (km over the ground).
pub(super) fn view_altitude_km(radius_m: Option<f64>) -> f64 {
    radius_m.map_or(NEW_MODEL_VIEW_KM, |radius| {
        (radius * VIEW_KM_PER_M).clamp(0.05, 2_000.0)
    })
}
