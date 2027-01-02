use glam::{Mat4, Vec2, Vec3, Vec4};
use std::f32::consts::{FRAC_PI_2, PI, TAU};
use std::fmt::Write as _;

const ROUND_STEPS: usize = 12;

/// Projects world-space debug geometry into SVG paths in CSS pixels.
pub(super) struct Wire {
    vp: Mat4,
    width: f32,
    height: f32,
    path: String,
    fill: String,
}

impl Wire {
    pub(super) fn new(vp: Mat4, width: f32, height: f32) -> Self {
        Self {
            vp,
            width,
            height,
            path: String::new(),
            fill: String::new(),
        }
    }

    pub(super) fn take(&mut self) -> String {
        std::mem::take(&mut self.path)
    }

    pub(super) fn take_fill(&mut self) -> String {
        std::mem::take(&mut self.fill)
    }

    fn valid_viewport(&self) -> bool {
        self.width.is_finite() && self.height.is_finite() && self.width > 0.0 && self.height > 0.0
    }

    fn project(&self, p: Vec4) -> Vec2 {
        let x = (1.0 + (p.x / p.w).clamp(-1.0, 1.0)) * 0.5 * self.width;
        let y = (1.0 - (p.y / p.w).clamp(-1.0, 1.0)) * 0.5 * self.height;
        Vec2::new(x, y)
    }

    fn clip_point(&self, p: Vec3) -> Vec4 {
        self.vp * p.extend(1.0)
    }

    pub(super) fn line(&mut self, a: Vec3, b: Vec3) {
        if !self.valid_viewport() {
            return;
        }
        let Some((a, b)) = clip_segment(self.clip_point(a), self.clip_point(b)) else {
            return;
        };
        let a = self.project(a);
        let b = self.project(b);
        let _ = write!(self.path, "M{:.1} {:.1}L{:.1} {:.1}", a.x, a.y, b.x, b.y);
    }

    pub(super) fn triangle(&mut self, [a, b, c]: [Vec3; 3]) {
        self.line(a, b);
        self.line(b, c);
        self.line(c, a);
        self.fill_face(&[a, b, c]);
    }

    pub(super) fn aabb(&mut self, min: Vec3, max: Vec3) {
        self.obb(Mat4::IDENTITY, min, max);
    }

    pub(super) fn obb(&mut self, frame: Mat4, min: Vec3, max: Vec3) {
        let corners: [Vec3; 8] = std::array::from_fn(|bits| {
            frame.transform_point3(Vec3::new(
                if bits & 1 == 0 { min.x } else { max.x },
                if bits & 2 == 0 { min.y } else { max.y },
                if bits & 4 == 0 { min.z } else { max.z },
            ))
        });
        for (i, &corner) in corners.iter().enumerate() {
            for axis in [1, 2, 4] {
                if i & axis == 0 {
                    self.line(corner, corners[i | axis]);
                }
            }
        }
        let mut points = Vec::new();
        for face in [
            [0, 1, 3, 2],
            [4, 5, 7, 6],
            [0, 1, 5, 4],
            [2, 3, 7, 6],
            [0, 2, 6, 4],
            [1, 3, 7, 5],
        ] {
            self.collect_face(&face.map(|i| corners[i]), &mut points);
        }
        self.fill_hull(points);
    }

    pub(super) fn sphere(&mut self, center: Vec3, radius: f32) {
        if radius.is_finite() && radius > 0.0 {
            for (u, v) in [(Vec3::X, Vec3::Y), (Vec3::Y, Vec3::Z), (Vec3::Z, Vec3::X)] {
                self.arc(center, u * radius, v * radius, TAU, ROUND_STEPS);
            }
            self.capsule_fill(
                center,
                center,
                Vec3::Y * radius,
                Vec3::X * radius,
                Vec3::Z * radius,
            );
        }
    }

    pub(super) fn capsule(&mut self, a: Vec3, b: Vec3, radius: f32) {
        if !radius.is_finite() || radius <= 0.0 || !a.is_finite() || !b.is_finite() {
            return;
        }
        let Some(axis) = (b - a).try_normalize() else {
            self.sphere(a, radius);
            return;
        };
        let (u, v) = perpendicular_axes(axis, radius);
        let axis = axis * radius;
        self.arc(a, u, v, TAU, ROUND_STEPS);
        self.arc(b, u, v, TAU, ROUND_STEPS);
        for radial in [u, v] {
            self.line(a + radial, b + radial);
            self.line(a - radial, b - radial);
            self.arc(a, radial, -axis, PI, 6);
            self.arc(b, radial, axis, PI, 6);
        }
        self.capsule_fill(a, b, axis, u, v);
    }

