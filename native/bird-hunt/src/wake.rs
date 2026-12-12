use glam::Vec3;
use webgpu_wasm::render::target::RenderTarget;
use wgpu::util::DeviceExt;

const LIFETIME: f32 = 0.23;
const NEAR: f32 = 0.62;
const MAX_SECTION: f32 = 1.65;
const CAPACITY: usize = crate::round::BOLT_COUNT * 40;
const SIDES: u16 = 24;
const ROWS: u16 = 4;
const INSTANCE_BYTES: usize = 40;

struct AirSection {
    start: Vec3,
    direction: Vec3,
    distance: f32,
    length: f32,
    age_at_start: f32,
}

#[derive(Default)]
pub struct Wake {
    sections: Vec<AirSection>,
}

impl Wake {
    pub fn clear(&mut self) {
        self.sections.clear();
    }

    pub fn age(&mut self, dt: f32) {
        self.sections.retain_mut(|s| {
            s.age_at_start += dt;
            s.age_at_start < LIFETIME + s.length / crate::round::BOLT_SPEED
        });
    }

    // Cover and hits clip this interval before it reaches the renderer.
    pub fn travel(&mut self, bolt: crate::round::Bolt, step: f32, dt: f32) {
        let distance = bolt.distance_travelled();
        let mut offset = (NEAR - distance).max(0.);
        while offset + 0.0001 < step && self.sections.len() < CAPACITY {
            let length = MAX_SECTION.min(step - offset);
            self.sections.push(AirSection {
                start: bolt.pos + bolt.dir * offset,
                direction: bolt.dir,
                distance: distance + offset,
                length,
                age_at_start: (dt - offset / crate::round::BOLT_SPEED).max(0.),
            });
            offset += length;
        }
    }
}

struct Scratch {
    size: (u32, u32),
    view: wgpu::TextureView,
    copy_group: wgpu::BindGroup,
    warp_group: wgpu::BindGroup,
}

pub struct WakeGpu {
    pipeline: wgpu::RenderPipeline,
    eye_group: wgpu::BindGroup,
    copy: wgpu::RenderPipeline,
    device: wgpu::Device,
    sampler: wgpu::Sampler,
    format: wgpu::TextureFormat,
    scratch: Option<Scratch>,
    instances: wgpu::Buffer,
    surface: wgpu::Buffer,
    indices: wgpu::Buffer,
    previous_count: usize,
    upload: Vec<u8>,
}

