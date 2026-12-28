//! Optional optical input. Never mix a finger from one sample with a grip
//! or ray from the other input mode. Only a fresh close can grab a cue.
use crate::table::Hint;
use glam::{Mat4, Vec3};
use kristek_rim_native::xr::{FingerJoints, FrameInput};
pub type Pair = [Option<FingerJoints>; 2];
const PALM: usize = 0;
const THUMB: usize = 5;
const INDEX: usize = 10;

pub fn pinch_centre(points: &FingerJoints) -> Option<Vec3> {
    Some((points[THUMB]? + points[INDEX]?) * 0.5)
}
#[derive(Default)]
struct Pinch {
    armed: bool,
    closed: bool,
    held: f32,
}
impl Pinch {
    fn sample(&mut self, hand: Option<&FingerJoints>, dt: f32) -> bool {
        let gap = hand.and_then(|j| Some(j[THUMB]?.distance(j[INDEX]?)));
        match gap {
            Some(d) if d.is_finite() && d >= 0.042 => {
                self.closed = false;
                self.armed = true;
                self.held = 0.;
            }
            Some(d) if d.is_finite() && self.armed => {
                if !self.closed {
                    self.held = if d <= 0.026 { self.held + dt } else { 0. };
                    self.closed = self.held >= 0.024;
                }
            }
            _ => *self = Self::default(),
        }
        self.closed
    }
}
#[derive(Default)]
pub struct Hands {
    pub joints: Pair,
    pub active: bool,
    pub grabbed: bool,
    pub locked: bool,
    pub aligned: bool,
    pinch: [Pinch; 2],
    missing: f32,
}
impl Hands {
    pub fn reset(&mut self) {
        *self = Self::default();
    }
    pub fn hint(&self, drawn: bool) -> Hint {
        if !self.pinch[1].armed && self.joints[1].is_some() {
            Hint::OpenHand
        } else if !self.grabbed {
            Hint::Grab
        } else if self.locked {
            if drawn {
                Hint::HandPush
            } else {
                Hint::HandDraw
            }
        } else if !self.aligned {
            Hint::PlaceBridge
        } else {
            Hint::PinchBridge
        }
    }
    pub fn map(&mut self, input: &mut FrameInput) -> bool {
        let previous = self.active;
        let dt = input.dt;
        // A live Touch grip owns its whole gesture, including idle frames
        // between presses. Never use a button threshold to select a device.
        let controllers = input.hands[1].is_some();
        if controllers {
            self.active = false;
        } else if self.joints.iter().any(Option::is_some) {
            self.active = true;
            self.missing = 0.;
        } else {
            self.missing += dt;
            if self.missing > 0.35 {
                self.active = false;
            }
        }
        if !self.active {
            if previous {
                self.reset();
            }
            return previous;
        }
        let [left, right] = self.joints.each_ref().map(Option::as_ref);
        let support = self.pinch[0].sample(left, dt);
        let held = self.pinch[1].sample(right, dt);
        let back = right.and_then(|j| j[PALM]);
        let front = left.and_then(pinch_centre);
        self.aligned = front
            .zip(back)
            .is_some_and(|(l, r)| crate::live::can_grab(l - r));
        if !held || back.is_none() {
            self.grabbed = false;
            self.locked = false;
        }
        if held {
            self.grabbed = true;
        }
        // Each pinch must have been observed open since tracking began.
        // Either hand can take hold first. Release either to stop the stroke.
        self.locked = self.grabbed && support && (self.aligned || self.locked);
        input.hands = [
            front.map(Mat4::from_translation),
            back.map(Mat4::from_translation),
        ];
        input.rays = [None; 2];
        input.triggers = [true, self.locked];
        input.axes = [0.; 3];
        input.primary = false;
        previous != self.active
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn joints(z: f32, gap: f32) -> FingerJoints {
        let p = Vec3::new(0., 0.9, z);
        let mut j = [None; 26];
        j[0] = Some(p);
        j[THUMB] = Some(p - Vec3::X * gap * 0.5);
        j[INDEX] = Some(p + Vec3::X * gap * 0.5);
        j
    }
    fn sample(h: &mut Hands, left: f32, right: f32) {
        h.joints = [Some(joints(-0.4, left)), Some(joints(0., right))];
        for _ in 0..5 {
            h.map(&mut FrameInput {
                dt: 1. / 120.,
                ..Default::default()
            });
        }
    }
    #[test]
    fn optical_grab_needs_open_hands_and_a_fresh_pinch_after_loss() {
        let mut h = Hands::default();
        sample(&mut h, 0.01, 0.01);
        assert!(h.active && !h.grabbed && !h.locked);
        sample(&mut h, 0.06, 0.06);
        sample(&mut h, 0.06, 0.017);
        assert!(h.grabbed && !h.locked);
        sample(&mut h, 0.015, 0.031);
        assert!(h.locked);
        h.joints[1] = None;
        h.map(&mut FrameInput {
            dt: 0.01,
            ..Default::default()
        });
        assert!(!h.grabbed && !h.locked);
        sample(&mut h, 0.015, 0.015);
        assert!(!h.grabbed && !h.locked);
    }
    #[test]
    fn controller_return_cancels_the_optical_stroke() {
        let mut h = Hands::default();
        sample(&mut h, 0.05, 0.06);
        sample(&mut h, 0.05, 0.016);
        sample(&mut h, 0.016, 0.016);
        assert!(h.locked);
        h.joints = [None; 2];
        let mut c = FrameInput {
            hands: [None, Some(Mat4::IDENTITY)],
            dt: 0.01,
            ..Default::default()
        };
        assert!(h.map(&mut c));
        assert!(!h.active && !h.locked && !h.grabbed);
        assert!(!c.triggers[1]);
    }

    #[test]
    fn touch_stays_selected_between_trigger_presses() {
        let mut h = Hands::default();
        for down in [false, true, false, true] {
            h.joints = [Some(joints(-0.4, 0.06)), Some(joints(0., 0.06))];
            let mut input = FrameInput {
                dt: 0.01,
                hands: [None, Some(Mat4::IDENTITY)],
                triggers: [false, down],
                ..Default::default()
            };
            assert!(!h.map(&mut input));
            assert!(!h.active);
            assert_eq!(input.triggers[1], down);
        }
    }
    #[test]
    fn either_hand_can_take_hold_first_and_release_cancels() {
        let mut h = Hands::default();
        sample(&mut h, 0.06, 0.06);
        sample(&mut h, 0.015, 0.06);
        sample(&mut h, 0.015, 0.015);
        assert!(h.grabbed && h.locked);
        sample(&mut h, 0.06, 0.015);
        assert!(h.grabbed && !h.locked);
        sample(&mut h, 0.015, 0.015);
        assert!(h.locked);
        sample(&mut h, 0.015, 0.06);
        assert!(!h.grabbed && !h.locked);
    }
}
