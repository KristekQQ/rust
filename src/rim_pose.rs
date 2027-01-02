//! Captured locomotion and procedural combat animation of the Thalassa glTF rig. Bone lengths and the grip
//! separation come from the bind pose, shared across the near and far skins.
//! Mesh space is +Z forward. Foot contacts are kept in world metres.
use crate::{
    gltf_model::{AnimationProperty, NodeTrs},
    rim_movement::World,
    scene::SceneManager,
    two_bone::limb,
};
use glam::{Quat, Vec3};
use std::f32::consts::{PI, TAU};

const PELVIS: usize = 1;
const CHEST: usize = 2;
const HEAD: usize = 3;
const HIPS: [usize; 2] = [4, 10];
const ARMS: [usize; 2] = [7, 13];
const BONES: usize = 16;
const KING: f32 = 3.36;

pub(super) fn smooth(x: f32) -> f32 {
    let t = x.clamp(0., 1.);
    t * t * (3. - 2. * t)
}
fn angle(a: f32) -> f32 {
    (a + PI).rem_euclid(TAU) - PI
}

// One complete right-to-right stride in metres. See mocap.mjs.
pub(super) fn pace(hunter: bool) -> f32 {
    if hunter {
        3.15
    } else {
        1.48
    }
}
fn stride_length(hunter: bool) -> f32 {
    if hunter {
        2.10
    } else {
        1.34
    }
}

#[derive(Default)]
pub(super) struct Stride {
    facing: Option<f32>,
    phase: f32,
    moving: f32,
    // At rest a pivot picks up just one boot at a time.
    contacts: [Vec3; 2],
    heading: [f32; 2],
    pivot: Option<(usize, f32)>,
    support: Option<usize>,
}
impl Stride {
    // Remember the rendered contact, including the near/far rig and the
    // phase at which pursuit was interrupted. Only replant after braking.
    pub(super) fn remember(&mut self, scene: &SceneManager, id: u32, origin: Vec3, yaw: f32) {
        let Some(model) = scene.model(id) else {
            return;
        };
        let matrices = &model.pose.world_matrices;
        if matrices.len() != BONES {
            return;
        }
        let ankles = HIPS.map(|h| matrices[h + 2].w_axis.truncate());
        let i = usize::from(ankles[1].y < ankles[0].y);
        self.contacts[i] = origin + Quat::from_rotation_y(yaw) * ankles[i].with_y(0.);
        self.support = Some(i);
    }

    pub(super) fn step<'a>(
        &mut self,
        world: &'a World,
        from: Vec3,
        to: Vec3,
        target: Vec3,
        dt: f32,
        hunter: bool,
    ) -> (f32, Motion<'a>) {
        let aim = (target - to).with_y(0.);
        let goal = aim.x.atan2(aim.z);
        let old = self.facing.unwrap_or(goal);
        let yaw = angle(old + angle(goal - old).clamp(-5.4 * dt, 5.4 * dt));
        let turn = Quat::from_rotation_y(yaw);
        let stride = stride_length(hunter);
        let distance = (to - from).with_y(0.).length();
        let walking = distance > 0.0001;
        if self.facing.is_none() {
            self.phase = if hunter { 0.5 } else { 0. };
        }
        self.phase = (self.phase + distance / stride).fract();
        self.moving = if walking {
            (self.moving + dt / 0.165).min(1.)
        } else {
            (self.moving - dt / 0.23).max(0.)
        };
        let stance = [-1., 1.].map(|sign| {
            let offset = if hunter {
                Vec3::new(0.20, 0., 0.14)
            } else {
                Vec3::new(0.226, 0., -0.15)
            };
            to + turn * (offset * sign)
        });
        if self.facing.is_none() || walking {
            self.support = None;
            self.contacts = stance;
            self.heading = [yaw; 2];
            self.pivot = None;
        }
        self.facing = Some(yaw);
        let mut feet = self.contacts;
        let mut footing = self.heading;
        if self.moving == 0. {
            self.support = None;
            let error = [0, 1].map(|i| (feet[i] - stance[i]).with_y(0.).length());
            if self.pivot.is_none() && error[0].max(error[1]) > 0.095 {
                self.pivot = Some((usize::from(error[1] > error[0]), 0.));
            }
            if let Some((i, progress)) = self.pivot {
                let t = (progress + dt / 0.21).min(1.);
                feet[i] = feet[i].lerp(stance[i], smooth(t));
                feet[i].y += 0.073 * (PI * t).sin();
                footing[i] += angle(yaw - footing[i]) * smooth(t);
                if t >= 1. {
                    self.contacts[i] = stance[i];
                    self.heading[i] = yaw;
                    self.pivot = None;
                } else {
                    self.pivot = Some((i, t));
                }
            }
        }
        if self.moving == 0. {
            for p in &mut feet {
                p.y += surface(world, to, *p);
            }
        }
        (
            yaw,
            Motion {
                feet: Some(feet.map(|p| turn.inverse() * (p - to) + Vec3::Y * 0.127)),
                heading: footing.map(|v| angle(v - yaw)),
                terrain: Some((world, to, turn)),
                support: self.support,
                phase: self.phase,
                weight: smooth(self.moving),
                hunter,
                look: angle(goal - yaw).clamp(-0.65, 0.65),
                ..Motion::default()
            },
        )
    }
}

