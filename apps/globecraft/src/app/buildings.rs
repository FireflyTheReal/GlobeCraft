//! Buildings as blocks close up (roadmap 8.6); the geometry is projected by the
//! live-layer worker (`globecraft_render::live_layers::BuildingMesh`). Where the
//! interface is presented by wgpu the blocks are drawn into their own picture with a
//! depth buffer, so a block behind never shows through one in front, and roofs on an
//! imagery basemap show the frame's photograph of the ground under them (D3; the
//! finest imagery tiles were tried 2026-11-27 and taken back 2026-11-30: Julien, "was
//! better before"); the OpenGL fallback draws the faces far to near in their colours,
//! which big roofs can get wrong.
mod facades;

use super::lidar_view::{LidarColours, LidarView};
use eframe::egui;
use globecraft_data::buildings::BuildingSnapshot;
use globecraft_render::LidarRelief;
use globecraft_render::live_layers::{BuildingMesh, LIDAR_POINT, LiveView};
use std::sync::Arc;

/// Samples per pixel of the blocks' picture: smooth edges.
const SAMPLES: u32 = 4;
/// Not sRGB: egui takes a texture's values as the gamma bytes it draws with (an
/// sRGB picture came out dark, 2026-11-16). egui's own textures are the same, so
/// the frame's photograph is read as the bytes it shows.
const COLOUR_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
const DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
/// The LiDAR view's eye-dome shading: its strength (on the log2 of depth ratios; 300
/// is Potree's) and how far round each pixel it looks (points). At 450 each point's
/// square stood out from those behind it on a gentle slope, like cobbles (Brittany,
/// 2026-12-09); edges of trees and walls, many times nearer, stay dark at 200.
const LIDAR_SHADING_STRENGTH: f32 = 200.0;
const LIDAR_SHADING_REACH_POINTS: f32 = 1.4;
/// A vertex in the buffer: clip position (two `f32`), nearness (`f32`), colour, tint,
/// the place in the frame or on the wall (three `f32`), what the corner is (`u32`).
const VERTEX_BYTES: u64 = 36;

#[derive(Default)]
pub(super) struct BuildingOverlay {
    /// Overture's building tiles.
    pub(super) tiles: globecraft_data::buildings::BuildingTiles,
    /// The tiles of blocks drawn.
    pub(super) current: Option<Arc<BuildingSnapshot>>,
    /// The national 3D building models round the view, and the tiles of them drawn.
    pub(super) models: globecraft_data::building_models::BuildingModels,
    pub(super) models_current: Option<Arc<globecraft_data::building_models::ModelSnapshot>>,
    /// Trees, shown with the blocks (D3), and the tiles of them drawn.
    pub(super) trees: globecraft_data::trees::TreeTiles,
    pub(super) trees_current: Option<Arc<globecraft_data::trees::TreeSnapshot>>,
    /// The interface's GPU, when wgpu presents it.
    pub(super) gpu: Option<egui_wgpu::RenderState>,
    picture: Option<Picture>,
    /// The pass's pipeline and sampler, made once: made with each picture, the shader
    /// was compiled again on the interface's thread whenever the blocks left the view
    /// or the window was resized (audit 2026-12-01).
    tools: Option<Tools>,
    /// What the shapes last drawn show, and the shapes, each with its clip.
    drawn: Option<(Shown, Vec<(egui::Rect, egui::Shape)>)>,
}

/// What the blocks' picture was drawn from: the mesh, and the frame whose
/// photograph its roofs show (its texture, and its pixels known only weakly: held, the
/// frame's buffer was never handed back to the renderer to reuse, and every frame took
/// a fresh ~30 MB; audit 2026-12-01).
#[derive(Clone)]
struct Shown {
    mesh: Arc<BuildingMesh>,
    frame: Option<FrameSeen>,
    lidar: Option<(LidarView, LidarRelief)>,
}

/// A frame as the blocks' picture last showed it.
#[derive(Clone)]
struct FrameSeen {
    texture: egui::TextureId,
    pixels: std::sync::Weak<Vec<u8>>,
    size: [u32; 2],
    screen_rows: f32,
}

impl FrameSeen {
    fn of(frame: &ShownFrame) -> Self {
        Self {
            texture: frame.texture,
            pixels: Arc::downgrade(&frame.pixels),
            size: frame.size,
            screen_rows: frame.screen_rows,
        }
    }
}

impl Shown {
    fn same(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.mesh, &other.mesh)
            && self.lidar == other.lidar
            && match (&self.frame, &other.frame) {
                (Some(a), Some(b)) => {
                    a.texture == b.texture
                        && std::sync::Weak::ptr_eq(&a.pixels, &b.pixels)
                        && a.size == b.size
                        && a.screen_rows == b.screen_rows
                }
                (None, None) => true,
                _ => false,
            }
    }
}

/// The globe's frame on screen: its texture, its pixels (a new one with each new
/// frame) and its size.
#[derive(Clone)]
pub(super) struct ShownFrame {
    pub(super) texture: egui::TextureId,
    pub(super) pixels: Arc<Vec<u8>>,
    pub(super) size: [u32; 2],
    /// The share of its rows the screen covers (below one for a frame reaching
    /// below the screen, `Basis::extended_below`).
    pub(super) screen_rows: f32,
}

/// What draws the blocks, whatever the picture's size.
struct Tools {
    pipeline: wgpu::RenderPipeline,
    sampler: wgpu::Sampler,
    /// The 3D models' own photographs.
    facades: facades::Facades,
    /// The LiDAR view's shading (`lidar_shading.wgsl`), made when first used.
    shading: Option<wgpu::RenderPipeline>,
}

/// The blocks' own picture on the GPU, shown as an egui texture.
struct Picture {
    corners: KeptBuffer,
    triangles: KeptBuffer,
    size: [u32; 2],
    samples: wgpu::TextureView,
    depth: wgpu::TextureView,
    shown: wgpu::TextureView,
    id: egui::TextureId,
    /// Bound in the frame picture's place while it is not on the GPU.
    blank: wgpu::TextureView,
    /// The frame's picture uploaded by the roofs themselves, at its size
    /// (`own_photo`).
    own: Option<wgpu::Texture>,
}

impl BuildingOverlay {
    /// Whether the 3D models' own photographs can be drawn.
    pub(super) fn photographs(&self) -> bool {
        self.gpu
            .as_ref()
            .is_some_and(|gpu| facades::supported(&gpu.device))
    }

    /// Lets go of the picture: as large as the window several times over (about 200 MB
    /// at 2880×1800), it is not kept while no blocks are drawn. With the layer off it
    /// stayed for the rest of the session (audit 2026-12-01).
    pub(super) fn release(&mut self) {
        self.drawn = None;
        if let (Some(gpu), Some(picture)) = (&self.gpu, self.picture.take()) {
            gpu.renderer.write().free_texture(&picture.id);
        }
    }

