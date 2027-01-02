//! Hand intent is measured in tracking space. Only a deliberate cut sweeps
//! through the world, so flight and snap turns alone cannot farm damage.
use super::{clip, Bounds, Player, World};
use glam::{Mat4, Vec3};

#[derive(Clone, Copy, Default)]
pub(super) struct HandSwing {
    blade: Option<[Vec3; 2]>,
    previous: Option<[Vec3; 2]>,
    direction: Vec3,
    cutting: bool,
    ready: bool,
    cooldown: f32,
}

#[derive(Clone, Copy, Default)]
pub(super) struct Pull {
    last: Option<(Vec3, Vec3)>,
    stroke: f32,
    extend: f32,
    cooldown: f32,
}

fn edge(hand: usize, grip: Mat4) -> [Vec3; 2] {
    // Authored blade endpoints in examples/thalassa/gear.mjs, excluding hilt.
    let end = if hand == 0 {
        Vec3::new(-0.059, 0., -1.038)
    } else {
        Vec3::NEG_Z * 1.052
    };
    [Vec3::NEG_Z * 0.17, end].map(|p| grip.transform_point3(p))
}

impl Player {
    pub(crate) fn xr_tug(
        &mut self,
        hand: usize,
        grip: Option<Mat4>,
        head: Vec3,
        origin: Mat4,
        dt: f32,
    ) {
        let pull = &mut self.pulls[hand];
        let Some((at, grip)) = self.hooks[hand].zip(grip) else {
            *pull = Pull::default();
            return;
        };
        // A room-scale step moves the grip and HMD together. Only the arm's
        // motion along its own taut line can charge the impulse.
        let wrist = grip.w_axis.truncate();
        let local = wrist - head;
        let Some((last, old_wrist)) = pull.last.replace((local, wrist)) else {
            return;
        };
        let movement = origin.transform_vector3(last - local);
        let raw = origin.transform_vector3(old_wrist - wrist);
        let line = at - origin.transform_point3(wrist);
        pull.cooldown = (pull.cooldown - dt).max(0.);
        if !(0.001..=0.05).contains(&dt)
            || movement.length().max(raw.length()) > 11. * dt
            || line.length_squared() < 1.6 * 1.6
        {
            pull.stroke = 0.;
            return;
        }
        let dir = line.normalize();
        // Leaning the head forward with the controller at rest is not a pull.
        let delta = movement.dot(dir).min(raw.dot(dir));
        if pull.extend > 0. {
            pull.extend = (pull.extend + movement.dot(dir).max(raw.dot(dir))).clamp(0., 0.10);
            return;
        }
        if pull.cooldown > 0. || delta < 0.78 * dt {
            pull.stroke = (pull.stroke - dt * 1.4).max(0.);
            return;
        }
        pull.stroke += delta;
        if pull.stroke < 0.115 {
            return;
        }
        pull.stroke = 0.;
        pull.extend = 0.10;
        pull.cooldown = 0.24;
        // First wind in slack from a wall kick or a pendulum swing.
        if self.swinging() {
            let distance = at.distance(self.head(self.body_height * 0.78));
            if let Some(winch) = &mut self.winch[hand] {
                winch.length = (winch.length - 1.8).max(0.65).min(winch.length);
                if winch.length > distance + 0.1 {
                    return;
                }
            }
        }
        let kick = (5.5 + 2.4 * delta / dt).min(12.) * self.winch_ratio(hand);
        // Preserve the tangent on release. The common substepped movement
        // and arrival brake still own all wall and floor contacts.
        let limit = super::REEL_MAX_SPEED * self.wall_ratio();
        self.velocity =
            (self.velocity + dir * kick).clamp_length_max(limit.max(self.velocity.length()));
        self.xr_tugs[hand] = self.xr_tugs[hand].wrapping_add(1);
    }

    pub(crate) fn xr_swing(
        &mut self,
        hand: usize,
        grip: Option<Mat4>,
        old_origin: Mat4,
        dt: f32,
    ) -> bool {
        let swing = &mut self.swings[hand];
        let Some(grip) = grip else {
            *swing = HandSwing::default();
            return false;
        };
        let blade = edge(hand, grip);
        swing.previous = None;
        swing.cooldown = (swing.cooldown - dt).max(0.);
        let Some(old) = swing.blade.replace(blade) else {
            return false;
        };
        let delta = blade[1] - old[1];
        let speed = delta.length() / dt;
        if !(0.001..=0.05).contains(&dt) || !speed.is_finite() || speed > 22. {
            swing.cutting = false;
            swing.ready = false;
            swing.direction = Vec3::ZERO;
            return false;
        }
        let court = self.swing_course;
        if speed < 0.9 {
            swing.cutting = false;
            swing.ready = true;
            return false;
        }
        // A distinct backswing can reverse between samples without ever
        // recording a stationary frame. A cooldown must not eat the next cut.
        let dir = delta.normalize();
        if court && dir.dot(swing.direction) < -0.5 {
            swing.ready = true;
            swing.cutting = false;
        }
        let start = swing.ready && swing.cooldown <= 0. && speed >= if court { 1.35 } else { 2.2 };
        if start {
            swing.ready = false;
            swing.cooldown = if court { 0.22 } else { 0.28 };
            swing.direction = dir;
            swing.cutting = true;
        }
        if swing.cutting && swing.cooldown > if court { 0. } else { 0.10 } {
            swing.previous = Some(old.map(|p| old_origin.transform_point3(p)));
        }
        start
    }

