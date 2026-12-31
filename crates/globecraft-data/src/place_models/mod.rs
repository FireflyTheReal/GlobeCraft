//! 3D models kept as places (KML `Model`): read from COLLADA (Google Earth's, SketchUp's)
//! or binary glTF, from a file, a KMZ's entry or the web, and stood on the globe as
//! buildings of the national models are, so that one pass draws them all.
mod collada;
mod xml;

use crate::building_models::facade::Facade;
use crate::building_models::gltf::PartsAndPictures;
use crate::building_models::{ModelBuilding, ModelFace, ModelTile, PLACED, Stands};
use crate::files::{bytes_at, is_web, read_local};
use glam::{DMat4, DVec3, Vec3};
use globecraft_core::placemark::{HeightFrom, KMZ_ENTRY_MARK, PlaceModel};
use std::collections::HashMap;
use std::sync::Arc;

/// A model's file at most, and each of its pictures (bytes).
const MAX_MODEL_BYTES: u64 = 128 * 1024 * 1024;
const MAX_PICTURE_BYTES: u64 = 64 * 1024 * 1024;
/// Corners and pictures of a model at most.
const MAX_CORNERS: usize = 3_000_000;
const MAX_PICTURES: usize = 100;
/// Triangles projected as one piece: each piece is one core's work.
const TRIANGLES_PER_PIECE: usize = 4096;
/// Faces whose normals round to the same steps of this are lit as one.
const NORMAL_STEPS: f32 = 16.0;
/// A model whose lowest point is no farther than this over the ground stands on it, and
/// the block of the map there gives way to it (metres).
const STANDS_WITHIN_M: f64 = 2.0;

/// The axes of glTF and most COLLADA files (up is y) turned to east, north and up.
const Y_UP: DMat4 = DMat4::from_cols_array(&[
    1.0, 0.0, 0.0, 0.0, //
    0.0, 0.0, 1.0, 0.0, //
    0.0, -1.0, 0.0, 0.0, //
    0.0, 0.0, 0.0, 1.0,
]);

/// The files a model is read from, by their endings.
pub const EXTENSIONS: [&str; 3] = ["dae", "glb", "kmz"];

/// A picture on a model.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Picture {
    /// By the name the model gives it.
    Named(String),
    /// The one with this number inside the model's file.
    Inside(usize),
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Material {
    /// sRGB, 0 to 1.
    pub(crate) colour: [f32; 3],
    pub(crate) picture: Option<Picture>,
}

impl Default for Material {
    fn default() -> Self {
        /// Without a material: light grey.
        const PLAIN: f32 = 0.8;
        Self {
            colour: [PLAIN; 3],
            picture: None,
        }
    }
}

/// Triangles of one material, in metres east, north and up of the model's zero point.
#[derive(Clone, Debug, Default)]
pub(crate) struct Part {
    pub(crate) material: Material,
    pub(crate) points: Vec<DVec3>,
    /// Each point's place on the picture (shares from its left and top, going on past
    /// its sides); empty without one.
    pub(crate) places: Vec<[f32; 2]>,
    pub(crate) triangles: Vec<[usize; 3]>,
}

/// Whether a model may have so many corners.
pub(crate) fn room(corners: usize) -> Result<(), crate::Error> {
    if corners > MAX_CORNERS {
        return Err(crate::Error::msg("the model has too many corners"));
    }
    Ok(())
}

/// A model as loaded, not yet on the globe.
#[derive(Debug, Default)]
pub struct ModelShape {
    parts: Vec<Part>,
    /// The pictures of the parts, each once.
    pictures: Vec<(Picture, Arc<Facade>)>,
    /// How many pictures could not be had.
    pub missing: usize,
}

impl ModelShape {
    /// Its farthest point from its zero point, as `place` scales it (metres).
    pub fn radius_m(&self, place: &PlaceModel) -> f64 {
        (self.points().map(|point| place.turned(point).length())).fold(0.0, f64::max)
    }

    pub fn triangles(&self) -> usize {
        self.parts.iter().map(|part| part.triangles.len()).sum()
    }

    fn points(&self) -> impl Iterator<Item = DVec3> {
        let points = self.parts.iter().flat_map(|part| &part.points);
        points.copied().filter(|point| point.is_finite())
    }

