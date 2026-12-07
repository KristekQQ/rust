//! Deliberate, edge-triggered sampling of four physical points in XR world space.
use glam::{Mat4, Vec3};
use serde::{Deserialize, Serialize};
use std::{
    io::{self, Write},
    path::Path,
    sync::atomic::{AtomicU32, Ordering},
    time::{Instant, SystemTime, UNIX_EPOCH},
};

pub(super) fn new_session_id() -> String {
    static COUNT: AtomicU32 = AtomicU32::new(0);
    let time = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    let sequence = COUNT.fetch_add(1, Ordering::Relaxed);
    format!(
        "{:x}-{:x}-{sequence:x}",
        time.as_nanos(),
        std::process::id()
    )
}

const HOLD_SECONDS: f32 = 1.2;
const MIN_POINT_DISTANCE: f32 = 0.04;
const CHECK_MIN_RISE: f32 = 0.10;
const CHECK_WINDOW_SECONDS: f32 = 30.;
pub(super) const CONTROLLER_TARGET_RADIUS: f32 = 0.05;
pub(super) const CONTROLLER_TARGET_COUNT: usize = 8;
const LEGACY_TARGET_COUNT: usize = 5;
const STEADY_RADIUS: f32 = 0.010;
const STEADY_SECONDS: f32 = 0.26;
const MAX_SAMPLE_GAP: f32 = 0.065;
const CONTROLLER_TARGETS: [([f32; 3], &[u8]); CONTROLLER_TARGET_COUNT] = [
    ([-0.29, -0.25, -0.46], b"VLEVO PRED TELEM"),
    ([0.29, -0.25, -0.46], b"VPRAVO PRED TELEM"),
    ([0., -0.47, -0.32], b"NIZ UPROSTRED"),
    ([0.09, -0.14, -0.68], b"DAL PRED SEBE"),
    ([-0.16, -0.39, -0.56], b"SIKMO DOLEVA"),
    ([-0.19, -0.68, -0.20], b"VLEVO U PASU"),
    ([0.28, 0.06, -0.33], b"NAD PRAVYM RAMENEM"),
    // Held out from the camera fit. The grip at full extension tests depth.
    ([0.20, -0.28, -0.70], b"KONTROLA PRED SEBOU"),
];

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct ControllerSample {
    pub(super) world: [f32; 3],
    pub(super) sampled_at: u64,
}

pub(super) struct ControllerCapture {
    targets: [Vec3; CONTROLLER_TARGET_COUNT],
    steady_origin: Option<Vec3>,
    steady_for: f32,
    last_update: Option<Instant>,
}

impl ControllerCapture {
    pub(super) fn new(head: Mat4) -> Option<Self> {
        let origin = head.w_axis.truncate();
        let back = head.z_axis.truncate();
        if !origin.is_finite() || !back.is_finite() {
            return None;
        }
        // Use the head yaw, including when the player starts while looking down.
        let head_right = head.x_axis.truncate();
        let right = Vec3::new(head_right.x, 0., head_right.z)
            .try_normalize()
            .or_else(|| Vec3::Y.cross(back).try_normalize())?;
        let back = right.cross(Vec3::Y);
        Some(Self {
            targets: CONTROLLER_TARGETS
                .map(|([x, y, z], _)| origin + right * x + Vec3::Y * y + back * z),
            steady_origin: None,
            steady_for: 0.,
            last_update: None,
        })
    }

    pub(super) fn label(&self, index: usize) -> &'static [u8] {
        CONTROLLER_TARGETS[index].1
    }

    pub(super) fn target(&self, index: usize) -> Vec3 {
        self.targets[index]
    }

    pub(super) fn update(&mut self, index: usize, grip: Option<Vec3>, now: Instant) -> bool {
        let dt = self
            .last_update
            .replace(now)
            .map_or(0., |last| (now - last).as_secs_f32());
        let target = self.target(index);
        let grip = grip.filter(|p| {
            p.is_finite() && p.distance_squared(target) <= CONTROLLER_TARGET_RADIUS.powi(2)
        });
        if dt > 0. && dt <= MAX_SAMPLE_GAP {
            if let Some((origin, point)) = self.steady_origin.zip(grip) {
                if origin.distance_squared(point) <= STEADY_RADIUS.powi(2) {
                    self.steady_for += dt;
                    return self.steady_for >= STEADY_SECONDS;
                }
            }
        }
        self.steady_origin = grip;
        self.steady_for = 0.;
        false
    }
}

