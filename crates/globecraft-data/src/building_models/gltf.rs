//! The glTF inside a 3D Tiles content (`.glb`, or `.b3dm` around one): its triangles
//! in Earth-centred coordinates, each with the feature (building) it belongs to.
//! Reads only what buildings need: positions, indices and feature ids, with
//! `KHR_mesh_quantization`, `EXT_meshopt_compression` and `KHR_draco_mesh_compression`,
//! and when asked the photographs on them (one picture, as PLATEAU has); normals and
//! materials but `doubleSided` are left alone. `parts` reads any `.glb` with its
//! materials, for the models someone keeps as places.
use crate::Error;
use crate::place_models::{Material, Part, Picture};
use glam::{DMat4, DQuat, DVec3};
use serde_json::Value;
use std::borrow::Cow;

/// glTF's +Y up turned to 3D Tiles' +Z up (`(x, y, z)` to `(x, -z, y)`), as the 3D
/// Tiles specification asks of every glTF content.
const Y_UP_TO_Z_UP: DMat4 = DMat4::from_cols_array(&[
    1.0, 0.0, 0.0, 0.0, //
    0.0, 0.0, 1.0, 0.0, //
    0.0, -1.0, 0.0, 0.0, //
    0.0, 0.0, 0.0, 1.0,
]);
/// glTF's triangle list, the only mode read (and the default).
const TRIANGLES: u64 = 4;
/// Each GLB chunk's header: length and type (bytes).
const CHUNK_HEADER: usize = 8;
const GLB_JSON: u32 = 0x4E4F_534A;
const GLB_BIN: u32 = 0x004E_4942;
/// A b3dm's header: magic, version, length and the four table lengths.
const B3DM_HEADER: usize = 28;

/// A content's triangles.
#[derive(Debug, Default)]
pub struct Triangles {
    /// Corners in Earth-centred coordinates (metres).
    pub points: Vec<DVec3>,
    /// Each corner's building: features with the same `gml_id` are one building
    /// (basemap.de gives a building's roofs and walls as two).
    pub building: Vec<u32>,
    pub triangles: Vec<[u32; 3]>,
    /// Each triangle drawn from both sides: its winding says nothing of outside.
    pub two_sided: Vec<bool>,
    /// The picture its photographed triangles show (WebP, JPEG or PNG), if asked for.
    pub photo: Option<Vec<u8>>,
    /// Each corner's place on it (shares from its left and top), each triangle
    /// photographed: both empty without one.
    pub places: Vec<[f32; 2]>,
    pub photographed: Vec<bool>,
}

/// The triangles of a `.b3dm` or `.glb` content, placed by the tile's `transform`, and
/// with `photos` the photographs on them.
pub fn decode(bytes: &[u8], transform: DMat4, photos: bool) -> Result<Triangles, Error> {
    let (glb, rtc, batch_ids) = match bytes.get(..4) {
        Some(b"b3dm") => b3dm(bytes)?,
        Some(b"glTF") => (bytes, None, None),
        _ => {
            return Err(Error::Unsupported(
                "3D Tiles content that is not b3dm nor glb".into(),
            ));
        }
    };
    let (json, bin) = chunks(glb)?;
    let gltf = Gltf::new(&json, bin)?;
    let rtc = rtc.or_else(|| {
        let centre = json.pointer("/extensions/CESIUM_RTC/center")?.as_array()?;
        Some(DVec3::new(
            centre.first()?.as_f64()?,
            centre.get(1)?.as_f64()?,
            centre.get(2)?.as_f64()?,
        ))
    });
    let place = transform * DMat4::from_translation(rtc.unwrap_or(DVec3::ZERO)) * Y_UP_TO_Z_UP;
    let names = batch_ids.or_else(|| gltf.property_table_names(0));
    let photo = photos.then(|| gltf.photo()).flatten();
    let mut out = Triangles {
        photo: photo.as_ref().map(|(_, picture)| picture.to_vec()),
        ..Triangles::default()
    };
    let photo = photo.map(|(image, _)| image);
    each_mesh(&json, place, |mesh, matrix| {
        gltf.mesh(mesh, matrix, photo, &mut out)
    })?;
    // Features that share a name are one building.
    if let Some(names) = names {
        let mut first_of: std::collections::HashMap<&str, u32> = Default::default();
        let renumbered: Vec<u32> = (0..names.len() as u32)
            .map(|feature| {
                *first_of
                    .entry(names[feature as usize].as_str())
                    .or_insert(feature)
            })
            .collect();
        for building in &mut out.building {
            if let Some(&first) = renumbered.get(*building as usize) {
                *building = first;
            }
        }
    }
    Ok(out)
}

