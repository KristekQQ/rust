//! Build once from the actual steel of each weapon. The hand slot only selects
//! the current rigid transform. Neither the edge nor the aura is hand-specific.
use super::target::RenderView;
use crate::{
    rim_game::duel::{BladeSkills, BLADE_IMPACT_SECONDS},
    scene::SceneManager,
};
use glam::{Mat4, Vec3};
use wgpu::util::DeviceExt;

const BYTES: usize = 272;
const STEPS: usize = 80;

// Repeating low- and high-frequency flow, generated once. A single filtered
// sample replaces the two warped procedural noise fields of the WebGL study.
fn flow_map(device: &wgpu::Device, queue: &wgpu::Queue) -> wgpu::TextureView {
    let noise = |x: f32, y: f32, period: u32| {
        let lattice = |dx: u32, dy: u32| {
            let at = (x as u32 + dx) % period + period * ((y as u32 + dy) % period);
            let mut n = (at + 73 * period).wrapping_mul(0x9e3779b9);
            n = (n ^ (n >> 15)).wrapping_mul(0x85ebca6b);
            (n >> 24) as f32
        };
        let smooth = |t: f32| t * t * (3. - 2. * t);
        let a = smooth(x.fract());
        let b = smooth(y.fract());
        let row = |j| lattice(0u32, j) * (1. - a) + lattice(1u32, j) * a;
        row(0u32) * (1. - b) + row(1u32) * b
    };
    let mut pixels = Vec::with_capacity(128 * 128 * 2);
    for j in 0..128 {
        for i in 0..128 {
            let x = i as f32 / 16.;
            let y = j as f32 / 16.;
            let m = noise(x, y, 8);
            let f = noise(2. * x + m * 0.008, 2. * y + m * 0.006, 16);
            pixels
                .extend_from_slice(&[m as u8, (0.76 * f + 0.24 * noise(4. * x, 4. * y, 32)) as u8]);
        }
    }
    device
        .create_texture_with_data(
            queue,
            &wgpu::TextureDescriptor {
                label: Some("Blade flow"),
                size: wgpu::Extent3d {
                    width: 128,
                    height: 128,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rg8Unorm,
                usage: wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            },
            wgpu::util::TextureDataOrder::LayerMajor,
            &pixels,
        )
        .create_view(&Default::default())
}
struct Weapon {
    id: u32,
    node: usize,
    /// Local Z, center X/Y, half-width of the cutting edge.
    sections: Vec<[f32; 4]>,
}

impl Weapon {
    fn read(scene: &SceneManager, id: u32) -> Result<Self, String> {
        let asset = &scene.model(id).ok_or("Missing sword")?.asset;
        let (part, steel) = asset
            .primitives
            .iter()
            .enumerate()
            .find(|(_, p)| {
                p.material.and_then(|m| asset.materials[m].name.as_deref()) == Some("Folded steel")
            })
            .ok_or("Sword needs a Folded steel primitive")?;
        let node = asset
            .nodes
            .iter()
            .position(|n| {
                n.mesh
                    .is_some_and(|m| asset.meshes[m].primitives.contains(&part))
            })
            .ok_or("Missing blade node")?;
        let mut points: Vec<_> = asset.vertices[steel.vertices.clone()]
            .iter()
            .map(|v| v.position)
            .collect();
        points.sort_by(|a, b| b[2].total_cmp(&a[2]));
        let mut sections = Vec::new();
        for slice in points.chunk_by(|a, b| (a[2] - b[2]).abs() < 0.00001) {
            let (mut lo, mut hi) = (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY));
            for &v in slice {
                let p = Vec3::from_array(v);
                lo = lo.min(p);
                hi = hi.max(p);
            }
            sections.push([
                lo.z,
                (lo.x + hi.x) * 0.5,
                (lo.y + hi.y) * 0.5,
                (hi.x - lo.x) * 0.5,
            ]);
        }
        if sections.len() < 2 {
            return Err("Missing blade cross sections".into());
        }
        Ok(Self { id, node, sections })
    }
    fn sample(&self, q: f32) -> [f32; 4] {
        let s = &self.sections;
        let z = s[0][0] + (s.last().unwrap()[0] - s[0][0]) * q;
        let i = s.partition_point(|p| p[0] > z).clamp(1, s.len() - 1);
        let (a, b) = (s[i - 1], s[i]);
        let t = ((z - a[0]) / (b[0] - a[0])).clamp(0., 1.);
        std::array::from_fn(|j| a[j] + (b[j] - a[j]) * t)
    }
    fn pose(&self, scene: &SceneManager) -> Option<Mat4> {
        let t = scene.objects().get(&self.id)?.transform;
        Some(t.model() * *scene.model(self.id)?.pose.world_matrices.get(self.node)?)
    }
}
#[derive(Default)]
struct Mesh {
    vertices: Vec<u8>,
    indices: Vec<u8>,
}
impl Mesh {
    fn count(&self) -> u32 {
        (self.indices.len() / 4) as u32
    }
    fn vertex(&mut self, data: [f32; 8]) {
        for f in data {
            self.vertices.extend_from_slice(&f.to_ne_bytes());
        }
    }
    fn quad(&mut self, n: u32, step: u32) {
        for i in [n, n + step, n + 1, n + 1, n + step, n + step + 1] {
            self.indices.extend_from_slice(&i.to_ne_bytes());
        }
    }
    fn sparks(&mut self) {
        for i in 0..36 {
            let base = (self.vertices.len() / 32) as u32;
            let y = 1. - (i as f32 + 0.5) / 18.;
            let r = (1. - y * y).sqrt();
            let (s, c) = (2.399963 * i as f32).sin_cos();
            for u in [0., 1.] {
                for v in [-1., 1.] {
                    self.vertex([r * s, y, r * c, 0., u, v, (i * 17 % 31) as f32 / 31., 0.]);
                }
            }
            self.quad(base, 2);
        }
    }
    // Short, independently phased streaks travel from the guard towards the tip.
    fn wisps(&mut self, weapon: &Weapon, index: usize) {
        for i in 0..24 {
            let [z, x, y, _] = weapon.sample((i * 13 % 23) as f32 * 0.032);
            let base = (self.vertices.len() / 32) as u32;
            for u in [-1., 1.] {
                for v in [-1., 1.] {
                    self.vertex([x, y, z, 5., u, v, i as f32, index as f32]);
                }
            }
            self.quad(base, 2);
        }
    }
    fn sword(&mut self, weapon: &Weapon, index: usize, kind: u32) {
        // Solid fitted steel shell, a thin heat fringe, and a helical trail.
        // Each section is static. Only the helix phase changes on the GPU.
        let base = (self.vertices.len() / 32) as u32;
        let steps = if kind == 1 {
            weapon.sections.len() - 1
        } else if kind == 2 {
            16
        } else {
            STEPS
        };
        let sides = if kind == 1 { 8 } else { 1 };
        for i in 0..=steps {
            let q = i as f32 / steps as f32;
            let [z, x, y, w] = if kind == 1 {
                weapon.sections[i]
            } else {
                weapon.sample(q)
            };
            for j in 0..=sides {
                let v = 2. * (j as f32 / sides as f32) - 1.;
                let (dx, dy) = if kind == 1 {
                    let k = w.min(0.037) / 0.037;
                    [
                        (w * 1.04, 0.),
                        (w * 0.75, 0.011 * k),
                        (0., 0.016 * k),
                        (-w * 0.75, 0.011 * k),
                        (-w * 1.04, 0.),
                        (-w * 0.75, -0.011 * k),
                        (0., -0.016 * k),
                        (w * 0.75, -0.011 * k),
                        (w * 1.04, 0.),
                    ][j]
                } else {
                    (0., 0.)
                };
                let across = if kind == 1 { dx / w.max(0.00001) } else { v };
                self.vertex([x + dx, y + dy, z, kind as f32, q, across, w, index as f32]);
                if i < steps && j < sides {
                    self.quad(base + (i * (sides + 1) + j) as u32, (sides + 1) as u32);
                }
            }
        }
    }
}

