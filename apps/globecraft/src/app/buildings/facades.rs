//! The photographs of the 3D models' walls and roofs on the GPU: the pictures of the
//! contents a mesh shows, side by side in a few large BC1 layers, and where each is.
//! Pictures that do not fit are taken at half the size, the farthest and largest first.
use globecraft_data::building_models::facade::{BLOCK_BYTES, BLOCK_PIXELS, Facade, MIN_SIDE};
use globecraft_render::live_layers::MAX_FACADES;
use std::collections::HashMap;
use std::sync::Arc;

/// A layer's side (pixels) and the layers: 90 MB in all with their smaller levels.
const LAYER_SIDE: u32 = 4096;
const LAYERS: u32 = 8;
/// A picture's levels kept: with sides of at least `MIN_SIDE` the last is one block.
const LEVELS: u32 = 4;
const _: () = assert!(MIN_SIDE >> (LEVELS - 1) == BLOCK_PIXELS);
/// The share of the layers' pixels the pictures are cut down to: the rest is for those
/// that come as the view moves, before all are laid out anew.
const FILL_SHARE: f64 = 0.6;
/// Pictures sent to the GPU for one frame at most, but for a new layout (bytes): the
/// rest follow with the next frames.
const FRAME_BYTES: usize = 16 * 1024 * 1024;
/// A picture this many places farther down the mesh's list counts as twice as large
/// when one has to be cut down (the list runs from the nearest).
const FARTHER_COUNTS: f64 = 12.0;
/// Numbers per picture in the shader's list: its corner and size as shares of a layer,
/// then its layer and size in pixels, and whether it repeats.
const NUMBERS: usize = 8;

/// Where a picture is: the levels left out of its own, its layer and corner (pixels).
#[derive(Clone, Copy, Debug, PartialEq)]
struct Place {
    left_out: u32,
    layer: u32,
    x: u32,
    y: u32,
}

/// Pictures of one height side by side.
struct Row {
    layer: u32,
    y: u32,
    height: u32,
    filled: u32,
}

/// Where the pictures are, and what room is left.
#[derive(Default)]
struct Shelves {
    places: HashMap<u64, Place>,
    rows: Vec<Row>,
    /// Each layer's rows reach down to here.
    depths: [u32; LAYERS as usize],
}

impl Shelves {
    /// A place for a `width` × `height` picture.
    fn place(&mut self, width: u32, height: u32) -> Option<(u32, u32, u32)> {
        let fits = |row: &&mut Row| row.height == height && row.filled + width <= LAYER_SIDE;
        if let Some(row) = self.rows.iter_mut().find(fits) {
            row.filled += width;
            return Some((row.layer, row.filled - width, row.y));
        }
        let free = |depth: &u32| depth + height <= LAYER_SIDE;
        let layer = self.depths.iter().position(free)?;
        let y = self.depths[layer];
        self.depths[layer] += height;
        let layer = layer as u32;
        self.rows.push(Row {
            layer,
            y,
            height,
            filled: width,
        });
        Some((layer, 0, y))
    }
}

/// How many levels are left out of each picture (sizes in pixels, nearest first) so
/// that all fit.
fn left_out(sizes: &[(u32, u32)]) -> Vec<u32> {
    let room = f64::from(LAYER_SIDE).powi(2) * f64::from(LAYERS) * FILL_SHARE;
    let mut out = vec![0; sizes.len()];
    let pixels = |i: usize, out: u32| {
        let (width, height) = sizes[i];
        f64::from(width >> out) * f64::from(height >> out)
    };
    let mut total: f64 = (0..sizes.len()).map(|i| pixels(i, 0)).sum();
    while total > room {
        let weight = |i: usize, out: u32| pixels(i, out) * (1.0 + i as f64 / FARTHER_COUNTS);
        let largest = (0..sizes.len())
            .filter(|&i| sizes[i].0.min(sizes[i].1) >> (out[i] + 1) >= MIN_SIDE)
            .max_by(|&a, &b| weight(a, out[a]).total_cmp(&weight(b, out[b])));
        let Some(largest) = largest else {
            break;
        };
        total -= pixels(largest, out[largest]) - pixels(largest, out[largest] + 1);
        out[largest] += 1;
    }
    out
}

