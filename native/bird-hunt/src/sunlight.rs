use crate::round::{HUB, SUN};
use glam::Vec3;
use webgpu_wasm::render::target::RenderView;
use wgpu::util::DeviceExt;

const SHADOWS: &[u8] = include_bytes!("sun-static.bin");
const SAILS: &[u8] = include_bytes!("sun-sail.bin");
const VIEW_BYTES: usize = 208;
// Bake header: the rectangle followed by five XY slopes for the solar disc.
const HEADER_BYTES: usize = 16 + 5 * 8;
const SHADOW_WIDTH: u32 = 384;
const SHADOW_HEIGHT: u32 = 320;
const DUST_PLANES: u32 = 48;
const INSTANCE_BYTES: usize = 24;
// The four representatives in each outer band are the exact midpoints of
// the merged ranges. Keep all 24 planes downstream of the sail plane.
const FAR_PLANES: [(u32, f32); 4] = [(1, 3.), (4, 3.), (7, 3.), (10, 3.)];
const NEAR_PLANES: [(u32, f32); 4] = [(36, 1.), (38, 3.), (41, 3.), (45, 5.)];
const HAZE_WIDTH: usize = 256;
const HAZE_HEIGHT: usize = 192;
const HAZE_MIP_LEVELS: u32 = 4;
// At level 3 each mip texel covers 8 base texels, with bilinear support
// extending another 4 base texels beyond its footprint.
const HAZE_FILTER_HALO: usize = 12;
const BLADE_BOUNDS_BYTES: usize = 64;
const DEPTH_END: usize = HEADER_BYTES + (SHADOW_WIDTH * SHADOW_HEIGHT * 5 * 4) as usize;

fn haze_mip_chain(planes: &[u8]) -> Vec<u8> {
    let mut mips = Vec::with_capacity(planes.len() * 4 / 3);
    for plane in planes.chunks_exact(HAZE_WIDTH * HAZE_HEIGHT) {
        let mut width = HAZE_WIDTH;
        let mut height = HAZE_HEIGHT;
        let mut read = mips.len();
        mips.extend_from_slice(plane);
        for _ in 1..HAZE_MIP_LEVELS {
            let write = mips.len();
            for y in (0..height).step_by(2) {
                for x in (0..width).step_by(2) {
                    let a = read + y * width + x;
                    let b = a + width;
                    let sum = u16::from(mips[a])
                        + u16::from(mips[a + 1])
                        + u16::from(mips[b])
                        + u16::from(mips[b + 1]);
                    mips.push(((sum + 2) / 4) as u8);
                }
            }
            read = write;
            width /= 2;
            height /= 2;
        }
    }
    mips
}