/// A model's parts, and the pictures in its file by their numbers.
pub(crate) type PartsAndPictures = (Vec<Part>, Vec<Option<Vec<u8>>>);

/// The parts of a model someone keeps as a place (a `.glb` file), each with its
/// material, and the pictures in the file by their numbers.
pub(crate) fn parts(bytes: &[u8], place: DMat4) -> Result<PartsAndPictures, Error> {
    let (json, bin) = chunks(bytes)?;
    let gltf = Gltf::new(&json, bin)?;
    let mut parts = Vec::new();
    let mut corners = 0;
    each_mesh(&json, place, |mesh, matrix| {
        let primitives = array(&json, "meshes").get(mesh);
        for primitive in primitives.map_or(&[][..], |mesh| array(mesh, "primitives")) {
            if primitive["mode"].as_u64().unwrap_or(TRIANGLES) != TRIANGLES {
                continue;
            }
            let read = gltf.corners(primitive, true)?;
            corners += read.positions.len() / 3;
            crate::place_models::room(corners)?;
            let points: Vec<DVec3> = (read.positions.chunks_exact(3))
                .map(|point| matrix.transform_point3(DVec3::from_slice(point)))
                .collect();
            let places = read
                .places
                .filter(|places| places.len() == points.len())
                .unwrap_or_default();
            let mut material = gltf.material(primitive);
            if places.is_empty() {
                material.picture = None;
            }
            let indices = (read.indices).unwrap_or_else(|| (0..points.len() as u32).collect());
            let triangles = (indices.chunks_exact(3))
                .map(|corners| [corners[0], corners[1], corners[2]].map(|corner| corner as usize))
                .filter(|corners| corners.iter().all(|corner| *corner < points.len()))
                .collect();
            parts.push(Part {
                material,
                points,
                places,
                triangles,
            });
        }
        Ok(())
    })?;
    let images = array(&json, "images").iter();
    let pictures = images
        .map(|image| {
            let view = image.get("bufferView")?.as_u64()?;
            Some(gltf.view(view as usize).ok()?.0.into_owned())
        })
        .collect();
    Ok((parts, pictures))
}

/// Calls `visit` with each mesh of the scene shown and where it stands.
fn each_mesh(
    json: &Value,
    place: DMat4,
    mut visit: impl FnMut(usize, DMat4) -> Result<(), Error>,
) -> Result<(), Error> {
    let scene = json
        .get("scene")
        .and_then(Value::as_u64)
        .unwrap_or_default() as usize;
    let roots: Vec<usize> = match json.pointer(&format!("/scenes/{scene}/nodes")) {
        Some(Value::Array(nodes)) => nodes
            .iter()
            .filter_map(|n| Some(n.as_u64()? as usize))
            .collect(),
        _ => (0..array(json, "nodes").len()).collect(),
    };
    let mut stack: Vec<(usize, DMat4, u32)> = roots.into_iter().map(|n| (n, place, 0)).collect();
    let mut visits = 0;
    while let Some((index, parent, depth)) = stack.pop() {
        // Nodes shared by many parents would be visited once per path: a file that
        // asks for more than this is broken, or built to hang us.
        visits += 1;
        if visits > MAX_NODE_VISITS {
            return Err(Error::Unsupported("glTF nodes shared past reason".into()));
        }
        let Some(node) = array(json, "nodes").get(index) else {
            continue;
        };
        if depth > MAX_NODE_DEPTH {
            return Err(Error::Unsupported("glTF nodes nested too deep".into()));
        }
        let matrix = parent * node_matrix(node);
        if let Some(mesh) = node.get("mesh").and_then(Value::as_u64) {
            visit(mesh as usize, matrix)?;
        }
        for child in node
            .get("children")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            if let Some(child) = child.as_u64() {
                stack.push((child as usize, matrix, depth + 1));
            }
        }
    }
    Ok(())
}

