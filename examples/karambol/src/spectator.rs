//! Two camera positions along the same sight line. Hold the line on the
//! shot, then ease up above the rail so the second contact stays visible.
use crate::{
    cue::Pose,
    table::{world, Z},
};
use glam::{vec3, Vec2, Vec3};

pub struct Spectator {
    origin: Vec3,
    direction: Vec3,
    elapsed: f32,
}
impl Default for Spectator {
    fn default() -> Self {
        Self {
            origin: world(Vec2::new(0., 0.78)),
            direction: Vec3::NEG_Z,
            elapsed: 0.,
        }
    }
}
impl Spectator {
    pub fn update(&mut self, white: Vec2, pose: Option<Pose>, dt: f32) {
        if let Some(p) = pose {
            self.origin = world(white);
            self.direction = p.aim.axis();
            self.elapsed = 0.;
        } else {
            self.elapsed += dt;
        }
    }
    pub fn camera(&self, id: u8, a: f32) -> (Vec3, Vec3, Vec3, f32) {
        let center = vec3(0., 0.81, Z);
        match id {
            1 => {
                let up = if a > 1. { Vec3::NEG_X } else { Vec3::NEG_Z };
                let half = if a > 1. {
                    1.02_f32.max(1.61 / a)
                } else {
                    1.69_f32.max(0.87 / a)
                };
                (
                    center + Vec3::Y * 1.26,
                    center,
                    up,
                    2. * (half / 1.26).atan(),
                )
            }
            2 => {
                let eye = vec3(1.97, 1.81, -0.96);
                (eye, center, Vec3::Y, 1.04_f32.max(2. * (0.83 / a).atan()))
            }
            3 => (
                vec3(0., 1.61, 0.51),
                vec3(0., 0.83, -1.28),
                Vec3::Y,
                1.16_f32.max(2. * (0.81 / a).atan()),
            ),
            _ => {
                let f = self.direction;
                let right = f.cross(Vec3::Y);
                let t = ((self.elapsed - 0.10) / 0.88).clamp(0., 1.);
                let t = t * t * (3. - 2. * t);
                let close = self.origin - f * 1.16 - right * 0.17 + Vec3::Y * 0.65;
                let far = center - f * 1.74 + Vec3::Y * 1.22;
                let eye = close.lerp(far, t);
                let at = (self.origin + f * 0.02 - Vec3::Y * -0.07).lerp(center - f * 0.32, t);
                let near_fov = 1.28_f32.max(2. * (0.42 / a).atan());
                let far_fov = 1.41_f32.max(2. * (0.90 / a).atan());
                (eye, at, Vec3::Y, near_fov + (far_fov - near_fov) * t)
            }
        }
    }
}
