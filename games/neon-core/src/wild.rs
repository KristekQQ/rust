//! One physical fruit per target, shared WILD artwork and pooled beads. The cut produces ordinary
//! fruit fragments in the blade plane. Only the original can earn a reward.
use crate::game::HIDDEN;
use glam::Vec3;
use webgpu_wasm::scene::{CutReport, RenderOptions, SceneManager};

// Match the baked ring's six bead styles and four bright star accents.
// The surface remains fully 3D. A few front-facing strokes replace dozens
// of overlapping creases per bead in the max-blended soft halo only.
fn ring_halo() -> Vec<[[f32; 3]; 3]> {
    let mut edges = Vec::with_capacity(80);
    for i in 0..24 {
        let angle = i as f32 * std::f32::consts::TAU / 24.;
        let (s, c) = angle.sin_cos();
        let radial = Vec3::new(c, s, 0.);
        let center = radial * 1.17 + Vec3::Z * (0.07 * (3. * angle).sin());
        let k = i % 6;
        let r = 1.22 * RADII[k];
        let tint = [
            [1., 1., 0.65],
            [0.65, 1., 0.31],
            [0.26, 1., 0.12],
            [0.19, 0.97, 0.05],
            [0.16, 0.85, 0.025],
            [0.18, 0.92, 0.035],
        ][k];
        let mut line =
            |p: Vec3, v: Vec3, color| edges.push([(p - v).to_array(), (p + v).to_array(), color]);
        for axis in [Vec3::X, Vec3::Y, Vec3::Z] {
            line(center + Vec3::Z * (0.4 * r), axis * (0.86 * r), tint);
        }
        if k == 0 {
            let front = center + Vec3::Z * (r + 0.006);
            line(front, radial * 0.235, [0.82, 1., 0.66]);
            line(front, Vec3::Z.cross(radial) * 0.144, [0.82, 1., 0.66]);
        }
    }
    edges
}

const COUNT: usize = 24;
const RADII: [f32; 6] = [0.104, 0.088, 0.079, 0.07, 0.07, 0.075];
const G: f32 = 9.81;

#[derive(Default)]
struct Bead {
    id: u32,
    start: Vec3,
    velocity: Vec3,
    radius: f32,
    land: f32,
    rebound: f32,
    end: f32,
    age: f32,
}

struct Scatter {
    beads: Vec<Bead>,
    cursor: [usize; 6],
    age: f32,
    active: bool,
}

impl Scatter {
    // The baked ring repeats six colours. Each bead has 18 vertices / 32
    // faces, with 24 extra star faces following the first bead of each group.
    fn new(scene: &mut SceneManager, ring: &webgpu_wasm::cutting::CutMesh) -> Result<Self, String> {
        if ring.positions.len() < 18 || ring.triangles.len() != 4 * (6 * 32 + 24) {
            return Err("Unexpected WILD ring topology".into());
        }
        let vertices: Vec<_> = ring.positions[..18]
            .iter()
            .flat_map(|p| ((*p - Vec3::X * 1.17) / (1.22 * RADII[0])).to_array())
            .collect();
        let indices: Vec<_> = ring.triangles[..32]
            .iter()
            .flat_map(|f| f.indices)
            .collect();
        let mut beads = Vec::with_capacity(COUNT * 4);
        for k in 0..6 {
            let from = if k == 0 { 0 } else { 32 * k + 24 };
            let colors: Vec<_> = ring.triangles[from..from + 32]
                .iter()
                .flat_map(|f| f.color.to_array())
                .collect();
            // The six emissive palettes require distinct shared mesh handles.
            let mesh = scene.register_mesh_variants(&vertices, &indices, &colors, false)?;
            for _ in 0..16 {
                let id = scene.add_mesh_variant(mesh, 0)?;
                scene.set_render_options(
                    id,
                    RenderOptions {
                        casts_shadow: false,
                        receives_shadow: false,
                        ..Default::default()
                    },
                );
                scene.set_object_position(id, HIDDEN);
                beads.push(Bead {
                    id,
                    ..Default::default()
                });
            }
        }
        Ok(Self {
            beads,
            cursor: [0; 6],
            age: 0.,
            active: false,
        })
    }

    fn clear(&mut self, scene: &mut SceneManager) {
        if self.active {
            for b in &mut self.beads {
                if b.end > 0. {
                    scene.set_object_position(b.id, HIDDEN);
                    b.end = 0.;
                }
            }
            self.active = false;
        }
    }

