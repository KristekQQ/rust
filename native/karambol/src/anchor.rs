//! Only acquire a table position from a worn, upright headset. Once attached,
//! real head translation, crouching and arbitrary rotation stay one-to-one.
use glam::{Mat4, Vec3};
#[derive(Default)]
pub struct Anchor {
    pub floor: Option<Mat4>,
    elapsed: f32,
    candidate: Option<Mat4>,
}
impl Anchor {
    pub fn interrupt(&mut self) {
        self.elapsed = 0.;
        self.candidate = None;
    }
    pub fn observe(&mut self, head: Mat4, dt: f32) -> Option<Mat4> {
        if self.floor.is_some() {
            return self.floor;
        }
        if !head.is_finite()
            || !(dt > 0. && dt <= 0.1)
            || head.w_axis.y < 1.0
            || head.y_axis.y < 0.50
            || head.z_axis.y.abs() > 0.86
        {
            self.interrupt();
            return None;
        }
        // Avoid committing the swinging pose on the way from a desk to the face.
        if self.candidate.is_none_or(|p| {
            p.w_axis.distance(head.w_axis) > 0.09
                || p.z_axis.truncate().dot(head.z_axis.truncate()) < 0.975
        }) {
            self.candidate = Some(head);
            self.elapsed = 0.;
        }
        self.elapsed += dt;
        if self.elapsed < 0.20 {
            return None;
        }
        let yaw = head.z_axis.x.atan2(head.z_axis.z);
        let horizontal = head.w_axis.truncate() * Vec3::new(1., 0., 1.);
        let base = Mat4::from_translation(Vec3::Z * 0.12)
            * Mat4::from_rotation_y(-yaw)
            * Mat4::from_translation(-horizontal);
        self.floor = Some(base);
        log::info!("Table ready, measured eye height {:.2} m", head.w_axis.y);
        self.floor
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use glam::vec3;
    #[test]
    fn rejects_desk_roll_pitch_and_lift_then_keeps_real_height() {
        for hz in [72, 90, 120] {
            let dt = 1. / hz as f32;
            let mut a = Anchor::default();
            let seat = Mat4::from_translation(vec3(0.7, 1.15, -1.2)) * Mat4::from_rotation_y(1.7);
            for h in [
                Mat4::from_translation(Vec3::Y * 0.83),
                seat * Mat4::from_rotation_z(3.14),
                seat * Mat4::from_rotation_x(1.43),
            ] {
                for _ in 0..hz {
                    assert!(a.observe(h, dt).is_none());
                }
            }
            for i in 0..hz {
                assert!(a
                    .observe(Mat4::from_translation(Vec3::Y * (i as f32 * dt)) * seat, dt)
                    .is_none());
            }
            for _ in 0..hz / 8 {
                assert!(a.observe(seat, dt).is_none());
            }
            a.interrupt();
            for _ in 0..hz / 8 {
                assert!(a.observe(seat, dt).is_none());
            }
            for _ in 0..hz / 6 {
                a.observe(seat, dt);
            }
            let base = a.floor.unwrap();
            assert!((base * seat).abs_diff_eq(Mat4::from_translation(vec3(0., 1.15, 0.12)), 1e-5));
            let bent = seat
                * Mat4::from_translation(vec3(0.12, -0.45, -0.2))
                * Mat4::from_rotation_x(-1.3);
            assert_eq!(a.observe(bent, dt), Some(base));
            assert!((base * bent)
                .w_axis
                .truncate()
                .abs_diff_eq(vec3(0.12, 0.7, -0.08), 1e-5));
        }
    }
}