/// Nodes nested deeper than this are a broken (or cyclic) file.
const MAX_NODE_DEPTH: u32 = 64;
/// Node visits at most for one content (one per path from a scene's root).
const MAX_NODE_VISITS: u32 = 100_000;

/// A b3dm's glb, its `RTC_CENTER` and its batch table's `gml_id`s, when it has them.
type B3dm<'a> = (&'a [u8], Option<DVec3>, Option<Vec<String>>);

fn b3dm(bytes: &[u8]) -> Result<B3dm<'_>, Error> {
    let word = |at: usize| -> Result<usize, Error> {
        bytes
            .get(at..at + 4)
            .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize)
            .ok_or_else(|| Error::Unsupported("a b3dm cut short".into()))
    };
    let [feature_json, feature_bin, batch_json, batch_bin] =
        [word(12)?, word(16)?, word(20)?, word(24)?];
    let mut at = B3DM_HEADER;
    let feature: Value =
        serde_json::from_slice(slice(bytes, at, feature_json)?).unwrap_or(Value::Null);
    at += feature_json + feature_bin;
    let batch: Value = if batch_json > 0 {
        serde_json::from_slice(slice(bytes, at, batch_json)?).unwrap_or(Value::Null)
    } else {
        Value::Null
    };
    at += batch_json + batch_bin;
    let rtc = feature
        .get("RTC_CENTER")
        .and_then(Value::as_array)
        .and_then(|c| {
            Some(DVec3::new(
                c.first()?.as_f64()?,
                c.get(1)?.as_f64()?,
                c.get(2)?.as_f64()?,
            ))
        });
    let names = batch.get("gml_id").and_then(Value::as_array).map(|ids| {
        ids.iter()
            .map(|id| id.as_str().unwrap_or_default().to_owned())
            .collect()
    });
    Ok((bytes.get(at..).unwrap_or_default(), rtc, names))
}

fn slice(bytes: &[u8], at: usize, length: usize) -> Result<&[u8], Error> {
    bytes
        .get(at..at.saturating_add(length))
        .ok_or_else(|| Error::Unsupported("a 3D Tiles content cut short".into()))
}

/// A GLB's JSON and binary chunk.
fn chunks(glb: &[u8]) -> Result<(Value, &[u8]), Error> {
    let mut at = 12;
    let (mut json, mut bin) = (None, &[][..]);
    while at + CHUNK_HEADER <= glb.len() {
        let length = u32::from_le_bytes([glb[at], glb[at + 1], glb[at + 2], glb[at + 3]]) as usize;
        let kind = u32::from_le_bytes([glb[at + 4], glb[at + 5], glb[at + 6], glb[at + 7]]);
        let body = slice(glb, at + CHUNK_HEADER, length)?;
        match kind {
            GLB_JSON => json = Some(serde_json::from_slice::<Value>(body)?),
            GLB_BIN => bin = body,
            _ => {}
        }
        at += CHUNK_HEADER + length;
    }
    let json = json.ok_or_else(|| Error::Unsupported("a glb without JSON".into()))?;
    Ok((json, bin))
}

fn array<'a>(json: &'a Value, key: &str) -> &'a [Value] {
    json.get(key)
        .and_then(Value::as_array)
        .map_or(&[], Vec::as_slice)
}

fn node_matrix(node: &Value) -> DMat4 {
    let numbers = |key: &str| -> Option<Vec<f64>> {
        node.get(key)?
            .as_array()?
            .iter()
            .map(Value::as_f64)
            .collect()
    };
    if let Some(m) = numbers("matrix").filter(|m| m.len() == 16) {
        return DMat4::from_cols_slice(&m);
    }
    let t = numbers("translation")
        .filter(|t| t.len() == 3)
        .unwrap_or(vec![0.0; 3]);
    let r = numbers("rotation")
        .filter(|r| r.len() == 4)
        .unwrap_or(vec![0.0, 0.0, 0.0, 1.0]);
    let s = numbers("scale")
        .filter(|s| s.len() == 3)
        .unwrap_or(vec![1.0; 3]);
    DMat4::from_scale_rotation_translation(
        DVec3::from_slice(&s),
        DQuat::from_xyzw(r[0], r[1], r[2], r[3]).normalize(),
        DVec3::from_slice(&t),
    )
}

