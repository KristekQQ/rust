use super::SceneManager;
use crate::scene::{RenderOptions, INVALID_ID};
use glam::Vec3;

const HIDDEN: Vec3 = Vec3::new(0., -10_000., 0.);
const WAVES: usize = 4;
const STONES: usize = 12;
const COLLAPSE_TIME: f32 = 0.78;
const WAVE_TIME: f32 = 1.65;
const GRAVITY_HALF: f32 = 20.;

pub(super) struct CollapseFx {
    waves: [Option<Wave>; WAVES],
    stones: [[u32; STONES]; WAVES],
    stone_mesh: Option<u32>,
    ruin_mesh: Option<u32>,
    ruins: Vec<u32>,
    hits: Vec<Hit>,
}

#[derive(Clone, Copy)]
struct Hit {
    block: u32,
    origin: Vec3,
    scale: Vec3,
    options: RenderOptions,
    ruin: u32,
}

#[derive(Clone, Copy)]
struct Wave {
    hit: Hit,
    travel: Vec3,
    age: f32,
    debris: [Debris; STONES],
}

#[derive(Clone, Copy)]
struct Debris {
    offset: Vec3,
    velocity: Vec3,
    spin: Vec3,
    scale: Vec3,
    delay: f32,
}

impl CollapseFx {
    pub(super) fn new() -> Self {
        Self {
            waves: [None; WAVES],
            stones: [[INVALID_ID; STONES]; WAVES],
            stone_mesh: None,
            ruin_mesh: None,
            ruins: Vec::new(),
            hits: Vec::new(),
        }
    }

    pub(super) fn reset(&mut self, scene: &mut SceneManager, blocks: &[(u32, [f32; 3])]) {
        self.restore(scene);
        for &(id, [x, sy, z]) in blocks {
            scene.set_object_transform(id, Vec3::new(x, 0., z), Vec3::ZERO, Vec3::new(1., sy, 1.));
        }
        self.hits.reserve(blocks.len());
        self.ruins
            .reserve(blocks.len().saturating_sub(self.ruins.len()));
        if blocks.is_empty() || self.stone_mesh.is_some() {
            return;
        }

        let mut stone = Masonry::default();
        stone.add_rock(Vec3::ZERO, Vec3::ONE, 0., Vec3::new(0.52, 0.35, 0.23));
        self.stone_mesh = stone.register(scene);
        self.ruin_mesh = ruin_mesh().register(scene);
        if let Some(mesh) = self.stone_mesh {
            for id in self.stones.iter_mut().flatten() {
                *id = instance(scene, mesh);
            }
        }
    }

    pub(super) fn clear(&mut self, scene: &mut SceneManager) {
        self.restore(scene);
        for id in self
            .stones
            .iter_mut()
            .flatten()
            .chain(self.ruins.iter_mut())
        {
            scene.remove_object(*id);
            *id = INVALID_ID;
        }
        self.ruins.clear();
        for mesh in [self.stone_mesh.take(), self.ruin_mesh.take()]
            .into_iter()
            .flatten()
        {
            scene.remove_mesh_variants(mesh);
        }
    }

    pub(super) fn strike(
        &mut self,
        scene: &mut SceneManager,
        id: u32,
        placement: [f32; 3],
        travel: Vec3,
    ) {
        if self.hits.iter().any(|hit| hit.block == id) {
            return;
        }
        let Some(object) = scene.objects().get(&id) else {
            return;
        };
        let options = object.render_options;
        let [x, sy, z] = placement;
        let ruin = self.ruin_for_hit(scene);
        let hit = Hit {
            block: id,
            origin: Vec3::new(x, 0., z),
            scale: Vec3::new(1., sy, 1.),
            options,
            ruin,
        };
        self.hits.push(hit);

        // A struck block must leave the static/shadow caches before its root
        // moves. The other city blocks retain their regular instanced path.
        scene.set_render_options(
            id,
            RenderOptions {
                is_static: false,
                casts_shadow: false,
                ..options
            },
        );
        let slot = self
            .waves
            .iter()
            .position(Option::is_none)
            .unwrap_or_else(|| {
                self.waves
                    .iter()
                    .enumerate()
                    .max_by(|(_, a), (_, b)| a.unwrap().age.total_cmp(&b.unwrap().age))
                    .map_or(0, |(index, _)| index)
            });
        if let Some(previous) = self.waves[slot].take() {
            settle(scene, previous.hit);
            hide_stones(scene, &self.stones[slot]);
        }
        let sideways = Vec3::new(-travel.z, 0., travel.x);
        let debris = std::array::from_fn(|i| debris(id, i, sy, travel, sideways));
        self.waves[slot] = Some(Wave {
            hit,
            travel,
            age: 0.,
            debris,
        });
        // The dust-free collapse uses opaque debris and the original textured
        // silhouette. No extra rendering pass or moving shadow casters.
        pose(
            scene,
            hit.ruin,
            hit.origin,
            Vec3::ZERO,
            Vec3::new(1., 0.15, 1.),
        );
    }

