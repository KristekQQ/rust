//! Broad phase and precise duel shapes shared by damage and the inspector.
use super::*;

pub(super) const SEAL_RADIUS: f32 = 0.276;
pub(super) const GUARD_COS: f32 = 0.42;
pub(super) type Segment = (Vec3, Vec3);
#[derive(Clone, Copy)]
pub(super) struct Box3(pub Vec3, pub Vec3);
impl Box3 {
    pub fn segment((a, b): Segment, r: f32) -> Self {
        Self(a.min(b) - Vec3::splat(r), a.max(b) + Vec3::splat(r))
    }
    pub fn intersects(self, other: Self) -> bool {
        self.0.cmple(other.1).all() && self.1.cmpge(other.0).all()
    }
    pub fn contains(self, point: Vec3) -> bool {
        point.cmpge(self.0).all() && point.cmple(self.1).all()
    }
    pub fn union(self, other: Self) -> Self {
        Self(self.0.min(other.0), self.1.max(other.1))
    }
}
// Each capsule is a closed line segment with a radius. The same layout
// follows both skeletons and keeps animated hands and boots hittable.
#[derive(Clone, Copy)]
pub(super) struct Body(pub [(Segment, f32); 18]);
impl Body {
    pub fn from_points(p: [Vec3; 19], scale: f32) -> Self {
        let chest = p[2].lerp(p[3], 0.63);
        let mut parts = [((p[1], p[2]), 0.215); 18];
        parts[1] = ((p[2], chest), 0.242);
        parts[2] = ((chest, p[3]), 0.148);
        parts[3] = ((p[3], p[16]), 0.157);
        for side in 0..2 {
            let leg = 4 + side * 6;
            let arm = leg + 3;
            let at = 4 + side * 7;
            parts[at..at + 7].copy_from_slice(&[
                ((p[leg], p[leg + 1]), 0.141),
                ((p[leg + 1], p[leg + 2]), 0.112),
                ((p[leg + 2], p[17 + side]), 0.112),
                ((chest, p[arm]), 0.158),
                ((p[arm], p[arm + 1]), 0.121),
                ((p[arm + 1], p[arm + 2]), 0.100),
                ((p[arm + 2], p[arm + 2]), 0.083),
            ]);
        }
        Self(parts.map(|(s, r)| (s, r * scale)))
    }
    pub fn bounds(&self) -> Box3 {
        self.0
            .iter()
            .map(|&(s, r)| Box3::segment(s, r))
            .reduce(Box3::union)
            .unwrap()
    }
    pub fn contact(&self, blade: Segment, thickness: f32) -> bool {
        let bb = Box3::segment(blade, thickness);
        self.bounds().intersects(bb)
            && self.0.iter().any(|&(s, r)| {
                bb.intersects(Box3::segment(s, r)) && segment_gap(blade, s) < r + thickness
            })
    }
}
pub(super) fn segment_gap(a: Segment, b: Segment) -> f32 {
    let (u, v, w) = (a.1 - a.0, b.1 - b.0, a.0 - b.0);
    let cross = u.cross(v);
    let denom = cross.length_squared();
    if denom > 1e-14 {
        let t = v.cross(w).dot(cross) / denom;
        let s = u.cross(w).dot(cross) / denom;
        if (0. ..=1.).contains(&t) && (0. ..=1.).contains(&s) {
            return (w + t * u - s * v).length();
        }
    }
    point_to_segment(a.0, b)
        .min(point_to_segment(a.1, b))
        .min(point_to_segment(b.0, a))
        .min(point_to_segment(b.1, a))
}
impl Fighter {
    pub(super) fn hurt_body(&self) -> Body {
        Body::from_points(
            self.body.offsets.map(|v| v + self.player.position),
            super::super::hero::SCALE,
        )
    }
}
impl Anatomy {
    // Choose the camera once per contact. Check both the line to the
    // hunter and the foreground in front of the striking blade. The end
    // of the blade itself is expected to be inside the struck capsule.
    pub(super) fn cut_angle(&self, chest: Vec3, cut: Vec3, hand: usize) -> f32 {
        let out = flat(chest - self.hip).normalize_or(Vec3::Z);
        let axis = flat(chest - cut).normalize_or(out);
        let side = if hand == 0 { -1. } else { 1. };
        let mut best = (f32::INFINITY, facing(out));
        for offset in [
            0.83, -0.83, 0.48, -0.48, 1.18, -1.18, 0., 1.57, -1.57, 2.12, -2.12,
        ] {
            let ray = Quat::from_rotation_y(side * offset) * axis;
            let eye = chest.lerp(cut, 0.42) + ray * 1.72 + Vec3::Y * 0.21;
            let mut cost = 0.06 * (offset - 0.83).abs() + 0.10 * (1. - ray.dot(out));
            let near = cut.lerp(eye, 0.16);
            for &(part, r) in &self.body.0 {
                cost += (r + 0.13 - segment_gap((eye, chest), part)).max(0.) * 4.;
                cost += (r + 0.05 - segment_gap((eye, near), part)).max(0.) * 2.;
            }
            cost += (0.32 - segment_gap((eye, chest), self.blade)).max(0.) * 3.;
            if cost < best.0 {
                best = (cost, facing(ray));
            }
        }
        best.1
    }

