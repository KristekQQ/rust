//! Native OpenXR host. Vulkan ownership/import is confined to this adapter.
use crate::app::{pose, projection, App};
use crate::measurement::{AppMetrics, FrameRecord, Recorder, Setup};
use ash::vk::{self, Handle};
use openxr as xr;
mod room_markers;
#[cfg(all(target_os = "android", feature = "thalassa-belfry"))]
mod warden_audio;
use std::error::Error;
use webgpu_wasm::render::target::{RenderTarget, RenderView, Viewport};
use webgpu_wasm::rim_game::XrGrappleInput;
type Result<T> = std::result::Result<T, Box<dyn Error>>;
const STEREO: xr::ViewConfigurationType = xr::ViewConfigurationType::PRIMARY_STEREO;

pub use webgpu_wasm::frame_input::FrameInput;
#[derive(Clone, Copy, Default)]
pub struct CalibrationInput {
    pub button_down: bool,
    pub tracked_right_grip: Option<glam::Mat4>,
    pub right_trigger_active: bool,
    pub floor_target: Option<[f32; 3]>,
}

impl CalibrationInput {
    pub fn tracked_tip(self) -> Option<[f32; 3]> {
        self.tracked_right_grip
            .map(|grip| grip.transform_point3(glam::Vec3::new(0., 0., -0.08)))
            .filter(|tip| tip.is_finite())
            .map(|tip| tip.to_array())
    }
}

#[derive(Clone, Copy)]
pub struct ControllerGuide {
    pub label: &'static [u8],
    /// Target and grip origin expressed in the current OpenXR reference space.
    pub target: glam::Vec3,
    pub grip: Option<glam::Vec3>,
    pub ready: bool,
    pub index: usize,
    pub total: usize,
    pub radius: f32,
}

#[derive(Clone, Copy)]
pub struct FloorGuide {
    pub index: usize,
    pub total: usize,
    pub plan: Option<[[f32; 3]; 4]>,
    pub retry: Option<&'static [u8]>,
}

#[derive(Clone, Copy)]
pub enum CalibrationNotice {
    AlignFloor,
    FloorReady,
    SharedFloorReady,
    HandReady,
    RoomUnavailable,
}

/// Tracked joint positions in the same reference space and predicted frame as
/// the eyes. Missing tracking is never replaced with an old or identity pose.
#[cfg(feature = "hand-tracking")]
pub type FingerJoints = [Option<glam::Vec3>; xr::HAND_JOINT_COUNT];

#[cfg(feature = "hand-tracking")]
fn optical_joints(
    world: &xr::Space,
    tracker: &xr::HandTracker,
    time: xr::Time,
) -> Option<FingerJoints> {
    let joints = world.locate_hand_joints(tracker, time).ok()??;
    let valid = xr::SpaceLocationFlags::POSITION_VALID | xr::SpaceLocationFlags::POSITION_TRACKED;
    let points = joints.map(|joint| {
        let p = joint.pose.position;
        let v = glam::Vec3::new(p.x, p.y, p.z);
        (joint.location_flags.contains(valid) && v.is_finite()).then_some(v)
    });
    points[xr::HandJoint::PALM].map(|_| points)
}

pub trait HostApp {
    #[cfg(feature = "hand-tracking")]
    fn set_squeeze(&mut self, _values: [f32; 2]) {}
    #[cfg(feature = "hand-tracking")]
    fn wants_fingers(&self) -> bool {
        false
    }
    #[cfg(feature = "hand-tracking")]
    fn set_fingers(&mut self, _hands: [Option<FingerJoints>; 2]) {}
    #[cfg(feature = "thalassa-belfry")]
    fn warden_audio(&self) -> Option<(glam::Vec3, f32, u32)> {
        None
    }
    fn boss_health(&self) -> Option<(u32, u32)> {
        None
    }
    #[cfg(feature = "thalassa-belfry")]
    fn blade_skills(&self) -> webgpu_wasm::rim_game::duel::BladeSkills {
        Default::default()
    }
    #[cfg(feature = "thalassa-belfry")]
    fn power_input(&mut self, _down: Option<bool>) -> bool {
        false
    }
    fn measurement_setup(&self) -> Option<Setup> {
        None
    }
    fn measurement_metrics(&self) -> AppMetrics {
        AppMetrics::default()
    }
    /// Opt in only when gameplay resets its own coordinate-dependent history.
    fn recenterable_floor(&self) -> bool {
        false
    }
    fn set_xr(&mut self, active: bool);
    fn set_refresh_hz(&mut self, hz: Option<f32>);
    fn reset_tracking(&mut self);
    /// No controller samples will be delivered for this predicted frame.
    fn input_frame_skipped(&mut self) {}
    fn reset_frame_clock(&mut self);
    fn toggle_info(&mut self) -> std::result::Result<(), String>;
    fn controller_guide(&self) -> Option<ControllerGuide> {
        None
    }
    fn floor_guide(&self) -> Option<FloorGuide> {
        None
    }
    fn calibration_notice(&self) -> Option<CalibrationNotice> {
        None
    }
    fn wants_room_view(&self) -> bool {
        false
    }
    fn room_points(&self) -> &[[f32; 3]] {
        &[]
    }
    fn room_check_mode(&self) -> bool {
        false
    }
    fn room_view_failed(&mut self) {}
    fn uses_calibration_controls(&self) -> bool {
        false
    }
    fn uses_grapple_controls(&self) -> bool {
        false
    }
    #[cfg(feature = "thalassa-belfry")]
    fn primary_input(
        &mut self,
        down: Option<bool>,
        _head: Option<glam::Mat4>,
        _dt: f32,
    ) -> std::result::Result<bool, String> {
        Ok(down.unwrap_or(false))
    }
    #[cfg(feature = "thalassa")]
    fn route_input(
        &mut self,
        _down: Option<bool>,
        _head: Option<glam::Mat4>,
        _dt: f32,
    ) -> std::result::Result<(), String> {
        Ok(())
    }
    fn reference_space_changed(&mut self, _previous_from_current: Option<glam::Mat4>) {
        self.reset_tracking();
    }
    fn tick_xr_input(
        &mut self,
        input: FrameInput,
        _calibration: CalibrationInput,
    ) -> std::result::Result<(), String> {
        self.tick_input(input)
    }
    fn tick_grapple_input(
        &mut self,
        input: FrameInput,
        calibration: CalibrationInput,
        _grapples: [XrGrappleInput; 2],
    ) -> std::result::Result<(), String> {
        self.tick_xr_input(input, calibration)
    }
    fn reference(&self) -> glam::Mat4;
    fn tick_input(&mut self, input: FrameInput) -> std::result::Result<(), String>;
    fn render(
        &mut self,
        view: RenderView,
        target: &RenderTarget<'_>,
        slot: u32,
    ) -> std::result::Result<(), String>;
    fn frame_submitted(&mut self, work: std::time::Duration);
    fn take_haptics(&mut self) -> [f32; 2] {
        [0.; 2]
    }
}
// Optional recorder clocks do not run in ordinary builds without a run config.
struct MeasurementFrame {
    record: FrameRecord,
    stage_started: std::time::Instant,
}
impl MeasurementFrame {
    fn mark(&mut self, stage: usize) {
        let now = std::time::Instant::now();
        self.record.stages_ns[stage] = now.duration_since(self.stage_started).as_nanos() as u64;
        self.stage_started = now;
    }
    fn finish(
        mut self,
        recorder: &mut Recorder,
        origin: std::time::Instant,
        last: &mut Option<std::time::Instant>,
        app: &dyn HostApp,
        rendered: bool,
    ) {
        self.record.app = app.measurement_metrics();
        let now = std::time::Instant::now();
        self.record.monotonic_ns = now.duration_since(origin).as_nanos() as u64;
        if rendered {
            self.record.app_interval_ns = last.map(|t| now.duration_since(t).as_nanos() as u64);
            *last = Some(now);
        }
        recorder.record(self.record);
    }
}
impl HostApp for App {
    #[cfg(feature = "thalassa-belfry")]
    fn warden_audio(&self) -> Option<(glam::Vec3, f32, u32)> {
        self.content.game.warden_audio()
    }
    #[cfg(feature = "thalassa-belfry")]
    fn boss_health(&self) -> Option<(u32, u32)> {
        self.content.game.court_health()
    }
    #[cfg(feature = "thalassa-belfry")]
    fn blade_skills(&self) -> webgpu_wasm::rim_game::duel::BladeSkills {
        self.content.game.blade_skills()
    }
    #[cfg(feature = "thalassa-belfry")]
    fn power_input(&mut self, down: Option<bool>) -> bool {
        self.content.belfry_power_input(down)
    }
    #[cfg(feature = "thalassa")]
    fn measurement_setup(&self) -> Option<Setup> {
        self.tour.setup.clone()
    }
    #[cfg(feature = "thalassa")]
    fn measurement_metrics(&self) -> AppMetrics {
        AppMetrics {
            draws: self.renderer.draw_calls as u64,
            upload_bytes: self.renderer.upload_bytes as u64,
            cue_index: self.tour.phase,
            ..Default::default()
        }
    }