    #[cfg(test)]
    pub(super) fn hemisphere(&mut self, center: Vec3, axis: Vec3, radius: f32) {
        if !radius.is_finite() || radius <= 0.0 || !center.is_finite() {
            return;
        }
        let Some(axis) = axis.try_normalize() else {
            return;
        };
        let (u, v) = perpendicular_axes(axis, radius);
        let axis = axis * radius;
        self.arc(center, u, v, TAU, ROUND_STEPS);
        for radial in [u, v] {
            self.arc(center, radial, axis, PI, 6);
        }
        let ring = radial_ring(u, v);
        let mut points = Vec::new();
        self.collect_face(&ring.map(|offset| center + offset), &mut points);
        self.collect_dome(center, axis, &ring, &mut points);
        self.fill_hull(points);
    }

    pub(super) fn sector(
        &mut self,
        base: Vec3,
        radius: f32,
        height: f32,
        yaw: f32,
        half_angle: f32,
    ) {
        if ![radius, height, yaw, half_angle]
            .into_iter()
            .all(f32::is_finite)
            || radius <= 0.0
            || height < 0.0
            || half_angle <= 0.0
        {
            return;
        }
        let top = base + Vec3::Y * height;
        let half_angle = half_angle.min(PI);
        let start = yaw - half_angle;
        let (sin, cos) = start.sin_cos();
        let u = Vec3::new(sin, 0.0, cos) * radius;
        let v = Vec3::new(cos, 0.0, -sin) * radius;
        let steps = ((half_angle * 12.0 / PI).ceil() as usize * 2).max(4);
        let sweep = 2.0 * half_angle;
        let mut previous = u;
        for step in 1..=steps {
            let offset = arc_offset(u, v, sweep, step, steps);
            self.line(base + previous, base + offset);
            self.fill_face(&[base, base + previous, base + offset]);
            if height > 0.0 {
                self.line(top + previous, top + offset);
                self.fill_face(&[top, top + previous, top + offset]);
                self.fill_face(&[base + previous, base + offset, top + offset, top + previous]);
            }
            previous = offset;
        }
        if half_angle == PI {
            if height > 0.0 {
                for offset in [u, v, -u, -v] {
                    self.line(base + offset, top + offset);
                }
            }
        } else {
            for offset in [u, previous] {
                self.line(base, base + offset);
                if height > 0.0 {
                    self.line(top, top + offset);
                    self.line(base + offset, top + offset);
                    self.fill_face(&[base, base + offset, top + offset, top]);
                }
            }
            if height > 0.0 {
                self.line(base, top);
            }
        }
    }

    fn arc(&mut self, center: Vec3, u: Vec3, v: Vec3, sweep: f32, segments: usize) {
        let mut previous = center + u;
        for step in 1..=segments {
            let point = center + arc_offset(u, v, sweep, step, segments);
            self.line(previous, point);
            previous = point;
        }
    }

    fn capsule_fill(&mut self, a: Vec3, b: Vec3, axis: Vec3, u: Vec3, v: Vec3) {
        let ring = radial_ring(u, v);
        let mut points = Vec::new();
        self.collect_dome(a, -axis, &ring, &mut points);
        self.collect_dome(b, axis, &ring, &mut points);
        if a != b {
            self.collect_ring_strip(
                &ring.map(|offset| a + offset),
                &ring.map(|offset| b + offset),
                &mut points,
            );
        }
        self.fill_hull(points);
    }

    fn collect_dome(
        &self,
        center: Vec3,
        axis: Vec3,
        ring: &[Vec3; ROUND_STEPS],
        points: &mut Vec<Vec2>,
    ) {
        let mut previous = ring.map(|offset| center + offset);
        for angle in [FRAC_PI_2 / 3.0, FRAC_PI_2 * 2.0 / 3.0] {
            let (sin, cos) = angle.sin_cos();
            let next = ring.map(|offset| center + axis * sin + offset * cos);
            self.collect_ring_strip(&previous, &next, points);
            previous = next;
        }
        let pole = center + axis;
        for i in 0..ROUND_STEPS {
            self.collect_face(
                &[previous[i], previous[(i + 1) % ROUND_STEPS], pole],
                points,
            );
        }
    }

    fn collect_ring_strip(
        &self,
        a: &[Vec3; ROUND_STEPS],
        b: &[Vec3; ROUND_STEPS],
        points: &mut Vec<Vec2>,
    ) {
        for i in 0..ROUND_STEPS {
            let next = (i + 1) % ROUND_STEPS;
            self.collect_face(&[a[i], a[next], b[next], b[i]], points);
        }
    }