impl WakeGpu {
    pub fn new(device: &wgpu::Device, view: &wgpu::Buffer, format: wgpu::TextureFormat) -> Self {
        let shader = device.create_shader_module(wgpu::include_wgsl!("wake.wgsl"));
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("pressure wake"),
            layout: None,
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs"),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: INSTANCE_BYTES as u64,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &wgpu::vertex_attr_array![0 => Float32x4, 1 => Float32x4, 2 => Float32x2],
                }), Some(wgpu::VertexBufferLayout { array_stride: 12, step_mode: wgpu::VertexStepMode::Vertex, attributes: &wgpu::vertex_attr_array![3 => Float32x3] })],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs"),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::COLOR,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState { cull_mode: None, ..Default::default() },
            multisample: Default::default(),
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: Some(false),
                depth_compare: Some(wgpu::CompareFunction::LessEqual),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multiview_mask: None,
            cache: None,
        });
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("wake eye"),
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: view.as_entire_binding(),
            }],
        });
        let mut vertices = Vec::new();
        let mut triangles = Vec::new();
        for row in 0..=ROWS {
            for side in 0..SIDES {
                let angle = std::f32::consts::TAU * side as f32 / SIDES as f32;
                for value in [angle.cos(), angle.sin(), row as f32 / ROWS as f32] {
                    vertices.extend_from_slice(&value.to_le_bytes());
                }
                if row < ROWS {
                    let a = row * SIDES + side;
                    let b = row * SIDES + (side + 1) % SIDES;
                    for index in [a, b, b + SIDES, a, b + SIDES, a + SIDES] {
                        triangles.extend_from_slice(&index.to_le_bytes());
                    }
                }
            }
        }
        let surface = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("air wake surface"),
            contents: &vertices,
            usage: wgpu::BufferUsages::VERTEX,
        });
        let indices = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("air wake triangles"),
            contents: &triangles,
            usage: wgpu::BufferUsages::INDEX,
        });
        let instances = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("air wake sections"),
            size: (CAPACITY * INSTANCE_BYTES) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let copy_shader = device.create_shader_module(wgpu::include_wgsl!("wake_copy.wgsl"));
        let copy = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("undistorted eye"),
            layout: None,
            vertex: wgpu::VertexState {
                module: &copy_shader,
                entry_point: Some("screen"),
                buffers: &[],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &copy_shader,
                entry_point: Some("copy_eye"),
                targets: &[Some(format.into())],
                compilation_options: Default::default(),
            }),
            primitive: Default::default(),
            multisample: Default::default(),
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: Some(false),
                depth_compare: Some(wgpu::CompareFunction::Always),
                bias: Default::default(),
                stencil: Default::default(),
            }),
            multiview_mask: None,
            cache: None,
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        Self {
            pipeline,
            eye_group: group,
            copy,
            sampler,
            format,
            device: device.clone(),
            scratch: None,
            instances,
            surface,
            indices,
            previous_count: 0,
            upload: Vec::with_capacity(CAPACITY * INSTANCE_BYTES),
        }
    }

    // The eyes submit in order, so one reusable color texture serves both.
    pub fn scene_color(&mut self, width: u32, height: u32) -> Option<wgpu::TextureView> {
        if self.previous_count == 0 {
            return None;
        }
        if self
            .scratch
            .as_ref()
            .is_none_or(|s| s.size != (width, height))
        {
            let texture = self.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("eye color for pressure refraction"),
                size: wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: self.format,
                view_formats: &[],
                usage: wgpu::TextureUsages::TEXTURE_BINDING
                    | wgpu::TextureUsages::RENDER_ATTACHMENT,
            });
            let view = texture.create_view(&Default::default());
            let image = wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(&view),
            };
            let copy_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("undistorted source"),
                layout: &self.copy.get_bind_group_layout(0),
                entries: std::slice::from_ref(&image),
            });
            let warp_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("refracted source"),
                layout: &self.pipeline.get_bind_group_layout(1),
                entries: &[
                    image,
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::Sampler(&self.sampler),
                    },
                ],
            });
            self.scratch = Some(Scratch {
                size: (width, height),
                view,
                copy_group,
                warp_group,
            });
        }
        self.scratch.as_ref().map(|s| s.view.clone())
    }

    pub fn composite(&self, target: &RenderTarget<'_>) -> wgpu::CommandBuffer {
        let scratch = self.scratch.as_ref().expect("active wake has an eye image");
        let mut encoder = self.device.create_command_encoder(&Default::default());
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("pressure refraction"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: target.color,
                    resolve_target: None,
                    depth_slice: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: target.depth,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Load,
                        store: target.depth_store,
                    }),
                    stencil_ops: None,
                }),
                ..Default::default()
            });
            pass.set_pipeline(&self.copy);
            pass.set_bind_group(0, &scratch.copy_group, &[]);
            pass.draw(0..3, 0..1);
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &self.eye_group, &[]);
            pass.set_bind_group(1, &scratch.warp_group, &[]);
            pass.set_vertex_buffer(0, self.instances.slice(..));
            pass.set_vertex_buffer(1, self.surface.slice(..));
            pass.set_index_buffer(self.indices.slice(..), wgpu::IndexFormat::Uint16);
            pass.draw_indexed(
                0..u32::from(SIDES * ROWS * 6),
                0,
                0..self.previous_count as u32,
            );
        }
        encoder.finish()
    }
    pub fn update(&mut self, queue: &wgpu::Queue, wake: &Wake) {
        let count = wake.sections.len();
        if count != 0 {
            self.upload.clear();
            // A player normally views their own departing shot from behind.
            for s in wake.sections.iter().rev() {
                for value in [
                    s.start.x,
                    s.start.y,
                    s.start.z,
                    s.distance,
                    s.direction.x,
                    s.direction.y,
                    s.direction.z,
                    s.length,
                    s.age_at_start / LIFETIME,
                    s.length / (crate::round::BOLT_SPEED * LIFETIME),
                ] {
                    self.upload.extend_from_slice(&value.to_le_bytes());
                }
            }
            queue.write_buffer(&self.instances, 0, &self.upload);
        }
        self.previous_count = count;
    }
}
