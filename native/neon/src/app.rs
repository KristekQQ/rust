//! XR owns rendering and late hand/head poses; gameplay is simulation-thread owned.
pub const PERFORMANCE_PANEL_OFFSET: Vec3 = Vec3::new(-0.82, 1.66, -1.65);
pub const NEON_GLOW_STRENGTH: f32 = 0.4;
pub const NEON_GLOW_RADIUS: f32 = 0.045;
pub const NEON_SSR_STRENGTH: f32 = 0.92;
pub const NEON_SSR_SCALE: f32 = 0.5;
use crate::{
    benchmark_replay::Replay,
    calibration::{
        sampled_at_ms, Calibration, ControllerCapture, FloorCapture, Input as CalibrationFrame,
        State as CaptureState, CONTROLLER_TARGET_COUNT, CONTROLLER_TARGET_RADIUS,
    },
    content::Content,
    game::Game,
    observer::Observer,
    settings::ReferenceMode,
    simulation::{Simulation, Snapshot, WorkerMetrics},
};
use glam::{Mat4, Vec2, Vec3};
use kristek_rim_native::{
    info::Info,
    measurement::{AppMetrics, Config, ReplayMetrics, Setup},
    presentation::render_scene,
    xr::{CalibrationInput, CalibrationNotice, ControllerGuide, FloorGuide, FrameInput, HostApp},
};
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};
use webgpu_wasm::{
    render::{
        postprocess::PostProcessor,
        renderer::SceneRenderer,
        target::{RenderTarget, RenderView},
    },
    scene::SceneManager,
    xr_player::XrPlayer,
};
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct ReplayConfig {
    cutting: bool,
    duration_s: f32,
    #[serde(default)]
    irregular_hands: bool,
    #[serde(default)]
    cut_buffer_pool: bool,
}
struct PlayerReplay {
    config: ReplayConfig,
    driver: Replay,
    settle_s: f32,
    last_tick: Option<Instant>,
    started: Option<Instant>,
    finished: bool,
}
impl PlayerReplay {
    fn load(score_path: Option<&std::path::Path>) -> Result<Option<Self>, String> {
        let Some(dir) = score_path.and_then(|p| p.parent()) else {
            return Ok(None);
        };
        let bytes = match std::fs::read(dir.join("neon-replay.json")) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(format!("Replay config: {error}")),
        };
        let config: ReplayConfig = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
        if !config.duration_s.is_finite() || !(10.0..=120.0).contains(&config.duration_s) {
            return Err("Replay duration must be10..120 seconds".into());
        }
        log::info!("Diagnostic player replay: cutting={} duration={}s; ordinary game/worker; temporary score store",config.cutting,config.duration_s);
        let mut driver = Replay::new(config.cutting);
        driver.set_irregular_hands(config.irregular_hands);
        Ok(Some(Self {
            driver,
            config,
            settle_s: 0.,
            last_tick: None,
            started: None,
            finished: false,
        }))
    }
    fn metrics(&self) -> ReplayMetrics {
        ReplayMetrics {
            active: self.started.is_some() && !self.finished,
            phase: if self.finished {
                "finished"
            } else if self.started.is_some() {
                "playing"
            } else {
                "settling"
            },
            cutting: self.config.cutting,
            elapsed_s: self.driver.elapsed(),
            head_world: self.driver.head().to_cols_array_2d(),
        }
    }
    fn input(&mut self, actual: FrameInput, targets: &[(u32, Vec3)]) -> (FrameInput, Mat4, bool) {
        if self.finished {
            return (actual, Mat4::IDENTITY, false);
        }
        let now = Instant::now();
        if self
            .started
            .is_some_and(|t| t.elapsed().as_secs_f32() > self.config.duration_s + 30.)
            || self.driver.elapsed() >= self.config.duration_s
        {
            self.finished = true;
            log::info!("Diagnostic player replay finished; physical head/hands restored");
            return (actual, Mat4::IDENTITY, true);
        }
        let valid = actual.head.is_some() && actual.dt.is_finite() && actual.dt > 0.;
        let uninterrupted = self
            .last_tick
            .is_none_or(|t| now.duration_since(t).as_secs_f32() < 0.25);
        self.last_tick = Some(now);
        let stable = valid && uninterrupted && actual.dt <= 0.1;
        if !stable {
            self.settle_s = 0.;
        }
        if stable && self.started.is_none() {
            self.settle_s += actual.dt;
        }
        let just_started = self.started.is_none() && self.settle_s >= 8.;
        if just_started {
            self.started = Some(now);
            log::info!(
                "Diagnostic player replay START after8s stable frames; starting ordinary minute"
            );
        }
        let mut scripted = if self.started.is_some() && valid {
            self.driver.frame(actual.dt, targets)
        } else {
            FrameInput {
                // Pre-measurement settling must not consume cues/variant cursors.
                dt: 0.,
                head: actual.head.map(|_| self.driver.head()),
                ..Default::default()
            }
        };
        // Game's ordinary first valid tick starts its authored minute.
        scripted.primary = false;
        let reference = match (actual.head, scripted.head) {
            (Some(physical), Some(virtual_head)) => virtual_head * physical.inverse(),
            _ => Mat4::IDENTITY,
        };
        (scripted, reference, false)
    }
}
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SwordGlowProxy {
    pub left: Vec<[[f32; 3]; 3]>,
    pub right: Vec<[[f32; 3]; 3]>,
}

