//! Secondary articulation of the Mukade rig. Independent of combat RNG, animation
//! markers and the attack catalogue. Units of the face guide are millimetres.
use super::{smooth, Key, NodeTrs, SceneManager, Transform, N};
use crate::gltf_model::ModelNode;
use glam::{Mat3, Quat, Vec3};
use std::sync::OnceLock;

const PANELS: usize = 8;
const JAW: usize = N + PANELS;
const INSECT: usize = JAW + 3;
const LINKS: usize = 24;
const PINS: usize = INSECT + LINKS;
const LEGS: usize = PINS + 2;
const KNUCKLES: usize = LEGS + LINKS;
const FINGERS: usize = KNUCKLES + 1;
const TIPS: usize = FINGERS + 1;
const THUMB: usize = TIPS + 1;
pub(super) const COUNT: usize = THUMB + 1;
pub(super) fn matches(nodes: &[ModelNode]) -> bool {
    nodes.len() == COUNT
        && nodes[N..].iter().enumerate().all(|(offset, n)| {
            let i = N + offset;
            let (parent, kind) = match i {
                N..JAW => (1, "Hem"),
                JAW => (3, "Jaw"),
                _ if i < INSECT => (3, "Lip"),
                INSECT..PINS => (3, "Ring"),
                PINS..LEGS => (3, "Pin"),
                LEGS..KNUCKLES => (INSECT + i - LEGS, "Feet"),
                KNUCKLES => (9, "Knuckles"),
                FINGERS => (KNUCKLES, "Fingers"),
                TIPS => (FINGERS, "Tips"),
                _ => (9, "Thumb"),
            };
            nodes[parent].children.contains(&i)
                && n.name.as_deref() == Some(&format!("Mukade.{kind}{i}"))
        })
}

pub(super) fn portrait(key: &mut Key, clock: f32) {
    let breath = (clock * 1.72).sin();
    key.hip = [0., 0.938 + 0.002 * breath, 0., 0.];
    key.left = [-0.18, 0., 0.065, -7.];
    key.right = [0.18, 0., -0.055, 7.];
    key.torso = [0.5 * breath, 0., 0., 2.8 * (clock * 0.73).sin()];
    key.neck = [-1.6 + breath * 0.7, 2.4 * (clock * 0.86).cos()];
    key.axis = [68., -14., 0.];
    key.grip = [0.068, 0.005, 0.378];
}