#[derive(Default)]
pub(super) struct Motion<'a> {
    pub(super) feet: Option<[Vec3; 2]>,
    pub(super) support: Option<usize>,
    pub(super) terrain: Option<(&'a World, Vec3, Quat)>,
    pub(super) heading: [f32; 2],
    pub(super) phase: f32,
    pub(super) weight: f32,
    pub time: f32,
    pub look: f32,
    pub wind: f32,
    pub hit: f32,
    pub recoil: f32,
    pub hunter: bool,
    pub giant: bool,
    pub seated: bool,
    pub rise: f32,
    pub leap: f32,
    pub(super) march: Option<WardenMarch>,
}

#[derive(Clone, Copy)]
pub(super) struct WardenMarch {
    shift: Vec3,
    sway: f32,
}

pub(super) fn warden_march(
    time: f32,
    travel: f32,
    velocity: Vec3,
    attack: Option<f32>,
) -> Motion<'static> {
    // The enlarged live warden has another 4× transform outside the skin.
    // In the contact interval each ankle moves backwards at root speed.
    const WORLD_SCALE: f32 = 4.;
    const STRIDE: f32 = 7.2;
    const CONTACT: f32 = 0.62;
    const IMPACT: f32 = 1.35;
    let velocity = velocity.with_y(0.);
    let speed = velocity.length();
    let direction = velocity.try_normalize().unwrap_or(Vec3::ZERO);
    let gait = smooth(speed / 1.2);
    let phase = (travel / STRIDE).rem_euclid(1.);
    let steps = [0., 0.5].map(|offset| (phase + offset).fract());
    let planted = [
        Vec3::new(-0.238, 0.127, 0.108),
        Vec3::new(0.238, 0.127, -0.106),
    ];
    let mut feet = std::array::from_fn(|i| {
        let q = steps[i];
        let flight = ((q - CONTACT) / (1. - CONTACT)).clamp(0., 1.);
        let stride = STRIDE * (CONTACT * 0.5 - q + smooth(flight));
        let lift = 0.78 * (PI * flight).sin().powi(2);
        planted[i] * KING + (direction * stride + Vec3::Y * lift) * (gait / WORLD_SCALE)
    });
    let weight_shift = (TAU * (phase - CONTACT * 0.5)).cos() * gait;
    let mut shift = Vec3::new(
        -0.030 * weight_shift,
        -0.023 * gait * (2. * TAU * phase).cos(),
        0.,
    ) + direction * (0.036 * gait);
    let mut sway = 0.049 * weight_shift;
    let mut wind = 0.;
    let mut hit = 0.;
    if let Some(t) = attack {
        let settle = 1. - smooth((t - 1.82) / 0.44);
        let release = smooth((t - IMPACT + 0.37) / 0.37);
        wind = smooth(t / 0.93) * (1. - release);
        hit = release * (1. - smooth((t - IMPACT - 0.085) / 0.46));

        // The lead boot lands first, then the rear boot joins. Both hold
        // their stance through the lift, strike and initial recoil.
        for (i, foot) in feet.iter_mut().enumerate() {
            let step = ((t - i as f32 * 0.19) / 0.37).clamp(0., 1.);
            let sign = if i == 0 { -1. } else { 1. };
            let brace = planted[i] + Vec3::new(sign * 0.045, 0., -sign * 0.085);
            *foot = foot.lerp(brace * KING, smooth(step) * settle);
            foot.y += 0.10 * (PI * step).sin().powi(2) * KING;
        }
        let brace = smooth(t / 0.56) * settle;
        shift = shift * (1. - brace)
            + Vec3::new(
                0.047 * wind - 0.059 * hit,
                -0.064 * brace - 0.065 * hit,
                -0.097 * wind + 0.120 * hit,
            );
        sway = sway * (1. - brace) + 0.082 * wind - 0.090 * hit;
    }
    Motion {
        time,
        giant: true,
        feet: Some(feet),
        wind,
        hit,
        march: Some(WardenMarch {
            shift: shift * KING,
            sway,
        }),
        ..Motion::default()
    }
}
impl Motion<'_> {
    /// The release crosses the player at the combat clock's damage event.
    pub fn strike(&mut self, elapsed: f32, windup: f32) {
        let release = smooth((elapsed - windup + 0.19) / 0.19);
        self.wind = smooth(elapsed / (windup - 0.18)) * (1. - release);
        self.hit = release * (1. - smooth((elapsed - windup - 0.065) / 0.42));
    }
}

