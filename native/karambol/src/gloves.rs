//! Articulated billiards gloves for optical hands and controller cue grips.
use super::{Mesh, BRASS, HIDE};
#[cfg(target_arch = "wasm32")]
use super::{CLOTH, Z};
#[cfg(target_arch = "wasm32")]
use crate::game::HALF;
#[cfg(not(target_arch = "wasm32"))]
use crate::hands::Pair;
#[cfg(target_arch = "wasm32")]
type Pair = [Option<[Option<Vec3>; 26]>; 2];
use glam::{vec3, EulerRot, Mat4, Quat, Vec3};
use webgpu_wasm::scene::SceneManager;

const LINKS: [(usize, usize); 20] = [
    (1, 2),
    (2, 3),
    (3, 4),
    (4, 5),
    (7, 8),
    (8, 9),
    (9, 10),
    (12, 13),
    (13, 14),
    (14, 15),
    (17, 18),
    (18, 19),
    (19, 20),
    (22, 23),
    (23, 24),
    (24, 25),
    (1, 7),
    (1, 12),
    (1, 17),
    (1, 22),
];

// Joint offsets in metres, in OpenXR order: palm, wrist, thumb, index,
// middle, ring, little. +X is right and +Z is toward the cue tip.
const BRIDGE: [Vec3; 26] = [
    vec3(-0.051, -0.003, -0.045),
    vec3(-0.053, 0.008, -0.084),
    vec3(-0.031, -0.004, -0.052),
    vec3(-0.002, -0.008, -0.038),
    vec3(0.016, -0.013, -0.015),
    vec3(0.015, 0.001, 0.005),
    vec3(-0.038, -0.010, -0.052),
    vec3(-0.031, -0.014, -0.016),
    vec3(-0.017, -0.002, 0.009),
    vec3(-0.022, -0.023, 0.033),
    vec3(-0.031, -0.032, 0.053),
    vec3(-0.051, -0.010, -0.050),
    vec3(-0.051, -0.016, -0.014),
    vec3(-0.052, -0.025, 0.018),
    vec3(-0.056, -0.032, 0.044),
    vec3(-0.062, -0.034, 0.061),
    vec3(-0.063, -0.011, -0.053),
    vec3(-0.069, -0.018, -0.020),
    vec3(-0.079, -0.026, 0.007),
    vec3(-0.090, -0.033, 0.029),
    vec3(-0.099, -0.034, 0.042),
    vec3(-0.073, -0.012, -0.059),
    vec3(-0.083, -0.019, -0.030),
    vec3(-0.100, -0.027, -0.008),
    vec3(-0.113, -0.032, 0.006),
    vec3(-0.125, -0.033, 0.014),
];

const REAR_GRIP: [Vec3; 26] = [
    vec3(0.043, 0.026, -0.004),
    vec3(0.056, 0.062, -0.030),
    vec3(0.049, 0.040, 0.004),
    vec3(0.027, 0.032, 0.029),
    vec3(0.003, 0.029, 0.047),
    vec3(-0.018, 0.019, 0.050),
    vec3(0.044, 0.026, 0.022),
    vec3(0.032, -0.007, 0.036),
    vec3(0.022, -0.031, 0.037),
    vec3(-0.007, -0.036, 0.033),
    vec3(-0.025, -0.016, 0.030),
    vec3(0.047, 0.022, 0.009),
    vec3(0.034, -0.012, 0.014),
    vec3(0.022, -0.038, 0.012),
    vec3(-0.007, -0.038, 0.009),
    vec3(-0.026, -0.016, 0.006),
    vec3(0.048, 0.020, -0.010),
    vec3(0.033, -0.014, -0.008),
    vec3(0.019, -0.037, -0.010),
    vec3(-0.007, -0.035, -0.012),
    vec3(-0.023, -0.015, -0.014),
    vec3(0.050, 0.016, -0.025),
    vec3(0.031, -0.014, -0.029),
    vec3(0.016, -0.034, -0.031),
    vec3(-0.006, -0.033, -0.032),
    vec3(-0.021, -0.018, -0.032),
];

#[cfg(target_arch = "wasm32")]
fn above_cloth(mut joint: Vec3, clearance: f32) -> Vec3 {
    if joint.x.abs() <= HALF.x && (joint.z - Z).abs() <= HALF.y {
        joint.y = joint.y.max(CLOTH + clearance);
    }
    joint
}