    pub(crate) fn xr_blade_sweep(
        &mut self,
        hand: usize,
        reference: Mat4,
        grip: Mat4,
    ) -> Option<[Vec3; 3]> {
        let swing = &mut self.swings[hand];
        let last = swing.previous.take()?[1];
        Some([
            grip.transform_point3(Vec3::NEG_Z * 0.17),
            last,
            reference.transform_point3(swing.blade?[1]),
        ])
    }

    pub(crate) fn xr_finish_swing(&mut self, hand: usize) {
        self.swings[hand].cutting = false;
        self.xr_blade_hits[hand] = self.xr_blade_hits[hand].wrapping_add(1);
    }

    pub(crate) fn xr_blade_contact(
        &mut self,
        hand: usize,
        world: &World,
        grip: Mat4,
        joints: Option<&[Mat4]>,
        root: Mat4,
        target_motion: Mat4,
    ) -> Option<Vec3> {
        let old = self.swings[hand]
            .previous
            .take()?
            .map(|p| target_motion.transform_point3(p));
        let now = edge(hand, grip);
        // Include the elevated nape and crown at every authored boss scale.
        let reach = root.y_axis.length() * 7.5 + 3.;
        if now[0].distance_squared(root.w_axis.truncate()) > reach * reach {
            return None;
        }
        let distance = old[0].distance(now[0]).max(old[1].distance(now[1]));
        if distance > 2.8 {
            return None;
        }
        // Sweep the entire edge, including the middle of a fast wrist arc.
        let steps = ((distance / 0.10).ceil() as usize).clamp(1, 28);
        for i in 0..=steps {
            let t = i as f32 / steps as f32;
            let a = old[0].lerp(now[0], t);
            let b = old[1].lerp(now[1], t);
            let hit = [world.mobile.as_ref(), world.body_guard.as_ref()]
                .into_iter()
                .flatten()
                .filter_map(|s| clip(a, b - a, s, 0.24, 0.12, false))
                // Keep the collar/torso reachable despite the camera stop.
                // Below the hanging armour there is a real gap between boots.
                .filter(|h| {
                    joints.is_none() || h.point.y > root.w_axis.y + root.y_axis.length() * 0.64
                })
                .min_by(|x, y| x.fraction.total_cmp(&y.fraction))
                .map(|h| h.point)
                .or_else(|| armour_hit(a, b, root, joints?));
            if let Some(point) = hit {
                let mut covered = false;
                let start = grip.w_axis.truncate();
                if !world.nodes.is_empty() {
                    world.visit(
                        0,
                        Bounds::points(start, point, Vec3::splat(0.001)),
                        &mut |_, s| {
                            covered |= clip(start, point - start, s, 0., 0., false).is_some();
                        },
                    );
                }
                if !covered {
                    self.xr_finish_swing(hand);
                    return Some(point);
                }
            }
        }
        None
    }
}

// Joint-local armour bounds from the Warden bind mesh, in model metres.
// Torso collision stays consistent with the locomotion guard. Feet, pauldrons,
// crown and fists can move well outside it. Exclude the carried weapon.
fn armour_hit(a: Vec3, b: Vec3, root: Mat4, joints: &[Mat4]) -> Option<Vec3> {
    if joints.len() != 16 {
        return None;
    }
    const ARMOUR: &[(usize, [f32; 3], [f32; 3])] = &[
        (6, [-0.32, -0.43, -0.27], [0.32, 0.27, 0.81]),
        (12, [-0.32, -0.43, -0.27], [0.32, 0.27, 0.81]),
        (5, [-0.39, -1.04, -0.39], [0.36, 0.40, 0.48]),
        (11, [-0.36, -1.07, -0.48], [0.39, 0.40, 0.48]),
        (4, [-1.19, -2.64, -0.94], [-0.36, 0.1, 0.90]),
        (10, [0.36, -2.64, -0.94], [1.19, 0.1, 0.52]),
        (1, [-1.5, -2.84, -1.7], [1.5, 0.5, -0.68]),
        (7, [-0.82, -1.06, -0.42], [0.40, 0.99, 0.59]),
        (13, [-0.38, -0.76, -0.42], [0.82, 0.99, 0.80]),
        (8, [-0.31, -0.44, -0.27], [0.89, 0.34, 0.99]),
        (14, [-0.40, -0.28, -0.20], [0.38, 0.56, 0.89]),
        (9, [-0.27, -0.28, -0.2], [0.3, 0.26, 0.29]),
        (15, [-0.3, -0.28, -0.25], [0.3, 0.28, 0.3]),
        (3, [-0.54, -0.08, -0.32], [0.54, 1.13, 0.56]),
    ];
    for &(joint, lo, hi) in ARMOUR {
        let inv = (root * joints[joint]).inverse();
        let start = inv.transform_point3(a);
        let delta = inv.transform_vector3(b - a);
        let mut enter = 0.0f32;
        let mut exit = 1.0f32;
        for axis in 0..3 {
            let l = lo[axis] - 0.03 - start[axis];
            let h = hi[axis] + 0.03 - start[axis];
            if delta[axis].abs() < 1e-6 {
                if l > 0. || h < 0. {
                    exit = -1.;
                    break;
                }
            } else {
                let p = l / delta[axis];
                let q = h / delta[axis];
                enter = enter.max(p.min(q));
                exit = exit.min(p.max(q));
                if enter > exit {
                    break;
                }
            }
        }
        if enter <= exit {
            return Some(a.lerp(b, enter));
        }
    }
    None
}