    /// Draws `mesh` over the globe; with `lidar`, the LiDAR view right of its split
    /// (its points alone, over its own frame of the ground).
    pub(super) fn draw(
        &mut self,
        painter: &egui::Painter,
        mesh: &Arc<BuildingMesh>,
        view: &LiveView,
        frame: Option<ShownFrame>,
        lidar: Option<(LidarView, LidarRelief)>,
    ) {
        let lidar_side = lidar.map(|(lidar, _)| lidar.side(view.rect));
        if mesh.indices.is_empty() {
            self.release();
            return;
        }
        let wanted = Shown {
            mesh: mesh.clone(),
            frame: frame.as_ref().map(FrameSeen::of),
            lidar,
        };
        if self
            .drawn
            .as_ref()
            .is_none_or(|(drawn, _)| !drawn.same(&wanted))
        {
            match (&self.gpu, frame) {
                (Some(gpu), Some(frame)) => {
                    match render(
                        gpu,
                        &mut self.picture,
                        &mut self.tools,
                        mesh,
                        view,
                        frame,
                        lidar,
                    ) {
                        Some((pass, id, photographed)) => {
                            // The pass runs when egui paints, after it has uploaded this
                            // frame's pictures, so the roofs show the frame on screen.
                            painter.add(egui_wgpu::Callback::new_paint_callback(view.rect, pass));
                            let whole =
                                egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0));
                            let shape = vec![(
                                view.rect,
                                egui::Shape::image(id, view.rect, whole, egui::Color32::WHITE),
                            )];
                            // Without the frame's picture (not on the GPU yet: a new or
                            // resized frame is uploaded when egui paints) the roofs are in
                            // their colours for this step and drawn again with it next.
                            // The picture before stayed instead, and after a zoom the
                            // blocks of the view before stood over the new one (Julien,
                            // 2026-11-30).
                            let drawn = if photographed {
                                wanted
                            } else {
                                painter.ctx().request_repaint();
                                Shown {
                                    frame: None,
                                    ..wanted
                                }
                            };
                            self.drawn = Some((drawn, shape));
                        }
                        None => painter.ctx().request_repaint(),
                    }
                }
                // Without wgpu, or before the first frame: the faces in their colours
                // (and the LiDAR view's points in its own, without shading).
                _ => {
                    let plain = egui::Shape::mesh(egui::Mesh {
                        vertices: mesh
                            .vertices
                            .iter()
                            .map(|vertex| egui::epaint::Vertex {
                                pos: vertex.at,
                                uv: egui::epaint::WHITE_UV,
                                color: premultiplied(vertex.colour),
                            })
                            .collect(),
                        indices: mesh.indices.clone(),
                        ..Default::default()
                    });
                    let shapes = match (lidar, lidar_side) {
                        (Some((lidar, span)), Some(side)) => vec![
                            (
                                egui::Rect::from_min_max(
                                    view.rect.min,
                                    egui::pos2(side.left(), view.rect.bottom()),
                                ),
                                plain,
                            ),
                            (side, lidar_mesh(mesh, lidar, span)),
                        ],
                        _ => vec![(view.rect, plain)],
                    };
                    self.drawn = Some((wanted, shapes));
                }
            }
        }
        if let Some((_, shapes)) = &self.drawn {
            for (clip, shape) in shapes {
                painter.with_clip_rect(*clip).add(shape.clone());
            }
        }
    }
}

/// The LiDAR view's points for a renderer without the depth pass: in its colours
/// (`buildings_depth.wgsl` `lidar_colour`), the ground's alone when asked.
fn lidar_mesh(mesh: &BuildingMesh, lidar: LidarView, span: LidarRelief) -> egui::Shape {
    let colour = |vertex: &globecraft_render::live_layers::BuildingVertex| {
        let shade = f32::from(vertex.tint[usize::from(lidar.ground_only)]) / 255.0;
        let base = match lidar.colours {
            LidarColours::Relief => [globecraft_render::LIDAR_GREY; 3],
            LidarColours::Height => {
                globecraft_render::lidar_height_colour(span.share(vertex.roof_at[0]))
            }
        };
        let light = RELIEF_SHADOW + (RELIEF_LIGHT - RELIEF_SHADOW) * shade;
        let byte = |c: f32| (c * light * 255.0).round().clamp(0.0, 255.0) as u8;
        egui::Color32::from_rgb(byte(base[0]), byte(base[1]), byte(base[2]))
    };
    let shown = |vertex: &globecraft_render::live_layers::BuildingVertex| {
        vertex.roof == LIDAR_POINT
            && (!lidar.ground_only || vertex.roof_at[1].round() as u32 == GROUND_CLASS)
    };
    let indices = mesh
        .indices
        .chunks_exact(3)
        .filter(|triangle| shown(&mesh.vertices[triangle[0] as usize]))
        .flatten()
        .copied()
        .collect();
    egui::Shape::mesh(egui::Mesh {
        vertices: mesh
            .vertices
            .iter()
            .map(|vertex| egui::epaint::Vertex {
                pos: vertex.at,
                uv: egui::epaint::WHITE_UV,
                color: colour(vertex),
            })
            .collect(),
        indices,
        ..Default::default()
    })
}

/// `buildings_depth.wgsl`'s hillshade light on the LiDAR colours, for the renderer
/// without it: in full shadow and facing the sun.
const RELIEF_SHADOW: f32 = 0.35;
const RELIEF_LIGHT: f32 = 1.3;
/// ASPRS class 2.
const GROUND_CLASS: u32 = 2;

fn premultiplied([r, g, b, a]: [u8; 4]) -> egui::Color32 {
    egui::Color32::from_rgba_unmultiplied(r, g, b, a)
}