pub(super) fn sampled_at_ms() -> Option<u64> {
    u64::try_from(
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .ok()?
            .as_millis(),
    )
    .ok()
    .filter(|&time| time > 0)
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum State {
    Active,
    Complete,
    Cancelled,
}

impl State {
    pub(super) fn wire_name(self) -> &'static str {
        match self {
            Self::Active => "active",
            Self::Complete => "complete",
            Self::Cancelled => "cancelled",
        }
    }
}

pub(super) struct Session {
    pub(super) id: String,
    pub(super) revision: u32,
    pub(super) state: State,
    pub(super) points: Vec<[f32; 3]>,
    pub(super) check_point: Option<[f32; 3]>,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct FloorCapture {
    #[serde(rename = "session")]
    pub(super) id: String,
    pub(super) revision: u32,
    pub(super) points: [[f32; 3]; 4],
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) check_point: Option<[f32; 3]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) controller_run: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) controller_target_count: Option<usize>,
    #[serde(default)]
    pub(super) controller_samples: Vec<ControllerSample>,
}

impl FloorCapture {
    pub(super) fn run_target_count(&self) -> usize {
        self.controller_target_count.unwrap_or(LEGACY_TARGET_COUNT)
    }

    pub(super) fn start_controller_run(&mut self, id: String) {
        self.controller_samples.clear();
        self.controller_target_count = Some(CONTROLLER_TARGET_COUNT);
        self.controller_run = Some(id);
    }

    pub(super) fn load(path: &Path) -> io::Result<Self> {
        let mut saved: Self = serde_json::from_slice(&std::fs::read(path)?)?;
        let finite = saved.points.iter().flatten().all(|v| v.is_finite())
            && saved.check_point.iter().flatten().all(|v| v.is_finite());
        if saved.id.is_empty()
            || saved.revision == 0
            || !finite
            || floor_frame(&saved.points).is_none()
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "invalid saved floor",
            ));
        }
        if saved.controller_run.as_ref().is_none_or(String::is_empty)
            || !matches!(
                saved.run_target_count(),
                LEGACY_TARGET_COUNT | CONTROLLER_TARGET_COUNT
            )
            || saved.controller_samples.len() > saved.run_target_count()
            || saved
                .controller_samples
                .iter()
                .any(|sample| sample.sampled_at == 0 || !sample.world.iter().all(|v| v.is_finite()))
            || !saved
                .controller_samples
                .windows(2)
                .all(|pair| pair[0].sampled_at < pair[1].sampled_at)
        {
            saved.clear_controller();
        }
        Ok(saved)
    }

    pub(super) fn save(&self, path: &Path) -> io::Result<()> {
        let temp = path.with_extension("tmp");
        let mut file = std::fs::File::create(&temp)?;
        file.write_all(&serde_json::to_vec(self)?)?;
        file.sync_all()?;
        std::fs::rename(temp, path)?;
        std::fs::File::open(path.parent().expect("floor storage directory"))?.sync_all()
    }

    pub(super) fn clear_controller(&mut self) -> bool {
        let changed = self.controller_run.take().is_some() || !self.controller_samples.is_empty();
        self.controller_target_count = None;
        self.controller_samples.clear();
        changed
    }

    pub(super) fn append_controller_sample(&mut self, world: Vec3, sampled_at: u64) -> bool {
        if self.controller_run.is_none()
            || self.controller_samples.len() >= self.run_target_count()
            || sampled_at == 0
            || self
                .controller_samples
                .last()
                .is_some_and(|last| last.sampled_at >= sampled_at)
            || !world.is_finite()
        {
            return false;
        }
        self.controller_samples.push(ControllerSample {
            world: world.to_array(),
            sampled_at,
        });
        true
    }

    pub(super) fn edge_length(&self) -> f32 {
        floor_edge(self.points[0], self.points[1]).length()
    }

    /// Align the saved floor to its first two ordered physical corners.
    pub(super) fn reference_from_edge(&self, [a, b]: [[f32; 3]; 2]) -> Mat4 {
        let current = floor_edge(a, b);
        let canonical = floor_edge(self.points[0], self.points[1]);
        let angle = current.cross(canonical).y.atan2(current.dot(canonical));
        let rotation = Mat4::from_rotation_y(angle);
        let old_mid = 0.5 * (Vec3::from_array(a) + Vec3::from_array(b));
        let new_mid = 0.5 * (Vec3::from_array(self.points[0]) + Vec3::from_array(self.points[1]));
        Mat4::from_translation(new_mid - rotation.transform_point3(old_mid)) * rotation
    }
}