/// A glTF with its binary chunk, and its buffer views as decoded.
struct Gltf<'a> {
    json: &'a Value,
    bin: &'a [u8],
    /// Views compressed with `EXT_meshopt_compression`, decoded once.
    views: Vec<Option<Vec<u8>>>,
}

impl<'a> Gltf<'a> {
    fn new(json: &'a Value, bin: &'a [u8]) -> Result<Self, Error> {
        let mut views = Vec::new();
        for view in array(json, "bufferViews") {
            views.push(match view.pointer("/extensions/EXT_meshopt_compression") {
                Some(compressed) => Some(super::meshopt::decode(compressed, bin)?),
                None => None,
            });
        }
        Ok(Self { json, bin, views })
    }

    /// The bytes of a buffer view, and its stride (0: packed).
    fn view(&self, index: usize) -> Result<(Cow<'_, [u8]>, usize), Error> {
        let view = array(self.json, "bufferViews")
            .get(index)
            .ok_or_else(|| Error::Unsupported("a glTF accessor without its view".into()))?;
        let stride = view.get("byteStride").and_then(Value::as_u64).unwrap_or(0) as usize;
        if let Some(Some(decoded)) = self.views.get(index) {
            let stride = view
                .pointer("/extensions/EXT_meshopt_compression/byteStride")
                .and_then(Value::as_u64)
                .map_or(stride, |s| s as usize);
            return Ok((Cow::Borrowed(decoded), stride));
        }
        if view.get("buffer").and_then(Value::as_u64) != Some(0) {
            return Err(Error::Unsupported("glTF data outside the glb".into()));
        }
        let at = view.get("byteOffset").and_then(Value::as_u64).unwrap_or(0) as usize;
        let length = view.get("byteLength").and_then(Value::as_u64).unwrap_or(0) as usize;
        Ok((Cow::Borrowed(slice(self.bin, at, length)?), stride))
    }

    /// An accessor's values as `f64`s, `width` to an element (normalized integers
    /// to -1–1 or 0–1, as `KHR_mesh_quantization` stores them).
    fn read(&self, accessor: usize, width: usize) -> Result<Vec<f64>, Error> {
        let accessor = array(self.json, "accessors")
            .get(accessor)
            .ok_or_else(|| Error::Unsupported("a missing glTF accessor".into()))?;
        let count = accessor.get("count").and_then(Value::as_u64).unwrap_or(0) as usize;
        let kind = accessor
            .get("componentType")
            .and_then(Value::as_u64)
            .unwrap_or(0);
        let normalized = accessor
            .get("normalized")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let size = match kind {
            5120 | 5121 => 1,
            5122 | 5123 => 2,
            5125 | 5126 => 4,
            _ => return Err(Error::Unsupported(format!("glTF component type {kind}"))),
        };
        let Some(view) = accessor.get("bufferView").and_then(Value::as_u64) else {
            // No view: all zeros (sparse accessors are not read).
            return Ok(vec![0.0; count * width]);
        };
        let (bytes, stride) = self.view(view as usize)?;
        let offset = accessor
            .get("byteOffset")
            .and_then(Value::as_u64)
            .unwrap_or(0) as usize;
        let stride = if stride == 0 { size * width } else { stride };
        // A count its view cannot hold is a broken file, not a reason to allocate.
        if count.saturating_mul(stride) > bytes.len().saturating_add(stride) {
            return Err(Error::Unsupported("a glTF accessor past its view".into()));
        }
        let mut values = Vec::with_capacity(count * width);
        for element in 0..count {
            for component in 0..width {
                let at = offset + element * stride + component * size;
                let b = bytes
                    .get(at..at + size)
                    .ok_or_else(|| Error::Unsupported("a glTF accessor past its view".into()))?;
                let value = match kind {
                    5120 => scaled(f64::from(b[0] as i8), normalized, 127.0, -1.0),
                    5121 => scaled(f64::from(b[0]), normalized, 255.0, 0.0),
                    5122 => scaled(
                        f64::from(i16::from_le_bytes([b[0], b[1]])),
                        normalized,
                        32_767.0,
                        -1.0,
                    ),
                    5123 => scaled(
                        f64::from(u16::from_le_bytes([b[0], b[1]])),
                        normalized,
                        65_535.0,
                        0.0,
                    ),
                    5125 => f64::from(u32::from_le_bytes([b[0], b[1], b[2], b[3]])),
                    _ => f64::from(f32::from_le_bytes([b[0], b[1], b[2], b[3]])),
                };
                values.push(value);
            }
        }
        Ok(values)
    }