    fn launch(
        &mut self,
        scene: &mut SceneManager,
        ring: u32,
        drift: Vec3,
        normal: Vec3,
        mut seed: u32,
        stride: usize,
    ) {
        let tr = &scene.objects()[&ring].transform;
        let model = tr.model();
        let scale = tr.scale.x;
        let front = model.z_axis.truncate().normalize();
        let phase = seed as usize % stride;
        let mut random = || {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            (seed >> 8) as f32 / 16777216.
        };
        // Divide a bounded particle budget between simultaneous cuts. Stagger
        // the colours so even a ten-target sweep casts debris from every ring.
        for i in (phase..COUNT).step_by(stride) {
            let palette = i % 6;
            let cursor = &mut self.cursor[palette];
            let b = &mut self.beads[palette * 16 + *cursor];
            *cursor = (*cursor + 1) % 16;
            b.age = 0.;
            let angle = i as f32 * std::f32::consts::TAU / COUNT as f32;
            let (s, c) = angle.sin_cos();
            let local = Vec3::new(c, s, 0.);
            let radial = model.transform_vector3(local).normalize();
            b.radius = scale * 1.22 * RADII[palette];
            b.start = model.transform_point3(local * 1.17 + Vec3::Z * (0.07 * (3. * angle).sin()));
            b.start.y = b.start.y.max(b.radius);
            let push = normal * radial.dot(normal).signum() * (0.22 + 0.35 * random());
            b.velocity = drift
                + Vec3::Y * 0.85
                + radial * (0.65 + 0.68 * random())
                + front.cross(radial) * 0.24
                + push
                + front * (0.04 + (random() - 0.5) * 1.12);
            let impact = (b.velocity.y.powi(2) + 2. * G * (b.start.y - b.radius)).sqrt();
            b.land = (b.velocity.y + impact) / G;
            b.rebound = impact * (0.23 + 0.14 * random());
            b.end = b.land + 2.56 * b.rebound / G;
        }
        self.active = true;
        self.age = 0.;
    }

    fn update(&mut self, scene: &mut SceneManager, dt: f32) {
        if !self.active {
            return;
        }
        self.age += dt;

        self.active = false;
        for b in &mut self.beads {
            if b.end == 0. {
                continue;
            }
            b.age += dt;
            let t = b.age;
            let fade = ((t - b.end) / 0.31).clamp(0., 1.);
            if fade >= 1. {
                scene.set_object_position(b.id, HIDDEN);
                b.end = 0.;
                continue;
            }
            self.active = true;
            let radius = b.radius * (1. - fade * fade);
            let after = (t - b.land).max(0.);
            let travel = t.min(b.land) + 0.18 * (1. - (-3.2 * after).exp());
            let mut p = b.start + b.velocity * travel;
            if t < b.land {
                p.y -= 0.5 * G * t * t;
            } else {
                let (u, v) = if after > 2. * b.rebound / G {
                    (after - 2. * b.rebound / G, 0.28 * b.rebound)
                } else {
                    (after, b.rebound)
                };
                p.y = radius + (u * (v - 0.5 * G * u)).max(0.);
            }
            let pulse = (1. - t / 0.18).max(0.) + (1. - (t - b.land).abs() / 0.065).max(0.);
            scene.set_object_transform(b.id, p, Vec3::ZERO, Vec3::splat(radius));
            scene.set_emission(b.id, 1.6 * (1. + pulse) * (1. - fade));
        }
    }
}

// The wave scheduler caps live fruit at ten. Reserve once so drinking never
// parses artwork, bakes geometry or changes the physical target IDs.
pub(crate) const MAX_FLYING: usize = 10;
struct Mask {
    word: u32,
    ring: u32,
    target: Option<u32>,
    position: Vec3,
    velocity: Vec3,
    age: f32,
}

impl Mask {
    fn hide(&mut self, scene: &mut SceneManager) {
        if let Some(id) = self.target.take() {
            scene.set_cut_proxy_hidden(id, false);
            scene.set_object_position(self.word, HIDDEN);
            scene.set_object_position(self.ring, HIDDEN);
        }
    }

    fn follow(&mut self, scene: &mut SceneManager, eye: Vec3, dt: f32) {
        let Some(id) = self.target else { return };
        let Some(obj) = scene.objects().get(&id) else {
            self.hide(scene);
            return;
        };
        let scale = obj.transform.scale;
        if self.age > 0. && dt > 0. {
            self.velocity = (obj.transform.position - self.position) / dt;
        }
        self.age += dt;
        self.position = obj.transform.position;
        let d = eye - self.position;
        let facing = Vec3::new(-d.y.atan2(d.x.hypot(d.z)), d.x.atan2(d.z), 0.);
        scene.set_object_transform(self.word, self.position, facing, scale);
        scene.set_object_transform(
            self.ring,
            self.position,
            facing + Vec3::Z * self.age * 1.6,
            scale,
        );
    }
}

