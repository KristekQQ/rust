//! Aurelia's static convex world and real-time input / scaled-time locomotion.
use crate::rim_game::loadout::Hooks;
use glam::Vec3;
use serde::{Deserialize, Serialize};
#[path = "rim_physics.rs"]
pub(crate) mod physics;

const EPS: f32 = 1e-6;
const SUPPORT: f32 = 1e-4;
const RADIUS: f32 = 0.32;
const GRAVITY: f32 = 9.8;
const GRAPPLE_PULL: f32 = 34.;
const AIR_STEERING: f32 = 9.;
const GRAPPLE_MAX_SPEED: f32 = 22.;
const REEL_MAX_SPEED: f32 = GRAPPLE_MAX_SPEED + 10.;

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Bounds {
    pub min_x: f32,
    pub max_x: f32,
    pub min_y: f32,
    pub max_y: f32,
    pub min_z: f32,
    pub max_z: f32,
}
impl Bounds {
    fn min(self) -> Vec3 {
        Vec3::new(self.min_x, self.min_y, self.min_z)
    }
    fn max(self) -> Vec3 {
        Vec3::new(self.max_x, self.max_y, self.max_z)
    }
    fn points(a: Vec3, b: Vec3, pad: Vec3) -> Self {
        let lo = a.min(b) - pad;
        let hi = a.max(b) + pad;
        Self {
            min_x: lo.x,
            max_x: hi.x,
            min_y: lo.y,
            max_y: hi.y,
            min_z: lo.z,
            max_z: hi.z,
        }
    }
    fn overlaps(self, b: Self) -> bool {
        self.min().cmple(b.max()).all() && self.max().cmpge(b.min()).all()
    }
    fn union(self, b: Self) -> Self {
        Self::points(self.min().min(b.min()), self.max().max(b.max()), Vec3::ZERO)
    }
}
#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
pub struct Plane {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub d: f32,
}
impl Plane {
    fn normal(self) -> Vec3 {
        Vec3::new(self.x, self.y, self.z)
    }
}
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Shape {
    pub bounds: Bounds,
    pub planes: Vec<Plane>,
}
impl Shape {
    fn overlaps_body(&self, center: Vec3, half: f32) -> bool {
        self.planes.iter().all(|p| {
            p.normal().dot(center) < p.d + RADIUS * (p.x.abs() + p.z.abs()) + half * p.y.abs() - EPS
        })
    }
}
#[derive(Clone, Copy, Debug)]
pub struct Hit {
    pub fraction: f32,
    pub point: Vec3,
    pub normal: Vec3,
}
#[derive(Clone, Copy, Debug)]
pub struct MoveResult {
    pub position: Vec3,
    pub grounded: bool,
    pub hit_ceiling: bool,
}
struct Node {
    bounds: Bounds,
    start: usize,
    end: usize,
    children: Option<(usize, usize)>,
}
/// Cached median-split BVH. Queries visit leaves directly, with no heap allocation.
pub struct World {
    shapes: Vec<Shape>,
    // Only the tracked game that owns the worker needs a topology journal.
    pub(crate) physics_edits: Option<Vec<usize>>,
    indices: Vec<usize>,
    disabled: Vec<bool>,
    step_over: Vec<bool>,
    nodes: Vec<Node>,
    /// Optional clearance around protruding artwork. Only affects player
    /// movement and valid spawns, leaving aim and combat rays unchanged.
    pub(crate) body_guard: Option<Shape>,
    /// Moving grapple target. Kept out of the static acceleration structure.
    pub(crate) mobile: Option<Shape>,
}
impl World {
    pub fn new(mut shapes: Vec<Shape>) -> Result<Self, String> {
        for (i, s) in shapes.iter_mut().enumerate() {
            if !s.bounds.min().is_finite()
                || !s.bounds.max().is_finite()
                || !s.bounds.min().cmple(s.bounds.max()).all()
                || s.planes.len() < 4
            {
                return Err(format!("Invalid convex shape {i}"));
            }
            for p in &mut s.planes {
                let length = p.normal().length();
                if !length.is_finite() || length < EPS || !p.d.is_finite() {
                    return Err(format!("Invalid plane in shape {i}"));
                }
                p.x /= length;
                p.y /= length;
                p.z /= length;
                p.d /= length;
                // A supplied AABB must intersect each halfspace; otherwise it
                // cannot conservatively represent this convex object.
                let n = p.normal();
                let low = Vec3::new(
                    if n.x >= 0. {
                        s.bounds.min_x
                    } else {
                        s.bounds.max_x
                    },
                    if n.y >= 0. {
                        s.bounds.min_y
                    } else {
                        s.bounds.max_y
                    },
                    if n.z >= 0. {
                        s.bounds.min_z
                    } else {
                        s.bounds.max_z
                    },
                );
                if n.dot(low) > p.d + 1e-3 {
                    return Err(format!("Inconsistent bounds in shape {i}"));
                }
            }
        }
        Ok(Self::from_normalized(shapes))
    }
    fn from_normalized(shapes: Vec<Shape>) -> Self {
        let mut world = Self {
            physics_edits: None,
            indices: (0..shapes.len()).collect(),
            disabled: vec![false; shapes.len()],
            step_over: vec![false; shapes.len()],
            nodes: Vec::new(),
            body_guard: None,
            mobile: None,
            shapes,
        };
        if !world.shapes.is_empty() {
            world.build(0, world.shapes.len());
        }
        world
    }
    pub(crate) fn static_bounds(&self) -> impl Iterator<Item = Bounds> + '_ {
        self.shapes.iter().map(|shape| shape.bounds)
    }
    pub(crate) fn point_on_hulls(&self, point: Vec3, hulls: &[usize]) -> bool {
        hulls.iter().any(|&i| {
            self.shapes[i]
                .planes
                .iter()
                .all(|p| p.normal().dot(point) <= p.d + 0.035)
        })
    }
    pub(crate) fn buried_in_hull(&self, leaf: usize, point: Vec3) -> bool {
        !self.disabled[leaf]
            && self.shapes[leaf].planes.iter().all(|plane| {
                let eps = if plane.y < -0.999 { -0.001 } else { 0.001 };
                plane.normal().dot(point) < plane.d - eps
            })
    }
    /// Intersect a standing wall with one extra half-space. Its original
    /// BVH bounds remain conservative, and the original planes stay intact.
    pub(crate) fn cap_wall(&mut self, leaf: usize, normal: Vec3, d: f32) {
        if let Some(edits) = &mut self.physics_edits {
            edits.push(leaf);
        }
        self.shapes[leaf].planes.push(Plane {
            x: normal.x,
            y: normal.y,
            z: normal.z,
            d,
        });
    }
    pub(crate) fn uncap_wall(&mut self, leaf: usize) {
        if let Some(edits) = &mut self.physics_edits {
            edits.push(leaf);
        }
        self.shapes[leaf].planes.pop();
    }
    // A removed leaf cannot invalidate its ancestors' conservative bounds.
    // Keep indexes stable for the whole round, including simultaneous impacts.
    pub(crate) fn disable_hulls(&mut self, hulls: &[usize]) {
        for &index in hulls {
            if let Some(edits) = &mut self.physics_edits {
                edits.push(index);
            }
            self.disabled[index] = true;
        }
    }
    pub(crate) fn enable_hulls(&mut self, hulls: &[usize]) {
        for &index in hulls {
            if let Some(edits) = &mut self.physics_edits {
                edits.push(index);
            }
            self.disabled[index] = false;
            self.step_over[index] = false;
        }
    }
    pub(crate) fn set_step_over(&mut self, index: usize) {
        if let Some(edits) = &mut self.physics_edits {
            edits.push(index);
        }
        self.step_over[index] = true;
    }
    fn build(&mut self, start: usize, end: usize) -> usize {
        let bounds = self.indices[start + 1..end]
            .iter()
            .fold(self.shapes[self.indices[start]].bounds, |b, &i| {
                b.union(self.shapes[i].bounds)
            });
        let id = self.nodes.len();
        self.nodes.push(Node {
            bounds,
            start,
            end,
            children: None,
        });
        if end - start > 4 {
            let extent = bounds.max() - bounds.min();
            let axis = if extent.x >= extent.y && extent.x >= extent.z {
                0
            } else if extent.y >= extent.z {
                1
            } else {
                2
            };
            let shapes = &self.shapes;
            self.indices[start..end].sort_unstable_by(|&a, &b| {
                let aa = shapes[a].bounds;
                let bb = shapes[b].bounds;
                (aa.min()[axis] + aa.max()[axis]).total_cmp(&(bb.min()[axis] + bb.max()[axis]))
            });
            let mid = (start + end) / 2;
            let left = self.build(start, mid);
            let right = self.build(mid, end);
            self.nodes[id].children = Some((left, right));
        }
        id
    }
    fn visit(&self, id: usize, bounds: Bounds, f: &mut impl FnMut(usize, &Shape)) {
        let node = &self.nodes[id];
        if !node.bounds.overlaps(bounds) {
            return;
        }
        if let Some((a, b)) = node.children {
            self.visit(a, bounds, f);
            self.visit(b, bounds, f);
        } else {
            for &i in &self.indices[node.start..node.end] {
                let shape = &self.shapes[i];
                if !self.disabled[i] && shape.bounds.overlaps(bounds) {
                    f(i, shape);
                }
            }
        }
    }
    /// Update the two existing convex boxes in place. Compute from the absolute
    /// pose, so long fights do not accumulate drift in the moving planes.
    pub(crate) fn pose_target(&mut self, origin: Vec3, facing: glam::Quat, scale: f32) {
        let right = facing * Vec3::X;
        let front = facing * Vec3::Z;
        let half = (right.abs() * 1.1 + front.abs() * 0.87) * scale;
        for (shape, offset) in [(&mut self.mobile, 0.), (&mut self.body_guard, 0.30)] {
            let Some(shape) = shape else { continue };
            let center = origin + front * (offset * scale);
            shape.bounds.min_x = center.x - half.x;
            shape.bounds.max_x = center.x + half.x;
            shape.bounds.min_z = center.z - half.z;
            shape.bounds.max_z = center.z + half.z;
            // Pairs of X,Y,Z planes from warden_body. Y stays upright.
            for (i, n, radius) in [(0, right, 1.1), (4, front, 0.87)] {
                for (j, normal) in [(i, n), (i + 1, -n)] {
                    shape.planes[j] = Plane {
                        x: normal.x,
                        y: 0.,
                        z: normal.z,
                        d: normal.dot(center) + radius * scale,
                    };
                }
            }
        }
    }
    /// Both proxies stay vertical with their feet at min_y.
    pub(crate) fn lower_target(&mut self, ratio: f32) {
        for shape in [&mut self.mobile, &mut self.body_guard]
            .into_iter()
            .flatten()
        {
            let b = &mut shape.bounds;
            b.max_y = b.min_y + (b.max_y - b.min_y) * ratio;
            for plane in &mut shape.planes {
                if plane.y > 0. {
                    plane.d = b.max_y;
                }
            }
        }
    }
    fn query(&self, bounds: Bounds, body: bool, mut f: impl FnMut(&Shape)) {
        if let Some(shape) = self.mobile.as_ref().filter(|s| s.bounds.overlaps(bounds)) {
            f(shape);
        }
        if body {
            if let Some(guard) = self
                .body_guard
                .as_ref()
                .filter(|s| s.bounds.overlaps(bounds))
            {
                f(guard);
            }
        }
        if !self.nodes.is_empty() {
            self.visit(0, bounds, &mut |_, shape| f(shape));
        }
    }
    fn sweep(
        &self,
        center: Vec3,
        delta: Vec3,
        height: f32,
        radius: f32,
        body: bool,
    ) -> Option<Hit> {
        let bounds = Bounds::points(
            center,
            center + delta,
            Vec3::new(radius + EPS, height / 2. + EPS, radius + EPS),
        );
        let mut nearest: Option<Hit> = None;
        self.query(bounds, body, |shape| {
            if let Some(hit) = clip(center, delta, shape, height, radius, body) {
                if nearest.is_none_or(|n| hit.fraction < n.fraction) {
                    nearest = Some(hit);
                }
            }
        });
        nearest
    }
    pub(crate) fn static_candidates(
        &self,
        lo: Vec3,
        hi: Vec3,
        mut f: impl FnMut(usize, Vec3, Vec3),
    ) {
        if !self.nodes.is_empty() {
            self.visit(0, Bounds::points(lo, hi, Vec3::ZERO), &mut |i, s| {
                f(i, s.bounds.min(), s.bounds.max())
            });
        }
    }

    /// Keep the static leaf index so a strike can invalidate precisely its
    /// owning building. The floor, mobile proxies and guard are never rebound.
    pub(crate) fn static_sweep(
        &self,
        center: Vec3,
        delta: Vec3,
        half: f32,
        radius: f32,
    ) -> Option<(usize, Hit)> {
        self.sweep_solids(center, delta, half, radius, false)
    }
    fn sweep_solids(
        &self,
        center: Vec3,
        delta: Vec3,
        half: f32,
        radius: f32,
        giant: bool,
    ) -> Option<(usize, Hit)> {
        if self.nodes.is_empty() {
            return None;
        }
        let pad = Vec3::new(radius, half, radius) + Vec3::splat(0.001);
        let mut first: Option<(usize, Hit)> = None;
        self.visit(
            0,
            Bounds::points(center, center + delta, pad),
            &mut |index, s| {
                if giant && self.step_over[index] {
                    return;
                }
                if let Some(hit) = clip(center, delta, s, half * 2., radius, true) {
                    if first.is_none_or(|(_, old)| hit.fraction < old.fraction) {
                        first = Some((index, hit));
                    }
                }
            },
        );
        first
    }

    /// The actor can break the contacted leaf and retry the remaining
    /// displacement. Solid architecture still uses ordinary sliding.
    pub(crate) fn slide_static(
        &mut self,
        origin: Vec3,
        goal: Vec3,
        scale: f32,
        mut break_hit: impl FnMut(&mut Self, usize, Vec3) -> bool,
    ) -> Vec3 {
        let half = 3.1 * scale;
        let radius = 1.14 * scale;
        let mut at = origin;
        let mut delta = goal - origin;
        for _ in 0..3 {
            if delta.length_squared() < 1e-12 || self.nodes.is_empty() {
                break;
            }
            let center = at + Vec3::Y * (half + 0.02 * scale);
            let Some((index, hit)) = self.sweep_solids(center, delta, half, radius, true) else {
                at += delta;
                break;
            };
            if break_hit(self, index, hit.point - hit.normal * radius) {
                continue;
            }
            at += delta * (hit.fraction - 0.0005).max(0.);
            let n = hit.normal.with_y(0.).normalize_or_zero();
            if n == Vec3::ZERO {
                break;
            }
            delta *= 1. - hit.fraction;
            delta -= n * delta.dot(n).min(0.);
        }
        at
    }
    pub fn cast(&self, from: Vec3, to: Vec3) -> Option<Hit> {
        if !from.is_finite() || !to.is_finite() {
            return None;
        }
        self.sweep(from, to - from, 0., 0., false)
    }
    /// Walk short BVH queries along the ray up to the edge of the authored
    /// course. A single huge diagonal AABB would visit most of the level.
    #[cfg(any(target_arch = "wasm32", feature = "native-render"))]
    pub(crate) fn course_hit(&self, from: Vec3, aim: Vec3) -> Option<Hit> {
        let bounds = self.nodes.first()?.bounds;
        let mut start = from;
        let max_distance = (bounds.max() - from)
            .abs()
            .max((bounds.min() - from).abs())
            .length();
        for _ in 0..=(max_distance / 26.) as usize {
            let end = start + aim * 26.;
            if !bounds.overlaps(Bounds::points(start, end, Vec3::splat(0.001))) {
                // A swing can start just outside the outer row of buildings.
                start = end;
                continue;
            }
            if let Some(hit) = self.cast(start, end) {
                return Some(hit);
            }
            start = end;
        }
        None
    }
    fn in_bounds(&self, feet: Vec3) -> bool {
        // Only the outdoor swing course extends beyond the original arena.
        // Use the baked geometry plus room to swing past its outermost towers.
        if self.body_guard.is_some() {
            if let Some(root) = self.nodes.first() {
                let b = &root.bounds;
                return feet.x > b.min_x - 8.
                    && feet.x < b.max_x + 8.
                    && feet.z > b.min_z - 8.
                    && feet.z < b.max_z + 8.;
            }
        }
        feet.x > -78. && feet.x < 78. && feet.z > -82. && feet.z < 60.
    }
    pub fn clear(&self, feet: Vec3, height: f32) -> bool {
        if !feet.is_finite() || !height.is_finite() || height <= 0. || !self.in_bounds(feet) {
            return false;
        }
        let center = feet + Vec3::Y * height / 2.;
        let bounds = Bounds::points(center, center, Vec3::new(RADIUS, height / 2., RADIUS));
        let mut clear = true;
        self.query(bounds, true, |s| {
            if s.overlaps_body(center, height * 0.5) {
                clear = false;
            }
        });
        clear
    }
    /// A sweep starting inside solid rock hits at t=0 in *every* direction.
    /// Resolve overlap before integrating the tracked body, using the nearest
    /// free face of a convex solid. Touching a wall is not penetration.
    pub(crate) fn course_clearance(&self, feet: Vec3, height: f32) -> Vec3 {
        if self.clear(feet, height) || !self.in_bounds(feet) {
            return feet;
        }
        self.resolve_overlap(feet, height, 3.)
    }
    fn resolve_overlap(&self, feet: Vec3, height: f32, limit: f32) -> Vec3 {
        let half = height * 0.5;
        let center = feet + Vec3::Y * half;
        let bounds = Bounds::points(center, center, Vec3::new(RADIUS, half, RADIUS));
        let mut best = feet;
        let mut distance = f32::INFINITY;
        self.query(bounds, true, |shape| {
            let depth = |p: &Plane| {
                p.d + RADIUS * (p.x.abs() + p.z.abs()) + half * p.y.abs() - p.normal().dot(center)
            };
            if shape.planes.iter().any(|p| depth(p) <= EPS) {
                return;
            }
            for plane in &shape.planes {
                let d = depth(plane) + 0.00005;
                if d >= distance || d > limit || plane.y < -0.5 {
                    continue;
                }
                let candidate = feet + plane.normal() * d;
                if self.clear(candidate, height) {
                    best = candidate;
                    distance = d;
                }
            }
        });
        // A cap can cover the nearest face of the solid we started in.
        // Look for a free top above the stack, then settle onto its surface.
        if best == feet {
            let step = limit / 12.;
            for i in 1..=12 {
                let raised = feet + Vec3::Y * (i as f32 * step);
                if self.clear(raised, height) {
                    let top = self.move_body(raised, Vec3::NEG_Y * step, height);
                    if self.clear(top.position, height) {
                        return top.position;
                    }
                }
            }
        }
        best
    }
    #[cfg(any(target_arch = "wasm32", feature = "native-render"))]
    pub(crate) fn safe_landing(&self, feet: Vec3) -> bool {
        if feet.y < -0.02 || !self.clear(feet, 2.5) {
            return false;
        }
        // Require headroom, solid footing and clearance on all four sides.
        [Vec3::X, Vec3::NEG_X, Vec3::Z, Vec3::NEG_Z]
            .into_iter()
            .all(|dir| {
                let at = feet + dir * 0.55;
                self.clear(at, 2.5)
                    && self
                        .cast(at + Vec3::Y * 0.06, at - Vec3::Y * 0.10)
                        .is_some_and(|hit| hit.normal.y > 0.75)
            })
    }
    fn wall_normal(&self, feet: Vec3, height: f32) -> Option<Vec3> {
        let center = feet + Vec3::Y * height * 0.5;
        [Vec3::X, Vec3::NEG_X, Vec3::Z, Vec3::NEG_Z]
            .into_iter()
            .filter_map(|dir| self.sweep(center, dir * 0.095, height, RADIUS, true))
            .filter(|hit| hit.normal.y.abs() < 0.45)
            .min_by(|a, b| a.fraction.total_cmp(&b.fraction))
            .map(|hit| hit.normal.with_y(0.).normalize_or_zero())
    }
    pub fn move_body(&self, feet: Vec3, delta: Vec3, height: f32) -> MoveResult {
        if !feet.is_finite() || !delta.is_finite() || !height.is_finite() || height <= 0. {
            return MoveResult {
                position: feet,
                grounded: false,
                hit_ceiling: false,
            };
        }
        let mut center = feet + Vec3::Y * height / 2.;
        let mut remaining = delta;
        let mut ceiling = false;
        for _ in 0..4 {
            if remaining.length() < EPS {
                break;
            }
            let Some(hit) = self.sweep(center, remaining, height, RADIUS, true) else {
                center += remaining;
                break;
            };
            center += remaining * hit.fraction;
            ceiling |= hit.normal.y < -0.5;
            remaining *= 1. - hit.fraction;
            if hit.normal.y > 0.5
                && remaining.y <= 0.
                && remaining.x.abs() + remaining.z.abs() < EPS
            {
                break;
            }
            let inward = remaining.dot(hit.normal);
            if inward < 0. {
                remaining -= hit.normal * inward;
            } else {
                break;
            }
        }
        let support = self
            .sweep(center, -Vec3::Y * SUPPORT, height, RADIUS, true)
            .filter(|h| h.normal.y > 0.5);
        if let Some(hit) = support {
            if delta.y <= 0. {
                center.y -= SUPPORT * hit.fraction;
            }
        }
        MoveResult {
            position: center - Vec3::Y * height / 2.,
            grounded: support.is_some(),
            hit_ceiling: ceiling,
        }
    }
}
fn clip(
    start: Vec3,
    delta: Vec3,
    shape: &Shape,
    height: f32,
    radius: f32,
    body: bool,
) -> Option<Hit> {
    let mut enter: f32 = 0.;
    let mut exit: f32 = 1.;
    let mut normal = None;
    let mut inside = true;
    let mut closest = f32::NEG_INFINITY;
    let mut closest_normal = Vec3::Y;
    for p in &shape.planes {
        let n = p.normal();
        let distance =
            n.dot(start) - p.d - radius * (p.x.abs() + p.z.abs()) - height / 2. * p.y.abs();
        let speed = n.dot(delta);
        if distance >= -EPS {
            inside = false;
        }
        if distance > closest {
            closest = distance;
            closest_normal = n;
        }
        if speed.abs() < EPS {
            if distance > EPS || (body && distance >= -EPS) {
                return None;
            }
            continue;
        }
        // At f32 precision a resting contact may lie either side of its
        // plane by less than EPS. Treat that entire band as time zero,
        // avoiding a gap between the inside and entering cases.
        let t = if distance.abs() <= EPS {
            0.
        } else {
            -distance / speed
        };
        if speed < 0. {
            if t >= enter - EPS {
                enter = enter.max(t);
                normal = Some(n);
            }
        } else {
            exit = exit.min(t);
        }
        if enter > exit + EPS {
            return None;
        }
    }
    if inside {
        // An existing overlap must not lock the player in both directions.
        // An outward step monotonically reduces depth in this convex solid.
        // Rays still stop in the material even when cast toward its exterior.
        if body && delta.dot(closest_normal) > EPS {
            return None;
        }
        return Some(Hit {
            fraction: 0.,
            point: start,
            normal: closest_normal,
        });
    }
    let normal = normal?;
    if enter < -EPS || enter > 1. + EPS || exit < 0. || (body && exit <= enter.max(0.) + EPS) {
        return None;
    }
    let fraction = enter.clamp(0., 1.);
    Some(Hit {
        fraction,
        point: start + delta * fraction,
        normal,
    })
}