fn floor_edge(a: [f32; 3], b: [f32; 3]) -> Vec3 {
    Vec3::new(b[0] - a[0], 0., b[2] - a[2])
}

#[derive(Default)]
pub(super) struct Calibration {
    pub(super) session: Option<Session>,
    realign_length: Option<f32>,
    hold: f32,
    hold_consumed: bool,
    left_trigger_chord: bool,
    trigger_armed: bool,
    check_open: bool,
    block_until_release: bool,
    notice_s: f32,
    notice: &'static str,
}

pub(super) struct Input {
    pub(super) enabled: bool,
    pub(super) dt: f32,
    pub(super) button_down: bool,
    pub(super) right_trigger: bool,
    pub(super) game_buttons_down: bool,
    pub(super) tracked_tip: Option<[f32; 3]>,
    pub(super) realign_length: Option<f32>,
    pub(super) controller_available: bool,
    pub(super) controller_active: bool,
    pub(super) controller_trigger_active: bool,
    pub(super) left_trigger: bool,
}

#[derive(Default)]
pub(super) struct Outcome {
    pub(super) changed: bool,
    pub(super) short_press: bool,
    pub(super) suppress_gameplay: bool,
    pub(super) haptic: f32,
    pub(super) aligned_edge: Option<[[f32; 3]; 2]>,
    pub(super) toggle_controller: bool,
    pub(super) controller_trigger: bool,
    pub(super) replacing_floor: bool,
}

/// Centre of the four sampled corners and outward floor normal of edge 1–2.
/// The winding may be clockwise or anticlockwise; the perimeter must be convex.
pub(super) fn floor_frame(points: &[[f32; 3]]) -> Option<([f32; 3], [f32; 3])> {
    let corners: &[[f32; 3]; 4] = points.try_into().ok()?;
    let mut winding = 0.;
    let mut centre = [0.; 3];
    for i in 0..4 {
        let [a, b, c] = [corners[i], corners[(i + 1) % 4], corners[(i + 2) % 4]];
        let turn = (b[0] - a[0]) * (c[2] - b[2]) - (b[2] - a[2]) * (c[0] - b[0]);
        if !turn.is_finite() || turn.abs() < 0.0025 || winding * turn < 0. {
            return None;
        }
        winding = turn.signum();
        for j in 0..3 {
            centre[j] += 0.25 * a[j];
        }
    }
    let dx = corners[1][0] - corners[0][0];
    let dz = corners[1][2] - corners[0][2];
    let len = dx.hypot(dz);
    Some((centre, [winding * dz / len, 0., -winding * dx / len]))
}

impl Calibration {
    pub(super) fn is_active(&self) -> bool {
        self.session
            .as_ref()
            .is_some_and(|s| s.state == State::Active)
    }

    pub(super) fn awaits_check(&self) -> bool {
        self.check_open
            && self.notice_s > 0.
            && self.session.as_ref().is_some_and(|session| {
                session.state == State::Complete && session.check_point.is_none()
            })
    }

    pub(super) fn room_view_failed(&mut self) -> bool {
        self.dismiss_check();
        let changed = self.cancel();
        self.notice = "ROOM VIEW UNAVAILABLE";
        self.notice_s = 5.;
        changed
    }

