#[path = "mill_clock.rs"]
mod mill_clock;
#[path = "mill_scale.rs"]
mod mill_scale;
#[path = "sunlight.rs"]
mod sunlight;
#[path = "trigger.rs"]
mod trigger;
#[path = "wake.rs"]
mod wake;
#[path = "wake_audio.rs"]
pub(crate) mod wake_audio;
use base64::{engine::general_purpose::STANDARD, Engine};
use glam::{Mat4, Vec3};
use kristek_rim_native::info::{Info, HEIGHT, WIDTH};
use kristek_rim_native::xr::{
    CalibrationInput, CalibrationNotice, ControllerGuide, FloorGuide, FrameInput, HostApp,
};
use std::{
    fs,
    io::ErrorKind,
    path::PathBuf,
    sync::Arc,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use webgpu_wasm::xr_player::XrPlayer;
use webgpu_wasm::{
    cutting::CutMesh,
    gltf_loader,
    render::{
        renderer::SceneRenderer,
        target::{RenderTarget, RenderView},
    },
    scene::{RenderOptions, SceneManager},
};

use crate::{
    floor::RoomFloor,
    observer::{BirdPose, Observer, Pose, SceneState},
    round::{Mask, Round, BOLT_COUNT, COUNT, HUB, POST, SIGN, SPECIES},
};
const BIRDS: [&str; 6] = [
    "blue.gltf",
    "duck.gltf",
    "cock.gltf",
    "green.gltf",
    "pistachio.gltf",
    "flight.gltf",
];

// The native packer appends an empty scene after the atlas frames.
const HIDDEN_BIRD_SCENE: usize = 16;
const HIDDEN: Vec3 = Vec3::new(0., -5., 0.);
const PARKED_BOLT: Vec3 = Vec3::new(0., -1000., 0.);
const MAX_TRACKING_GAP: Duration = Duration::from_millis(120);

// Right A is the sole round control. Never carry a held button through focus loss.
fn round_requested(held: &mut bool, continuous: bool, input: &FrameInput) -> bool {
    let was_held = std::mem::replace(held, input.primary);
    continuous && input.primary && !was_held
}

fn spawn_reference(head: Mat4) -> Mat4 {
    let origin = head.w_axis.truncate() - Vec3::Y * 1.58;
    (Mat4::from_translation(origin) * Mat4::from_rotation_y(head.z_axis.x.atan2(head.z_axis.z)))
        .inverse()
}

fn best_score_path() -> Option<PathBuf> {
    #[cfg(target_os = "android")]
    {
        Some(
            ndk_glue::native_activity()
                .internal_data_path()
                .join("slot-birds-best.txt"),
        )
    }
    #[cfg(not(target_os = "android"))]
    {
        None
    }
}

fn load_best_score() -> u32 {
    let Some(path) = best_score_path() else {
        return 0;
    };
    match fs::read_to_string(path) {
        Ok(value) => value.trim().parse().unwrap_or_else(|error| {
            log::warn!("Invalid Slot Birds best score: {error}");
            0
        }),
        Err(error) if error.kind() == ErrorKind::NotFound => 0,
        Err(error) => {
            log::warn!("Could not read Slot Birds best score: {error}");
            0
        }
    }
}

fn save_best_score(score: u32) {
    if let Some(path) = best_score_path() {
        let pending = path.with_extension("tmp");
        if let Err(error) =
            fs::write(&pending, score.to_string()).and_then(|()| fs::rename(&pending, path))
        {
            log::warn!("Could not save Slot Birds best score: {error}");
        }
    }
}

fn load_model(
    renderer: &mut SceneRenderer,
    path: &str,
    read: &dyn Fn(&str) -> Result<Vec<u8>, String>,
) -> Result<(u32, Option<Mask>), String> {
    let bytes = read(path)?;
    let directory = path.rsplit_once('/').map_or("", |(directory, _)| directory);
    let load_resources = |uris: Vec<String>| -> Result<Vec<Vec<u8>>, String> {
        uris.into_iter()
            .map(|uri| {
                if uri.is_empty() {
                    // Keep the index for GLB buffers and images in buffer views.
                    return Ok(Vec::new());
                }
                if uri.starts_with("data:") {
                    let (_, data) = uri
                        .split_once(";base64,")
                        .ok_or("Unsupported glTF data URI")?;
                    return STANDARD.decode(data).map_err(|error| error.to_string());
                }
                let relative = if directory.is_empty() {
                    uri
                } else {
                    format!("{directory}/{uri}")
                };
                read(&relative)
            })
            .collect()
    };

    let resources =
        gltf_loader::resource_uris(&bytes).map_err(|error| format!("{path}: {error}"))?;
    let buffers = load_resources(resources.buffers).map_err(|error| format!("{path}: {error}"))?;
    let images = load_resources(resources.images).map_err(|error| format!("{path}: {error}"))?;
    let model = gltf_loader::parse_model(&bytes, &buffers, &images)
        .map_err(|error| format!("{path}: {error}"))?;
    for warning in &model.warnings {
        log::warn!("{path}: {warning}");
    }
    let mask = model.images.first().map(|im| Mask {
        width: im.width as usize,
        height: im.height as usize,
        alpha: im.rgba.chunks_exact(4).map(|p| p[3]).collect(),
    });
    renderer
        .import_gltf_model(Arc::new(model))
        .map(|id| (id, mask))
        .map_err(|error| format!("{path}: {error}"))
}

fn add_hand(scene: &mut SceneManager, color: Vec3) -> Result<u32, String> {
    let positions = vec![
        Vec3::new(-0.5, -0.5, -0.5),
        Vec3::new(0.5, -0.5, -0.5),
        Vec3::new(0.5, 0.5, -0.5),
        Vec3::new(-0.5, 0.5, -0.5),
        Vec3::new(-0.5, -0.5, 0.5),
        Vec3::new(0.5, -0.5, 0.5),
        Vec3::new(0.5, 0.5, 0.5),
        Vec3::new(-0.5, 0.5, 0.5),
    ];
    let indices = [
        0, 2, 1, 0, 3, 2, 4, 5, 6, 4, 6, 7, 0, 4, 7, 0, 7, 3, 1, 2, 6, 1, 6, 5, 3, 7, 6, 3, 6, 2,
        0, 1, 5, 0, 5, 4,
    ];
    let hand = scene.add_triangle_mesh(CutMesh::new(positions, &indices, color)?)?;
    scene.set_object_transform(hand, HIDDEN, Vec3::ZERO, Vec3::new(0.049, 0.036, 0.052));
    Ok(hand)
}

// The leading point is at the simulated position; the tapered tail extends backward.
fn add_bolt(scene: &mut SceneManager) -> Result<u32, String> {
    let vertices = vec![
        Vec3::ZERO,
        Vec3::new(1., 0., 0.20),
        Vec3::new(0., 1., 0.20),
        Vec3::new(-1., 0., 0.20),
        Vec3::new(0., -1., 0.20),
        Vec3::Z,
    ];
    let mut mesh = CutMesh::new(
        vertices,
        &[
            0, 2, 1, 0, 3, 2, 0, 4, 3, 0, 1, 4, 5, 1, 2, 5, 2, 3, 5, 3, 4, 5, 4, 1,
        ],
        Vec3::new(0.88, 1., 1.),
    )?;
    for tail in &mut mesh.triangles[4..] {
        tail.color = Vec3::new(0.025, 0.78, 1.);
    }
    let id = scene.add_triangle_mesh(mesh)?;
    scene.set_object_position(id, PARKED_BOLT);
    Ok(id)
}

pub struct BirdHunt {
    renderer: SceneRenderer,
    observer: Option<Observer>,
    queue: wgpu::Queue,
    birds: [u32; COUNT],
    scale: mill_scale::MillScale,
    mill_clock: mill_clock::MillClock,
    countdown: Option<f32>,
    sky: u32,
    sails: u32,
    shutters: [u32; 2],
    sunlight: sunlight::Sunlight,
    wake: wake::Wake,
    wake_gpu: wake::WakeGpu,
    wake_audio: wake_audio::WakeAudio,
    masks: Vec<Mask>,
    frames: [Option<usize>; COUNT],
    sights: [u32; 2],
    blasters: [u32; 2],
    counters: [u32; 2],
    plates: [u32; 2],
    shown_ammo: [Option<(u8, bool)>; 2],
    bonus: u32,
    reload_arrows: [u32; 2],
    bolt_meshes: [u32; BOLT_COUNT],
    bolt_shapes: [Option<(Vec3, f32)>; BOLT_COUNT],
    display: u32,
    shown: Option<(u32, u32, bool, bool)>,
    round: Round,
    best: u32,
    played: bool,
    reference: Option<Mat4>,
    floor: Option<RoomFloor>,
    floor_notice: Option<(CalibrationNotice, Instant)>,
    floor_input_blocked: bool,
    triggers: [trigger::Trigger; 2],
    flick: [crate::round::Flick; 2],
    last_input: Option<Instant>,
    haptics: [f32; 2],
    info: Info,
    panel_player: XrPlayer,
    last_frame: Option<Instant>,
    restart_held: bool,
    first_frame: bool,
}

impl BirdHunt {
    pub fn new(
        device: wgpu::Device,
        queue: wgpu::Queue,
        format: wgpu::TextureFormat,
        read: &dyn Fn(&str) -> Result<Vec<u8>, String>,
    ) -> Result<Self, String> {
        let mut renderer = SceneRenderer::new(device.clone(), queue.clone());
        renderer.set_grid_visible(false);
        renderer.set_light_helpers_visible(false);
        renderer.set_effects(false, false);
        let (sky, _) = load_model(&mut renderer, "sunset-sky.gltf", read)?;
        renderer.scene.set_render_options(
            sky,
            RenderOptions {
                is_static: false,
                casts_shadow: false,
                receives_shadow: false,
                ..Default::default()
            },
        );
        let (meadow, _) = load_model(&mut renderer, "meadow.gltf", read)?;
        renderer.scene.set_render_options(
            meadow,
            RenderOptions {
                is_static: true,
                ..Default::default()
            },
        );
        let (sails, _) = load_model(&mut renderer, "sails.gltf", read)?;
        let (left_leaf, _) = load_model(&mut renderer, "mill-shutter.gltf", read)?;
        let leaf_asset = renderer.scene.model(left_leaf).unwrap().asset.clone();
        let shutters = [left_leaf, renderer.import_gltf_model(leaf_asset)?];
        let sunlight = sunlight::Sunlight::new(&device, &queue, format);
        let wake_gpu = wake::WakeGpu::new(&device, &sunlight.uniform, format);
        let mut birds = [0; COUNT];
        let mut masks = Vec::with_capacity(SPECIES);
        for i in 0..COUNT {
            let root = if i < SPECIES {
                let (id, mask) = load_model(&mut renderer, BIRDS[i], read)?;
                masks.push(mask.ok_or_else(|| format!("Missing bird texture in {}", BIRDS[i]))?);
                id
            } else if crate::round::golden(i) {
                let file = format!("gold-{}", BIRDS[i % SPECIES]);
                load_model(&mut renderer, &file, read)?.0
            } else {
                let asset = renderer
                    .scene
                    .model(birds[i % SPECIES])
                    .unwrap()
                    .asset
                    .clone();
                renderer.import_gltf_model(asset)?
            };
            birds[i] = root;
        }
        let (left_blaster, _) = load_model(&mut renderer, "blaster.gltf", read)?;
        let asset = renderer
            .scene
            .model(left_blaster)
            .ok_or("Missing blaster model")?
            .asset
            .clone();
        let right_blaster = renderer.import_gltf_model(asset)?;
        let blasters = [left_blaster, right_blaster];
        for id in blasters {
            renderer.scene.set_object_position(id, HIDDEN);
        }
        let (bonus, _) = load_model(&mut renderer, "ammo-infinity.gltf", read)?;
        renderer.scene.play_model_animation(bonus, 0, true, 1.)?;
        let (left_arrow, _) = load_model(&mut renderer, "reload-arrow.gltf", read)?;
        let arrow_asset = renderer.scene.model(left_arrow).unwrap().asset.clone();
        let reload_arrows = [left_arrow, renderer.import_gltf_model(arrow_asset)?];
        let scale = mill_scale::MillScale::new(&mut renderer, read, &masks)?;
        let scene = &mut renderer.scene;
        for id in [bonus].into_iter().chain(reload_arrows) {
            scene.set_object_position(id, PARKED_BOLT);
        }
        scene.add_light(Vec3::new(-3., 8., 1.), Vec3::new(1., 0.95, 0.86));
        let font = scene.builtin_font3d("pixel")?;
        let mill_clock = mill_clock::MillClock::new(scene, font)?;
        let display = scene.add_font3d_text(
            font,
            "SLOT BIRDS  /  BIRD HUNT",
            r#"{"size":0.052,"maxWidth":1.68,"color":[1,0.9,0.5],"align":"center"}"#,
        )?;
        scene.set_object_position(display, Vec3::new(0., 0.635, -2.99));
        let sign = add_hand(scene, Vec3::new(0.055, 0.13, 0.115))?;
        scene.set_object_transform(sign, SIGN.0, Vec3::ZERO, SIGN.1);
        let post = add_hand(scene, Vec3::new(0.25, 0.14, 0.06))?;
        scene.set_object_transform(post, POST.0, Vec3::ZERO, POST.1);
        let sights = [
            add_hand(scene, Vec3::new(1., 0.19, 0.04))?,
            add_hand(scene, Vec3::new(1., 0.19, 0.04))?,
        ];
        let mut counters = [0; 2];
        let mut plates = [0; 2];
        for i in 0..2 {
            counters[i] = scene.add_font3d_text(
                font,
                "6",
                r#"{"size":0.039,"color":[1,0.86,0.28],"align":"center"}"#,
            )?;
            scene.set_object_position(counters[i], HIDDEN);
            plates[i] = add_hand(scene, Vec3::new(0.025, 0.095, 0.105))?;
        }
        let mut bolt_meshes = [0; BOLT_COUNT];
        for mesh in &mut bolt_meshes {
            *mesh = add_bolt(scene)?;
        }
        for id in [display, sign, post, bonus]
            .into_iter()
            .chain(sights)
            .chain(blasters)
            .chain(counters)
            .chain(plates)
            .chain(reload_arrows)
            .chain(bolt_meshes)
        {
            scene.set_render_options(
                id,
                RenderOptions {
                    casts_shadow: false,
                    receives_shadow: false,
                    ..Default::default()
                },
            );
        }
        let seed = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos() as u32;
        let mut round = Round::new(seed);
        round.start();
        round.seconds = 0.;
        let mut panel_player = XrPlayer::default();
        let panel = scene.add_diagnostics_panel("PERFORMANCE", WIDTH, HEIGHT)?;
        let info = Info::from_panel(
            scene,
            &mut panel_player,
            panel,
            Vec3::new(-0.92, 0.94, -1.65),
        )?;
        renderer.set_debug_diagnostics(true);
        renderer.finish_scene_updates();
        let observer_config =
            best_score_path().map(|path| path.with_file_name("slot-birds-observer.json"));
        let floor = best_score_path()
            .map(|path| path.with_file_name("slot-birds-floor.json"))
            .as_deref()
            .and_then(RoomFloor::load);
        Ok(Self {
            renderer,
            observer: Observer::load(observer_config.as_deref()),
            queue,
            birds,
            scale,
            mill_clock,
            countdown: None,
            sky,
            sails,
            shutters,
            sunlight,
            wake: Default::default(),
            wake_gpu,
            wake_audio: wake_audio::WakeAudio::new(),
            masks,
            frames: [None; COUNT],
            sights,
            blasters,
            counters,
            plates,
            shown_ammo: [None; 2],
            bonus,
            reload_arrows,
            bolt_meshes,
            bolt_shapes: [None; BOLT_COUNT],
            display,
            shown: None,
            round,
            best: load_best_score(),
            played: false,
            reference: None,
            floor,
            floor_notice: None,
            floor_input_blocked: false,
            triggers: Default::default(),
            flick: Default::default(),
            last_input: None,
            haptics: [0.; 2],
            info,
            panel_player,
            last_frame: None,
            restart_held: true,
            first_frame: true,
        })
    }

    fn publish_observer(&mut self, now: Instant, head: Mat4) {
        let Some(observer) = &mut self.observer else {
            return;
        };
        observer.publish(now, || {
            let scene = &self.renderer.scene;
            let round = &self.round;
            SceneState {
                head: head.to_cols_array(),
                floor: self.floor.as_ref().map(RoomFloor::snapshot),
                seconds: round.seconds,
                intro_cue: self.countdown.map_or(-1, |elapsed| {
                    if elapsed < 1. {
                        4
                    } else if elapsed < 2. {
                        3
                    } else if elapsed < 3. {
                        2
                    } else if elapsed < 4. {
                        1
                    } else {
                        0
                    }
                }),
                handoff_progress: self
                    .countdown
                    .map_or(0., |elapsed| (elapsed - 3.).clamp(0., 1.)),
                score: self.scale.displayed_score(),
                best: self.best,
                played: self.played,
                result_shown: self.scale.result_shown(),
                rotor_angle: round.rotor_angle,
                shutters: self.shutters.map(|id| Pose::read(scene, id)),
                birds: std::array::from_fn(|i| {
                    let frame = self.frames[i]?;
                    let mirrored = round.falls[i]
                        .map_or(round.birds[i], |fall| fall.bird)
                        .mirrored();
                    Some(BirdPose {
                        pose: Pose::read(scene, self.birds[i])?,
                        frame,
                        mirrored,
                    })
                }),
                bonus: round
                    .bonus_position()
                    .and_then(|_| Pose::read(scene, self.bonus)),
                bonus_time: scene
                    .model(self.bonus)
                    .and_then(|model| model.playback.as_ref())
                    .map(|playback| playback.time),
                blasters: self.blasters.map(|id| Pose::visible(scene, id)),
                bolts: std::array::from_fn(|i| {
                    round.bolts[i].as_ref()?;
                    Pose::read(scene, self.bolt_meshes[i])
                }),
                ammo: round.ammo,
                unlimited_seconds: round.unlimited_seconds,
                scale: self.scale.observer_state(scene),
                audio: self.wake_audio.snapshot(),
            }
        });
    }

    fn update_scene(&mut self) -> Result<(), String> {
        self.wake_gpu.update(&self.queue, &self.wake);
        let scene = &mut self.renderer.scene;
        let r = &self.round;
        scene.set_object_transform(self.sails, HUB, Vec3::Z * r.rotor_angle, Vec3::ONE);
        for (i, id) in self.shutters.iter().enumerate() {
            let (center, yaw) = r.shutter_pose(i);
            scene.set_object_transform(*id, center, Vec3::Y * yaw, Vec3::ONE);
        }
        for (i, (bird, id)) in r.birds.iter().zip(self.birds).enumerate() {
            let pose = if let Some(fall) = r.falls[i] {
                Some((fall.bird.mirrored(), fall.pose()))
            } else if bird.visible() {
                Some((
                    bird.mirrored(),
                    (
                        bird.center(),
                        bird.tilt(),
                        bird.frame(),
                        Vec3::splat(bird.size()),
                    ),
                ))
            } else {
                None
            };
            if let Some((mirrored, (center, tilt, frame, scale))) = pose {
                let rotation = r.billboard_rotation(center, mirrored, tilt);
                if self.frames[i] != Some(frame) {
                    scene.select_model_scene(id, frame)?;
                    self.frames[i] = Some(frame);
                }
                scene.set_object_transform(id, center, rotation, scale);
            } else if self.frames[i].is_some() {
                scene.select_model_scene(id, HIDDEN_BIRD_SCENE)?;
                self.frames[i] = None;
            }
        }
        for (slot, &id) in self.bolt_meshes.iter().enumerate() {
            if let Some(bolt) = &r.bolts[slot] {
                const TRACER_LENGTH: f32 = 0.85;
                let length = bolt.distance_travelled().clamp(0.055, TRACER_LENGTH);
                let shape = Some((bolt.dir, length));
                if self.bolt_shapes[slot] == shape {
                    scene.set_object_position(id, bolt.pos);
                    continue;
                }
                let orientation = glam::Quat::from_rotation_arc(Vec3::NEG_Z, bolt.dir);
                let (yaw, pitch, roll) = orientation.to_euler(glam::EulerRot::YXZ);
                scene.set_object_transform(
                    id,
                    bolt.pos,
                    Vec3::new(pitch, yaw, roll),
                    Vec3::new(0.055, 0.055, length),
                );
                self.bolt_shapes[slot] = shape;
            } else if self.bolt_shapes[slot].take().is_some() {
                scene.set_object_position(id, PARKED_BOLT);
            }
        }
        if let Some(pos) = r.bonus_position() {
            scene.set_object_transform(
                self.bonus,
                pos,
                r.billboard_rotation(pos, false, 0.),
                Vec3::splat(2. * crate::round::BONUS_RADIUS),
            );
        } else {
            scene.set_object_position(self.bonus, PARKED_BOLT);
        }
        for (i, &ammo) in r.ammo.iter().enumerate() {
            let unlimited = r.unlimited_seconds > 0.;
            let value = if unlimited {
                r.unlimited_seconds.ceil() as u8
            } else {
                ammo
            };
            if self.shown_ammo[i] != Some((value, unlimited)) {
                let label = if unlimited {
                    format!("{value}S")
                } else {
                    value.to_string()
                };
                scene.update_font3d_text(self.counters[i], &label, "{}")?;
                self.shown_ammo[i] = Some((value, unlimited));
            }
        }
        let seconds = r.seconds.ceil() as u32;
        let score = self.scale.visible_score(r);
        let result_shown = self.scale.result_shown();
        let key = (score, seconds, self.played, result_shown);
        if result_shown && score > self.best {
            self.best = score;
            save_best_score(self.best);
        }
        if self.shown != Some(key) {
            let text = if !self.played && self.countdown.is_some() {
                "GET READY".into()
            } else if !self.played {
                "PRESS A TO START".into()
            } else if seconds == 0 && !result_shown {
                format!("{score} PTS  /  WEIGHING HAUL")
            } else if seconds == 0 {
                let best_curve = self.scale.best_curve();
                let curve = if best_curve > 100 {
                    format!("  /  BEST CURVE {}X", best_curve as f32 / 100.)
                } else {
                    String::new()
                };
                format!(
                    "{} PTS{curve}  /  RECORD {}  /  PRESS A TO PLAY AGAIN",
                    score, self.best
                )
            } else {
                format!("{score} PTS   {seconds} S")
            };
            scene.update_font3d_text(self.display, &text, "{}")?;
            self.shown = Some(key);
        }
        Ok(())
    }
}

impl HostApp for BirdHunt {
    fn recenterable_floor(&self) -> bool {
        // A calibrated room uses STAGE. LOCAL_FLOOR follows the headset's
        // recenter action and is appropriate only for free-standing play.
        self.floor.is_none()
    }
    fn set_xr(&mut self, _: bool) {}
    fn set_refresh_hz(&mut self, hz: Option<f32>) {
        self.info.refresh_hz = hz;
    }
    fn reset_tracking(&mut self) {
        if let Some(floor) = &mut self.floor {
            floor.tracking_lost();
        }
        self.wake.clear();
        self.wake_audio.clear();
        self.wake_gpu.update(&self.queue, &self.wake);
        self.panel_player.reset_tracking(&mut self.renderer.scene);
        self.last_input = None;
        self.restart_held = true;
        self.triggers = Default::default();
        self.flick = Default::default();
        for i in 0..2 {
            self.round.reset_gesture(i);
        }
        for id in self
            .sights
            .into_iter()
            .chain(self.blasters)
            .chain(self.counters)
            .chain(self.plates)
            .chain(self.reload_arrows)
        {
            self.renderer.scene.set_object_position(id, HIDDEN);
        }
        self.haptics = [0.; 2];
    }
    fn reset_frame_clock(&mut self) {
        self.last_frame = None;
        self.info.reset();
        self.reset_tracking();
    }
    fn input_frame_skipped(&mut self) {
        self.reset_tracking();
    }
    fn reference_space_changed(&mut self, previous_from_current: Option<Mat4>) {
        self.reference = None;
        self.floor_notice = None;
        if let Some(floor) = &mut self.floor {
            floor.reference_changed(previous_from_current);
        }
    }
    fn uses_calibration_controls(&self) -> bool {
        self.floor.is_some()
    }
    fn wants_room_view(&self) -> bool {
        self.floor.as_ref().is_some_and(RoomFloor::calibrating)
    }
    fn room_points(&self) -> &[[f32; 3]] {
        self.floor.as_ref().map_or(&[], RoomFloor::points)
    }
    fn controller_guide(&self) -> Option<ControllerGuide> {
        self.floor.as_ref().and_then(RoomFloor::controller_guide)
    }
    fn floor_guide(&self) -> Option<FloorGuide> {
        self.floor.as_ref().and_then(RoomFloor::guide)
    }
    fn calibration_notice(&self) -> Option<CalibrationNotice> {
        self.floor_notice
            .filter(|(_, deadline)| Instant::now() < *deadline)
            .map(|(notice, _)| notice)
    }
    fn room_view_failed(&mut self) {
        if let Some(floor) = &mut self.floor {
            floor.room_unavailable();
            self.floor_notice = Some((
                CalibrationNotice::RoomUnavailable,
                Instant::now() + Duration::from_secs(8),
            ));
        }
    }
    fn tick_xr_input(
        &mut self,
        mut input: FrameInput,
        calibration: CalibrationInput,
    ) -> Result<(), String> {
        if let (Some(floor), Some(head)) = (
            &mut self.floor,
            input.head.filter(|head| head.is_finite() && input.dt > 0.),
        ) {
            let now = Instant::now();
            let was_calibrating = floor.calibrating();
            let haptic = floor.update(calibration, input.triggers, head, now);
            let calibrating = floor.calibrating();
            if was_calibrating || calibrating {
                if was_calibrating != calibrating {
                    let aligned = floor.aligned();
                    self.reset_tracking();
                    self.floor_notice = aligned.then_some((
                        CalibrationNotice::SharedFloorReady,
                        now + Duration::from_secs(2),
                    ));
                }
                self.floor_input_blocked = true;
                self.haptics[1] = haptic;
                self.publish_observer(now, self.reference() * head);
                return Ok(());
            }
        }
        if self.floor.as_ref().is_some_and(RoomFloor::calibrating) {
            self.reset_tracking();
            return Ok(());
        }
        if self.floor_input_blocked {
            self.floor_input_blocked = input.primary || input.triggers.into_iter().any(|down| down);
            input.primary = false;
            input.triggers = [false; 2];
        }
        self.tick_input(input)
    }
    fn toggle_info(&mut self) -> Result<(), String> {
        self.info
            .toggle(&mut self.renderer.scene, &mut self.panel_player)?;
        self.renderer.set_debug_diagnostics(self.info.enabled);
        Ok(())
    }
    fn reference(&self) -> Mat4 {
        self.floor
            .as_ref()
            .and_then(RoomFloor::reference)
            .or(self.reference)
            .unwrap_or(Mat4::IDENTITY)
    }
    fn tick_input(&mut self, input: FrameInput) -> Result<(), String> {
        let Some(head) = input.head.filter(|h| h.is_finite() && input.dt > 0.) else {
            self.reset_tracking();
            return Ok(());
        };
        let now = Instant::now();
        let continuous = self
            .last_input
            .is_some_and(|t| now.duration_since(t) <= MAX_TRACKING_GAP);
        self.last_input = Some(now);
        if self.floor.is_none() {
            self.reference.get_or_insert_with(|| spawn_reference(head));
        }
        let reference = self.reference();
        let dt = if continuous { input.dt.min(0.12) } else { 0. };
        self.panel_player
            .update_head(&mut self.renderer.scene, Some(reference * head))?;
        if round_requested(&mut self.restart_held, continuous, &input) {
            self.shown = None;
            self.wake.clear();
            self.wake_audio.clear();
            self.countdown = Some(0.);
            self.scale.reset(&mut self.renderer.scene)?;
            self.flick = Default::default();
            self.played = false;
            self.haptics = [0.; 2];
            log::info!("Bird hunt round restarted");
        } else if let Some(elapsed) = self.countdown {
            let next = elapsed + dt;
            if elapsed < 4. && next >= 4. {
                self.round.start();
                self.played = true;
            }
            self.countdown = if next < 4.5 { Some(next) } else { None };
        } else if self.played {
            self.round.tick(dt);
        } else {
            self.round.animate_flights(dt);
        }
        let eye = (reference * head).w_axis.truncate();
        let intro_cue = self.countdown.map_or(-1, |elapsed| {
            if elapsed < 1. {
                4
            } else if elapsed < 2. {
                3
            } else if elapsed < 3. {
                2
            } else if elapsed < 4. {
                1
            } else {
                0
            }
        });
        let clock_seconds = if self.played { self.round.seconds } else { 0. };
        self.mill_clock
            .update(&mut self.renderer.scene, clock_seconds, intro_cue)?;
        self.round.viewer = eye;
        self.renderer
            .scene
            .set_object_position(self.sky, eye - Vec3::Y * 1.58);
        let landed_grams = self.scale.tick(
            &mut self.renderer,
            self.birds,
            &self.round,
            dt,
            self.played && self.round.seconds <= 0.,
        )?;
        if landed_grams > 0. {
            let from_eye = (mill_scale::MillScale::impact_point() - eye).normalize_or_zero();
            let head_right = (reference * head).x_axis.truncate().normalize_or_zero();
            self.wake_audio
                .pan_strike(from_eye.dot(head_right), landed_grams);
        }
        self.wake.age(dt);
        let before_bonus = self.round.unlimited_seconds;
        self.round.advance_bolts_traced_with_catch(
            dt,
            &self.masks,
            |hand, _, points, _, catch| {
                if let Some(catch) = catch {
                    self.scale.catch(catch);
                }
                if points > 0 {
                    self.haptics[hand] = 0.75;
                }
            },
            |bolt, step, age| self.wake.travel(bolt, step, age),
        );
        if self.round.unlimited_seconds > before_bonus {
            self.haptics = [0.45; 2];
        }
        for i in 0..2 {
            let Some(ray) = input.rays[i]
                .filter(|p| p.is_finite())
                .map(|p| reference * p)
            else {
                self.triggers[i] = Default::default();
                self.flick[i] = Default::default();
                self.round.reset_gesture(i);
                for id in [
                    self.sights[i],
                    self.blasters[i],
                    self.counters[i],
                    self.plates[i],
                    self.reload_arrows[i],
                ] {
                    self.renderer.scene.set_object_position(id, HIDDEN);
                }
                continue;
            };
            let origin = ray.w_axis.truncate();
            let dir = -ray.z_axis.truncate().normalize();
            let (_, orientation, _) = ray.to_scale_rotation_translation();
            let (yaw, pitch, roll) = orientation.to_euler(glam::EulerRot::YXZ);
            self.renderer.scene.set_object_transform(
                self.blasters[i],
                origin,
                Vec3::new(pitch, yaw, roll),
                Vec3::ONE,
            );
            // Right of the left hand, left of the right hand. The glass faces the
            // eye while the mounting point follows the complete controller pose.
            let inward = if i == 0 { 1. } else { -1. };
            let mount = ray.transform_point3(Vec3::new(inward * 0.068, 0.012, 0.018));
            let face = (eye - mount).normalize_or_zero();
            let yaw = face.x.atan2(face.z);
            let pitch = -face.y.clamp(-1., 1.).asin();
            let screen = glam::Quat::from_euler(glam::EulerRot::YXZ, yaw, pitch, 0.);
            let angles = Vec3::new(pitch, yaw, 0.);
            self.renderer.scene.set_object_transform(
                self.plates[i],
                mount,
                angles,
                Vec3::new(0.075, 0.061, 0.010),
            );
            let ink = mount + screen * Vec3::new(0., -0.019, 0.0065);
            self.renderer
                .scene
                .set_object_transform(self.counters[i], ink, angles, Vec3::ONE);
            if !continuous {
                self.round.reset_gesture(i);
            }
            if self.round.lower_to_reload(i, dir.y, dt) {
                self.flick[i].after_reload();
                self.haptics[i] = 0.36;
            }
            let muzzle = origin + dir * 0.22;
            let flick = self.flick[i].sample(origin, eye, dir, dt);
            // Project the sight onto the nearest visible bird pixel along this eye-independent controller ray.
            let distance = self
                .round
                .aim_distance(muzzle, dir, &self.masks)
                .unwrap_or(10.);
            self.renderer.scene.set_object_transform(
                self.sights[i],
                muzzle + dir * (distance - 0.025),
                Vec3::ZERO,
                Vec3::splat(0.005 * distance),
            );
            let pressed =
                self.triggers[i].sample(input.triggers[i], self.round.unlimited_seconds > 0., dt);
            if self.countdown.is_none()
                && self.round.seconds > 0.
                && pressed
                && self.round.shoot_with_flick(i, muzzle, dir, flick)
            {
                self.flick[i] = Default::default();
                let head_right = (reference * head).x_axis.truncate().normalize_or_zero();
                self.wake_audio
                    .trigger((muzzle - eye).normalize_or_zero().dot(head_right));
                self.haptics[i] = self.haptics[i].max(0.15);
            }
            if self.round.seconds > 0.
                && self.round.ammo[i] == 0
                && self.round.unlimited_seconds <= 0.
            {
                // A repeating downward sweep beside the empty counter follows the hand.
                let beat = (1. - (self.round.seconds * 6.).cos()) * 0.5;
                let offset = screen * Vec3::new(inward * 0.064, 0.017 - beat * 0.032, 0.008);
                self.renderer.scene.set_object_transform(
                    self.reload_arrows[i],
                    mount + offset,
                    Vec3::new(pitch, yaw, inward * (1. - beat) * 0.55),
                    Vec3::splat(0.062),
                );
            } else {
                self.renderer
                    .scene
                    .set_object_position(self.reload_arrows[i], PARKED_BOLT);
            }
        }
        self.update_scene()?;
        self.info.refresh(&mut self.renderer);
        self.renderer.draw_calls = 0;
        self.renderer.main_draw_calls = 0;
        // The bonus uses a glTF wingbeat clip while it crosses the meadow.
        let animation_dt = if self.round.bonus_position().is_some() {
            dt
        } else {
            0.
        };
        self.renderer.advance_scene_with_elapsed(dt, animation_dt);
        self.publish_observer(now, reference * head);
        self.info.update_ms = now.elapsed().as_secs_f64() * 1000.;
        Ok(())
    }
    fn render(
        &mut self,
        view: RenderView,
        target: &RenderTarget<'_>,
        slot: u32,
    ) -> Result<(), String> {
        let source = self.wake_gpu.scene_color(target.width, target.height);
        let eye = RenderTarget {
            color: source.as_ref().unwrap_or(target.color),
            depth_store: if source.is_some() {
                wgpu::StoreOp::Store
            } else {
                target.depth_store
            },
            color_load: wgpu::LoadOp::Clear(wgpu::Color {
                r: 0.38,
                g: 0.61,
                b: 0.78,
                a: 1.,
            }),
            ..*target
        };
        let world = self.renderer.render_view_with_volume(
            view,
            &eye,
            slot,
            self.sunlight
                .prepare(&self.queue, view, self.round.rotor_angle),
        )?;
        if source.is_some() {
            self.queue.submit([world, self.wake_gpu.composite(target)]);
        } else {
            self.queue.submit([world]);
        }
        Ok(())
    }
    fn frame_submitted(&mut self, work: Duration) {
        let now = Instant::now();
        if let Some(last) = self.last_frame.replace(now) {
            self.info.record(
                now.duration_since(last).as_secs_f32(),
                work.as_secs_f64() * 1000.,
            );
        }
        if std::mem::take(&mut self.first_frame) {
            log::info!("Bird hunt first stereo frame");
        }
    }
    fn take_haptics(&mut self) -> [f32; 2] {
        std::mem::take(&mut self.haptics)
    }
}

#[cfg(test)]
mod round_input_tests {
    use super::*;

    #[test]
    fn only_a_fresh_right_a_press_starts_a_round() {
        let mut held = true;
        let mut input = FrameInput::default();
        for triggers in [
            [false; 2],
            [true, false],
            [false, true],
            [true; 2],
            [false; 2],
        ] {
            input.triggers = triggers;
            assert!(!round_requested(&mut held, true, &input));
        }
        input.primary = true;
        assert!(round_requested(&mut held, true, &input));
        for _ in 0..(120 * 65) {
            assert!(!round_requested(&mut held, true, &input));
        }
        input.primary = false;
        assert!(!round_requested(&mut held, true, &input));
        input.primary = true;
        assert!(!round_requested(&mut held, false, &input));
        assert!(!round_requested(&mut held, true, &input));
        input.primary = false;
        assert!(!round_requested(&mut held, true, &input));
        input.primary = true;
        assert!(round_requested(&mut held, true, &input));
    }
}