struct Eye {
    uniform: wgpu::Buffer,
    bundles: [wgpu::RenderBundle; 7],
}
struct BladeMesh {
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
    impact_end: u32,
    heat_end: u32,
    wisps_end: u32,
    end: u32,
}

impl BladeMesh {
    fn new(device: &wgpu::Device, weapons: &[Weapon; 2]) -> Self {
        let mut mesh = Mesh::default();
        mesh.sparks();
        let impact_end = mesh.count();
        for kind in [2, 1] {
            for (i, w) in weapons.iter().enumerate() {
                mesh.sword(w, i, kind);
            }
        }
        let heat_end = mesh.count();
        for (i, w) in weapons.iter().enumerate() {
            mesh.wisps(w, i);
        }
        let wisps_end = mesh.count();
        for kind in [3, 4] {
            for (i, w) in weapons.iter().enumerate() {
                mesh.sword(w, i, kind);
            }
        }
        let all = mesh.count();
        let buffer = |contents: &[u8], usage| {
            device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("Blade energy mesh"),
                contents,
                usage,
            })
        };
        Self {
            vertices: buffer(&mesh.vertices, wgpu::BufferUsages::VERTEX),
            indices: buffer(&mesh.indices, wgpu::BufferUsages::INDEX),
            impact_end,
            heat_end,
            wisps_end,
            end: all,
        }
    }
}