fn surface(world: &World, origin: Vec3, p: Vec3) -> f32 {
    let point = p.with_y(origin.y);
    world
        .cast(point + Vec3::Y * 0.24, point - Vec3::Y * 0.29)
        .filter(|hit| hit.normal.y > 0.65)
        .map_or(0., |hit| hit.point.y - origin.y)
}

pub(super) fn pose(scene: &mut SceneManager, id: u32, m: &Motion) {
    let Some(model) = scene.model(id) else {
        return;
    };
    let nodes = &model.asset.nodes;
    if nodes.len() != BONES || nodes[PELVIS].name.as_deref() != Some("Thalassa.Pelvis") {
        return;
    }
    let mut joints = std::array::from_fn(|i| nodes[i].trs);
    animate(&mut joints, m);
    if m.weight > 0. {
        if let Some(clip) = model.asset.animations.get(usize::from(m.hunter)) {
            let mut sample = Vec::with_capacity(4);
            let time = m.phase * clip.duration;
            for ch in &clip.channels {
                if crate::gltf_animation::sample_channel_into(ch, time, &mut sample).is_err() {
                    return;
                }
                let joint = &mut joints[ch.node];
                match ch.property {
                    AnimationProperty::Rotation => {
                        let mut q = Quat::from_slice(&sample);
                        if ch.node == HEAD {
                            q = Quat::from_rotation_y(m.look) * q;
                        }
                        joint.rotation = joint.rotation.slerp(q, m.weight);
                    }
                    AnimationProperty::Translation => {
                        joint.translation =
                            joint.translation.lerp(Vec3::from_slice(&sample), m.weight);
                    }
                    _ => {}
                }
            }
            // Keep the sole above the ground during crossfades. A lifted
            // heel must still leave room for the toe of the rigid boot.
            let pelvis = joints[PELVIS];
            for (i, h) in HIPS.into_iter().enumerate() {
                let thigh = joints[h].rotation;
                let shin = thigh * joints[h + 1].rotation;
                let ankle = joints[h].translation
                    + thigh * joints[h + 1].translation
                    + shin * joints[h + 2].translation;
                let boot = shin * joints[h + 2].rotation;
                let mut offset = Vec3::ZERO;
                if let (Some(support), Some(feet)) = (m.support, m.feet) {
                    if i == support {
                        offset =
                            (feet[i] - pelvis.translation - pelvis.rotation * ankle).with_y(0.);
                    } else {
                        offset.y = 0.065 * (PI * m.weight).sin();
                    }
                }
                let ends = [-0.081, 0.243].map(|z| {
                    offset
                        + pelvis.translation
                        + pelvis.rotation * (ankle + boot * Vec3::new(0., -0.127, z))
                });
                let clearance = ends[0].y.min(ends[1].y).max(0.);
                let offsets = ends.map(|p| {
                    let ground = m.terrain.map_or(0., |(world, origin, turn)| {
                        surface(world, origin, origin + turn * p)
                    });
                    ground + clearance - p.y
                });
                let correction = offsets[0].max(offsets[1]);
                offset.y += correction;
                if offset.length_squared() > 1e-8 {
                    let target = ankle + pelvis.rotation.inverse() * offset;
                    limb(
                        &mut joints,
                        h,
                        target,
                        Vec3::new(if i == 0 { -0.18 } else { 0.18 }, 0., 1.),
                        boot,
                    );
                }
            }
        }
    }
    scene.pose_model(id, &joints);
}