    /// The first picture inside the file, and its number.
    fn photo(&self) -> Option<(usize, Cow<'_, [u8]>)> {
        let images = array(self.json, "images").iter().enumerate();
        images
            .filter_map(|(number, image)| {
                let view = image.get("bufferView")?.as_u64()?;
                Some((number, self.view(view as usize).ok()?.0))
            })
            .next()
    }

    /// The picture a primitive's material shows.
    fn material_photo(&self, primitive: &Value) -> Option<usize> {
        let material = primitive.get("material")?.as_u64()? as usize;
        let texture = array(self.json, "materials")
            .get(material)?
            .pointer("/pbrMetallicRoughness/baseColorTexture")?;
        // The one set of places that is read.
        if texture.get("texCoord").and_then(Value::as_u64).unwrap_or(0) != 0 {
            return None;
        }
        let texture = array(self.json, "textures").get(texture.get("index")?.as_u64()? as usize)?;
        let image = texture
            .pointer("/extensions/EXT_texture_webp/source")
            .or_else(|| texture.get("source"))?;
        Some(image.as_u64()? as usize)
    }

    fn mesh(
        &self,
        mesh: usize,
        matrix: DMat4,
        photo: Option<usize>,
        out: &mut Triangles,
    ) -> Result<(), Error> {
        let Some(mesh) = array(self.json, "meshes").get(mesh) else {
            return Ok(());
        };
        for primitive in array(mesh, "primitives") {
            if primitive
                .get("mode")
                .and_then(Value::as_u64)
                .unwrap_or(TRIANGLES)
                != TRIANGLES
            {
                continue;
            }
            let two_sided = primitive
                .get("material")
                .and_then(Value::as_u64)
                .and_then(|m| array(self.json, "materials").get(m as usize))
                .and_then(|m| m.get("doubleSided"))
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let photographed = photo.is_some() && self.material_photo(primitive) == photo;
            let super::draco::Corners {
                positions,
                features,
                places,
                indices,
            } = self.corners(primitive, photographed)?;
            let first = out.points.len() as u32;
            for point in positions.chunks_exact(3) {
                out.points
                    .push(matrix.transform_point3(DVec3::new(point[0], point[1], point[2])));
            }
            let count = positions.len() / 3;
            out.building
                .extend((0..count).map(|corner| features.as_ref().map_or(u32::MAX, |f| f[corner])));
            let places = places.filter(|places| places.len() == count);
            if photo.is_some() {
                match &places {
                    Some(places) => out.places.extend(places),
                    None => out.places.resize(out.points.len(), [0.0; 2]),
                }
            }
            let indices = indices.unwrap_or_else(|| (0..count as u32).collect());
            for triangle in indices.chunks_exact(3) {
                if triangle.iter().all(|&corner| (corner as usize) < count) {
                    out.triangles.push([
                        first + triangle[0],
                        first + triangle[1],
                        first + triangle[2],
                    ]);
                    out.two_sided.push(two_sided);
                    if photo.is_some() {
                        out.photographed.push(places.is_some());
                    }
                }
            }
        }
        Ok(())
    }

    /// The material of a primitive: its picture, or its colour.
    fn material(&self, primitive: &Value) -> Material {
        let mut out = Material {
            picture: self.material_photo(primitive).map(Picture::Inside),
            // glTF's own, without a material.
            colour: [1.0; 3],
        };
        let colour = primitive["material"]
            .as_u64()
            .and_then(|number| array(self.json, "materials").get(number as usize))
            .and_then(|material| {
                material
                    .pointer("/pbrMetallicRoughness/baseColorFactor")?
                    .as_array()
            });
        for (channel, value) in out.colour.iter_mut().zip(colour.into_iter().flatten()) {
            // From light to the bytes a screen shows.
            let light = value.as_f64().unwrap_or(1.0).clamp(0.0, 1.0) as f32;
            *channel = if light <= 0.003_130_8 {
                light * 12.92
            } else {
                1.055 * light.powf(1.0 / 2.4) - 0.055
            };
        }
        out
    }

