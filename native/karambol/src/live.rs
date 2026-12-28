//! Both grips and the tip share the same rigid tracking space. The physical
//! bridge is independent of the ball, even if the player is across the room.
use crate::cue::{Aim, Strike, REACH, TIP};
use crate::game::R;
use glam::{Mat4, Vec2, Vec3, Vec3Swizzles};

const OVERHANG: f32 = 0.24;

#[derive(Default)]
pub struct Live {
    pub grips: [bool; 2],
    hold: Option<Hold>,
    pub interrupted: bool,
}
struct Hold {
    length: f32,
    last: [Vec3; 2],
    axis: Vec3,
    tip: Vec3,
    spent: bool,
    samples: [(f32, f32, f32); 5],
}
#[derive(Clone, Copy)]
pub struct Frame {
    pub tip: Vec3,
    pub axis: Vec3,
    #[cfg(test)]
    pub front: f32,
    #[cfg(test)]
    pub rear: f32,
    pub target: Option<Aim>,
    pub drawn: bool,
    pub spent: bool,
}

fn pose(axis: Vec3, arm: Vec3) -> Option<Aim> {
    if axis.y > 0.07 || axis.y < -65_f32.to_radians().sin() {
        return None;
    }
    let dir = axis.xz().try_normalize()?;
    let right = Vec3::new(-dir.y, 0., dir.x);
    let offset = Vec2::new(arm.dot(right), arm.dot(right.cross(axis))) * (R / REACH);
    // Glancing past the very edge is not a full cue impulse.
    (offset.length_squared() < (0.94 * R).powi(2) && arm.dot(axis) < 0.).then_some(Aim {
        dir,
        elevation: (-axis.y).max(0.).asin(),
        offset,
    })
}

fn entrance(p: Vec3, step: Vec3) -> Option<f32> {
    let closing = -p.dot(step);
    let gap = p.length_squared() - REACH * REACH;
    if closing <= 0. || gap < 0. {
        return None;
    }
    let discriminant = closing * closing - step.length_squared() * gap;
    if discriminant <= 0. {
        return None;
    }
    let t = gap / (closing + discriminant.sqrt());
    (t <= 1.).then_some(t)
}

pub fn can_grab(line: Vec3) -> bool {
    (0.20..=0.95).contains(&line.length()) && line.xz().length() >= 0.08
}

impl Live {
    pub fn squeeze(&mut self, values: [f32; 2]) {
        for (down, value) in self.grips.iter_mut().zip(values) {
            *down = value > if *down { 0.32 } else { 0.62 };
        }
    }
    pub fn release(&mut self) {
        self.interrupted = false;
        self.hold = None;
    }
    pub fn held(&self) -> bool {
        self.hold.is_some()
    }

    // Move the previous sample with the player. A joystick step or snap
    // turn can never supply stroke velocity or trip tracking-loss detection.
    pub fn relocate(&mut self, before: Mat4, after: Mat4) {
        if before == after {
            return;
        }
        if let Some(h) = &mut self.hold {
            let change = after * before.inverse();
            h.last = h.last.map(|point| change.transform_point3(point));
            h.tip = change.transform_point3(h.tip);
            h.axis = change.transform_vector3(h.axis);
            h.samples.fill((0., 0., 0.));
        }
    }