fn animate(j: &mut [NodeTrs; BONES], m: &Motion) {
    let unit = if m.giant { KING } else { 1. };
    let breath = (m.time * 2.35).sin();
    let (wind, hit) = (m.wind, m.hit);
    let (rx, ry, rz) = (
        Quat::from_rotation_x,
        Quat::from_rotation_y,
        Quat::from_rotation_z,
    );
    let hip_yaw = if let Some(march) = m.march {
        -0.10 * wind + 0.15 * hit + 0.42 * march.sway
    } else if m.giant {
        0.
    } else {
        -0.085 * wind + 0.09 * hit
    };
    let pelvis = ry(hip_yaw);
    let twist = if let Some(march) = m.march {
        -0.26 * wind + 0.35 * hit - 0.64 * march.sway
    } else if m.giant {
        0.
    } else {
        -0.36 * wind + 0.49 * hit + 0.14 * m.recoil
    };
    let pitch = if m.seated {
        0.022 * breath * (1. - m.rise) + 0.23 * (PI * m.rise).sin()
    } else if m.march.is_some() {
        0.016 * breath - 0.20 * wind + 0.30 * hit
    } else if m.giant {
        0.24 * m.leap
    } else {
        0.024 * breath - 0.19 * wind + 0.29 * hit - 0.30 * m.recoil
    };
    j[PELVIS].rotation = pelvis;
    let chest_roll = 0.055 * wind - 0.07 * hit + m.march.map_or(0., |march| march.sway);
    j[CHEST].rotation = pelvis.inverse() * ry(twist) * rx(pitch) * rz(chest_roll);
    j[HEAD].rotation = rz(-0.74 * chest_roll)
        * ry(m.look - twist * 0.85)
        * rx(-pitch * 0.73 + 0.012 * breath + 0.14 * m.recoil);

    if m.seated {
        // The throne skin starts with horizontal thighs. Stand up over the
        // feet, covering the 0.456 m difference to the upright pelvis before
        // switching skins. The two bind poses have different shin lengths.
        j[PELVIS].translation.y += 0.456 * unit * m.rise;
        for (i, h) in HIPS.into_iter().enumerate() {
            let sign = if i == 0 { -1. } else { 1. };
            let leg = Vec3::new(sign * 0.238, 0.127, if i == 0 { 0.108 } else { -0.106 });
            let ankle = Vec3::new(sign * 0.201, 0.127, 0.384).lerp(leg, m.rise) * unit;
            let target = ankle - j[PELVIS].translation;
            let reach = j[h + 1].translation.length() + j[h + 2].translation.length();
            let extend = ((target - j[h].translation).length() + 0.013 * unit).max(reach) / reach;
            j[h + 1].translation *= extend;
            j[h + 2].translation *= extend;
            limb(j, h, target, Vec3::new(sign * 0.24, 0., 1.), Quat::IDENTITY);
        }
    } else if let Some(feet) = m.feet {
        let shift = m.march.map_or_else(
            || {
                Vec3::new(
                    0.,
                    -0.024 - 0.048 * wind - 0.078 * hit - 0.048 * m.recoil,
                    0.045 * hit - 0.037 * m.recoil,
                )
            },
            |march| march.shift - Vec3::Y * (0.035 * KING),
        );
        let mut root = j[PELVIS].translation + shift;
        // Keep both boots reachable on uneven ground before solving the knees.
        for (i, h) in HIPS.into_iter().enumerate() {
            let hip = pelvis * j[h].translation;
            let reach = j[h + 1].translation.length() + j[h + 2].translation.length() - 0.003;
            let side = (feet[i] - root - hip).with_y(0.);
            let height = (reach * reach - side.length_squared()).max(0.).sqrt();
            root.y = root.y.min(feet[i].y + height - hip.y);
        }
        j[PELVIS].translation = root;
        for (i, h) in HIPS.into_iter().enumerate() {
            let sole = pelvis.inverse() * (feet[i] - root);
            limb(
                j,
                h,
                sole,
                Vec3::new(if i == 0 { -0.17 } else { 0.17 }, 0., 1.),
                pelvis.inverse() * ry(m.heading[i]),
            );
        }
    } else if m.leap > 0. {
        for (i, h) in HIPS.into_iter().enumerate() {
            let curl = if i == 0 { 1.06 } else { 0.54 };
            j[h].rotation = rx(-curl * m.leap);
            j[h + 1].rotation = rx((curl + 0.31) * m.leap);
            j[h + 2].rotation = rx(0.13 * m.leap);
        }
    }
    let grips = ARMS.map(|h| j[h].translation + j[h + 1].translation + j[h + 2].translation);
    let center = (grips[0] + grips[1]) * 0.5;
    let lift = 0.26 * wind - 0.095 * hit + 0.14 * m.leap;
    let drive = Vec3::new(
        -0.075 * wind + 0.10 * hit,
        lift + 0.009 * breath,
        0.105 * hit - 0.07 * wind - 0.056 * m.recoil,
    ) * unit;
    let paired = m.giant || m.hunter;
    let mut target = grips;
    let mut wrist = [Quat::IDENTITY; 2];
    if m.seated {
        // Lift the upright axe with the right hand, closing the free fist
        // around the shaft as the body reaches the standing pose.
        let upright = [
            Vec3::new(-0.116, -0.017, 0.397),
            Vec3::new(0.396, 0.315, 0.500),
        ];
        let axis = (upright[1] - upright[0]).normalize();
        let lift = Quat::IDENTITY.slerp(Quat::from_rotation_arc(Vec3::Y, axis), m.rise);
        for i in 0..2 {
            target[i] = grips[i].lerp(upright[i] * unit, m.rise) + drive;
        }
        wrist.fill(lift);
    } else if paired {
        let rotation = rx(-0.32 * wind + 0.58 * hit) * rz(0.47 * wind - 0.48 * hit + 0.16 * m.leap);
        for i in 0..2 {
            target[i] = center + rotation * (grips[i] - center) + drive;
        }
        // Project a single rigid weapon translation into both arms' reach
        // spheres. Independent wrist clamps would pull the axe out of one fist.
        for _ in 0..4 {
            for (i, h) in ARMS.into_iter().enumerate() {
                let reach =
                    j[h + 1].translation.length() + j[h + 2].translation.length() - 0.002 * unit;
                let delta = target[i] - j[h].translation;
                let correction = delta.clamp_length_max(reach) - delta;
                target[0] += correction;
                target[1] += correction;
            }
        }
        wrist.fill(rotation);
    } else {
        // The sword arm rests on the pauldron in the authored glTF pose.
        // Leave that chain untouched until the attack begins. Move the fist
        // and blade together in chest space, with the elbow pointing out.
        let h = ARMS[0];
        let upper = j[h].rotation;
        let lower = upper * j[h + 1].rotation;
        let carry = j[h].translation + upper * j[h + 1].translation + lower * j[h + 2].translation;
        let ready = (wind + hit).min(1.);
        target[0] = carry.lerp(target[0] + drive, ready);
        let swing = ry(-0.38 * wind + 0.81 * hit) * rx(-0.54 * wind + 0.85 * hit);
        wrist[0] = (lower * j[h + 2].rotation).slerp(swing, ready);
        target[1] += Vec3::new(0.043 * wind, 0.13 * wind, -0.12 * hit);
    }
    for (i, h) in ARMS.into_iter().enumerate() {
        let sign = if i == 0 { -1. } else { 1. };
        let mut pole = Vec3::new(sign * (0.65 + 0.38 * wind), -0.96, -0.72);
        if !paired && i == 0 {
            if wind + hit == 0. {
                continue;
            }
            pole = Vec3::new(-0.34, -1., -0.12).lerp(pole, (wind + hit).min(1.));
        }
        limb(j, h, target[i], pole, wrist[i]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, sync::Arc};

    fn load(scene: &mut SceneManager, name: &str) -> u32 {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/thalassa");
        let bytes = fs::read(path.join(format!("{name}.glb"))).unwrap();
        let images = if matches!(name, "warden" | "warden-seated") {
            vec![fs::read(path.join("regalia.png")).unwrap()]
        } else {
            vec![]
        };
        let model = crate::gltf_loader::parse_model(&bytes, &[], &images).unwrap();
        scene.add_model(Arc::new(model)).unwrap()
    }
    #[test]
    fn rim_pose_ronin_counter_swings_and_loads_the_stance_leg() {
        let mut scene = SceneManager::default();
        for name in ["sentry", "sentry-far"] {
            let id = load(&mut scene, name);
            let mut wrists = [0.; 2];
            for i in [0, 1] {
                let mut m = Motion {
                    weight: 1.,
                    phase: i as f32 * 0.5,
                    ..Default::default()
                };
                pose(&mut scene, id, &m);
                let world = &scene.model(id).unwrap().pose.world_matrices;
                let at = |i: usize| world[i].w_axis.truncate();
                wrists[i] = at(15).z - at(13).z;
                let sign = if i == 0 { -1. } else { 1. };
                assert!((at(12).z - at(6).z) * sign > 0.48);
                assert!((at(10).z - at(4).z) * sign > 0.008);
                // mocap.mjs keeps the sword shoulder ten degrees forward.
                // Measure counter-rotation relative to that carry pose.
                let shoulder_line = at(13) - at(7);
                let unturned = Quat::from_rotation_y(-10_f32.to_radians()) * shoulder_line;
                assert!(unturned.z * sign < -0.01, "counter-swing {unturned:?}");
                m.phase += 0.24;
                pose(&mut scene, id, &m);
                let shift = scene.model(id).unwrap().pose.world_matrices[PELVIS]
                    .w_axis
                    .x;
                assert!(shift * sign > 0.01, "weight transfer {shift}");
            }
            assert!(wrists[0] - wrists[1] > 0.15, "free hand swing {wrists:?}");
        }
    }

    #[test]
    fn rim_pose_loop_and_sole_clearance() {
        let mut scene = SceneManager::default();
        for name in ["sentry", "sentry-far", "hunter", "hunter-far"] {
            let id = load(&mut scene, name);
            let hunter = name.starts_with("hunter");
            let asset = &scene.model(id).unwrap().asset;
            assert_eq!(asset.animations.len(), 2);
            let clip = &asset.animations[usize::from(hunter)];
            assert!((clip.duration * pace(hunter) - stride_length(hunter)).abs() < 0.0001);
            for channel in &clip.channels {
                let n = channel.components;
                assert_eq!(
                    channel.values[..n],
                    channel.values[channel.values.len() - n..]
                );
            }
            let mut clear = [0f32; 2];
            for k in 0..180 {
                let m = Motion {
                    weight: 1.,
                    phase: k as f32 / 180.,
                    hunter,
                    ..Default::default()
                };
                pose(&mut scene, id, &m);
                let world = &scene.model(id).unwrap().pose.world_matrices;
                for (i, h) in HIPS.into_iter().enumerate() {
                    let heights = [-0.081, 0.243]
                        .map(|z| world[h + 2].transform_point3(Vec3::new(0., -0.127, z)).y);
                    let sole = heights[0].min(heights[1]);
                    assert!(sole > -0.002, "{name} sole {sole} at {k}");
                    clear[i] = clear[i].max(sole);
                }
            }
            assert!(
                clear.into_iter().all(|h| h > 0.025),
                "{name} swing clearance {clear:?}"
            );
        }
    }

    #[test]
    fn rim_pose_cadence_survives_frame_boundaries_and_braking() {
        let world = World::new(vec![]).unwrap();
        for hz in [30, 60, 90, 120] {
            let dt = 1. / hz as f32;
            let mut walk = Stride::default();
            let mut root = Vec3::ZERO;
            for _ in 0..hz * 2 {
                let to = root + Vec3::Z * (pace(false) * dt);
                walk.step(&world, root, to, Vec3::Z * 30., dt, false);
                root = to;
            }
            assert!((walk.phase - (pace(false) * 2. / stride_length(false)).fract()).abs() < 0.001);
            let final_phase = walk.phase;
            for _ in 0..hz / 2 {
                walk.step(&world, root, root, Vec3::Z * 30., dt, false);
                assert_eq!(walk.phase, final_phase);
            }
            assert_eq!(walk.moving, 0.);
        }
    }

    #[test]
    fn rim_pose_contact_samples_the_forward_heel() {
        let world = World::new(vec![serde_json::from_value(serde_json::json!({
            "bounds":{"minX":-2,"maxX":2,"minY":-1,"maxY":0.08,"minZ":0.22,"maxZ":1},
            "planes":[{"x":1,"y":0,"z":0,"d":2},{"x":-1,"y":0,"z":0,"d":2},
              {"x":0,"y":1,"z":0,"d":0.08},{"x":0,"y":-1,"z":0,"d":1},
              {"x":0,"y":0,"z":1,"d":1},{"x":0,"y":0,"z":-1,"d":-0.22}]
        }))
        .unwrap()])
        .unwrap();
        let mut scene = SceneManager::default();
        let id = load(&mut scene, "sentry");
        let m = Motion {
            weight: 1.,
            terrain: Some((&world, Vec3::ZERO, Quat::IDENTITY)),
            ..Default::default()
        };
        pose(&mut scene, id, &m);
        let heel = scene.model(id).unwrap().pose.world_matrices[6]
            .transform_point3(Vec3::new(0., -0.127, -0.081));
        assert!(heel.z > 0.22 && (heel.y - 0.08).abs() < 0.002, "{heel:?}");
    }

    #[test]
    fn rim_pose_planted_toe_holds_while_turning() {
        let mut scene = SceneManager::default();
        let id = load(&mut scene, "sentry");
        let world = World::new(vec![]).unwrap();
        let mut walk = Stride::default();
        let mut previous = [Vec3::ZERO; 2];
        for frame in 0..70 {
            let (yaw, state) = walk.step(
                &world,
                Vec3::ZERO,
                Vec3::ZERO,
                Quat::from_rotation_y((frame as f32 * 0.04).min(1.57)) * Vec3::Z,
                1. / 60.,
                false,
            );
            pose(&mut scene, id, &state);
            let model = scene.model(id).unwrap();
            let toes = HIPS.map(|h| {
                Quat::from_rotation_y(yaw)
                    * model.pose.world_matrices[h + 2]
                        .transform_point3(Vec3::new(0., -0.127, 0.243))
            });
            if frame > 0 {
                assert!(
                    toes[0]
                        .distance(previous[0])
                        .min(toes[1].distance(previous[1]))
                        < 0.001
                );
            }
            previous = toes;
        }
    }

    #[test]
    fn rim_pose_hunter_brakes_without_dropping_the_pelvis() {
        let mut scene = SceneManager::default();
        let id = load(&mut scene, "hunter");
        let world = World::new(vec![]).unwrap();
        for distance in [7.2, 7.45, 7.7, 7.95] {
            let mut walk = Stride::default();
            let mut root = Vec3::ZERO;
            let target = Vec3::Z * distance;
            let dt = 1. / 30.;
            for _ in 0..82 {
                let to = root
                    + Vec3::Z
                        * (pace(true) * dt).min((target.z - root.z - super::super::MELEE).max(0.));
                let (_, state) = walk.step(&world, root, to, target, dt, true);
                pose(&mut scene, id, &state);
                let hip = scene.model(id).unwrap().pose.world_matrices[PELVIS]
                    .w_axis
                    .y;
                assert!(hip > 0.765, "pelvis height {hip} at {to:?}");
                root = to;
            }
        }
    }

    #[test]
    fn rim_pose_steps_plant_feet_and_return_to_stance() {
        let mut scene = SceneManager::default();
        let world = World::new(vec![]).unwrap();
        for hunter in [false, true] {
            let id = load(&mut scene, if hunter { "hunter" } else { "sentry" });
            for hz in [30, 90] {
                let mut walk = Stride::default();
                let mut root = Vec3::ZERO;
                let mut lift = [0f32; 2];
                let mut last = [Vec3::ZERO; 2];
                for frame in 0..hz * 2 {
                    let dt = 1. / hz as f32;
                    let to = root + Vec3::Z * dt * if frame > hz { 0. } else { pace(hunter) };
                    let (_, state) = walk.step(&world, root, to, Vec3::Z * 30., dt, hunter);
                    pose(&mut scene, id, &state);
                    if to != root {
                        walk.remember(&scene, id, to, 0.);
                    }
                    let model = scene.model(id).unwrap();
                    assert!(model.last_error.is_none());
                    let feet =
                        HIPS.map(|h| to + model.pose.world_matrices[h + 2].w_axis.truncate());
                    for i in 0..2 {
                        let phase = (state.phase + 1. - i as f32 * 0.5).fract();
                        let flat = if hunter { 0.045..0.15 } else { 0.12..0.35 };
                        if state.weight == 1. && frame < hz && flat.contains(&phase) {
                            let slip = feet[i].distance(last[i]);
                            assert!(slip < 0.014, "{hunter} stance drift {frame} {slip}");
                        }
                        if state.support == Some(i) {
                            assert!(
                                (feet[i] - last[i]).with_y(0.).length() < 0.002,
                                "slipped while braking"
                            );
                        }
                        if state.weight == 0. {
                            assert!(feet[i].distance(to + state.feet.unwrap()[i]) < 0.001);
                        }
                        lift[i] = lift[i].max(feet[i].y - 0.127);
                    }
                    last = feet;
                    root = to;
                }
                assert!(lift.into_iter().all(|h| h > 0.11));
                assert!(last.into_iter().all(|p| (p.y - 0.127).abs() < 0.001));
            }
        }
    }

    #[test]
    fn rim_pose_throne_takeoff_matches_the_standing_skeleton() {
        let mut scene = SceneManager::default();
        let throne = load(&mut scene, "warden-seated");
        let upright = load(&mut scene, "warden");
        let mut state = Motion {
            giant: true,
            seated: true,
            ..Motion::default()
        };
        let mut previous = None;
        for i in 0..=32 {
            state.rise = smooth(i as f32 / 32.);
            pose(&mut scene, throne, &state);
            let root = scene.model(throne).unwrap().pose.world_matrices[PELVIS]
                .w_axis
                .truncate();
            if let Some(last) = previous {
                assert!(root.distance(last) < 0.08);
            }
            previous = Some(root);
        }
        state.seated = false;
        pose(&mut scene, upright, &state);
        for index in [PELVIS, CHEST, 6, 12, 9, 15] {
            let at = |id| {
                scene.model(id).unwrap().pose.world_matrices[index]
                    .w_axis
                    .truncate()
            };
            assert!(
                at(throne).distance(at(upright)) < 0.015,
                "takeoff joint {index}: {:?} vs {:?}",
                at(throne),
                at(upright)
            );
        }
    }

    #[test]
    fn rim_pose_axe_stays_in_both_hands_and_invalid_pose_is_atomic() {
        let mut scene = SceneManager::default();
        for name in [
            "hunter",
            "hunter-far",
            "warden",
            "warden-far",
            "warden-seated",
        ] {
            let id = load(&mut scene, name);
            let bind = &scene.model(id).unwrap().pose.world_matrices;
            let grip = bind[15].inverse() * bind[9];
            let mut initial = None;
            let mut travel = 0f32;
            for k in 0..40 {
                let mut state = Motion {
                    hunter: name.starts_with("hunter"),
                    giant: name.starts_with("warden"),
                    seated: name.ends_with("seated"),
                    ..Motion::default()
                };
                if !state.seated {
                    state.strike(k as f32 / 30., 0.76);
                }
                pose(&mut scene, id, &state);
                let model = scene.model(id).unwrap();
                assert!(model.revision > 1 && model.last_error.is_none());
                let world = &model.pose.world_matrices;
                let hand = world[15].w_axis.truncate();
                travel = travel.max(hand.distance(*initial.get_or_insert(hand)));
                assert!(
                    (world[15] * grip).abs_diff_eq(world[9], 0.002),
                    "{name} frame {k}"
                );
            }
            if !name.ends_with("seated") {
                assert!(travel > 0.18);
            }
            let model = scene.model(id).unwrap();
            let revision = model.revision;
            let mut bad = model.pose.local_trs.clone();
            bad[7].translation.y = f32::NAN;
            scene.pose_model(id, &bad);
            assert_eq!(scene.model(id).unwrap().revision, revision);
            assert!(scene.model(id).unwrap().last_error.is_some());
        }
    }
}