    fn set_xr(&mut self, active: bool) {
        self.content.game.set_xr(active);
    }
    fn set_refresh_hz(&mut self, hz: Option<f32>) {
        self.info.refresh_hz = hz;
    }
    fn reset_tracking(&mut self) {
        self.content.player.reset_tracking(&mut self.renderer.scene);
        #[cfg(feature = "thalassa")]
        self.input_frame_skipped();
    }
    #[cfg(feature = "thalassa")]
    fn input_frame_skipped(&mut self) {
        self.content.cancel_route_hold();
        self.hook_pulse = [0.; 2];
        self.content
            .game
            .reset_xr_grapples(&mut self.renderer.scene);
        #[cfg(feature = "thalassa-belfry")]
        {
            self.grip_down = [false; 2];
            self.content.sync_thalassa(&mut self.renderer.scene);
        }
    }
    #[cfg(feature = "thalassa")]
    fn uses_grapple_controls(&self) -> bool {
        true
    }
    #[cfg(feature = "thalassa-belfry")]
    fn primary_input(
        &mut self,
        down: Option<bool>,
        head: Option<glam::Mat4>,
        dt: f32,
    ) -> std::result::Result<bool, String> {
        self.content
            .belfry_primary_input(&mut self.renderer.scene, down, head, dt)
    }
    #[cfg(feature = "thalassa")]
    fn route_input(
        &mut self,
        down: Option<bool>,
        head: Option<glam::Mat4>,
        dt: f32,
    ) -> std::result::Result<(), String> {
        if self
            .content
            .belfry_route_input(&mut self.renderer.scene, down, head, dt)?
        {
            self.hook_pulse = [0.; 2];
        }
        #[cfg(feature = "thalassa-mukade")]
        if let Err(error) = self.progress_arena(head) {
            log::error!("Mukade arena switch: {error}");
        }
        Ok(())
    }
    fn reset_frame_clock(&mut self) {
        App::reset_frame_clock(self);
    }
    fn toggle_info(&mut self) -> std::result::Result<(), String> {
        App::toggle_info(self)
    }
    fn reference(&self) -> glam::Mat4 {
        let origin = self.content.game.xr_origin;
        #[cfg(feature = "thalassa")]
        let origin = origin * glam::Mat4::from_translation(glam::Vec3::Y * self.tour.lift);
        origin
    }
    fn tick_input(&mut self, input: FrameInput) -> std::result::Result<(), String> {
        #[cfg(feature = "thalassa")]
        return self.tick_grapple_input(
            input,
            CalibrationInput::default(),
            [XrGrappleInput::default(); 2],
        );
        #[cfg(not(feature = "thalassa"))]
        self.tick_xr(
            input.dt,
            input.head,
            input.hands,
            input.rays[1],
            input.axes,
            input.triggers[1],
            input.primary,
        )
    }
    #[cfg(feature = "thalassa")]
    fn tick_grapple_input(
        &mut self,
        mut input: FrameInput,
        _calibration: CalibrationInput,
        grapples: [XrGrappleInput; 2],
    ) -> std::result::Result<(), String> {
        let scripted = self.tour.scripted();
        self.tour
            .prepare(&mut input, &mut self.content.game, &mut self.renderer.scene)?;
        let grapples = if scripted {
            [XrGrappleInput::default(); 2]
        } else {
            grapples
        };
        let before = self.content.game.player.hooks;
        let hits = self.content.game.player.xr_blade_hits;
        #[cfg(feature = "thalassa-belfry")]
        let pulls = self.content.game.player.xr_tugs;
        #[cfg(feature = "thalassa-belfry")]
        let (returning, jumps, dashes, dash) = {
            let p = &self.content.game.player;
            (p.returning, p.jump_count, p.dash_count, input.primary)
        };
        self.tick_xr_with_grapples(input, grapples)?;
        let after = self.content.game.player.hooks;
        #[cfg(feature = "thalassa-belfry")]
        if before.map(|p| p.is_some()) != after.map(|p| p.is_some()) {
            log::info!("Belfry catches {:?}", after.map(|p| p.is_some()));
        }
        // Give the strongest kick only on contact, once in the firing hand.
        self.hook_pulse = std::array::from_fn(|i| {
            if self.content.game.player.xr_blade_hits[i] == hits[i].wrapping_add(1) {
                log::info!(
                    "Thalassa blade hit hand={i} hp={:?}",
                    self.boss_health().map(|(hp, _)| hp)
                );
                0.84
            } else if before[i].is_none() && after[i].is_some() {
                0.62
            } else {
                0.
            }
        });
        #[cfg(feature = "thalassa-belfry")]
        if !scripted {
            let p = &self.content.game.player;
            for (i, hand) in grapples.into_iter().enumerate() {
                if p.xr_tugs[i] == pulls[i].wrapping_add(1) {
                    self.hook_pulse[i] = self.hook_pulse[i].max(0.52);
                    log::info!("Belfry chain tug hand={i}");
                }
                let held = hand.squeeze.is_some_and(|s| {
                    if self.grip_down[i] {
                        s > 0.4
                    } else {
                        s >= 0.55
                    }
                });
                if held && !self.grip_down[i] {
                    let result = if after[i].is_some() {
                        "attached"
                    } else if hand.grip.is_none() || hand.ray.is_none() {
                        "tracking"
                    } else if returning[i].is_some() {
                        "returning"
                    } else if p.xr_outbound[i].is_some() {
                        "flying"
                    } else {
                        "no target or not armed"
                    };
                    log::info!("Belfry grip {i} {result}");
                    if after[i].is_none() && self.hook_pulse[i] == 0. {
                        self.hook_pulse[i] = 0.16;
                    }
                }
                if before[i].is_some() && after[i].is_none() {
                    log::info!(
                        "Belfry grip {i} line cleared, tracked={}",
                        hand.grip.is_some() && hand.ray.is_some() && hand.squeeze.is_some()
                    );
                }
                if returning[i].is_some()
                    && p.returning[i].is_none()
                    && !held
                    && hand.grip.is_some()
                    && hand.ray.is_some()
                    && hand.squeeze.is_some()
                {
                    self.hook_pulse[i] = self.hook_pulse[i].max(0.24);
                }
                self.grip_down[i] = held;
            }
            if dash || p.jump_count != jumps {
                log::info!(
                    "Belfry jump={} dash={}",
                    p.jump_count != jumps,
                    p.dash_count != dashes
                );
            }
        }
        Ok(())
    }
    #[cfg(feature = "thalassa")]
    fn take_haptics(&mut self) -> [f32; 2] {
        std::mem::take(&mut self.hook_pulse)
    }
    fn render(
        &mut self,
        view: RenderView,
        target: &RenderTarget<'_>,
        slot: u32,
    ) -> std::result::Result<(), String> {
        App::render(self, view, target, slot)
    }
    fn frame_submitted(&mut self, work: std::time::Duration) {
        App::frame_submitted(self, work);
    }
}
pub(crate) fn preferred_refresh_rate(rates: &[f32]) -> Option<f32> {
    [120., 90.]
        .into_iter()
        .find(|target| rates.iter().any(|hz| (*hz - target).abs() < 0.1))
}

