//! Short, fixed-capacity cable paths. Points run from wrist to hook.
//! Each joint drives one existing bronze link, including on the way back.
use super::{NodeTrs, Quat, SceneManager, Vec3};

pub(super) const LINKS: usize = 48;
#[derive(Clone, Copy, Default)]
pub(super) struct Route {
    points: [Vec3; 24],
    count: usize,
    pub length: f32,
}
#[derive(Clone, Copy)]
pub(super) struct Shell {
    pub center: Vec3,
    pub rotation: Quat,
    pub radii: Vec3,
}
impl Shell {
    fn local(self, p: Vec3) -> Vec3 {
        (self.rotation.inverse() * (p - self.center)) / self.radii
    }
    fn world(self, p: Vec3) -> Vec3 {
        self.center + self.rotation * (p * self.radii)
    }
    // Compute the two tangencies in the cable/centre plane of a unit
    // sphere. Transform back to the curved armor before measuring lengths.
    fn wrap(self, route: &mut Route) {
        let end = route.points[route.count - 1];
        let start = route.points[route.count - 2];
        let a = self.local(start);
        let b = self.local(end);
        let ab = b - a;
        let t = (-a.dot(ab) / ab.length_squared().max(1e-8)).clamp(0., 1.);
        if (a + ab * t).length_squared() >= 1. || t < 0.0001 || a.length_squared() < 1. {
            return;
        }
        let axis = a.normalize_or(Vec3::Z);
        let to = b.normalize_or(axis);
        let span = axis.dot(to).clamp(-1., 1.).acos();
        let other = (to - axis * axis.dot(to)).normalize_or(axis.any_orthonormal_vector());
        let first = (1. / a.length().max(1.)).acos();
        let last = span - (1. / b.length().max(1.)).acos();
        if last <= first + 0.001 {
            return;
        }
        route.count -= 1;
        route.length -= start.distance(end);
        let n = (((last - first) / 0.38).ceil() as usize).clamp(1, 9);
        let step = (last - first) / n as f32;
        // Intersect adjacent tangents, so chords never cut through the shell.
        for i in 0..n {
            let theta = first + (i as f32 + 0.5) * step;
            let (s, c) = theta.sin_cos();
            route.push(self.world((axis * c + other * s) / (step * 0.5).cos()));
        }
        route.push(end);
    }
}
impl Route {
    pub fn straight(a: Vec3, b: Vec3) -> Self {
        let mut r = Self::default();
        r.push(a);
        r.push(b);
        r
    }
    fn push(&mut self, p: Vec3) {
        if self.count > 0 {
            self.length += self.points[self.count - 1].distance(p);
        }
        self.points[self.count] = p;
        self.count += 1;
    }
    pub fn routed(a: Vec3, b: Vec3, body: Shell, shoulder: Option<Shell>) -> Self {
        let mut r = Self::straight(a, b);
        body.wrap(&mut r);
        if let Some(plate) = shoulder {
            plate.wrap(&mut r);
        }
        r
    }
    pub fn free(&self) -> Option<(Vec3, Vec3)> {
        (self.count >= 2).then(|| (self.points[0], self.points[1]))
    }
    pub fn wrapped(&self) -> f32 {
        self.free()
            .map_or(0., |(a, b)| (self.length - a.distance(b)).max(0.))
    }
    pub fn tip(&self) -> Option<Vec3> {
        self.count.checked_sub(1).map(|i| self.points[i])
    }
    pub fn sample(&self, mut distance: f32) -> Vec3 {
        for pair in self.points[..self.count].windows(2) {
            let span = pair[1].distance(pair[0]);
            if distance <= span {
                return pair[0].lerp(pair[1], (distance / span.max(1e-6)).clamp(0., 1.));
            }
            distance -= span;
        }
        self.tip().unwrap_or_default()
    }
    // Pay the hook end in along the old path. Moving the wrist cannot add
    // more cable or change the arrival tick.
    pub fn retract(&mut self, wrist: Vec3, travel: f32) {
        let remaining = self.length - travel;
        if remaining <= 0.00001 || self.count < 2 {
            *self = Self::default();
            return;
        }
        let offset = wrist - self.points[0];
        let tip = self.sample(remaining);
        let mut cut = travel;
        while self.count > 2 {
            let end = self.count - 1;
            let last = self.points[end].distance(self.points[end - 1]);
            if last > cut {
                break;
            }
            self.count -= 1;
            cut -= last;
        }
        self.points[self.count - 1] = tip;
        for v in &mut self.points[..self.count] {
            *v += offset;
        }
        self.length = remaining;
    }
    pub fn draw(&self, scene: &mut SceneManager, id: u32) {
        if self.length < 0.005 {
            scene.set_object_position(id, super::duel::BELOW);
            return;
        }
        let mut pose = [NodeTrs {
            translation: Vec3::ZERO,
            rotation: Quat::IDENTITY,
            scale: Vec3::ONE,
        }; LINKS + 1];
        let n = ((self.length / 0.067).ceil() as usize).clamp(1, LINKS);
        let step = self.length / n as f32;
        let width = (step / 0.085).clamp(0.24, 0.98);
        let grip = self.points[0];
        let mut previous = grip;
        for (i, bone) in pose[1..].iter_mut().enumerate() {
            if i >= n {
                bone.scale = Vec3::splat(0.0001);
                continue;
            }
            let next = self.sample((i + 1) as f32 * step);
            let d = next - previous;
            bone.translation = (previous + next) * 0.5 - grip;
            bone.rotation = Quat::from_rotation_arc(Vec3::Z, d.normalize_or(Vec3::Z));
            bone.scale = Vec3::new(width, width, d.length().max(0.001) * 1.24);
            previous = next;
        }
        scene.set_object_transform(id, grip, Vec3::ZERO, Vec3::ONE);
        scene.pose_model(id, &pose);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn wrapped_length_reduces_free_span_and_reels_with_the_wrist() {
        let shell = Shell {
            center: Vec3::ZERO,
            rotation: Quat::IDENTITY,
            radii: Vec3::ONE,
        };
        let mut route = Route::routed(Vec3::new(0.4, 0., 2.), -Vec3::Z, shell, None);
        assert!(route.wrapped() > 1. && route.length > 3.1);
        for i in 0..=100 {
            assert!(route.sample(route.length * (i as f32 / 100.)).length() >= 0.999);
        }
        let total = route.length;
        let travel = 11.5 / 90.;
        for tick in 1..=(total / travel).ceil() as usize {
            route.retract(Vec3::X * tick as f32 * 0.3, travel);
            assert!((route.length - (total - travel * tick as f32).max(0.)).abs() < 0.0001);
        }
        assert!(route.tip().is_none());
    }
}