pub(crate) struct Wild {
    masks: Vec<Mask>,
    natural: Option<u32>,
    scatter: Scatter,
}
impl Wild {
    pub fn new(scene: &mut SceneManager) -> Result<Self, String> {
        let art: serde_json::Value =
            serde_json::from_slice(include_bytes!("wild.json")).map_err(|e| e.to_string())?;
        let ring = crate::content::mesh(&art["ring"])?;
        let scatter = Scatter::new(scene, &ring)?;
        let word = scene.register_visual_mesh(crate::content::mesh(&art["word"])?, &[])?;
        let ring = scene.register_visual_mesh(ring, &ring_halo())?;
        let mut create = |asset, emission| -> Result<u32, String> {
            let id = scene.add_mesh_variant(asset, 0)?;
            scene.set_render_options(
                id,
                RenderOptions {
                    casts_shadow: false,
                    receives_shadow: false,
                    ..Default::default()
                },
            );
            scene.set_opacity(id, 0.06, 0.25, 0., -1.);
            scene.set_emission(id, emission);
            scene.set_object_position(id, HIDDEN);
            Ok(id)
        };
        let mut masks = Vec::with_capacity(MAX_FLYING);
        for _ in 0..MAX_FLYING {
            masks.push(Mask {
                word: create(word, 2.4)?,
                ring: create(ring, 1.7)?,
                target: None,
                position: HIDDEN,
                velocity: Vec3::ZERO,
                age: 0.,
            });
        }
        Ok(Self {
            masks,
            natural: None,
            scatter,
        })
    }

    pub fn idle(&self) -> bool {
        self.natural.is_none() && (!self.scatter.active || self.scatter.age >= 0.46)
    }
    pub fn reset(&mut self, scene: &mut SceneManager) {
        self.natural = None;
        self.scatter.clear(scene);
        for mask in &mut self.masks {
            mask.hide(scene);
        }
    }
    pub fn launch(&mut self, id: u32) {
        self.natural = Some(id);
        log::info!("Neon WILD launch id={id}");
    }
    pub fn hit(&mut self, scene: &mut SceneManager, report: &CutReport) {
        let mut hit = false;
        let stride = match report.removed.len() {
            0..=4 => 1,
            5..=8 => 2,
            _ => 3,
        };
        for mask in &mut self.masks {
            let Some(id) = mask.target.filter(|id| report.removed.contains(id)) else {
                continue;
            };
            if self.natural == Some(id) {
                self.natural = None;
            }
            let normal = report.split_direction(scene, id).unwrap_or(Vec3::X);
            let drift = (mask.velocity * 0.22).clamp_length_max(0.85);
            self.scatter.launch(
                scene,
                mask.ring,
                drift,
                normal,
                id ^ mask.age.to_bits(),
                stride,
            );
            mask.hide(scene);
            hit = true;
            log::info!("Neon WILD hit id={id}");
        }
        if hit {
            self.scatter.update(scene, 0.);
        }
    }

    pub fn update(
        &mut self,
        scene: &mut SceneManager,
        eye: Vec3,
        dt: f32,
        flying: &[u32],
        score: &webgpu_wasm::xr_round::ComboScore,
    ) {
        self.scatter.update(scene, dt);
        if self.natural.is_some_and(|id| !scene.object_exists(id)) {
            self.natural = None;
        }
        for mask in &mut self.masks {
            if mask.target.is_some_and(|id| !scene.object_exists(id)) {
                mask.hide(scene);
            }
        }
        for &id in flying {
            if (!score.target_boosted(id) && Some(id) != self.natural)
                || !scene.object_exists(id)
                || self.masks.iter().any(|m| m.target == Some(id))
            {
                continue;
            }
            let Some(mask) = self.masks.iter_mut().find(|m| m.target.is_none()) else {
                break;
            };
            if scene.set_cut_proxy_hidden(id, true) {
                mask.target = Some(id);
                mask.age = 0.;
                mask.velocity = Vec3::ZERO;
            }
        }
        for mask in &mut self.masks {
            mask.follow(scene, eye, dt);
        }
    }
}