pub(super) struct Motion {
    pub(super) seed: u32,
    local: [NodeTrs; COUNT],
    last: Option<(f32, Vec3, Quat)>,
    bend: [Vec3; PANELS],
    velocity: [Vec3; PANELS],
}
impl Motion {
    pub(super) fn bind(scene: &SceneManager, id: u32) -> Option<Box<Self>> {
        let nodes = &scene.model(id)?.asset.nodes;
        (nodes.len() == COUNT).then(|| {
            Box::new(Self {
                seed: 17,
                local: std::array::from_fn(|i| nodes[i].trs),
                last: None,
                bend: [Vec3::ZERO; PANELS],
                velocity: [Vec3::ZERO; PANELS],
            })
        })
    }
    pub(super) fn free_fingers(&mut self, axis: Vec3, open: f32) {
        self.local[KNUCKLES].rotation = Quat::from_axis_angle(axis, -0.44 * open);
        self.local[FINGERS].rotation = Quat::from_axis_angle(axis, -0.91 * open);
        self.local[TIPS].rotation = Quat::from_axis_angle(axis, -0.83 * open);
        self.local[THUMB].rotation = Quat::from_axis_angle(axis, 0.30 * open);
    }
    pub(super) fn pose(
        &mut self,
        base: &[NodeTrs; N],
        root: Transform,
        clock: f32,
        portrait: bool,
    ) -> &[NodeTrs] {
        let legs_changed = [4, 5, 10, 11]
            .into_iter()
            .any(|i| self.local[i].rotation != base[i].rotation);
        self.local[..N].copy_from_slice(base);
        self.drape(root, clock, legs_changed);
        self.crawl(clock, portrait);
        &self.local
    }
    // Eight damped gores pivot on the lower edge of the obi. For each
    // direction, find the supporting tangent to two tapered leg capsules.
    // Spring motion may open the skirt further, but cannot trail through a
    // moving knee. A seek or teleport must not inject momentum into the hem.
    fn drape(&mut self, root: Transform, t: f32, legs_changed: bool) {
        let yaw = Quat::from_rotation_y(root.rotation.y);
        let pelvis = yaw * self.local[1].rotation;
        let pos = root.position / root.scale.x + yaw * self.local[1].translation;
        let (before, old, rotation) = self.last.unwrap_or((t - 1., pos, pelvis));
        let dt = t - before;
        if !legs_changed && dt == 0. && self.last.is_some() && pos == old && rotation == pelvis {
            return;
        }
        self.last = Some((t, pos, pelvis));
        let reset = !(0.00001..=0.16).contains(&dt) || old.distance(pos) > 0.88;
        let v = pelvis.inverse() * (pos - old) / dt.max(0.001);
        let turn = (rotation.inverse() * pelvis).to_scaled_axis().y / dt.max(0.001);
        let steps = (dt * 100.).ceil().clamp(1., 16.) as usize;
        let h = dt / steps as f32;
        let legs = [4, 10].map(|joint| {
            let hip = self.local[joint];
            let shin = self.local[joint + 1];
            let knee = hip.translation + hip.rotation * shin.translation;
            let ankle = knee + (hip.rotation * shin.rotation) * self.local[joint + 2].translation;
            [(hip.translation, 0.091), (knee, 0.086), (ankle, 0.055)]
        });
        for i in 0..PANELS {
            let (s, c) = (i as f32 * std::f32::consts::FRAC_PI_4).sin_cos();
            let radial = Vec3::new(s, 0., c);
            let pivot = Vec3::new(0.171 * s, 0.157, 0.008 + 0.121 * c);
            let mut tangent = (0_f32, 1_f32);
            for &(point, radius) in legs.iter().flatten() {
                let offset = point - pivot;
                let reach = offset.dot(radial);
                if reach + radius <= 0. {
                    continue;
                }
                let drop = -offset.y;
                // Compare tangent directions by cross product. Extract the
                // angle only once per panel, after considering both legs.
                let length = (drop * drop + reach * reach - radius * radius)
                    .max(0.)
                    .sqrt();
                let outward = reach * length + drop * radius;
                let down = drop * length - reach * radius;
                if down <= 0. {
                    tangent = (1., 0.);
                    break;
                }
                if outward * tangent.1 > down * tangent.0 {
                    tangent = (outward, down);
                }
            }
            let clearance = tangent.0.atan2(tangent.1);
            // The authored pleats already flare out below the waist.
            let lift = (clearance - 0.085).clamp(0., 1.40);
            let sway = 0.033 * (2.9 * t + 2.6 * s + c).sin() + 0.016 * (4.1 * t - 3. * c).sin();
            let flow = if reset {
                0.
            } else {
                (-v.dot(radial) * 0.064 + v.y * 0.025 + 0.009 * turn.abs()).clamp(-0.09, 0.22)
            };
            let swing = lift + sway + flow;
            let axis = Vec3::new(-c, 0., s);
            let twist = if reset {
                0.
            } else {
                (-turn * 0.039).clamp(-0.16, 0.16)
            };
            let target = axis * swing + Vec3::Y * twist;
            let (x, speed) = (&mut self.bend[i], &mut self.velocity[i]);
            if reset {
                *x = target;
                *speed = Vec3::ZERO;
            } else {
                for _ in 0..steps {
                    *speed += ((target - *x) * (107. + 13. * c) - *speed * 12.6) * h;
                    *x += *speed * h;
                }
            }
            let lag = lift - x.dot(axis);
            if lag > 0. {
                *x += lag * axis;
                *speed -= speed.dot(axis).min(0.) * axis;
            }
            let rotation = Quat::from_scaled_axis(*x);
            let node = &mut self.local[N + i];
            node.rotation = rotation;
            // Each joint was bound at the centre of the belt. Move its
            // pivot to the corresponding edge without adding any joints.
            let bind = Vec3::new(0., 0.145, 0.008);
            node.translation = pivot + rotation * (bind - pivot);
        }
        for i in 0..2 {
            self.local[PINS + i].rotation =
                Quat::from_rotation_z(self.bend[0].y * 0.6 + 0.06 * (t * 3.1 + i as f32).sin());
        }
    }