    /// A primitive's corners, compressed or not.
    fn corners(
        &self,
        primitive: &Value,
        photographed: bool,
    ) -> Result<super::draco::Corners, Error> {
        match primitive.pointer("/extensions/KHR_draco_mesh_compression") {
            Some(draco) => self.draco(draco, photographed),
            None => self.plain(primitive, photographed),
        }
    }

    /// A primitive's corners as stored.
    fn plain(&self, primitive: &Value, photographed: bool) -> Result<super::draco::Corners, Error> {
        let attribute = |name: &str| {
            primitive
                .pointer(&format!("/attributes/{name}"))
                .and_then(Value::as_u64)
        };
        let position = attribute("POSITION")
            .ok_or_else(|| Error::Unsupported("a glTF primitive without positions".into()))?;
        let positions = self.read(position as usize, 3)?;
        // `EXT_mesh_features` names the attribute; `_BATCHID` is 3D Tiles 1.0's.
        let feature_attribute = primitive
            .pointer("/extensions/EXT_mesh_features/featureIds/0/attribute")
            .and_then(Value::as_u64)
            .map(|n| format!("_FEATURE_ID_{n}"));
        let features = feature_attribute
            .as_deref()
            .and_then(attribute)
            .or_else(|| attribute("_BATCHID"))
            .map(|accessor| self.read(accessor as usize, 1))
            .transpose()?
            .map(|f| f.into_iter().map(|v| v.round() as u32).collect());
        let indices = primitive
            .get("indices")
            .and_then(Value::as_u64)
            .map(|accessor| self.read(accessor as usize, 1))
            .transpose()?
            .map(|i| i.into_iter().map(|v| v as u32).collect());
        let places = attribute("TEXCOORD_0")
            .filter(|_| photographed)
            .map(|accessor| self.read(accessor as usize, 2))
            .transpose()?
            .map(|p| {
                p.chunks_exact(2)
                    .map(|p| [p[0] as f32, p[1] as f32])
                    .collect()
            });
        Ok(super::draco::Corners {
            positions,
            features,
            places,
            indices,
        })
    }

    fn draco(&self, draco: &Value, photographed: bool) -> Result<super::draco::Corners, Error> {
        let view = draco
            .get("bufferView")
            .and_then(Value::as_u64)
            .ok_or_else(|| Error::Unsupported("a Draco primitive without its view".into()))?;
        let (bytes, _) = self.view(view as usize)?;
        let ids = |name: &str| {
            draco
                .pointer(&format!("/attributes/{name}"))
                .and_then(Value::as_u64)
        };
        super::draco::decode(
            &bytes,
            ids("POSITION"),
            ids("_BATCHID").or_else(|| ids("_FEATURE_ID_0")),
            ids("TEXCOORD_0").filter(|_| photographed),
        )
    }

    /// The `gml_id`s of the features of property table `table`
    /// (`EXT_structural_metadata`), when it has them.
    fn property_table_names(&self, table: usize) -> Option<Vec<String>> {
        let table = self.json.pointer(&format!(
            "/extensions/EXT_structural_metadata/propertyTables/{table}"
        ))?;
        let property = table.pointer("/properties/gml_id")?;
        let count = table.get("count")?.as_u64()? as usize;
        let (values, _) = self.view(property.get("values")?.as_u64()? as usize).ok()?;
        let (offsets, _) = self
            .view(property.get("stringOffsets")?.as_u64()? as usize)
            .ok()?;
        let width = match property.get("stringOffsetType").and_then(Value::as_str) {
            Some("UINT8") => 1,
            Some("UINT16") => 2,
            Some("UINT64") => 8,
            _ => 4,
        };
        let offset = |index: usize| -> Option<usize> {
            let b = offsets.get(index * width..(index + 1) * width)?;
            let mut word = [0u8; 8];
            word[..width].copy_from_slice(b);
            Some(u64::from_le_bytes(word) as usize)
        };
        (0..count)
            .map(|feature| {
                let text = values.get(offset(feature)?..offset(feature + 1)?)?;
                Some(String::from_utf8_lossy(text).into_owned())
            })
            .collect()
    }
}

fn scaled(value: f64, normalized: bool, max: f64, min: f64) -> f64 {
    if normalized {
        (value / max).max(min)
    } else {
        value
    }
}
