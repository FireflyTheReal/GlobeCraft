//! Draws what stands around the wearer, for one eye at a time.
use crate::{Corner, Mark, Surface};
use glam::{Mat4, Vec3};
use wgpu::util::DeviceExt;

/// A mark is this large (metres from its middle).
const MARK_M: f32 = 0.45;
/// What shows where there is no picture (an ordinary photo does not reach around), linear.
const DUSK: wgpu::Color = wgpu::Color {
    r: 0.009,
    g: 0.016,
    b: 0.026,
    a: 1.0,
};
/// Surfaces held at most; beyond it the first sharp ones go.
const MAX_SURFACES: usize = 96;

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct View {
    clip: [f32; 16],
    shine: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Lies {
    middle: [f32; 4],
    part: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct MarkCorner {
    at: [f32; 3],
    place: [f32; 2],
    meant: [f32; 2],
}

const PICTURE_CORNER: [wgpu::VertexAttribute; 2] =
    wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x2];
const MARK_CORNER: [wgpu::VertexAttribute; 3] =
    wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x2, 2 => Float32x2];

struct Held {
    corners: wgpu::Buffer,
    triangles: wgpu::Buffer,
    count: u32,
    picture: wgpu::BindGroup,
}

/// The surroundings on the graphics chip.
pub struct Painter {
    device: wgpu::Device,
    queue: wgpu::Queue,
    pictures: wgpu::RenderPipeline,
    marks: wgpu::RenderPipeline,
    picture_layout: wgpu::BindGroupLayout,
    smoothly: wgpu::Sampler,
    eyes: [(wgpu::Buffer, wgpu::BindGroup); 2],
    held: Vec<Held>,
    mark_corners: Option<(wgpu::Buffer, u32)>,
}