    fn crawl(&mut self, clock: f32, portrait: bool) {
        let (time, side) = timing(clock, self.seed, portrait);
        let rail = rail();
        let stride = 13.7;
        let tail = (LINKS - 1) as f32 * stride;
        // Emerge from the collar, sweep across the brow, slip into the orbit,
        // disappear completely, then push out of the mouth and under the obi.
        let distance = if time < 3.65 {
            (rail.eye + tail + 22.) * time / 3.65
        } else if time < 4.4 {
            rail.eye
                + tail
                + 22.
                + (rail.mouth - rail.eye - tail - 22.) * smooth((time - 3.65) / 0.75)
        } else {
            rail.mouth + (rail.end + tail + 24. - rail.mouth) * (time - 4.4) / 2.74
        };
        let open = smooth((distance - rail.mouth + 50.) / 45.)
            * (1. - smooth((distance - rail.mouth - tail - 4.) / 55.));
        let smile = smooth((time - 6.18) / 0.63) * (1. - smooth((time - 7.5) / 0.79));
        self.local[JAW].translation = Vec3::new(0., -0.042 * open + 0.003 * smile, -0.009 * open);
        for i in 0..2 {
            self.local[JAW + 1 + i].translation = Vec3::new(
                (2. * i as f32 - 1.) * (0.010 * smile + 0.006 * open),
                0.009 * smile - 0.009 * open,
                0.,
            );
        }
        for i in 0..LINKS {
            let d = distance - stride * i as f32;
            let outward = smooth(d / 24.) * (1. - smooth((d - rail.eye + 1.) / 14.));
            let exit =
                smooth((d - rail.mouth + 14.) / 14.) * (1. - smooth((d - rail.end + 32.) / 32.));
            let size = outward + exit;
            let ring = &mut self.local[INSECT + i];
            if size <= 0.0001 {
                ring.translation = Vec3::ZERO;
                ring.scale = Vec3::splat(0.001);
                ring.rotation = Quat::IDENTITY;
                continue;
            }
            let mirror = Vec3::new(side, 1., 1.);
            let p = rail.point(d) * mirror;
            let tangent =
                ((rail.point(d + 4.) - rail.point(d - 4.)) * mirror).normalize_or(Vec3::Y);
            let normal = if d > rail.eye + 20. {
                Vec3::new(0., 0.6, 1.)
            } else {
                Vec3::new(p.x * 0.008, 0.11, 1.)
            };
            let x = tangent.cross(normal).normalize_or(Vec3::X);
            let phase = time * 34. - i as f32 * 0.97;
            let roll = Quat::from_rotation_y(0.105 * phase.sin());
            ring.rotation =
                Quat::from_mat3(&Mat3::from_cols(x, tangent, x.cross(tangent))).normalize() * roll;
            ring.translation = (p + x * (0.95 * (d * 0.049 + time * 5.).sin())) * 0.001;
            let taper = 1. - 0.27 * smooth((i as f32 - 17.) / 6.);
            ring.scale = Vec3::new(taper, 1., taper) * size.max(0.001);
            self.local[LEGS + i].rotation = Quat::from_rotation_z(0.38 * phase.sin());
        }
    }
}

// One independently jittered performance in each window. Absolute sampling
// makes a paused close-up, a replay and a slow-motion nape shot agree.
fn timing(clock: f32, seed: u32, portrait: bool) -> (f32, f32) {
    let period = 15.5;
    let block = (clock.max(0.) / period).floor() as u32;
    let mut bits = seed ^ block.wrapping_mul(0x9e3779b9);
    let mut draw = || {
        bits = bits.wrapping_add(0x7f4a7c15);
        bits = (bits ^ (bits >> 16)).wrapping_mul(0x21f0aaad);
        bits = (bits ^ (bits >> 15)).wrapping_mul(0x735a2d97);
        (bits >> 8) as f32 / 16777216.
    };
    let wait = if portrait && block == 0 {
        0.02
    } else {
        0.32 + 5.25 * draw()
    };
    let pace = 0.92 + 0.21 * draw();
    let side = if draw() < 0.5 { -1. } else { 1. };
    ((clock.rem_euclid(period) - wait) * pace, side)
}