struct BladePipeline {
    pipeline: wgpu::RenderPipeline,
    flow: wgpu::TextureView,
    sampler: wgpu::Sampler,
    format: wgpu::TextureFormat,
}

impl BladePipeline {
    const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;

    fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        format: wgpu::TextureFormat,
        gl_present: bool,
    ) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("blade_glow.wgsl"),
            source: wgpu::ShaderSource::Wgsl(
                concat!(
                    include_str!("manga_cut.wgsl"),
                    "\n",
                    include_str!("blade_glow.wgsl")
                )
                .into(),
            ),
        });
        // WebGL's sRGB present draw inherits the last pipeline's write mask.
        // Preserve the destination alpha by blending so present can copy it.
        let mut blend = wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING;
        if gl_present {
            blend.alpha = wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::Zero,
                dst_factor: wgpu::BlendFactor::One,
                operation: wgpu::BlendOperation::Add,
            };
        }
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("Depth-tested blade energy"),
            layout: None,
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: 32,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![0=>Float32x4,1=>Float32x4],
                })],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(blend),
                    write_mask: if gl_present {
                        wgpu::ColorWrites::ALL
                    } else {
                        wgpu::ColorWrites::COLOR
                    },
                })],
            }),
            primitive: Default::default(),
            depth_stencil: Some(wgpu::DepthStencilState {
                format: Self::DEPTH,
                depth_write_enabled: Some(false),
                depth_compare: Some(wgpu::CompareFunction::LessEqual),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });
        let flow = flow_map(device, queue);
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("Blade flow wrap"),
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        Self {
            pipeline,
            flow,
            sampler,
            format,
        }
    }

    fn eye(&self, device: &wgpu::Device, mesh: &BladeMesh) -> Eye {
        let uniform = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Blade pose per eye"),
            size: BYTES as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &self.pipeline.get_bind_group_layout(0),
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: uniform.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&self.flow),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&self.sampler),
                },
            ],
        });
        let bundles = std::array::from_fn(|i| {
            let mut enc =
                device.create_render_bundle_encoder(&wgpu::RenderBundleEncoderDescriptor {
                    label: Some("Blade energy"),
                    color_formats: &[Some(self.format)],
                    depth_stencil: Some(wgpu::RenderBundleDepthStencil {
                        format: Self::DEPTH,
                        depth_read_only: true,
                        stencil_read_only: true,
                    }),
                    sample_count: 1,
                    multiview: None,
                });
            enc.set_pipeline(&self.pipeline);
            enc.set_bind_group(0, &bind, &[]);
            enc.set_vertex_buffer(0, mesh.vertices.slice(..));
            enc.set_index_buffer(mesh.indices.slice(..), wgpu::IndexFormat::Uint32);
            // Bit 0 = burst, 1 = hot steel, 2 = charged. An immediate
            // recharge can overlap a burst without turning the steel on.
            let flags = i + 1;
            let start = if flags & 1 != 0 {
                0
            } else if flags & 2 != 0 {
                mesh.impact_end
            } else {
                mesh.heat_end
            };
            let stop = if flags & 4 != 0 {
                mesh.end
            } else if flags & 2 != 0 {
                mesh.wisps_end
            } else {
                mesh.impact_end
            };
            enc.draw_indexed(start..stop, 0, 0..1);
            enc.finish(&wgpu::RenderBundleDescriptor {
                label: Some("Blade energy"),
            })
        });
        Eye { uniform, bundles }
    }
}