#[cfg(any(target_arch = "wasm32", feature = "native-render"))]
#[path = "rim_xr_hands.rs"]
mod xr_hands;
#[cfg(any(target_arch = "wasm32", feature = "native-render"))]
use xr_hands::{HandSwing, Pull};

#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
struct Winch {
    length: f32,
    stop: f32,
    engagement: f32,
}

#[derive(Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
enum Reel {
    #[default]
    Free,
    #[cfg(any(target_arch = "wasm32", feature = "native-render"))]
    Held { power: f32 },
}
impl Reel {
    fn power(self) -> f32 {
        match self {
            #[cfg(any(target_arch = "wasm32", feature = "native-render"))]
            Self::Held { power } => power,
            Self::Free => 0.,
        }
    }
}

pub struct Player {
    pub position: Vec3,
    pub yaw: f32,
    pub pitch: f32,
    pub stamina: f32,
    pub aiming: bool,
    pub target: Option<Vec3>,
    pub jump_count: u32,
    pub dash_count: u32,
    pub hooks: [Option<Vec3>; 2],
    pub(crate) hook_tuning: Hooks,
    /// Detached tips in world coordinates. Only attached hooks apply forces.
    pub returning: [Option<Vec3>; 2],
    return_offset: [Option<Vec3>; 2],
    #[cfg(any(target_arch = "wasm32", feature = "native-render"))]
    xr_hook_armed: [bool; 2],
    #[cfg(any(target_arch = "wasm32", feature = "native-render"))]
    pub xr_hook_target: [Option<Vec3>; 2],
    /// In-flight tip and intended surface. No traction before impact.
    #[cfg(any(target_arch = "wasm32", feature = "native-render"))]
    pub xr_outbound: [Option<(Vec3, Vec3)>; 2],
    #[cfg(any(target_arch = "wasm32", feature = "native-render"))]
    pub xr_blade_hits: [u32; 2],
    #[cfg(any(target_arch = "wasm32", feature = "native-render"))]
    xr_grip_gap: [f32; 2],
    #[cfg(any(target_arch = "wasm32", feature = "native-render"))]
    swings: [HandSwing; 2],
    #[cfg(any(target_arch = "wasm32", feature = "native-render"))]
    pulls: [Pull; 2],
    #[cfg(any(target_arch = "wasm32", feature = "native-render"))]
    pub xr_tugs: [u32; 2],
    /// Local wrist socket, world endpoint and whether the aim found a surface.
    #[cfg(any(target_arch = "wasm32", feature = "native-render"))]
    pub xr_pointer: [Option<(Vec3, Vec3, bool)>; 2],
    practice: bool,
    grapple_flight: bool,
    pub(crate) swing_course: bool,
    // Length paid out by each scenery hook. Boss holds keep the precision brake.
    winch: [Option<Winch>; 2],
    reels: [Reel; 2],
    aim_pressed: bool,
    velocity: Vec3,
    airborne: bool,
    regen_delay: f32,
    spent: u32,
    dash_remaining: f32,
    dash_direction: Vec3,
    dash_distance: f32,
    body_height: f32,
}
impl Player {
    pub fn new(position: Vec3) -> Self {
        Self {
            position,
            yaw: 0.,
            pitch: 0.,
            stamina: 4.,
            aiming: false,
            target: None,
            jump_count: 0,
            dash_count: 0,
            hooks: [None; 2],
            hook_tuning: Hooks::default(),
            returning: [None; 2],
            return_offset: [None; 2],
            #[cfg(any(target_arch = "wasm32", feature = "native-render"))]
            xr_hook_armed: [false; 2],
            #[cfg(any(target_arch = "wasm32", feature = "native-render"))]
            xr_hook_target: [None; 2],
            #[cfg(any(target_arch = "wasm32", feature = "native-render"))]
            xr_outbound: [None; 2],
            #[cfg(any(target_arch = "wasm32", feature = "native-render"))]
            xr_blade_hits: [0; 2],
            #[cfg(any(target_arch = "wasm32", feature = "native-render"))]
            xr_grip_gap: [0.; 2],
            #[cfg(any(target_arch = "wasm32", feature = "native-render"))]
            swings: Default::default(),
            #[cfg(any(target_arch = "wasm32", feature = "native-render"))]
            pulls: Default::default(),
            #[cfg(any(target_arch = "wasm32", feature = "native-render"))]
            xr_tugs: [0; 2],
            #[cfg(any(target_arch = "wasm32", feature = "native-render"))]
            xr_pointer: [None; 2],
            practice: false,
            grapple_flight: false,
            swing_course: false,
            winch: [None; 2],
            reels: [Reel::Free; 2],
            aim_pressed: false,
            velocity: Vec3::ZERO,
            airborne: false,
            regen_delay: 0.,
            spent: 0,
            dash_remaining: 0.,
            dash_direction: Vec3::ZERO,
            dash_distance: 0.,
            body_height: 1.7,
        }
    }
    pub fn forward(&self) -> Vec3 {
        Vec3::new(
            -self.yaw.sin() * self.pitch.cos(),
            self.pitch.sin(),
            -self.yaw.cos() * self.pitch.cos(),
        )
    }
    pub fn head(&self, height: f32) -> Vec3 {
        self.position + Vec3::Y * height
    }
    /// The new solid may be much taller in the tracked arena. Extend the
    /// search only for an actual overlap with that leaf, never for a nearby
    /// wall or the moving boss. Normal XR clearance keeps its original limit.
    pub(crate) fn clear_new_hull(&mut self, world: &World, leaf: usize, scale: f32) {
        let half = self.body_height * 0.5;
        let center = self.position + Vec3::Y * half;
        if world.shapes[leaf].overlaps_body(center, half) {
            let free = world.resolve_overlap(self.position, self.body_height, 3. * scale.max(1.));
            if free != self.position {
                self.position = free;
                // The tracked origin is rebased after the duel tick. Do not
                // score a swing or a chain tug across the discontinuity.
                #[cfg(any(target_arch = "wasm32", feature = "native-render"))]
                self.reset_xr_hand_motion();
            }
        }
    }
    /// Delay expansion under a low ceiling. The tracked eye pose is untouched.
    pub(crate) fn xr_body_height(&self, world: &World, measured: f32) -> f32 {
        let height = measured.clamp(0.6, 2.5);
        if self.swing_course && height > self.body_height && !world.clear(self.position, height) {
            self.body_height
        } else {
            height
        }
    }
    pub fn set_practice(&mut self) {
        self.practice = true;
    }
    /// Feed a moving-anchor constraint back into the ordinary free-flight
    /// integrator. Releasing a grapple preserves the actual exit velocity.
    pub(crate) fn carry_flight(&mut self, velocity: Vec3) {
        self.velocity = velocity;
        self.grapple_flight = true;
        self.airborne = true;
    }
    #[cfg(any(target_arch = "wasm32", feature = "native-render"))]
    pub(crate) fn on_carapace(&mut self) {
        self.airborne = false;
        self.grapple_flight = false;
        self.velocity = Vec3::ZERO;
    }
    pub fn grounded(&self) -> bool {
        !self.airborne
    }
    fn spend(&mut self) -> bool {
        if self.stamina < 1. - EPS {
            return false;
        }
        self.stamina = (self.stamina - 1.).max(0.);
        self.regen_delay = 2.;
        self.spent += 1;
        true
    }
    pub(crate) fn scenery_tip(&self, hand: usize) -> Option<Vec3> {
        #[cfg(any(target_arch = "wasm32", feature = "native-render"))]
        if let Some((_, target)) = self.xr_outbound[hand] {
            return Some(target);
        }
        self.winch[hand].and(self.hooks[hand])
    }
    pub(crate) fn release_hook(&mut self, hand: usize, socket: Option<Vec3>) {
        self.reels[hand] = Reel::Free;
        let tip = self.hooks[hand].take().filter(|_| self.swing_course);
        self.winch[hand] = None;
        #[cfg(any(target_arch = "wasm32", feature = "native-render"))]
        let tip = tip.or(self.xr_outbound[hand].take().map(|(at, _)| at));
        // Repeated samples with the grip open must never restart the spool.
        if let Some(tip) = tip {
            self.returning[hand] = Some(tip);
            self.return_offset[hand] = socket.map(|base| tip - base);
        }
    }
    /// Pay in cable relative to the moving wrist on the real equipment clock.
    /// The release length sets the duration, even if the player outflies the tip.
    pub(crate) fn reel(&mut self, hand: usize, socket: Vec3, dt: f32) {
        let Some(tip) = self.returning[hand] else {
            return;
        };
        // A release during pose loss uses the first valid wrist sample.
        let offset = self.return_offset[hand].unwrap_or(tip - socket);
        let length = offset.length();
        let remaining = length - self.hook_tuning.return_mps * dt;
        if remaining <= 1e-4 {
            self.returning[hand] = None;
            self.return_offset[hand] = None;
        } else {
            let offset = offset * (remaining / length);
            self.return_offset[hand] = Some(offset);
            self.returning[hand] = Some(socket + offset);
        }
    }
    pub fn reset_input(&mut self) {
        self.returning = [None; 2];
        self.return_offset = [None; 2];
        self.hooks = [None; 2];
        self.winch = [None; 2];
        #[cfg(any(target_arch = "wasm32", feature = "native-render"))]
        self.clear_xr_grapples();
        self.aim_pressed = false;
        self.aiming = false;
        self.target = None;
        self.dash_remaining = 0.;
    }
    #[cfg(any(target_arch = "wasm32", feature = "native-render"))]
    pub(crate) fn clear_xr_grapples(&mut self) {
        self.returning = [None; 2];
        self.return_offset = [None; 2];
        self.hooks = [None; 2];
        self.xr_hook_armed = [false; 2];
        self.reels = [Reel::Free; 2];
        self.xr_hook_target = [None; 2];
        self.xr_outbound = [None; 2];
        self.xr_grip_gap = [0.; 2];
        self.winch = [None; 2];
        self.xr_pointer = [None; 2];
        self.reset_xr_hand_motion();
    }
    #[cfg(any(target_arch = "wasm32", feature = "native-render"))]
    pub(crate) fn reset_xr_hand_motion(&mut self) {
        self.swings = Default::default();
        self.pulls = Default::default();
    }
    #[cfg(any(target_arch = "wasm32", feature = "native-render"))]
    pub fn xr_hook_ready(&self, hand: usize) -> bool {
        self.xr_hook_armed[hand] && self.hooks[hand].is_none() && self.xr_outbound[hand].is_none()
    }
    /// An existing line survives a short pose dropout. Never cast from a stale pose.
    #[cfg(any(target_arch = "wasm32", feature = "native-render"))]
    pub(crate) fn xr_hold_gap(
        &mut self,
        hand: usize,
        pose: bool,
        squeeze: Option<f32>,
        dt: f32,
    ) -> bool {
        // A release is authoritative even during a brief pose dropout.
        // Do not lose the returning tip or wait for tracking to come back.
        if self.swing_course && !pose && squeeze.is_some_and(|v| v.is_finite() && v <= 0.4) {
            self.release_hook(hand, None);
            self.xr_hook_armed[hand] = false;
            self.xr_grip_gap[hand] = 0.;
            return true;
        }
        if self.swing_course
            && (self.hooks[hand].is_some() || self.xr_outbound[hand].is_some())
            && !pose
            && squeeze.is_some_and(|v| v.is_finite())
        {
            self.xr_grip_gap[hand] += dt;
            return self.xr_grip_gap[hand] <= 0.10;
        }
        self.xr_grip_gap[hand] = 0.;
        false
    }
    /// Require a tracked release after a shot, recenter or loss of tracking.
    /// The open course can keep aiming while held until a surface is found.
    #[cfg(any(target_arch = "wasm32", feature = "native-render"))]
    pub(crate) fn xr_hook_press(
        &mut self,
        hand: usize,
        squeeze: Option<f32>,
        socket: Option<Vec3>,
    ) -> bool {
        let Some(squeeze) = squeeze.filter(|value| value.is_finite()) else {
            self.hooks[hand] = None;
            self.winch[hand] = None;
            self.returning[hand] = None;
            self.return_offset[hand] = None;
            self.xr_outbound[hand] = None;
            self.xr_hook_armed[hand] = false;
            self.reels[hand] = Reel::Free;
            return false;
        };
        // Hold to pull, release to immediately retract (also in mid-flight).
        // Each grip has its own hysteresis. A new held press during the return
        // can fire only once the tip reaches the wrist, using the live aim.
        if squeeze <= 0.4 {
            self.release_hook(hand, socket);
            self.xr_hook_armed[hand] = true;
            return false;
        }
        let pressed = squeeze >= 0.55 && std::mem::take(&mut self.xr_hook_armed[hand]);
        if !self.swing_course {
            return pressed;
        }
        if pressed || matches!(self.reels[hand], Reel::Held { .. }) {
            self.reels[hand] = Reel::Held {
                power: ((squeeze - 0.60) / 0.40).clamp(0., 1.),
            };
            return self.hooks[hand].is_none()
                && self.xr_outbound[hand].is_none()
                && self.returning[hand].is_none();
        }
        false
    }
    fn reel_power(&self) -> f32 {
        self.reels[0].power().max(self.reels[1].power())
    }
    pub(crate) fn press_aim(&mut self) {
        self.aim_pressed = true;
    }
    pub fn teleport(&mut self, world: &World, target: Vec3) -> bool {
        if !world.clear(target, self.body_height) {
            return false;
        }
        self.position = target;
        self.velocity = Vec3::ZERO;
        self.airborne = self.practice
            && !world
                .move_body(target, Vec3::ZERO, self.body_height)
                .grounded;
        self.grapple_flight = false;
        self.reset_input();
        true
    }
    fn aim_target(&self, world: &World, height: f32, ray: Option<(Vec3, Vec3)>) -> Option<Vec3> {
        let (origin, direction) = ray.unwrap_or((self.head(height), self.forward()));
        if !origin.is_finite()
            || !direction.is_finite()
            || direction.length_squared() < EPS
            || origin.y <= self.position.y + 0.15
        {
            return None;
        }
        if origin.distance_squared(self.head(height)) > EPS
            && world.cast(self.head(height), origin).is_some()
        {
            return None;
        }
        let velocity = direction.normalize() * 22.;
        let mut previous = origin;
        for i in 1..=720 {
            let time = i as f32 / 120.;
            let next = origin + velocity * time - Vec3::Y * (0.5 * GRAVITY * time * time);
            if let Some(hit) = world.cast(previous, next) {
                let impact_time = (i as f32 - 1. + hit.fraction) / 120.;
                if hit.normal.y > 0.55 && velocity.y - GRAVITY * impact_time < 0. {
                    let target = hit.point
                        + Vec3::Y
                            * (RADIUS * (hit.normal.x.abs() + hit.normal.z.abs()) / hit.normal.y
                                + 1e-4);
                    if Vec3::new(target.x - self.position.x, 0., target.z - self.position.z)
                        .length()
                        <= 35.
                        && world.clear(target, height)
                    {
                        return Some(target);
                    }
                }
                return None;
            }
            previous = next;
            if next.y < -0.5 {
                break;
            }
        }
        None
    }
    fn launch(&mut self, target: Vec3) {
        let height = self.position.y.max(0.);
        let target_height = target.y.max(0.);
        let distance =
            Vec3::new(target.x - self.position.x, 0., target.z - self.position.z).length();
        let rise = (distance * 0.16).clamp(0.8, 2.2) + (target_height - height).max(0.) * 0.8;
        let apex = height.max(target_height) + rise;
        let vy = (2. * GRAVITY * (apex - height)).sqrt();
        let duration = vy / GRAVITY + (2. * (apex - target_height) / GRAVITY).sqrt();
        self.velocity = Vec3::new(
            (target.x - self.position.x) / duration,
            vy,
            (target.z - self.position.z) / duration,
        );
        self.airborne = true;
        self.dash_remaining = 0.;
        self.jump_count += 1;
    }
    pub(crate) fn set_winch(&mut self, hand: usize, length: Option<f32>) {
        // Preserve the long swing's braking distance. On a wall closer
        // than six metres the spool still needs travel to lift the player.
        self.winch[hand] = length.map(|length| Winch {
            length,
            stop: (length - 4.).clamp(0.65, 6.),
            engagement: 0.,
        });
    }
    // Only scenery anchors have a winch. A soft grip retains the original
    // swing, full analog squeeze selects the character's maximum gear.
    fn winch_ratio(&self, hand: usize) -> f32 {
        if self.winch[hand].is_some() && self.hooks[hand].is_some() {
            1. + (self.hook_tuning.wall_ratio - 1.) * self.reels[hand].power()
        } else {
            1.
        }
    }
    fn wall_ratio(&self) -> f32 {
        self.winch_ratio(0).max(self.winch_ratio(1))
    }
    pub(crate) fn swinging(&self) -> bool {
        (0..2).any(|i| self.hooks[i].is_some() && self.winch[i].is_some())
    }
    pub(crate) fn flight_speed(&self) -> f32 {
        if self.grapple_flight {
            self.velocity.length()
        } else {
            0.
        }
    }
    pub(crate) fn diving(&self) -> bool {
        self.swing_course
            && self.airborne
            && self.flight_speed() >= 10.
            && self.velocity.dot(self.forward()) > 5.
    }
    fn swing_pull(&mut self, hooks: [Option<Vec3>; 2], height: f32, advance: f32, h: f32) -> Vec3 {
        let chest = self.head(height * 0.78);
        let mut force = Vec3::ZERO;
        let motor = self.reel_power();
        let ratio = self.wall_ratio();
        // Soften the motor at high grip pressure without reducing the speed
        // ceiling or changing the light grip used for precision swings.
        let wall_power = (ratio - 1.) / (self.hook_tuning.wall_ratio - 1.);
        let reduction = 1. - self.hook_tuning.acceleration_scale;
        let max_force = (46. + 33. * motor) * ratio * ratio * (1. - reduction * wall_power);
        let mut tangent_gain = 1.;
        // A slack line never brakes a throw. Tension acts along each line
        // separately, preserving lateral motion as the player changes hands.
        for (i, at) in hooks.into_iter().enumerate() {
            let Some(at) = at else { continue };
            let delta = at - chest;
            let ray = delta.normalize_or_zero();
            let speed = self.velocity.dot(ray);
            let drive = self.reels[i].power();
            let gear = self.winch_ratio(i);
            let mut winding = 0.;
            let mut length = 2.25;
            let mut gain = 1.;
            if let Some(winch) = &mut self.winch[i] {
                // Ease in on actual contact, independently for each hook.
                winch.engagement = (winch.engagement + h / self.hook_tuning.ramp_seconds).min(1.);
                let t = winch.engagement;
                let ease = t * t * (3. - 2. * t);
                tangent_gain = 1. - drive * (1. - ease);
                gain = tangent_gain * (1. - reduction * drive);
                let line = &mut winch.length;
                let rate = if advance < 0. {
                    10. * advance
                } else {
                    (13. + 11. * drive + 6. * advance) * gear * tangent_gain
                };
                let limit = if advance > 0. {
                    winch.stop.min(3.)
                } else {
                    winch.stop
                };
                let limit = limit.min(6. - 5. * drive);
                let next = if rate < 0. {
                    (*line - rate * h).min(line.max(26.))
                } else {
                    (*line - rate * h).max(limit.min(*line))
                };
                winding = (*line - next) / h;
                *line = next;
                length = next;
            }
            let stretch = delta.length() - length;
            if stretch >= 0. {
                // Compress the same spring response in time: stiffness scales
                // with gear squared, velocity damping with gear. A mixed pair
                // never multiplies the tension of the hand attached to armour.
                let tension = (stretch * 29. * gear + (winding - speed) * 5.)
                    .clamp(0., (39. + 31. * drive) * gear * gain)
                    * gear;
                force += ray * tension;
            }
        }
        // An off-axis throw starts with a short forward run along the
        // tangent. A straight catch has no lateral bias. Never steer the view.
        if let [Some(at), None] | [None, Some(at)] = hooks {
            if advance < 0. {
                return force.clamp_length_max(max_force);
            }
            let line = (at - chest).with_y(0.).normalize_or_zero();
            let ahead = Vec3::new(-self.yaw.sin(), 0., -self.yaw.cos());
            let tangent = ahead - line * ahead.dot(line);
            force += tangent * (20. - self.velocity.length()).max(0.) * 1.55 * tangent_gain;
        }
        force.clamp_length_max(max_force)
    }
    fn grapple_pull(&self, hooks: [Option<Vec3>; 2], height: f32, axis: [f32; 2]) -> Vec3 {
        let (anchor, dual) = match hooks {
            [Some(a), Some(b)] => ((a + b) * 0.5, true),
            [Some(a), _] | [_, Some(a)] => (a, false),
            _ => return Vec3::ZERO,
        };
        // A strafe steers around the tether, independent of where the player
        // looks. The second hand catches the swing and reels into sword range.
        let offset = anchor - self.head(height);
        let direction = offset.normalize_or_zero();
        let horizontal = offset.with_y(0.);
        let around = horizontal
            .cross(Vec3::Y)
            .try_normalize()
            .unwrap_or_else(|| Vec3::new(self.yaw.cos(), 0., -self.yaw.sin()));
        let closing = self.velocity.dot(direction);
        let swing = self.velocity.dot(around);
        let drift = self.velocity - closing * direction - swing * around;
        // Full VR stick is scaled to 0.72 for walking.
        let side = (axis[0] / 0.72).clamp(-1., 1.);
        let forward = (axis[1] / 0.72).clamp(-1., 1.);
        let motor = self.reel_power();
        let reach = if dual {
            2.25 + 4.5 * (-forward).max(0.)
        } else {
            4.8 + 4.5 * side.abs() - 2.55 * forward - 3.35 * motor * (1. - forward.abs())
        };
        // Brake along the line before arriving. Pay out from a close
        // catch only on explicit back input, never as an automatic bounce.
        let remaining = offset.length() - reach;
        let speed = if remaining > 0. {
            (remaining * 5.)
                .min(((60. + 54. * motor) * remaining).sqrt())
                .min(17. + 11. * motor)
        } else {
            (remaining * 5.).max(4.5 * forward.min(0.))
        };
        // Brake lateral momentum before winding both lines in. Otherwise a
        // moving catch at the shoulder can drag the player across the armor.
        let speed = if dual && speed > 0. {
            speed * (1. - swing.abs() / 9.).clamp(0., 1.)
        } else {
            speed
        };
        let reel = ((speed - closing) * 14.).clamp(-45. - 30. * motor, GRAPPLE_PULL + 30. * motor);
        let steer = if dual {
            ((side * 3. - swing) * 12.).clamp(-48., 48.)
        } else if side.abs() > EPS {
            ((side * 12. - swing) * 5.).clamp(-30., 30.)
        } else {
            -swing * 1.15
        };
        // Let the line pay out on a late strafe: a tight circle at the
        // chest would scrape along the surface instead of clearing a shoulder.
        let radius = horizontal.length();
        let tension = if dual {
            0.
        } else {
            ((radius - 3.) / 4.).clamp(0., 1.)
        };
        let turn = swing * swing / radius.max(1.5) * tension;
        // Keep the arc horizontal without rotating the headset or adding
        // velocity on release. The support force ends on the last release.
        direction * reel + horizontal.normalize_or_zero() * turn.min(GRAPPLE_PULL) + around * steer
            - (drift * if dual { 8. } else { 2.5 }).clamp_length_max(30.)
    }
    /// Input and stamina use real time; movement, gravity and dash use scaled time.
    // Explicit independent controls shared by desktop and tracked VR input.
    #[allow(clippy::too_many_arguments)]
    pub fn step(
        &mut self,
        world: &World,
        dt: f32,
        axis: [f32; 2],
        sprint: bool,
        aim: bool,
        dash: bool,
        head_height: f32,
        aim_ray: Option<(Vec3, Vec3)>,
    ) -> f32 {
        let Some(step) =
            self.begin_motion(world, dt, axis, sprint, aim, dash, head_height, aim_ray)
        else {
            return 0.;
        };
        self.integrate_motion(world, step);
        step.simdt
    }
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn begin_motion(
        &mut self,
        world: &World,
        dt: f32,
        axis: [f32; 2],
        sprint: bool,
        aim: bool,
        dash: bool,
        head_height: f32,
        aim_ray: Option<(Vec3, Vec3)>,
    ) -> Option<physics::Step> {
        if !dt.is_finite() || dt <= 0. {
            return None;
        }
        let height = if head_height.is_finite() {
            head_height.clamp(0.6, 2.5)
        } else {
            1.7
        };
        let before = self.position;
        self.body_height = height;
        // A stopped climber can push off the wall with the jump trigger.
        // Do not turn a focus release during a fast fly-by into a wall jump.
        let wall = if self.swing_course
            && aim_ray.is_some()
            && (aim || self.aiming)
            && self.velocity.length_squared() < 16.
        {
            world.wall_normal(self.position, height)
        } else {
            None
        };
        let push_off = self.aiming && !aim && wall.is_some();
        if push_off {
            // A wall kick gives a held chain slack until the player lets go.
            for hand in 0..2 {
                if matches!(self.reels[hand], Reel::Free) {
                    self.release_hook(hand, None);
                } else if let Some(line) = &mut self.winch[hand] {
                    line.length += 2.;
                }
            }
        }
        let hooks = self
            .hooks
            .map(|hook| hook.filter(|anchor| anchor.is_finite()));
        let hooked = self.practice && hooks.iter().any(Option::is_some);
        if hooked {
            self.grapple_flight = true;
            self.dash_remaining = 0.;
        }
        // A brief desktop press can begin and end before the movement frame.
        let jump_allowed = wall.is_some() || !self.practice || (self.grounded() && !hooked);
        let can_aim = wall.is_some() || (self.stamina >= 1. - EPS && jump_allowed);
        let aim_pressed = std::mem::take(&mut self.aim_pressed);
        let was_aiming = self.aiming || (aim_pressed && can_aim);
        self.aiming = aim && can_aim;
        if jump_allowed && (self.aiming || was_aiming) {
            self.target = self.aim_target(world, height, aim_ray);
        } else {
            self.target = None;
        }
        if was_aiming && !aim && jump_allowed {
            // Also allow a stationary jump in the open course if the tracked
            // arc ends at a wall. Tracking loss cancels aim before this step.
            let fallback = (self.practice && (aim_ray.is_none() || self.swing_course))
                .then_some(self.position);
            if let Some(normal) = wall.filter(|_| push_off) {
                self.spend();
                self.launch(self.position);
                self.velocity += normal * 4.8;
                self.grapple_flight = false;
            } else if let Some(target) = self.target.or(fallback) {
                if self.spend() {
                    self.launch(target);
                }
            }
            self.target = None;
        }
        let forward = Vec3::new(-self.yaw.sin(), 0., -self.yaw.cos());
        let right = Vec3::new(-forward.z, 0., forward.x);
        let axis = if axis[0].is_finite() && axis[1].is_finite() {
            axis
        } else {
            [0., 0.]
        };
        let wish = right * axis[0] + forward * axis[1];
        let swinging = hooked && self.swinging();
        if dash
            && self.swing_course
            && (swinging || (self.grapple_flight && self.airborne && !hooked))
        {
            if self.spend() {
                // Add a short directed burst without replacing the swing's velocity.
                self.velocity += forward * 7. + Vec3::Y * 3.;
                self.dash_count += 1;
            }
        } else if dash && !hooked && self.dash_remaining <= 0. && self.spend() {
            self.dash_direction = if wish.length() > 0.2 {
                wish.normalize()
            } else {
                forward
            };
            self.dash_remaining = 0.2;
            self.dash_distance = 0.;
            self.dash_count += 1;
            self.aiming = false;
            self.target = None;
            self.velocity.x = 0.;
            self.velocity.z = 0.;
        }
        // Preserve the flight vector while choosing the next grip. This
        // does not arm a ground jump or slow tracked head and hand poses.
        let focus = self.swing_course && self.grapple_flight && self.airborne && aim;
        if focus {
            // Don't alternate between regenerating and spending a single
            // frame of stamina, or shorten a previous burst's cooldown.
            self.regen_delay = self.regen_delay.max(0.5);
        }
        let time_scale = if focus && self.stamina > EPS {
            self.stamina = (self.stamina - dt * 1.6).max(0.);
            0.28
        } else if self.aiming {
            0.12
        } else if self.practice && self.airborne && !self.grapple_flight {
            0.45
        } else {
            1.
        };
        let simdt = dt.min(0.05) * time_scale;
        let recovery = (dt - self.regen_delay).max(0.);
        self.regen_delay = (self.regen_delay - dt).max(0.);
        self.stamina = (self.stamina + recovery).min(4.);
        Some(physics::Step {
            before,
            height,
            hooks,
            hooked,
            axis,
            swinging,
            wish,
            sprint,
            simdt,
        })
    }
    pub(crate) fn integrate_motion(&mut self, world: &World, step: physics::Step) {
        let physics::Step {
            before,
            height,
            hooks,
            hooked,
            axis,
            swinging,
            wish,
            sprint,
            simdt,
        } = step;
        if !hooked && self.grounded() && self.dash_remaining <= 0. && wish.length_squared() > EPS {
            self.position = world
                .move_body(
                    self.position,
                    wish / wish.length().max(1.) * (if sprint { 6. } else { 2.5 }) * simdt,
                    height,
                )
                .position;
        }
        if self.dash_remaining > 0. {
            let time = simdt.min(self.dash_remaining);
            let distance = time * 25.;
            let before = self.position;
            self.position = world
                .move_body(self.position, self.dash_direction * distance, height)
                .position;
            self.dash_remaining = (self.dash_remaining - time).max(0.);
            self.dash_distance += distance;
            if self.position.distance(before) < distance * 0.1 {
                self.dash_remaining = 0.;
            }
        }
        let steering = wish.clamp_length_max(1.) * AIR_STEERING;
        let gravity = if hooked && !swinging { 0. } else { GRAVITY };
        // Preserve earned speed on release. Let the normal steering, gravity
        // and collision response dissipate it rather than clipping momentum.
        let gear = if swinging { self.wall_ratio() } else { 1. };
        let carried = if hooked && !swinging {
            REEL_MAX_SPEED
        } else {
            REEL_MAX_SPEED * self.hook_tuning.wall_ratio
        };
        let speed_limit = ((GRAPPLE_MAX_SPEED + 10. * self.reel_power()) * gear)
            .max(self.velocity.length().min(carried));
        // Bound travel per collision sweep even when releasing at top speed.
        let substep = 1. / (120. * (speed_limit / REEL_MAX_SPEED).max(1.));
        let mut remaining = simdt;
        while remaining > EPS {
            let h = remaining.min(substep);
            remaining -= h;
            let momentum = self.airborne || hooked;
            if swinging {
                let pull = self.swing_pull(hooks, height, (axis[1] / 0.72).clamp(-1., 1.), h);
                self.velocity += (pull + wish.clamp_length_max(1.) * 15.) * h;
                self.velocity = self.velocity.clamp_length_max(speed_limit);
            } else if hooked {
                self.velocity += self.grapple_pull(hooks, height, axis) * h;
            } else if self.practice && momentum {
                self.velocity += steering * h;
            }
            let delta = Vec3::new(
                if momentum { self.velocity.x * h } else { 0. },
                self.velocity.y * h - 0.5 * gravity * h * h,
                if momentum { self.velocity.z * h } else { 0. },
            );
            let hit = world.move_body(self.position, delta, height);
            if self.grapple_flight {
                // Ignore roundoff and the support probe when recovering the blocked direction.
                let shortfall = delta - (hit.position - self.position);
                if shortfall.length_squared() > SUPPORT * SUPPORT {
                    let blocked = shortfall.normalize();
                    self.velocity -= blocked * self.velocity.dot(blocked).max(0.);
                }
            }
            self.position = hit.position;
            self.velocity.y -= gravity * h;
            if self.grapple_flight {
                self.velocity = self.velocity.clamp_length_max(speed_limit);
            }
            if hit.hit_ceiling && self.velocity.y > 0. {
                self.velocity.y = 0.;
            }
            if hit.grounded && self.velocity.y <= 0. {
                self.airborne = false;
                if hooked {
                    self.velocity.y = 0.;
                } else {
                    self.velocity = Vec3::ZERO;
                    self.grapple_flight = false;
                }
            } else {
                self.airborne = true;
            }
        }
        if !world.in_bounds(self.position) {
            self.position.x = before.x;
            self.position.z = before.z;
            if self.grapple_flight {
                self.velocity.x = 0.;
                self.velocity.z = 0.;
            }
        }
    }
    pub fn describe(&self) -> serde_json::Value {
        serde_json::json!({"position":{"x":self.position.x,"y":self.position.y,"z":self.position.z},"yaw":self.yaw,"pitch":self.pitch,"aiming":self.aiming,"target":self.target.map(|p|serde_json::json!({"x":p.x,"y":p.y,"z":p.z})),"jump":{"active":self.airborne,"count":self.jump_count,"velocity":{"x":self.velocity.x,"y":self.velocity.y,"z":self.velocity.z}},"dash":{"active":self.dash_remaining>0.,"remaining":self.dash_remaining,"distance":self.dash_distance,"count":self.dash_count},"stamina":{"value":self.stamina,"max":4,"available":(self.stamina+EPS).floor(),"regenDelay":self.regen_delay,"spent":self.spent}})
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(any(target_arch = "wasm32", feature = "native-render"))]
    #[test]
    fn belfry_winch_eases_into_reduced_peak_without_a_first_frame_kick() {
        for hands in [1, 2] {
            let mut p = Player::new(Vec3::ZERO);
            for hand in 0..hands {
                p.hooks[hand] = Some(p.head(1.65 * 0.78) - Vec3::Z * 40.);
                p.set_winch(hand, Some(40.));
                p.reels[hand] = Reel::Held { power: 1. };
            }
            // Measure the motor against a fixed load, without gravity or
            // the velocity cap hiding its peak acceleration.
            let previous_peak = if hands == 1 { 630. } else { 711. };
            let mut last = 0.;
            for i in 0..40 {
                let force = p.swing_pull(p.hooks, 1.65, 0., 1. / 360.).length();
                if i == 0 {
                    assert!(force < 0.01 * previous_peak);
                }
                assert!(force >= last - 1e-3);
                last = force;
            }
            assert!((last / previous_peak - 0.67).abs() < 1e-4);
        }
    }