pub struct App {
    pub renderer: SceneRenderer,
    pub player: XrPlayer,
    pub simulation: Simulation,
    pub simulation_state: serde_json::Value,
    pub info: Info,
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    pub applied_sequence: u64,
    local_ids: Vec<u32>,
    post: PostProcessor,
    visor_splat: webgpu_wasm::render::visor_splat::VisorSplat,
    last_frame: Option<Instant>,
    published: Option<Instant>,
    simulation_ms: f64,
    log_elapsed: f32,
    reference_mode: ReferenceMode,
    measurement_setup: Option<Setup>,
    worker_measurement: WorkerMetrics,
    snapshot_published: Option<Instant>,
    observer: Option<Observer>,
    replay: Option<PlayerReplay>,
    replay_targets: Vec<(u32, Vec3)>,
    view_reference: Mat4,
    glow_logged_views: u8,
    calibration: Calibration,
    controller_capture: Option<ControllerCapture>,
    controller_grip: Option<Vec3>,
    controller_ready: bool,
    calibration_notice: Option<(CalibrationNotice, Instant)>,
    floor_storage: Option<PathBuf>,
    saved_floor: Option<FloorCapture>,
    floor_aligned: bool,
    show_realign_prompt: bool,
    calibration_haptic: f32,
    calibration_suppresses_gameplay: bool,
    audio: crate::audio::Audio,
}
impl App {
    pub fn new(
        device: wgpu::Device,
        queue: wgpu::Queue,
        format: wgpu::TextureFormat,
        read: &dyn Fn(&str) -> Result<Vec<u8>, String>,
        score_path: Option<PathBuf>,
    ) -> Result<Self, String> {
        let observer = Observer::load(score_path.as_deref());
        let scene_observer = crate::scene_observer::SceneObserver::load(score_path.as_deref());
        let replay = PlayerReplay::load(score_path.as_deref())?;
        // Preserve the user's TOP5 content, but write synthetic scores only to a
        // private diagnostic copy. Normal startup still uses the original path.
        let score_path = if replay.is_some() {
            match score_path {
                Some(original) => {
                    let temporary = original.with_file_name("neon-replay-top5.json");
                    match std::fs::copy(&original, &temporary) {
                        Ok(_) => {}
                        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                            if temporary.exists() {
                                std::fs::remove_file(&temporary).map_err(|e| e.to_string())?;
                            }
                        }
                        Err(e) => return Err(format!("Cannot isolate replay scores: {e}")),
                    }
                    Some(temporary)
                }
                None => None,
            }
        } else {
            score_path
        };
        let measurement_setup = score_path
            .as_ref()
            .and_then(|p| p.parent())
            .and_then(|dir| {
                let path = dir.join("neon-measure.json");
                match std::fs::read(&path) {
                    Ok(bytes) => match serde_json::from_slice::<Config>(&bytes) {
                        Ok(config) => match config.validate() {
                            Ok(()) => Some(Setup {
                                config,
                                output_dir: dir.join("measurements"),
                            }),
                            Err(error) => {
                                log::warn!("Measurement config rejected: {error}");
                                None
                            }
                        },
                        Err(error) => {
                            log::warn!("Measurement config invalid: {error}");
                            None
                        }
                    },
                    Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
                    Err(error) => {
                        log::warn!("Measurement config unreadable: {error}");
                        None
                    }
                }
            });
        let mut renderer = SceneRenderer::new(device.clone(), queue.clone());
        let content = Content::load(&mut renderer.scene, read)?;
        // Independent startup mirrors share stable authored IDs. Only the worker
        // owns physics/contact history, timers, scoring and CPU cut geometry.
        let mut scene = SceneManager::default();
        let simulation_content = Content::load(&mut scene, read)?;
        let game = Game::new(&mut scene, &simulation_content, score_path)?;
        let mut local_ids = vec![
            game.ref_id("infoPanel")?,
            game.ref_id("leftSword")?,
            game.ref_id("sword")?,
        ];
        if content.refs != simulation_content.refs {
            return Err("Simulation/render authored IDs differ".into());
        }
        for id in renderer.scene.models().keys().copied().collect::<Vec<_>>() {
            renderer.register_gltf_model(id)?;
        }
        renderer.set_grid_visible(false);
        renderer.set_light_helpers_visible(false);
        renderer.set_effects(false, false);
        renderer.configure_neon_glow(NEON_GLOW_STRENGTH, NEON_GLOW_RADIUS);
        // Soft ordinary halos use half-resolution rendering; sharp surfaces and
        // glyph atlases retain full resolution. Unsupported targets fall back.
        renderer.configure_neon_glow_resolution(0.5);
        renderer.configure_font_glow_atlas(true);
        renderer.prewarm_font_glow_atlas("0123456789+-");
        renderer.set_debug_diagnostics(true);
        let mut player = XrPlayer::default();
        player.bind_hand(&mut renderer.scene, 0, Some(local_ids[1]), false)?;
        player.bind_hand(&mut renderer.scene, 1, Some(local_ids[2]), false)?;
        for (hand, name) in ["leftPetHand", "rightPetHand"].into_iter().enumerate() {
            if let Ok(id) = game.ref_id(name) {
                player.bind_pet_hand(&mut renderer.scene, hand, Some(id))?;
                local_ids.push(id);
            }
        }
        player.set_petting_override([false; 2]);
        let info = Info::from_panel(
            &mut renderer.scene,
            &mut player,
            local_ids[0],
            PERFORMANCE_PANEL_OFFSET,
        )?;
        let simulation_state = game.state();
        let publisher = if replay.as_ref().is_some_and(|r| r.config.cut_buffer_pool) {
            webgpu_wasm::scene::publication::RenderPublisher::with_cut_pool(
                device.clone(),
                queue.clone(),
            )
        } else {
            webgpu_wasm::scene::publication::RenderPublisher::with_cut_device(device.clone())
        };
        let simulation = Simulation::new_with_observer(
            scene,
            game,
            measurement_setup.is_some(),
            scene_observer,
            publisher,
        )?;
        let mut post = PostProcessor::new(&device, format);
        post.set_effect("fxaa", false, 1.);
        // Match the original browser arena: half-resolution floor SSR at .92.
        // Shared authored pool: baked floor lighting plus the same world-space
        // reflection mask used by the observer. No light/shadow pass is added.
        let spot: serde_json::Value = serde_json::from_str(include_str!(
            "../../../examples/neon-arena/assets/neon-spotlight-profile.json"
        ))
        .map_err(|e| e.to_string())?;
        let vector = |value: &serde_json::Value| -> Result<Vec3, String> {
            let values = value.as_array().ok_or("Invalid spotlight vector")?;
            if values.len() != 3 {
                return Err("Invalid spotlight vector length".into());
            }
            Ok(Vec3::new(
                values[0].as_f64().ok_or("Invalid x")? as f32,
                values[1].as_f64().ok_or("Invalid y")? as f32,
                values[2].as_f64().ok_or("Invalid z")? as f32,
            ))
        };
        let ssr = &spot["ssr"];
        post.configure_ssr(ssr["resolutionScale"].as_f64().ok_or("Invalid SSR scale")? as f32);
        post.configure_ssr_region(
            vector(&ssr["receiverBounds"]["min"])?,
            vector(&ssr["receiverBounds"]["max"])?,
            true,
        );
        post.set_effect(
            "ssr",
            true,
            ssr["strength"].as_f64().ok_or("Invalid SSR strength")? as f32,
        );
        let mask = &spot["mask"];
        let pair = |v: &serde_json::Value| -> Result<Vec2, String> {
            Ok(Vec2::new(
                v[0].as_f64().ok_or("Invalid mask x")? as f32,
                v[1].as_f64().ok_or("Invalid mask y")? as f32,
            ))
        };
        if !post.set_reflection_mask(
            &device,
            &queue,
            mask["width"].as_u64().ok_or("Invalid mask width")? as u32,
            mask["height"].as_u64().ok_or("Invalid mask height")? as u32,
            include_bytes!("../../../examples/neon-arena/assets/neon-spotlight-mask.bin"),
            pair(&mask["center"])?,
            pair(&mask["size"])?,
        ) {
            return Err("Invalid spotlight reflection mask".into());
        }
        let visor_splat = webgpu_wasm::render::visor_splat::VisorSplat::new(&device, format);
        let mut app = Self {
            renderer,
            player,
            simulation,
            simulation_state,
            info,
            device,
            queue,
            local_ids,
            post,
            visor_splat,
            last_frame: None,
            applied_sequence: 0,
            published: None,
            simulation_ms: 0.,
            log_elapsed: 0.,
            reference_mode: ReferenceMode::Recenterable,
            measurement_setup,
            worker_measurement: WorkerMetrics::default(),
            snapshot_published: None,
            observer,
            replay,
            replay_targets: Vec::with_capacity(16),
            view_reference: Mat4::IDENTITY,
            glow_logged_views: 0,
            calibration: Calibration::default(),
            controller_capture: None,
            controller_grip: None,
            controller_ready: false,
            calibration_notice: None,
            floor_storage: None,
            saved_floor: None,
            floor_aligned: false,
            show_realign_prompt: false,
            calibration_haptic: 0.,
            calibration_suppresses_gameplay: false,
            audio: crate::audio::Audio::new(),
        };
        let initial = app.simulation.wait_initial()?;
        app.apply(initial);
        app.renderer.finish_scene_updates();
        // OpenXR's right-handed perspective has a negative determinant. Compile
        // the same mesh/alpha/glow variants before entering the XR frame loop.
        let preparation = Instant::now();
        app.renderer
            .prewarm_main_pipelines(format, wgpu::TextureFormat::Depth32Float, true);
        app.renderer
            .prewarm_masked_sprites(format, wgpu::TextureFormat::Depth32Float, true);
        log::info!(
            "Neon pipeline preparation: {:.2} ms",
            preparation.elapsed().as_secs_f64() * 1000.
        );
        Ok(app)
    }
    /// Startup-only choice: the host selects its reference space after construction.
    pub fn with_reference_mode(mut self, mode: ReferenceMode) -> Self {
        self.reference_mode = mode;
        log::info!("Neon reference mode: {mode:?}");
        self
    }
    fn apply(&mut self, snapshot: Snapshot) {
        self.applied_sequence = snapshot.sequence;
        self.simulation_ms = snapshot.simulation_ms;
        self.worker_measurement = snapshot.measurement;
        self.snapshot_published = Some(snapshot.published);
        self.published = Some(snapshot.sampled);
        self.audio
            .snapshot(snapshot.audio, snapshot.sampled.elapsed().as_secs_f64());
        self.player.set_petting_override([0, 1].map(|hand| {
            snapshot.state["pettingHands"][hand]
                .as_bool()
                .unwrap_or(false)
        }));
        for hand in 0..2 {
            self.player.set_hand_suppressed(
                hand,
                snapshot.state["drinkingHands"][hand]
                    .as_bool()
                    .unwrap_or(false),
            );
        }
        self.simulation_state = snapshot.state;
        let prior_splat = self.renderer.scene.visor_splat_remaining();
        let retired = self
            .renderer
            .scene
            .apply_render_publication(snapshot.publication, &self.local_ids);
        if prior_splat <= 0. && self.renderer.scene.visor_splat_remaining() > 0. {
            log::info!("Bird visor impact");
        }
        self.simulation.retire(retired);
    }
    /// Offscreen acceptance only, never called from the real OpenXR frame path.
    pub fn replay_ssr(&mut self, enabled: bool) {
        self.post.set_effect("ssr", enabled, NEON_SSR_STRENGTH);
    }
    /// Upload the authored halos once, after the immutable sword meshes are installed.
    pub fn set_sword_glow(&mut self, proxy: &SwordGlowProxy) -> Result<(), String> {
        self.renderer
            .set_mesh_glow_segments(self.local_ids[1], &proxy.left)?;
        self.renderer
            .set_mesh_glow_segments(self.local_ids[2], &proxy.right)
    }
    pub fn reflection_work(&self) -> [f64; 2] {
        self.post.ssr_work_stats()
    }
    pub fn with_floor_storage(mut self, path: PathBuf) -> Self {
        if self.uses_calibration_controls() {
            match FloorCapture::load(&path) {
                Ok(floor) => {
                    log::info!("Saved camera floor loaded");
                    self.saved_floor = Some(floor);
                    self.show_realign_prompt = true;
                }
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                Err(error) => log::error!("Cannot load saved camera floor: {error}"),
            }
            self.floor_storage = Some(path);
        }
        self
    }

    fn publish_calibration(&self) {
        // Keep the saved floor until all four replacement points have been accepted.
        let measuring_floor = self.calibration.is_active() && !self.calibration.is_realigning();
        if let Some(floor) = self.saved_floor.as_ref().filter(|_| !measuring_floor) {
            let mut wire = serde_json::json!(floor);
            wire["state"] = serde_json::json!("complete");
            wire["alignmentRequired"] = serde_json::json!(!self.floor_aligned);
            log::info!("NEON_CAL {wire}");
        } else if let Some(session) = self.calibration.session.as_ref() {
            let wire = serde_json::json!({
                "session": session.id,
                "revision": session.revision,
                "state": session.state.wire_name(),
                "points": session.points,
            });
            log::info!("NEON_CAL {wire}");
        }
    }

    fn save_floor(&self) {
        if let Some((floor, path)) = self.saved_floor.as_ref().zip(self.floor_storage.as_ref()) {
            match floor.save(path) {
                Ok(()) => log::info!("Camera floor saved; revision={}", floor.revision),
                Err(error) => log::error!("Cannot save camera floor: {error}"),
            }
        }
    }

    fn publish_alignment_change(&mut self) {
        if let Some(floor) = &mut self.saved_floor {
            floor.revision += 1;
            self.save_floor();
            self.publish_calibration();
        }
    }

    fn show_calibration_notice(&mut self, notice: CalibrationNotice) {
        self.calibration_notice = Some((notice, Instant::now() + Duration::from_secs(8)));
    }

    fn clear_controller_capture(&mut self) -> bool {
        self.controller_capture = None;
        self.controller_grip = None;
        self.controller_ready = false;
        self.saved_floor
            .as_mut()
            .is_some_and(FloorCapture::clear_controller)
    }

    fn clear_incomplete_controller_capture(&mut self) -> bool {
        if self
            .saved_floor
            .as_ref()
            .is_some_and(|floor| floor.controller_samples.len() == floor.run_target_count())
        {
            return false;
        }
        self.clear_controller_capture()
    }

    fn update_controller_capture(
        &mut self,
        input: &FrameInput,
        tracked_grip: Option<Mat4>,
        trigger: bool,
    ) {
        let Some((capture, floor)) = self
            .controller_capture
            .as_mut()
            .zip(self.saved_floor.as_mut())
        else {
            return;
        };
        let grip = tracked_grip
            .filter(|_| input.head.is_some() && input.dt > 0.)
            .map(|pose| self.view_reference.transform_point3(pose.w_axis.truncate()))
            .filter(|position| position.is_finite());
        self.controller_grip = grip;
        self.controller_ready =
            capture.update(floor.controller_samples.len(), grip, Instant::now());
        if !trigger {
            return;
        }
        let captured = self.controller_ready
            && grip
                .zip(sampled_at_ms())
                .is_some_and(|(point, time)| floor.append_controller_sample(point, time));
        if !captured {
            self.calibration_haptic = 0.2;
            return;
        }
        self.controller_ready = false;
        if floor.controller_samples.len() == CONTROLLER_TARGET_COUNT {
            self.controller_capture = None;
            self.show_calibration_notice(CalibrationNotice::HandReady);
            self.calibration_haptic = 1.;
        } else {
            self.calibration_haptic = 0.6;
        }
        self.publish_alignment_change();
    }

    fn store_completed_floor(&mut self) {
        let Some(session) = self
            .calibration
            .session
            .as_ref()
            .filter(|s| s.state == CaptureState::Complete)
        else {
            return;
        };
        let Ok(raw_points) = <[[f32; 3]; 4]>::try_from(session.points.as_slice()) else {
            return;
        };
        let arena_point = |point| {
            self.view_reference
                .transform_point3(Vec3::from_array(point))
                .to_array()
        };
        let same_capture = self
            .saved_floor
            .as_ref()
            .filter(|floor| floor.id == session.id);
        let points = same_capture.map_or_else(|| raw_points.map(arena_point), |floor| floor.points);
        if self.floor_aligned && same_capture.is_none() {
            self.simulation.set_floor_footprint(Some(points));
        }
        self.saved_floor = Some(FloorCapture {
            id: session.id.clone(),
            revision: same_capture.map_or(session.revision, |floor| floor.revision + 1),
            points,
            check_point: session.check_point.map(arena_point),
            controller_run: None,
            controller_target_count: None,
            controller_samples: Vec::new(),
        });
        self.save_floor();
    }

    pub fn tick_replay(&mut self, input: FrameInput) -> Result<(), String> {
        self.tick_input(input)?;
        // tick_input may already consume the completed publication. Waiting
        // again would time out: the worker publishes each sequence only once.
        if self.applied_sequence < self.simulation.sequence {
            let snapshot = self.simulation.wait_replay()?;
            self.apply(snapshot);
        }
        self.renderer.finish_scene_updates();
        Ok(())
    }
}
impl HostApp for App {
    fn measurement_setup(&self) -> Option<Setup> {
        self.measurement_setup.clone()
    }
    fn measurement_metrics(&self) -> AppMetrics {
        let w = self.worker_measurement;
        AppMetrics {
            replay: self.replay.as_ref().map(PlayerReplay::metrics),
            input_sequence: self.simulation.sequence,
            applied_sequence: self.applied_sequence,
            worker_ms: self.simulation_ms,
            simulation_age_ms: self
                .published
                .map_or(0., |t| t.elapsed().as_secs_f64() * 1000.),
            publication_age_ms: self
                .snapshot_published
                .map_or(0., |t| t.elapsed().as_secs_f64() * 1000.),
            cut_pool: w.cut_pool,
            worker_samples: w.samples,
            worker_queue_ms: w.queue_ms,
            worker_game_ms: w.game_ms,
            worker_publication_ms: w.publication_ms,
            worker_retirement_ms: w.retirement_ms,
            draws: self.renderer.draw_calls as u64,
            upload_bytes: self.renderer.upload_bytes as u64,
            cuts: self.simulation_state["cuts"].as_u64().unwrap_or(0),
            shots: self.simulation_state["shots"].as_u64().unwrap_or(0),
            cue_index: self.simulation_state["cueIndex"].as_u64().unwrap_or(0),
            flying: self.simulation_state["flying"]
                .as_array()
                .map_or(0, |a| a.len() as u32),
            fragments: self.simulation_state["fragments"].as_u64().unwrap_or(0) as u32,
            batched: self.simulation.batched,
            dropped: self.simulation.dropped,
        }
    }
    fn recenterable_floor(&self) -> bool {
        self.reference_mode == ReferenceMode::Recenterable
    }
    fn set_xr(&mut self, active: bool) {
        self.audio.set_active(active);
        if active {
            self.simulation.new_session();
            #[cfg(target_os = "android")]
            if self.saved_floor.is_some() {
                // The host calls set_xr for a new OpenXR space, independently
                // of focus changes on the same space handle.
                self.calibration.dismiss_check();
                self.calibration.cancel();
                self.clear_incomplete_controller_capture();
                self.view_reference = Mat4::IDENTITY;
                self.floor_aligned = false;
                self.simulation.set_floor_footprint(None);
                self.show_realign_prompt = true;
                self.show_calibration_notice(CalibrationNotice::AlignFloor);
                self.publish_alignment_change();
            } else if self.uses_calibration_controls() {
                let wire = serde_json::json!({
                    "session": crate::calibration::new_session_id(),
                    "revision": 0,
                    "state": "reset",
                    "points": [],
                });
                log::info!("NEON_CAL {wire}");
            }
        }
    }
    fn set_refresh_hz(&mut self, hz: Option<f32>) {
        self.info.refresh_hz = hz;
    }
    fn reset_tracking(&mut self) {
        self.player.reset_tracking(&mut self.renderer.scene);
        self.simulation.reset_tracking();
    }
    fn reset_frame_clock(&mut self) {
        self.last_frame = None;
        self.info.reset();
    }
    fn toggle_info(&mut self) -> Result<(), String> {
        self.info
            .toggle(&mut self.renderer.scene, &mut self.player)?;
        self.renderer.set_debug_diagnostics(self.info.enabled);
        if !self.info.enabled {
            self.calibration.dismiss_check();
            if self.calibration.cancel() {
                self.publish_calibration();
            }
        }
        Ok(())
    }
    fn room_points(&self) -> &[[f32; 3]] {
        self.calibration
            .session
            .as_ref()
            .map_or(&[], |s| s.points.as_slice())
    }
    fn room_check_mode(&self) -> bool {
        self.calibration.awaits_check()
    }
    fn controller_guide(&self) -> Option<ControllerGuide> {
        let capture = self.controller_capture.as_ref()?;
        let index = self.saved_floor.as_ref()?.controller_samples.len();
        let raw_from_arena = self.view_reference.inverse();
        let raw_point = |point| raw_from_arena.transform_point3(point);
        Some(ControllerGuide {
            target: raw_point(capture.target(index)),
            grip: self.controller_grip.map(raw_point),
            ready: self.controller_ready,
            index,
            total: CONTROLLER_TARGET_COUNT,
            label: capture.label(index),
            radius: CONTROLLER_TARGET_RADIUS,
        })
    }
    fn floor_guide(&self) -> Option<FloorGuide> {
        if !self.calibration.is_active() {
            return None;
        }
        let plan = self
            .saved_floor
            .as_ref()
            .filter(|_| self.calibration.is_realigning())
            .map(|floor| floor.points);
        Some(FloorGuide {
            index: self.room_points().len(),
            total: if plan.is_some() { 2 } else { 4 },
            plan,
            retry: self.calibration.floor_retry(),
        })
    }
    fn calibration_notice(&self) -> Option<CalibrationNotice> {
        self.calibration_notice
            .filter(|(_, deadline)| Instant::now() < *deadline)
            .map(|(notice, _)| notice)
    }
    fn wants_room_view(&self) -> bool {
        self.calibration.is_active()
            || self.calibration.awaits_check()
            || self.controller_capture.is_some()
    }
    fn room_view_failed(&mut self) {
        self.show_calibration_notice(CalibrationNotice::RoomUnavailable);
        if self.calibration.room_view_failed() {
            self.publish_calibration();
        }
    }
    fn uses_calibration_controls(&self) -> bool {
        self.replay.is_none() && self.measurement_setup.is_none()
    }
    fn reference_space_changed(&mut self, previous_from_current: Option<Mat4>) {
        self.calibration.dismiss_check();
        let cancelled = self.calibration.cancel();
        let controller_cleared = self.clear_incomplete_controller_capture();
        self.calibration_notice = None;
        if let Some(transform) = previous_from_current.filter(|_| self.floor_aligned) {
            self.view_reference *= transform;
        } else if self.floor_aligned {
            self.view_reference = Mat4::IDENTITY;
            self.floor_aligned = false;
            self.simulation.set_floor_footprint(None);
            self.show_realign_prompt = true;
            self.show_calibration_notice(CalibrationNotice::AlignFloor);
        } else {
            self.view_reference = Mat4::IDENTITY;
        }
        if controller_cleared || self.show_realign_prompt {
            self.publish_alignment_change();
        }
        self.reset_tracking();
        if cancelled {
            self.publish_calibration();
        }
    }
    fn tick_xr_input(
        &mut self,
        input: FrameInput,
        calibration: CalibrationInput,
    ) -> Result<(), String> {
        if self.uses_calibration_controls() {
            if self.show_realign_prompt && input.head.is_some() {
                self.show_realign_prompt = false;
                if !self.info.enabled {
                    self.toggle_info()?;
                }
            }
            let was_collecting = self.calibration.is_active();
            let frame = CalibrationFrame {
                enabled: self.info.enabled,
                dt: if input.head.is_some() { input.dt } else { 0. },
                button_down: calibration.button_down,
                right_trigger: input.triggers[1],
                left_trigger: input.triggers[0],
                controller_available: self.floor_aligned && self.saved_floor.is_some(),
                controller_active: self.controller_capture.is_some(),
                controller_trigger_active: calibration.right_trigger_active,
                game_buttons_down: input.primary || input.triggers.into_iter().any(|down| down),
                tracked_tip: if self.calibration.awaits_check() {
                    calibration.tracked_tip()
                } else {
                    calibration.floor_target
                },
                realign_length: self
                    .saved_floor
                    .as_ref()
                    .filter(|_| !self.floor_aligned)
                    .map(FloorCapture::edge_length),
            };
            let outcome = self
                .calibration
                .update(frame, crate::calibration::new_session_id);
            self.calibration_suppresses_gameplay = outcome.suppress_gameplay;
            self.calibration_haptic = self.calibration_haptic.max(outcome.haptic);
            if outcome.toggle_controller {
                self.calibration_notice = None;
                let was_active = self.controller_capture.is_some();
                let cleared = self.clear_controller_capture();
                if !was_active {
                    self.controller_capture = input
                        .head
                        .and_then(|head| ControllerCapture::new(self.view_reference * head));
                    if let Some(floor) = self
                        .saved_floor
                        .as_mut()
                        .filter(|_| self.controller_capture.is_some())
                    {
                        floor.start_controller_run(crate::calibration::new_session_id());
                    }
                }
                if cleared || self.controller_capture.is_some() {
                    self.publish_alignment_change();
                }
                if !self.info.enabled {
                    self.toggle_info()?;
                }
            }
            if outcome.changed && self.calibration.is_active() {
                self.calibration_notice = None;
            }
            if outcome.replacing_floor && self.clear_controller_capture() {
                self.publish_alignment_change();
            }
            self.update_controller_capture(
                &input,
                calibration.tracked_right_grip,
                outcome.controller_trigger,
            );
            if was_collecting && outcome.changed && self.calibration.awaits_check() {
                if let Some((centre, front)) = crate::calibration::floor_frame(self.room_points()) {
                    self.view_reference = glam::camera::rh::view::look_to_mat4(
                        Vec3::from_array(centre),
                        Vec3::from_array(front),
                        Vec3::Y,
                    );
                    self.floor_aligned = true;
                    self.show_calibration_notice(CalibrationNotice::FloorReady);
                    self.reset_tracking();
                }
            }
            if let Some((edge, floor)) = outcome.aligned_edge.zip(self.saved_floor.as_ref()) {
                self.view_reference = floor.reference_from_edge(edge);
                self.simulation.set_floor_footprint(Some(floor.points));
                self.floor_aligned = true;
                self.show_calibration_notice(CalibrationNotice::FloorReady);
                self.reset_tracking();
                self.publish_alignment_change();
            }
            if outcome.short_press
                || (outcome.changed && self.calibration.is_active() && !self.info.enabled)
            {
                self.toggle_info()?;
            }
            if outcome.changed && outcome.aligned_edge.is_none() {
                self.store_completed_floor();
                self.publish_calibration();
            }
        }
        let mut input = input;
        if self.replay.is_none() && self.view_reference != Mat4::IDENTITY {
            for pose in input
                .hands
                .iter_mut()
                .chain(input.rays.iter_mut())
                .chain(std::iter::once(&mut input.head))
                .flatten()
            {
                *pose = self.view_reference * *pose;
            }
        }
        self.tick_input(input)
    }
    fn reference(&self) -> Mat4 {
        self.view_reference
    }
    fn tick_input(&mut self, input: FrameInput) -> Result<(), String> {
        let start = Instant::now();
        let input = if let Some(replay) = &mut self.replay {
            self.replay_targets.clear();
            if let Some(flying) = self.simulation_state["flying"].as_array() {
                for id in flying.iter().filter_map(|id| id.as_u64()).take(16) {
                    if let Some(object) = self.renderer.scene.objects().get(&(id as u32)) {
                        self.replay_targets
                            .push((id as u32, object.transform.position));
                    }
                }
            }
            let (scripted, reference, reset) = replay.input(input, &self.replay_targets);
            self.view_reference = reference;
            if reset {
                self.player.reset_tracking(&mut self.renderer.scene);
                self.simulation.reset_tracking();
            }
            scripted
        } else {
            input
        };
        self.renderer
            .scene
            .set_billboard_camera(input.head.map(|m| m.w_axis.truncate()));
        if let Some(head) = input.head {
            self.audio.listener(head.to_cols_array());
        }
        if let Some(observer) = &self.observer {
            observer.publish(input.dt, input.head, input.hands);
        }
        self.info.simulation = Some((
            self.simulation_ms,
            self.published
                .map_or(0., |t| t.elapsed().as_secs_f64() * 1000.),
        ));
        if let Some((status, count)) = self.calibration.panel_status() {
            let total = if self.calibration.is_realigning() {
                2
            } else {
                4
            };
            let mut rows = vec![
                ("POINTS", format!("{count} / {total}")),
                ("CAMERA", status.into()),
            ];
            if self.calibration.is_active() {
                rows.push(("SAMPLE", "R TRIGGER".into()));
                rows.push(("CANCEL", "HOLD RIGHT B".into()));
            } else if self.calibration.awaits_check() {
                rows.push(("CHECK", "LIFT TIP + R TRIGGER".into()));
                rows.push(("SKIP", "B OR Y".into()));
            }
            self.info.refresh_with_rows(&mut self.renderer, Some(&rows));
        } else if self.saved_floor.is_some() && !self.floor_aligned {
            let rows = [
                ("CAMERA", "ALIGN SAVED FLOOR".into()),
                ("START", "HOLD L TRIGGER + B".into()),
                ("CORNERS", "1  2".into()),
            ];
            self.info.refresh_with_rows(&mut self.renderer, Some(&rows));
        } else if let Some(floor) = &self.saved_floor {
            let count = floor.controller_samples.len();
            let rows = [
                (
                    "GRIP POINTS",
                    format!(
                        "{count} / {}",
                        if floor.controller_run.is_some() {
                            floor.run_target_count()
                        } else {
                            CONTROLLER_TARGET_COUNT
                        }
                    ),
                ),
                ("GRIP", "HOLD RIGHT B".into()),
                ("NEW FLOOR", "HOLD L TRIGGER + B".into()),
            ];
            self.info.refresh_with_rows(&mut self.renderer, Some(&rows));
        } else {
            self.info.refresh(&mut self.renderer);
        }
        self.renderer.draw_calls = 0;
        self.renderer.main_draw_calls = 0;
        self.renderer.begin_external_scene_frame(input.dt);
        let simulation_input = if self.calibration_suppresses_gameplay {
            FrameInput {
                hands: [None; 2],
                rays: [None; 2],
                axes: [0.; 3],
                triggers: [false; 2],
                primary: false,
                ..input
            }
        } else {
            input
        };
        self.simulation.submit(simulation_input)?;
        let mut boost_activated = false;
        if let Some(snapshot) = self.simulation.poll()? {
            boost_activated = snapshot.state["catWildRemaining"].as_f64().unwrap_or(0.) > 0.
                && self.simulation_state["catWildRemaining"]
                    .as_f64()
                    .unwrap_or(0.)
                    <= 0.;
            self.apply(snapshot);
        }
        // No collision/cutting on these render-only equipment controllers.
        if input.head.is_none() || !input.dt.is_finite() || input.dt <= 0. {
            self.player.reset_tracking(&mut self.renderer.scene);
        } else {
            self.player
                .update_head(&mut self.renderer.scene, input.head)?;
            for hand in 0..2 {
                // Tracking reset can occur without a new worker publication.
                self.player.set_hand_suppressed(
                    hand,
                    self.simulation_state["drinkingHands"][hand]
                        .as_bool()
                        .unwrap_or(false),
                );
                self.player.update_hand(
                    &mut self.renderer.scene,
                    hand,
                    input.hands[hand],
                    false,
                    input.dt,
                )?;
            }
        }
        self.renderer.finish_scene_updates();
        self.info.update_ms = start.elapsed().as_secs_f64() * 1000.;
        if boost_activated {
            log::info!(
                "XP boost activated: sequence={} worker_ms={:.2} xr_update_ms={:.2}",
                self.applied_sequence,
                self.simulation_ms,
                self.info.update_ms
            );
        }
        self.log_elapsed += input.dt.max(0.);
        if self.log_elapsed >= 1. {
            self.log_elapsed = 0.;
            log::info!("Neon simulation: worker_ms={:.2} snapshot_age_ms={:.2} xr_update_ms={:.2} sequence={} input_sequence={} batched={} dropped={}",
                self.simulation_ms, self.published.map_or(0., |t|t.elapsed().as_secs_f64()*1000.), self.info.update_ms,
                self.applied_sequence, self.simulation.sequence, self.simulation.batched, self.simulation.dropped);
        }
        Ok(())
    }
    fn render(
        &mut self,
        view: RenderView,
        target: &RenderTarget<'_>,
        slot: u32,
    ) -> Result<(), String> {
        render_scene(
            &mut self.renderer,
            &mut self.post,
            &self.device,
            &self.queue,
            view,
            target,
            slot,
            [0., 0., 0.],
        )?;
        let splat_remaining = self.renderer.scene.visor_splat_remaining();
        if splat_remaining > 0.0 {
            self.visor_splat
                .render(&self.device, &self.queue, target, splat_remaining);
        }
        let view_bit = 1u8 << slot.min(7);
        if self.glow_logged_views & view_bit == 0 {
            log::info!(
                "Neon halo view {slot}: {}",
                self.renderer.debug_values()["halfGlow"]
            );
            self.glow_logged_views |= view_bit;
        }
        Ok(())
    }
    fn frame_submitted(&mut self, work: Duration) {
        let now = Instant::now();
        if let Some(last) = self.last_frame {
            self.info.record(
                now.duration_since(last).as_secs_f32(),
                work.as_secs_f64() * 1000.,
            );
        }
        self.last_frame = Some(now);
    }
    fn take_haptics(&mut self) -> [f32; 2] {
        let gameplay = self.simulation.take_haptics();
        let calibration = std::mem::take(&mut self.calibration_haptic);
        if self.calibration_suppresses_gameplay {
            [0., calibration]
        } else {
            gameplay
        }
    }
}