/// Readies `mesh` for drawing into the picture (made, or made again at a new size):
/// the pass to run when egui paints, the texture showing the picture, and whether
/// its roofs show the frame's picture (not while it is not on the GPU at its size) and
/// its models all their photographs.
fn render(
    gpu: &egui_wgpu::RenderState,
    picture: &mut Option<Picture>,
    tools: &mut Option<Tools>,
    mesh: &BuildingMesh,
    view: &LiveView,
    frame: ShownFrame,
    lidar: Option<(LidarView, LidarRelief)>,
) -> Option<(BuildingPass, egui::TextureId, bool)> {
    let device = &gpu.device;
    // The frame's texture as the GPU holds it, at the frame's size: one replaced
    // this frame is still the old one until egui paints.
    let shared = {
        let renderer = gpu.renderer.read();
        renderer
            .texture(&frame.texture)
            .and_then(|texture| texture.texture.clone())
            .filter(|texture| [texture.width(), texture.height()] == frame.size)
            .map(|texture| texture.create_view(&Default::default()))
    };
    let limit = device.limits().max_texture_dimension_2d;
    let size = [view.rect.width(), view.rect.height()]
        .map(|points| ((points * view.pixels_per_point).round() as u32).clamp(1, limit));
    if picture.as_ref().is_some_and(|old| old.size != size)
        && let Some(old) = picture.take()
    {
        gpu.renderer.write().free_texture(&old.id);
    }
    let picture = picture.get_or_insert_with(|| Picture::new(gpu, size));
    // A frame of a new size is on the GPU only once egui paints: until then its
    // pixels in a texture of the roofs' own. Waiting left the blocks of the view
    // before over the new one, and drawing the roofs plain meanwhile flashed them
    // (Julien, 2026-11-30).
    let photo = shared.or_else(|| picture.own_photo(gpu, &frame));

    // Laid out by the live-layer worker for the view the mesh was projected for, and
    // written into buffers kept from mesh to mesh: made anew for each, a dense city's
    // 16 MB of corners were allocated on every frame of a moving view.
    let vertices = mesh.gpu_vertex_bytes();
    picture
        .corners
        .write(gpu, vertices, wgpu::BufferUsages::VERTEX);
    picture
        .triangles
        .write(gpu, mesh.index_bytes(), wgpu::BufferUsages::INDEX);
    let (Some(corners), Some(triangles)) = (&picture.corners.buffer, &picture.triangles.buffer)
    else {
        return None;
    };
    // Without the frame's picture: a blank one, and no rows (`frame_rows`).
    let photographed = photo.is_some();
    let (photo, rows) = match &photo {
        Some(photo) => (photo, frame.screen_rows),
        None => (&picture.blank, 0.0),
    };
    let tools = tools.get_or_insert_with(|| Tools {
        pipeline: pipeline(device),
        sampler: photo_sampler(device),
        facades: facades::Facades::new(device),
        shading: None,
    });
    // The LiDAR view's split in the picture's pixels; past its right edge while off.
    let (split_px, left) = lidar.map_or((f32::MAX, false), |(lidar, _)| {
        lidar.split_px(view.rect.width() * view.pixels_per_point)
    });
    let settings = pass_settings(rows, split_px, lidar);
    let shading = lidar.map(|_| {
        let shading = tools
            .shading
            .get_or_insert_with(|| shading_pipeline(device))
            .clone();
        let group = shading_group(
            device,
            &shading,
            &picture.depth,
            [
                split_px,
                LIDAR_SHADING_STRENGTH,
                LIDAR_SHADING_REACH_POINTS * view.pixels_per_point,
                f32::from(u8::from(left)),
            ],
        );
        (shading, group)
    });
    let (facades, all_there) =
        tools
            .facades
            .bind(device, &gpu.queue, &tools.pipeline, &mesh.facades);
    let pass = BuildingPass {
        facades,
        pipeline: tools.pipeline.clone(),
        photograph: photograph(device, &tools.pipeline, photo, &tools.sampler, settings),
        shading,
        corners: (corners.clone(), vertices.len() as u64),
        triangles: (triangles.clone(), mesh.index_bytes().len() as u64),
        count: mesh.indices.len() as u32,
        samples: picture.samples.clone(),
        depth: picture.depth.clone(),
        shown: picture.shown.clone(),
    };
    Some((pass, picture.id, photographed && all_there))
}

/// The frame's photograph bound for the pass.
fn photograph(
    device: &wgpu::Device,
    pipeline: &wgpu::RenderPipeline,
    photo: &wgpu::TextureView,
    sampler: &wgpu::Sampler,
    settings: [f32; 8],
) -> wgpu::BindGroup {
    let rows = uniform(device, "building pass settings", &settings);
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("building roofs"),
        layout: &pipeline.get_bind_group_layout(0),
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(photo),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::Sampler(sampler),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: rows.as_entire_binding(),
            },
        ],
    })
}

/// Four `f32`s as a uniform buffer.
/// The pass's settings (`buildings_depth.wgsl` `Settings`): the frame's rows on
/// screen, the LiDAR view's split (pixels), its colours (0 height, 1 grey) and ground
/// only; then the heights its colours span and whether it is left of the split.
fn pass_settings(rows: f32, split_px: f32, lidar: Option<(LidarView, LidarRelief)>) -> [f32; 8] {
    let flag = |on: bool| f32::from(u8::from(on));
    let (grey, ground, low, high, left) =
        lidar.map_or((0.0, 0.0, 0.0, 1.0, 0.0), |(view, span)| {
            (
                flag(view.colours == LidarColours::Relief),
                flag(view.ground_only),
                span.low_m,
                span.high_m,
                flag(view.left && !view.full),
            )
        });
    [rows, split_px, grey, ground, low, high, left, 0.0]
}

/// `values` as a uniform buffer.
fn uniform(device: &wgpu::Device, label: &str, values: &[f32]) -> wgpu::Buffer {
    use wgpu::util::DeviceExt as _;
    device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some(label),
        contents: &values
            .iter()
            .flat_map(|value| value.to_ne_bytes())
            .collect::<Vec<u8>>(),
        usage: wgpu::BufferUsages::UNIFORM,
    })
}

/// The LiDAR view's shading bound: the blocks' depth and its settings (split,
/// strength, reach in pixels).
fn shading_group(
    device: &wgpu::Device,
    pipeline: &wgpu::RenderPipeline,
    depth: &wgpu::TextureView,
    settings: [f32; 4],
) -> wgpu::BindGroup {
    let settings = uniform(device, "LiDAR shading settings", &settings);
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("LiDAR shading"),
        layout: &pipeline.get_bind_group_layout(0),
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(depth),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: settings.as_entire_binding(),
            },
        ],
    })
}

/// The pipeline shading the LiDAR view (`lidar_shading.wgsl`): the picture times its
/// shade, its opacity kept.
fn shading_pipeline(device: &wgpu::Device) -> wgpu::RenderPipeline {
    let shader = device.create_shader_module(wgpu::include_wgsl!("lidar_shading.wgsl"));
    let multiply = wgpu::BlendState {
        color: wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::Zero,
            dst_factor: wgpu::BlendFactor::Src,
            operation: wgpu::BlendOperation::Add,
        },
        alpha: wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::Zero,
            dst_factor: wgpu::BlendFactor::One,
            operation: wgpu::BlendOperation::Add,
        },
    };
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("LiDAR shading"),
        layout: None,
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: Some("vertex"),
            compilation_options: Default::default(),
            buffers: &[],
        },
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: None,
        multisample: Default::default(),
        fragment: Some(wgpu::FragmentState {
            module: &shader,
            entry_point: Some("fragment"),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format: COLOUR_FORMAT,
                blend: Some(multiply),
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        multiview_mask: None,
        cache: None,
    })
}

/// The blocks drawn into their picture, run by egui as it paints.
struct BuildingPass {
    pipeline: wgpu::RenderPipeline,
    photograph: wgpu::BindGroup,
    facades: wgpu::BindGroup,
    /// The LiDAR view's shading, drawn after the blocks.
    shading: Option<(wgpu::RenderPipeline, wgpu::BindGroup)>,
    /// The buffers and the bytes of them in use.
    corners: (wgpu::Buffer, u64),
    triangles: (wgpu::Buffer, u64),
    count: u32,
    samples: wgpu::TextureView,
    depth: wgpu::TextureView,
    shown: wgpu::TextureView,
}