    pub fn sample(
        &mut self,
        dt: f32,
        hands: [Option<Vec3>; 2],
        white: Vec3,
        rolling: bool,
    ) -> (Option<Frame>, Option<Strike>) {
        if self.interrupted {
            return (None, None);
        }
        let [Some(front), Some(rear)] = hands else {
            self.interrupted = self.hold.take().is_some();
            return (None, None);
        };
        let line = front - rear;
        let gap = line.length();
        if !(0.0..=0.05).contains(&dt)
            || dt == 0.
            || !line.is_finite()
            || !(0.14..1.12).contains(&gap)
            || line.xz().length() < 0.08
            || self.hold.as_ref().is_some_and(|h| {
                h.last
                    .iter()
                    .zip([front, rear])
                    .any(|(a, b)| a.distance(b) > (dt * 7.).min(0.12))
            })
        {
            self.interrupted = self.hold.take().is_some();
            return (None, None);
        }
        let axis = line / gap;
        if self.hold.is_none() {
            if rolling || !can_grab(line) {
                return (None, None);
            }
            self.hold = Some(Hold {
                length: gap + OVERHANG,
                last: [front, rear],
                axis,
                tip: front + axis * OVERHANG,
                spent: false,
                samples: [(0., 0., 0.); 5],
            });
        }
        let h = self.hold.as_mut().unwrap();
        let delta = rear - h.last[1];
        let extension = h.length - gap;
        let tip = rear + axis * h.length;
        let step = tip - h.tip;
        let axial = delta.dot(line / gap);
        h.samples.rotate_right(1);
        let advance = h.last[0].distance(h.last[1]) - gap;
        h.samples[0] = (axial, dt, advance);
        let mut hit = None;
        if !h.spent && !rolling && axial > delta.length() * 0.55 && step.dot(axis) > 0. {
            if let Some(t) = entrance(h.tip - white, step) {
                let contact = h.tip - white + step * t;
                let direction = h.axis.lerp(axis, t).normalize_or(axis);
                if let Some(actual) = pose(direction, contact).filter(|_| contact.y >= TIP - R) {
                    let (mut length, mut duration) = (0., 0.);
                    let mut through = 0.;
                    for (dx, time, slide) in h.samples {
                        if dx <= 0. || duration >= 0.027 {
                            break;
                        }
                        let used = time.min(0.027 - duration);
                        length += dx * used / time;
                        through += slide * used / time;
                        duration += used;
                    }
                    let speed = length / duration.max(0.0001);
                    // Walking or moving both hands together carries the cue
                    // without sliding the shaft through the bridge.
                    if speed >= 0.05 && through > 0.25 * length {
                        hit = Some(Strike {
                            aim: actual,
                            speed: actual.speed(speed),
                            remaining: dt * (1. - t),
                        });
                        h.spent = true;
                    }
                }
            }
        }
        h.tip = tip;
        h.last = [front, rear];
        h.axis = axis;
        let target = if !rolling && !h.spent {
            pose(axis, tip - white)
        } else {
            None
        };
        let frame = Frame {
            tip,
            axis,
            #[cfg(test)]
            front: extension,
            #[cfg(test)]
            rear: h.length,
            target,
            spent: h.spent,
            drawn: extension < OVERHANG - 0.022,
        };
        (Some(frame), hit)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::vec3;
    fn drive(l: &mut Live, hz: f32, shift: Vec3, travel: f32) -> (Option<Frame>, Option<Strike>) {
        l.sample(
            1. / hz,
            [
                Some(shift + vec3(0., 0.81075, -0.43)),
                Some(shift + vec3(0., 0.81075, 0.07 - travel)),
            ],
            vec3(0., 0.81075, -0.75),
            false,
        )
    }
    #[test]
    fn both_grips_hysteresis_and_reacquisition_do_not_fire() {
        let mut l = Live::default();
        for (value, down) in [(0.5, false), (0.85, true), (0.46, true), (0.18, false)] {
            l.squeeze([value; 2]);
            assert_eq!(l.grips, [down; 2]);
        }
        for i in 0..8 {
            assert!(drive(&mut l, 90., Vec3::ZERO, 0.).1.is_none());
            assert!(l
                .sample(1. / 90., [None, None], Vec3::ZERO, false)
                .1
                .is_none());
            assert!(!l.held());
            assert!(drive(&mut l, 90., Vec3::ZERO, i as f32 * 0.02).1.is_none());
            assert!(!l.held() && l.interrupted);
            l.release();
        }
    }
    #[test]
    fn sliding_shaft_through_bridge_preserves_length_speed_and_actual_contact() {
        for hz in [72., 90., 120.] {
            for dx in [-0.048, -0.012, 0., 0.012, 0.048] {
                let mut l = Live::default();
                let mut hits = vec![];
                let start = drive(&mut l, hz, Vec3::ZERO, 0.).0.unwrap();
                for i in 1..=16 {
                    let offset = Vec3::X * (dx * (i as f32 / 8.).min(1.));
                    let (p, s) = drive(&mut l, hz, offset, -0.1 * i as f32 / 16.);
                    assert!(s.is_none());
                    let p = p.unwrap();
                    assert!((p.rear - start.rear).abs() < 1e-6);
                    assert!(
                        ((p.tip - p.axis * p.front) - (start.tip - start.axis * start.front))
                            .z
                            .abs()
                            < 1e-6
                    );
                }
                for i in 1..=(hz * 0.16) as usize {
                    let (_, s) = drive(&mut l, hz, Vec3::X * dx, -0.1 + 1.8 * i as f32 / hz);
                    if let Some(s) = s {
                        hits.push(s);
                    }
                }
                if dx.abs() > REACH {
                    assert!(hits.is_empty());
                } else {
                    assert_eq!(hits.len(), 1);
                    let strike = &hits[0];
                    assert!((strike.aim.offset.x - dx * R / REACH).abs() < 0.00002);
                    assert!((strike.speed - strike.aim.speed(1.8)).abs() < 0.001);
                    assert!((strike.aim.contact().length() - REACH).abs() < 1e-6);
                }
            }
        }
    }
    #[test]
    fn changed_front_hand_steers_after_pickup_without_launching() {
        let mut l = Live::default();
        let initial = drive(&mut l, 90., Vec3::ZERO, 0.).0.unwrap();
        for i in 1..=10 {
            let (f, shot) = l.sample(
                1. / 90.,
                [
                    Some(vec3(0.005 * i as f32, 0.81075, -0.43)),
                    Some(vec3(0., 0.81075, 0.07)),
                ],
                vec3(0., 0.81075, -0.75),
                false,
            );
            assert!(shot.is_none());
            let frame = f.unwrap();
            assert!(frame.axis.x > initial.axis.x);
            if i == 10 {
                assert!(frame.target.is_none());
            }
        }
        assert!(drive(&mut l, 90., Vec3::ZERO, 0.3).0.is_none());
    }

    #[test]
    fn carrying_the_cue_and_recovering_tracking_never_shoots() {
        let mut l = Live::default();
        for n in 0..21 {
            assert!(drive(&mut l, 90., -Vec3::Z * (n as f32 * 0.005), 0.)
                .1
                .is_none());
        }
        assert!(l.held());
        assert!(drive(&mut l, 90., Vec3::X, 0.).0.is_none());
        assert!(l.interrupted);
        for n in 0..15 {
            assert!(drive(&mut l, 90., Vec3::ZERO, 0.01 * n as f32).0.is_none());
        }
        l.release();
        assert!(drive(&mut l, 90., Vec3::ZERO, 0.).0.is_some());
    }
    #[test]
    fn hands_never_snap_to_ball_and_walk_and_turn_keep_the_same_grip() {
        let mut live = Live::default();
        let palm = vec3(0.84, 1.14, 0.31);
        let front = palm - Vec3::Z * 0.52;
        let white = vec3(0., 0.81075, -0.75);
        let mut old = Mat4::IDENTITY;
        for i in 0..28 {
            let next = Mat4::from_translation(vec3(0.4, 0., -1.6))
                * Mat4::from_rotation_y(i as f32 * 0.52);
            live.relocate(old, next);
            let grips = [front, palm].map(|p| Some(next.transform_point3(p)));
            let (f, shot) = live.sample(1. / 90., grips, white, false);
            let f = f.unwrap();
            assert!(shot.is_none());
            assert!((f.tip - f.axis * f.front).distance(grips[0].unwrap()) < 0.00001);
            assert!((f.tip - f.axis * f.rear).distance(grips[1].unwrap()) < 0.00001);
            assert!(f.target.is_none());
            old = next;
        }
    }

    #[test]
    fn steep_short_bridge_is_reachable() {
        let angle = 65_f32.to_radians();
        assert!(can_grab(Vec3::new(0., -angle.sin(), -angle.cos()) * 0.30));
    }
}
