//! Native OpenXR solo carom in the Ping Pong VR club.
mod anchor;
#[cfg(any(test, target_os = "android"))]
mod audio;
mod cue;
mod demo;
mod hands;
mod live;
mod navigation;
#[path = "../../../examples/karambol/src/player.rs"]
mod player;
#[cfg(target_os = "android")]
use audio::{Audio, Sound};
#[cfg(target_os = "android")]
mod android;
pub mod game;
mod table;

use cue::Cue;
use game::Game;
use glam::{Mat4, Vec2, Vec3};
use kristek_rim_native::xr::{FrameInput, HostApp};
use table::{Hint, Table};
use webgpu_wasm::render::{
    renderer::SceneRenderer,
    target::{RenderTarget, RenderView},
};

pub struct Karambol {
    #[cfg(target_os = "android")]
    audio: Audio,
    renderer: SceneRenderer,
    queue: wgpu::Queue,
    anchor: anchor::Anchor,
    navigation: navigation::Navigation,
    game: Game,
    demo: Option<demo::Demo>,
    demo_chord: bool,
    can_reverse: bool,
    table: Table,
    cue: Cue,
    live: live::Live,
    spin: cue::SpinControl,
    optical: hands::Hands,
    gloves: table::Gloves,
    reverse: bool,
    hold: Option<f32>,
    pulse: [f32; 2],
}
impl Karambol {
    pub fn new(device: wgpu::Device, queue: wgpu::Queue) -> Result<Self, String> {
        let mut renderer = SceneRenderer::new(device, queue.clone());
        renderer.set_grid_visible(false);
        renderer.set_light_helpers_visible(false);
        renderer.set_effects(false, false);
        for (i, bytes) in [
            include_bytes!("../assets/reference-room.glb").as_slice(),
            include_bytes!("../assets/exterior-rain.glb").as_slice(),
            include_bytes!("../assets/glass-impacts.glb").as_slice(),
        ]
        .into_iter()
        .enumerate()
        {
            let mut asset = webgpu_wasm::gltf_loader::parse_model(bytes, &[], &[])?;
            // This room is fully baked in UV0. Keep dynamic lighting on the
            // glass, cue and balls, not the opaque baked club interior.
            if i == 0 {
                for m in &mut asset.materials {
                    if m.name.as_deref() == Some("Baked warm lamps and rainy skyline")
                        && m.emissive_texture.is_some()
                    {
                        m.base_color_texture = m.emissive_texture.take();
                        m.base_color_factor = [1.; 4];
                        m.emissive_factor = [0.; 3];
                        m.unlit = true;
                    }
                }
            }
            let id = renderer.import_gltf_model(std::sync::Arc::new(asset))?;
            renderer.scene.set_object_scale(id, Vec3::new(-1., 1., 1.));
            if i > 0 {
                renderer.scene.play_model_animation(id, 0, true, 1.)?;
            }
        }
        let mut table = Table::new(&mut renderer.scene)?;
        let gloves = table::Gloves::new(&mut renderer.scene)?;
        let game = Game::default();
        table.update(&mut renderer.scene, &game, 0., None, false, false);
        renderer.finish_scene_updates();
        Ok(Self {
            #[cfg(target_os = "android")]
            audio: Audio::new(),
            renderer,
            queue,
            anchor: anchor::Anchor::default(),
            navigation: navigation::Navigation::new()?,
            table,
            game,
            demo: None,
            demo_chord: false,
            can_reverse: false,
            cue: Cue::default(),
            live: live::Live::default(),
            spin: cue::SpinControl::default(),
            optical: hands::Hands::default(),
            gloves,
            reverse: false,
            hold: None,
            pulse: [0.; 2],
        })
    }
    pub fn game(&self) -> &Game {
        self.demo.as_ref().map_or(&self.game, |d| &d.player.game)
    }
    pub fn watching(&self) -> bool {
        self.demo.is_some()
    }
    fn toggle_demo(&mut self) {
        self.demo = if self.watching() {
            None
        } else {
            Some(demo::Demo::default())
        };
        self.cue.reset();
        self.table.hide_cue(&mut self.renderer.scene);
        self.spin = cue::SpinControl::default();
        self.table
            .mode(&mut self.renderer.scene, self.demo.is_some());
        self.pulse = [0.22; 2];
    }
    fn button(&mut self, pressed: bool, left: bool, dt: f32) {
        if !pressed {
            if self.hold.is_some_and(|t| t > 0.) {
                if self.demo_chord || self.watching() {
                    self.toggle_demo();
                } else if self.can_reverse && self.hold.is_some_and(|t| t < 0.7) {
                    self.reverse = !self.reverse;
                    self.cue.reset();
                }
            }
            self.hold = Some(0.);
            self.demo_chord = false;
        } else if let Some(t) = &mut self.hold {
            if *t == 0. {
                self.can_reverse = !self.cue.locked() && !self.game.moving();
            }
            self.demo_chord |= left;
            *t += dt;
            if *t >= 1.2 && !self.demo_chord {
                self.hold = None;
                if self.watching() {
                    self.demo = Some(demo::Demo::default());
                } else {
                    self.game = Game::default();
                    self.reverse = false;
                }
                self.table.hide_cue(&mut self.renderer.scene);
                self.cue.reset();
                self.pulse = [0.35; 2];
            }
        }
    }
    fn watch_frame(&mut self, dt: f32) {
        let Some(demo) = self.demo.as_mut() else {
            return;
        };
        let white = demo.player.game.pos[0];
        let (strike, elapsed, _sounds) = demo.tick(dt);
        if let Some(shot) = strike {
            self.table.strike(white, &shot);
        }
        #[cfg(target_os = "android")]
        for (kind, speed) in [Sound::Tip, Sound::Ball, Sound::Rail]
            .into_iter()
            .zip(_sounds)
        {
            if speed > 0.035 {
                self.audio.hit(kind, speed);
            }
        }
        self.table.update(
            &mut self.renderer.scene,
            &demo.player.game,
            elapsed,
            demo.player.pose,
            false,
            false,
        );
        self.renderer.advance_scene_with_elapsed(dt, dt);
    }
}
impl HostApp for Karambol {
    fn set_squeeze(&mut self, values: [f32; 2]) {
        self.live.squeeze(values);
    }
    fn wants_fingers(&self) -> bool {
        true
    }
    fn set_fingers(&mut self, joints: hands::Pair) {
        self.optical.joints = joints;
    }