impl egui_wgpu::CallbackTrait for BuildingPass {
    fn prepare(
        &self,
        _device: &wgpu::Device,
        _queue: &wgpu::Queue,
        _screen: &egui_wgpu::ScreenDescriptor,
        encoder: &mut wgpu::CommandEncoder,
        _resources: &mut egui_wgpu::CallbackResources,
    ) -> Vec<wgpu::CommandBuffer> {
        draw_pass(
            encoder,
            &self.pipeline,
            [&self.photograph, &self.facades],
            Targets {
                samples: &self.samples,
                depth: &self.depth,
                shown: &self.shown,
            },
            Drawn {
                corners: (&self.corners.0, self.corners.1),
                triangles: (&self.triangles.0, self.triangles.1),
                count: self.count,
            },
            self.shading.as_ref(),
        );
        Vec::new()
    }

    fn paint(
        &self,
        _info: egui::PaintCallbackInfo,
        _pass: &mut wgpu::RenderPass<'static>,
        _resources: &egui_wgpu::CallbackResources,
    ) {
        // Drawn in `prepare`, into the picture egui shows as an image.
    }
}

/// Where the blocks are drawn: the samples, their depth, the picture shown.
struct Targets<'a> {
    samples: &'a wgpu::TextureView,
    depth: &'a wgpu::TextureView,
    shown: &'a wgpu::TextureView,
}

/// What is drawn: the corners and triangles (each buffer with the bytes of it in
/// use) and how many triangle corners.
struct Drawn<'a> {
    corners: (&'a wgpu::Buffer, u64),
    triangles: (&'a wgpu::Buffer, u64),
    count: u32,
}

/// The blocks drawn into their picture.
fn draw_pass(
    encoder: &mut wgpu::CommandEncoder,
    pipeline: &wgpu::RenderPipeline,
    [photograph, facades]: [&wgpu::BindGroup; 2],
    targets: Targets<'_>,
    drawn: Drawn<'_>,
    shading: Option<&(wgpu::RenderPipeline, wgpu::BindGroup)>,
) {
    {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("buildings"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: targets.samples,
                depth_slice: None,
                resolve_target: Some(targets.shown),
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                    store: wgpu::StoreOp::Discard,
                },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: targets.depth,
                // Greater is nearer: nothing is at zero.
                // Kept for the LiDAR view's shading.
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(0.0),
                    store: if shading.is_some() {
                        wgpu::StoreOp::Store
                    } else {
                        wgpu::StoreOp::Discard
                    },
                }),
                stencil_ops: None,
            }),
            ..Default::default()
        });
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, photograph, &[]);
        pass.set_bind_group(1, facades, &[]);
        pass.set_vertex_buffer(0, drawn.corners.0.slice(..drawn.corners.1));
        pass.set_index_buffer(
            drawn.triangles.0.slice(..drawn.triangles.1),
            wgpu::IndexFormat::Uint32,
        );
        pass.draw_indexed(0..drawn.count, 0, 0..1);
    }
    if let Some((pipeline, group)) = shading {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("LiDAR shading"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: targets.shown,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Load,
                    store: wgpu::StoreOp::Store,
                },
            })],
            ..Default::default()
        });
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, group, &[]);
        pass.draw(0..3, 0..1);
    }
}

/// A GPU buffer written again for each mesh, made larger only when a mesh needs it.
#[derive(Default)]
struct KeptBuffer {
    buffer: Option<wgpu::Buffer>,
}

impl KeptBuffer {
    fn write(&mut self, gpu: &egui_wgpu::RenderState, bytes: &[u8], usage: wgpu::BufferUsages) {
        // Writes go in whole multiples of four bytes; the corners and triangles are.
        let size = (bytes.len() as u64).max(wgpu::COPY_BUFFER_ALIGNMENT);
        if self
            .buffer
            .as_ref()
            .is_none_or(|buffer| buffer.size() < size)
        {
            self.buffer = Some(gpu.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("buildings"),
                // Room to grow, so a mesh a little larger does not make a new one.
                size: size.next_power_of_two(),
                usage: usage | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }));
        }
        if let Some(buffer) = &self.buffer {
            gpu.queue.write_buffer(buffer, 0, bytes);
        }
    }
}

impl Picture {
    fn new(gpu: &egui_wgpu::RenderState, size: [u32; 2]) -> Self {
        let device = &gpu.device;
        let texture = |label, format, sample_count| {
            device
                .create_texture(&wgpu::TextureDescriptor {
                    label: Some(label),
                    size: wgpu::Extent3d {
                        width: size[0],
                        height: size[1],
                        depth_or_array_layers: 1,
                    },
                    mip_level_count: 1,
                    sample_count,
                    dimension: wgpu::TextureDimension::D2,
                    format,
                    usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                        | wgpu::TextureUsages::TEXTURE_BINDING,
                    view_formats: &[],
                })
                .create_view(&Default::default())
        };
        let shown = texture("buildings", COLOUR_FORMAT, 1);
        let id =
            gpu.renderer
                .write()
                .register_native_texture(device, &shown, wgpu::FilterMode::Linear);
        Self {
            corners: KeptBuffer::default(),
            triangles: KeptBuffer::default(),
            size,
            samples: texture("building samples", COLOUR_FORMAT, SAMPLES),
            depth: texture("building depth", DEPTH_FORMAT, SAMPLES),
            shown,
            id,
            blank: device
                .create_texture(&wgpu::TextureDescriptor {
                    label: Some("no frame for the roofs"),
                    size: wgpu::Extent3d {
                        width: 1,
                        height: 1,
                        depth_or_array_layers: 1,
                    },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format: COLOUR_FORMAT,
                    usage: wgpu::TextureUsages::TEXTURE_BINDING,
                    view_formats: &[],
                })
                .create_view(&Default::default()),
            own: None,
        }
    }

    /// `frame`'s pixels in the roofs' own texture, made anew at a new size.
    fn own_photo(
        &mut self,
        gpu: &egui_wgpu::RenderState,
        frame: &ShownFrame,
    ) -> Option<wgpu::TextureView> {
        let [width, height] = frame.size;
        if frame.pixels.len() != 4 * width as usize * height as usize {
            return None;
        }
        let size = wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        };
        if self.own.as_ref().is_none_or(|own| own.size() != size) {
            self.own = Some(gpu.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("frame for the roofs"),
                size,
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                // As egui keeps the frame's own picture (`Rgba8Unorm`). An sRGB copy
                // was read darker: the roofs flashed at each new size (Julien,
                // 2026-11-30).
                format: COLOUR_FORMAT,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            }));
        }
        let own = self.own.as_ref()?;
        gpu.queue.write_texture(
            own.as_image_copy(),
            &frame.pixels,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(4 * width),
                rows_per_image: None,
            },
            size,
        );
        Some(own.create_view(&Default::default()))
    }
}

/// The frame's photograph, filtered between its pixels.
fn photo_sampler(device: &wgpu::Device) -> wgpu::Sampler {
    device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some("building roofs"),
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
        ..Default::default()
    })
}