pub(crate) fn floor_reference(
    types: &[xr::ReferenceSpaceType],
    local_floor: bool,
) -> Option<xr::ReferenceSpaceType> {
    if local_floor && types.contains(&xr::ReferenceSpaceType::LOCAL_FLOOR_EXT) {
        Some(xr::ReferenceSpaceType::LOCAL_FLOOR_EXT)
    } else if types.contains(&xr::ReferenceSpaceType::STAGE) {
        Some(xr::ReferenceSpaceType::STAGE)
    } else {
        None
    }
}

#[derive(Default)]
pub(crate) struct ReferenceChanges(std::collections::BTreeMap<i64, Option<glam::Mat4>>);
impl ReferenceChanges {
    pub(crate) fn schedule(&mut self, time: i64, previous_from_new: Option<glam::Mat4>) {
        self.0
            .entry(time)
            .and_modify(|existing| {
                if *existing != previous_from_new {
                    *existing = None;
                }
            })
            .or_insert(previous_from_new);
    }

    /// The outer option indicates a change is due. The inner one holds the
    /// transform across all due changes when each reported pose is valid.
    pub(crate) fn take_due(&mut self, time: i64) -> Option<Option<glam::Mat4>> {
        let mut due = None;
        while self
            .0
            .first_key_value()
            .is_some_and(|(change, _)| *change <= time)
        {
            let (_, previous_from_new) = self.0.pop_first().expect("scheduled change");
            let previous_from_current = due.unwrap_or(Some(glam::Mat4::IDENTITY));
            due = Some(
                previous_from_current
                    .zip(previous_from_new)
                    .map(|(a, b)| a * b),
            );
        }
        due
    }
}

fn reference_change_pose(event: xr::ReferenceSpaceChangePending<'_>) -> Option<glam::Mat4> {
    if !event.pose_valid() {
        return None;
    }
    let p = event.pose_in_previous_space();
    let rotation = glam::Quat::from_xyzw(
        p.orientation.x,
        p.orientation.y,
        p.orientation.z,
        p.orientation.w,
    );
    let translation = glam::Vec3::new(p.position.x, p.position.y, p.position.z);
    (rotation.is_finite() && rotation.is_normalized() && translation.is_finite())
        .then(|| glam::Mat4::from_rotation_translation(rotation, translation))
}

unsafe fn graphics(
    xr: &xr::Instance,
    system: xr::SystemId,
) -> Result<(
    wgpu::Instance,
    wgpu::Device,
    wgpu::Queue,
    ash::Instance,
    ash::Device,
    vk::PhysicalDevice,
    u32,
)> {
    let req = xr.graphics_requirements::<xr::Vulkan>(system)?;
    let version = vk::API_VERSION_1_1;
    if req.min_api_version_supported > xr::Version::new(1, 1, 0) {
        return Err("Runtime requires newer Vulkan than this prototype".into());
    }
    let entry = ash::Entry::load()?;
    let flags = wgpu::InstanceFlags::empty();
    let get_instance_proc_addr = entry.static_fn().get_instance_proc_addr;
    let extensions = wgpu::hal::vulkan::Instance::desired_extensions(&entry, version, flags)?;
    let ext: Vec<_> = extensions.iter().map(|e| e.as_ptr()).collect();
    let info = vk::ApplicationInfo::default().api_version(version);
    let create = vk::InstanceCreateInfo::default()
        .application_info(&info)
        .enabled_extension_names(&ext);
    let raw = xr
        .create_vulkan_instance(
            system,
            std::mem::transmute(entry.static_fn().get_instance_proc_addr),
            &create as *const _ as _,
        )?
        .map_err(vk::Result::from_raw)?;
    let vk_instance = ash::Instance::load(entry.static_fn(), vk::Instance::from_raw(raw as _));
    let physical = vk::PhysicalDevice::from_raw(xr.vulkan_graphics_device(system, raw)? as _);
    // HAL owns the instance; clones below only hold function tables, never destroy it.
    let hal = wgpu::hal::vulkan::Instance::from_raw(
        entry,
        vk_instance.clone(),
        version,
        32,
        None,
        extensions,
        flags,
        Default::default(),
        false,
        None,
    )?;
    let exposed = hal
        .expose_adapter(physical)
        .ok_or("OpenXR GPU unsupported by wgpu")?;
    let instance = wgpu::Instance::from_hal::<wgpu::hal::api::Vulkan>(hal);
    let adapter = instance.create_adapter_from_hal(exposed);
    let features = if cfg!(feature = "frame-profiling") {
        adapter.features()
            & (wgpu::Features::TIMESTAMP_QUERY | wgpu::Features::TIMESTAMP_QUERY_INSIDE_PASSES)
    } else {
        wgpu::Features::empty()
    };
    let limits = wgpu::Limits::default().using_resolution(adapter.limits());
    let hal_adapter = adapter
        .as_hal::<wgpu::hal::api::Vulkan>()
        .ok_or("Expected Vulkan adapter")?;
    let extensions = hal_adapter.required_device_extensions(features);
    let mut physical_features = hal_adapter.physical_device_features(&extensions, features);
    let ext: Vec<_> = extensions.iter().map(|e| e.as_ptr()).collect();
    // wgpu Vulkan adapter currently requires graphics+compute in queue family zero.
    let family = 0;
    let queues = vk_instance.get_physical_device_queue_family_properties(physical);
    if !queues.first().is_some_and(|q| {
        q.queue_flags
            .contains(vk::QueueFlags::GRAPHICS | vk::QueueFlags::COMPUTE)
    }) {
        return Err("Queue family zero cannot drive wgpu".into());
    }
    let queues = [vk::DeviceQueueCreateInfo::default()
        .queue_family_index(family)
        .queue_priorities(&[1.])];
    let create = physical_features.add_to_device_create(
        vk::DeviceCreateInfo::default()
            .queue_create_infos(&queues)
            .enabled_extension_names(&ext),
    );
    let raw = xr
        .create_vulkan_device(
            system,
            std::mem::transmute(get_instance_proc_addr),
            physical.as_raw() as _,
            &create as *const _ as _,
        )?
        .map_err(vk::Result::from_raw)?;
    let vk_device = ash::Device::load(vk_instance.fp_v1_0(), vk::Device::from_raw(raw as _));
    let memory = wgpu::MemoryHints::default();
    let hal_device = hal_adapter.device_from_raw(
        vk_device.clone(),
        None,
        &extensions,
        features,
        &limits,
        &memory,
        family,
        0,
    )?;
    drop(hal_adapter);
    let (device, queue) = adapter.create_device_from_hal(
        hal_device,
        &wgpu::DeviceDescriptor {
            label: Some("Rim OpenXR Vulkan"),
            required_features: features,
            required_limits: limits,
            ..Default::default()
        },
    )?;
    Ok((
        instance,
        device,
        queue,
        vk_instance,
        vk_device,
        physical,
        family,
    ))
}

// Declared after imported attachments: Drop runs before swapchain teardown on
// every exit, including a render/submit failure half-way through a stereo frame.
struct DrainGpu(wgpu::Device);
impl Drop for DrainGpu {
    fn drop(&mut self) {
        let _ = self.0.poll(wgpu::PollType::wait_indefinitely());
    }
}