    pub(super) fn tick(&mut self, scene: &mut SceneManager, dt: f32) {
        for (wave, ids) in self.waves.iter_mut().zip(&self.stones) {
            let Some(active) = wave.as_mut() else {
                continue;
            };
            let prev_age = active.age;
            active.age += dt;
            if active.age >= WAVE_TIME {
                settle(scene, active.hit);
                hide_stones(scene, ids);
                *wave = None;
                continue;
            }

            let Hit {
                block,
                origin,
                scale,
                ruin,
                ..
            } = active.hit;
            let fall = (active.age / COLLAPSE_TIME).min(1.);
            if fall < 1. {
                // A short lean under the hit leads into the floors pancaking.
                let crush = fall * fall;
                let lean = 0.17 * fall * (1. - fall) * 4.;
                let tilt = Vec3::new(active.travel.z, 0., -active.travel.x) * lean;
                let shift = active.travel * (0.85 * fall) - Vec3::Y * (0.65 * crush);
                pose(
                    scene,
                    block,
                    origin + shift,
                    tilt,
                    scale * Vec3::new(1., 1. - 0.97 * crush, 1.),
                );
                pose(
                    scene,
                    ruin,
                    origin,
                    Vec3::ZERO,
                    Vec3::new(1., 0.15 + 0.85 * fall, 1.),
                );
            } else if prev_age < COLLAPSE_TIME {
                settle(scene, active.hit);
            }

            for (&id, stone) in ids.iter().zip(&active.debris) {
                let t = active.age - stone.delay;
                if t < 0. {
                    continue;
                }
                let offset = stone.offset + stone.velocity * t - Vec3::Y * (GRAVITY_HALF * t * t);
                let above_ground = offset.y + stone.scale.y * 0.55;
                if above_ground <= 0. {
                    scene.set_object_position(id, HIDDEN);
                } else {
                    pose(scene, id, origin + offset, stone.spin * t, stone.scale);
                }
            }
        }
    }

    fn ruin_for_hit(&mut self, scene: &mut SceneManager) -> u32 {
        if let Some(&id) = self.ruins.get(self.hits.len()) {
            return id;
        }
        let Some(mesh) = self.ruin_mesh else {
            return INVALID_ID;
        };
        let id = instance(scene, mesh);
        if id != INVALID_ID {
            self.ruins.push(id);
        }
        id
    }

    fn restore(&mut self, scene: &mut SceneManager) {
        for hit in self.hits.drain(..) {
            pose(scene, hit.block, hit.origin, Vec3::ZERO, hit.scale);
            scene.set_render_options(hit.block, hit.options);
            scene.set_object_position(hit.ruin, HIDDEN);
        }
        for (wave, ids) in self.waves.iter_mut().zip(&self.stones) {
            if wave.take().is_some() {
                hide_stones(scene, ids);
            }
        }
    }
}

fn pose(scene: &mut SceneManager, id: u32, position: Vec3, rotation: Vec3, scale: Vec3) {
    if id != INVALID_ID {
        scene.set_object_transform(id, position, rotation, scale);
    }
}

pub(crate) fn instance(scene: &mut SceneManager, mesh: u32) -> u32 {
    let Ok(id) = scene.add_mesh_variant(mesh, 0) else {
        return INVALID_ID;
    };
    scene.set_render_options(
        id,
        RenderOptions {
            casts_shadow: false,
            opaque_reorderable: true,
            ..Default::default()
        },
    );
    scene.set_object_position(id, HIDDEN);
    id
}

fn hide_stones(scene: &mut SceneManager, ids: &[u32; STONES]) {
    for &id in ids {
        scene.set_object_position(id, HIDDEN);
    }
}

fn settle(scene: &mut SceneManager, hit: Hit) {
    scene.set_object_position(hit.block, HIDDEN);
    pose(scene, hit.ruin, hit.origin, Vec3::ZERO, Vec3::ONE);
}

fn debris(id: u32, index: usize, sy: f32, forward: Vec3, sideways: Vec3) -> Debris {
    let seed = id.wrapping_mul(67).wrapping_add(index as u32 * 13);
    let r = |i| variation(seed.wrapping_add(i));
    let side = if index.is_multiple_of(2) { -1. } else { 1. };
    let front = if index % 4 < 2 { -1. } else { 1. };
    let size = 0.75 + 2.8 * r(0).powi(2);
    Debris {
        offset: Vec3::new(
            side * (5. + 10. * r(1)),
            (4. + 15. * r(2)) * sy,
            front * (4. + 9. * r(3)),
        ),
        velocity: forward * (4. + 10. * r(4))
            + sideways * (2. * r(5) - 1.) * 10.
            + Vec3::Y * (1. + 5. * r(6)),
        spin: Vec3::new(2. + r(7), 3. * r(8) - 1.5, 5. * r(9) - 2.5),
        scale: Vec3::new(size * (0.9 + r(10)), size * 0.75, size * (0.7 + r(11))),
        delay: 0.19 * r(12),
    }
}