/// The pipeline drawing the blocks into their picture (`buildings_depth.wgsl`).
fn pipeline(device: &wgpu::Device) -> wgpu::RenderPipeline {
    let shader = device.create_shader_module(wgpu::include_wgsl!("buildings_depth.wgsl"));
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("buildings"),
        layout: None,
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: Some("vertex"),
            compilation_options: Default::default(),
            buffers: &[Some(wgpu::VertexBufferLayout {
                array_stride: VERTEX_BYTES,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &wgpu::vertex_attr_array![
                    0 => Float32x2,
                    1 => Float32,
                    2 => Unorm8x4,
                    3 => Unorm8x4,
                    4 => Float32x3,
                    5 => Uint32
                ],
            })],
        },
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: Some(wgpu::DepthStencilState {
            format: DEPTH_FORMAT,
            depth_write_enabled: Some(true),
            depth_compare: Some(wgpu::CompareFunction::Greater),
            stencil: Default::default(),
            bias: Default::default(),
        }),
        multisample: wgpu::MultisampleState {
            count: SAMPLES,
            ..Default::default()
        },
        fragment: Some(wgpu::FragmentState {
            module: &shader,
            entry_point: Some("fragment"),
            compilation_options: Default::default(),
            // No blending: the depth test leaves the nearest face, already
            // premultiplied, and egui blends the picture over the globe.
            targets: &[Some(COLOUR_FORMAT.into())],
        }),
        multiview_mask: None,
        cache: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use globecraft_render::live_layers::{FRAME_PHOTO, NO_ROOF};

    /// A GPU to draw on (a software one will do), or none on a machine without.
    fn device() -> Option<(wgpu::Device, wgpu::Queue)> {
        crate::app::screenshots::hold_the_harness_lock();
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends: wgpu::Backends::PRIMARY,
            ..wgpu::InstanceDescriptor::new_without_display_handle()
        });
        let adapter = pollster::block_on(instance.request_adapter(&Default::default())).ok()?;
        pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            required_features: adapter.features() & wgpu::Features::TEXTURE_COMPRESSION_BC,
            ..Default::default()
        }))
        .ok()
    }

    /// A corner as `GpuCorner` lays it out: its colour and tint, its place (a roof's
    /// in the frame times its ground's depth, and that depth; a wall's in metres).
    struct Laid {
        at: [f32; 2],
        nearness: f32,
        colour: [u8; 4],
        tint: [u8; 4],
        place: [f32; 3],
        roof: u32,
    }

    impl Laid {
        fn bytes(&self) -> Vec<u8> {
            let mut bytes = Vec::new();
            for value in [self.at[0], self.at[1], self.nearness] {
                bytes.extend(value.to_le_bytes());
            }
            bytes.extend(self.colour);
            bytes.extend(self.tint);
            for value in self.place {
                bytes.extend(value.to_le_bytes());
            }
            bytes.extend(self.roof.to_le_bytes());
            bytes
        }
    }

    /// A wall's corner (colour and tint alike) at its place in metres.
    fn wall_corner(
        at: [f32; 2],
        nearness: f32,
        colour: [u8; 4],
        metres: [f32; 2],
        roof: u32,
    ) -> Vec<u8> {
        Laid {
            at,
            nearness,
            colour,
            tint: colour,
            place: [metres[0], metres[1], 0.0],
            roof,
        }
        .bytes()
    }

    /// A picture of one colour, as the frame's texture is held.
    fn one_colour(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        size: u32,
        rgba: [u8; 4],
    ) -> wgpu::TextureView {
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d {
                width: size,
                height: size,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: COLOUR_FORMAT,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let pixels: Vec<u8> = (0..size * size).flat_map(|_| rgba).collect();
        queue.write_texture(
            texture.as_image_copy(),
            &pixels,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(4 * size),
                rows_per_image: None,
            },
            texture.size(),
        );
        texture.create_view(&Default::default())
    }

    #[test]
    fn photographed_roofs_show_the_frame_and_other_faces_their_colour() {
        let Some((device, queue)) = device() else {
            eprintln!("No GPU adapter: skipped");
            return;
        };
        const SIZE: u32 = 8;
        let texture = |format, samples, usage| {
            device.create_texture(&wgpu::TextureDescriptor {
                label: None,
                size: wgpu::Extent3d {
                    width: SIZE,
                    height: SIZE,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: samples,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage,
                view_formats: &[],
            })
        };
        // A third of the picture is a roof showing the frame (one colour) at half light,
        // a third a roof whose ground lies past the frame (its plain blue), a third green.
        let frame = one_colour(&device, &queue, 4, [200, 100, 50, 255]);
        let (half, blue, green) = ([128, 128, 128, 255], [0, 0, 255, 255], [0, 255, 0, 255]);
        let third = 1.0 / 3.0;
        let mut corners = Vec::new();
        for (left, right, colour, inside, roof) in [
            (-1.0, -third, blue, true, FRAME_PHOTO),
            (-third, third, blue, false, FRAME_PHOTO),
            (third, 1.0, green, true, NO_ROOF),
        ] {
            // Inside: a quarter of the frame; past it: a frame and more to the right.
            let place = |x: f32, y: f32| match inside {
                true => [x * 0.25, y * 0.25, 1.0],
                false => [1.5 + x, y, 1.0],
            };
            for (at, place) in [
                ([left, -1.0], place(0.0, 0.0)),
                ([right, -1.0], place(1.0, 0.0)),
                ([right, 1.0], place(1.0, 1.0)),
                ([left, 1.0], place(0.0, 1.0)),
            ] {
                corners.extend(
                    Laid {
                        at,
                        nearness: 0.5,
                        colour,
                        tint: half,
                        place,
                        roof,
                    }
                    .bytes(),
                );
            }
        }
        let triangles: Vec<u8> = [0u32, 1, 2, 0, 2, 3, 4, 5, 6, 4, 6, 7, 8, 9, 10, 8, 10, 11]
            .iter()
            .flat_map(|index| index.to_le_bytes())
            .collect();
        let buffer = |bytes: &[u8], usage| {
            let buffer = device.create_buffer(&wgpu::BufferDescriptor {
                label: None,
                size: bytes.len() as u64,
                usage: usage | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            queue.write_buffer(&buffer, 0, bytes);
            buffer
        };
        let pipeline = pipeline(&device);
        let roofs = photograph(
            &device,
            &pipeline,
            &frame,
            &photo_sampler(&device),
            pass_settings(1.0, f32::MAX, None),
        );
        let no_facades = facades::Facades::new(&device)
            .bind(&device, &queue, &pipeline, &[])
            .0;
        let attachment = wgpu::TextureUsages::RENDER_ATTACHMENT;
        let samples = texture(COLOUR_FORMAT, SAMPLES, attachment).create_view(&Default::default());
        let depth = texture(DEPTH_FORMAT, SAMPLES, attachment).create_view(&Default::default());
        let shown = texture(COLOUR_FORMAT, 1, attachment | wgpu::TextureUsages::COPY_SRC);
        let shown_view = shown.create_view(&Default::default());
        let (corner_buffer, triangle_buffer) = (
            buffer(&corners, wgpu::BufferUsages::VERTEX),
            buffer(&triangles, wgpu::BufferUsages::INDEX),
        );
        let mut encoder = device.create_command_encoder(&Default::default());
        draw_pass(
            &mut encoder,
            &pipeline,
            [&roofs, &no_facades],
            Targets {
                samples: &samples,
                depth: &depth,
                shown: &shown_view,
            },
            Drawn {
                corners: (&corner_buffer, corners.len() as u64),
                triangles: (&triangle_buffer, triangles.len() as u64),
                count: 18,
            },
            None,
        );
        // Rows are copied in whole multiples of 256 bytes.
        let row = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
        let read = device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: u64::from(row * SIZE),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        encoder.copy_texture_to_buffer(
            shown.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &read,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(row),
                    rows_per_image: None,
                },
            },
            shown.size(),
        );
        queue.submit([encoder.finish()]);
        read.slice(..).map_async(wgpu::MapMode::Read, |_| {});
        device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
        let pixels = read.slice(..).get_mapped_range().unwrap().to_vec();
        let pixel = |x: u32, y: u32| {
            let at = (y * row + 4 * x) as usize;
            [pixels[at], pixels[at + 1], pixels[at + 2], pixels[at + 3]]
        };
        // The frame at half light; past the frame the roof's blue; then green.
        let left = pixel(1, 4);
        for (channel, expected) in [100, 50, 25].into_iter().enumerate() {
            assert!(left[channel].abs_diff(expected) <= 2, "{left:?}");
        }
        assert_eq!(left[3], 255);
        assert_eq!(pixel(4, 4), blue);
        assert_eq!(pixel(7, 4), green);
    }

    /// `corners` (a quad: two triangles) drawn alone into a `size`-pixel square
    /// picture with a black frame; its pixels, row by row.
    fn drawn_alone(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        corners: &[u8],
        size: u32,
    ) -> Vec<[u8; 4]> {
        drawn_alone_on(device, queue, corners, size, None, None)
    }

    /// As `drawn_alone` (quads, each two triangles), over `frame` when given, with the
    /// share of its rows the screen covers, and in the LiDAR view right of its split
    /// when given.
    fn drawn_alone_on(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        corners: &[u8],
        size: u32,
        frame: Option<(&wgpu::TextureView, f32)>,
        lidar: Option<(LidarView, LidarRelief)>,
    ) -> Vec<[u8; 4]> {
        drawn_with(device, queue, corners, size, frame, lidar, &[])
    }

    /// As `drawn_alone_on`, with the models' photographs.
    fn drawn_with(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        corners: &[u8],
        size: u32,
        frame: Option<(&wgpu::TextureView, f32)>,
        lidar: Option<(LidarView, LidarRelief)>,
        facades: &[Option<Arc<globecraft_data::building_models::facade::Facade>>],
    ) -> Vec<[u8; 4]> {
        let texture = |format, samples, usage| {
            device.create_texture(&wgpu::TextureDescriptor {
                label: None,
                size: wgpu::Extent3d {
                    width: size,
                    height: size,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: samples,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage,
                view_formats: &[],
            })
        };
        let buffer = |bytes: &[u8], usage| {
            let buffer = device.create_buffer(&wgpu::BufferDescriptor {
                label: None,
                size: bytes.len() as u64,
                usage: usage | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            queue.write_buffer(&buffer, 0, bytes);
            buffer
        };
        let pipeline = pipeline(device);
        let black = one_colour(device, queue, 1, [0, 0, 0, 255]);
        let (frame, rows) = frame.unwrap_or((&black, 1.0));
        let split_px = lidar.map_or(f32::MAX, |(lidar, _)| lidar.split_px(size as f32).0);
        let settings = pass_settings(rows, split_px, lidar);
        let roofs = photograph(device, &pipeline, frame, &photo_sampler(device), settings);
        let quads = corners.len() as u32 / (4 * VERTEX_BYTES as u32);
        let triangles: Vec<u8> = (0..quads)
            .flat_map(|quad| [0u32, 1, 2, 0, 2, 3].map(|i| quad * 4 + i))
            .collect::<Vec<u32>>()
            .iter()
            .flat_map(|index| index.to_le_bytes())
            .collect();
        let no_facades = facades::Facades::new(device)
            .bind(device, queue, &pipeline, facades)
            .0;
        let attachment = wgpu::TextureUsages::RENDER_ATTACHMENT;
        let samples = texture(COLOUR_FORMAT, SAMPLES, attachment).create_view(&Default::default());
        let depth = texture(
            DEPTH_FORMAT,
            SAMPLES,
            attachment | wgpu::TextureUsages::TEXTURE_BINDING,
        )
        .create_view(&Default::default());
        let shown = texture(COLOUR_FORMAT, 1, attachment | wgpu::TextureUsages::COPY_SRC);
        let shown_view = shown.create_view(&Default::default());
        let shading = lidar.map(|_| {
            let shading = shading_pipeline(device);
            let group = shading_group(
                device,
                &shading,
                &depth,
                [
                    split_px,
                    LIDAR_SHADING_STRENGTH,
                    1.0,
                    lidar.map_or(0.0, |(lidar, _)| f32::from(u8::from(lidar.split_px(1.0).1))),
                ],
            );
            (shading, group)
        });
        let (corner_buffer, triangle_buffer) = (
            buffer(corners, wgpu::BufferUsages::VERTEX),
            buffer(&triangles, wgpu::BufferUsages::INDEX),
        );
        let mut encoder = device.create_command_encoder(&Default::default());
        draw_pass(
            &mut encoder,
            &pipeline,
            [&roofs, &no_facades],
            Targets {
                samples: &samples,
                depth: &depth,
                shown: &shown_view,
            },
            Drawn {
                corners: (&corner_buffer, corners.len() as u64),
                triangles: (&triangle_buffer, triangles.len() as u64),
                count: 6 * quads,
            },
            shading.as_ref(),
        );
        let row = (4 * size).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let read = device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: u64::from(row * size),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        encoder.copy_texture_to_buffer(
            shown.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &read,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(row),
                    rows_per_image: None,
                },
            },
            shown.size(),
        );
        queue.submit([encoder.finish()]);
        read.slice(..).map_async(wgpu::MapMode::Read, |_| {});
        device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
        let bytes = read.slice(..).get_mapped_range().unwrap().to_vec();
        (0..size)
            .flat_map(|y| (0..size).map(move |x| (y, x)))
            .map(|(y, x)| {
                let at = (y * row + 4 * x) as usize;
                [bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]]
            })
            .collect()
    }

    #[test]
    fn a_models_own_photograph_shows_where_it_is_and_the_plain_colour_where_not() {
        use globecraft_data::building_models::facade::Facade;
        use globecraft_render::live_layers::FACADE_PHOTO;
        let Some((device, queue)) = device() else {
            eprintln!("No GPU adapter: skipped");
            return;
        };
        if !facades::supported(&device) {
            eprintln!("No BC1 textures: skipped");
            return;
        }
        // Two pictures, red over blue and green alone: the wall shows the first, half
        // lit; another asks for one that is not there.
        let red_over_blue = image::RgbImage::from_fn(64, 64, |_, y| {
            image::Rgb(if y < 32 { [255, 0, 0] } else { [0, 0, 255] })
        });
        let green = image::RgbImage::from_pixel(256, 128, image::Rgb([0, 255, 0]));
        let facades = [
            Some(Arc::new(Facade::of(green))),
            Some(Arc::new(Facade::of(red_over_blue))),
        ];
        let quad = |[x0, x1]: [f32; 2], picture: u32| -> Vec<u8> {
            [
                ([x0, -1.0], [0.0, 1.0, 0.0]),
                ([x1, -1.0], [1.0, 1.0, 0.0]),
                ([x1, 1.0], [1.0, 0.0, 0.0]),
                ([x0, 1.0], [0.0, 0.0, 0.0]),
            ]
            .into_iter()
            .flat_map(|(at, place)| {
                Laid {
                    at,
                    nearness: 0.5,
                    colour: [90, 90, 90, 255],
                    tint: [128, 128, 128, 255],
                    place,
                    roof: FACADE_PHOTO | picture,
                }
                .bytes()
            })
            .collect()
        };
        let corners = [
            quad([-1.0, 0.0], 1),
            quad([0.0, 0.5], 0),
            quad([0.5, 1.0], 2),
        ]
        .concat();
        let picture = drawn_with(&device, &queue, &corners, 16, None, None, &facades);
        let near = |x: usize, y: usize, expected: [u8; 3]| {
            let found = picture[y * 16 + x];
            let close = (0..3).all(|c| found[c].abs_diff(expected[c]) <= 6);
            assert!(close, "({x}, {y}): {found:?}, not {expected:?}");
        };
        near(3, 3, [128, 0, 0]);
        near(3, 12, [0, 0, 128]);
        near(9, 8, [0, 128, 0]);
        near(14, 8, [90, 90, 90]);
    }

    #[test]
    fn the_lidar_view_shows_points_alone_by_height_and_shades_their_edges() {
        let Some((device, queue)) = device() else {
            eprintln!("No GPU adapter: skipped");
            return;
        };
        const SIZE: u32 = 16;
        // A quad from x0 to x1 and y0 to y1 (clip space, y up).
        let quad = |[x0, x1, y0, y1]: [f32; 4], nearness, colour, place, roof| -> Vec<u8> {
            [[x0, y0], [x1, y0], [x1, y1], [x0, y1]]
                .into_iter()
                .flat_map(|at| {
                    Laid {
                        at,
                        nearness,
                        colour,
                        tint: colour,
                        place,
                        roof,
                    }
                    .bytes()
                })
                .collect()
        };
        let white = [255, 255, 255, 255];
        let corners = [
            // The ground, far, lowest: everywhere.
            quad(
                [-1.0, 1.0, -1.0, 1.0],
                0.2,
                white,
                [0.0, 2.0, 0.0],
                LIDAR_POINT,
            ),
            // A tree's point, nearer and 20 m up, at the right (pixels 12 to 15).
            quad(
                [0.5, 1.0, -1.0, 1.0],
                0.8,
                white,
                [20.0, 5.0, 0.0],
                LIDAR_POINT,
            ),
            // A block's face, nearest, across the split at the top (pixels 6 to 9,
            // rows 0 to 3).
            quad(
                [-0.25, 0.25, 0.5, 1.0],
                0.9,
                [200, 0, 0, 255],
                [0.0; 3],
                NO_ROOF,
            ),
        ]
        .concat();
        let view = LidarView {
            split: 0.5,
            ..LidarView::default()
        };
        let span = LidarRelief {
            low_m: 0.0,
            high_m: 20.0,
            grey: false,
        };
        let picture = drawn_alone_on(&device, &queue, &corners, SIZE, None, Some((view, span)));
        let pixel = |x: u32, y: u32| picture[(y * SIZE + x) as usize];
        let byte = |c: f32| (c * 255.0).round() as u8;
        let opaque = |c: [f32; 3]| {
            let [r, g, b] = c.map(byte);
            [r, g, b, 255]
        };
        // The quads' tint, their shade, is full: lit to `RELIEF_LIGHT`.
        let lit = |c: [f32; 3]| c.map(|c| (c * RELIEF_LIGHT).min(1.0));
        let stops = globecraft_render::LIDAR_HEIGHT_STOPS;
        let (low, high) = (opaque(lit(stops[0])), opaque(lit(stops[5])));
        let near = |a: [u8; 4], b: &[u8]| a.iter().zip(b).all(|(a, b)| a.abs_diff(*b) <= 1);
        // Left of the split, the view as always: the point and the block in their colours.
        assert_eq!(pixel(2, 10), white);
        assert_eq!(pixel(7, 2), [200, 0, 0, 255]);
        // Right of it: points alone, low blue and high red; the block is not drawn.
        assert!(near(pixel(9, 10), &low), "{:?}", pixel(9, 10));
        assert!(near(pixel(9, 2), &low), "{:?}", pixel(9, 2));
        assert!(near(pixel(14, 10), &high), "{:?}", pixel(14, 10));
        // The ground beside the nearer tree point is shaded dark.
        assert!(
            pixel(11, 10)[2] < pixel(9, 10)[2] / 2,
            "{:?}",
            pixel(11, 10)
        );
        // Ground only, its relief in grey: the tree point is gone, nothing shades the
        // ground, lit full.
        let grey = LidarView {
            colours: LidarColours::Relief,
            ground_only: true,
            ..view
        };
        let picture = drawn_alone_on(&device, &queue, &corners, SIZE, None, Some((grey, span)));
        let pixel = |x: u32, y: u32| picture[(y * SIZE + x) as usize];
        let ground = [byte(globecraft_render::LIDAR_GREY * RELIEF_LIGHT); 3];
        for x in [9, 11, 14] {
            assert!(near(pixel(x, 10), &ground), "{x}: {:?}", pixel(x, 10));
        }
        // Moved left of the split: the points alone there, the view as always right.
        let left = LidarView { left: true, ..view };
        let picture = drawn_alone_on(&device, &queue, &corners, SIZE, None, Some((left, span)));
        let pixel = |x: u32, y: u32| picture[(y * SIZE + x) as usize];
        assert!(near(pixel(2, 10), &low), "{:?}", pixel(2, 10));
        assert_eq!(pixel(14, 10), white);
        assert_eq!(pixel(9, 2), [200, 0, 0, 255]);
        // Over the whole view: points alone everywhere, the block nowhere.
        let full = LidarView { full: true, ..view };
        let picture = drawn_alone_on(&device, &queue, &corners, SIZE, None, Some((full, span)));
        let pixel = |x: u32, y: u32| picture[(y * SIZE + x) as usize];
        assert!(near(pixel(2, 10), &low), "{:?}", pixel(2, 10));
        assert!(near(pixel(7, 2), &low), "{:?}", pixel(7, 2));
        assert!(near(pixel(14, 10), &high), "{:?}", pixel(14, 10));
    }

    #[test]
    fn walls_show_windows_by_day_and_some_lit_at_night() {
        let Some((device, queue)) = device() else {
            eprintln!("No GPU adapter: skipped");
            return;
        };
        // A wall 12 m along and 12 m up filling the picture: four bays, four storeys.
        // `tint` is the open ground's light, which says whether it is night.
        let lit_wall = |colour: [u8; 4], tint: [u8; 4]| {
            let seed = globecraft_render::live_layers::WALL_FACE | 12345;
            let mut corners = Vec::new();
            for (at, place) in [
                ([-1.0, -1.0], [0.0, 0.0]),
                ([1.0, -1.0], [12.0, 0.0]),
                ([1.0, 1.0], [12.0, 12.0]),
                ([-1.0, 1.0], [0.0, 12.0]),
            ] {
                let mut corner = wall_corner(at, 0.5, colour, place, seed);
                corner[16..20].copy_from_slice(&tint);
                corners.extend(corner);
            }
            corners
        };
        let wall = |colour: [u8; 4]| lit_wall(colour, colour);
        let day = drawn_alone(&device, &queue, &wall([200, 200, 200, 255]), 64);
        let panes = day.iter().filter(|pixel| pixel[0] < 150).count();
        // Panes cover about a quarter of the wall; the rest is the wall's colour.
        assert!((600..1600).contains(&panes), "{panes} panes");
        assert!(
            day.iter()
                .filter(|pixel| **pixel == [200, 200, 200, 255])
                .count()
                > 2000
        );
        let night = drawn_alone(&device, &queue, &wall([10, 10, 10, 255]), 64);
        let lit = night.iter().filter(|pixel| pixel[0] > 150).count();
        // Some of the sixteen windows are lit warm, not all.
        assert!(lit > 0 && lit < panes, "{lit} lit of {panes}");
        // A wall as dark in a shadow by day keeps its lamps off (Julien, 2026-12-02).
        let shaded = drawn_alone(
            &device,
            &queue,
            &lit_wall([10, 10, 10, 255], [200, 200, 200, 255]),
            64,
        );
        assert_eq!(shaded.iter().filter(|pixel| pixel[0] > 150).count(), 0);
    }

    #[test]
    fn windows_follow_a_wall_in_perspective() {
        let Some((device, queue)) = device() else {
            eprintln!("No GPU adapter: skipped");
            return;
        };
        // A wall 12 m along (four bays) and one storey up, whose right end is four times
        // as far as its left (so a quarter as tall): the near bay takes more of the
        // picture than the three far ones. Drawn straight on screen (affine), each half
        // would hold two bays.
        let seed = globecraft_render::live_layers::WALL_FACE | 12345;
        let up_m = 3.52;
        let mut corners = Vec::new();
        for (at, nearness, place) in [
            ([-1.0, -1.0], 1.0, [0.0, 0.0]),
            ([1.0, -0.25], 0.25, [12.0, 0.0]),
            ([1.0, 0.25], 0.25, [12.0, up_m]),
            ([-1.0, 1.0], 1.0, [0.0, up_m]),
        ] {
            corners.extend(wall_corner(at, nearness, [200, 200, 200, 255], place, seed));
        }
        let size = 128;
        let picture = drawn_alone(&device, &queue, &corners, size);
        // The middle row runs along the wall half way up, through its windows.
        let row = size as usize / 2;
        let panes: Vec<bool> = picture[row * size as usize..(row + 1) * size as usize]
            .iter()
            .map(|pixel| pixel[0] < 150)
            .collect();
        let windows = |half: &[bool]| {
            half.windows(2).filter(|pair| pair[1] && !pair[0]).count() + usize::from(half[0])
        };
        let (left, right) = panes.split_at(size as usize / 2);
        assert_eq!((windows(left), windows(right)), (1, 3), "{panes:?}");
    }

    #[test]
    fn a_roof_takes_the_frame_in_perspective() {
        let Some((device, queue)) = device() else {
            eprintln!("No GPU adapter: skipped");
            return;
        };
        // A roof on the ground whose right end is four times as far as its left: the
        // frame's left half red, its right half blue. Its corners' ground runs across
        // the whole frame; divided per pixel, the colours part where the frame's middle
        // is, the picture's middle here. Divided per corner (as before), they parted at
        // 0.6 to the right: the photograph slid along the roof.
        let frame = {
            let texture = device.create_texture(&wgpu::TextureDescriptor {
                label: None,
                size: wgpu::Extent3d {
                    width: 2,
                    height: 1,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: COLOUR_FORMAT,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            });
            queue.write_texture(
                texture.as_image_copy(),
                &[255, 0, 0, 255, 0, 0, 255, 255],
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(8),
                    rows_per_image: None,
                },
                texture.size(),
            );
            texture.create_view(&Default::default())
        };
        let white = [255, 255, 255, 255];
        let mut corners = Vec::new();
        for (at, nearness, share) in [
            ([-1.0, -1.0], 1.0, [0.0, 0.0]),
            ([1.0, -0.25], 0.25, [1.0, 0.0]),
            ([1.0, 0.25], 0.25, [1.0, 1.0]),
            ([-1.0, 1.0], 1.0, [0.0, 1.0]),
        ] {
            let depth: f32 = 1.0 / nearness;
            corners.extend(
                Laid {
                    at,
                    nearness,
                    colour: [0, 255, 0, 255],
                    tint: white,
                    place: [share[0] * depth, share[1] * depth, depth],
                    roof: FRAME_PHOTO,
                }
                .bytes(),
            );
        }
        let size = 64;
        let picture = drawn_alone_on(&device, &queue, &corners, size, Some((&frame, 1.0)), None);
        let row = &picture[(size / 2 * size) as usize..((size / 2 + 1) * size) as usize];
        let reds = row.iter().take_while(|pixel| pixel[0] > 128).count();
        assert!(
            row.iter().all(|pixel| pixel[1] < 64),
            "no plain colour: {row:?}"
        );
        assert!((30..=34).contains(&reds), "{reds} red of {size}");

        // A frame reaching as far again below the screen (`Basis::extended_below`),
        // red above, blue below: the screen is its upper half, so the roof, whose
        // ground runs from the screen's top to its bottom, is red throughout.
        let tall = {
            let texture = device.create_texture(&wgpu::TextureDescriptor {
                label: None,
                size: wgpu::Extent3d {
                    width: 1,
                    height: 2,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: COLOUR_FORMAT,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            });
            queue.write_texture(
                texture.as_image_copy(),
                &[255, 0, 0, 255, 0, 0, 255, 255],
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(4),
                    rows_per_image: None,
                },
                texture.size(),
            );
            texture.create_view(&Default::default())
        };
        // Its sampler is linear: the screen's bottom, the frame's middle, blends.
        let picture = drawn_alone_on(&device, &queue, &corners, size, Some((&tall, 0.5)), None);
        let reddish = picture
            .iter()
            .filter(|pixel| pixel[3] > 0 && pixel[0] > pixel[2])
            .count();
        let drawn = picture.iter().filter(|pixel| pixel[3] > 0).count();
        assert!(reddish * 10 >= drawn * 9, "{reddish} reddish of {drawn}");

        // Without the frame's picture on the GPU (no rows), the roof's own colour.
        let picture = drawn_alone_on(&device, &queue, &corners, size, Some((&frame, 0.0)), None);
        assert!(
            picture
                .iter()
                .filter(|pixel| pixel[3] > 0)
                .all(|pixel| pixel[0] == 0 && pixel[2] == 0 && pixel[1] == pixel[3]),
            "plain green: {:?}",
            picture
                .iter()
                .filter(|pixel| pixel[3] > 0)
                .take(4)
                .collect::<Vec<_>>()
        );
    }
}