/// The layers, and the pictures in them.
pub(super) struct Facades {
    texture: wgpu::Texture,
    view: wgpu::TextureView,
    sampler: wgpu::Sampler,
    shelves: Shelves,
    /// Whether the layers are there: not on a GPU without BC1, nor before a picture.
    ready: bool,
}

/// Whether `device` reads the pictures.
pub(super) fn supported(device: &wgpu::Device) -> bool {
    device
        .features()
        .contains(wgpu::Features::TEXTURE_COMPRESSION_BC)
}

impl Facades {
    pub(super) fn new(device: &wgpu::Device) -> Self {
        let texture = layers(device, false);
        Self {
            view: view(&texture),
            texture,
            sampler: device.create_sampler(&wgpu::SamplerDescriptor {
                label: Some("façades"),
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                mipmap_filter: wgpu::MipmapFilterMode::Linear,
                ..Default::default()
            }),
            shelves: Shelves::default(),
            ready: false,
        }
    }

    /// Sees that the pictures of a mesh are on the GPU, and binds them for its pass;
    /// also whether all are there, or the mesh is to be drawn again for the rest.
    pub(super) fn bind(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        pipeline: &wgpu::RenderPipeline,
        facades: &[Option<Arc<Facade>>],
    ) -> (wgpu::BindGroup, bool) {
        let mut all = true;
        let shown: Vec<&Arc<Facade>> = facades.iter().flatten().collect();
        if !shown.is_empty() && supported(device) {
            if !self.ready {
                self.texture = layers(device, true);
                self.view = view(&self.texture);
                self.ready = true;
            }
            all = self.fill(queue, &shown);
        }
        let numbers = self.numbers(facades);
        let list = super::uniform(device, "façades", &numbers);
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("façades"),
            layout: &pipeline.get_bind_group_layout(1),
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&self.view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&self.sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: list.as_entire_binding(),
                },
            ],
        });
        (group, all)
    }

    /// Whether every picture that fits is there: with many new ones, some follow later.
    fn fill(&mut self, queue: &wgpu::Queue, shown: &[&Arc<Facade>]) -> bool {
        let sizes: Vec<(u32, u32)> = shown.iter().map(|f| (f.width, f.height)).collect();
        let wanted = shown.iter().copied().zip(left_out(&sizes));
        // Beside those there. One there in finer detail than it needs stays as it is.
        let mut sent = 0;
        for (facade, out) in wanted.clone() {
            let place = self.shelves.places.get(&facade.id);
            if place.is_some_and(|place| place.left_out <= out) {
                continue;
            }
            if sent >= FRAME_BYTES {
                return false;
            }
            match self.add(queue, facade, out) {
                Some(bytes) => sent += bytes,
                None => {
                    // No room: all anew, the tallest first, so rows are full before a
                    // lower one starts.
                    self.shelves = Shelves::default();
                    let mut all: Vec<_> = wanted.collect();
                    all.sort_by_key(|(facade, out)| std::cmp::Reverse(facade.height >> out));
                    for (facade, out) in all {
                        self.add(queue, facade, out);
                    }
                    return true;
                }
            }
        }
        true
    }

    /// Puts a picture on the GPU, `out` of its levels left out: its bytes, or `None`
    /// when there is no room.
    fn add(&mut self, queue: &wgpu::Queue, facade: &Facade, out: u32) -> Option<usize> {
        let (layer, x, y) = self
            .shelves
            .place(facade.width >> out, facade.height >> out)?;
        let place = Place {
            left_out: out,
            layer,
            x,
            y,
        };
        self.shelves.places.insert(facade.id, place);
        self.upload(queue, facade, place);
        Some(facade.levels.get(out as usize).map_or(0, Vec::len))
    }

    fn upload(&self, queue: &wgpu::Queue, facade: &Facade, place: Place) {
        for level in 0..LEVELS {
            let own = place.left_out + level;
            let Some(blocks) = facade.levels.get(own as usize) else {
                return;
            };
            let (width, height) = (facade.width >> own, facade.height >> own);
            queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &self.texture,
                    mip_level: level,
                    origin: wgpu::Origin3d {
                        x: place.x >> level,
                        y: place.y >> level,
                        z: place.layer,
                    },
                    aspect: wgpu::TextureAspect::All,
                },
                blocks,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(width / BLOCK_PIXELS * BLOCK_BYTES),
                    rows_per_image: None,
                },
                wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
            );
        }
    }

    /// The shader's list: a picture that is not there has no size.
    fn numbers(&self, facades: &[Option<Arc<Facade>>]) -> Vec<f32> {
        let side = LAYER_SIDE as f32;
        let mut numbers = vec![0.0; MAX_FACADES * NUMBERS];
        for (facade, out) in facades.iter().zip(numbers.chunks_exact_mut(NUMBERS)) {
            let Some((facade, place)) = facade
                .as_ref()
                .and_then(|f| Some((f, self.shelves.places.get(&f.id)?)))
            else {
                continue;
            };
            let [width, height] =
                [facade.width, facade.height].map(|length| (length >> place.left_out) as f32);
            out.copy_from_slice(&[
                place.x as f32 / side,
                place.y as f32 / side,
                width / side,
                height / side,
                place.layer as f32,
                width,
                height,
                if facade.repeats { 1.0 } else { 0.0 },
            ]);
        }
        numbers
    }
}

