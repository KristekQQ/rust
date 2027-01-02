//! Texture-free halos drawn over actual bright mesh edges.
use super::{data::Vertex, target::RenderView};
use crate::{gltf_loader::ImportedMesh, visibility::InstanceData};
use glam::Vec3;
use std::collections::{BTreeMap, HashMap};
use wgpu::util::DeviceExt;

pub struct GlowMesh {
    pub buffer: wgpu::Buffer,
    pub vertices: u32,
    pub index_buffer: wgpu::Buffer,
    pub indices: u32,
}
struct GlowEdge {
    color_sum: Vec3,
    count: usize,
    first_normal: Vec3,
    crease: bool,
}
/// CPU-only edge extraction; native simulation prepares this before publication.
pub(crate) struct PreparedGlowMesh {
    pub(crate) vertices: Vec<Vertex>,
    pub(crate) indices: Vec<u32>,
}
impl PreparedGlowMesh {
    pub(crate) fn new(mesh: &ImportedMesh) -> Option<Self> {
        let mut prepared = Self {
            vertices: Vec::new(),
            indices: Vec::new(),
        };
        let mut edges = BTreeMap::<[[u32; 3]; 2], GlowEdge>::new();
        for triangle in mesh.indices.as_chunks::<3>().0 {
            let Some(a) = mesh.vertices.get(triangle[0] as usize) else {
                continue;
            };
            let Some(b) = mesh.vertices.get(triangle[1] as usize) else {
                continue;
            };
            let Some(c) = mesh.vertices.get(triangle[2] as usize) else {
                continue;
            };
            let color = (Vec3::from(a.color) + Vec3::from(b.color) + Vec3::from(c.color)) / 3.0;
            let points = [
                Vec3::from(a.position),
                Vec3::from(b.position),
                Vec3::from(c.position),
            ];
            let face_normal = (points[1] - points[0]).cross(points[2] - points[0]);
            let normal_length_squared = face_normal.length_squared();
            if !color.is_finite()
                || color.max_element() < 0.25
                || points.iter().any(|p| !p.is_finite())
                || !normal_length_squared.is_finite()
                || normal_length_squared <= 1e-20
            {
                continue;
            }
            let face_normal = face_normal / normal_length_squared.sqrt();
            // Weld split mesh vertices by exact position, including signed zero.
            let bits = |p: Vec3| {
                p.to_array()
                    .map(|value| if value == 0.0 { 0 } else { value.to_bits() })
            };
            for (a, b) in [(0, 1), (1, 2), (2, 0)] {
                let length_squared = points[a].distance_squared(points[b]);
                if !length_squared.is_finite() || length_squared <= 1e-20 {
                    continue;
                }
                let mut ends = [bits(points[a]), bits(points[b])];
                ends.sort_unstable();
                edges
                    .entry(ends)
                    .and_modify(|edge| {
                        edge.color_sum += color;
                        edge.count += 1;
                        // Winding supplies consistently outward face normals.
                        edge.crease |= edge.first_normal.dot(face_normal) < 0.95;
                    })
                    .or_insert(GlowEdge {
                        color_sum: color,
                        count: 1,
                        first_normal: face_normal,
                        crease: false,
                    });
            }
        }
        // Ordered keys make generated capsules stable across builds and runs.
        for (ends, edge) in edges {
            // Bright/dark boundaries and creases glow; coplanar diagonals do not.
            if edge.count != 1 && !edge.crease {
                continue;
            }
            prepared.push_segment(
                ends[0].map(f32::from_bits),
                ends[1].map(f32::from_bits),
                (edge.color_sum / edge.count as f32).to_array(),
            )?;
        }
        (!prepared.vertices.is_empty()).then_some(prepared)
    }

    pub(crate) fn from_segments(segments: &[[[f32; 3]; 3]]) -> Option<Self> {
        let mut prepared = Self {
            vertices: Vec::new(),
            indices: Vec::new(),
        };
        for &[start, end, rgb] in segments {
            let length_squared = Vec3::from(start).distance_squared(Vec3::from(end));
            if !length_squared.is_finite()
                || length_squared <= 1e-20
                || rgb.iter().any(|&value| !value.is_finite() || value < 0.0)
            {
                return None;
            }
            prepared.push_segment(start, end, rgb)?;
        }
        Some(prepared)
    }