    pub(super) fn body_box(&self) -> Box3 {
        self.body
            .bounds()
            .union(Box3::segment((self.weak, self.weak), SEAL_RADIUS))
    }
    pub(super) fn strike(&self, blade: Segment) -> Option<bool> {
        if !self.body_box().intersects(Box3::segment(blade, 0.)) {
            return None;
        }
        if (blade.0 - self.weak).dot(self.rear) > 0.
            && point_to_segment(self.weak, blade) < SEAL_RADIUS
        {
            return Some(true);
        }
        self.body.contact(blade, 0.).then_some(false)
    }
}
pub(super) fn blade_radius(weapon: Weapon) -> f32 {
    if matches!(weapon, Weapon::Tachi) {
        // Enclose the tachi’s shallow curve along the grip-to-tip chord.
        0.26
    } else if matches!(weapon, Weapon::Sword) {
        0.48
    } else {
        0.64
    }
}
#[derive(Clone, Copy)]
pub(super) enum Volume {
    Column {
        base: Vec3,
        radius: f32,
        height: f32,
        yaw: f32,
        half: f32,
    },
    Orb {
        center: Vec3,
        radius: f32,
    },
}
impl Volume {
    fn disk(base: Vec3, radius: f32, height: f32) -> Self {
        Self::Column {
            base: flat(base),
            radius,
            height,
            yaw: 0.,
            half: PI,
        }
    }
    pub fn bounds(self) -> Box3 {
        match self {
            Self::Column {
                base,
                radius: r,
                height,
                ..
            } => Box3(base - Vec3::new(r, 0., r), base + Vec3::new(r, height, r)),
            Self::Orb {
                center: p,
                radius: r,
            } => Box3::segment((p, p), r),
        }
    }
    pub fn contains(self, p: Vec3) -> bool {
        if !self.bounds().contains(p) {
            return false;
        }
        match self {
            Self::Column {
                base,
                radius,
                height,
                yaw,
                half,
            } => {
                let d = flat(p - base);
                p.y < base.y + height
                    && d.length_squared() < radius * radius
                    && (half >= PI
                        || d.normalize_or_zero()
                            .dot(Quat::from_rotation_y(yaw) * Vec3::Z)
                            > half.cos())
            }
            Self::Orb { center, radius } => p.distance_squared(center) < radius * radius,
        }
    }
}
impl Boss {
    pub(super) fn stomp(&self) -> Volume {
        Volume::disk(self.target, 2.51, 1.24)
    }
    pub(super) fn guard(&self, g: &Anatomy) -> Volume {
        // A front arc can only parry an actual blade contact.
        let Box3(min, max) = g.body_box();
        let size = (min - self.pos).abs().max((max - self.pos).abs()) + Vec3::splat(0.65);
        Volume::Column {
            base: self.pos.with_y(min.y - 0.65),
            radius: flat(size).length(),
            height: max.y - min.y + 1.30,
            yaw: self.yaw,
            half: GUARD_COS.acos(),
        }
    }
    // A warning uses the imminent footprint. Damage always uses the
    // currently expanded wave, not the forecast or the containing box.
    pub(super) fn area(&self, i: usize, forecast: bool) -> Option<Volume> {
        let a = &self.actions[self.index].pose;
        let s = a.clip.strikes[i];
        let age = self.time - s.at;
        let active = |end: f32| (0. ..end).contains(&age) || (forecast && age < 0.);
        let h = a.impacts[i];
        let rotation = Quat::from_rotation_y(self.yaw);
        match s.kind {
            StrikeKind::Bolt if active(0.19) => Some(Volume::disk(self.target, 1.47, 12.)),
            StrikeKind::Meteor if active(0.3) => Some(Volume::disk(self.target, 3.78, 2.5)),
            StrikeKind::Cast if active(0.76) => Some(Volume::Orb {
                center: self.pos + rotation * ((h.center + h.shaft * (age.max(0.) * 5.7)) * 3.36),
                radius: 1.9,
            }),
            StrikeKind::Slam | StrikeKind::Nova if active(0.36) => {
                let radius = if matches!(s.kind, StrikeKind::Nova) {
                    5.65
                } else {
                    3.73
                };
                let radius = radius
                    * if age < 0. {
                        1.
                    } else {
                        (0.39 + age * 2.35).min(1.)
                    };
                Some(Volume::disk(
                    self.pos + rotation * (h.tip * 3.36),
                    radius,
                    1.22,
                ))
            }
            _ => None,
        }
    }
}
pub(super) fn contact_kind(kind: StrikeKind) -> bool {
    matches!(
        kind,
        StrikeKind::Slam | StrikeKind::Nova | StrikeKind::Slash | StrikeKind::Thrust
    )
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn box_corner_height_and_back_are_not_hits() {
        let v = Volume::disk(Vec3::ZERO, 3., 1.2);
        let edge = Vec3::new(2.9, 0.1, 2.9);
        assert!(v.bounds().contains(edge) && !v.contains(edge));
        assert!(v.contains(Vec3::new(-1., 1., 0.)) && !v.contains(Vec3::Y * 1.21));
        let arc = Volume::Column {
            base: Vec3::ZERO,
            radius: 3.,
            height: 2.,
            yaw: PI / 2.,
            half: 0.65,
        };
        assert!(arc.contains(Vec3::X) && !arc.contains(-Vec3::X) && !arc.contains(Vec3::Z));
        let orb = Volume::Orb {
            center: Vec3::Y,
            radius: 1.,
        };
        assert!(!orb.contains(Vec3::new(0.9, 1.9, 0.)));
        assert!((segment_gap((-Vec3::Y, Vec3::Y), (-Vec3::X, Vec3::X))).abs() < 1e-6);
        assert!(segment_gap((Vec3::Y, Vec3::Y), (-Vec3::X, Vec3::X)) > 0.99);
    }
}
