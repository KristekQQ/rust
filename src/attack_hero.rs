//! Third-person presentation of the small duel fighter. Pose targets are in
//! metres in the fighter's +Z-forward frame. Combat uses the rendered blades.
use super::smooth;
use crate::{gltf_model::NodeTrs, scene::SceneManager, two_bone::limb};
use glam::{EulerRot, Mat3, Quat, Vec3};

const PELVIS: usize = 1;
const CHEST: usize = 2;
const HEAD: usize = 3;
const LEGS: [usize; 2] = [4, 10];
const ARMS: [usize; 2] = [7, 13];
const BLADE_TIPS: [Vec3; 2] = [Vec3::new(-0.059, 0., -1.038), Vec3::new(0., 0., -1.052)];
pub(super) const SCALE: f32 = 0.20;
const BLADE_SCALE: f32 = 0.9 * SCALE;

// The shoulder receives the impulse first. The chin follows and the ribs
// close over the wound before the fighter regains the guard.
#[derive(Clone, Copy, Default)]
struct Recoil {
    side: f32,
    kick: f32,
    fold: f32,
    chin: f32,
    brace: f32,
}
fn pulse(t: f32, start: f32, peak: f32, end: f32) -> f32 {
    smooth((t - start) / (peak - start)) * (1. - smooth((t - peak) / (end - peak)))
}
impl Recoil {
    fn sample(age: f32, side: f32, force: f32) -> Self {
        Self {
            side,
            kick: force * pulse(age, 0., 0.042, 0.135),
            fold: force * pulse(age, 0.024, 0.132, 0.366),
            chin: force * pulse(age, 0.043, 0.145, 0.31),
            brace: force * pulse(age, 0.012, 0.09, 0.31),
        }
    }
}

pub(super) struct Hero {
    // Timestamp, impact side in body space, intensity.
    pub(super) wound: Option<(f32, f32, f32)>,
    // At real blade contact stop steering toward a retreating target.
    pub(super) contact: Option<(f32, Vec3)>,
    pub(super) landing: Option<f32>,
    pub(super) support_y: f32,
    pub(super) release: Option<(f32, [Option<Vec3>; 2])>,
    actor: u32,
    blades: [u32; 2],
    rest: [NodeTrs; super::N],
    pub(super) offsets: [Vec3; 19],
}

impl Hero {
    pub(super) fn set_dye(&self, scene: &mut SceneManager, color: Option<[u8; 3]>) {
        let dye = color.map(|rgb| rgb.map(|c| (c as f32 / 255.).powf(2.2)));
        scene.set_unlit_red_dye(self.actor, dye);
    }

    pub(super) fn blade_id(&self, hand: usize) -> u32 {
        self.blades[hand]
    }