    #[test]
    fn belfry_short_wall_hook_lifts_from_standstill() {
        let world = World::new(vec![
            box_shape(Vec3::new(-8., -1., -8.), Vec3::new(8., 0., 8.)),
            box_shape(Vec3::new(-3., 0., -2.), Vec3::new(3., 8., -0.5)),
        ])
        .unwrap();
        let mut p = Player::new(Vec3::ZERO);
        p.set_practice();
        p.swing_course = true;
        let anchor = Vec3::new(0., 5., -0.5);
        p.hooks[0] = Some(anchor);
        p.set_winch(0, Some(anchor.distance(p.head(1.7))));
        for _ in 0..30 {
            p.step(&world, 1. / 90., [0.; 2], false, false, false, 1.7, None);
        }
        assert!(
            p.position.y > 0.65,
            "close wall did not pull: {:?}",
            p.position
        );
        assert!(p.position.z >= -0.181);
    }

    pub(super) fn box_shape(min: Vec3, max: Vec3) -> Shape {
        Shape {
            bounds: Bounds::points(min, max, Vec3::ZERO),
            planes: vec![
                Plane {
                    x: 1.,
                    y: 0.,
                    z: 0.,
                    d: max.x,
                },
                Plane {
                    x: -1.,
                    y: 0.,
                    z: 0.,
                    d: -min.x,
                },
                Plane {
                    x: 0.,
                    y: 1.,
                    z: 0.,
                    d: max.y,
                },
                Plane {
                    x: 0.,
                    y: -1.,
                    z: 0.,
                    d: -min.y,
                },
                Plane {
                    x: 0.,
                    y: 0.,
                    z: 1.,
                    d: max.z,
                },
                Plane {
                    x: 0.,
                    y: 0.,
                    z: -1.,
                    d: -min.z,
                },
            ],
        }
    }
    fn ground() -> Shape {
        box_shape(Vec3::new(-100., -1., -100.), Vec3::new(100., 0., 100.))
    }
    #[test]
    fn settling_hull_uses_tracked_scale_only_for_the_buried_player() {
        let world = World::new(vec![
            ground(),
            box_shape(Vec3::new(-8., 0., -8.), Vec3::new(8., 4.5, 8.)),
            box_shape(Vec3::new(12., 0., -3.), Vec3::new(14., 7., 3.)),
        ])
        .unwrap();
        let mut p = Player::new(Vec3::ZERO);
        assert_eq!(world.course_clearance(p.position, 1.7), Vec3::ZERO);
        p.clear_new_hull(&world, 2, 4.);
        assert_eq!(p.position, Vec3::ZERO);
        p.clear_new_hull(&world, 1, 4.);
        assert!(world.clear(p.position, 1.7));
        assert!(p.position.distance(Vec3::Y * 4.5) < 0.001);
        let landed = p.position;
        p.clear_new_hull(&world, 1, 4.);
        assert_eq!(p.position, landed);
    }