    fn recenterable_floor(&self) -> bool {
        true
    }
    fn reference(&self) -> Mat4 {
        self.navigation.origin() * self.anchor.floor.unwrap_or(Mat4::IDENTITY)
    }
    fn set_xr(&mut self, active: bool) {
        if !active {
            self.anchor = anchor::Anchor::default();
            self.navigation.reset();
            self.reset_tracking();
        }
    }
    fn set_refresh_hz(&mut self, _: Option<f32>) {}
    fn reset_tracking(&mut self) {
        self.anchor.interrupt();
        self.optical.reset();
        self.live = live::Live::default();
        self.gloves.hide(&mut self.renderer.scene);
        self.table.board.hands = false;
        self.spin = cue::SpinControl::default();
        self.navigation.cancel();
        self.cue.reset();
        self.pulse = [0.; 2];
        self.hold = None;
        self.demo_chord = false;
        self.table.hide_cue(&mut self.renderer.scene);
    }
    fn input_frame_skipped(&mut self) {
        self.reset_tracking();
    }
    fn reset_frame_clock(&mut self) {
        // Session stop/start or a newly applied LOCAL_FLOOR. Rejoin the same
        // game from the near rail, even after walking away or turning around.
        self.navigation.reset();
        self.anchor = anchor::Anchor::default();
        self.reset_tracking();
    }
    fn reference_space_changed(&mut self, _: Option<Mat4>) {
        self.reset_frame_clock();
    }
    fn toggle_info(&mut self) -> Result<(), String> {
        self.table.board.open = !self.table.board.open;
        self.pulse[1] = 0.1;
        Ok(())
    }
    fn tick_input(&mut self, mut input: FrameInput) -> Result<(), String> {
        let dt = input.dt;
        let Some(head) = input
            .head
            .filter(|h| h.is_finite() && dt.is_finite() && dt > 0. && dt <= 0.1)
        else {
            self.reset_tracking();
            return Ok(());
        };
        let Some(base) = self.anchor.observe(head, dt) else {
            return Ok(());
        };
        if self.optical.map(&mut input) {
            self.live.release();
            self.cue.reset();
            self.spin = cue::SpinControl::default();
            self.navigation.cancel();
            self.hold = None;
            self.demo_chord = false;
            self.table.board.open = false;
            self.table.board.hands = self.optical.active;
            if self.optical.active && self.watching() {
                self.toggle_demo();
            }
            self.table.hide_cue(&mut self.renderer.scene);
            self.gloves.hide(&mut self.renderer.scene);
            log::info!("Optical input active={}", self.optical.active);
        }
        let optical = self.optical.active;
        let side_grip = !optical && self.live.grips.iter().any(|v| *v);
        let direct = if optical {
            self.optical.locked
        } else {
            self.live.grips == [true, true]
        };
        if side_grip {
            input.triggers = [false; 2];
        }
        let before_walk = self.navigation.origin();
        let blocked =
            input.primary || (!self.watching() && (input.triggers[0] || input.triggers[1]));
        if self.navigation.step(base * head, input.axes, blocked, dt) {
            self.cue.reset();
        }
        self.live.relocate(before_walk, self.navigation.origin());
        let reference = self.reference();
        self.table
            .board
            .viewer((reference * head).w_axis.truncate());
        self.button(input.primary, input.triggers[0], dt);
        if self.watching() {
            self.live.release();
            self.gloves.hide(&mut self.renderer.scene);
            self.watch_frame(dt);
            return Ok(());
        }
        let local = |v: Option<Mat4>| v.filter(|m| m.is_finite()).map(|m| reference * m);
        let bridge = local(input.hands[0]);
        let was_drawn = self.cue.drawn();
        let was_locked = self.cue.locked();
        let previous_angle = self.cue.trim_degrees();
        let mut pose = None;
        let mut physics_dt = dt;
        let english = self
            .spin
            .read(input.triggers[0], Vec2::new(input.axes[0], -input.axes[1]));
        let was_held = self.live.held();
        let mut frame = None;
        let missing_bridge = input.triggers[0] && bridge.is_none() && !was_locked;
        let aiming = !optical;
        if !direct || input.primary {
            self.live.release();
        }
        let strike = if direct && !input.primary {
            self.cue.reset();
            let positions = input.hands.map(|h| local(h).map(|p| p.w_axis.truncate()));
            let white = table::world(self.game.pos[0]);
            let (held, shot) = self.live.sample(dt, positions, white, self.game.moving());
            frame = held;
            if let Some(f) = frame {
                pose = f.target.map(|aim| cue::Pose {
                    aim,
                    tip: f.tip - white,
                });
                if !was_held {
                    self.pulse = [0.13; 2];
                    self.table.board.open = false;
                    log::info!("Two-hand cue acquired, optical={optical}");
                }
            }
            shot
        } else if self.game.moving() || input.primary || missing_bridge || !aiming || side_grip {
            self.cue.reset();
            None
        } else {
            let (preview, strike) = self.cue.sample(
                dt,
                local(input.hands[1]),
                local(input.rays[1]),
                if input.triggers[0] { bridge } else { None },
                input.triggers[1],
                english,
                self.reverse && !optical,
                input.axes[2],
            );
            pose = preview.filter(|_| input.triggers[0] || input.triggers[1]);
            strike
        };
        if let Some(s) = strike {
            if s.apply(&mut self.game) {
                log::info!(
                    "Shot {} pitch={:.1} speed={:.2} vy={:.2}",
                    self.game.shots,
                    s.aim.elevation.to_degrees(),
                    self.game.vel[0].length(),
                    self.game.vertical[0]
                );
                physics_dt = s.remaining;
                if !direct {
                    self.table.strike(self.game.pos[0], &s);
                }
                #[cfg(target_os = "android")]
                self.audio.hit(Sound::Tip, s.speed);
                self.pulse[1] = (0.15 + s.speed * 0.22).min(1.);
            }
        }
        if self.cue.locked() {
            self.table.board.open = false;
            let angle = self.cue.trim_degrees();
            self.table.board.angle = angle;
            if !was_locked {
                log::info!("Cue locked, bridge={}", input.triggers[0]);
            }
            if !was_locked || (angle.abs() >= 15. && previous_angle.abs() < 15.) {
                self.pulse[1] = 0.08;
            }
        }
        if self.cue.drawn() && !was_drawn {
            self.pulse[1] = 0.12;
        }
        self.table.board.idle = if let Some(f) = frame {
            if f.spent {
                Hint::LetGo
            } else if f.target.is_none() {
                Hint::OffLine
            } else if f.drawn {
                Hint::HandPush
            } else {
                Hint::Live
            }
        } else if direct && self.live.interrupted {
            Hint::LetGo
        } else if direct {
            Hint::PlaceBridge
        } else if side_grip {
            if self.live.grips[1] {
                Hint::TakeLeft
            } else {
                Hint::TakeRight
            }
        } else if optical {
            self.optical.hint(self.cue.drawn())
        } else if self.hold.is_some_and(|t| t > 0.28) && !self.demo_chord {
            Hint::Reset
        } else if self.cue.drawn() {
            Hint::Push
        } else if self.cue.locked() {
            Hint::Draw
        } else if input.triggers[1] {
            Hint::Release
        } else if input.hands[1].is_none() {
            Hint::Controller
        } else if missing_bridge || (input.triggers[0] && pose.is_none()) {
            Hint::PlaceBridge
        } else if self.reverse {
            Hint::Reverse
        } else if input.triggers[0] {
            Hint::Bridge
        } else {
            Hint::Aim
        };
        if let Some(p) = pose.filter(|_| !self.cue.locked()) {
            if p.aim.scoop() {
                self.table.board.idle = Hint::Scoop;
            } else if p.aim.steep() {
                self.table.board.idle = Hint::Jump;
            }
        }
        let before = self.game.score;
        let impact = self.game.tick(physics_dt);
        #[cfg(target_os = "android")]
        for (kind, speed) in [Sound::Ball, Sound::Rail]
            .into_iter()
            .zip(self.game.impacts)
        {
            if speed > 0.035 {
                self.audio.hit(kind, speed);
            }
        }
        #[cfg(target_os = "android")]
        if self.game.landing > 0.12 {
            self.audio.hit(Sound::Cloth, self.game.landing);
        }
        if impact > 0.08 {
            self.pulse[1] = self.pulse[1].max((impact * 0.1).min(0.35));
        }
        if self.game.score > before {
            self.pulse = [0.48; 2];
        }
        self.table.update(
            &mut self.renderer.scene,
            &self.game,
            physics_dt,
            pose,
            self.cue.locked() || frame.is_some(),
            self.reverse,
        );
        let sc = &mut self.renderer.scene;
        if let Some(f) = frame {
            self.table.hold(sc, f);
        }
        let joints = optical.then(|| {
            self.optical.joints.map(|hand| {
                hand.map(|points| points.map(|p| p.map(|v| reference.transform_point3(v))))
            })
        });
        self.gloves.tracked(
            sc,
            reference * head,
            input.hands.map(local),
            joints.as_ref(),
            frame.map(|f| f.axis),
        );
        self.renderer.advance_scene_with_elapsed(dt, dt);
        Ok(())
    }
    fn render(
        &mut self,
        view: RenderView,
        target: &RenderTarget<'_>,
        slot: u32,
    ) -> Result<(), String> {
        // This app owns the full colour image of each eye.
        let eye = RenderTarget {
            color_load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
            ..*target
        };
        self.queue
            .submit([self.renderer.render_view_slot(view, &eye, slot)?]);
        Ok(())
    }
    fn take_haptics(&mut self) -> [f32; 2] {
        let pulse = std::mem::take(&mut self.pulse);
        if self.optical.active {
            [0.; 2]
        } else {
            pulse
        }
    }
    fn frame_submitted(&mut self, _: std::time::Duration) {}
}