    /// The model stood at `place`: a tile for each of its pictures, and one for what
    /// has none.
    pub fn stand(&self, place: &PlaceModel) -> Vec<Arc<ModelTile>> {
        let turned: Vec<Vec<DVec3>> = (self.parts.iter())
            .map(|part| part.points.iter().map(|&at| place.turned(at)).collect())
            .collect();
        let all = || turned.iter().flatten().filter(|point| point.is_finite());
        let (low, high) = all().fold((f64::MAX, f64::MIN), |(low, high), point| {
            (low.min(point.z), high.max(point.z))
        });
        if low > high {
            return Vec::new();
        }
        let radius_m = all().map(|p| p.x.hypot(p.y)).fold(0.0, f64::max) as f32;
        let (stands, over_m) = match place.from {
            HeightFrom::OnGround => (Stands::Over(low as f32), low),
            HeightFrom::Ground => (
                Stands::Over((place.height_m + low) as f32),
                place.height_m + low,
            ),
            HeightFrom::Sea => (Stands::AtSea((place.height_m + low) as f32), f64::MAX),
        };
        let mut tiles = Vec::new();
        let pictures = self.pictures.iter().map(Some).chain([None]);
        for picture in pictures {
            let shown = |part: &&Part| match (picture, &part.material.picture) {
                (Some((name, _)), Some(own)) => name == own,
                // One whose picture is missing shows its colour.
                (None, Some(own)) => !self.pictures.iter().any(|(name, _)| name == own),
                (None, None) => true,
                (Some(_), None) => false,
            };
            let mut triangles = Vec::new();
            for (part, points) in self.parts.iter().zip(&turned).filter(|(p, _)| shown(p)) {
                triangles.extend(part.triangles.iter().filter_map(|corners| {
                    let at = corners.map(|i| points[i]);
                    let places = if picture.is_some() {
                        corners.map(|i| part.places.get(i).copied().unwrap_or_default())
                    } else {
                        [[0.0; 2]; 3]
                    };
                    let three = Triangle {
                        points: at.map(|p| [p.x as f32, p.y as f32, (p.z - low) as f32]),
                        places,
                        colour: part.material.colour,
                    };
                    at.iter().all(|p| p.is_finite()).then_some(three)
                }));
            }
            if triangles.is_empty() {
                continue;
            }
            let pieces = (triangles.chunks(TRIANGLES_PER_PIECE))
                .map(|piece| ModelBuilding {
                    lat: place.lat,
                    lon: place.lon,
                    // The whole model's, so that its pieces are ordered as one.
                    height_m: (high - low) as f32,
                    radius_m,
                    stands,
                    ..building(piece, picture.is_some())
                })
                .collect();
            let tile = ModelTile::new(pieces, PLACED);
            // One in the air leaves the houses under it.
            let mut tile = if over_m.abs() <= STANDS_WITHIN_M {
                tile
            } else {
                tile.without_footprint()
            };
            tile.facade = picture.map(|(_, picture)| picture.clone());
            tiles.push(Arc::new(tile));
        }
        tiles
    }
}

struct Triangle {
    points: [[f32; 3]; 3],
    places: [[f32; 2]; 3],
    colour: [f32; 3],
}

/// What a face is grouped by: the way it looks, and its colour's bits.
type FaceKey = ([i32; 3], [u32; 3]);

/// Triangles as faces lit alike; only its shape is filled in.
fn building(triangles: &[Triangle], photographed: bool) -> ModelBuilding {
    let mut corners: HashMap<[u32; 3], u32> = HashMap::with_capacity(triangles.len() * 2);
    let mut points = Vec::new();
    let mut faces: HashMap<FaceKey, (Vec3, Vec<usize>)> = HashMap::new();
    for (index, triangle) in triangles.iter().enumerate() {
        let [a, b, c] = triangle.points.map(Vec3::from);
        let cross = (b - a).cross(c - a);
        let Some(normal) = cross.try_normalize() else {
            continue;
        };
        // Drawn from both sides, so wound either way: a flat part is one face.
        let sign = if normal.z < 0.0 { -1.0 } else { 1.0 };
        let steps = (normal * sign * NORMAL_STEPS).round().to_array();
        let key = (steps.map(|v| v as i32), triangle.colour.map(f32::to_bits));
        let (sum, members) = faces.entry(key).or_default();
        *sum += cross * sign;
        members.push(index);
    }
    let (mut out, mut places, mut own) = (Vec::new(), Vec::new(), Vec::new());
    for ((_, colour), (sum, members)) in faces {
        let first = out.len() as u32;
        for index in members {
            let triangle = &triangles[index];
            out.push(triangle.points.map(|point| {
                *corners.entry(point.map(f32::to_bits)).or_insert_with(|| {
                    points.push(point);
                    points.len() as u32 - 1
                })
            }));
            if photographed {
                places.push(triangle.places);
            }
        }
        own.push(ModelFace {
            normal: sum.normalize_or(Vec3::Z).to_array(),
            roof: false,
            two_sided: true,
            photographed,
            colour: Some(colour.map(f32::from_bits)),
            triangles: first..out.len() as u32,
        });
    }
    ModelBuilding {
        points,
        triangles: out,
        places,
        faces: own,
        ..Default::default()
    }
}