    #[test]
    fn wall_slide_and_thin_wall_dash() {
        let world = World::new(vec![
            ground(),
            box_shape(Vec3::new(2., 0., -10.), Vec3::new(2.05, 5., 10.)),
        ])
        .unwrap();
        let hit = world.move_body(Vec3::ZERO, Vec3::new(10., 0., 3.), 1.7);
        assert!((hit.position.x - 1.68).abs() < 1e-4);
        assert!((hit.position.z - 3.).abs() < 1e-4);
        let mut p = Player::new(Vec3::ZERO);
        p.step(&world, 0.05, [1., 0.], false, false, true, 1.7, None);
        for _ in 0..8 {
            p.step(&world, 0.05, [0., 0.], false, false, false, 1.7, None);
        }
        assert!(p.position.x <= 1.681 && p.position.x > 1.67);
        assert_eq!(p.dash_count, 1);
    }
    #[test]
    fn roof_support_and_open_space_below() {
        let roof = Shape {
            bounds: Bounds::points(Vec3::new(-2., 3., -2.), Vec3::new(2., 5., 2.), Vec3::ZERO),
            planes: vec![
                Plane {
                    x: 1.,
                    y: 1.,
                    z: 0.,
                    d: 5.,
                },
                Plane {
                    x: -1.,
                    y: 1.,
                    z: 0.,
                    d: 5.,
                },
                Plane {
                    x: 0.,
                    y: -1.,
                    z: 0.,
                    d: -3.,
                },
                Plane {
                    x: 0.,
                    y: 0.,
                    z: 1.,
                    d: 2.,
                },
                Plane {
                    x: 0.,
                    y: 0.,
                    z: -1.,
                    d: 2.,
                },
            ],
        };
        let world = World::new(vec![ground(), roof]).unwrap();
        assert!(world.clear(Vec3::ZERO, 1.7));
        let hit = world.move_body(Vec3::new(0.8, 8., 0.), Vec3::new(0., -5., 0.), 1.7);
        assert!(hit.grounded);
        assert!((hit.position.y - 4.52).abs() < 1e-3);
        let mut position = hit.position;
        for _ in 0..120 {
            let hit = world.move_body(position, Vec3::new(0., -0.01, 0.), 1.7);
            assert!(hit.grounded, "roof at {position:?} -> {hit:?}");
            assert!((hit.position.x - 0.8).abs() < 1e-4);
            position = hit.position;
        }
    }
    #[test]
    fn aim_release_ballistic_landing_and_stamina_clock() {
        let world = World::new(vec![ground()]).unwrap();
        let mut p = Player::new(Vec3::ZERO);
        assert!(
            (p.step(&world, 0.05, [0., 0.], false, true, false, 1.7, None) - 0.006).abs() < EPS
        );
        let target = p.target.expect("forward arc lands on ground");
        assert!(target.z < -10. && target.z > -35.);
        p.step(&world, 0.05, [0., 0.], false, false, false, 1.7, None);
        assert_eq!(p.jump_count, 1);
        assert_eq!(p.stamina, 3.);
        for _ in 0..100 {
            p.step(&world, 0.02, [0., 0.], false, false, false, 1.7, None);
        }
        assert!(
            (p.position.z - target.z).abs() < 0.1,
            "land {:?}, target {:?}, velocity {:?}",
            p.position,
            target,
            p.velocity
        );
        assert!(p.position.y.abs() < 0.001);
        p.step(&world, 0.5, [0., 0.], false, true, false, 1.7, None);
        assert!((p.stamina - 3.55).abs() < 0.02);
    }
    #[test]
    fn practice_dual_grapples_allow_steering_and_preserve_release_momentum() {
        let world = World::new(vec![ground()]).unwrap();
        let mut player = Player::new(Vec3::ZERO);
        player.set_practice();
        player.hooks = [
            Some(Vec3::new(-8., 10., -12.)),
            Some(Vec3::new(8., 10., -12.)),
        ];
        let dt = 0.05;
        for _ in 0..6 {
            assert_eq!(
                player.step(&world, dt, [1., 0.], false, false, false, 1.7, None),
                dt
            );
        }
        assert!(!player.grounded());
        assert!(player.position.x > 0.1 && player.position.z < -0.5);
        let previous_x = player.velocity.x;
        player.hooks[1] = None;
        player.step(&world, dt, [0.; 2], false, false, false, 1.7, None);
        assert!(player.velocity.x < previous_x);

        let before = player.velocity;
        let position = player.position;
        player.hooks[0] = None;
        assert_eq!(
            player.step(&world, dt, [0.; 2], false, false, false, 1.7, None),
            dt
        );
        assert!((player.velocity.x - before.x).abs() < 1e-4);
        assert!((player.velocity.z - before.z).abs() < 1e-4);
        assert!(player.velocity.y < before.y && player.position.z < position.z);
    }

