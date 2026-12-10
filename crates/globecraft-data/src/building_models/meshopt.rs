//! Buffer views compressed with `EXT_meshopt_compression` (3D BAG), decoded with
//! meshoptimizer.
use crate::Error;
use serde_json::Value;

/// A decoded view is this large at most (bytes): the count comes from the file.
const MAX_DECODED_BYTES: usize = 256 * 1024 * 1024;

/// A compressed view's bytes, decoded: `extension` is its `EXT_meshopt_compression`
/// object, `bin` the glb's binary chunk.
pub(super) fn decode(extension: &Value, bin: &[u8]) -> Result<Vec<u8>, Error> {
    let number = |key: &str| {
        extension
            .get(key)
            .and_then(Value::as_u64)
            .map(|n| n as usize)
    };
    let bad = |what: &str| Error::Unsupported(format!("EXT_meshopt_compression: {what}"));
    if number("buffer") != Some(0) {
        return Err(bad("data outside the glb"));
    }
    let at = number("byteOffset").unwrap_or(0);
    let length = number("byteLength").ok_or_else(|| bad("no length"))?;
    let encoded = bin
        .get(at..at.saturating_add(length))
        .ok_or_else(|| bad("past the binary chunk"))?;
    let stride = number("byteStride").ok_or_else(|| bad("no stride"))?;
    let count = number("count").ok_or_else(|| bad("no count"))?;
    if count.saturating_mul(stride) > MAX_DECODED_BYTES {
        return Err(bad("larger than a building tile can be"));
    }
    let mode = extension
        .get("mode")
        .and_then(Value::as_str)
        .unwrap_or("ATTRIBUTES");
    let filter = extension
        .get("filter")
        .and_then(Value::as_str)
        .unwrap_or("NONE");
    let native = |error: meshopt::Error| bad(&error.to_string());
    let mut bytes = match mode {
        "ATTRIBUTES" => vertices(encoded, count, stride).map_err(native)?,
        "TRIANGLES" | "INDICES" => {
            let as_bytes = |words: Vec<u32>| -> Vec<u8> {
                if stride == 2 {
                    words
                        .iter()
                        .flat_map(|&w| (w as u16).to_le_bytes())
                        .collect()
                } else {
                    words.iter().flat_map(|&w| w.to_le_bytes()).collect()
                }
            };
            let words: Vec<u32> = if mode == "TRIANGLES" {
                meshopt::encoding::decode_index_buffer(encoded, count).map_err(native)?
            } else {
                meshopt::encoding::decode_index_sequence(encoded, count).map_err(native)?
            };
            as_bytes(words)
        }
        other => return Err(bad(&format!("mode {other}"))),
    };
    match filter {
        "NONE" => {}
        "OCTAHEDRAL" if stride == 4 => {
            let mut v: Vec<[i8; 4]> = bytes
                .chunks_exact(4)
                .map(|c| [c[0] as i8, c[1] as i8, c[2] as i8, c[3] as i8])
                .collect();
            meshopt::encoding::decode_filter_oct(&mut v);
            bytes = v.iter().flatten().map(|&c| c as u8).collect();
        }
        "OCTAHEDRAL" if stride == 8 => {
            let mut v: Vec<[i16; 4]> = bytes
                .chunks_exact(8)
                .map(|c| std::array::from_fn(|i| i16::from_le_bytes([c[2 * i], c[2 * i + 1]])))
                .collect();
            meshopt::encoding::decode_filter_oct(&mut v);
            bytes = v.iter().flatten().flat_map(|c| c.to_le_bytes()).collect();
        }
        "QUATERNION" if stride == 8 => {
            let mut v: Vec<[i16; 4]> = bytes
                .chunks_exact(8)
                .map(|c| std::array::from_fn(|i| i16::from_le_bytes([c[2 * i], c[2 * i + 1]])))
                .collect();
            meshopt::encoding::decode_filter_quat(&mut v);
            bytes = v.iter().flatten().flat_map(|c| c.to_le_bytes()).collect();
        }
        "EXPONENTIAL" => exponential(&mut bytes, stride)?,
        other => return Err(bad(&format!("filter {other} at stride {stride}"))),
    }
    Ok(bytes)
}

/// Vertices of `stride` bytes (a multiple of four, as the extension asks).
fn vertices(encoded: &[u8], count: usize, stride: usize) -> meshopt::Result<Vec<u8>> {
    macro_rules! strides {
        ($($words:literal),*) => {
            match stride / 4 {
                $($words => meshopt::encoding::decode_vertex_buffer::<[u32; $words]>(encoded, count)
                    .map(|v| v.iter().flatten().flat_map(|w| w.to_le_bytes()).collect()),)*
                _ => Err(meshopt::Error::Native(-1)),
            }
        };
    }
    if !stride.is_multiple_of(4) {
        return Err(meshopt::Error::Native(-1));
    }
    strides!(1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16)
}

fn exponential(bytes: &mut Vec<u8>, stride: usize) -> Result<(), Error> {
    macro_rules! strides {
        ($($words:literal),*) => {
            match stride / 4 {
                $($words => {
                    let mut v: Vec<[u32; $words]> = bytes
                        .chunks_exact(stride)
                        .map(|c| std::array::from_fn(|i| u32::from_le_bytes([c[4 * i], c[4 * i + 1], c[4 * i + 2], c[4 * i + 3]])))
                        .collect();
                    meshopt::encoding::decode_filter_exp(&mut v);
                    *bytes = v.iter().flatten().flat_map(|w| w.to_le_bytes()).collect();
                    Ok(())
                })*
                _ => Err(Error::Unsupported(format!("EXT_meshopt_compression: exponential at stride {stride}"))),
            }
        };
    }
    strides!(1, 2, 3, 4)
}
