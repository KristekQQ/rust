//! Register a saved Neon floor in the current OpenXR reference space.
use glam::{Mat4, Vec3};
use kristek_rim_native::xr::{CalibrationInput, ControllerGuide, FloorGuide};
use serde::{Deserialize, Serialize};
use std::{
    io::ErrorKind,
    path::Path,
    sync::atomic::{AtomicU32, Ordering},
    time::{Instant, SystemTime, UNIX_EPOCH},
};

const FLOOR_TOLERANCE: f32 = 0.06;
const CONTROLLER_TARGET_RADIUS: f32 = 0.05;
const STEADY_RADIUS: f32 = 0.010;
const STEADY_SECONDS: f32 = 0.26;
const MAX_SAMPLE_GAP: f32 = 0.065;
// Match Neon, including the final held-out point at full extension.
const CONTROLLER_TARGETS: [([f32; 3], &[u8]); 8] = [
    ([-0.29, -0.25, -0.46], b"VLEVO PRED TELEM"),
    ([0.29, -0.25, -0.46], b"VPRAVO PRED TELEM"),
    ([0., -0.47, -0.32], b"NIZ UPROSTRED"),
    ([0.09, -0.14, -0.68], b"DAL PRED SEBE"),
    ([-0.16, -0.39, -0.56], b"SIKMO DOLEVA"),
    ([-0.19, -0.68, -0.20], b"VLEVO U PASU"),
    ([0.28, 0.06, -0.33], b"NAD PRAVYM RAMENEM"),
    ([0.20, -0.28, -0.70], b"KONTROLA PRED SEBOU"),
];

#[derive(Deserialize)]
struct SavedFloor {
    session: String,
    revision: u32,
    points: [[f32; 3]; 4],
}

