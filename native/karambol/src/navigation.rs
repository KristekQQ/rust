//! One rigid transform for eyes, hands and aim. Physical head motion is never
//! clipped. Only artificial movement is limited by the table and club walls.
use crate::{
    game::HALF,
    table::{RAIL, Z},
};
use glam::{Mat4, Vec2};
use webgpu_wasm::xr_locomotion::{LocomotionConfig, XrLocomotion};

const WALLS: [f32; 4] = [-1.50, 1.56, -3.29, 0.78];
const SAFE_EDGE: Vec2 = Vec2::new(HALF.x + RAIL + 0.15, HALF.y + RAIL + 0.15);
pub struct Navigation {
    walk: XrLocomotion,
    // Returning a stick to centre is required after focus loss or aiming.
    armed: [bool; 2],
}

impl Navigation {
    pub fn new() -> Result<Self, String> {
        let mut walk = XrLocomotion::default();
        // XrLocomotion adds 40 cm to each obstacle. Close play needs 15 cm
        // between the projected head centre and the outer edge of the rail.
        let extent = SAFE_EDGE - Vec2::splat(0.4);
        walk.configure(Some(LocomotionConfig {
            bounds: WALLS,
            obstacles: vec![[-extent.x, extent.x, Z - extent.y, Z + extent.y]],
            speed: 1.04,
            scene_collisions: false,
            teleport_speed: 4.,
            teleport_range: 4.,
            slow_scale: 1.,
            marker: 0,
        }))?;
        Ok(Self {
            walk,
            armed: [false; 2],
        })
    }
    pub fn origin(&self) -> Mat4 {
        self.walk.origin()
    }
    pub fn cancel(&mut self) {
        self.walk.cancel();
        self.armed = [false; 2];
    }
    pub fn reset(&mut self) {
        self.walk.reset();
        self.cancel();
    }
    // A real lean can put the headset inside the walk exclusion. Project
    // only the sweep start onto the closest valid edge. The camera, hands
    // and pivot of a snap turn keep their real poses.
    fn sweep_head(&self, head: Mat4) -> Mat4 {
        let origin = self.origin();
        let mut world = origin * head;
        let mut p = Vec2::new(world.w_axis.x, world.w_axis.z);
        p = p.clamp(Vec2::new(WALLS[0], WALLS[2]), Vec2::new(WALLS[1], WALLS[3]));
        let local = p - Vec2::new(0., Z);
        let inside = SAFE_EDGE - local.abs();
        if inside.min_element() >= -0.0001 {
            let axis = usize::from(inside.y < inside.x);
            p[axis] += local[axis].signum() * (inside[axis] + 0.0002);
        }
        world.w_axis.x = p.x;
        world.w_axis.z = p.y;
        origin.inverse() * world
    }
    pub fn step(&mut self, head: Mat4, axes: [f32; 3], blocked: bool, dt: f32) -> bool {
        if blocked || !axes.iter().all(|v| v.is_finite()) {
            self.cancel();
            return false;
        }
        let mut input = axes;
        let stick = Vec2::new(axes[0], axes[1]).clamp_length_max(1.);
        if stick.length() < 0.18 {
            self.armed[0] = true;
        }
        if axes[2].abs() < 0.25 {
            self.armed[1] = true;
        }
        if !self.armed[0] {
            input[0] = 0.;
            input[1] = 0.;
        }
        if !self.armed[1] {
            input[2] = 0.;
        }
        // No teleport action. Use the head as the valid forward pose even
        // when neither hand ray is tracked.
        let sweep = if input[2].abs() > 0.7 {
            head
        } else {
            self.sweep_head(head)
        };
        self.walk
            .step(Some(sweep), Some(head), input, false, false, dt)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Vec3;
    fn head() -> Mat4 {
        Mat4::from_translation(Vec3::new(0., 1.61, 0.12))
    }
    fn position(n: &Navigation) -> Vec3 {
        (n.origin() * head()).w_axis.truncate()
    }
    fn walk(n: &mut Navigation, x: f32, z: f32, count: usize) {
        for _ in 0..count {
            n.step(head(), [x, z, 0.], false, 1. / 90.);
        }
    }
    #[test]
    fn both_aisles_reach_back_rail_but_never_cross_table() {
        for sign in [-1., 1.] {
            let mut n = Navigation::new().unwrap();
            walk(&mut n, 0., 0., 1);
            walk(&mut n, 0., -1., 240);
            assert!(position(&n).z > Z + HALF.y + RAIL);
            walk(&mut n, sign, 0., 105);
            walk(&mut n, 0., -1., 400);
            walk(&mut n, -sign, 0., 105);
            assert!(position(&n).x.abs() < 0.02);
            assert!((-3.30..-3.20).contains(&position(&n).z));
            walk(&mut n, 0., 1., 400);
            assert!(position(&n).z < Z - HALF.y - RAIL);
            walk(&mut n, -sign, 0., 105);
            walk(&mut n, 0., 1., 400);
            assert!((0.72..0.79).contains(&position(&n).z));
        }
    }
    #[test]
    fn snap_turn_preserves_head_and_moves_both_hands_with_view() {
        let mut n = Navigation::new().unwrap();
        walk(&mut n, 0., 0., 1);
        walk(&mut n, 1., 0., 100);
        let before = position(&n);
        for i in 0..15 {
            assert_eq!(n.step(head(), [0., 0., 1.], false, 1. / 90.), i == 0);
        }
        assert!(before.distance(position(&n)) < 1e-5);
        let facing = n.origin().transform_vector3(Vec3::NEG_Z);
        assert!((facing.x - 0.5).abs() < 1e-5);
        let delta = Vec3::new(0.1, -0.36, -0.43);
        assert!(
            (n.origin() * head())
                .transform_point3(delta)
                .distance(before + n.origin().transform_vector3(delta))
                < 1e-5
        );
    }
    #[test]
    fn no_jump_after_aim_or_tracking_loss() {
        let mut n = Navigation::new().unwrap();
        walk(&mut n, 0., 0., 1);
        let before = n.origin();
        for blocked in [true, false, false] {
            n.step(head(), [1., 0., 1.], blocked, 1. / 90.);
        }
        assert_eq!(n.origin(), before);
        n.cancel();
        walk(&mut n, 1., 0., 20);
        assert_eq!(n.origin(), before);
        walk(&mut n, 0., 0., 1);
        walk(&mut n, 1., 0., 10);
        assert!(position(&n).x > 0.1);
    }
    #[test]
    fn leaning_does_not_trap_the_stick_or_move_the_camera() {
        let mut n = Navigation::new().unwrap();
        let lean = Mat4::from_translation(Vec3::new(0., 1.22, -0.36));
        let initial = n.origin();
        n.step(lean, [0.; 3], false, 1. / 90.);
        n.step(lean, [0., -1., 0.], false, 1. / 90.);
        assert_eq!(n.origin(), initial);
        for _ in 0..55 {
            n.step(lean, [0., 1., 0.], false, 1. / 90.);
        }
        assert!((n.origin() * lean).w_axis.z > 0.20);
        let outside = Mat4::from_translation(Vec3::new(1.73, 1.6, 0.));
        n.step(outside, [-1., 0., 0.], false, 1. / 90.);
        assert!((n.origin() * outside).w_axis.x < 1.73);
    }
    #[test]
    fn actual_step_and_crouch_are_one_to_one_after_stick_walk_and_turn() {
        let mut n = Navigation::new().unwrap();
        walk(&mut n, 0., 0., 1);
        walk(&mut n, 1., 0., 95);
        n.step(head(), [0., 0., -1.], false, 1. / 90.);
        let reference = n.origin();
        let delta = Vec3::new(0.16, -0.39, -0.20);
        let moved = Mat4::from_translation(delta) * head();
        n.step(moved, [0.; 3], false, 1. / 90.);
        assert_eq!(n.origin(), reference);
        let actual =
            (n.origin() * moved).w_axis.truncate() - (reference * head()).w_axis.truncate();
        assert!(actual.distance(reference.transform_vector3(delta)) < 1e-5);
        assert!((actual.y + 0.39).abs() < 1e-5);
    }
}
