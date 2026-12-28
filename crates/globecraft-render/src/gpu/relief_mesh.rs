//! The relief as triangles, drawn before the walk (`relief`): the graphics pipeline finds
//! which ground each pixel sees thousands of times faster than its ray walking over the
//! elevation tiles' maxima (a GTX 1050 Ti took 56 ms at 1280×631, 28 Dec 2026). The picture
//! stays the walk's: where the triangles around a pixel lie in one surface its ray only
//! walks the last texels before them, elsewhere all the way as before (`near` and `rest` in
//! `shaders/relief.wgsl`).
use super::relief_view::ViewBounds;
use super::*;
use globecraft_data::tiles::unkey;
use std::collections::HashMap;

/// Texels across a piece.
const PIECE_TEXELS: u32 = 32;
/// How many times a tile is halved into them (512 texels), one line a texel.
const PIECE_LEVELS: u32 = 4;
/// Lines further apart in frames smaller than the window (moving ones): 2 and 4 texels where
/// the frame is at most this share of it. The levels are the window's, whose triangles would
/// be smaller than such a frame's pixels.
const COARSER_FROM_SHARE: [f32; 2] = [0.75, 0.375];
/// Lines across a piece's grid: its texels' middles, one more on both sides, two skirts.
const PIECE_LINES: u32 = PIECE_TEXELS + 4;
/// Pieces drawn at most: a view that needs more is walked without the triangles.
const MAX_PIECES: usize = 8192;
/// The near plane, metres.
const NEAR_M: f64 = 0.3;

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Piece {
    points: [[f32; 4]; 9],
    tile: [u32; 4],
    first: [u32; 4],
}

pub(super) struct ReliefMesh {
    pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    indices: wgpu::Buffer,
    index_count: u32,
    pieces: wgpu::Buffer,
    view: wgpu::Buffer,
    /// How far off each pixel meets the triangles, and their depth; made for a frame's size.
    targets: Option<((u32, u32), wgpu::TextureView, wgpu::TextureView)>,
}

/// The shader's constants.
pub(super) fn source(relief: &str) -> String {
    let mesh = include_str!("shaders/relief_mesh.wgsl")
        .replace("__PIECE_TEXELS__", &format!("{:?}", PIECE_TEXELS as f32))
        .replace("__PIECE_LINES__", &PIECE_LINES.to_string());
    format!("{relief}\n{mesh}")
}

/// Two triangles for every cell of a piece's grid, seen from above counterclockwise.
fn indices() -> Vec<u16> {
    let line = PIECE_LINES as u16;
    (0..(line - 1) * (line - 1))
        .flat_map(|cell| {
            let a = cell / (line - 1) * line + cell % (line - 1);
            [a, a + line, a + 1, a + 1, a + line, a + line + 1]
        })
        .collect()
}

/// The pieces of the `held` tiles (with their layers) the view may see, at the levels it
/// reads there; `None` where some ground it may see has no tile held at all, or there are
/// too many: the triangles would leave holes.
fn pieces(
    bounds: &ViewBounds,
    view: &[TileKey],
    held: &HashMap<TileKey, u32>,
    grown: impl Fn(TileKey) -> f32,
    range_m: impl Fn(TileKey) -> Option<(f64, f64)>,
    coarser: u32,
) -> Option<Vec<Piece>> {
    let over = |key: TileKey| {
        let (provider, z, x, y, release) = unkey(key);
        (z > 0).then(|| globecraft_data::tiles::make_key(provider, z - 1, x >> 1, y >> 1, release))
    };
    // Every tile the view reads, or the finest held one over it.
    let mut drawn = std::collections::HashSet::new();
    for &key in view {
        let there =
            std::iter::successors(Some(key), |&key| over(key)).find(|key| held.contains_key(key));
        drawn.insert(there?);
    }
    let mut pieces = Vec::new();
    for key in drawn {
        let (provider, z, x, y, release) = unkey(key);
        let level = i32::from(z);
        let range = bounds.with_room(range_m(key)?);
        let parent = over(key).and_then(|key| held.get(&key)).copied();
        let tile = [u32::from(z), x, y, held[&key]];
        let grown = (grown(key) * f32::from(u16::MAX)) as u32;
        let mut left = vec![(0u32, 0u32, 0u32)];
        while let Some((halved, px, py)) = left.pop() {
            let zoom = u32::from(z) + halved;
            let place = ((x << halved) + px, (y << halved) + py);
            let Some(seen) = bounds.seen(zoom, place, range) else {
                continue;
            };
            if level > seen.finest {
                continue;
            }
            // Nearer than its level is read, only what no finer tile is held for.
            if level < seen.coarsest && halved >= 1 {
                let finer = globecraft_data::tiles::make_key(
                    provider,
                    z + 1,
                    place.0 >> (halved - 1),
                    place.1 >> (halved - 1),
                    release,
                );
                if held.contains_key(&finer) {
                    continue;
                }
            }
            if halved < PIECE_LEVELS - coarser {
                left.extend((0..4).map(|i| (halved + 1, 2 * px + i % 2, 2 * py + i / 2)));
                continue;
            }
            if pieces.len() == MAX_PIECES {
                return None;
            }
            pieces.push(Piece {
                points: bounds
                    .patch(zoom, place)
                    .map(|p| [p.x as f32, p.y as f32, p.z as f32, 0.0]),
                tile,
                first: [
                    (px * PIECE_TEXELS) << coarser,
                    (py * PIECE_TEXELS) << coarser,
                    parent.unwrap_or(u32::MAX),
                    grown,
                ],
            });
        }
    }
    Some(pieces)
}