    fn fill_face(&mut self, face: &[Vec3]) {
        let mut points = Vec::new();
        self.collect_face(face, &mut points);
        self.fill_polygon(&mut points);
    }

    fn collect_face(&self, face: &[Vec3], points: &mut Vec<Vec2>) {
        if !self.valid_viewport() {
            return;
        }
        // A convex clipped face can gain at most one vertex per clip plane.
        let mut polygon = [Vec4::ZERO; ROUND_STEPS + CLIP_PLANES.len()];
        let mut clipped = polygon;
        let mut len = face.len();
        for (out, &p) in polygon.iter_mut().zip(face) {
            *out = self.clip_point(p);
        }
        if polygon[..len].iter().any(|p| !p.is_finite()) {
            return;
        }
        for plane in CLIP_PLANES {
            if polygon[..len].iter().all(|p| p.dot(plane) >= 0.0) {
                continue;
            }
            let mut last = polygon[len - 1];
            let mut last_distance = last.dot(plane);
            let mut count = 0;
            for &p in &polygon[..len] {
                let distance = p.dot(plane);
                if (last_distance < 0.0 && distance > 0.0)
                    || (last_distance > 0.0 && distance < 0.0)
                {
                    clipped[count] = last.lerp(p, last_distance / (last_distance - distance));
                    count += 1;
                }
                if distance >= 0.0 {
                    clipped[count] = p;
                    count += 1;
                }
                last = p;
                last_distance = distance;
            }
            if count < 3 {
                return;
            }
            std::mem::swap(&mut polygon, &mut clipped);
            len = count;
        }
        if polygon[..len].iter().all(|p| p.w > 0.0) {
            points.extend(
                polygon[..len]
                    .iter()
                    .map(|&p| (self.project(p) * 10.0).round() / 10.0),
            );
        }
    }

    fn fill_hull(&mut self, mut points: Vec<Vec2>) {
        points.sort_unstable_by(|a, b| a.x.total_cmp(&b.x).then(a.y.total_cmp(&b.y)));
        points.dedup();
        if points.len() < 3 {
            return;
        }
        let mut hull: Vec<Vec2> = Vec::new();
        let mut add_chain = |points: &mut dyn Iterator<Item = &Vec2>| {
            let start = hull.len();
            for &p in points {
                while hull.len() >= start + 2 {
                    let a = hull[hull.len() - 2];
                    let b = hull[hull.len() - 1];
                    if (b - a).perp_dot(p - b) > 0.0 {
                        break;
                    }
                    hull.pop();
                }
                hull.push(p);
            }
            hull.pop();
        };
        add_chain(&mut points.iter());
        add_chain(&mut points.iter().rev());
        self.fill_polygon(&mut hull);
    }

    fn fill_polygon(&mut self, points: &mut [Vec2]) {
        if points.len() < 3 {
            return;
        }
        let area: f32 = points
            .iter()
            .zip(points.iter().cycle().skip(1))
            .map(|(a, b)| a.perp_dot(*b))
            .sum();
        // Uniform winding makes all subpaths union under SVG's nonzero rule.
        if area.abs() < 0.001 {
            return;
        }
        if area < 0.0 {
            points.reverse();
        }
        self.fill.push('M');
        for p in points {
            let _ = write!(self.fill, "{:.1} {:.1} ", p.x, p.y);
        }
        self.fill.pop();
        self.fill.push('Z');
    }
}

fn perpendicular_axes(axis: Vec3, radius: f32) -> (Vec3, Vec3) {
    let reference = if axis.y.abs() < 0.9 { Vec3::Y } else { Vec3::X };
    let u = axis.cross(reference).normalize();
    (u * radius, axis.cross(u) * radius)
}

fn radial_ring(u: Vec3, v: Vec3) -> [Vec3; ROUND_STEPS] {
    std::array::from_fn(|step| arc_offset(u, v, TAU, step, ROUND_STEPS))
}

fn arc_offset(u: Vec3, v: Vec3, sweep: f32, step: usize, segments: usize) -> Vec3 {
    match (step == segments, sweep) {
        (true, TAU) => u,
        (true, PI) => -u,
        _ => {
            let (sin, cos) = (sweep * step as f32 / segments as f32).sin_cos();
            u * cos + v * sin
        }
    }
}