#[cfg(test)]
mod replay_host_tests {
    use super::*;
    fn replay() -> PlayerReplay {
        PlayerReplay {
            config: ReplayConfig {
                cutting: true,
                duration_s: 65.,
                irregular_hands: false,
                cut_buffer_pool: false,
            },
            driver: Replay::new(true),
            settle_s: 0.,
            last_tick: None,
            started: None,
            finished: false,
        }
    }
    #[test]
    fn player_view_preserves_both_physical_eye_offsets() {
        let mut replay = replay();
        let physical = Mat4::from_rotation_translation(
            glam::Quat::from_rotation_y(1.3),
            Vec3::new(4., 0.3, -7.),
        );
        let input = FrameInput {
            dt: 1. / 90.,
            head: Some(physical),
            ..Default::default()
        };
        let (scripted, reference, reset) = replay.input(input, &[]);
        assert!(!reset);
        for x in [-0.032, 0.032] {
            let eye = physical * Mat4::from_translation(Vec3::new(x, 0., 0.));
            let actual = reference * eye;
            let expected = scripted
                .head
                .unwrap()
                .transform_point3(Vec3::new(x, 0., 0.));
            assert!(actual.w_axis.truncate().distance(expected) < 1e-5);
        }
        assert!(
            !replay.metrics().active,
            "settling must not arm the recorder"
        );
        assert!(scripted.hands.iter().all(Option::is_none));
        assert_eq!(
            scripted.dt, 0.,
            "settling must not consume the minute or its variant cursor"
        );
    }
    #[test]
    fn bounded_replay_restores_physical_input_and_resets_tracking_once() {
        let mut replay = replay();
        replay.started = Some(Instant::now() - Duration::from_secs(100));
        let actual = FrameInput {
            dt: 1. / 90.,
            head: Some(Mat4::from_translation(Vec3::new(2., 1.5, 1.))),
            ..Default::default()
        };
        let (restored, reference, reset) = replay.input(actual, &[]);
        assert!(reset && replay.finished);
        assert_eq!(restored.head, actual.head);
        assert_eq!(reference, Mat4::IDENTITY);
        assert!(!replay.input(actual, &[]).2);
        assert_eq!(replay.metrics().phase, "finished");
    }
    #[test]
    fn active_replay_uses_production_stall_clamp_instead_of_pausing_game_time() {
        let mut replay = replay();
        replay.started = Some(Instant::now());
        for dt in [0.075, 0.1, 0.2] {
            let input = FrameInput {
                dt,
                head: Some(Mat4::IDENTITY),
                ..Default::default()
            };
            let (scripted, _, reset) = replay.input(input, &[]);
            assert!(!reset);
            assert_eq!(scripted.dt, dt.min(0.1));
        }
    }
}