    pub(super) fn dismiss_check(&mut self) {
        if self.check_open {
            self.check_open = false;
            self.notice_s = 0.;
        }
    }

    pub(super) fn is_realigning(&self) -> bool {
        self.realign_length.is_some()
    }

    pub(super) fn cancel(&mut self) -> bool {
        let Some(session) = self.session.as_mut() else {
            return false;
        };
        if session.state != State::Active {
            return false;
        }
        session.state = State::Cancelled;
        session.revision += 1;
        self.hold = 0.;
        self.hold_consumed = true;
        self.block_until_release = true;
        self.trigger_armed = false;
        self.notice = "CANCELLED";
        self.notice_s = 4.;
        true
    }

    pub(super) fn update(&mut self, input: Input, new_id: impl FnOnce() -> String) -> Outcome {
        let mut outcome = Outcome::default();
        if !input.dt.is_finite() || input.dt <= 0. {
            self.hold = 0.;
            self.hold_consumed = true;
            self.trigger_armed = false;
            outcome.suppress_gameplay = self.is_active()
                || self.awaits_check()
                || input.controller_active
                || self.block_until_release;
            return outcome;
        }

        let dt = input.dt.min(0.1);
        self.notice_s = (self.notice_s - dt).max(0.);
        if input.button_down {
            self.left_trigger_chord =
                input.left_trigger && (self.hold == 0. || self.left_trigger_chord);
            self.hold += dt;
            self.trigger_armed = false;
            self.block_until_release = true;
            if !self.hold_consumed && self.hold >= HOLD_SECONDS {
                self.hold_consumed = true;
                if self.is_active() {
                    self.cancel();
                    outcome.changed = true;
                    outcome.haptic = 0.25;
                } else if input.controller_active
                    || (input.controller_available && !self.left_trigger_chord)
                {
                    self.dismiss_check();
                    outcome.toggle_controller = true;
                    outcome.haptic = if input.controller_active { 0.25 } else { 0.55 };
                } else {
                    outcome.replacing_floor = input.controller_available;
                    outcome.changed = true;
                    self.realign_length = input.realign_length.filter(|_| self.left_trigger_chord);
                    self.check_open = false;
                    self.session = Some(Session {
                        id: new_id(),
                        revision: 1,
                        state: State::Active,
                        points: Vec::with_capacity(4),
                        check_point: None,
                    });
                    self.notice = if self.is_realigning() {
                        "AIM AT CORNER 1"
                    } else {
                        "TOUCH POINT"
                    };
                    outcome.haptic = 0.55;
                }
            }
        } else {
            outcome.short_press = self.hold > 0. && !self.hold_consumed;
            self.hold = 0.;
            self.hold_consumed = false;
            if input.controller_active && !input.controller_trigger_active {
                self.trigger_armed = false;
            } else if !input.right_trigger {
                self.trigger_armed = true;
            } else if std::mem::take(&mut self.trigger_armed) {
                if input.controller_active {
                    outcome.controller_trigger = true;
                } else if input.enabled && (self.is_active() || self.awaits_check()) {
                    self.sample(input.tracked_tip, &mut outcome);
                }
            }
        }

        let was_blocked = self.block_until_release;
        self.block_until_release = self.is_active()
            || self.awaits_check()
            || input.controller_active
            || input.button_down
            || (was_blocked && input.game_buttons_down);
        outcome.suppress_gameplay = was_blocked || self.block_until_release;
        outcome
    }