pub struct BladeGlow {
    weapons: [Weapon; 2],
    left_eye: Eye,
    right_eye: Option<Eye>,
}

impl BladeGlow {
    pub fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        format: wgpu::TextureFormat,
        scene: &SceneManager,
        ids: [u32; 2],
    ) -> Result<Self, String> {
        Self::stereo(device, queue, format, scene, ids, false)
    }

    fn stereo(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        format: wgpu::TextureFormat,
        scene: &SceneManager,
        ids: [u32; 2],
        gl_present: bool,
    ) -> Result<Self, String> {
        let weapons = [Weapon::read(scene, ids[0])?, Weapon::read(scene, ids[1])?];
        let mesh = BladeMesh::new(device, &weapons);
        let pipeline = BladePipeline::new(device, queue, format, gl_present);
        Ok(Self {
            weapons,
            left_eye: pipeline.eye(device, &mesh),
            right_eye: Some(pipeline.eye(device, &mesh)),
        })
    }

    /// Encode only effects for visible swords. In stereo both eyes share
    /// the head center and timestamp, but not the projection or uniform.
    #[allow(clippy::too_many_arguments)]
    pub fn draw(
        &self,
        queue: &wgpu::Queue,
        view: RenderView,
        slot: u32,
        scene: &SceneManager,
        skills: BladeSkills,
        phase: f32,
        head: Vec3,
        visible: impl Fn(u32) -> bool,
    ) -> Option<&wgpu::RenderBundle> {
        self.draw_graded(
            queue, view, slot, scene, skills, phase, head, visible, [0.; 4], [0.; 4],
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_graded(
        &self,
        queue: &wgpu::Queue,
        view: RenderView,
        slot: u32,
        scene: &SceneManager,
        skills: BladeSkills,
        phase: f32,
        head: Vec3,
        visible: impl Fn(u32) -> bool,
        wipe: [f32; 4],
        stroke: [f32; 4],
    ) -> Option<&wgpu::RenderBundle> {
        if !skills.charged && !skills.empowered && skills.impact.is_none() {
            return None;
        }
        let poses = self
            .weapons
            .each_ref()
            .map(|w| if visible(w.id) { w.pose(scene) } else { None });
        let held = poses.iter().any(Option::is_some);
        let flags = usize::from(skills.impact.is_some())
            + 2 * usize::from(skills.empowered && held)
            + 4 * usize::from(skills.charged && held);
        if flags == 0 {
            return None;
        }
        let eye = if slot == 2 {
            self.right_eye.as_ref()?
        } else {
            &self.left_eye
        };
        let mut data = [0u8; BYTES];
        let mut cursor = 0;
        let mut append = |values: &[f32]| {
            for f in values {
                data[cursor..cursor + 4].copy_from_slice(&f.to_ne_bytes());
                cursor += 4;
            }
        };
        append(&view.view_projection.to_cols_array());
        for pose in poses {
            append(&pose.unwrap_or(Mat4::ZERO).to_cols_array());
        }
        append(&view.camera_position.extend(phase).to_array());
        let (p, age) = skills.impact.unwrap_or_default();
        append(&p.extend(age / BLADE_IMPACT_SECONDS).to_array());
        // Use the head centre for both eyes. As the sword points away from
        // the player, keep the spiral from projecting as disconnected rings.
        let broadside = poses.map(|pose| {
            let Some(m) = pose else {
                return 0.;
            };
            let sight = (head - m.transform_point3(Vec3::NEG_Z * 0.6)).normalize_or_zero();
            let axis = m.z_axis.truncate().normalize_or_zero();
            let x = ((sight.cross(axis).length() - 0.24) * 1.8).clamp(0., 1.);
            x * x * (3. - 2. * x)
        });
        append(&[
            skills.empowered as u8 as f32,
            skills.charged as u8 as f32,
            broadside[0],
            broadside[1],
        ]);
        append(&wipe);
        append(&stroke);
        queue.write_buffer(&eye.uniform, 0, &data);
        Some(&eye.bundles[flags - 1])
    }
}

#[cfg(target_arch = "wasm32")]
#[derive(Clone, Copy, Default)]
pub(crate) struct BladeFrame {
    pub skills: BladeSkills,
    pub phase: f32,
    pub head: Vec3,
    pub held: [bool; 2],
}

#[cfg(target_arch = "wasm32")]
impl super::state::State {
    pub(crate) fn prepare_xr_blade_overlay(
        &self,
        swords: [u32; 2],
        snapshot: std::rc::Rc<std::cell::Cell<BladeFrame>>,
    ) -> Result<std::rc::Rc<super::state::XrOverlay>, String> {
        let energy = BladeGlow::stereo(
            &self.device,
            &self.queue,
            self.desktop_format(),
            &self.scene,
            swords,
            self.backend == "Gl",
        )?;
        Ok(std::rc::Rc::new(move |renderer, view, slot| {
            let frame = snapshot.get();
            energy
                .draw(
                    &renderer.queue,
                    view,
                    slot,
                    &renderer.scene,
                    frame.skills,
                    frame.phase,
                    frame.head,
                    |id| {
                        swords
                            .iter()
                            .position(|&sword| sword == id)
                            .is_some_and(|i| frame.held[i])
                    },
                )
                .cloned()
        }))
    }

    pub(crate) fn prepare_blade_overlay(
        &self,
        blades: [u32; 2],
        partners: &[[u32; 2]],
        snapshot: std::rc::Rc<std::cell::Cell<crate::attack::duel::SpectatorFrame>>,
    ) -> Result<std::rc::Rc<super::state::DesktopOverlay>, String> {
        use std::rc::Rc;
        let device = &self.device;
        let scene = &self.scene;
        let weapons = [
            Weapon::read(scene, blades[0])?,
            Weapon::read(scene, blades[1])?,
        ];
        let mesh = BladeMesh::new(device, &weapons);
        let pipeline = BladePipeline::new(
            device,
            &self.queue,
            self.desktop_format(),
            self.backend == "Gl",
        );
        let energy = BladeGlow {
            weapons,
            left_eye: pipeline.eye(device, &mesh),
            right_eye: None,
        };
        const {
            assert!(super::renderer::VIEW_OVERLAY_SLOTS >= crate::attack::duel::MAX_HUNTERS);
        }
        if partners.len() >= crate::attack::duel::MAX_HUNTERS {
            return Err("Too many sword pairs".into());
        }
        let mut partner_energy = Vec::with_capacity(partners.len());
        for &ids in partners {
            let weapons = [Weapon::read(scene, ids[0])?, Weapon::read(scene, ids[1])?];
            let same_assets = blades.iter().zip(ids).all(|(&player, partner)| {
                std::sync::Arc::ptr_eq(
                    &scene.model(player).expect("validated weapon").asset,
                    &scene.model(partner).expect("validated weapon").asset,
                )
            });
            let partner_mesh = (!same_assets).then(|| BladeMesh::new(device, &weapons));
            partner_energy.push(BladeGlow {
                weapons,
                left_eye: pipeline.eye(device, partner_mesh.as_ref().unwrap_or(&mesh)),
                right_eye: None,
            });
        }
        use crate::attack::duel::{Approach, PageCut, Stroke};
        let print = std::cell::Cell::new(None);
        let approach = std::cell::Cell::new(None);
        let overlay: Rc<super::state::DesktopOverlay> = Rc::new(move |renderer, view, extent| {
            let frame = snapshot.get();
            let vp = view.view_projection;
            let aspect = extent[0] as f32 / extent[1] as f32;
            let prior = approach.replace(match frame.stroke {
                Stroke::Trail(blade) => Some(Approach {
                    blade,
                    vp,
                    clock: frame.clock,
                    aspect,
                }),
                _ => None,
            });
            let pinned = match frame.stroke {
                Stroke::Cut(hit) if frame.wipe < 2. => {
                    PageCut::project(print.get(), prior, hit, frame.clock, vp, aspect)
                }
                _ => None,
            };
            print.set(pinned);
            let mut grade = super::postprocess::FocusGrade::default();
            let mut wipe = 0.;
            if frame.wipe < 2. && (frame.ink != 0. || frame.wipe > 0.) {
                let project = |p: Vec3| {
                    let c = vp * p.extend(1.);
                    (c.w > 0.001)
                        .then(|| glam::Vec2::new(0.5 + 0.5 * c.x / c.w, 0.5 - 0.5 * c.y / c.w))
                };
                let pin = pinned.map(|p| glam::Vec2::new(p.stroke[0], p.stroke[1]));
                if let Some(center) = pin.or_else(|| project(frame.seal)) {
                    wipe = frame.wipe;
                    grade.params = [
                        if wipe > 0. { 2. + wipe } else { frame.ink },
                        frame.impact,
                        center.x,
                        center.y,
                    ];
                    match frame.stroke {
                        Stroke::Cut(_) => {
                            if let Some(page) = pinned {
                                grade.stroke = page.stroke;
                                // A confirmed stroke carries its own origin in xy.
                                // Reuse the redundant focus coordinates for timing.
                                grade.params[2] = frame.cut_phase;
                                grade.params[3] = 0.;
                            }
                        }
                        Stroke::Trail(trace) => {
                            let [tip, mid, tail] = trace.tips;
                            if let (Some(a), Some(b), Some(c)) =
                                (project(tip), project(mid), project(tail))
                            {
                                grade.params[1] = -1.;
                                grade.params[2] = a.x;
                                grade.params[3] = a.y;
                                grade.stroke = [b.x, b.y, c.x, c.y];
                            }
                        }
                        Stroke::None => {}
                    }
                }
            }
            let draw = |glow: &BladeGlow, skills| {
                glow.draw_graded(
                    &renderer.queue,
                    view,
                    0,
                    &renderer.scene,
                    skills,
                    frame.clock,
                    view.camera_position,
                    |_| true,
                    [1. / extent[0] as f32, 1. / extent[1] as f32, wipe, 0.],
                    grade.stroke,
                )
                .cloned()
            };
            let mut overlays = [const { None }; super::renderer::VIEW_OVERLAY_SLOTS];
            overlays[0] = draw(&energy, frame.skills);
            for (slot, (glow, skills)) in overlays[1..]
                .iter_mut()
                .zip(partner_energy.iter().zip(frame.partner_skills))
            {
                *slot = draw(glow, skills);
            }
            (overlays, grade)
        });
        Ok(overlay)
    }
}