/// Where the file `name` of the model at `href` is: beside it, wherever that is.
fn beside(href: &str, name: &str) -> String {
    let name = name.strip_prefix("file://").unwrap_or(name);
    if is_web(name) {
        return name.to_owned();
    }
    if is_web(href) {
        return url::Url::parse(href)
            .and_then(|base| base.join(name))
            .map_or_else(|_| name.to_owned(), String::from);
    }
    let name = name.replace('\\', "/");
    let lower = href.to_ascii_lowercase();
    if let Some(at) = lower.rfind(KMZ_ENTRY_MARK) {
        let (archive, entry) = href.split_at(at + KMZ_ENTRY_MARK.len());
        let mut steps: Vec<&str> = entry.split('/').collect();
        steps.pop();
        for step in name.split('/') {
            match step {
                "" | "." => {}
                ".." => {
                    steps.pop();
                }
                step => steps.push(step),
            }
        }
        return format!("{archive}{}", steps.join("/"));
    }
    let path = std::path::Path::new(&name);
    match std::path::Path::new(href).parent() {
        Some(folder) if !path.is_absolute() => folder.join(path).to_string_lossy().into_owned(),
        _ => name,
    }
}

/// The model's file inside the archive at `path`, as an address in it.
fn inside(path: &str) -> Result<String, crate::Error> {
    let archive = zip::ZipArchive::new(std::fs::File::open(path)?)?;
    let model = (archive.file_names().filter_map(Result::ok))
        .find(|name| {
            let name = name.to_ascii_lowercase();
            name.ends_with(".dae") || name.ends_with(".glb")
        })
        .ok_or_else(|| crate::Error::msg("the KMZ file holds no 3D model"))?;
    Ok(format!("{path}#{model}"))
}

/// The parts in the bytes of a model's file, and the pictures inside it.
fn read(bytes: &[u8]) -> Result<PartsAndPictures, crate::Error> {
    let (parts, pictures) = if bytes.starts_with(b"glTF") {
        crate::building_models::gltf::parts(bytes, Y_UP)?
    } else {
        let text = crate::kml::text_of(bytes.to_vec());
        (collada::read(&text)?, Vec::new())
    };
    if parts.iter().all(|part| part.triangles.is_empty()) {
        return Err(crate::Error::msg("the model's file holds no surfaces"));
    }
    Ok((parts, pictures))
}

/// Names where each picture of a model is, so that the model and its pictures can be
/// moved into an archive. One that cannot be read keeps what it has.
pub(crate) fn name_pictures(model: &mut PlaceModel) {
    if is_web(&model.href) {
        return;
    }
    if model.href.to_ascii_lowercase().ends_with(".kmz")
        && let Ok(href) = inside(&model.href)
    {
        model.href = href;
    }
    let read = read_local(&model.href, MAX_MODEL_BYTES).and_then(|bytes| read(&bytes));
    let parts = match read {
        Ok((parts, _)) => parts,
        Err(error) => {
            crate::log_line!("3D model {}: {error}", model.href);
            return;
        }
    };
    for part in parts {
        if let Some(Picture::Named(name)) = part.material.picture
            && !model.pictures.iter().any(|(known, _)| *known == name)
        {
            let at = beside(&model.href, &name);
            model.pictures.push((name, at));
        }
    }
}

/// Reads the model of `place` with its pictures. One picture less is no reason to
/// refuse it: its walls show their colour.
pub async fn load(place: PlaceModel) -> Result<Arc<ModelShape>, crate::Error> {
    let mut href = place.href.clone();
    if href.to_ascii_lowercase().ends_with(".kmz") {
        if is_web(&href) {
            return Err(crate::Error::msg(
                "a model in a KMZ file is read from this computer only: save the file first",
            ));
        }
        href = crate::cpu::run(crate::cpu::Service::Files, move || inside(&href)).await?;
    }
    let bytes = bytes_at(href.clone(), MAX_MODEL_BYTES).await?;
    let (parts, mut own) =
        crate::cpu::run(crate::cpu::Service::Files, move || read(&bytes)).await?;
    let mut wanted: Vec<Picture> = Vec::new();
    for picture in parts
        .iter()
        .filter_map(|part| part.material.picture.as_ref())
    {
        if !wanted.contains(picture) && wanted.len() < MAX_PICTURES {
            wanted.push(picture.clone());
        }
    }
    let mut shape = ModelShape {
        parts,
        ..Default::default()
    };
    for picture in wanted {
        let bytes = match &picture {
            Picture::Inside(number) => (own.get_mut(*number))
                .and_then(Option::take)
                .ok_or_else(|| crate::Error::msg("a picture is not in the file")),
            Picture::Named(name) => {
                let told = (place.pictures.iter()).find(|(called, _)| called == name);
                let at = told.map_or_else(|| beside(&href, name), |(_, at)| at.clone());
                bytes_at(at, MAX_PICTURE_BYTES).await
            }
        };
        let facade = match bytes {
            Ok(bytes) => {
                crate::cpu::run(crate::cpu::Service::Files, move || {
                    Facade::read(&bytes).map(Facade::repeating)
                })
                .await
            }
            Err(error) => Err(error),
        };
        match facade {
            Ok(facade) => shape.pictures.push((picture, Arc::new(facade))),
            Err(error) => {
                crate::log_line!("3D model {href}: the picture {picture:?} is missing: {error}");
                shape.missing += 1;
            }
        }
    }
    Ok(Arc::new(shape))
}

#[cfg(test)]
mod tests;