impl Painter {
    /// For images of `format`, which must be an sRGB one.
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue, format: wgpu::TextureFormat) -> Self {
        let shader = device.create_shader_module(wgpu::include_wgsl!("paint.wgsl"));
        let eye_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("eye"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let bits = |binding, ty| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty,
            count: None,
        };
        let picture_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("picture"),
            entries: &[
                bits(
                    0,
                    wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                ),
                bits(
                    1,
                    wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                ),
                bits(
                    2,
                    wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                ),
            ],
        });
        let pipeline = |entries: (&str, &str), groups: &[_], buffer, blend| {
            let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some(entries.0),
                bind_group_layouts: groups,
                immediate_size: 0,
            });
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(entries.0),
                layout: Some(&layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some(entries.0),
                    compilation_options: Default::default(),
                    buffers: &[Some(buffer)],
                },
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: None,
                multisample: Default::default(),
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some(entries.1),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format,
                        blend,
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let pictures = pipeline(
            ("picture_corner", "picture_point"),
            &[Some(&eye_layout), Some(&picture_layout)],
            wgpu::VertexBufferLayout {
                array_stride: size_of::<Corner>() as u64,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &PICTURE_CORNER,
            },
            None,
        );
        let marks = pipeline(
            ("mark_corner", "mark_point"),
            &[Some(&eye_layout)],
            wgpu::VertexBufferLayout {
                array_stride: size_of::<MarkCorner>() as u64,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &MARK_CORNER,
            },
            Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
        );
        let eye = || {
            let view = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("eye"),
                size: size_of::<View>() as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("eye"),
                layout: &eye_layout,
                entries: &[wgpu::BindGroupEntry {
                    binding: 0,
                    resource: view.as_entire_binding(),
                }],
            });
            (view, group)
        };
        Self {
            smoothly: device.create_sampler(&wgpu::SamplerDescriptor {
                label: Some("smoothly"),
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                ..Default::default()
            }),
            eyes: [eye(), eye()],
            picture_layout,
            device: device.clone(),
            queue: queue.clone(),
            pictures,
            marks,
            held: Vec::new(),
            mark_corners: None,
        }
    }

    /// Lets go of every picture.
    pub fn clear(&mut self) {
        self.held.clear();
        self.mark_corners = None;
    }

    /// Whether a picture is there.
    pub fn shows(&self) -> bool {
        !self.held.is_empty()
    }

    /// Puts a picture there, over the ones before it. One that does not fit the graphics
    /// chip is left out.
    pub fn add(&mut self, surface: &Surface) {
        let picture = &surface.picture;
        let (width, height) = (picture.width, picture.height);
        let most = self.device.limits().max_texture_dimension_2d;
        let fits = width.min(height) > 0 && width.max(height) <= most;
        let whole = picture.rgba.len() == width as usize * height as usize * 4;
        let known = |&corner: &u32| (corner as usize) < surface.corners.len();
        if !(fits && whole && !surface.triangles.is_empty() && surface.triangles.iter().all(known))
        {
            return;
        }
        let texture = self.device.create_texture_with_data(
            &self.queue,
            &wgpu::TextureDescriptor {
                label: Some("picture"),
                size: wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8UnormSrgb,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            },
            wgpu::util::TextureDataOrder::LayerMajor,
            &picture.rgba,
        );
        let view = texture.create_view(&Default::default());
        let lies = Lies {
            middle: surface.round.map_or([0.0; 4], |round| {
                [round.middle_deg.to_radians() as f32, 1.0, 0.0, 0.0]
            }),
            part: surface
                .round
                .map_or([0.0, 0.0, 1.0, 1.0], |round| round.part),
        };
        let lies = self.buffer(bytemuck::bytes_of(&lies), wgpu::BufferUsages::UNIFORM);
        let bound = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("picture"),
            layout: &self.picture_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&self.smoothly),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: lies.as_entire_binding(),
                },
            ],
        });
        let corners = self.buffer(
            bytemuck::cast_slice(&surface.corners),
            wgpu::BufferUsages::VERTEX,
        );
        let triangles = self.buffer(
            bytemuck::cast_slice(&surface.triangles),
            wgpu::BufferUsages::INDEX,
        );
        if self.held.len() == MAX_SURFACES {
            self.held.remove(1);
        }
        self.held.push(Held {
            corners,
            triangles,
            count: surface.triangles.len() as u32,
            picture: bound,
        });
    }

    fn buffer(&self, contents: &[u8], usage: wgpu::BufferUsages) -> wgpu::Buffer {
        self.device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: None,
                contents,
                usage,
            })
    }

    /// The marks from now on, and the one meant with how much of the long look is over.
    pub fn set_marks(&mut self, marks: &[Mark], meant: Option<(usize, f32)>) {
        let corners: Vec<MarkCorner> = (marks.iter().enumerate())
            .flat_map(|(index, mark)| {
                let middle = mark.at();
                let away = Vec3::new(middle.x, 0.0, middle.z).normalize_or(Vec3::NEG_Z) * MARK_M;
                let aside = away.cross(Vec3::Y);
                let meant = match meant {
                    Some((at, gone)) if at == index => [1.0, gone],
                    _ => [0.0; 2],
                };
                [
                    [-1.0, -1.0],
                    [1.0, -1.0],
                    [1.0, 1.0],
                    [-1.0, -1.0],
                    [1.0, 1.0],
                    [-1.0, 1.0],
                ]
                .map(|place: [f32; 2]| MarkCorner {
                    at: (middle + aside * place[0] + away * place[1]).to_array(),
                    place,
                    meant,
                })
            })
            .collect();
        self.mark_corners = (!corners.is_empty()).then(|| {
            let bytes = bytemuck::cast_slice(&corners);
            let buffer = self.buffer(bytes, wgpu::BufferUsages::VERTEX);
            (buffer, corners.len() as u32)
        });
    }

    /// Draws for one eye (0 left, 1 right) into `target`: the surroundings as `seen`
    /// (`Stand::seen_by`) takes them there, `shine` bright (0 to 1).
    pub fn draw(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        eye: usize,
        target: &wgpu::TextureView,
        seen: Mat4,
        shine: f32,
    ) {
        let (buffer, group) = &self.eyes[eye];
        let view = View {
            clip: seen.to_cols_array(),
            shine: [shine, 0.0, 0.0, 0.0],
        };
        self.queue
            .write_buffer(buffer, 0, bytemuck::bytes_of(&view));
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("eye"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(DUSK),
                    store: wgpu::StoreOp::Store,
                },
            })],
            ..Default::default()
        });
        pass.set_pipeline(&self.pictures);
        pass.set_bind_group(0, group, &[]);
        for held in &self.held {
            pass.set_bind_group(1, &held.picture, &[]);
            pass.set_vertex_buffer(0, held.corners.slice(..));
            pass.set_index_buffer(held.triangles.slice(..), wgpu::IndexFormat::Uint32);
            pass.draw_indexed(0..held.count, 0, 0..1);
        }
        if let Some((corners, count)) = &self.mark_corners {
            pass.set_pipeline(&self.marks);
            pass.set_bind_group(0, group, &[]);
            pass.set_vertex_buffer(0, corners.slice(..));
            pass.draw(0..*count, 0..1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Picture;
    use crate::view::{Eye, Stand};
    use std::sync::Arc;

    const SIZE: u32 = 256;

    /// A picture of one colour, `half` metres to each side of straight ahead (north).
    fn board(colour: [u8; 4], half: f32) -> Surface {
        let corner = |x: f32, y: f32| Corner {
            at: [x * half, y * half, -4.0],
            place: [(x + 1.0) / 2.0, (1.0 - y) / 2.0],
        };
        Surface {
            picture: Picture {
                width: 2,
                height: 2,
                rgba: Arc::new(colour.repeat(4)),
            },
            corners: vec![
                corner(-1.0, -1.0),
                corner(1.0, -1.0),
                corner(1.0, 1.0),
                corner(-1.0, 1.0),
            ],
            triangles: vec![0, 1, 2, 0, 2, 3],
            round: None,
        }
    }

    /// What the left eye sees, as pixels from the top left.
    fn picture(painter: &Painter, shine: f32) -> Vec<[u8; 4]> {
        let texture = painter.device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d {
                width: SIZE,
                height: SIZE,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8UnormSrgb,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let eye = Eye {
            at: Vec3::ZERO,
            turned: glam::Quat::IDENTITY,
            sees: [-1.0, 1.0, 1.0, -1.0],
        };
        let mut encoder = painter.device.create_command_encoder(&Default::default());
        let view = texture.create_view(&Default::default());
        let seen = Stand::default().seen_by(&eye);
        painter.draw(&mut encoder, 0, &view, seen, shine);
        let buffer = painter.device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: u64::from(SIZE * SIZE * 4),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        encoder.copy_texture_to_buffer(
            texture.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(SIZE * 4),
                    rows_per_image: None,
                },
            },
            texture.size(),
        );
        painter.queue.submit([encoder.finish()]);
        buffer.slice(..).map_async(wgpu::MapMode::Read, |_| ());
        painter
            .device
            .poll(wgpu::PollType::wait_indefinitely())
            .unwrap();
        let bytes = buffer.slice(..).get_mapped_range().unwrap().to_vec();
        bytemuck::cast_slice(&bytes).to_vec()
    }

    #[test]
    fn pictures_and_marks_stand_where_they_are_told() {
        let instance = wgpu::Instance::default();
        let Ok(adapter) = pollster::block_on(instance.request_adapter(&Default::default())) else {
            eprintln!("no graphics adapter: not checked");
            return;
        };
        let device = adapter.request_device(&Default::default());
        let (device, queue) = pollster::block_on(device).unwrap();
        let mut painter = Painter::new(&device, &queue, wgpu::TextureFormat::Rgba8UnormSrgb);
        // In 64ths of the picture.
        let at =
            |pixels: &[[u8; 4]], x: u32, y: u32| pixels[((y * SIZE + x) * (SIZE / 64)) as usize];
        // Nothing but dusk.
        let dusk = at(&picture(&painter, 1.0), 32, 32);
        assert!(dusk[2] > dusk[0] && dusk[2] < 60, "{dusk:?}");
        painter.add(&board([200, 40, 0, 255], 2.0));
        painter.add(&board([0, 160, 90, 255], 1.0));
        let pixels = picture(&painter, 1.0);
        // The later one over the first; both as they were, and dusk around.
        let close = |a: [u8; 4], b: [u8; 4]| a.iter().zip(b).all(|(a, b)| a.abs_diff(b) <= 1);
        assert!(close(at(&pixels, 32, 32), [0, 160, 90, 255]));
        assert!(close(at(&pixels, 20, 32), [200, 40, 0, 255]));
        assert!(close(at(&pixels, 4, 32), dusk));
        assert!(at(&picture(&painter, 0.0), 32, 32)[1] < 2);
        // A mark ahead on the ground: a dot in its middle, white, then blue once meant.
        let mark = Mark {
            bearing_deg: 0.0,
            metres: 2.0,
            below_m: 1.0,
        };
        painter.set_marks(&[mark], None);
        // One down in two ahead: a quarter of the picture under its middle.
        let white = at(&picture(&painter, 1.0), 32, 48);
        assert!(white[..3].iter().all(|&value| value > 220), "{white:?}");
        painter.set_marks(&[mark], Some((0, 0.0)));
        let blue = at(&picture(&painter, 1.0), 32, 48);
        assert!(blue[2] > 220 && blue[0] < 90, "{blue:?}");
        // A part of a round photo, left half black, right half white, is told by direction:
        // on a slanted board its middle is still straight ahead.
        let mut slanted = board([0; 4], 2.0);
        slanted.picture.rgba =
            Arc::new([[0, 0, 0, 255], [255; 4], [0, 0, 0, 255], [255; 4]].concat());
        for corner in &mut slanted.corners {
            corner.at[2] -= corner.at[0] * 1.5;
        }
        slanted.round = Some(crate::Round {
            middle_deg: 90.0,
            // A quarter turn left of its middle: north, 60 degrees wide.
            part: [0.25 - 1.0 / 12.0, 0.25, 1.0 / 6.0, 0.5],
        });
        painter.clear();
        painter.add(&slanted);
        let pixels = picture(&painter, 1.0);
        let (left, right) = (at(&pixels, 29, 32)[0], at(&pixels, 35, 32)[0]);
        // About a third and two thirds of the light, half of it in the middle.
        assert!(
            (140..170).contains(&left) && (205..230).contains(&right),
            "{left} {right}"
        );
        assert!((175..200).contains(&at(&pixels, 32, 32)[0]));
        painter.clear();
        assert!(!painter.shows());
        assert!(close(at(&picture(&painter, 1.0), 32, 48), dusk));
    }
}