// The WGPU clip volume is -w <= x,y <= w and 0 <= z <= w.
const CLIP_PLANES: [Vec4; 6] = [
    Vec4::new(1.0, 0.0, 0.0, 1.0),
    Vec4::new(-1.0, 0.0, 0.0, 1.0),
    Vec4::new(0.0, 1.0, 0.0, 1.0),
    Vec4::new(0.0, -1.0, 0.0, 1.0),
    Vec4::new(0.0, 0.0, 1.0, 0.0),
    Vec4::new(0.0, 0.0, -1.0, 1.0),
];

fn clip_segment(a: Vec4, b: Vec4) -> Option<(Vec4, Vec4)> {
    if !a.is_finite() || !b.is_finite() {
        return None;
    }
    let (mut enter, mut exit) = (0.0_f32, 1.0_f32);
    for plane in CLIP_PLANES {
        let (da, db) = (a.dot(plane), b.dot(plane));
        if da < 0.0 && db < 0.0 {
            return None;
        }
        if da < 0.0 {
            enter = enter.max(da / (da - db));
        } else if db < 0.0 {
            exit = exit.min(da / (da - db));
        }
    }
    if enter > exit {
        return None;
    }
    let start = a.lerp(b, enter);
    let end = a.lerp(b, exit);
    (start.w > 0.0 && end.w > 0.0).then_some((start, end))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wire_clips_before_perspective_division() {
        let vp = glam::camera::rh::proj::directx::perspective_infinite(FRAC_PI_2, 1.0, 1.0);
        let mut wire = Wire::new(vp, 100.0, 100.0);
        wire.line(Vec3::new(0.0, 0.0, 1.0), Vec3::new(1.0, 0.0, -2.0));
        wire.line(Vec3::new(-4.0, 1.0, -2.0), Vec3::new(4.0, 1.0, -2.0));
        assert_eq!(wire.take(), "M83.3 50.0L75.0 50.0M0.0 25.0L100.0 25.0");
        assert!(wire.take().is_empty());
    }

    #[test]
    fn wire_rejects_outside_and_invalid_lines() {
        let mut wire = Wire::new(Mat4::IDENTITY, 100.0, 100.0);
        wire.line(Vec3::new(-2.0, 0.0, 0.5), Vec3::new(0.0, 3.0, 0.5));
        wire.line(Vec3::new(0.0, 0.0, 2.0), Vec3::new(1.0, 0.0, 3.0));
        wire.line(Vec3::splat(f32::NAN), Vec3::ZERO);
        assert!(wire.take().is_empty());
    }

    #[test]
    fn wire_fills_clipped_faces_and_normalizes_winding() {
        let vp = glam::camera::rh::proj::directx::perspective_infinite(FRAC_PI_2, 1.0, 1.0);
        let mut wire = Wire::new(vp, 100.0, 100.0);
        let a = Vec3::new(0.0, 2.0, 1.0);
        let b = Vec3::new(-1.0, 0.0, -2.0);
        let c = Vec3::new(1.0, 0.0, -2.0);
        wire.triangle([a, b, c]);
        let front = wire.take_fill();
        assert!(front.starts_with('M') && front.ends_with('Z'));
        assert!(wire.take_fill().is_empty());
        assert!(!wire.take().is_empty());
        wire.triangle([c, b, a]);
        let back = wire.take_fill();
        // Clipping can rotate the start vertex but preserves the normalized direction.
        let without_start = |path: &str| {
            path.trim_start_matches('M')
                .trim_end_matches('Z')
                .split(' ')
                .map(|part| part.parse::<f32>().unwrap())
                .collect::<Vec<_>>()
        };
        let front = without_start(&front);
        let back = without_start(&back);
        assert_eq!(front.len(), back.len());
        assert!((0..back.len())
            .step_by(2)
            .any(|start| { back[start..].iter().chain(&back[..start]).eq(front.iter()) }));
    }

    #[test]
    fn wire_fills_convex_volumes_and_sectors() {
        let mut wire = Wire::new(Mat4::IDENTITY, 100.0, 100.0);
        wire.aabb(Vec3::new(-0.2, -0.2, 0.2), Vec3::new(0.2, 0.2, 0.8));
        assert_eq!(
            wire.take_fill(),
            "M40.0 40.0 60.0 40.0 60.0 60.0 40.0 60.0Z"
        );
        let center = Vec3::Z * 0.5;
        wire.sphere(center, 0.2);
        wire.capsule(center, center + Vec3::X * 0.2, 0.2);
        wire.hemisphere(center, -Vec3::Z, 0.2);
        assert_eq!(wire.take_fill().matches('Z').count(), 3);
        wire.sector(center, 0.2, 0.3, PI, 0.5);
        assert!(wire.take_fill().matches('Z').count() >= 4);
    }
}