#[cfg(target_arch = "wasm32")]
fn controller_joints(front: Vec3, rear: Vec3, axis: Vec3) -> Option<Pair> {
    let axis = axis.try_normalize()?;
    let right = axis.cross(Vec3::Y).try_normalize()?;
    let level = Vec3::Y.cross(right);
    let up = right.cross(axis);
    let mut bridge = BRIDGE.map(|p| Some(front + right * p.x + Vec3::Y * p.y + level * p.z));
    // Keep the thumb/index cradle aligned with the shaft. The other fingers
    // stay spread toward the felt even when the cue points steeply down.
    for i in [4, 5, 8] {
        let p = BRIDGE[i];
        bridge[i] = Some(front + right * p.x + up * p.y + axis * p.z);
    }
    for (i, joint) in bridge.iter_mut().enumerate() {
        let clearance = match i {
            1 => 0.030,
            7 | 12 | 17 | 22 => 0.023,
            _ => 0.013,
        };
        *joint = joint.map(|p| above_cloth(p, clearance));
    }
    let grip = REAR_GRIP.map(|p| {
        let joint = rear + right * p.x + up * p.y + axis * p.z;
        Some(above_cloth(joint, 0.012))
    });
    Some([Some(bridge), Some(grip)])
}

fn tracked_controller(side: usize, grip: Mat4, axis: Option<Vec3>) -> [Option<Vec3>; 26] {
    let origin = grip.w_axis.truncate();
    if let Some(forward) = axis.and_then(Vec3::try_normalize) {
        let right = forward
            .cross(Vec3::Y)
            .try_normalize()
            .or_else(|| forward.cross(grip.y_axis.truncate()).try_normalize())
            .unwrap_or(Vec3::X);
        let up = right.cross(forward);
        let shape = if side == 0 { BRIDGE } else { REAR_GRIP };
        shape.map(|p| Some(origin + right * p.x + up * p.y + forward * p.z))
    } else {
        let side_sign = if side == 0 { -1.0 } else { 1.0 };
        REAR_GRIP.map(|p| Some(grip.transform_point3(vec3(side_sign * p.x, p.y, -p.z))))
    }
}

fn arm_elbow(shoulder: Vec3, wrist: Vec3, outward: Vec3, back: Vec3) -> Vec3 {
    let reach = wrist - shoulder;
    let direction = reach.try_normalize().unwrap_or(-Vec3::Y);
    let pole = outward * 0.65 - Vec3::Y + back * 0.35;
    let bend = (pole - direction * pole.dot(direction)).normalize_or_zero();
    let distance = reach.length();
    // Keep an elbow bend near full extension without altering the tracked wrist.
    let upper = 0.30_f32.max(distance * 0.55 + 0.008);
    let forearm = 0.26_f32.max(distance * 0.45 + 0.008);
    let reach = distance.max((upper - forearm).abs() + 0.001);
    let along = (upper * upper - forearm * forearm + reach * reach) / (2.0 * reach);
    let height = (upper * upper - along * along).max(0.0).sqrt();
    shoulder + direction * along + bend * height
}

fn piece(sc: &mut SceneManager, tip: bool, cuff: bool) -> Result<u32, String> {
    let mut m = Mesh::default();
    let leather = if tip {
        vec3(0.52, 0.31, 0.11)
    } else {
        vec3(0.032, 0.102, 0.105)
    };
    let band = if cuff { BRASS } else { leather };
    m.turned(
        Vec3::ZERO,
        &[
            (-1., 0.24, leather),
            (-0.88, 0.77, leather),
            (-0.62, 0.98, leather),
            (-0.3, 1., band),
            (0.37, 0.98, leather),
            (0.71, 0.91, leather),
            (0.92, 0.65, leather),
            (1., 0.23, leather),
        ],
        10,
    );
    let id = m.add(sc, true, false)?;
    sc.set_emission(id, 0.26);
    sc.set_object_position(id, HIDE);
    Ok(id)
}
pub struct Gloves {
    links: [[u32; LINKS.len()]; 2],
    cuffs: [u32; 2],
    palms: [u32; 2],
    sleeves: [[u32; 2]; 2],
    visible: bool,
}
impl Gloves {
    pub fn new(sc: &mut SceneManager) -> Result<Self, String> {
        let mut links = [[0; LINKS.len()]; 2];
        for ids in &mut links {
            for (id, (_, b)) in ids.iter_mut().zip(LINKS) {
                *id = piece(sc, b == 5 || b == 10, false)?;
            }
        }
        Ok(Self {
            links,
            cuffs: [piece(sc, false, true)?, piece(sc, false, true)?],
            palms: [piece(sc, false, false)?, piece(sc, false, false)?],
            sleeves: [
                [piece(sc, false, false)?, piece(sc, false, false)?],
                [piece(sc, false, false)?, piece(sc, false, false)?],
            ],
            visible: false,
        })
    }
    pub fn hide(&mut self, sc: &mut SceneManager) {
        if self.visible {
            for id in self
                .links
                .iter()
                .flatten()
                .chain(&self.cuffs)
                .chain(&self.palms)
                .chain(self.sleeves.iter().flatten())
            {
                sc.set_object_position(*id, HIDE);
            }
            self.visible = false;
        }
    }
    #[cfg(target_arch = "wasm32")]
    pub fn hold_controllers(&mut self, sc: &mut SceneManager, front: Vec3, rear: Vec3, axis: Vec3) {
        if let Some(pair) = controller_joints(front, rear, axis) {
            // These joints already sit on the rendered cue in world space.
            for id in self.sleeves.iter().flatten() {
                sc.set_object_position(*id, HIDE);
            }
            self.draw_hands(sc, &pair);
        } else {
            self.hide(sc);
        }
    }