impl SavedFloor {
    fn capture_order(&self) -> [[f32; 3]; 4] {
        let [a, b, c, d] = self.points;
        if a[0] <= b[0] {
            [a, b, c, d]
        } else {
            [b, a, d, c]
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
enum Status {
    Capturing,
    CheckingController,
    Aligned,
    RoomUnavailable,
}

#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
struct ControllerSample {
    world: [f32; 3],
    sampled_at: u64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct FloorState {
    session: String,
    revision: u32,
    points: [[f32; 3]; 4],
    total: usize,
    captured: usize,
    controller_captured: usize,
    controller_target_count: usize,
    controller_run: Option<String>,
    controller_samples: Vec<ControllerSample>,
    aligned: bool,
    status: Status,
}

struct ControllerCapture {
    targets: [Vec3; CONTROLLER_TARGETS.len()],
    grip: Option<Vec3>,
    steady_origin: Option<Vec3>,
    steady_for: f32,
    last_update: Option<Instant>,
}

impl ControllerCapture {
    fn new(head: Mat4, reference: Mat4) -> Self {
        let origin = head.w_axis.truncate();
        // The last corner can be behind the player. Keep the targets in the
        // registered forward direction and use the actual head for their height.
        let right = reference.inverse().x_axis.truncate();
        let back = right.cross(Vec3::Y);
        Self {
            targets: CONTROLLER_TARGETS
                .map(|([x, y, z], _)| origin + right * x + Vec3::Y * y + back * z),
            grip: None,
            steady_origin: None,
            steady_for: 0.,
            last_update: None,
        }
    }

    fn reset_tracking(&mut self) {
        self.grip = None;
        self.steady_origin = None;
        self.steady_for = 0.;
        self.last_update = None;
    }

    fn update(&mut self, index: usize, grip: Option<Mat4>, now: Instant) {
        let dt = self
            .last_update
            .replace(now)
            .map_or(0., |last| (now - last).as_secs_f32());
        self.grip = grip
            .map(|pose| pose.w_axis.truncate())
            .filter(|p| p.is_finite());
        let close = self.grip.filter(|p| {
            p.distance_squared(self.targets[index]) <= CONTROLLER_TARGET_RADIUS.powi(2)
        });
        if dt > 0. && dt <= MAX_SAMPLE_GAP {
            if let Some((origin, point)) = self.steady_origin.zip(close) {
                if origin.distance_squared(point) <= STEADY_RADIUS.powi(2) {
                    self.steady_for += dt;
                    return;
                }
            }
        }
        self.steady_origin = close;
        self.steady_for = 0.;
    }

    fn ready(&self) -> bool {
        self.steady_for >= STEADY_SECONDS
    }
}

pub(super) struct RoomFloor {
    saved: SavedFloor,
    status: Status,
    points: Vec<[f32; 3]>,
    total: usize,
    reference: Option<Mat4>,
    controller: Option<ControllerCapture>,
    controller_run: Option<String>,
    controller_samples: Vec<ControllerSample>,
    trigger_armed: bool,
    button_held: bool,
    retry: Option<&'static [u8]>,
}

impl RoomFloor {
    pub(super) fn load(path: &Path) -> Option<Self> {
        let bytes = match std::fs::read(path) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == ErrorKind::NotFound => return None,
            Err(error) => {
                log::warn!("Cannot read Slot Birds floor: {error}");
                return None;
            }
        };
        let saved: SavedFloor = match serde_json::from_slice(&bytes) {
            Ok(saved) => saved,
            Err(error) => {
                log::warn!("Invalid Slot Birds floor file: {error}");
                return None;
            }
        };
        if saved.session.is_empty() || saved.revision == 0 || !valid_footprint(saved.points) {
            log::warn!("Slot Birds floor requires a valid four-corner Neon capture");
            return None;
        }
        log::info!("Slot Birds floor loaded; revision={}", saved.revision);
        Some(Self::new(saved))
    }

    fn new(saved: SavedFloor) -> Self {
        Self {
            saved,
            status: Status::Capturing,
            points: Vec::with_capacity(4),
            total: 4,
            reference: None,
            controller: None,
            controller_run: None,
            controller_samples: Vec::with_capacity(CONTROLLER_TARGETS.len()),
            trigger_armed: false,
            button_held: false,
            retry: None,
        }
    }

    pub(super) fn reference(&self) -> Option<Mat4> {
        self.reference
    }

    pub(super) fn calibrating(&self) -> bool {
        matches!(self.status, Status::Capturing | Status::CheckingController)
    }

    pub(super) fn aligned(&self) -> bool {
        self.status == Status::Aligned
    }

    pub(super) fn points(&self) -> &[[f32; 3]] {
        &self.points
    }

    pub(super) fn guide(&self) -> Option<FloorGuide> {
        (self.status == Status::Capturing).then(|| FloorGuide {
            index: self.points.len(),
            total: self.total,
            plan: Some(self.saved.capture_order()),
            retry: self.retry,
        })
    }

    pub(super) fn controller_guide(&self) -> Option<ControllerGuide> {
        let capture = self.controller.as_ref()?;
        let index = self.controller_samples.len();
        Some(ControllerGuide {
            target: capture.targets[index],
            grip: capture.grip,
            ready: capture.ready(),
            index,
            total: CONTROLLER_TARGETS.len(),
            label: CONTROLLER_TARGETS[index].1,
            radius: CONTROLLER_TARGET_RADIUS,
        })
    }

    pub(super) fn snapshot(&self) -> FloorState {
        FloorState {
            session: self.saved.session.clone(),
            revision: self.saved.revision,
            points: self.saved.points,
            total: self.total,
            captured: self.points.len(),
            controller_captured: self.controller_samples.len(),
            controller_target_count: CONTROLLER_TARGETS.len(),
            controller_run: self.controller_run.clone(),
            controller_samples: self.controller_samples.clone(),
            aligned: self.aligned(),
            status: self.status,
        }
    }

    fn restart(&mut self, total: usize) {
        self.status = Status::Capturing;
        self.total = total;
        self.points.clear();
        self.reference = None;
        self.controller = None;
        self.controller_run = None;
        self.controller_samples.clear();
        self.retry = None;
        self.tracking_lost();
    }

    pub(super) fn tracking_lost(&mut self) {
        self.trigger_armed = false;
        if let Some(capture) = &mut self.controller {
            capture.reset_tracking();
        }
    }

    pub(super) fn reference_changed(&mut self, previous_from_current: Option<Mat4>) {
        if let Some(reference) = self.reference {
            if let Some(change) = previous_from_current.filter(|pose| pose.is_finite()) {
                self.reference = Some(reference * change);
                if let Some(capture) = self.controller.as_mut() {
                    let current_from_previous = change.inverse();
                    for target in &mut capture.targets {
                        *target = current_from_previous.transform_point3(*target);
                    }
                    capture.reset_tracking();
                }
                return;
            }
        }
        if self.status != Status::RoomUnavailable {
            self.restart(self.total);
        }
    }

    pub(super) fn room_unavailable(&mut self) {
        if self.status == Status::Capturing {
            self.restart(self.total);
            self.status = Status::RoomUnavailable;
        }
    }

    /// Process one frame of tracked input and return an optional right-hand pulse.
    pub(super) fn update(
        &mut self,
        calibration: CalibrationInput,
        triggers: [bool; 2],
        head: Mat4,
        now: Instant,
    ) -> f32 {
        // Controller buttons can retry an unfinished setup, never move a
        // registered room. Only a genuine space change can invalidate the fit.
        if self.aligned() {
            return 0.;
        }
        let pressed = calibration.button_down && !self.button_held;
        self.button_held = calibration.button_down;
        if pressed && self.reference.is_none() {
            self.restart(if triggers[0] { 2 } else { 4 });
        }
        if !self.calibrating() || !calibration.right_trigger_active || self.button_held {
            self.tracking_lost();
            return 0.;
        }
        let trigger = if triggers[1] {
            std::mem::take(&mut self.trigger_armed)
        } else {
            self.trigger_armed = true;
            false
        };
        if self.status == Status::CheckingController {
            return self.update_controller(calibration.tracked_right_grip, trigger, now);
        }
        if !trigger {
            return 0.;
        }
        let Some(point) = calibration
            .floor_target
            .filter(|point| point.iter().all(|v| v.is_finite()))
        else {
            return 0.2;
        };
        self.capture_corner(point, head)
    }

    fn capture_corner(&mut self, point: [f32; 3], head: Mat4) -> f32 {
        let saved = self.saved.capture_order();
        let index = self.points.len();
        if self.points.iter().enumerate().any(|(i, &previous)| {
            let distance = edge([previous, point]).length();
            distance <= FLOOR_TOLERANCE
                || (distance - edge([saved[i], saved[index]]).length()).abs() > FLOOR_TOLERANCE
        }) {
            self.retry = Some(b"NESOUHLASI DELKA");
            return 0.2;
        }
        self.points.push(point);
        self.retry = None;
        if self.points.len() < self.total {
            return 0.55;
        }
        let Some(reference) = fit_reference(&self.points, &saved[..self.total]) else {
            self.points.pop();
            self.retry = Some(b"ZKONTROLUJ PORADI");
            return 0.2;
        };
        static RUN_SEQUENCE: AtomicU32 = AtomicU32::new(0);
        let time = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default();
        let sequence = RUN_SEQUENCE.fetch_add(1, Ordering::Relaxed);
        self.controller_run = Some(format!(
            "{:x}-{:x}-{sequence:x}",
            time.as_nanos(),
            std::process::id()
        ));
        self.reference = Some(reference);
        self.controller = Some(ControllerCapture::new(head, reference));
        self.status = Status::CheckingController;
        0.8
    }

    fn update_controller(&mut self, grip: Option<Mat4>, trigger: bool, now: Instant) -> f32 {
        let capture = self
            .controller
            .as_mut()
            .expect("controller check is active");
        capture.update(self.controller_samples.len(), grip, now);
        if !trigger {
            return 0.;
        }
        let Some(grip) = capture.grip.filter(|_| capture.ready()) else {
            return 0.2;
        };
        let world = self
            .reference
            .expect("floor fit precedes the controller check")
            .transform_point3(grip)
            .to_array();
        let timestamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default();
        let after_previous = self
            .controller_samples
            .last()
            .map_or(1, |sample| sample.sampled_at + 1);
        self.controller_samples.push(ControllerSample {
            world,
            sampled_at: (timestamp.as_millis() as u64).max(after_previous),
        });
        capture.reset_tracking();
        if self.controller_samples.len() != CONTROLLER_TARGETS.len() {
            return 0.6;
        }
        self.controller = None;
        self.status = Status::Aligned;
        log::info!(
            "Slot Birds floor and controller aligned; revision={}",
            self.saved.revision
        );
        1.
    }
}

fn valid_footprint(points: [[f32; 3]; 4]) -> bool {
    if !points
        .iter()
        .flatten()
        .all(|coordinate| coordinate.is_finite())
    {
        return false;
    }
    let turns = std::array::from_fn::<_, 4, _>(|i| {
        let a = points[i];
        let b = points[(i + 1) % 4];
        let c = points[(i + 2) % 4];
        edge([a, b]).cross(edge([b, c])).y
    });
    turns
        .iter()
        .all(|&turn| turn.is_finite() && turn.abs() >= 0.0025 && turn.signum() == turns[0].signum())
}

fn edge([a, b]: [[f32; 3]; 2]) -> Vec3 {
    Vec3::new(b[0] - a[0], 0., b[2] - a[2])
}

/// Least-squares yaw and translation over every measured point; no scale or reflection.
fn fit_reference(measured: &[[f32; 3]], saved: &[[f32; 3]]) -> Option<Mat4> {
    if let Ok(corners) = <[[f32; 3]; 4]>::try_from(measured) {
        let winding = |points: &[[f32; 3]]| {
            edge([points[0], points[1]])
                .cross(edge([points[1], points[2]]))
                .y
                .signum()
        };
        if !valid_footprint(corners) || winding(measured) != winding(saved) {
            return None;
        }
    }
    let mean = |points: &[[f32; 3]]| {
        points.iter().copied().map(Vec3::from_array).sum::<Vec3>() / points.len() as f32
    };
    let current_center = mean(measured);
    let saved_center = mean(saved);
    let (cross, dot) = measured
        .iter()
        .zip(saved)
        .fold((0., 0.), |(cross, dot), (&a, &b)| {
            let a = Vec3::from_array(a) - current_center;
            let b = Vec3::from_array(b) - saved_center;
            (cross + a.cross(b).y, dot + a.x * b.x + a.z * b.z)
        });
    let rotation = Mat4::from_rotation_y(cross.atan2(dot));
    let reference =
        Mat4::from_translation(saved_center - rotation.transform_point3(current_center)) * rotation;
    measured
        .iter()
        .zip(saved)
        .all(|(&a, &b)| {
            reference
                .transform_point3(Vec3::from_array(a))
                .distance(Vec3::from_array(b))
                <= FLOOR_TOLERANCE
        })
        .then_some(reference)
}

#[cfg(test)]
mod tests {
    use super::*;

    const CORNERS: [[f32; 3]; 4] = [
        [-0.34, 0., -0.39],
        [0.35, 0., -0.39],
        [0.35, 0., 0.38],
        [-0.34, 0., 0.38],
    ];

    fn floor(points: [[f32; 3]; 4]) -> RoomFloor {
        RoomFloor::new(SavedFloor {
            session: "saved-neon".into(),
            revision: 14,
            points,
        })
    }

    fn press(floor: &mut RoomFloor, calibration: CalibrationInput, head: Mat4, now: Instant) {
        floor.update(calibration, [false, false], head, now);
        floor.update(calibration, [false, true], head, now);
    }

    fn floor_input(point: [f32; 3]) -> CalibrationInput {
        CalibrationInput {
            floor_target: Some(point),
            right_trigger_active: true,
            ..Default::default()
        }
    }

    #[test]
    fn full_capture_checks_all_corners_and_all_eight_grips_without_changing_saved_floor() {
        let saved = [CORNERS[1], CORNERS[0], CORNERS[3], CORNERS[2]];
        let mut floor = floor(saved);
        let raw_from_saved =
            Mat4::from_translation(Vec3::new(1.3, 0.02, -0.7)) * Mat4::from_rotation_y(1.1);
        let raw = CORNERS.map(|point| {
            raw_from_saved
                .transform_point3(Vec3::from_array(point))
                .to_array()
        });
        let head = Mat4::from_translation(Vec3::new(1.4, 1.65, -0.7))
            * Mat4::from_rotation_y(2.6)
            * Mat4::from_rotation_x(-1.3);
        let mut now = Instant::now();
        for (i, point) in raw.into_iter().enumerate() {
            assert_eq!(floor.guide().unwrap().index, i);
            press(&mut floor, floor_input(point), head, now);
            assert!(floor.calibrating() && !floor.aligned());
            assert_eq!(floor.snapshot().captured, i + 1);
        }
        assert!(floor.guide().is_none());
        assert!((floor.reference().unwrap() * raw_from_saved).abs_diff_eq(Mat4::IDENTITY, 1e-5));
        let frozen_target = floor.controller_guide().unwrap().target;
        let target_offset = raw_from_saved
            .inverse()
            .transform_vector3(frozen_target - head.w_axis.truncate());
        assert!(target_offset.abs_diff_eq(Vec3::from_array(CONTROLLER_TARGETS[0].0), 1e-5));
        for i in 0..CONTROLLER_TARGETS.len() {
            let guide = floor.controller_guide().unwrap();
            assert_eq!(guide.index, i);
            let input = CalibrationInput {
                tracked_right_grip: Some(Mat4::from_translation(guide.target)),
                right_trigger_active: true,
                ..Default::default()
            };
            now += std::time::Duration::from_millis(10);
            press(&mut floor, input, head, now);
            assert_eq!(floor.snapshot().controller_captured, i);
            for _ in 0..28 {
                now += std::time::Duration::from_millis(10);
                floor.update(input, [false, false], head, now);
            }
            assert!(floor.controller_guide().unwrap().ready);
            now += std::time::Duration::from_millis(10);
            floor.update(input, [false, true], head, now);
            assert_eq!(floor.snapshot().controller_captured, i + 1);
            assert_eq!(floor.aligned(), i == 7);
        }
        let wire = serde_json::to_value(floor.snapshot()).unwrap();
        assert_eq!(wire["session"], "saved-neon");
        assert_eq!(wire["revision"], 14);
        assert_eq!(wire["points"], serde_json::json!(saved));
        assert_eq!(wire["total"], 4);
        assert_eq!(wire["captured"], 4);
        assert_eq!(wire["controllerCaptured"], 8);
        assert_eq!(wire["controllerTargetCount"], 8);
        assert_eq!(wire["status"], "aligned");
        assert!(wire["controllerRun"].is_string());
        let samples = wire["controllerSamples"].as_array().unwrap();
        assert_eq!(samples.len(), 8);
        assert!(samples.windows(2).all(|pair| {
            pair[0]["sampledAt"].as_u64().unwrap() < pair[1]["sampledAt"].as_u64().unwrap()
        }));
    }

    #[test]
    fn aligned_square_survives_buttons_tracking_loss_and_runtime_origin_changes() {
        let mut floor = floor(CORNERS);
        let reference =
            Mat4::from_translation(Vec3::new(0.7, 0., -1.2)) * Mat4::from_rotation_y(0.85);
        floor.status = Status::Aligned;
        floor.reference = Some(reference);
        floor.points = CORNERS.to_vec();
        let head = Mat4::from_rotation_y(-2.);
        for button_down in [true, false, true] {
            for triggers in [[false; 2], [true, false], [true; 2]] {
                let input = CalibrationInput {
                    button_down,
                    ..floor_input(CORNERS[0])
                };
                floor.update(input, triggers, head, Instant::now());
                floor.tracking_lost();
                assert!(floor.aligned());
                assert_eq!(floor.reference(), Some(reference));
            }
        }
        let old_from_new =
            Mat4::from_translation(Vec3::new(-1., 0., 0.6)) * Mat4::from_rotation_y(1.7);
        floor.reference_changed(Some(old_from_new));
        let new_head = old_from_new.inverse() * head;
        assert!((floor.reference().unwrap() * new_head).abs_diff_eq(reference * head, 1e-5));
        floor.reference_changed(None);
        assert!(floor.calibrating());
        assert!(floor.reference().is_none());
    }

    #[test]
    fn same_front_edge_cannot_hide_a_distorted_or_reflected_back() {
        let mut floor = floor(CORNERS);
        let now = Instant::now();
        for point in CORNERS[..3].iter().copied() {
            press(&mut floor, floor_input(point), Mat4::IDENTITY, now);
        }
        press(
            &mut floor,
            floor_input([-0.34, 0., 0.7]),
            Mat4::IDENTITY,
            now,
        );
        assert_eq!(floor.snapshot().captured, 3);
        assert!(floor.guide().unwrap().retry.is_some());
        let reflected = CORNERS.map(|[x, y, z]| [x, y, -z]);
        assert!(fit_reference(&reflected, &CORNERS).is_none());
    }

    #[test]
    fn square_is_locked_even_during_grip_checks() {
        let mut floor = floor(CORNERS);
        let now = Instant::now();
        let b = CalibrationInput {
            button_down: true,
            ..Default::default()
        };
        floor.update(b, [true, false], Mat4::IDENTITY, now);
        for point in CORNERS[..2].iter().copied() {
            press(&mut floor, floor_input(point), Mat4::IDENTITY, now);
        }
        assert_eq!(floor.snapshot().status, Status::CheckingController);
        assert!(!floor.aligned());
        let target = floor.controller_guide().unwrap().target;
        let input = CalibrationInput {
            tracked_right_grip: Some(Mat4::from_translation(target)),
            right_trigger_active: true,
            ..Default::default()
        };
        for i in 0..20 {
            floor.update(
                input,
                [false; 2],
                Mat4::IDENTITY,
                now + std::time::Duration::from_millis(i * 10),
            );
        }
        floor.tracking_lost();
        floor.update(
            input,
            [false, true],
            Mat4::IDENTITY,
            now + std::time::Duration::from_millis(280),
        );
        assert_eq!(floor.snapshot().controller_captured, 0);
        let reference = floor.reference().unwrap();
        floor.update(b, [false; 2], Mat4::IDENTITY, now);
        assert_eq!(floor.reference(), Some(reference));
        assert_eq!(floor.controller_guide().unwrap().target, target);
        let change = Mat4::from_rotation_y(1.2);
        floor.reference_changed(Some(change));
        let new_target = floor.controller_guide().unwrap().target;
        assert!(change
            .transform_point3(new_target)
            .abs_diff_eq(target, 1e-5));
        assert_eq!(floor.reference(), Some(reference * change));
    }

    #[test]
    fn b_can_retry_when_no_square_has_been_measured() {
        let mut floor = floor(CORNERS);
        let now = Instant::now();
        let b = CalibrationInput {
            button_down: true,
            ..Default::default()
        };
        floor.room_unavailable();
        assert!(!floor.calibrating() && !floor.aligned());
        floor.update(CalibrationInput::default(), [false; 2], Mat4::IDENTITY, now);
        floor.update(b, [false; 2], Mat4::IDENTITY, now);
        assert!(floor.calibrating());
        assert_eq!(floor.guide().unwrap().index, 0);
    }
}
