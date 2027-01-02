//! One- and two-handed attacks. Coordinates are authored in metres for a 1.95 m fighter.
//! The caller owns root placement, rate, gameplay events and model lifetimes.
//! Sampling at an absolute time is deterministic, including weapon trails.
use crate::{
    gltf_model::NodeTrs,
    scene::{SceneManager, Transform},
    two_bone::limb,
};
use glam::{EulerRot, Mat3, Quat, Vec3};
use serde::Deserialize;

#[path = "attack_armor.rs"]
mod armor;
#[path = "attack_chain.rs"]
mod chain;
#[path = "attack_duel.rs"]
pub mod duel;
#[path = "attack_fx.rs"]
mod fx;
#[path = "attack_hero.rs"]
mod hero;
#[path = "attack_mukade.rs"]
mod mukade;
#[cfg(any(test, target_arch = "wasm32"))]
#[path = "attack_wire.rs"]
mod wire;
const NAMES: [&str; 15] = [
    "Pelvis",
    "Chest",
    "Head",
    "LeftHip",
    "LeftKnee",
    "LeftAnkle",
    "LeftShoulder",
    "LeftElbow",
    "LeftHand",
    "RightHip",
    "RightKnee",
    "RightAnkle",
    "RightShoulder",
    "RightElbow",
    "RightHand",
];
const ARMS: [usize; 2] = [7, 13];
const LEGS: [usize; 2] = [4, 10];
const N: usize = 16;
const PARENTS: [usize; 15] = [0, 1, 2, 1, 4, 5, 2, 7, 8, 1, 10, 11, 2, 13, 14];
fn body_points(joints: [Vec3; N], rotations: [Quat; N], scale: f32) -> [Vec3; 19] {
    let mut pts = [Vec3::ZERO; 19];
    pts[..N].copy_from_slice(&joints);
    pts[16] = joints[3] + rotations[3] * (Vec3::Y * 0.165 * scale);
    for (i, bone) in [6, 12].into_iter().enumerate() {
        pts[17 + i] = joints[bone] + rotations[bone] * (Vec3::new(0., -0.045, 0.158) * scale);
    }
    pts
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Weapon {
    DoubleAxe,
    HookAxe,
    Staff,
    Sword,
    Tachi,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase")]
enum StrikeKind {
    Slam,
    Slash,
    Thrust,
    Cast,
    Heal,
    Ward,
    Bolt,
    Nova,
    Meteor,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Strike {
    start: f32,
    at: f32,
    end: f32,
    kind: StrikeKind,
    strength: f32,
    #[serde(skip)]
    alignment: [f32; 2],
    #[serde(default)]
    points: u32,
    #[serde(default)]
    seconds: f32,
}
/// Reusable resource state for either a live combatant or a scrubbed example.
#[derive(Clone, Copy, Default, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Vitals {
    pub hp: u32,
    pub max_hp: u32,
    #[serde(default)]
    pub shield: u32,
    #[serde(default)]
    pub shield_left: f32,
}
impl Vitals {
    pub fn hit(&mut self, damage: u32) {
        let blocked = self.shield.min(damage);
        self.shield -= blocked;
        self.hp = self.hp.saturating_sub(damage - blocked);
    }
    pub fn tick(&mut self, dt: f32) {
        self.shield_left = (self.shield_left - dt.max(0.)).max(0.);
        if self.shield_left <= 0. {
            self.shield = 0;
        }
    }
}

/// The root and ankles use absolute positions, grips use chest space.
/// Angles in degrees are unwrapped, so a spin never takes a shortcut.
#[derive(Clone, Copy, Deserialize)]
#[serde(deny_unknown_fields)]
struct Key {
    t: f32,
    hip: [f32; 4],
    torso: [f32; 4],
    #[serde(skip)]
    neck: [f32; 2],
    /// Left wrist offset from the shoulder in chest space and IK weight.
    #[serde(skip)]
    free_hand: Option<(Vec3, f32)>,
    /// Left wrist relative to its shoulder for a single-handed cut.
    #[serde(default)]
    balance: [f32; 3],
    /// Spell palm in shoulder space, followed by release from the staff (0..1).
    #[serde(default)]
    gesture: [f32; 4],
    grip: [f32; 3],
    axis: [f32; 3],
    left: [f32; 4],
    right: [f32; 4],
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Clip {
    keys: Vec<Key>,
    strikes: Vec<Strike>,
    #[serde(skip)]
    weapon: Option<Weapon>,
    #[serde(default)]
    flight: Option<[f32; 3]>,
    #[serde(skip)]
    aim_down: f32,
    #[serde(skip)]
    tachi_step: Option<f32>,
}

fn curve<const N: usize>(
    a: [f32; N],
    b: [f32; N],
    c: [f32; N],
    d: [f32; N],
    t: f32,
    spans: [f32; 3],
) -> [f32; N] {
    // Limit tangents at extrema, retain speed through the release.
    let slope = |before: f32, after: f32| {
        if before * after > 0. {
            2. * before * after / (before + after)
        } else {
            0.
        }
    };
    let [p, h, q] = spans;
    std::array::from_fn(|i| {
        let v = (c[i] - b[i]) / h;
        let m = slope((b[i] - a[i]) / p, v);
        let n = slope(v, (d[i] - c[i]) / q);
        b[i] + (c[i] - b[i]) * t * t * (3. - 2. * t) + h * t * (1. - t) * ((1. - t) * m - t * n)
    })
}
impl Clip {
    fn check(&self) -> Result<(), String> {
        if self.keys.len() < 2
            || self.keys[0].t != 0.
            || !self.keys.windows(2).all(|p| p[1].t - p[0].t >= 0.001)
            || self.keys.iter().any(|k| k.left[1] < 0. || k.right[1] < 0.)
        {
            return Err(
                "Attack keys must start at zero and advance in seconds with nonnegative foot lift"
                    .into(),
            );
        }
        let end = self.keys.last().unwrap().t;
        if self.keys.iter().any(|k| {
            let [x, y, z, w] = k.gesture;
            !(0. ..=1.).contains(&w)
                || (w > 0.
                    && (!matches!(self.weapon, Some(Weapon::Staff))
                        || !(0.12..=0.73).contains(&Vec3::new(x, y, z).length())))
        }) {
            return Err("Invalid spell hand track".into());
        }
        if self
            .flight
            .is_some_and(|[a, b, h]| a < 0. || b <= a || b > end || h <= 0.)
        {
            return Err("Invalid leap interval".into());
        }
        if self.strikes.iter().any(|e| match e.kind {
            StrikeKind::Heal => e.points == 0,
            StrikeKind::Ward => e.points == 0 || e.seconds <= 0.,
            _ => false,
        }) {
            return Err("Missing spell amount or duration".into());
        }
        if self.strikes.is_empty()
            || self.strikes.iter().any(|s| {
                !(s.start >= 0.
                    && s.at > s.start
                    && s.end > s.at
                    && end >= s.end
                    && s.strength > 0.
                    && s.strength <= 4.)
            })
            || self.strikes.windows(2).any(|s| s[1].at <= s[0].at)
        {
            return Err("Invalid attack event window".into());
        }
        Ok(())
    }
    // Advance a live target over a half-open interval. Oversized timesteps
    // still apply each crossed marker once and only age the active barrier.
    pub fn advance(&self, state: &mut Vitals, from: f32, to: f32) {
        if to <= from {
            return;
        }
        let mut cursor = from;
        for hit in self.strikes.iter().filter(|s| s.at > from && s.at <= to) {
            state.tick(hit.at - cursor);
            cursor = hit.at;
            match hit.kind {
                StrikeKind::Heal => {
                    state.hp = state.hp.saturating_add(hit.points).min(state.max_hp)
                }
                StrikeKind::Ward => {
                    state.shield = hit.points;
                    state.shield_left = hit.seconds;
                }
                _ => {}
            }
        }
        state.tick(to - cursor);
    }
    fn at(&self, time: f32) -> Key {
        // The eyes find the destination, the weight transfers, then the
        // shoulders and weapon follow. The weapon clock stays on its hit key.
        let mut k = self.raw(time);
        let duration = self.keys.last().unwrap().t;
        let edge = smooth(time.min(duration - time) * 5.);
        let grounded = self.flight.map_or(1., |[start, end, height]| {
            if (start..=end).contains(&time) {
                let a = self.raw(start);
                let b = self.raw(end);
                let u = (time - start) / (end - start);
                let diff =
                    a.hip[1] * (1. - u) + b.hip[1] * u + 4. * height * u * (1. - u) - k.hip[1];
                k.hip[1] += diff;
                k.left[1] = (k.left[1] + diff).max(0.);
                k.right[1] = (k.right[1] + diff).max(0.);
                k.hip[2] = a.hip[2] + (b.hip[2] - a.hip[2]) * u;
                0.
            } else {
                ((time - start).abs().min((time - end).abs()) * 9.).clamp(0., 1.)
            }
        });
        // The hands lead the tip out of guard and brake before it settles.
        // Use absolute times so scrubbing, hit queries and trails agree. Ease
        // back to the authored swing clock through each contact, even in combos.
        let loose = self.strikes.iter().fold(edge, |weight, s| {
            weight * smooth(((time - s.at).abs() - 0.046) / 0.22)
        });
        // Pelvis lead, shoulder lead, gaze lead and distal lag, in seconds.
        let [pelvis, shoulder, gaze, lag] = match self.weapon {
            Some(Weapon::DoubleAxe | Weapon::HookAxe) => [0.092, 0.042, 0.135, 0.092],
            Some(Weapon::Sword) => [0.074, 0.036, 0.117, 0.063],
            Some(Weapon::Tachi) => [0.065, 0.024, 0.125, 0.048],
            _ => [0.042, 0.021, 0.082, 0.057],
        };
        let hips = self.raw(time + 0.057 * edge + (pelvis - 0.057) * loose);
        let lead = self.raw(time + 0.028 * edge + (shoulder - 0.028) * loose);
        let focus = self.raw(time + 0.097 * edge + (gaze - 0.097) * loose);
        let late = self.raw(time - 0.032 * edge - (lag - 0.032) * loose);
        let movement = grounded * edge;
        k.hip[0] += (hips.hip[0] - k.hip[0]) * movement * 0.68;
        k.hip[2] += (hips.hip[2] - k.hip[2]) * movement * 0.42;
        k.hip[3] += (hips.hip[3] - k.hip[3]) * 0.72;
        let support = (k.left[1] - k.right[1]).clamp(-0.15, 0.15);
        k.hip[0] += support * 0.235 * movement;
        k.torso[0] += (lead.torso[0] - k.torso[0]) * 0.48;
        k.torso[1] += (lead.torso[1] - k.torso[1]) * 0.82;
        k.torso[2] += support * 17. * movement;
        k.torso[3] = k.torso[1] + (focus.torso[3] - k.torso[1]).clamp(-68., 68.);
        let breath = (time * 3.48).sin() * edge;
        k.torso[0] += 1.04 * breath;
        k.grip[1] += 0.009 * breath;
        for i in 0..3 {
            k.grip[i] += (late.grip[i] - k.grip[i]) * (0.32 * loose);
            k.balance[i] += (late.balance[i] - k.balance[i]) * (0.76 * edge);
            let weight = if i == 2 { 0.65 } else { 0.72 * loose };
            k.axis[i] += (late.axis[i] - k.axis[i]) * weight;
        }
        k.neck[0] = (focus.torso[0] - k.torso[0]) * (0.14 * loose);
        k.neck[1] = (late.torso[2] - k.torso[2]) * (0.24 * edge);
        // A giant must bend to strike a human. Adjust in clip space so
        // skin, contact sampling and the historical ribbon stay together.
        if self.aim_down > 0. {
            let first = self.strikes[0];
            let end = self.strikes.last().unwrap().end;
            let f = ((time - first.start + 0.29) / 0.31)
                .min((end + 0.39 - time) / 0.39)
                .clamp(0., 1.);
            let weight = f * f * (3. - 2. * f) * self.aim_down;
            k.hip[1] -= 0.075 * weight;
            k.torso[0] += 15. * weight;
            k.grip[1] -= 0.051 * weight;
            k.axis[1] -= 9. * weight;
        }
        if let Some(step) = self.tachi_step {
            // Compress the lunge about the planted guard. Keep keyed
            // contacts fixed between pickups, even during a jumping cut.
            let rest = &self.keys[0];
            for (p, home) in [
                (&mut k.hip, rest.hip),
                (&mut k.left, rest.left),
                (&mut k.right, rest.right),
            ] {
                p[2] = home[2] + (p[2] - home[2]) * step;
            }
            let first = self.strikes[0];
            let end = self.strikes.last().unwrap().end;
            let load = smooth((time - first.start + 0.26) / 0.32)
                * smooth((end + 0.33 - time) / 0.33)
                * edge;
            k.grip[2] -= (1. - step) * 0.19 * load;
            let i = self.strikes.partition_point(|s| s.at < time);
            let a = self.strikes[i.saturating_sub(1)];
            let b = self.strikes[i.min(self.strikes.len() - 1)];
            let u = smooth((time - a.at) / (b.at - a.at).max(0.001));
            for j in 0..2 {
                k.axis[j] += load * (a.alignment[j] + u * (b.alignment[j] - a.alignment[j]));
            }
            // Do not chase an ankle through the floor after a committed
            // cut. Past the vertical the tip would reappear behind the boss.
            let steep = k.torso[0].max(0.) - k.axis[1];
            k.axis[1] += (steep - 64.).max(0.);
        }
        k
    }
    /// Fit each authored stroke once, before commitment. The focus is
    /// frozen in the attack frame, so dodging still clears the swept edge.
    fn aim_tachi(&mut self, rig: &Rig, range: f32, height: f32) {
        self.tachi_step = Some(0.24 + 0.76 * smooth((range - 0.81) / 1.4));
        for s in &mut self.strikes {
            s.alignment = [0.; 2];
        }
        for i in 0..self.strikes.len() {
            let hit = self.strikes[i];
            let key = self.at(hit.at);
            let [pitch, yaw, roll, _] = key.torso;
            let chest = ry(yaw) * rx(pitch) * rz(roll);
            let h = rig.pose(key, 0., false).1;
            let hand = h.center - h.shaft * TACHI_TIP;
            let floor = matches!(hit.kind, StrikeKind::Slam);
            let mut delta = Vec3::new(0., if floor { 0. } else { height }, range) - hand;
            // A close floor hit needs a high wrist and a steep cutting
            // angle. Let the same floor constraint raise the actual grip.
            if delta.y < 0. {
                let drop = (TACHI_TIP * TACHI_TIP - delta.with_y(0.).length_squared())
                    .max(0.)
                    .sqrt();
                delta.y = delta.y.min(-drop);
            }
            let local = chest.inverse() * delta;
            let az = local.x.atan2(local.z).to_degrees();
            let el = local.y.atan2(local.with_y(0.).length()).to_degrees();
            self.strikes[i].alignment = [
                ((az - key.axis[0] + 180.).rem_euclid(360.) - 180.).clamp(-36., 36.),
                (el - key.axis[1]).clamp(-64., 29.),
            ];
        }
    }
    fn raw(&self, time: f32) -> Key {
        let keys = &self.keys;
        let i = keys
            .partition_point(|key| key.t <= time)
            .clamp(1, keys.len() - 1);
        let (a, b, c, d) = (
            &keys[i.saturating_sub(2)],
            &keys[i - 1],
            &keys[i],
            &keys[(i + 1).min(keys.len() - 1)],
        );
        let spans = [(b.t - a.t).max(0.001), c.t - b.t, (d.t - c.t).max(0.001)];
        let f = ((time - b.t) / spans[1]).clamp(0., 1.);
        macro_rules! interp {
            ($field:ident) => {
                curve(a.$field, b.$field, c.$field, d.$field, f, spans)
            };
        }
        // An ankle returning to a new plant needs a pickup even when the
        // author keyed only the two contacts. Retain authored airborne poses.
        let step = |mut foot: [f32; 4], start: [f32; 4], end: [f32; 4]| {
            if start[1] == 0. && end[1] == 0. {
                let travel = (end[0] - start[0]).hypot(end[2] - start[2]);
                foot[1] = (travel * 0.41).min(0.095) * (4. * f * (1. - f)).powi(2);
            }
            foot
        };
        Key {
            t: time,
            hip: interp!(hip),
            torso: interp!(torso),
            neck: [0.; 2],
            free_hand: None,
            balance: interp!(balance),
            gesture: if b.gesture[3] > 0. || c.gesture[3] > 0. {
                interp!(gesture)
            } else {
                [0.; 4]
            },
            grip: interp!(grip),
            axis: interp!(axis),
            left: step(interp!(left), b.left, c.left),
            right: step(interp!(right), b.right, c.right),
        }
    }
}

#[derive(Clone, Copy)]
struct Head {
    center: Vec3,
    edge: Vec3,
    shaft: Vec3,
    tip: Vec3,
}
const TACHI_TIP: f32 = 1.52;
struct Rig {
    bind: [NodeTrs; N],
    nodes: [usize; N],
    unit: f32,
    weapon: Weapon,
    flip: f32,
    grip_span: f32,
    bind_frame: Quat,
}

fn attachment_scale(root: Transform) -> Result<f32, String> {
    let scale = root.scale.x;
    if scale > 0. && root.scale.is_finite() && root.scale == Vec3::splat(scale) {
        Ok(scale)
    } else {
        Err("Weapon attachment requires a positive uniform actor scale".into())
    }
}

fn frame(axis: Vec3, edge: Vec3) -> Quat {
    Quat::from_mat3(&Mat3::from_cols(edge, axis, edge.cross(axis))).normalize()
}
fn smooth(x: f32) -> f32 {
    let t = x.clamp(0., 1.);
    t * t * (3. - 2. * t)
}
fn rx(d: f32) -> Quat {
    Quat::from_rotation_x(d.to_radians())
}
fn ry(d: f32) -> Quat {
    Quat::from_rotation_y(d.to_radians())
}
fn rz(d: f32) -> Quat {
    Quat::from_rotation_z(d.to_radians())
}

/// The hand joint is the middle of the fist, not the wrist. Solve the
/// two arm links with the pommel outside the bracer. The grip guide drives
/// the reach, while the keyed cutting plane determines the knuckle side.
fn sword_arm(guide: Vec3, axis: Vec3, edge: Vec3, upper: f32, lower: f32) -> (Vec3, Vec3, Vec3) {
    let dir = guide.normalize_or(Vec3::Z);
    let reach = guide
        .length()
        .clamp((upper - lower).abs() + 0.02, upper + lower - 0.012);
    let elbow_pole = Quat::from_rotation_arc(Vec3::Z, dir) * Vec3::new(0.47, -0.883, 0.);
    let along = (upper * upper - lower * lower + reach * reach) / (2. * reach);
    let elbow = dir * along + elbow_pole * (upper * upper - along * along).max(0.).sqrt();
    let raw = (dir * reach - elbow) / lower;

    // Fingers wrap from the cutting side around the grip. Allow extension
    // towards the point for a thrust, but keep the wrist behind the knuckles.
    let forward = edge * 0.8 + edge.cross(axis) * 0.6;
    let across = forward.cross(axis);
    let side = raw.dot(across).clamp(-0.31, 0.31);
    let extension = raw.dot(axis).clamp(-0.14, 0.77);
    let fore = (axis * extension
        + across * side
        + forward * (1. - extension * extension - side * side).sqrt())
        * lower;
    // Absorb part of the correction at the shoulder. Keep a soft elbow
    // even at full extension and leave the rest as follow-through.
    let arm = (elbow + (raw * lower - fore) * 0.46).normalize_or(dir) * upper;
    let pole = Quat::from_rotation_arc(elbow.normalize(), arm.normalize())
        * elbow_pole.cross(dir).normalize();
    (arm, fore, pole)
}

impl Rig {
    fn new(scene: &SceneManager, id: u32, weapon: Weapon) -> Result<Self, String> {
        let model = scene.model(id).ok_or("Missing fighter")?;
        if model.playback.is_some() {
            return Err("Stop the fighter's glTF playback before binding".into());
        }
        let nodes = &model.asset.nodes;
        let mut map = [0; N];
        if nodes.len() != N && !mukade::matches(nodes) {
            return Err("Expected a biped with 15 joints".into());
        }
        for (i, label) in NAMES.iter().enumerate() {
            map[i + 1] = nodes
                .iter()
                .position(|node| {
                    node.name
                        .as_deref()
                        .is_some_and(|s| s.rsplit('.').next() == Some(*label))
                })
                .ok_or_else(|| format!("Missing bone {label}"))?;
        }
        map[0] = nodes
            .iter()
            .position(|n| n.mesh.is_some())
            .ok_or("Missing skinned root")?;
        for (i, parent) in [0, 1, 2, 1, 4, 5, 2, 7, 8, 1, 10, 11, 2, 13, 14]
            .into_iter()
            .enumerate()
        {
            if !nodes[map[parent]].children.contains(&map[i + 1]) {
                return Err(format!("Unexpected parent for {}", NAMES[i]));
            }
        }
        if nodes.len() != N && map != std::array::from_fn(|i| i) {
            return Err("Unexpected extended rig layout".into());
        }
        let mut bind = map.map(|i| nodes[i].trs);
        let unit = bind[1].translation.y / 0.963;
        if unit < 0.01 {
            return Err("Invalid standing rig".into());
        }
        for joint in &mut bind {
            joint.translation /= unit;
        }
        let hands =
            ARMS.map(|h| bind[h].translation + bind[h + 1].translation + bind[h + 2].translation);
        let flip = if matches!(weapon, Weapon::HookAxe) {
            -1.
        } else {
            1.
        };
        let shaft = (hands[1] - hands[0]) * flip;
        let grip_span = shaft.length();
        let dir = shaft.normalize();
        let edge = dir.cross(Vec3::Z).normalize() * flip;
        if !edge.is_finite() {
            return Err("Degenerate two-hand grip".into());
        }
        Ok(Self {
            bind,
            nodes: map,
            unit,
            weapon,
            flip,
            grip_span,
            bind_frame: frame(dir, edge),
        })
    }

    fn pose(&self, key: Key, ground: f32, full: bool) -> ([NodeTrs; N], Head) {
        let s = self.flip;
        let [x, y, z, turn] = key.hip;
        let [pitch, yaw, roll, look] = key.torso;
        let pelvis = ry(turn * s);
        // Route the butt of a long weapon beside the ribs, never through
        // the sternum. Counter-rotate the chest to keep the attack on line.
        let [az, el, bank] = key.axis;
        let extension = el.to_radians().cos().max(0.);
        let single = matches!(self.weapon, Weapon::Tachi);
        let side = if single || matches!(self.weapon, Weapon::Sword) {
            0.
        } else {
            ((45. - az) / 45.).clamp(0., 1.) * extension
        };
        let opening = side * 33.;
        let chest = ry((yaw - opening * 0.82) * s) * rx(pitch) * rz(roll * s);
        let mut root = Vec3::new(s * x, y, z);
        let mut joints = self.bind;
        let feet = if s > 0. {
            [key.left, key.right]
        } else {
            [key.right, key.left]
        };
        let ankles = feet.map(|[x, lift, z, _]| Vec3::new(x * s, 0.127 + lift, z));
        for (i, h) in LEGS.into_iter().enumerate() {
            let reach =
                joints[h + 1].translation.length() + joints[h + 2].translation.length() - 0.001;
            let horizontal = (ankles[i] - root - pelvis * joints[h].translation).with_y(0.);
            let height = (reach * reach - horizontal.length_squared()).max(0.).sqrt();
            root.y = root.y.min(ankles[i].y + height);
        }
        let chest_origin = root + pelvis * joints[2].translation;
        let orient =
            chest * ry((az + opening) * s) * rx(-el) * Quat::from_rotation_z(bank.to_radians() * s);
        let mut axis = orient * Vec3::Z;
        let mut edge = orient * Vec3::NEG_Y;
        let mut hold = Vec3::from(key.grip);
        hold.x -= side * (hold.x + 0.074);
        hold.z += 0.041 * side;
        let mut center = chest_origin + chest * (hold * Vec3::new(s, 1., 1.));
        let half = axis * (self.grip_span * 0.5 * s);
        // Clavicular glide follows the reach of each hand independently.
        for (i, h) in ARMS.into_iter().enumerate() {
            if single && i == 0 {
                continue;
            }
            let dest = hold
                + (chest.inverse() * axis) * (self.grip_span * 0.5 * if i == 0 { -s } else { s });
            let lift = (dest.y - 0.21).clamp(0., 0.57);
            joints[h].translation.y += 0.12 * lift;
            joints[h].translation.z += 0.105 * (dest.z - 0.2) + 0.041 * lift;
        }
        let shoulders = ARMS.map(|h| chest_origin + chest * joints[h].translation);
        let reach = ARMS.map(|h| {
            joints[h + 1].translation.length() + joints[h + 2].translation.length() - 0.001
        });
        // Match the forged contours in gear.mjs. The asymmetrical axe
        // places its cutting edge on the opposite side of the hands.
        let (handle, outline): (f32, &[(f32, f32)]) = match self.weapon {
            Weapon::DoubleAxe => (
                0.394,
                &[
                    (0.064, 0.113),
                    (0.166, 0.149),
                    (0.27, 0.222),
                    (0.332, 0.115),
                    (0.351, 0.014),
                    (0.31, -0.129),
                    (0.23, -0.241),
                    (0.126, -0.286),
                ],
            ),
            Weapon::HookAxe => (
                0.286 - 0.01 * (self.grip_span + 0.579),
                &[
                    (0.275 * 0.55, 0.56 * 0.64),
                    (0.46 * 0.55, 0.46 * 0.64),
                    (0.575 * 0.55, 0.28 * 0.64),
                    (0.614 * 0.55, 0.054 * 0.64),
                    (0.562 * 0.55, -0.215 * 0.64),
                    (0.411 * 0.55, -0.455 * 0.64),
                    (0.20 * 0.55, -0.556 * 0.64),
                ],
            ),
            Weapon::Tachi => (TACHI_TIP, &[(0., 0.), (0.057, -0.74), (-0.015, -0.74)]),
            Weapon::Sword => (1.16, &[(0., 0.), (0.064, -0.44), (-0.064, -0.44)]),
            Weapon::Staff => (0.625, &[(0., 0.163), (0.147, 0.)]),
        };
        let mut face = axis * (self.grip_span * 0.5 + handle);
        let mut bottom = face;
        for &(width, height) in outline {
            let point = face + edge * width + axis * height;
            if point.y < bottom.y {
                bottom = point;
            }
            if matches!(self.weapon, Weapon::DoubleAxe) {
                let back = point - edge * (2. * width);
                if back.y < bottom.y {
                    bottom = back;
                }
            }
        }
        let lock = (-bottom.y).max(0.);
        let mut sword_links = None;
        if single {
            let (mut upper, mut lower, mut pole) = sword_arm(
                chest.inverse() * (center - shoulders[1]),
                chest.inverse() * axis,
                chest.inverse() * edge,
                joints[14].translation.length(),
                joints[15].translation.length(),
            );
            center = shoulders[1] + chest * (upper + lower);
            // Rotate the whole chain about the shoulder at floor contact.
            // Re-clamping just the hand would undo the wrist constraint.
            if center.y + bottom.y < 0. {
                let ray = center + bottom - shoulders[1];
                let flat = ray.with_y(0.).normalize_or(Vec3::Z);
                let height = (-shoulders[1].y / ray.length()).clamp(-1., 1.);
                let target = flat * (1. - height * height).sqrt() + Vec3::Y * height;
                let lift = Quat::from_rotation_arc(ray.normalize(), target);
                let local = chest.inverse() * lift * chest;
                upper = local * upper;
                lower = local * lower;
                pole = local * pole;
                center = shoulders[1] + chest * (upper + lower);
                axis = lift * axis;
                edge = lift * edge;
                face = lift * face;
                bottom = lift * bottom;
            }
            sword_links = Some((upper, lower, pole));
        } else {
            // Only absorb the final few centimetres on a two-handed strike.
            let wanted = center.y.max(lock);
            center.y = wanted - (wanted - lock).min(0.055) * ground;
            // Intersect both reach spheres while keeping a rigid shaft.
            for iteration in 0..10 {
                for i in 0..2 {
                    let d = center + if i == 0 { -half } else { half } - shoulders[i];
                    let softness = if iteration == 0 {
                        let excess = (d.length() - reach[i]).abs();
                        (0.075 - excess).max(0.).powi(2) / 0.3
                    } else {
                        0.
                    };
                    center += d.clamp_length_max(reach[i] - softness) - d;
                }
                if center.y < lock {
                    center.y = lock;
                }
            }
        }
        // A shorter arm span can exhaust the wrist correction early.
        // Settle the remaining distance through the knees, keeping both
        // soles planted and preserving the rigid weapon transform.
        let clearance = if single {
            center.y + bottom.y
        } else {
            center.y - lock
        };
        let settle = clearance.clamp(0., 0.064) * ground;
        root.y -= settle;
        center.y -= settle;
        let head = Head {
            center: center + face,
            tip: center + bottom,
            edge,
            shaft: axis,
        };
        if full {
            joints[1].translation = root;
            joints[1].rotation = pelvis;
            joints[2].rotation = pelvis.inverse() * chest;
            joints[3].rotation = chest.inverse()
                * ry(look * s)
                * rx(pitch * 0.34 + 2. + key.neck[0])
                * rz((roll * 0.2 + key.neck[1]) * s);
            for (i, h) in LEGS.into_iter().enumerate() {
                let side = if i == 0 { -1. } else { 1. };
                let target = pelvis.inverse() * (ankles[i] - root);
                limb(
                    &mut joints,
                    h,
                    target,
                    Vec3::new(side * 0.34, 0., 1.),
                    pelvis.inverse()
                        * ry(feet[i][3] * s)
                        * rx((feet[i][1] * 125.).clamp(0., 29.)
                            * ((root.z - ankles[i].z) * 4. + 0.41).clamp(-0.62, 1.)),
                );
            }
            let grip = chest.inverse() * frame(axis, edge) * self.bind_frame.inverse();
            for (i, h) in ARMS.into_iter().enumerate() {
                let sign = if i == 0 { -1. } else { 1. };
                if i == 1 {
                    if let Some((upper, lower, pole)) = sword_links {
                        let a = joints[h + 1].translation.normalize();
                        let b = joints[h + 2].translation.normalize();
                        let rest = a.cross(b).normalize();
                        let arm = frame(upper.normalize(), pole) * frame(a, rest).inverse();
                        // Pronation belongs to the forearm. Keep the bracer
                        // aligned with the palm even as the arm straightens.
                        let forearm = Quat::from_rotation_arc(grip * b, lower.normalize()) * grip;
                        joints[h].rotation = arm;
                        joints[h + 1].rotation = arm.inverse() * forearm;
                        joints[h + 2].rotation = forearm.inverse() * grip;
                        continue;
                    }
                }
                let mut hand =
                    chest.inverse() * (center + Vec3::Y * settle + half * sign - chest_origin);
                let mut free = 0.;
                let mut release = 0.;
                if i == 0 {
                    if single {
                        hand = joints[h].translation + Vec3::from(key.balance);
                    }
                    let [x, y, z, w] = key.gesture;
                    if w > 0. {
                        hand = hand.lerp(joints[h].translation + Vec3::new(x, y, z), w);
                        release = w;
                    }
                    if let Some((offset, weight)) = key.free_hand {
                        hand = hand.lerp(joints[h].translation + offset, weight);
                        free = weight;
                    }
                }
                let high = ((hand.y - 0.18) * 1.8).clamp(0., 1.);
                // Carry the bend plane with the reach. A fixed world pole
                // can cross the wrist direction and flip the elbow in one frame.
                let dir = (hand - joints[h].translation).normalize_or(Vec3::Z);
                let balancing = single && i == 0;
                let mut pole = if balancing {
                    // Carry an orthogonal bend plane with the free wrist.
                    // A fixed pole becomes parallel to the trailing arm and
                    // inverts the elbow as the wrist passes the hip.
                    Quat::from_rotation_arc(Vec3::NEG_Y, dir) * Vec3::new(-0.29, 0., -1.)
                } else {
                    Quat::from_rotation_arc(Vec3::Z, dir)
                        * Vec3::new(sign * (0.62 + 0.78 * high), -1., 0.)
                };
                if free > 0. {
                    // Lift the elbow outside the temple to clear the collar.
                    // Avoid the forward-to-back arc singularity at the nape.
                    pole = pole.lerp(Vec3::new(-1.5, 0.1, 0.), free);
                }
                limb(&mut joints, h, hand, pole, grip);
                // Lock twist to the elbow hinge instead of choosing two
                // independent shortest arcs for the upper arm and forearm.
                let a = joints[h + 1].translation;
                let b = joints[h + 2].translation;
                let rest = a
                    .cross(b)
                    .normalize_or(a.normalize().any_orthonormal_vector());
                let plane = pole.cross(dir).normalize_or(dir.any_orthonormal_vector());
                let upper = joints[h].rotation;
                let lower = upper * joints[h + 1].rotation;
                let align = |bone: Vec3, rot: Quat| {
                    let axis = bone.normalize();
                    frame(rot * axis, plane) * frame(axis, rest).inverse()
                };
                let arm = align(a, upper);
                let forearm = align(b, lower);
                joints[h].rotation = arm;
                joints[h + 1].rotation = arm.inverse() * forearm;
                let wrist = forearm.inverse() * grip;
                joints[h + 2].rotation = if balancing {
                    // Wrist follows the forearm, independent of blade roll.
                    let reach = smooth((key.balance[2] + 0.16) / 0.65);
                    let turn =
                        Quat::from_axis_angle(b.normalize(), (0.32 + reach * 0.82) * (1. - free));
                    turn * rx(4. + 13. * reach - 19. * free) * rz(-5. * (1. - free))
                } else if free + release > 0. {
                    wrist.slerp(rx(-16.), release + free * (1. - release))
                } else {
                    wrist
                };
            }
            for joint in &mut joints {
                joint.translation *= self.unit;
            }
        }
        (joints, head)
    }
}

pub struct Attack {
    actor: u32,
    rig: Rig,
    clip: Clip,
    impacts: Vec<Head>,
    secondary: Option<Box<mukade::Motion>>,
    effects: Option<fx::Effects>,
    weapon_model: Option<u32>,
}
impl Attack {
    pub fn bind(
        scene: &SceneManager,
        actor: u32,
        weapon: Weapon,
        clip: Clip,
        effect: Option<u32>,
    ) -> Result<Self, String> {
        Self::bind_with_weapon_model(scene, actor, weapon, clip, effect, None)
    }
    pub fn bind_with_weapon_model(
        scene: &SceneManager,
        actor: u32,
        weapon: Weapon,
        mut clip: Clip,
        effect: Option<u32>,
        weapon_model: Option<u32>,
    ) -> Result<Self, String> {
        clip.weapon = Some(weapon);
        clip.check()?;
        let mut rig = Rig::new(scene, actor, weapon)?;
        if matches!(weapon, Weapon::Tachi) {
            if weapon_model.is_none()
                || clip
                    .keys
                    .iter()
                    .any(|k| !(0.12..=0.76).contains(&Vec3::from(k.balance).length()))
            {
                return Err("Tachi requires a rigid blade and a left wrist track".into());
            }
            rig.grip_span = 0.;
        }
        if let Some(id) = weapon_model {
            if id == actor || Some(id) == effect {
                return Err("The attached weapon needs its own model".into());
            }
            let model = scene.model(id).ok_or("Missing attached weapon model")?;
            if model.playback.is_some()
                || !model.asset.skins.is_empty()
                || model.asset.primitives.is_empty()
            {
                return Err("The attached weapon must be a rigid glTF model".into());
            }
            attachment_scale(scene.objects()[&actor].transform)?;
            // The same body can drive every weapon. The narrower sword grip
            // changes IK targets while the body's bind-frame still orients the hands.
            if matches!(weapon, Weapon::Sword) {
                rig.grip_span = Vec3::new(0.07, 0.135, 0.104).length();
            }
        }
        let impacts = clip
            .strikes
            .iter()
            .map(|strike| {
                rig.pose(
                    clip.at(strike.at),
                    if matches!(strike.kind, StrikeKind::Slam | StrikeKind::Nova) {
                        1.
                    } else {
                        0.
                    },
                    false,
                )
                .1
            })
            .collect();
        let effects = effect.map(|id| fx::Effects::new(scene, id)).transpose()?;
        Ok(Self {
            actor,
            rig,
            clip,
            impacts,
            secondary: mukade::Motion::bind(scene, actor),
            effects,
            weapon_model,
        })
    }
    /// Rebinding the same actor to a new move must not restart its cloth.
    pub(crate) fn inherit_motion(&mut self, previous: &mut Self) {
        if self.actor == previous.actor && self.secondary.is_some() && previous.secondary.is_some()
        {
            std::mem::swap(&mut self.secondary, &mut previous.secondary);
        }
    }

    pub fn preview_vitals(&self, mut initial: Vitals, time: f32) -> Vitals {
        self.clip.advance(&mut initial, 0., time);
        initial
    }
    pub fn sample(&mut self, scene: &mut SceneManager, time: f32) -> Result<(), String> {
        self.preview(scene, time, time, false, 17)
    }
    pub fn preview(
        &mut self,
        scene: &mut SceneManager,
        time: f32,
        clock: f32,
        portrait: bool,
        seed: u32,
    ) -> Result<(), String> {
        if !time.is_finite() || !clock.is_finite() {
            return Err("Invalid clip time".into());
        }
        if let Some(extra) = &mut self.secondary {
            extra.seed = seed;
        }
        let mut key = self.clip.at(time);
        let close = portrait && self.secondary.is_some();
        if close {
            mukade::portrait(&mut key, clock);
        }
        self.sample_pose(scene, time, key, !close, clock, close)
    }
    fn sample_pose(
        &mut self,
        scene: &mut SceneManager,
        time: f32,
        key: Key,
        visible_fx: bool,
        clock: f32,
        portrait: bool,
    ) -> Result<(), String> {
        let root = scene
            .objects()
            .get(&self.actor)
            .ok_or("Removed attack actor")?
            .transform;
        if scene.model(self.actor).is_none_or(|m| {
            m.playback.is_some()
                || m.asset.nodes.len()
                    != if self.secondary.is_some() {
                        mukade::COUNT
                    } else {
                        N
                    }
        }) {
            return Err("The attack actor must still have its procedural rig".into());
        }
        let attachment = self
            .weapon_model
            .map(|id| {
                if scene.model(id).is_none_or(|model| model.playback.is_some()) {
                    return Err("The attached weapon must still have its rigid model".into());
                }
                Ok::<_, String>((id, attachment_scale(root)?))
            })
            .transpose()?;
        let (joints, head) = self.rig.pose(key, contact(&self.clip, time), true);
        let mut local = joints;
        for (i, &node) in self.rig.nodes.iter().enumerate() {
            local[node] = joints[i];
        }
        if let Some(extra) = &mut self.secondary {
            // The off hand opens as it trails the stroke. Close it on a
            // catch and restore the bind grip when switching weapons.
            let spread = if matches!(self.rig.weapon, Weapon::Tachi) {
                let relax = 0.89 + 0.11 * smooth((0.31 - key.balance[2]) / 0.45);
                relax * (1. - key.free_hand.map_or(0., |(_, weight)| weight))
            } else {
                key.gesture[3] * (1. - key.free_hand.map_or(0., |(_, weight)| weight))
            };
            extra.free_fingers(self.rig.bind_frame * Vec3::Y, spread);
            scene.pose_model(self.actor, extra.pose(&local, root, clock, portrait));
        } else {
            scene.pose_model(self.actor, &local);
        }
        if let Some((id, scale)) = attachment {
            let actor = scene.model(self.actor).ok_or("Removed attack actor")?;
            if let Some(error) = &actor.last_error {
                return Err(error.clone());
            }
            // The upper hand is the right hand unless the hook-axe pose is
            // mirrored. Use the published joint matrix after the IK reach clamp.
            let hand = ARMS[usize::from(self.rig.flip > 0.)] + 2;
            let matrix = root.model() * actor.pose.world_matrices[self.rig.nodes[hand]];
            let (_, hand_rotation, position) = matrix.to_scale_rotation_translation();
            let (y, x, z) = (hand_rotation * self.rig.bind_frame).to_euler(EulerRot::YXZ);
            if !scene.set_object_transform(
                id,
                position,
                Vec3::new(x, y, z),
                Vec3::splat(scale * self.rig.unit),
            ) {
                return Err("Invalid attached weapon transform".into());
            }
        }
        if let Some(fx) = self.effects.as_mut() {
            if !visible_fx {
                scene.set_object_position(fx.id, Vec3::NEG_Y * 340.);
                return Ok(());
            }
            if !scene.set_object_transform(
                fx.id,
                root.position,
                root.rotation,
                root.scale * self.rig.unit,
            ) {
                return Err("Missing effect skin or invalid actor scale".into());
            }
            fx.sample(scene, time, head, &self.clip, &self.rig, &self.impacts);
        }
        Ok(())
    }
}

fn contact(clip: &Clip, t: f32) -> f32 {
    clip.strikes
        .iter()
        .filter(|s| matches!(s.kind, StrikeKind::Slam | StrikeKind::Nova))
        .map(|s| {
            let a = ((t - s.at + 0.075) / 0.075).clamp(0., 1.);
            let b = ((s.at + 0.33 - t) / 0.16).clamp(0., 1.);
            a * a * (3. - 2. * a) * b * b * (3. - 2. * b)
        })
        .fold(0., f32::max)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, sync::Arc};
    pub(super) fn load(scene: &mut SceneManager, name: &str) -> u32 {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("examples");
        let bytes = fs::read(path.join(format!("{name}.glb"))).unwrap();
        let images = if name == "thalassa/warden" {
            vec![fs::read(path.join("thalassa/regalia.png")).unwrap()]
        } else {
            vec![]
        };
        let model = crate::gltf_loader::parse_model(&bytes, &[], &images).unwrap();
        scene.add_model(Arc::new(model)).unwrap()
    }

    #[test]
    fn attack_weapon_uses_the_solved_hand_and_actor_transform() {
        let rows: Vec<serde_json::Value> =
            serde_json::from_str(include_str!("../examples/thalassa-attacks/swords.json")).unwrap();
        let mut scene = SceneManager::default();
        let actor = load(&mut scene, "thalassa-attacks/warden-staff");
        let weapon = load(&mut scene, "thalassa/blade-left");
        let root = Transform::new(
            Vec3::new(1.3, -0.5, 2.),
            Vec3::new(0.37, -0.7, 0.21),
            Vec3::splat(0.42),
        );
        assert!(scene.set_object_transform(actor, root.position, root.rotation, root.scale));
        let clip = || serde_json::from_value(rows[0]["clip"].clone()).unwrap();
        let mut attack = Attack::bind_with_weapon_model(
            &scene,
            actor,
            Weapon::Sword,
            clip(),
            None,
            Some(weapon),
        )
        .unwrap();
        assert!((0.16..0.215).contains(&attack.rig.grip_span));
        let embedded = Attack::bind(&scene, actor, Weapon::Sword, clip(), None).unwrap();
        assert!(embedded.rig.grip_span > 0.5);
        for time in [0., attack.clip.strikes[0].at, 0.14] {
            attack.sample(&mut scene, time).unwrap();
            let hand = scene.model(actor).unwrap().pose.world_matrices[attack.rig.nodes[15]];
            let expected = root.model() * hand;
            let weapon_root = scene.objects()[&weapon].transform;
            assert!(weapon_root
                .position
                .abs_diff_eq(expected.w_axis.truncate(), 1e-5));
            let (_, head) =
                attack
                    .rig
                    .pose(attack.clip.at(time), contact(&attack.clip, time), false);
            let matrix = weapon_root.model();
            for (local, direction) in [(Vec3::Y, head.shaft), (Vec3::X, head.edge)] {
                assert!(matrix.transform_vector3(local).abs_diff_eq(
                    root.model().transform_vector3(direction) * attack.rig.unit,
                    1e-5,
                ));
            }
        }
    }

    #[test]
    fn attack_resources_apply_once_expire_and_absorb_hits() {
        let spells: Vec<serde_json::Value> =
            serde_json::from_str(include_str!("../examples/thalassa-attacks/spells.json")).unwrap();
        let parse = |name: &str| {
            serde_json::from_value::<Clip>(
                spells.iter().find(|row| row["id"] == name).unwrap()["clip"].clone(),
            )
            .unwrap()
        };
        let mut v = Vitals {
            hp: 520,
            max_hp: 1000,
            ..Default::default()
        };
        let heal = parse("heal");
        heal.advance(&mut v, 0., 1.95);
        assert_eq!(v.hp, 520);
        heal.advance(&mut v, 1.95, 1.96);
        heal.advance(&mut v, 1.96, 2.4);
        assert_eq!(v.hp, 840);
        heal.advance(&mut v, 0., 2.);
        assert_eq!(v.hp, 1000);
        let ward = parse("ward");
        ward.advance(&mut v, 0., 1.64);
        v.hit(190);
        assert_eq!((v.hp, v.shield), (1000, 210));
        v.hit(250);
        assert_eq!((v.hp, v.shield), (960, 0));
        ward.advance(&mut v, 0., 1.64);
        v.tick(8.);
        v.hit(5);
        assert_eq!((v.hp, v.shield), (955, 0));
    }
    #[test]
    fn attack_two_hands_ground_contact_and_seeking() {
        let catalog = [
            include_str!("../examples/thalassa-attacks/attacks.json"),
            include_str!("../examples/thalassa-attacks/spells.json"),
            include_str!("../examples/thalassa-attacks/swords.json"),
            include_str!("../examples/thalassa-attacks/basic.json"),
        ]
        .into_iter()
        .flat_map(|data| serde_json::from_str::<Vec<serde_json::Value>>(data).unwrap())
        .collect::<Vec<_>>();
        let mut scene = SceneManager::default();
        let effect = load(&mut scene, "thalassa-attacks/ember");
        for (name, weapon) in [
            ("thalassa/warden", Weapon::DoubleAxe),
            ("thalassa/hunter", Weapon::HookAxe),
            ("thalassa-attacks/warden-staff", Weapon::Staff),
            ("thalassa-attacks/hunter-staff", Weapon::Staff),
            ("thalassa-attacks/porcelain", Weapon::Staff),
            ("thalassa-attacks/warden-sword", Weapon::Sword),
            ("thalassa-attacks/hunter-sword", Weapon::Sword),
        ] {
            let actor = load(&mut scene, name);
            for row in &catalog {
                if row["weapon"]
                    != match weapon {
                        Weapon::Staff => "staff",
                        Weapon::Sword => "sword",
                        _ => "axe",
                    }
                {
                    continue;
                }
                let clip: Clip = serde_json::from_value(row["clip"].clone()).unwrap();
                if matches!(weapon, Weapon::Staff) {
                    let keys = &clip.keys;
                    assert_eq!(keys[0].gesture[3], 0.);
                    assert_eq!(keys.last().unwrap().gesture[3], 0.);
                    assert_eq!(
                        keys.iter().any(|k| k.gesture[3] > 0.8),
                        !row["basic"].is_number()
                    );
                }
                let mut a = Attack::bind(&scene, actor, weapon, clip, Some(effect)).unwrap();
                if matches!(weapon, Weapon::Sword) {
                    assert!((0.16..0.215).contains(&a.rig.grip_span));
                }
                let mut gap = 0f32;
                let mut foot = 0f32;
                let mut height = 0f32;
                let mut lateral = 0f32;
                let mut worst = 0.;
                let mut max_speed = (0., 0.);
                let mut prev_head = None::<Vec3>;
                let mut cutting = 0.;
                let hit = a.clip.strikes[0];
                let mut previous: Option<[Quat; N]> = None;
                let mut bound = (0f32, 0, 0.);
                let mut max_rise = 0f32;
                let mut prev_height = None;
                let mut foot_skate = 0f32;
                let mut prev_feet = None::<[Vec3; 2]>;
                for f in 0..=(row["duration"].as_f64().unwrap() * 90.) as u32 {
                    let t = f as f32 / 90.;
                    let key = a.clip.at(t);
                    let (j, h) = a.rig.pose(key, contact(&a.clip, t), true);
                    if let Some(last) = prev_head {
                        let velocity = (h.center - last) * 90.;
                        if velocity.length() > max_speed.0 {
                            max_speed = (velocity.length(), t - 0.5 / 90.);
                        }
                        if (t - hit.at - 0.5 / 90.).abs() <= 0.5 / 90. {
                            cutting = velocity
                                .reject_from_normalized(h.shaft)
                                .normalize_or_zero()
                                .dot(h.edge);
                        }
                    }
                    prev_head = Some(h.center);
                    assert!(h.center.is_finite() && h.tip.y >= -0.001);
                    let mut world = j.map(|joint| joint.rotation);
                    for (n, p) in [0, 1, 2, 1, 4, 5, 2, 7, 8, 1, 10, 11, 2, 13, 14]
                        .into_iter()
                        .enumerate()
                    {
                        world[n + 1] = world[p] * world[n + 1];
                    }
                    if let Some(q) = previous {
                        for i in 1..N {
                            assert!(world[i].is_finite());
                            let degrees = world[i].angle_between(q[i]).to_degrees();
                            if degrees > bound.0 {
                                bound = (degrees, i, t);
                            }
                        }
                    }
                    previous = Some(world);
                    let y = j[1].translation.y / a.rig.unit;
                    if let Some(last) = prev_height {
                        max_rise = max_rise.max(f32::abs(last - y));
                    }
                    prev_height = Some(y);
                    let soles = [key.left, key.right].map(|[x, y, z, _]| Vec3::new(x, y, z));
                    if let Some(last) = prev_feet {
                        for i in 0..2 {
                            if soles[i].y == 0. && last[i].y == 0. {
                                foot_skate = foot_skate.max(soles[i].distance(last[i]));
                            }
                        }
                    }
                    prev_feet = Some(soles);
                    let point = |i: usize| {
                        j[i].translation
                            + j[i].rotation
                                * (j[i + 1].translation + j[i + 1].rotation * j[i + 2].translation)
                    };
                    let error = if key.gesture[3] > 0. {
                        // Track the palm even during the release and re-grip.
                        let [x, y, z, w] = key.gesture;
                        let held = point(13) / a.rig.unit
                            - a.rig.grip_span
                                * ((j[1].rotation * j[2].rotation).inverse() * h.shaft);
                        let palm = j[7].translation / a.rig.unit + Vec3::new(x, y, z);
                        assert!(
                            (point(7) / a.rig.unit).distance(held.lerp(palm, w)) < 0.015,
                            "Casting palm left its track on {name} {} at {t}",
                            row["id"]
                        );
                        // Only the casting hand can leave the shaft.
                        let right = j[1].translation
                            + j[1].rotation * (j[2].translation + j[2].rotation * point(13));
                        (right / a.rig.unit - (h.center - h.shaft * 0.625)).length()
                    } else {
                        ((point(13) - point(7)) / a.rig.unit
                            - a.rig.grip_span
                                * a.rig.flip
                                * ((j[1].rotation * j[2].rotation).inverse() * h.shaft))
                            .length()
                    };
                    if error > gap {
                        gap = error;
                        worst = t;
                    }
                    let keys = if a.rig.flip > 0. {
                        [key.left, key.right]
                    } else {
                        [key.right, key.left]
                    };
                    for (i, bone) in LEGS.into_iter().enumerate() {
                        let ankle = (j[1].translation + j[1].rotation * point(bone)) / a.rig.unit;
                        foot = foot.max((ankle.y - 0.127 - keys[i][1]).abs());
                    }
                    height = height.max(h.center.y);
                    lateral = lateral.max(h.center.x.abs());
                    if f % 9 == 0 {
                        a.sample(&mut scene, t).unwrap();
                        assert!(scene.model(actor).unwrap().last_error.is_none());
                        assert!(scene.model(effect).unwrap().last_error.is_none());
                    }
                }
                println!("{name} {} gap {gap:.4}@{worst:.2} foot {foot:.4} height {height:.2} x {lateral:.2} impact {:?}",row["id"],a.impacts[0].tip);
                println!(
                    "range {:05.1} {} {} {} at {:.3} rise {:.3} skate {:.3}",
                    bound.0,
                    name,
                    row["id"],
                    NAMES[bound.1 - 1],
                    bound.2,
                    max_rise,
                    foot_skate
                );
                println!(
                    "motion {name} {} {:+.2} edge, {:.2}m/s {:+.3}s from hit",
                    row["id"],
                    cutting,
                    max_speed.0,
                    max_speed.1 - hit.at
                );
                assert!(gap < 0.015 && foot < 0.01);
                assert!(foot_skate < 0.001 && bound.0 < 20.);
                if row["basic"].is_number() {
                    // The marker is in the fast portion of the arc, not a held pose.
                    assert!((max_speed.1 - hit.at).abs() < 0.04);
                    assert!(cutting.abs() > 0.9);
                    if matches!(weapon, Weapon::HookAxe) {
                        assert!(cutting > 0.);
                    }
                }
                if matches!(hit.kind, StrikeKind::Thrust) {
                    assert!(a.impacts[0].shaft.z > 0.98 && a.impacts[0].center.z > 1.65);
                }
                for (impact, s) in a.impacts.iter().zip(&a.clip.strikes) {
                    if matches!(s.kind, StrikeKind::Slam | StrikeKind::Nova) {
                        assert!(impact.tip.y.abs() < 0.01);
                    }
                }
            }
        }
    }
}