    #[test]
    fn practice_grapple_sweeps_body_and_clears_anchors_on_reset_and_teleport() {
        let world = World::new(vec![
            ground(),
            box_shape(Vec3::new(-30., 0., -5.05), Vec3::new(30., 50., -5.)),
        ])
        .unwrap();
        let mut player = Player::new(Vec3::ZERO);
        player.set_practice();
        let anchor = Some(Vec3::new(0., 40., -20.));
        player.hooks[0] = anchor;
        for _ in 0..30 {
            player.step(&world, 0.05, [0.; 2], false, false, false, 1.7, None);
            assert!(player.position.z >= -5. + RADIUS - 1e-4);
            assert!(player.velocity.length() <= GRAPPLE_MAX_SPEED + 1e-4);
        }
        assert!(player.position.z < -4.);
        player.reset_input();
        assert_eq!(player.hooks, [None; 2]);
        player.hooks[1] = anchor;
        assert!(player.teleport(&world, Vec3::ZERO));
        assert_eq!(player.hooks, [None; 2]);
        assert_eq!(player.velocity, Vec3::ZERO);
        assert!(player.grounded());
    }

    #[test]
    fn practice_upward_aim_miss_allows_one_ground_jump() {
        let world = World::new(vec![
            ground(),
            box_shape(Vec3::new(-3., 3.2, -3.), Vec3::new(3., 3.4, 3.)),
        ])
        .unwrap();
        let mut player = Player::new(Vec3::ZERO);
        player.pitch = 1.35;
        let dt = 0.02;
        player.step(&world, dt, [0.; 2], false, true, false, 1.7, None);
        assert!(player.target.is_none());
        assert_eq!(
            player.step(&world, dt, [0.; 2], false, false, false, 1.7, None),
            dt
        );
        assert_eq!(player.jump_count, 0);
        assert_eq!(player.stamina, 4.);

        player.set_practice();
        player.press_aim();
        let sim = player.step(&world, dt, [0.; 2], false, false, false, 1.7, None);
        assert!((sim - dt * 0.45).abs() < EPS);
        assert_eq!(player.jump_count, 1);
        assert!(!player.grounded());
        player.press_aim();
        player.step(&world, dt, [0.; 2], false, false, false, 1.7, None);
        assert_eq!(player.jump_count, 1);
        assert_eq!(player.stamina, 3.);
    }