pub struct Sunlight {
    pub(super) uniform: wgpu::Buffer,
    bundle: wgpu::RenderBundle,
}
impl Sunlight {
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue, format: wgpu::TextureFormat) -> Self {
        let shader = device.create_shader_module(wgpu::include_wgsl!("sunlight.wgsl"));
        let depth = wgpu::TextureFormat::Depth32Float;
        let colors = [Some(format)];
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("mill sunlight"),
            layout: None,
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs"),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: INSTANCE_BYTES as u64,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &wgpu::vertex_attr_array![0 => Float32x4, 1 => Uint32, 2 => Float32],
                })],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs"),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState {
                        color: wgpu::BlendComponent {
                            src_factor: wgpu::BlendFactor::One,
                            dst_factor: wgpu::BlendFactor::One,
                            operation: wgpu::BlendOperation::Add,
                        },
                        alpha: wgpu::BlendComponent::REPLACE,
                    }),
                    write_mask: wgpu::ColorWrites::COLOR,
                })],
                compilation_options: Default::default(),
            }),
            primitive: Default::default(),
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
            depth_stencil: Some(wgpu::DepthStencilState {
                format: depth,
                depth_write_enabled: Some(false),
                depth_compare: Some(wgpu::CompareFunction::LessEqual),
                stencil: Default::default(),
                bias: Default::default(),
            }),
        });
        let map = |label, width, height, layers, mip_level_count, format, bytes: &[u8]| {
            device
                .create_texture_with_data(
                    queue,
                    &wgpu::TextureDescriptor {
                        label: Some(label),
                        size: wgpu::Extent3d {
                            width,
                            height,
                            depth_or_array_layers: layers,
                        },
                        mip_level_count,
                        sample_count: 1,
                        dimension: wgpu::TextureDimension::D2,
                        format,
                        usage: wgpu::TextureUsages::TEXTURE_BINDING,
                        view_formats: &[],
                    },
                    wgpu::util::TextureDataOrder::LayerMajor,
                    bytes,
                )
                .create_view(&Default::default())
        };
        let shadows = map(
            "cloud and scenery shadow depths",
            SHADOW_WIDTH,
            SHADOW_HEIGHT,
            5,
            1,
            wgpu::TextureFormat::Rg16Uint,
            &SHADOWS[HEADER_BYTES..DEPTH_END],
        );
        let sails = map(
            "rotating sail coverage",
            512,
            512,
            1,
            10,
            wgpu::TextureFormat::Rg8Unorm,
            &SAILS[BLADE_BOUNDS_BYTES..],
        );
        let haze_planes = &SHADOWS[DEPTH_END..];
        assert_eq!(
            haze_planes.len(),
            HAZE_WIDTH * HAZE_HEIGHT * DUST_PLANES as usize,
            "bake_sun_shadows.py must produce the matching world-space dust planes",
        );
        let dust_light = map(
            "visible sunlight times dust density",
            HAZE_WIDTH as u32,
            HAZE_HEIGHT as u32,
            DUST_PLANES,
            HAZE_MIP_LEVELS,
            wgpu::TextureFormat::R8Unorm,
            &haze_mip_chain(haze_planes),
        );
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mag_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let uniform = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("mill sunlight view"),
            size: VIEW_BYTES as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("mill sunlight"),
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: uniform.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&shadows),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(&sails),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::Sampler(&sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: wgpu::BindingResource::TextureView(&dust_light),
                },
            ],
        });
        let mut encoder =
            device.create_render_bundle_encoder(&wgpu::RenderBundleEncoderDescriptor {
                label: Some("mill sunlight slices"),
                color_formats: &colors,
                depth_stencil: Some(wgpu::RenderBundleDepthStencil {
                    format: depth,
                    depth_read_only: false,
                    stencil_read_only: true,
                }),
                sample_count: 1,
                multiview: None,
            });
        encoder.set_pipeline(&pipeline);
        encoder.set_bind_group(0, &group, &[]);
        // Group consecutive rows with identical spans, including the mip halo.
        let mut instances = Vec::new();
        let mut append = |layer: u32, weight: f32, bounds: [f32; 4]| {
            for value in bounds {
                instances.extend_from_slice(&value.to_le_bytes());
            }
            instances.extend_from_slice(&layer.to_le_bytes());
            instances.extend_from_slice(&weight.to_le_bytes());
        };
        let (width, height) = (HAZE_WIDTH, HAZE_HEIGHT);
        let selected = FAR_PLANES
            .into_iter()
            .chain((12..36).map(|layer| (layer, 1.)))
            .chain(NEAR_PLANES);
        for (layer, weight) in selected {
            let start = layer as usize * width * height;
            let plane = &haze_planes[start..start + width * height];
            let mut bands = [false; HAZE_WIDTH];
            let mut first_y = 0;
            for y in (0..=height).step_by(8) {
                let mut columns = [false; HAZE_WIDTH];
                // An empty sentinel flushes the last group at the texture boundary.
                if y < height {
                    let end = (y + 8).min(height);
                    for row in
                        y.saturating_sub(HAZE_FILTER_HALO)..(end + HAZE_FILTER_HALO).min(height)
                    {
                        for (x, value) in plane[row * width..(row + 1) * width].iter().enumerate() {
                            if *value != 0 {
                                columns[x.saturating_sub(HAZE_FILTER_HALO)
                                    ..(x + HAZE_FILTER_HALO + 1).min(width)]
                                    .fill(true);
                            }
                        }
                    }
                }
                if columns == bands {
                    continue;
                }
                let mut x = 0;
                while let Some(next) = bands[x..].iter().position(|&lit| lit) {
                    let left = x + next;
                    let right = bands[left..]
                        .iter()
                        .position(|&lit| !lit)
                        .map_or(width, |gap| left + gap);
                    append(
                        layer,
                        weight,
                        [
                            left as f32 / width as f32,
                            first_y as f32 / height as f32,
                            right as f32 / width as f32,
                            y as f32 / height as f32,
                        ],
                    );
                    x = right;
                }
                bands = columns;
                first_y = y;
            }
        }
        append(DUST_PLANES, 1., [0.; 4]);
        let instance_count = (instances.len() / INSTANCE_BYTES) as u32;
        let proxies = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("sunlit air bounds"),
            contents: &instances,
            usage: wgpu::BufferUsages::VERTEX,
        });
        encoder.set_vertex_buffer(0, proxies.slice(..));
        encoder.draw(0..6, 0..instance_count);
        Self {
            uniform,
            bundle: encoder.finish(&Default::default()),
        }
    }

    pub fn prepare(
        &self,
        queue: &wgpu::Queue,
        view: RenderView,
        angle: f32,
    ) -> &wgpu::RenderBundle {
        let sun = (SUN - Vec3::new(0., 1.58, 0.)).normalize();
        let mut data = [0f32; 28];
        data[..16].copy_from_slice(&view.view_projection.to_cols_array());
        data[16..19].copy_from_slice(&view.camera_position.to_array());
        data[19] = HUB.z;
        data[20..23].copy_from_slice(&sun.to_array());
        data[24..].copy_from_slice(&[angle.cos(), angle.sin(), HUB.x, HUB.y]);
        // The quadrature ring sits at sqrt(5/8) of the physical solar radius.
        // Match a box filter to the second moment of the projected solar disc.
        let slopes = &SHADOWS[16..HEADER_BYTES];
        let slope = |i: usize| {
            let bytes = &slopes[8 * i..8 * i + 8];
            glam::Vec2::new(
                f32::from_le_bytes(bytes[..4].try_into().unwrap()),
                f32::from_le_bytes(bytes[4..].try_into().unwrap()),
            )
        };
        let center = slope(0);
        let ring_radius = (1..5)
            .map(|index| (slope(index) - center).length())
            .fold(0., f32::max);
        data[23] = ring_radius * (24_f32 / 5.).sqrt();
        let mut bytes = [0u8; VIEW_BYTES];
        for (dst, value) in bytes.chunks_exact_mut(4).zip(data) {
            dst.copy_from_slice(&value.to_le_bytes());
        }
        bytes[112..128].copy_from_slice(&SHADOWS[..16]);
        for (index, slope) in slopes.chunks_exact(8).enumerate() {
            let offset = 128 + 16 * index;
            bytes[offset..offset + 8].copy_from_slice(slope);
        }
        queue.write_buffer(&self.uniform, 0, &bytes);
        &self.bundle
    }
}