    pub(super) fn shift(&self, scene: &mut SceneManager, feet: Vec3, blades: [(Vec3, Vec3); 2]) {
        scene.set_object_position(self.actor, feet);
        for (id, (grip, _)) in self.blades.into_iter().zip(blades) {
            scene.set_object_position(id, grip);
        }
    }
    pub(super) fn bind(scene: &SceneManager, actor: u32, blades: [u32; 2]) -> Result<Self, String> {
        let model = scene.model(actor).ok_or("Duelist model does not exist")?;
        let nodes = &model.asset.nodes;
        if nodes.len() != super::N
            || nodes.iter().skip(1).zip(super::NAMES).any(|(node, name)| {
                node.name
                    .as_deref()
                    .and_then(|name| name.strip_prefix("Thalassa."))
                    != Some(name)
            })
        {
            return Err("Duelist model needs the Thalassa skeleton".into());
        }
        if blades[0] == blades[1]
            || blades
                .iter()
                .any(|&id| id == actor || scene.model(id).is_none())
        {
            return Err("Duelist needs two separate blade models".into());
        }
        Ok(Self {
            wound: None,
            contact: None,
            landing: None,
            support_y: 0.,
            release: None,
            actor,
            blades,
            rest: std::array::from_fn(|i| nodes[i].trs),
            offsets: [Vec3::ZERO; 19],
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn pose(
        &mut self,
        scene: &mut SceneManager,
        feet: Vec3,
        yaw: f32,
        velocity: Vec3,
        stride: f32,
        anchors: [Option<Vec3>; 2],
        shots: [Option<Vec3>; 2],
        floor_pull: bool,
        tug: f32,
        swing: Option<(usize, f32)>,
        pass_direction: Option<Vec3>,
        now: f32,
        dead: f32,
    ) -> [(Vec3, Vec3); 2] {
        let facing = Quat::from_rotation_y(yaw);
        let local_velocity = facing.inverse() * velocity;
        let lateral = local_velocity.with_y(0.);
        let speed = (lateral.length() / 4.).clamp(0., 1.);
        let airborne = if floor_pull {
            0.
        } else if anchors.iter().any(Option::is_some) {
            1.
        } else {
            (velocity.y.abs() / 4.).clamp(0., 1.)
        };
        let running = speed * (1. - airborne);
        let travel = lateral.normalize_or_zero();
        let fall = super::smooth(dead);
        let recoil = self
            .wound
            .map_or_else(Recoil::default, |(at, side, power)| {
                Recoil::sample(now - at, side, power * (1. - fall))
            });
        // A brief give in the weapon arm against resistance. Animation time
        // catches up on the follow-through, leaving the combat clock alone.
        let mut direction = pass_direction;
        let swing = swing.map(|(hand, phase)| {
            if let Some((at, line)) = self.contact {
                let elapsed = now - at;
                if (0. ..0.36).contains(&elapsed) {
                    direction = Some(line);
                    // Monotonic easing: the weapon yields for about 35 ms
                    // without ever travelling backwards through the victim.
                    let brake = 0.021
                        * (1. - (1. - elapsed / 0.04).max(0.).powi(2))
                        * smooth((1. - phase) / 0.28);
                    return (hand, phase - brake);
                }
            }
            (hand, phase)
        });
        let (arm, t) = swing.map_or((0., 0.), |(hand, t)| (if hand == 0 { -1. } else { 1. }, t));
        let load = pulse(t, 0., 0.275, 0.485);
        let drive = pulse(t, 0.285, 0.575, 0.945);
        let through = pulse(t, 0.46, 0.716, 1.);
        let wind = arm * load;
        let hips = arm * (0.245 * pulse(t, 0., 0.212, 0.437) - 0.25 * pulse(t, 0.25, 0.505, 0.93));
        let twist = 0.52 * wind - arm * 0.52 * pulse(t, 0.354, 0.635, 0.964);
        let stagger = recoil.kick;
        let fold = recoil.fold;
        let settle = self
            .landing
            .map_or(0., |at| pulse(now - at, 0., 0.095, 0.48));
        let side = recoil.side;
        let mut joints = self.rest;
        let pelvis = &mut joints[PELVIS];
        pelvis.translation.y += -0.035 + running * (0.023 * (stride * 2.).cos() - 0.032)
            - 0.08 * airborne
            - 0.56 * fall
            - 0.071 * load
            - 0.041 * through
            - 0.205 * settle
            - 0.134 * fold;
        pelvis.translation.x +=
            0.055 * wind - 0.052 * arm * drive - side * (0.035 * stagger + 0.078 * fold);
        pelvis.translation.z += -0.063 * load + 0.087 * drive - 0.065 * stagger;
        pelvis.rotation = Quat::from_euler(
            EulerRot::YXZ,
            0.11 * stride.sin() * running + hips + 0.11 * side * fold,
            0.22 * travel.z * running - 0.17 * stagger + 0.14 * fold + 0.11 * drive - 0.34 * fall,
            -0.19 * travel.x * running + side * (0.18 * stagger - 0.115 * fold) - 0.091 * wind
                + 1.19 * fall,
        );
        let pelvis_pos = pelvis.translation;
        let pelvis_rot = pelvis.rotation;
        let chest = &mut joints[CHEST];
        let chest_pos = pelvis_pos + pelvis_rot * chest.translation;
        chest.rotation = Quat::from_euler(
            EulerRot::YXZ,
            twist + side * (0.44 * stagger - 0.3 * fold),
            -0.09 * airborne - 0.19 * load + 0.29 * drive + 0.108 * through - 0.34 * stagger
                + 0.53 * fold
                + 0.56 * settle,
            0.18 * wind - 0.24 * arm * through
                + side * (0.24 * stagger - 0.29 * fold)
                + 0.25 * fall,
        );
        let chest_rot = pelvis_rot * chest.rotation;
        joints[HEAD].rotation = chest_rot.inverse()
            * Quat::from_euler(
                EulerRot::YXZ,
                0.16 * twist - 0.19 * side * recoil.chin,
                -0.10 * airborne - 0.19 * stagger + 0.81 * recoil.chin + 0.16 * through,
                -0.22 * side * recoil.chin - 0.10 * arm * drive + 1.2 * fall,
            );
        let blades = std::array::from_fn(|side| {
            let sign = if side == 0 { -1. } else { 1. };
            let (step, support) = (stride + side as f32 * std::f32::consts::PI).sin_cos();
            let leg = LEGS[side];
            let boot = Vec3::new(sign * 0.185, 0.119, -sign * 0.08)
                + travel * (step * 0.39 * running)
                + Vec3::Y * support.max(0.).powi(2) * 0.24 * running;
            // Tuck the opposite knee as the elbow rises. Let the rear boot
            // lag behind the hip turn before the legs scissor back through.
            let lead = sign * arm;
            let knee = if sign * recoil.side > 0. {
                recoil.brace
            } else {
                0.
            };
            let scissor = lead * (0.38 * load + 0.21 * drive - 0.32 * through);
            let tucked = Vec3::new(
                sign * (0.27 + 0.10 * drive + 0.11 * stagger),
                0.36 - sign * 0.11 - scissor * 0.46 + 0.26 * knee,
                -0.32 - sign * 0.14 - scissor + 0.44 * knee - 0.18 * stagger,
            );
            let ankle = pelvis_rot.inverse()
                * (boot.lerp(
                    tucked,
                    airborne.max(smooth((feet.y - self.support_y) / 0.42)),
                ) - pelvis_pos);
            let down = Vec3::new(sign * 0.26, -0.53, 0.23 + sign * 0.34);
            limb(
                &mut joints,
                leg,
                ankle.lerp(down, fall),
                Vec3::new(sign * 0.24, 0., 1.),
                Quat::from_rotation_x((-0.42 * support * running + 0.64 * airborne) * (1. - fall)),
            );

            let arm = ARMS[side];
            let shoulder = chest_pos + chest_rot * joints[arm].translation;
            let grip = Vec3::new(
                sign * 0.45,
                1.14 - 0.15 * step * running,
                0.35 - step * running * 0.27,
            );
            let aim = Vec3::new(sign * 0.39, 0.23 - step * running * 0.42, 0.9);
            let released = self.release.and_then(|(at, hooks)| {
                let age = now - at;
                hooks[side]
                    .filter(|_| (0. ..0.16).contains(&age))
                    .map(|anchor| (anchor, smooth(age / 0.16)))
            });
            let striking = lead > 0.;
            let (grip, aim) = if let Some((_, phase)) = swing.filter(|&(hand, _)| hand == side) {
                let (grip, aim) = slash(sign, phase, grip, aim);
                if let Some(world) = direction {
                    // Lean the sweep into the fleeting target without extending
                    // the arm or the blade. Blend back before picking up a hook.
                    let d = facing.inverse() * world;
                    let turn = Quat::from_rotation_arc(Vec3::Z, d.normalize_or(Vec3::Z));
                    let weight =
                        super::smooth(phase / 0.43) * (1. - super::smooth((phase - 0.64) / 0.31));
                    let tilt = Quat::IDENTITY.slerp(turn, weight);
                    // The slash is authored in the chest plane. Rotate its
                    // contact pose into the aim line, keeping the arc on
                    // either side and leaving limb reach to the IK solver.
                    let centre =
                        smooth((phase - 0.38) / 0.145) * (1. - smooth((phase - 0.535) / 0.104));
                    let axis = d.normalize_or(Vec3::Z);
                    let offset = grip - shoulder;
                    (
                        shoulder + (tilt * offset).lerp(axis * offset.length(), 0.78 * centre),
                        (tilt * aim).lerp(axis, 0.56 * centre),
                    )
                } else {
                    (grip, aim)
                }
            } else if let Some(anchor) = anchors[side].or(shots[side]).or(released.map(|v| v.0)) {
                // Point the firing wrist at its own projectile. Only the
                // latched wrist may reel, even during a two-hand transfer.
                let tug = if anchors[side].is_some() { tug } else { 0. };
                let ray =
                    (facing.inverse() * (anchor - feet) / SCALE - shoulder).normalize_or_zero();
                // Draw the elbow down and back, then reach again before release.
                // Reel with a bent elbow and clear the cutting arc with
                // the other blade. The chain is still solved from this wrist.
                let brace = if anchors[side].is_some() || released.is_some() {
                    0.67 * load + 0.98 * drive + 0.70 * through
                } else {
                    0.
                };
                let brace = brace.min(1.);
                let hold = shoulder
                    + ray * (0.56 - 0.33 * tug - 0.18 * brace)
                    + Vec3::new(sign * 0.075, -0.082, -0.035) * tug
                    + Vec3::new(sign * 0.155, -0.205, -0.04) * brace;
                let low = ray
                    .lerp(aim, 0.18 + 0.31 * tug)
                    .lerp(Vec3::new(sign * 0.46, -0.93, 0.29), brace);
                if let Some((_, t)) = released {
                    (
                        hold.lerp(grip + Vec3::new(sign * 0.08, 0.26, 0.) * airborne, t),
                        low.lerp(aim, t),
                    )
                } else {
                    (hold, low)
                }
            } else {
                let on_hit_side = sign * recoil.side > 0.;
                let protect = if on_hit_side {
                    Vec3::new(sign * 0.17, 1.08, 0.26)
                } else {
                    Vec3::new(-sign * 0.16, 1.44, 0.35)
                };
                let guard = if on_hit_side {
                    Vec3::new(sign * 0.76, -0.84, 0.25)
                } else {
                    Vec3::new(-sign * 0.69, 0.84, 0.32)
                };
                let balance = load + 0.75 * drive;
                (
                    (grip
                        + Vec3::new(
                            sign * (0.08 * airborne + 0.17 * balance),
                            0.26 * airborne - 0.17 * balance,
                            -0.29 * stagger - 0.36 * drive,
                        ))
                    .lerp(protect, recoil.brace),
                    (aim + Vec3::new(sign * balance * 0.64, -0.68 * drive, -0.49 * drive))
                        .lerp(guard, recoil.brace),
                )
            };
            let grip = (chest_rot.inverse() * (grip - chest_pos))
                .lerp(Vec3::new(sign * 0.53, -0.62, 0.08), fall);
            limb(
                &mut joints,
                arm,
                grip,
                Vec3::new(
                    sign * 0.6,
                    -0.9 + if striking { 0.96 * load } else { 0. },
                    -0.28,
                ),
                Quat::IDENTITY,
            );
            let upper = joints[arm].rotation;
            let lower = upper * joints[arm + 1].rotation;
            let elbow = shoulder + chest_rot * (upper * joints[arm + 1].translation);
            let hand = elbow + chest_rot * (lower * joints[arm + 2].translation);
            let aim = aim.lerp(chest_rot * Vec3::new(sign * 0.65, -0.2, 0.15), fall);
            let back = -aim.try_normalize().unwrap_or(Vec3::Z);
            let forearm = elbow - hand;
            let up_hint = Vec3::Y * 0.075 - forearm;
            let up = (up_hint - back * back.dot(up_hint))
                .try_normalize()
                .unwrap_or_else(|| back.any_orthonormal_vector());
            let rot = facing * Quat::from_mat3(&Mat3::from_cols(up.cross(back), up, back));
            let grip = feet + facing * hand * SCALE;
            let tip = grip + rot * (BLADE_TIPS[side] * BLADE_SCALE);
            let (y, x, z) = rot.to_euler(EulerRot::YXZ);
            scene.set_object_transform(
                self.blades[side],
                grip,
                Vec3::new(x, y, z),
                Vec3::splat(BLADE_SCALE),
            );
            (grip, tip)
        });
        scene.set_object_transform(self.actor, feet, Vec3::Y * yaw, Vec3::splat(SCALE));
        let mut positions = [Vec3::ZERO; super::N];
        let mut rotations = [facing; super::N];
        for (i, parent) in super::PARENTS.into_iter().enumerate() {
            let n = i + 1;
            positions[n] = positions[parent] + rotations[parent] * joints[n].translation * SCALE;
            rotations[n] = rotations[parent] * joints[n].rotation;
        }
        self.offsets = super::body_points(positions, rotations, SCALE);
        scene.pose_model(self.actor, &joints);
        blades
    }
}

fn slash(sign: f32, phase: f32, ready: Vec3, aim: Vec3) -> (Vec3, Vec3) {
    let wind = Vec3::new(sign * 0.64, 1.755, -0.16);
    let contact = Vec3::new(sign * 0.08, 1.33, 0.68);
    let full = Vec3::new(-sign * 0.385, 0.85, 0.295);
    let sweep = |angle, y| Quat::from_rotation_y(sign * angle) * Vec3::new(0., y, 1.);
    let raised = sweep(1.94, 1.38);
    let forward = sweep(-0.16, -0.12);
    let crossed = sweep(-1.72, -0.73);
    match phase {
        t if t < 0.31 => {
            let w = super::smooth(t / 0.31);
            (ready.lerp(wind, w), aim.lerp(raised, w))
        }
        t if t < 0.55 => {
            let w = ((t - 0.31) / 0.24).clamp(0., 1.);
            (wind.lerp(contact, w * w), raised.lerp(forward, w * w))
        }
        t if t < 0.73 => {
            let w = 1. - (1. - (t - 0.55) / 0.18).powi(2);
            (contact.lerp(full, w), forward.lerp(crossed, w))
        }
        t => {
            let w = super::smooth((t - 0.73) / 0.27);
            (full.lerp(ready, w), crossed.lerp(aim, w))
        }
    }
}