    /// Renders the local player's hands and sleeves from world-space tracking.
    pub fn tracked(
        &mut self,
        sc: &mut SceneManager,
        head: Mat4,
        grips: [Option<Mat4>; 2],
        optical: Option<&Pair>,
        axis: Option<Vec3>,
    ) {
        let hands = std::array::from_fn(|side| {
            optical
                .and_then(|pair| pair[side])
                .or_else(|| grips[side].map(|grip| tracked_controller(side, grip, axis)))
        });
        self.draw_hands(sc, &hands);

        let head_right = head.x_axis.truncate();
        let right = vec3(head_right.x, 0.0, head_right.z)
            .try_normalize()
            .unwrap_or(Vec3::X);
        let back = right.cross(Vec3::Y);
        let torso = head.w_axis.truncate() - Vec3::Y * 0.29 + back * 0.07;
        for (side, (sleeves, joints)) in self.sleeves.iter().zip(hands).enumerate() {
            let Some(wrist) = joints.and_then(|joints| joints[1]) else {
                for id in sleeves {
                    sc.set_object_position(*id, HIDE);
                }
                continue;
            };
            let outward = if side == 0 { -right } else { right };
            let shoulder = torso + outward * 0.17;
            let elbow = arm_elbow(shoulder, wrist, outward, back);
            for (&id, (start, end, radius, overlap)) in sleeves.iter().zip([
                (shoulder, elbow, 0.055, 0.046),
                (elbow, wrist, 0.041, 0.037),
            ]) {
                let segment = end - start;
                let Some(direction) = segment.try_normalize() else {
                    sc.set_object_position(id, HIDE);
                    continue;
                };
                let rotation = Quat::from_rotation_arc(Vec3::Y, direction);
                let (y, x, z) = rotation.to_euler(EulerRot::YXZ);
                sc.set_object_transform(
                    id,
                    start + segment * 0.5,
                    vec3(x, y, z),
                    vec3(radius, segment.length() * 0.5 + overlap, radius),
                );
            }
        }
    }

    fn draw_hands(&mut self, sc: &mut SceneManager, pair: &Pair) {
        if pair.iter().all(Option::is_none) {
            self.hide(sc);
            return;
        }
        self.visible = true;
        for side in 0..2 {
            let joints = pair[side].as_ref();
            let palm = joints.and_then(|j| Some((j[1]?, j[7]?, j[12]?, j[22]?)));
            let palm_frame = palm.and_then(|(w, index, middle, little)| {
                let base = w;
                let axis = middle - w;
                let width = index - little;
                let y = axis.try_normalize()?;
                let z = width.cross(y).try_normalize()?;
                let x = y.cross(z);
                let rot = Quat::from_mat3(&glam::Mat3::from_cols(x, y, z));
                let (ry, rx, rz) = rot.to_euler(EulerRot::YXZ);
                Some((
                    base,
                    axis,
                    vec3(rx, ry, rz),
                    width.length().clamp(0.048, 0.095),
                ))
            });
            if let Some((base, axis, rot, width)) = palm_frame {
                sc.set_object_transform(
                    self.palms[side],
                    base + axis * 0.52,
                    rot,
                    vec3(width * 0.68, axis.length() * 0.61, 0.023),
                );
                sc.set_object_transform(
                    self.cuffs[side],
                    base - axis * 0.09,
                    rot,
                    vec3(width * 0.58, 0.026, 0.030),
                );
            } else {
                sc.set_object_position(self.palms[side], HIDE);
                sc.set_object_position(self.cuffs[side], HIDE);
            }
            for (&id, (a, b)) in self.links[side].iter().zip(LINKS) {
                let Some((pa, pb)) = joints.and_then(|j| j[a].zip(j[b])) else {
                    sc.set_object_position(id, HIDE);
                    continue;
                };
                let p = pa;
                let q = pb;
                let v = q - p;
                let len = v.length();
                if !(0.003..0.19).contains(&len) {
                    sc.set_object_position(id, HIDE);
                    continue;
                }
                let r = if a == 1 && b != 2 {
                    0.019
                } else if b <= 5 {
                    0.012
                } else if b > 20 {
                    0.008
                } else {
                    0.010
                };
                let rot = Quat::from_rotation_arc(Vec3::Y, v / len);
                let (y, x, z) = rot.to_euler(EulerRot::YXZ);
                sc.set_object_transform(
                    id,
                    (p + q) * 0.5,
                    vec3(x, y, z),
                    vec3(r, len * 0.5 + r * 0.8, r),
                );
            }
        }
    }
}