    fn sample(&mut self, tip: Option<[f32; 3]>, outcome: &mut Outcome) {
        let session = self
            .session
            .as_mut()
            .expect("a calibration session is accepting points");
        let Some(point) = tip.filter(|p| p.iter().all(|v| v.is_finite())) else {
            self.notice = "NO RIGHT TRACKING";
            outcome.haptic = 0.2;
            return;
        };
        let too_close = session.points.iter().any(|previous| {
            point
                .iter()
                .zip(previous)
                .map(|(a, b)| (a - b).powi(2))
                .sum::<f32>()
                < MIN_POINT_DISTANCE.powi(2)
        });
        if too_close {
            self.notice = "POINT TOO CLOSE";
            outcome.haptic = 0.2;
            return;
        }
        if let Some(length) = self.realign_length {
            if let Some(&first) = session.points.first() {
                if (floor_edge(first, point).length() - length).abs() > 0.06 {
                    self.notice = "CHECK EDGE LENGTH";
                    outcome.haptic = 0.2;
                    return;
                }
                outcome.aligned_edge = Some([first, point]);
                self.session = None;
                self.realign_length = None;
                self.notice_s = 0.;
                outcome.changed = true;
                outcome.haptic = 1.;
                return;
            }
            session.points.push(point);
            self.notice = "AIM AT CORNER 2";
        } else if session.state == State::Complete {
            if session
                .points
                .iter()
                .any(|p| point[1] < p[1] + CHECK_MIN_RISE)
            {
                self.notice = "RAISE TIP 10 CM";
                outcome.haptic = 0.2;
                return;
            }
            session.check_point = Some(point);
            self.check_open = false;
            self.notice = "CHECK SAVED";
            self.notice_s = 4.;
        } else {
            session.points.push(point);
            self.notice = "TOUCH POINT";
            if session.points.len() == 4 {
                if floor_frame(&session.points).is_none() {
                    session.points.pop();
                    self.notice = "CHECK CORNER ORDER";
                    outcome.haptic = 0.2;
                    return;
                }
                session.state = State::Complete;
                self.check_open = true;
                self.notice = "CHECK OPTIONAL";
                self.notice_s = CHECK_WINDOW_SECONDS;
            }
        }
        session.revision += 1;
        outcome.changed = true;
        outcome.haptic = if session.state == State::Complete {
            1.
        } else {
            0.6
        };
    }