    #[test]
    fn dash_five_metres_and_ceiling() {
        let world = World::new(vec![ground()]).unwrap();
        let mut p = Player::new(Vec3::ZERO);
        for i in 0..4 {
            p.step(&world, 0.05, [0., 0.], false, false, i == 0, 1.7, None);
        }
        assert!((p.position.z + 5.).abs() < 1e-4);
        let ceiling = World::new(vec![box_shape(
            Vec3::new(-5., 2., -5.),
            Vec3::new(5., 3., 5.),
        )])
        .unwrap();
        let hit = ceiling.move_body(Vec3::ZERO, Vec3::Y * 10., 1.7);
        assert!(hit.hit_ceiling);
        assert!((hit.position.y - 0.3).abs() < 1e-4);
    }
    #[test]
    fn arch_passage_stays_open_and_bvh_finds_crown() {
        let mut shapes = vec![ground()];
        for i in 0..16 {
            let a = (i as f32 + 0.5) * std::f32::consts::PI / 16.;
            let center = Vec3::new(3. * a.cos(), 3. * a.sin() + 1., 0.);
            let axes = [
                Vec3::new(a.cos(), a.sin(), 0.),
                Vec3::new(-a.sin(), a.cos(), 0.),
                Vec3::Z,
            ];
            let half = std::f32::consts::PI / 32.;
            let radial = 0.2 + 3. * (1. - half.cos());
            let sizes = [
                radial,
                ((3. + radial) * half.tan()).max(3. * half.sin() + 0.2) + 1e-5,
                0.2,
            ];
            let mut lo = Vec3::splat(f32::INFINITY);
            let mut hi = Vec3::splat(f32::NEG_INFINITY);
            for x in [-1., 1.] {
                for y in [-1., 1.] {
                    for z in [-1., 1.] {
                        let p = center
                            + axes[0] * sizes[0] * x
                            + axes[1] * sizes[1] * y
                            + axes[2] * sizes[2] * z;
                        lo = lo.min(p);
                        hi = hi.max(p);
                    }
                }
            }
            let mut planes = Vec::new();
            for j in 0..3 {
                for sign in [-1., 1.] {
                    let n = axes[j] * sign;
                    planes.push(Plane {
                        x: n.x,
                        y: n.y,
                        z: n.z,
                        d: n.dot(center) + sizes[j],
                    });
                }
            }
            shapes.push(Shape {
                bounds: Bounds::points(lo, hi, Vec3::ZERO),
                planes,
            });
        }
        let world = World::new(shapes).unwrap();
        assert!(world
            .cast(Vec3::new(0., 1.5, 2.), Vec3::new(0., 1.5, -2.))
            .is_none());
        let crossing = world.move_body(Vec3::new(0., 0., 2.), Vec3::new(0., 0., -4.), 1.7);
        assert!((crossing.position.z + 2.).abs() < 1e-4);
        let crown = world
            .cast(Vec3::new(0., 8., 0.), Vec3::new(0., 0., 0.))
            .unwrap();
        assert!(crown.point.y > 4. && crown.normal.y > 0.9);
    }
    #[test]
    fn stamina_recovery_uses_real_time_through_slow_aim() {
        let world = World::new(vec![ground()]).unwrap();
        let mut p = Player::new(Vec3::ZERO);
        p.step(&world, 0.05, [0., 0.], false, false, true, 1.7, None);
        for _ in 0..40 {
            assert!(
                (p.step(&world, 0.05, [0., 0.], false, true, false, 1.7, None) - 0.006).abs() < EPS
            );
        }
        assert!((p.stamina - 3.05).abs() < 0.001);
        for _ in 0..10 {
            p.step(&world, 0.05, [0., 0.], false, true, false, 1.7, None);
        }
        assert!((p.stamina - 3.55).abs() < 0.001);
    }
    #[test]
    fn original_city_spawn_walks_forward_and_keeps_support() {
        let collision: serde_json::Value =
            serde_json::from_str(include_str!("../assets/models/rim/collisions.json")).unwrap();
        let shapes = serde_json::from_value(collision["shapes"].clone()).unwrap();
        let world = World::new(shapes).unwrap();
        let mut player = Player::new(Vec3::new(0., 0., 42.));
        for frame in 0..30 {
            player.step(&world, 1. / 60., [0., 1.], false, false, false, 1.7, None);
            assert!(!player.airborne, "frame {frame}: {}", player.describe());
            assert!(
                world.move_body(player.position, Vec3::ZERO, 1.7).grounded,
                "frame {frame}: {}",
                player.describe()
            );
        }
        assert!(player.position.z < 41.5, "{}", player.describe());
        assert!(player.position.x.abs() < 0.001 && player.position.y.abs() < 0.001);
    }
    #[test]
    fn invalid_shapes_are_rejected() {
        let mut shape = ground();
        shape.planes[0].x = f32::NAN;
        assert!(World::new(vec![shape]).is_err());
        let mut shape = ground();
        shape.bounds.max_x = f32::INFINITY;
        assert!(World::new(vec![shape]).is_err());
        let mut shape = ground();
        shape.planes.clear();
        assert!(World::new(vec![shape]).is_err());
    }
}