    fn push_segment(&mut self, start: [f32; 3], end: [f32; 3], rgb: [f32; 3]) -> Option<()> {
        u32::try_from(self.vertices.len().checked_add(4)?).ok()?;
        u32::try_from(self.indices.len().checked_add(6)?).ok()?;
        let base = self.vertices.len() as u32;
        let vertex = Vertex {
            position: start,
            color: rgb,
            normal: end,
        };
        self.vertices.extend_from_slice(&[vertex; 4]);
        self.indices
            .extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
        Some(())
    }
}
impl GlowMesh {
    pub fn new(device: &wgpu::Device, mesh: &ImportedMesh) -> Option<Self> {
        Self::from_prepared(device, &PreparedGlowMesh::new(mesh)?)
    }
    pub(crate) fn from_prepared(
        device: &wgpu::Device,
        prepared: &PreparedGlowMesh,
    ) -> Option<Self> {
        let vertices = &prepared.vertices;
        let indices = &prepared.indices;
        if vertices.len() as u64 * std::mem::size_of::<Vertex>() as u64
            > device.limits().max_buffer_size
            || indices.len() as u64 * 4 > device.limits().max_buffer_size
        {
            return None;
        }
        let count = u32::try_from(vertices.len()).ok()?;
        Some(Self {
            buffer: device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("neon glow edge capsules"),
                contents: bytemuck::cast_slice(vertices),
                usage: wgpu::BufferUsages::VERTEX,
            }),
            vertices: count,
            indices: u32::try_from(indices.len()).ok()?,
            index_buffer: device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("neon glow capsule indices"),
                contents: bytemuck::cast_slice(indices),
                usage: wgpu::BufferUsages::INDEX,
            }),
        })
    }
}
impl Drop for GlowMesh {
    fn drop(&mut self) {
        self.buffer.destroy();
        self.index_buffer.destroy();
    }
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Uniforms {
    view_projection: [[f32; 4]; 4],
    // Pixel viewport dimensions, strength, projected radius at unit clip w.
    params: [f32; 4],
    // Base halo world radius and canonical glyph radius, shared with CPU geometry.
    font_profile: [f32; 4],
}
type PipelineKey = (wgpu::TextureFormat, wgpu::TextureFormat);

pub struct NeonGlow {
    strength: f32,
    radius: f32,
    uniform: wgpu::Buffer,
    layout: wgpu::BindGroupLayout,
    bind_group: wgpu::BindGroup,
    pipelines: HashMap<PipelineKey, wgpu::RenderPipeline>,
    active: Option<PipelineKey>,
}
impl NeonGlow {
    pub fn new(device: &wgpu::Device) -> Self {
        let uniform = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("neon glow view uniform"),
            size: std::mem::size_of::<Uniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("neon glow view layout"),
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
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("neon glow view"),
            layout: &layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: uniform.as_entire_binding(),
            }],
        });
        Self {
            strength: 0.0,
            radius: 0.015,
            uniform,
            layout,
            bind_group,
            pipelines: HashMap::new(),
            active: None,
        }
    }

    pub fn configure(&mut self, strength: f32, radius: f32) -> bool {
        if !strength.is_finite()
            || !radius.is_finite()
            || !(0.0..=2.0).contains(&strength)
            || !(0.001..=0.05).contains(&radius)
        {
            return false;
        }
        self.strength = strength;
        self.radius = radius;
        true
    }
    pub fn enabled(&self) -> bool {
        self.strength > 0.0
    }

    /// Populate only the pipeline cache; leave uniforms and the active eye alone.
    pub(super) fn prewarm(
        &mut self,
        device: &wgpu::Device,
        color_format: wgpu::TextureFormat,
        depth_format: wgpu::TextureFormat,
    ) {
        let key = (color_format, depth_format);
        self.pipelines.entry(key).or_insert_with(|| {
            let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("neon_glow.wgsl"),
                source: wgpu::ShaderSource::Wgsl(
                    concat!(
                        include_str!("dissolve.wgsl"),
                        "\n",
                        include_str!("neon_glow.wgsl")
                    )
                    .into(),
                ),
            });
            let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("neon glow pipeline layout"),
                bind_group_layouts: &[Some(&self.layout)],
                immediate_size: 0,
            });
            let targets = vec![Some(wgpu::ColorTargetState {
                format: color_format,
                blend: Some(wgpu::BlendState {
                    color: wgpu::BlendComponent {
                        src_factor: wgpu::BlendFactor::One,
                        dst_factor: wgpu::BlendFactor::One,
                        operation: wgpu::BlendOperation::Max,
                    },
                    alpha: wgpu::BlendComponent {
                        src_factor: wgpu::BlendFactor::Zero,
                        dst_factor: wgpu::BlendFactor::One,
                        operation: wgpu::BlendOperation::Add,
                    },
                }),
                // Preserve alpha via the blend equation, while leaving the WebGL
                // color mask complete for browser surface presentation/readback.
                write_mask: wgpu::ColorWrites::ALL,
            })];
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("neon glow max-blended capsules"),
                layout: Some(&layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("vs_main"),
                    compilation_options: Default::default(),
                    buffers: &[Some(Vertex::layout()), Some(InstanceData::layout())],
                },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some("fs_main"),
                    compilation_options: Default::default(),
                    targets: &targets,
                }),
                primitive: wgpu::PrimitiveState {
                    cull_mode: None,
                    ..Default::default()
                },
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: depth_format,
                    depth_write_enabled: Some(false),
                    depth_compare: Some(wgpu::CompareFunction::LessEqual),
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: Default::default(),
                multiview_mask: None,
                cache: None,
            })
        });
    }

    pub fn prepare(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        view: RenderView,
        target: &super::target::RenderTarget<'_>,
    ) {
        self.prepare_scaled(device, queue, view, target, 1.0);
    }

    pub(super) fn prepare_scaled(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        view: RenderView,
        target: &super::target::RenderTarget<'_>,
        scale: f32,
    ) {
        let color_format = target.color_format;
        let depth_format = target.depth_format;
        debug_assert!(target.auxiliary.is_none());
        let width = target.viewport.width;
        let height = target.viewport.height;
        if !self.enabled() || width == 0 || height == 0 {
            self.active = None;
            return;
        }
        let key = (color_format, depth_format);
        self.prewarm(device, color_format, depth_format);
        let vp = view.view_projection;
        let projection_x =
            Vec3::new(vp.x_axis.x, vp.y_axis.x, vp.z_axis.x).length() * width as f32 * 0.5;
        let projection_y =
            Vec3::new(vp.x_axis.y, vp.y_axis.y, vp.z_axis.y).length() * height as f32 * 0.5;
        queue.write_buffer(
            &self.uniform,
            0,
            bytemuck::bytes_of(&Uniforms {
                view_projection: view.view_projection.to_cols_array_2d(),
                params: [
                    width as f32,
                    height as f32,
                    self.strength,
                    self.radius * projection_x.max(projection_y),
                ],
                font_profile: [self.radius, crate::info_panel::TUBE_RADIUS, scale, 0.],
            }),
        );
        self.active = Some(key);
    }

    /// Bind once for the contiguous glow mesh batch.
    pub fn bind<'a>(&'a self, pass: &mut wgpu::RenderPass<'a>) -> bool {
        if !self.enabled() {
            return false;
        }
        let Some(key) = self.active else { return false };
        pass.set_pipeline(&self.pipelines[&key]);
        pass.set_bind_group(0, &self.bind_group, &[]);
        true
    }

    pub fn draw<'a>(
        &'a self,
        pass: &mut wgpu::RenderPass<'a>,
        mesh: &'a GlowMesh,
        instance_buffer: wgpu::BufferSlice<'a>,
        instance_count: u32,
    ) {
        pass.set_vertex_buffer(0, mesh.buffer.slice(..));
        pass.set_vertex_buffer(1, instance_buffer);
        pass.set_index_buffer(mesh.index_buffer.slice(..), wgpu::IndexFormat::Uint32);
        pass.draw_indexed(0..mesh.indices, 0, 0..instance_count);
    }
}
impl Drop for NeonGlow {
    fn drop(&mut self) {
        self.uniform.destroy();
    }
}