struct Controls {
    set: xr::ActionSet,
    grip: xr::Action<xr::Posef>,
    aim: xr::Action<xr::Posef>,
    stick: xr::Action<xr::Vector2f>,
    trigger: xr::Action<f32>,
    squeeze: Option<xr::Action<f32>>,
    haptic: xr::Action<xr::Haptic>,
    dash: xr::Action<bool>,
    #[cfg(feature = "thalassa-belfry")]
    charge: xr::Action<bool>,
    #[cfg(feature = "thalassa-belfry")]
    empower: xr::Action<bool>,
    info_toggle: xr::Action<bool>,
    #[cfg(feature = "thalassa")]
    route: xr::Action<bool>,
    calibration_button: Option<xr::Action<bool>>,
    paths: [xr::Path; 2],
    grips: [xr::Space; 2],
    rays: [xr::Space; 2],
}
impl Controls {
    fn new(
        instance: &xr::Instance,
        session: &xr::Session<xr::Vulkan>,
        enable_calibration: bool,
        enable_grapples: bool,
    ) -> Result<Self> {
        let paths = [
            instance.string_to_path("/user/hand/left")?,
            instance.string_to_path("/user/hand/right")?,
        ];
        let set = instance.create_action_set("gameplay", "Rim gameplay", 0)?;
        let grip = set.create_action::<xr::Posef>("grip", "Grip pose", &paths)?;
        let aim = set.create_action::<xr::Posef>("aim", "Aim pose", &paths)?;
        let stick = set.create_action::<xr::Vector2f>("move", "Movement", &paths)?;
        let trigger = set.create_action::<f32>("trigger", "Trigger", &paths)?;
        // Both controller schemes use the same OpenXR squeeze action.
        let squeeze = if enable_grapples || cfg!(feature = "hand-tracking") {
            let label = if enable_grapples {
                "Grapple"
            } else {
                "Hold equipment"
            };
            Some(set.create_action::<f32>("squeeze", label, &paths)?)
        } else {
            None
        };
        let haptic = set.create_action::<xr::Haptic>("haptic", "Cut feedback", &paths)?;
        let dash = set.create_action::<bool>("dash", "Dash", &[])?;
        let info_toggle =
            set.create_action::<bool>("info_toggle", "Toggle performance panel", &[])?;
        let mut bindings = Vec::new();
        #[cfg(feature = "thalassa")]
        let route = set.create_action::<bool>(
            "belfry_route",
            "Tap X for safe ground, hold to switch terrace",
            &[],
        )?;
        #[cfg(feature = "thalassa")]
        bindings.push(xr::Binding::new(
            &route,
            instance.string_to_path("/user/hand/left/input/x/click")?,
        ));
        #[cfg(feature = "thalassa-belfry")]
        let charge =
            set.create_action::<bool>("blade_charge", "Charge blades or hold to restart", &[])?;
        #[cfg(feature = "thalassa-belfry")]
        let empower = set.create_action::<bool>("blade_power", "Empower blades", &[])?;
        #[cfg(feature = "thalassa-belfry")]
        bindings.push(xr::Binding::new(
            &charge,
            instance.string_to_path("/user/hand/right/input/a/click")?,
        ));
        let dash_path = if cfg!(feature = "thalassa-belfry") {
            "/user/hand/right/input/thumbstick/click"
        } else {
            "/user/hand/right/input/a/click"
        };
        bindings.push(xr::Binding::new(&dash, instance.string_to_path(dash_path)?));
        bindings.push(xr::Binding::new(
            &info_toggle,
            instance.string_to_path("/user/hand/left/input/y/click")?,
        ));
        let calibration_button = if enable_calibration {
            Some(set.create_action::<bool>(
                "camera_calibration",
                "Hold B to calibrate camera",
                &[],
            )?)
        } else {
            None
        };
        bindings.push(xr::Binding::new(
            #[cfg(feature = "thalassa-belfry")]
            &empower,
            #[cfg(not(feature = "thalassa-belfry"))]
            calibration_button.as_ref().unwrap_or(&info_toggle),
            instance.string_to_path("/user/hand/right/input/b/click")?,
        ));
        for hand in ["left", "right"] {
            bindings.push(xr::Binding::new(
                &haptic,
                instance.string_to_path(&format!("/user/hand/{hand}/output/haptic"))?,
            ));
            if let Some(squeeze) = &squeeze {
                bindings.push(xr::Binding::new(
                    squeeze,
                    instance.string_to_path(&format!("/user/hand/{hand}/input/squeeze/value"))?,
                ));
            }
            for (action, suffix) in [
                (0, "grip/pose"),
                (1, "aim/pose"),
                (2, "thumbstick"),
                (3, "trigger/value"),
            ] {
                let path = instance.string_to_path(&format!("/user/hand/{hand}/input/{suffix}"))?;
                bindings.push(match action {
                    0 => xr::Binding::new(&grip, path),
                    1 => xr::Binding::new(&aim, path),
                    2 => xr::Binding::new(&stick, path),
                    _ => xr::Binding::new(&trigger, path),
                });
            }
        }
        instance.suggest_interaction_profile_bindings(
            instance.string_to_path("/interaction_profiles/oculus/touch_controller")?,
            &bindings,
        )?;
        session.attach_action_sets(&[&set])?;
        let grips = [
            grip.create_space(session.clone(), paths[0], xr::Posef::IDENTITY)?,
            grip.create_space(session.clone(), paths[1], xr::Posef::IDENTITY)?,
        ];
        let rays = [
            aim.create_space(session.clone(), paths[0], xr::Posef::IDENTITY)?,
            aim.create_space(session.clone(), paths[1], xr::Posef::IDENTITY)?,
        ];
        Ok(Self {
            set,
            grip,
            aim,
            stick,
            trigger,
            squeeze,
            haptic,
            dash,
            #[cfg(feature = "thalassa-belfry")]
            charge,
            #[cfg(feature = "thalassa-belfry")]
            empower,
            info_toggle,
            #[cfg(feature = "thalassa")]
            route,
            calibration_button,
            paths,
            grips,
            rays,
        })
    }
    fn locate_with_flags(
        space: &xr::Space,
        world: &xr::Space,
        time: xr::Time,
    ) -> Result<(Option<glam::Mat4>, xr::SpaceLocationFlags)> {
        let loc = space.locate(world, time)?;
        let flags = loc.location_flags;
        let matrix = flags
            .contains(
                xr::SpaceLocationFlags::POSITION_VALID | xr::SpaceLocationFlags::ORIENTATION_VALID,
            )
            .then(|| pose(loc.pose));
        Ok((matrix, flags))
    }
}

pub fn run(
    read: impl Fn(&str) -> std::result::Result<Vec<u8>, String> + Send + Sync + 'static,
    alive: &mut dyn FnMut() -> bool,
) -> Result<()> {
    let source = std::sync::Arc::new(read);
    run_with(
        if cfg!(feature = "thalassa") {
            "Thalassa"
        } else {
            "Kristek Rim Native"
        },
        source.as_ref(),
        alive,
        &mut |device, queue, format, read| {
            let app = App::new(device, queue, format, read)?;
            #[cfg(feature = "thalassa-mukade")]
            let app = {
                let mut app = app;
                let source = source.clone();
                app.content.set_arena_reader(move |name| source(name));
                app
            };
            Ok(Box::new(app) as Box<dyn HostApp>)
        },
    )
}