fn variation(seed: u32) -> f32 {
    let n = (seed ^ (seed >> 16)).wrapping_mul(0x7feb_352d);
    let n = (n ^ (n >> 15)).wrapping_mul(0x846c_a68b);
    ((n ^ (n >> 16)) >> 8) as f32 / 16_777_216.
}

/// Shared small, non-damaging brick for the other city scenes.
pub(crate) fn brick_mesh(scene: &mut SceneManager) -> Option<u32> {
    let mut stone = Masonry::default();
    stone.add_rock(Vec3::ZERO, Vec3::ONE, 0., Vec3::new(0.134, 0.055, 0.029));
    stone.register(scene)
}

#[derive(Default)]
struct Masonry {
    positions: Vec<f32>,
    indices: Vec<u32>,
    colors: Vec<f32>,
}

impl Masonry {
    fn register(self, scene: &mut SceneManager) -> Option<u32> {
        scene
            .register_mesh_variants(&self.positions, &self.indices, &self.colors, false)
            .ok()
    }

    // Irregular chamfered footprint with tapered walls. The tops of the low
    // heaps still read as fractured stone from a grappling player's viewpoint.
    fn add_rock(&mut self, center: Vec3, size: Vec3, yaw: f32, color: Vec3) {
        const FOOTPRINT: [(f32, f32); 7] = [
            (-0.48, -0.29),
            (-0.22, -0.48),
            (0.31, -0.43),
            (0.50, -0.12),
            (0.36, 0.39),
            (-0.15, 0.50),
            (-0.43, 0.27),
        ];
        let base = self.positions.len() as u32 / 3;
        let (sin, cos) = yaw.sin_cos();
        for top in [false, true] {
            for (i, (x, z)) in FOOTPRINT.into_iter().enumerate() {
                let (x, y, z) = if top {
                    (
                        0.74 * x + 0.04,
                        0.38 + 0.10 * (i % 3) as f32,
                        0.77 * z - 0.06,
                    )
                } else {
                    (x, -0.5, z)
                };
                let (x, z) = (x * size.x, z * size.z);
                let p = center + Vec3::new(x * cos + z * sin, size.y * y, -x * sin + z * cos);
                self.positions.extend(p.to_array());
            }
        }
        let count = FOOTPRINT.len() as u32;
        for i in 0..count {
            let a = base + i;
            let b = base + (i + 1) % count;
            let shade = color * (0.74 + 0.09 * (i % 4) as f32);
            self.face([a, a + count, b], shade);
            self.face([b, a + count, b + count], shade);
        }
        for i in 1..count - 1 {
            self.face([base, base + i, base + i + 1], color * 0.68);
            self.face(
                [base + count, base + count + i + 1, base + count + i],
                color,
            );
        }
    }

    fn face(&mut self, triangle: [u32; 3], color: Vec3) {
        self.indices.extend(triangle);
        self.colors.extend(color.to_array());
    }
}

fn ruin_mesh() -> Masonry {
    let mut mesh = Masonry::default();
    // Four low piles with gaps in the middle for the central alleys.
    for quadrant in 0..4 {
        let x = if quadrant % 2 == 0 { -1. } else { 1. };
        let z = if quadrant < 2 { -1. } else { 1. };
        let center = Vec3::new(10.6 * x, 0., 9.1 * z);
        for rock in 0..6 {
            let seed = 1983u32 + quadrant * 252 + rock * 34;
            let r = |i: u32| variation(seed + i);
            let theta = rock as f32 * std::f32::consts::TAU / 6. + r(0) * 0.4;
            let (sin, cos) = theta.sin_cos();
            let radius = if rock < 2 { 2.3 } else { 4.9 };
            let height = 0.33 + 0.91 * r(1);
            let position = center + Vec3::new(radius * cos, height * 0.42, radius * sin);
            let size = Vec3::new(3.35 + 4.6 * r(2), height, 2.8 + 4.7 * r(3));
            let color = if rock % 3 == 0 {
                Vec3::new(0.36, 0.19, 0.12)
            } else {
                Vec3::new(0.6, 0.49, 0.36)
            } * (0.81 + 0.23 * r(4));
            mesh.add_rock(position, size, theta + 0.6 * r(5), color);
        }
    }
    mesh
}