struct Rail {
    samples: Vec<(f32, Vec3)>,
    eye: f32,
    mouth: f32,
    end: f32,
}
impl Rail {
    fn point(&self, d: f32) -> Vec3 {
        let i = self
            .samples
            .partition_point(|(s, _)| *s <= d)
            .clamp(1, self.samples.len() - 1);
        let (a, p) = self.samples[i - 1];
        let (b, q) = self.samples[i];
        p.lerp(q, ((d - a) / (b - a)).clamp(0., 1.))
    }
}
fn rail() -> &'static Rail {
    static GUIDE: OnceLock<Rail> = OnceLock::new();
    GUIDE.get_or_init(|| {
        let guides = [
            [0, -198, 47],
            [12, -171, 87],
            [56, -114, 90],
            [80, -71, 62],
            [94, -25, 54],
            [90, 14, 65],
            [101, 49, 83],
            [113, 98, 108],
            [83, 138, 128],
            [23, 154, 141],
            [-65, 149, 133],
            [-107, 115, 108],
            [-78, 99, 89],
            [-17, 106, 108],
            [47, 99, 99],
            [66, 79, 91],
            [58, 58, 90],
            [46, 46, 87],
            [44, 46, 49],
            // A hidden return channel is longer than the entire insect.
            [-41, 32, -35],
            [26, 89, -28],
            [62, -12, 6],
            [0, -55, 55],
            [0, -57, 105],
            [0, -62, 142],
            [8, -79, 184],
            [18, -122, 189],
            [27, -159, 145],
            [22, -176, 95],
            [6, -189, 41],
        ]
        .map(|[x, y, z]| Vec3::new(x as f32, y as f32, z as f32));
        let mut path = Rail {
            samples: vec![(0., guides[0])],
            eye: 0.,
            mouth: 0.,
            end: 0.,
        };
        let mut prev = guides[0];
        for i in 1..guides.len() {
            let a = guides[i.saturating_sub(2)];
            let b = guides[i - 1];
            let c = guides[i];
            let d = guides[(i + 1).min(guides.len() - 1)];
            for j in 1..=12 {
                let u = j as f32 / 12.;
                let point = b
                    + (c - a) * (0.5 * u)
                    + (a * 2. - b * 5. + c * 4. - d) * (0.5 * u * u)
                    + (b * 3. - a - c * 3. + d) * (0.5 * u * u * u);
                path.end += point.distance(prev);
                path.samples.push((path.end, point));
                prev = point;
            }
            match i {
                17 => path.eye = path.end,
                23 => path.mouth = path.end,
                _ => {}
            }
        }
        path
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn mukade_timing_is_seeded_and_has_real_pauses() {
        let path = rail();
        assert!(path.mouth - path.eye > 23. * 13.7 + 50.);
        let first = timing(0., 17, true);
        assert!(first.0 < 0. && first.0 > -0.1);
        let mut sides = 0;
        for i in 0..48 {
            let time = i as f32 * 15.5;
            let (start, side) = timing(time, 97, false);
            assert!(start < 0. && timing(time + 15.4, 97, false).0 > 8.3);
            assert_eq!(timing(time, 97, false), (start, side));
            sides += usize::from(side > 0.);
        }
        assert!((5..43).contains(&sides));
        assert_ne!(timing(16., 12, false), timing(16., 97, false));
    }
    #[test]
    fn mukade_enters_eye_before_mouth_and_cloth_settles() {
        use super::super::{tests::load, Attack, Weapon};
        let mut scene = SceneManager::default();
        let body = load(&mut scene, "thalassa-attacks/mukade");
        let blade = load(&mut scene, "thalassa-attacks/court-sword");
        let rows: Vec<serde_json::Value> =
            serde_json::from_str(include_str!("../examples/thalassa-attacks/swords.json")).unwrap();
        let clip = serde_json::from_value(rows[0]["clip"].clone()).unwrap();
        let mut a =
            Attack::bind_with_weapon_model(&scene, body, Weapon::Sword, clip, None, Some(blade))
                .unwrap();
        let mut eye = false;
        let mut gone = false;
        let mut emerged = false;
        for i in 0..270 {
            a.preview(&mut scene, 0., i as f32 / 30., true, 17).unwrap();
            let nodes = &scene.model(body).unwrap().pose.local_trs;
            let ring = nodes[INSECT];
            if ring.scale.x > 0.4
                && ring.translation.distance(Vec3::new(
                    0.046_f32.copysign(ring.translation.x),
                    0.046,
                    0.087,
                )) < 0.017
            {
                eye = true
            }
            if eye && nodes[INSECT..PINS].iter().all(|n| n.scale.y < 0.01) {
                gone = true
            }
            if ring.translation.z > 0.155 && ring.translation.y < -0.04 {
                assert!(gone && nodes[JAW].translation.y < -0.035);
                emerged = true;
            }
            assert!(nodes.iter().all(|n| n.matrix().is_finite()));
        }
        assert!(eye && gone && emerged);
        let at = |scene: &SceneManager| scene.model(body).unwrap().pose.local_trs[16].rotation;
        a.preview(&mut scene, 0., 0., false, 1).unwrap();
        let rest = at(&scene);
        for i in 1..=35 {
            a.preview(&mut scene, i as f32 / 40., i as f32 / 40., false, 1)
                .unwrap();
        }
        let moving = at(&scene);
        let clip = serde_json::from_value(rows[0]["clip"].clone()).unwrap();
        let mut next =
            Attack::bind_with_weapon_model(&scene, body, Weapon::Sword, clip, None, Some(blade))
                .unwrap();
        next.inherit_motion(&mut a);
        a = next;
        assert!(moving.angle_between(rest) > 0.03);
        a.preview(&mut scene, 0.875, 0.875, false, 1).unwrap();
        assert_eq!(at(&scene), moving);
        a.preview(&mut scene, 0., 0., false, 1).unwrap();
        assert_eq!(at(&scene), rest);
    }
}

#[cfg(test)]
#[path = "attack_mukade_test.rs"]
mod clearance;