    pub(super) fn floor_retry(&self) -> Option<&'static [u8]> {
        match self.notice {
            "CHECK EDGE LENGTH" => Some(b"NESOUHLASI DELKA"),
            "CHECK CORNER ORDER" => Some(b"ZKONTROLUJ PORADI"),
            "POINT TOO CLOSE" => Some(b"ROHY JSOU BLIZKO"),
            _ => None,
        }
    }

    pub(super) fn panel_status(&self) -> Option<(&'static str, usize)> {
        let session = self.session.as_ref()?;
        (self.is_active() || self.notice_s > 0.).then_some((self.notice, session.points.len()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn frame(button_down: bool, right_trigger: bool, grip: Option<[f32; 3]>) -> Input {
        Input {
            enabled: true,
            dt: 1. / 90.,
            button_down,
            right_trigger,
            game_buttons_down: right_trigger,
            tracked_tip: grip,
            realign_length: None,
            controller_available: false,
            controller_active: false,
            controller_trigger_active: true,
            left_trigger: false,
        }
    }

    fn step(
        cal: &mut Calibration,
        button_down: bool,
        trigger: bool,
        grip: Option<[f32; 3]>,
    ) -> Outcome {
        cal.update(frame(button_down, trigger, grip), || "test-session".into())
    }

    fn hold(cal: &mut Calibration) {
        for _ in 0..110 {
            step(cal, true, false, None);
        }
    }

    #[test]
    fn saved_floor_round_trips_and_realigns_without_moving_canonical_points() {
        let path = std::env::temp_dir().join(format!("neon-floor-{}.json", new_session_id()));
        let floor = FloorCapture {
            id: "capture".into(),
            revision: 6,
            points: [[-1., 0., -1.], [1., 0., -1.], [1., 0., 1.], [-1., 0., 1.]],
            check_point: Some([0.3, 0.2, 0.1]),
            controller_run: Some("first-run".into()),
            controller_target_count: None,
            controller_samples: vec![ControllerSample {
                world: [0.2, 1.4, 0.3],
                sampled_at: 1_700_000_000_000,
            }],
        };
        floor.save(&path).unwrap();
        let recovered = FloorCapture::load(&path).unwrap();
        std::fs::remove_file(path).unwrap();
        assert_eq!(floor.id, recovered.id);
        assert_eq!(floor.revision, recovered.revision);
        assert_eq!(floor.points, recovered.points);
        assert_eq!(floor.check_point, recovered.check_point);
        assert_eq!(floor.controller_run, recovered.controller_run);
        assert_eq!(floor.controller_samples, recovered.controller_samples);

        let new_from_canonical =
            Mat4::from_translation(Vec3::new(1.7, 0.04, 0.8)) * Mat4::from_rotation_y(0.9);
        let physical = recovered.points.map(|p| {
            new_from_canonical
                .transform_point3(Vec3::from_array(p))
                .to_array()
        });
        let canonical_from_new = recovered.reference_from_edge([physical[0], physical[1]]);
        for (physical, original) in physical.into_iter().zip(recovered.points) {
            assert!(canonical_from_new
                .transform_point3(Vec3::from_array(physical))
                .abs_diff_eq(Vec3::from_array(original), 1e-5));
        }
    }

    #[test]
    fn plain_b_with_saved_edge_requires_all_four_corners_then_offers_hands() {
        let mut cal = Calibration::default();
        for _ in 0..110 {
            let mut input = frame(true, false, None);
            input.realign_length = Some(2.);
            cal.update(input, || "new-floor".into());
        }
        assert!(cal.is_active() && !cal.is_realigning());
        for (i, p) in [[0., 0., 0.], [2., 0., 0.], [2., 0., 1.], [0., 0., 1.]]
            .into_iter()
            .enumerate()
        {
            step(&mut cal, false, false, None);
            let outcome = step(&mut cal, false, true, Some(p));
            assert!(outcome.changed && outcome.aligned_edge.is_none());
            assert_eq!(cal.is_active(), i < 3);
            assert_eq!(cal.session.as_ref().unwrap().points.len(), i + 1);
        }
        assert!(cal.awaits_check());
        step(&mut cal, false, false, None);
        let mut started = false;
        for _ in 0..110 {
            let mut input = frame(true, false, None);
            input.controller_available = true;
            started |= cal
                .update(input, || "unexpected-floor".into())
                .toggle_controller;
        }
        assert!(started && !cal.awaits_check());
    }

    #[test]
    fn realignment_rejects_mismatched_edge_length() {
        let mut cal = Calibration::default();
        for _ in 0..110 {
            let mut input = frame(true, false, None);
            input.realign_length = Some(2.);
            input.left_trigger = true;
            cal.update(input, || "realign".into());
        }
        let first = [1., 0., 1.];
        let second = [3., 0., 1.];
        step(&mut cal, false, false, None);
        step(&mut cal, false, true, Some(first));
        step(&mut cal, false, false, None);
        assert!(!step(&mut cal, false, true, Some([2., 0., 1.])).changed);
        step(&mut cal, false, false, None);
        assert_eq!(
            step(&mut cal, false, true, Some(second)).aligned_edge,
            Some([first, second])
        );
        assert!(!cal.is_active());
        assert!(!cal.awaits_check());
    }

    #[test]
    fn front_edge_is_fixed_for_irregular_corners_in_both_windings() {
        let [a, b, c, d] = [[2., 0., 1.], [2., 0., 3.], [0.2, 0., 3.3], [-0.2, 0., 1.1]];
        let (centre, dir) = floor_frame(&[a, b, c, d]).unwrap();
        assert_eq!(dir, [1., 0., 0.]);
        assert!((centre[0] - 1.).abs() < 1e-5);
        assert_eq!(floor_frame(&[b, a, d, c]).unwrap().1, dir);
        assert!(floor_frame(&[a, c, b, d]).is_none());
    }

    #[test]
    fn tap_and_hold_are_exclusive_even_with_panel_hidden() {
        let mut cal = Calibration::default();
        for _ in 0..5 {
            step(&mut cal, true, false, None);
        }
        assert!(step(&mut cal, false, false, None).short_press);
        assert!(!step(&mut cal, false, false, None).short_press);
        for _ in 0..125 {
            let input = Input {
                enabled: false,
                ..frame(true, false, None)
            };
            cal.update(input, || "hidden-panel".into());
        }
        assert!(cal.is_active());
        assert!(!step(&mut cal, false, false, None).short_press);
    }

    #[test]
    fn deliberate_hold_then_distinct_tracked_trigger_edges() {
        let mut cal = Calibration::default();
        for _ in 0..60 {
            assert!(!step(&mut cal, true, true, Some([0.; 3])).changed);
        }
        assert!(cal.session.is_none());
        hold(&mut cal);
        assert!(cal.is_active());
        assert!(!step(&mut cal, false, true, Some([0.; 3])).changed);
        for (x, point) in [[0., 0., 0.], [1., 0., 0.], [1., 0., 1.], [0., 0., 1.]]
            .into_iter()
            .enumerate()
        {
            step(&mut cal, false, false, None);
            assert!(step(&mut cal, false, true, Some(point)).changed);
            assert!(!step(&mut cal, false, true, Some(point)).changed);
            if x == 0 {
                step(&mut cal, false, false, None);
                assert!(!step(&mut cal, false, true, Some([0.01, 0., 0.])).changed);
                step(&mut cal, false, false, None);
                assert!(!step(&mut cal, false, true, None).changed);
            }
        }
        let session = cal.session.as_ref().unwrap();
        assert_eq!(session.state.wire_name(), "complete");
        assert_eq!(session.revision, 5);
        assert_eq!(session.points.len(), 4);
        assert_eq!(session.id, "test-session");
        assert_eq!(session.check_point, None);
        assert!(cal.awaits_check());
        step(&mut cal, false, false, None);
        assert!(!step(&mut cal, false, true, Some([0.3, 0.02, 0.1])).changed);
        step(&mut cal, false, false, None);
        let check_point = Some([0.3, 0.2, 0.1]);
        assert!(step(&mut cal, false, true, check_point).changed);
        let session = cal.session.as_ref().unwrap();
        assert_eq!(session.state.wire_name(), "complete");
        assert_eq!(session.revision, 6);
        assert_eq!(session.points.len(), 4);
        assert_eq!(session.check_point, check_point);
        assert!(step(&mut cal, false, true, None).suppress_gameplay);
        assert!(step(&mut cal, false, false, None).suppress_gameplay);
        assert!(!step(&mut cal, false, false, None).suppress_gameplay);
    }

    #[test]
    fn button_down_cancels_then_starts_fresh_only_after_release() {
        let mut cal = Calibration::default();
        hold(&mut cal);
        step(&mut cal, false, false, None);
        step(&mut cal, false, true, Some([0.; 3]));
        hold(&mut cal);
        assert_eq!(cal.session.as_ref().unwrap().state.wire_name(), "cancelled");
        hold(&mut cal);
        assert!(!cal.is_active());
        step(&mut cal, false, false, None);
        hold(&mut cal);
        let session = cal.session.as_ref().unwrap();
        assert!(cal.is_active());
        assert_eq!(session.revision, 1);
        assert!(session.points.is_empty());
    }

    #[test]
    fn guided_targets_freeze_at_start_and_span_lateral_height_and_depth() {
        let origin = Vec3::new(1.0, 1.65, -2.0);
        let yaw = Mat4::from_rotation_y(0.7);
        let head = Mat4::from_translation(origin) * yaw * Mat4::from_rotation_x(-0.8);
        let capture = ControllerCapture::new(head).unwrap();
        let [a, b, c, d, e, low, high, check] = capture.targets;
        assert!(high.y - low.y > 0.70);
        assert!((check - low).dot(yaw.transform_vector3(-Vec3::Z)) > 0.45);
        assert!(a.abs_diff_eq(
            origin + yaw.transform_vector3(Vec3::from_array(CONTROLLER_TARGETS[0].0)),
            1e-5
        ));
        assert!(a.y > c.y);
        assert!((b - a).dot(yaw.transform_vector3(Vec3::X)) > 0.5);
        assert!((b - a).cross(c - a).dot(d - a).abs() > 0.01);
        assert!([a, b, c, d, e, low, high]
            .iter()
            .all(|target| target.distance(check) > 2. * CONTROLLER_TARGET_RADIUS));
        assert!(ControllerCapture::new(Mat4::NAN).is_none());
    }

    #[test]
    fn stationary_hold_rejects_movement_tracking_loss_and_frame_gaps() {
        use std::time::Duration;

        let mut capture = ControllerCapture::new(Mat4::IDENTITY).unwrap();
        let target = capture.target(0);
        let grip = target + Vec3::new(0.02, 0., 0.);
        let now = Instant::now();
        let mut steer = |ms, position| capture.update(0, position, now + Duration::from_millis(ms));
        for ms in (0..260).step_by(20) {
            assert!(!steer(ms, Some(grip)));
        }
        assert!(steer(280, Some(grip)));
        assert!(!steer(300, Some(grip + Vec3::Y * 0.02)));
        assert!(!steer(320, None));
        assert!(!steer(340, Some(grip)));
        assert!(!steer(900, Some(grip)));
        assert!(!steer(920, Some(target + Vec3::X * 0.07)));
    }

    #[test]
    fn guided_mode_takes_distinct_trigger_edges_and_preserves_four_corner_gesture() {
        let mut cal = Calibration::default();
        let guided = |down, shot, active, left| Input {
            controller_available: true,
            controller_active: active,
            left_trigger: left,
            ..frame(down, shot, None)
        };
        let new_id = || "new-floor".into();
        let mut start = false;
        for _ in 0..110 {
            start |= cal
                .update(guided(true, false, false, false), new_id)
                .toggle_controller;
        }
        assert!(start);
        assert!(cal.session.is_none());
        assert!(
            !cal.update(guided(false, true, true, false), new_id)
                .controller_trigger
        );
        cal.update(guided(false, false, true, false), new_id);
        assert!(
            cal.update(guided(false, true, true, false), new_id)
                .controller_trigger
        );
        assert!(
            !cal.update(guided(false, true, true, false), new_id)
                .controller_trigger
        );
        cal.update(guided(false, false, true, false), new_id);
        let mut lost_trigger = guided(false, false, true, false);
        lost_trigger.controller_trigger_active = false;
        cal.update(lost_trigger, new_id);
        assert!(
            !cal.update(guided(false, true, true, false), new_id)
                .controller_trigger
        );
        let mut replacing = false;
        for _ in 0..110 {
            replacing |= cal
                .update(guided(true, false, false, true), new_id)
                .replacing_floor;
        }
        assert!(replacing && cal.is_active() && !cal.is_realigning());
    }

    #[test]
    fn guided_wire_preserves_measured_coordinates_and_epoch() {
        let mut floor: FloorCapture = serde_json::from_str(
            r#"{
            "session":"floor","revision":1,
            "points":[[-1,0,-1],[1,0,-1],[1,0,1],[-1,0,1]]
        }"#,
        )
        .unwrap();
        assert!(floor.controller_run.is_none());
        assert!(floor.controller_samples.is_empty());
        assert_eq!(floor.run_target_count(), 5);
        floor.start_controller_run("attempt".into());
        let grip = Vec3::new(0.25, 1.5, -0.5);
        let first = 1_800_000_000_000;
        assert!(floor.append_controller_sample(grip, first));
        assert!(!floor.append_controller_sample(Vec3::NAN, first + 1));
        assert!(!floor.append_controller_sample(grip, first));
        let wire = serde_json::to_value(&floor).unwrap();
        assert_eq!(wire["session"], "floor");
        assert_eq!(wire["controllerRun"], "attempt");
        assert_eq!(wire["controllerTargetCount"], 8);
        assert_eq!(
            wire["controllerSamples"],
            serde_json::json!([
                {"world":[0.25,1.5,-0.5], "sampledAt":first}
            ])
        );
        for i in 1..8 {
            assert!(floor.append_controller_sample(grip, first + i));
        }
        assert!(!floor.append_controller_sample(grip, first + 8));
        assert!(floor.clear_controller());
        assert!(floor.controller_run.is_none());
        assert!(floor.controller_samples.is_empty());
        assert!(!floor.clear_controller());
    }
}