/// The layers; without `pictures` one blank pixel, for a pass that shows none.
fn layers(device: &wgpu::Device, pictures: bool) -> wgpu::Texture {
    let (side, count, levels, format) = if pictures {
        (
            LAYER_SIDE,
            LAYERS,
            LEVELS,
            // As the pass's own picture: the bytes egui shows, not light.
            wgpu::TextureFormat::Bc1RgbaUnorm,
        )
    } else {
        (1, 1, 1, super::COLOUR_FORMAT)
    };
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some("façades"),
        size: wgpu::Extent3d {
            width: side,
            height: side,
            depth_or_array_layers: count,
        },
        mip_level_count: levels,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    })
}

fn view(texture: &wgpu::Texture) -> wgpu::TextureView {
    texture.create_view(&wgpu::TextureViewDescriptor {
        dimension: Some(wgpu::TextureViewDimension::D2Array),
        ..Default::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pictures_lie_side_by_side_and_never_over_one_another() {
        let mut shelves = Shelves::default();
        let mut taken: Vec<(u32, u32, u32, u32, u32)> = Vec::new();
        for (width, height) in [
            (2048, 2048),
            (4096, 2048),
            (2048, 2048),
            (64, 64),
            (4096, 4096),
            (512, 1024),
            (1024, 1024),
            (64, 64),
        ] {
            let (layer, x, y) = shelves.place(width, height).unwrap();
            assert!(x + width <= LAYER_SIDE && y + height <= LAYER_SIDE);
            for &(l, left, top, w, h) in &taken {
                let apart = l != layer
                    || x + width <= left
                    || left + w <= x
                    || y + height <= top
                    || top + h <= y;
                assert!(apart, "{width}×{height} over {w}×{h}");
            }
            taken.push((layer, x, y, width, height));
        }
        let mut full = Shelves::default();
        for _ in 0..LAYERS {
            assert!(full.place(LAYER_SIDE, LAYER_SIDE).is_some());
        }
        assert!(full.place(64, 64).is_none());
    }

    #[test]
    fn far_and_large_pictures_are_cut_down_first_until_all_fit() {
        assert_eq!(left_out(&[(2048, 2048); 16]), [0; 16]);
        let out = left_out(&[(4096, 4096); 40]);
        assert!(out[0] <= out[39] && out[39] >= 1, "{out:?}");
        let mut shelves = Shelves::default();
        for out in out {
            assert!(shelves.place(4096 >> out, 4096 >> out).is_some());
        }
        // Never below the least side.
        assert!(left_out(&[(64, 4096); 4000]).iter().all(|&out| out <= 1));
    }
}