fn whole(binding: u32, buffer: &wgpu::Buffer) -> wgpu::BindGroupEntry<'_> {
    wgpu::BindGroupEntry {
        binding,
        resource: buffer.as_entire_binding(),
    }
}

#[cfg(test)]
pub(super) fn count(
    request: &RenderRequest,
    held: &HashMap<TileKey, u32>,
    ranges: &super::relief::Ranges,
) -> Option<usize> {
    let bounds = ViewBounds::of(request)?;
    let range_m = |key: TileKey| ranges.get(&key).copied();
    pieces(&bounds, &bounds.tiles(range_m), held, |_| 1.0, range_m, 0).map(|pieces| pieces.len())
}

impl ReliefMesh {
    pub(super) fn new(device: &wgpu::Device, shader: &wgpu::ShaderModule) -> Self {
        let both = wgpu::ShaderStages::VERTEX_FRAGMENT;
        let entry = |binding, visibility, ty| wgpu::BindGroupLayoutEntry {
            binding,
            visibility,
            ty,
            count: None,
        };
        let buffer = |ty| wgpu::BindingType::Buffer {
            ty,
            has_dynamic_offset: false,
            min_binding_size: None,
        };
        let storage = || buffer(wgpu::BufferBindingType::Storage { read_only: true });
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("GlobeCraft relief mesh"),
            entries: &[
                entry(0, both, buffer(wgpu::BufferBindingType::Uniform)),
                entry(3, wgpu::ShaderStages::FRAGMENT, storage()),
                entry(
                    4,
                    wgpu::ShaderStages::VERTEX,
                    wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Uint,
                        view_dimension: wgpu::TextureViewDimension::D2Array,
                        multisampled: false,
                    },
                ),
                entry(7, wgpu::ShaderStages::VERTEX, storage()),
                entry(9, both, storage()),
                entry(
                    10,
                    wgpu::ShaderStages::VERTEX,
                    buffer(wgpu::BufferBindingType::Uniform),
                ),
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("GlobeCraft relief mesh"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("GlobeCraft relief mesh"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: shader,
                entry_point: Some("mesh_corner"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: Default::default(),
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::Greater),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: shader,
                entry_point: Some("mesh_t"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::TextureFormat::R32Float.into())],
            }),
            multiview_mask: None,
            cache: None,
        });
        use wgpu::util::DeviceExt;
        let indices = indices();
        Self {
            pipeline,
            layout,
            index_count: indices.len() as u32,
            indices: device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("GlobeCraft relief mesh"),
                contents: bytemuck::cast_slice(&indices),
                usage: wgpu::BufferUsages::INDEX,
            }),
            pieces: overview::buffer(
                device,
                "GlobeCraft relief pieces",
                std::mem::size_of::<Piece>(),
                wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            ),
            view: overview::buffer(
                device,
                "GlobeCraft relief mesh view",
                48,
                wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            ),
            targets: None,
        }
    }

    /// Draws the triangles for `request` into `encoder`; how far off each pixel meets them.
    /// `None` where they would leave holes (`pieces`).
    #[expect(clippy::too_many_arguments, reason = "the walk's own parts, used once")]
    pub(super) fn draw(
        &mut self,
        (device, queue): (&wgpu::Device, &wgpu::Queue),
        encoder: &mut wgpu::CommandEncoder,
        request: &RenderRequest,
        held: &HashMap<TileKey, u32>,
        grown: impl Fn(TileKey) -> f32,
        range_m: impl Fn(TileKey) -> Option<(f64, f64)> + Copy,
        [uniform, table, scales]: [&wgpu::Buffer; 3],
        heights: &wgpu::TextureView,
    ) -> Option<wgpu::TextureView> {
        let bounds = ViewBounds::of(request)?;
        if bounds.past_the_map() {
            return None;
        }
        let share = request.cfg.lod_scale;
        let coarser = COARSER_FROM_SHARE
            .iter()
            .filter(|from| share <= **from)
            .count() as u32;
        let view = bounds.tiles(range_m);
        let pieces = pieces(&bounds, &view, held, grown, range_m, coarser)?;
        if pieces.is_empty() {
            return None;
        }
        let bytes = std::mem::size_of_val(pieces.as_slice()) as u64;
        if bytes > self.pieces.size() {
            self.pieces = overview::buffer(
                device,
                "GlobeCraft relief pieces",
                bytes.next_power_of_two() as usize,
                wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            );
        }
        queue.write_buffer(&self.pieces, 0, bytemuck::cast_slice(&pieces));
        // The rays' own axes turned round: from an offset to where on the screen it lies.
        let rotation = request.basis.rotation_from_view();
        let (up, forward) = super::screen_axes(&request.basis);
        let half_tan = request.basis.half_tan();
        let to_screen = glam::DMat3::from_cols(
            rotation.x_axis * (request.basis.aspect_ratio() * half_tan),
            up * half_tan,
            -forward,
        )
        .inverse()
        .transpose();
        let near = NEAR_M / globecraft_core::EARTH_RADIUS_M;
        let row = |v: glam::DVec3, w: f64| [v.x as f32, v.y as f32, v.z as f32, w as f32];
        let rows = [
            // w: the texels between two lines.
            row(to_screen.x_axis, f64::from(1u32 << coarser)),
            row(to_screen.y_axis, 0.0),
            row(to_screen.z_axis, near),
        ];
        queue.write_buffer(&self.view, 0, bytemuck::cast_slice(&rows));
        let size = (request.width as u32, request.height as u32);
        if self.targets.as_ref().is_none_or(|(held, ..)| *held != size) {
            let target = |format, usage| {
                let texture = device.create_texture(&wgpu::TextureDescriptor {
                    label: Some("GlobeCraft relief mesh"),
                    size: wgpu::Extent3d {
                        width: size.0,
                        height: size.1,
                        depth_or_array_layers: 1,
                    },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format,
                    usage: wgpu::TextureUsages::RENDER_ATTACHMENT | usage,
                    view_formats: &[],
                });
                texture.create_view(&Default::default())
            };
            self.targets = Some((
                size,
                target(
                    wgpu::TextureFormat::R32Float,
                    wgpu::TextureUsages::TEXTURE_BINDING,
                ),
                target(
                    wgpu::TextureFormat::Depth32Float,
                    wgpu::TextureUsages::empty(),
                ),
            ));
        }
        let (_, met, depth) = self.targets.as_ref()?;
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("GlobeCraft relief mesh"),
            layout: &self.layout,
            entries: &[
                whole(0, uniform),
                whole(3, table),
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: wgpu::BindingResource::TextureView(heights),
                },
                whole(7, scales),
                whole(9, &self.pieces),
                whole(10, &self.view),
            ],
        });
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("GlobeCraft relief mesh"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: met,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: depth,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(0.0),
                    store: wgpu::StoreOp::Discard,
                }),
                stencil_ops: None,
            }),
            ..Default::default()
        });
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &group, &[]);
        pass.set_index_buffer(self.indices.slice(..), wgpu::IndexFormat::Uint16);
        pass.draw_indexed(0..self.index_count, 0, 0..pieces.len() as u32);
        drop(pass);
        Some(met.clone())
    }
}