fn submit_room(
    stream: &mut xr::FrameStream<xr::Vulkan>,
    time: xr::Time,
    layer: &xr::PassthroughLayer,
    overlay: Option<&xr::CompositionLayerProjection<'_, xr::Vulkan>>,
) -> xr::Result<()> {
    let raw = xr::sys::CompositionLayerPassthroughFB {
        ty: xr::sys::CompositionLayerPassthroughFB::TYPE,
        next: std::ptr::null(),
        flags: xr::CompositionLayerFlags::EMPTY,
        space: xr::sys::Space::NULL,
        layer_handle: *layer.inner(),
    };
    // All OpenXR composition layers start with CompositionLayerBaseHeader.
    // The full typed structure and layer handle live until xrEndFrame returns.
    let base =
        unsafe { &*std::ptr::from_ref(&raw).cast::<xr::CompositionLayerBase<'_, xr::Vulkan>>() };
    match overlay {
        Some(overlay) => stream.end(time, xr::EnvironmentBlendMode::OPAQUE, &[base, overlay]),
        None => stream.end(time, xr::EnvironmentBlendMode::OPAQUE, &[base]),
    }
}

pub fn run_with(
    application_name: &str,
    read: &dyn Fn(&str) -> std::result::Result<Vec<u8>, String>,
    alive: &mut dyn FnMut() -> bool,
    create: &mut dyn FnMut(
        wgpu::Device,
        wgpu::Queue,
        wgpu::TextureFormat,
        &dyn Fn(&str) -> std::result::Result<Vec<u8>, String>,
    ) -> std::result::Result<Box<dyn HostApp>, String>,
) -> Result<()> {
    let entry = unsafe { xr::Entry::load()? };
    #[cfg(target_os = "android")]
    entry.initialize_android_loader()?;
    let available = entry.enumerate_extensions()?;
    if !available.khr_vulkan_enable2 {
        return Err("OpenXR runtime lacks XR_KHR_vulkan_enable2".into());
    }
    let mut extensions = xr::ExtensionSet::default();
    extensions.khr_vulkan_enable2 = true;
    #[cfg(feature = "hand-tracking")]
    {
        extensions.ext_hand_tracking = available.ext_hand_tracking;
    }
    extensions.fb_display_refresh_rate = available.fb_display_refresh_rate;
    extensions.fb_passthrough = available.fb_passthrough;
    extensions.ext_local_floor = available.ext_local_floor;
    #[cfg(target_os = "android")]
    {
        extensions.khr_android_create_instance = true;
    }
    let instance = entry.create_instance(
        &xr::ApplicationInfo {
            application_name,
            application_version: 1,
            engine_name: "Kristek Rust",
            engine_version: 1,
            api_version: xr::Version::new(1, 0, 0),
        },
        &extensions,
        &[],
    )?;
    log::info!("OpenXR runtime: {:?}", instance.properties()?);
    let system = instance.system(xr::FormFactor::HEAD_MOUNTED_DISPLAY)?;
    let (_wgpu_instance, device, queue, vk_instance, vk_device, physical, family) =
        unsafe { graphics(&instance, system)? };
    let (session, mut waiter, mut stream) = unsafe {
        instance.create_session::<xr::Vulkan>(
            system,
            &xr::vulkan::SessionCreateInfo {
                instance: vk_instance.handle().as_raw() as _,
                physical_device: physical.as_raw() as _,
                device: vk_device.handle().as_raw() as _,
                queue_family_index: family,
                queue_index: 0,
            },
        )?
    };
    let head = session.create_reference_space(xr::ReferenceSpaceType::VIEW, xr::Posef::IDENTITY)?;
    let views = instance.enumerate_view_configuration_views(system, STEREO)?;
    if views.len() != 2 {
        return Err("Expected two stereo views".into());
    }
    let (width, height) = (
        views
            .iter()
            .map(|v| v.recommended_image_rect_width)
            .max()
            .unwrap(),
        views
            .iter()
            .map(|v| v.recommended_image_rect_height)
            .max()
            .unwrap(),
    );
    #[cfg(feature = "thalassa")]
    log::info!("Thalassa OpenXR target per eye {}x{}", width, height);
    let formats = session.enumerate_swapchain_formats()?;
    let raw_format = [vk::Format::R8G8B8A8_SRGB, vk::Format::B8G8R8A8_SRGB]
        .into_iter()
        .find(|f| formats.contains(&(f.as_raw() as u32)))
        .ok_or("Runtime lacks an sRGB swapchain format")?;
    let format = if raw_format == vk::Format::R8G8B8A8_SRGB {
        wgpu::TextureFormat::Rgba8UnormSrgb
    } else {
        wgpu::TextureFormat::Bgra8UnormSrgb
    };
    let mut swapchain = session.create_swapchain(&xr::SwapchainCreateInfo {
        create_flags: xr::SwapchainCreateFlags::EMPTY,
        usage_flags: xr::SwapchainUsageFlags::COLOR_ATTACHMENT,
        format: raw_format.as_raw() as _,
        sample_count: 1,
        width,
        height,
        face_count: 1,
        array_size: 2,
        mip_count: 1,
    })?;
    let desc = wgpu::TextureDescriptor {
        label: Some("OpenXR runtime owned color"),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 2,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    };
    let textures: Vec<wgpu::Texture> = swapchain
        .enumerate_images()?
        .into_iter()
        .map(|image| unsafe {
            let hal = device.as_hal::<wgpu::hal::api::Vulkan>().unwrap();
            let texture = hal.texture_from_raw(
                vk::Image::from_raw(image),
                &wgpu::hal::TextureDescriptor {
                    label: desc.label,
                    size: desc.size,
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: desc.dimension,
                    format,
                    usage: wgpu::TextureUses::COLOR_TARGET,
                    memory_flags: wgpu::hal::MemoryFlags::empty(),
                    view_formats: vec![],
                },
                Some(Box::new(|| {})),
                wgpu::hal::vulkan::TextureMemory::External,
            );
            device.create_texture_from_hal::<wgpu::hal::api::Vulkan>(
                texture,
                &desc,
                wgpu::TextureUses::UNINITIALIZED,
            )
        })
        .collect();
    let eye_views: Vec<_> = textures
        .iter()
        .map(|t| {
            [0, 1].map(|eye| {
                t.create_view(&wgpu::TextureViewDescriptor {
                    dimension: Some(wgpu::TextureViewDimension::D2),
                    base_array_layer: eye,
                    array_layer_count: Some(1),
                    ..Default::default()
                })
            })
        })
        .collect();
    let (_depth, depth) = webgpu_wasm::render::depth::create(
        &device,
        width,
        height,
        wgpu::TextureFormat::Depth32Float,
    );
    let mut app = create(device.clone(), queue.clone(), format, read)?;
    let enable_grapples = app.uses_grapple_controls();
    let controls = Controls::new(
        &instance,
        &session,
        app.uses_calibration_controls(),
        enable_grapples,
    )?;
    #[cfg(feature = "hand-tracking")]
    let trackers = if app.wants_fingers()
        && extensions.ext_hand_tracking
        && instance.supports_hand_tracking(system).unwrap_or(false)
    {
        match (
            session.create_hand_tracker(xr::Hand::LEFT),
            session.create_hand_tracker(xr::Hand::RIGHT),
        ) {
            (Ok(l), Ok(r)) => {
                log::info!("OpenXR optical hand trackers ready");
                Some([l, r])
            }
            (l, r) => {
                log::warn!(
                    "Hand trackers unavailable: {:?} {:?}; keeping controller input",
                    l.err(),
                    r.err()
                );
                None
            }
        }
    } else {
        None
    };
    let room_view_supported = if extensions.fb_passthrough && app.uses_calibration_controls() {
        let max_layers = instance
            .system_properties(system)?
            .graphics_properties
            .max_layer_count;
        if max_layers < 2 {
            log::warn!("Calibration needs two OpenXR layers; runtime supports {max_layers}");
        }
        max_layers >= 2
    } else {
        false
    };
    let mut recorder = app
        .measurement_setup()
        .and_then(|setup| match Recorder::new(setup) {
            Ok(recorder) => Some(recorder),
            Err(error) => {
                log::warn!("Native measurement disabled: {error}");
                None
            }
        });
    let measurement_origin = std::time::Instant::now();
    let mut measurement_last = None;
    let mut measurement_frame_id = 0u64;
    let mut active_refresh = None;
    let world_type = floor_reference(
        &session.enumerate_reference_spaces()?,
        extensions.ext_local_floor && app.recenterable_floor(),
    )
    .ok_or("Runtime offers no supported floor reference space")?;
    let world = session.create_reference_space(world_type, xr::Posef::IDENTITY)?;
    log::info!(
        "OpenXR world reference: {world_type:?}; local_floor_extension={}",
        extensions.ext_local_floor
    );
    if app.recenterable_floor() && world_type == xr::ReferenceSpaceType::STAGE {
        log::warn!("LOCAL_FLOOR unavailable; STAGE fallback follows room origin, not necessarily system recenter");
    }
    app.set_xr(true);
    let _drain = DrainGpu(device.clone());
    let target_refresh = if extensions.fb_display_refresh_rate {
        let rates = session.enumerate_display_refresh_rates()?;
        let target = preferred_refresh_rate(&rates);
        log::info!("Supported OpenXR display refresh rates: {rates:?}; target={target:?} Hz");
        active_refresh = session.get_display_refresh_rate().ok();
        app.set_refresh_hz(active_refresh);
        if target.is_none() {
            log::warn!("Neither 120 nor 90 Hz listed by runtime; keeping active rate");
        }
        target
    } else {
        log::warn!("XR_FB_display_refresh_rate unavailable; keeping runtime default");
        None
    };
    if let Some(recorder) = &mut recorder {
        recorder.profile(0, serde_json::json!({"kind":"setup","eye_width":width,"eye_height":height,
            "format":format!("{format:?}"),"msaa":1,"display_hz":active_refresh,
            "frame_profiling":cfg!(feature="frame-profiling"),"reference_space":format!("{world_type:?}")}));
    }
    // Same sampled, nonblocking profiler as the browser renderer; opt-in build.
    use webgpu_wasm::render::profiler;
    struct ProfileReset;
    impl Drop for ProfileReset {
        fn drop(&mut self) {
            profiler::reset();
        }
    }
    let _profile_reset = if cfg!(feature = "frame-profiling") {
        profiler::initialize(&device);
        Some(ProfileReset)
    } else {
        None
    };
    let mut profile_log = std::time::Instant::now();
    let mut events = xr::EventDataBuffer::new();
    let mut running = false;
    let mut focused = false;
    #[cfg(all(target_os = "android", feature = "thalassa-belfry"))]
    let warden_audio = warden_audio::WardenAudio::new();
    let mut last = None;
    // Tuple fields drop in declaration order: release the layer before its owner.
    let mut room_view: Option<(xr::PassthroughLayer, xr::Passthrough)> = None;
    let mut room_markers = None;
    #[cfg(feature = "thalassa-belfry")]
    let mut hp_trail = 0.0_f32;
    let mut room_view_failed = false;
    if app.uses_calibration_controls() {
        log::info!(
            "Calibration room view: XR_FB_passthrough={}",
            extensions.fb_passthrough
        );
    }
    let mut reference_changes = ReferenceChanges::default();
    loop {
        if !alive() {
            break;
        }
        while let Some(event) = instance.poll_event(&mut events)? {
            match event {
                xr::Event::SessionStateChanged(e) => match e.state() {
                    xr::SessionState::READY => {
                        session.begin(STEREO)?;
                        running = true;
                        last = None;
                        app.reset_frame_clock();
                        if let Some(target) = target_refresh {
                            match session.request_display_refresh_rate(target) {
                                Ok(()) => log::info!("Requested OpenXR {target} Hz"),
                                Err(error) => {
                                    log::warn!("{target} Hz request failed: {error}");
                                    if target > 90.
                                        && preferred_refresh_rate(
                                            &session
                                                .enumerate_display_refresh_rates()?
                                                .into_iter()
                                                .filter(|hz| *hz < 100.)
                                                .collect::<Vec<_>>(),
                                        ) == Some(90.)
                                    {
                                        match session.request_display_refresh_rate(90.) {
                                            Ok(()) => log::info!("Requested fallback OpenXR 90 Hz"),
                                            Err(error) => {
                                                log::warn!("90 Hz fallback failed: {error}")
                                            }
                                        }
                                    }
                                }
                            }
                        }
                        if extensions.fb_display_refresh_rate {
                            active_refresh = session.get_display_refresh_rate().ok();
                            app.set_refresh_hz(active_refresh);
                        }
                    }
                    xr::SessionState::STOPPING => {
                        #[cfg(all(target_os = "android", feature = "thalassa-belfry"))]
                        warden_audio.pause();
                        room_view = None;
                        session.end()?;
                        running = false;
                        focused = false;
                        last = None;
                        app.reset_frame_clock();
                        app.reset_tracking();
                    }
                    xr::SessionState::EXITING | xr::SessionState::LOSS_PENDING => return Ok(()),
                    state => {
                        focused = state == xr::SessionState::FOCUSED;
                        if !focused {
                            #[cfg(all(target_os = "android", feature = "thalassa-belfry"))]
                            warden_audio.pause();
                            app.reset_tracking();
                        }
                    }
                },
                xr::Event::ReferenceSpaceChangePending(event) => {
                    if (app.recenterable_floor()
                        || controls.calibration_button.is_some()
                        || enable_grapples)
                        && event.session() == session.as_raw()
                        && event.reference_space_type() == world_type
                    {
                        reference_changes
                            .schedule(event.change_time().as_nanos(), reference_change_pose(event));
                        log::info!(
                            "OpenXR recenter pending: {:?} at {}",
                            world_type,
                            event.change_time().as_nanos()
                        );
                    }
                }
                xr::Event::DisplayRefreshRateChangedFB(event) => {
                    active_refresh = Some(event.to_display_refresh_rate());
                    app.set_refresh_hz(active_refresh);
                    log::info!(
                        "OpenXR display refresh changed to {} Hz",
                        event.to_display_refresh_rate()
                    );
                }
                xr::Event::InstanceLossPending(_) => return Ok(()),
                _ => {}
            }
        }
        if !running {
            std::thread::sleep(std::time::Duration::from_millis(10));
            continue;
        }
        let measurement_start = recorder.as_ref().map(|_| std::time::Instant::now());
        profiler::begin_frame();
        let wait_scope = profiler::cpu_scope("xr.waitFrame");
        let frame = waiter.wait()?;
        drop(wait_scope);
        measurement_frame_id += 1;
        let mut measured = measurement_start.map(|start| {
            let now = std::time::Instant::now();
            let mut stages_ns = [0; 10];
            stages_ns[0] = now.duration_since(start).as_nanos() as u64;
            MeasurementFrame {
                record: FrameRecord {
                    frame_id: measurement_frame_id,
                    monotonic_ns: 0,
                    predicted_ns: frame.predicted_display_time.as_nanos(),
                    period_ns: frame.predicted_display_period.as_nanos(),
                    display_hz: active_refresh,
                    should_render: frame.should_render,
                    focused,
                    tracking_valid: false,
                    stages_ns,
                    app_interval_ns: None,
                    app: AppMetrics::default(),
                },
                stage_started: now,
            }
        });
        if let Some(previous_from_current) =
            reference_changes.take_due(frame.predicted_display_time.as_nanos())
        {
            // Runtime applies the new origin at changeTime; do not bridge a blade
            // sweep across coordinate systems on either the XR or worker owner.
            app.reference_space_changed(previous_from_current);
            app.reset_frame_clock();
            last = None;
            log::info!(
                "OpenXR recenter applied; pose_valid={}",
                previous_from_current.is_some()
            );
        }
        let work_started = std::time::Instant::now();
        stream.begin()?;
        let dt = last
            .map(|t: i64| ((frame.predicted_display_time.as_nanos() - t) as f64 * 1e-9) as f32)
            .unwrap_or(1. / 72.)
            .max(0.);
        last = Some(frame.predicted_display_time.as_nanos());
        let (flags, views) = session.locate_views(STEREO, frame.predicted_display_time, &world)?;
        let valid = flags
            .contains(xr::ViewStateFlags::POSITION_VALID | xr::ViewStateFlags::ORIENTATION_VALID)
            && views.len() == 2;
        if let Some(m) = &mut measured {
            m.record.tracking_valid = valid;
        }
        if !frame.should_render || !valid {
            #[cfg(all(target_os = "android", feature = "thalassa-belfry"))]
            warden_audio.pause();
            app.input_frame_skipped();
            if let Some(m) = &mut measured {
                m.mark(1);
            }
            if let Some((layer, _)) = room_view
                .as_ref()
                .filter(|_| frame.should_render && focused && app.wants_room_view())
            {
                if let Err(error) =
                    submit_room(&mut stream, frame.predicted_display_time, layer, None)
                {
                    log::warn!("Calibration room view submission failed: {error}");
                    room_view = None;
                    room_view_failed = true;
                    if app.controller_guide().is_none() {
                        app.room_view_failed();
                    }
                }
            } else {
                stream.end(
                    frame.predicted_display_time,
                    xr::EnvironmentBlendMode::OPAQUE,
                    &[],
                )?;
            }
            if let Some(mut m) = measured {
                m.mark(8);
                m.finish(
                    recorder.as_mut().unwrap(),
                    measurement_origin,
                    &mut measurement_last,
                    app.as_ref(),
                    false,
                );
            }
            continue;
        }
        let time = frame.predicted_display_time;
        let (h, head_flags) = Controls::locate_with_flags(&head, &world, time)?;
        let mut hands = [None; 2];
        let mut axes = [0.; 3];
        let mut rays = [None; 2];
        let mut aim = false;
        let mut left_trigger = false;
        let mut dash = false;
        #[cfg(feature = "thalassa-belfry")]
        let mut ability_pulse = 0.0_f32;
        let mut calibration = CalibrationInput::default();
        let mut grapples = [XrGrappleInput::default(); 2];
        #[cfg(feature = "hand-tracking")]
        let mut squeeze_values = [0.; 2];
        let room_input = focused && app.wants_room_view();
        let tracked_flags =
            xr::SpaceLocationFlags::POSITION_TRACKED | xr::SpaceLocationFlags::ORIENTATION_TRACKED;
        let mut tracked_right_aim = None;
        #[cfg(feature = "hand-tracking")]
        let mut grip_tracked = [false; 2];
        if focused {
            session.sync_actions(&[(&controls.set).into()])?;
            #[cfg(feature = "thalassa")]
            {
                let route = controls.route.state(&session, xr::Path::NULL)?;
                app.route_input(
                    route.is_active.then_some(route.current_state),
                    h.filter(|_| head_flags.contains(tracked_flags)),
                    dt,
                )?;
            }
            let toggle = controls.info_toggle.state(&session, xr::Path::NULL)?;
            if toggle.is_active && toggle.changed_since_last_sync && toggle.current_state {
                app.toggle_info()?;
            }

            if let Some(button) = &controls.calibration_button {
                let state = button.state(&session, xr::Path::NULL)?;
                calibration.button_down = state.is_active && state.current_state;
            }
            for (i, hand) in hands.iter_mut().enumerate() {
                if controls.grip.is_active(&session, controls.paths[i])? {
                    let (matrix, flags) =
                        Controls::locate_with_flags(&controls.grips[i], &world, time)?;
                    #[cfg(feature = "hand-tracking")]
                    {
                        grip_tracked[i] = flags.contains(tracked_flags);
                    }
                    *hand = matrix.filter(|_| {
                        !cfg!(feature = "thalassa-belfry") || flags.contains(tracked_flags)
                    });
                    if flags.contains(tracked_flags) {
                        grapples[i].grip = matrix;
                        if i == 1 && room_input {
                            calibration.tracked_right_grip = matrix;
                        }
                    }
                }
            }
            for (i, ray) in rays.iter_mut().enumerate() {
                if controls.aim.is_active(&session, controls.paths[i])? {
                    let (matrix, flags) =
                        Controls::locate_with_flags(&controls.rays[i], &world, time)?;
                    *ray = matrix;
                    if flags.contains(tracked_flags) {
                        grapples[i].ray = matrix;
                        if i == 1 && room_input {
                            tracked_right_aim = matrix;
                            calibration.floor_target = matrix.and_then(room_markers::floor_target);
                        }
                    }
                }
            }
            let left = controls.stick.state(&session, controls.paths[0])?;
            let right = controls.stick.state(&session, controls.paths[1])?;
            if left.is_active {
                axes[0] = left.current_state.x;
                axes[1] = -left.current_state.y;
            }
            if right.is_active {
                axes[2] = right.current_state.x;
            }
            let r = controls.trigger.state(&session, controls.paths[1])?;
            calibration.right_trigger_active = r.is_active;
            let l = controls.trigger.state(&session, controls.paths[0])?;
            left_trigger = l.is_active && l.current_state > 0.5;
            let burst = controls.dash.state(&session, xr::Path::NULL)?;
            dash = burst.is_active && burst.current_state;
            #[cfg(feature = "thalassa-belfry")]
            {
                let a = controls.charge.state(&session, xr::Path::NULL)?;
                let b = controls.empower.state(&session, xr::Path::NULL)?;
                let tracked = h.filter(|_| head_flags.contains(tracked_flags));
                if app.primary_input(a.is_active.then_some(a.current_state), tracked, dt)? {
                    ability_pulse = 0.34;
                    log::info!("Belfry A skill activated");
                }
                if app.power_input(tracked.and(b.is_active.then_some(b.current_state))) {
                    ability_pulse = 0.55;
                    log::info!("Belfry B skill activated");
                }
            }
            aim = r.is_active && r.current_state > 0.5;
            #[cfg(feature = "thalassa-belfry")]
            {
                rays[1] = grapples[1]
                    .ray
                    .filter(|_| r.is_active && head_flags.contains(tracked_flags));
            }
            if let Some(squeeze) = &controls.squeeze {
                for (i, grapple) in grapples.iter_mut().enumerate() {
                    let state = squeeze.state(&session, controls.paths[i])?;
                    if state.is_active {
                        if enable_grapples && head_flags.contains(tracked_flags) {
                            grapple.squeeze = Some(state.current_state);
                        }
                        #[cfg(feature = "hand-tracking")]
                        {
                            squeeze_values[i] = state.current_state;
                        }
                    }
                }
            }
        }
        if let Some(m) = &mut measured {
            m.mark(1);
        }
        #[cfg(feature = "hand-tracking")]
        if let Some(trackers) = &trackers {
            let joints = if focused {
                std::array::from_fn(|i| optical_joints(&world, &trackers[i], time))
            } else {
                [None; 2]
            };
            // Some runtimes keep a stale valid (but untracked) Touch grip
            // after setting the controllers down. Never mix that with fingers.
            if joints.iter().any(Option::is_some) && !grip_tracked[1] {
                hands = [None; 2];
                rays = [None; 2];
            }
            app.set_fingers(joints);
        }
        #[cfg(feature = "hand-tracking")]
        {
            for (i, value) in squeeze_values.iter().enumerate() {
                if *value > 0.3 && !grip_tracked[i] {
                    hands[i] = None;
                }
            }
            app.set_squeeze(squeeze_values);
        }
        let update_scope = profiler::cpu_scope("xr.update");
        app.tick_grapple_input(
            FrameInput {
                dt: if focused { dt } else { 0. },
                // Victory and manual restart must use the same tracked anchor.
                head: h.filter(|_| {
                    !cfg!(feature = "thalassa-belfry") || head_flags.contains(tracked_flags)
                }),
                hands,
                rays,
                axes,
                triggers: [left_trigger, aim],
                primary: dash,
            },
            calibration,
            grapples,
        )?;
        drop(update_scope);
        #[cfg(all(target_os = "android", feature = "thalassa-belfry"))]
        {
            let tracked_head = h.filter(|_| focused && head_flags.contains(tracked_flags));
            if let Some((head, boss)) = tracked_head.zip(app.warden_audio()) {
                warden_audio.update(app.reference() * head, boss);
            } else {
                warden_audio.pause();
            }
        }
        if let Some(m) = &mut measured {
            m.mark(2);
        }
        let feedback = app.take_haptics();
        #[cfg(feature = "thalassa-belfry")]
        let feedback = [feedback[0], feedback[1].max(ability_pulse)];
        for (i, amplitude) in feedback.into_iter().enumerate() {
            if focused && amplitude.is_finite() && amplitude > 0. {
                let vibration = xr::HapticVibration::new()
                    .amplitude(amplitude.clamp(0., 1.))
                    .duration(xr::Duration::from_nanos(20_000_000))
                    .frequency(xr::FREQUENCY_UNSPECIFIED);
                if let Err(error) =
                    controls
                        .haptic
                        .apply_feedback(&session, controls.paths[i], &vibration)
                {
                    log::warn!("Controller haptic: {error}");
                }
            }
        }
        if let Some(m) = &mut measured {
            m.mark(3);
        }
        let guide = if focused {
            app.controller_guide()
        } else {
            None
        };
        let floor_guide = if focused { app.floor_guide() } else { None };
        if focused && app.wants_room_view() {
            if room_view.is_none() && room_view_supported && !room_view_failed {
                let running = xr::PassthroughFlagsFB::IS_RUNNING_AT_CREATION;
                match session.create_passthrough(running).and_then(|owner| {
                    let layer = session.create_passthrough_layer(
                        &owner,
                        running,
                        xr::PassthroughLayerPurposeFB::RECONSTRUCTION,
                    )?;
                    Ok((layer, owner))
                }) {
                    Ok(pair) => {
                        room_view = Some(pair);
                        log::info!("Calibration room view started");
                    }
                    Err(error) => log::warn!("Calibration room view unavailable: {error}"),
                }
            }
            if room_view.is_none() {
                room_view_failed = true;
                if guide.is_none() {
                    app.room_view_failed();
                }
            }
        } else {
            room_view = None;
            room_view_failed = false;
        }
        let notice = if focused {
            app.calibration_notice()
        } else {
            None
        };
        let acquire_scope = profiler::cpu_scope("xr.acquireWait");
        let index = swapchain.acquire_image()? as usize;
        swapchain.wait_image(xr::Duration::INFINITE)?;
        drop(acquire_scope);
        if let Some(m) = &mut measured {
            m.mark(4);
        }
        let mut encoder = device.create_command_encoder(&Default::default());
        if room_view.is_some() {
            let markers =
                room_markers.get_or_insert_with(|| room_markers::RoomMarkers::new(&device, format));
            let check = app.room_check_mode();
            let head = h.unwrap_or_else(|| pose(views[0].pose));
            if let Some(guide) = guide {
                markers.prepare_controller(guide, head);
            } else {
                markers.prepare(
                    app.room_points(),
                    head.w_axis.truncate(),
                    tracked_right_aim.filter(|_| !check),
                    calibration.floor_target.filter(|_| !check),
                    calibration.tracked_tip().filter(|_| check),
                );
                if let Some(floor) = floor_guide {
                    markers.prepare_floor_panel(
                        floor,
                        head,
                        tracked_right_aim.is_some(),
                        calibration.floor_target.is_some(),
                    );
                } else if let Some(notice) = notice {
                    markers.prepare_notice(notice, head);
                }
            }
            for (eye, view) in views.iter().enumerate() {
                markers.encode(
                    &queue,
                    &mut encoder,
                    eye,
                    &eye_views[index][eye],
                    projection(view.fov, 0.03, 30.) * pose(view.pose).inverse(),
                    true,
                );
                if let Some(m) = &mut measured {
                    m.mark(5 + eye);
                }
            }
        } else {
            for (eye, v) in views.iter().enumerate() {
                let world_pose = app.reference() * pose(v.pose);
                let view = RenderView {
                    view_projection: projection(
                        v.fov,
                        0.08,
                        if cfg!(feature = "thalassa-belfry") {
                            2520.
                        } else {
                            350.
                        },
                    ) * world_pose.inverse(),
                    camera_position: world_pose.w_axis.truncate(),
                };
                let _eye_scope = profiler::cpu_scope(if eye == 0 {
                    "xr.leftEncodeSubmit"
                } else {
                    "xr.rightEncodeSubmit"
                });
                app.render(
                    view,
                    &RenderTarget {
                        color: &eye_views[index][eye],
                        material_mask: false,
                        auxiliary: None,
                        depth: &depth,
                        color_format: format,
                        depth_format: wgpu::TextureFormat::Depth32Float,
                        width,
                        height,
                        viewport: Viewport::full(width, height),
                        color_load: wgpu::LoadOp::Load,
                        depth_load: wgpu::LoadOp::Clear(1.),
                        // This host submits color only. The next eye/frame clears
                        // this depth attachment; no compositor depth layer uses it.
                        depth_store: wgpu::StoreOp::Discard,
                    },
                    eye as u32 + 1,
                )?;
                if let Some(m) = &mut measured {
                    m.mark(5 + eye);
                }
            }
        }
        let hp = if focused && h.is_some() && head_flags.contains(tracked_flags) {
            app.boss_health()
        } else {
            None
        };
        if room_view.is_none() && (guide.is_some() || notice.is_some() || hp.is_some()) {
            let markers =
                room_markers.get_or_insert_with(|| room_markers::RoomMarkers::new(&device, format));
            let head = h.unwrap_or_else(|| pose(views[0].pose));
            markers.clear();
            if let Some(guide) = guide {
                markers.prepare_controller(guide, head);
            } else if let Some(notice) = notice {
                markers.prepare_notice(notice, head);
            }
            #[cfg(feature = "thalassa-belfry")]
            if let Some((hp, max_hp)) = hp {
                let fraction = hp as f32 / max_hp as f32;
                hp_trail = (hp_trail - dt.min(0.05) * 0.32).max(fraction);
                markers.prepare_boss_hp(head, (hp, max_hp), hp_trail, app.blade_skills());
                if let Some((boss, _, _)) = app.warden_audio() {
                    markers.prepare_boss_bearing(head, app.reference() * head, boss);
                }
            }
            for (eye, view) in views.iter().enumerate() {
                markers.encode(
                    &queue,
                    &mut encoder,
                    eye,
                    &eye_views[index][eye],
                    projection(view.fov, 0.03, 30.) * pose(view.pose).inverse(),
                    false,
                );
            }
        }
        // Submit both layers in COLOR_ATTACHMENT_OPTIMAL on the session's queue.
        // OpenXR synchronizes the submitted work; CPU completion is not required
        // before release/end_frame. Queue and XR calls remain on this one thread.
        // DrainGpu still waits before any imported image/session teardown.
        encoder.transition_resources(
            std::iter::empty(),
            std::iter::once(wgpu::TextureTransition {
                texture: &textures[index],
                selector: None,
                state: wgpu::TextureUses::COLOR_TARGET,
            }),
        );
        queue.submit([encoder.finish()]);
        profiler::end_frame(&device, &queue);
        device.poll(wgpu::PollType::Poll)?;
        swapchain.release_image()?;
        let projection_views: Vec<_> = views
            .iter()
            .enumerate()
            .map(|(eye, v)| {
                xr::CompositionLayerProjectionView::new()
                    .pose(v.pose)
                    .fov(v.fov)
                    .sub_image(
                        xr::SwapchainSubImage::new()
                            .swapchain(&swapchain)
                            .image_array_index(eye as u32)
                            .image_rect(xr::Rect2Di {
                                offset: xr::Offset2Di { x: 0, y: 0 },
                                extent: xr::Extent2Di {
                                    width: width as i32,
                                    height: height as i32,
                                },
                            }),
                    )
            })
            .collect();
        if let Some(m) = &mut measured {
            m.mark(7);
        }
        let end_started = cfg!(feature = "frame-profiling").then(std::time::Instant::now);
        let projection = xr::CompositionLayerProjection::new()
            .space(&world)
            .views(&projection_views);
        if let Some((layer, _)) = &room_view {
            let overlay =
                projection.layer_flags(xr::CompositionLayerFlags::BLEND_TEXTURE_SOURCE_ALPHA);
            if let Err(error) = submit_room(&mut stream, time, layer, Some(&overlay)) {
                log::warn!("Calibration room view submission failed: {error}");
                room_view = None;
                room_view_failed = true;
                if guide.is_none() {
                    app.room_view_failed();
                }
            }
        } else {
            stream.end(time, xr::EnvironmentBlendMode::OPAQUE, &[&projection])?;
        }
        let end_frame_ms = end_started.map_or(0., |t| t.elapsed().as_secs_f64() * 1000.);
        if let Some(m) = &mut measured {
            m.mark(8);
        }
        app.frame_submitted(work_started.elapsed());
        if cfg!(feature = "frame-profiling") && profile_log.elapsed().as_secs_f32() >= 1. {
            let data = profiler::stats();
            log::info!(
                "Native profile: frame={} eye={}x{} end_frame_ms={:.3} data={}",
                measurement_frame_id,
                width,
                height,
                end_frame_ms,
                data
            );
            if let Some(recorder) = &mut recorder {
                recorder.profile(measurement_frame_id, data);
            }
            profile_log = std::time::Instant::now();
        }
        if let Some(mut m) = measured {
            m.mark(9);
            m.finish(
                recorder.as_mut().unwrap(),
                measurement_origin,
                &mut measurement_last,
                app.as_ref(),
                true,
            );
        }
    }
    device.poll(wgpu::PollType::wait_indefinitely())?;
    Ok(())
}
