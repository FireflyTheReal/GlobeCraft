//! Meshes compressed with `KHR_draco_mesh_compression` (swisstopo, PLATEAU) or in I3S
//! geometries (Estonia), decoded
//! with `draco-core`.
use crate::Error;
use draco_core::{
    GeometryAttributeType, PointAttribute, decoder_buffer::DecoderBuffer, mesh::Mesh,
    mesh_decoder::MeshDecoder,
};

/// A primitive's corners: positions (x, y, z), feature ids, places on its picture, and
/// the triangles' indices.
#[derive(Default)]
pub(super) struct Corners {
    pub(super) positions: Vec<f64>,
    pub(super) features: Option<Vec<u32>>,
    pub(super) places: Option<Vec<[f32; 2]>>,
    pub(super) indices: Option<Vec<u32>>,
}

/// The corners of a Draco-compressed primitive: `position`, `feature` and `place` are
/// the attributes' Draco ids, as the extension names them.
pub(super) fn decode(
    bytes: &[u8],
    position: Option<u64>,
    feature: Option<u64>,
    place: Option<u64>,
) -> Result<Corners, Error> {
    decode_with(bytes, |mesh| {
        [position, feature, place]
            .map(|id| id.and_then(|id| mesh.attribute_by_unique_id(id as u32)))
    })
}

/// Positions, feature ids and indices of an I3S Draco geometry: the position
/// attribute, and the one generic attribute (`feature-index`).
#[allow(clippy::type_complexity)]
pub(super) fn decode_by_type(
    bytes: &[u8],
) -> Result<(Vec<f64>, Option<Vec<u32>>, Vec<u32>), Error> {
    let corners = decode_with(bytes, |mesh| {
        [
            mesh.named_attribute(GeometryAttributeType::Position),
            mesh.named_attribute(GeometryAttributeType::Generic),
            None,
        ]
    })?;
    Ok((
        corners.positions,
        corners.features,
        corners.indices.unwrap_or_default(),
    ))
}

fn decode_with(
    bytes: &[u8],
    pick: impl for<'m> Fn(&'m Mesh) -> [Option<&'m PointAttribute>; 3],
) -> Result<Corners, Error> {
    let bad = |what: String| Error::Unsupported(format!("Draco: {what}"));
    let mut mesh = Mesh::new();
    MeshDecoder::new()
        .decode(&mut DecoderBuffer::new(bytes), &mut mesh)
        .map_err(|error| bad(format!("{error:?}")))?;
    let count = mesh.num_points();
    let [position, feature, place] = pick(&mesh);
    let positions = position
        .ok_or_else(|| bad("no positions".into()))?
        .read_f32s(count, 3)
        .into_iter()
        .map(f64::from)
        .collect();
    // Quantized ids come back a little off (swisstopo's 1.986 is feature 2): rounded.
    let features = feature.map(|ids| {
        ids.read_f32s(count, 1)
            .into_iter()
            .map(|id| id.round() as u32)
            .collect()
    });
    let places = place.map(|places| {
        let places = places.read_f32s(count, 2);
        places.chunks_exact(2).map(|p| [p[0], p[1]]).collect()
    });
    let indices = mesh
        .faces()
        .iter()
        .flat_map(|face| face.map(|point| point.0))
        .collect();
    Ok(Corners {
        positions,
        features,
        places,
        indices: Some(indices),
    })
}
