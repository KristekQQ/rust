//! Adapt the WebXR controller sample to the shared tracked encounter.

use crate::render::{
    blade_glow::BladeFrame,
    state::{State, XrOverlay},
};
use crate::{
    rim_game::{duel::SkillButton, Game, Input, XrGrappleInput},
    scene::SceneManager,
    xr_input::valid_pose,
    xr_player::XrPlayer,
};
use glam::{Mat4, Vec3};
use std::{cell::Cell, rc::Rc};

pub(super) struct TrackedEncounter {
    config: String,
    pub(super) overlay: Rc<XrOverlay>,
    blade_frame: Rc<Cell<BladeFrame>>,
    swords: [u32; 2],
    input: Buttons,
    head: Option<Mat4>,
    grips: [Option<Mat4>; 2],
}

#[derive(Default)]
struct Buttons {
    restart: Option<f32>,
    safety: Option<f32>,
    boost_armed: bool,
    dash_armed: bool,
}

impl TrackedEncounter {
    pub(super) fn new(config: String, state: &State, swords: [u32; 2]) -> Result<Self, String> {
        let blade_frame = Rc::new(Cell::new(BladeFrame::default()));
        let overlay = state.prepare_xr_blade_overlay(swords, blade_frame.clone())?;
        Ok(Self {
            config,
            overlay,
            blade_frame,
            swords,
            input: Buttons::default(),
            head: None,
            grips: [None; 2],
        })
    }

    pub(super) fn reset_tracking(&mut self, scene: &mut SceneManager, game: &mut Game) {
        self.input = Buttons::default();
        self.blade_frame.set(BladeFrame::default());
        self.head = None;
        self.grips = [None; 2];
        game.xr_buttons(false, false);
        game.xr_guard(false);
        game.xr_move_with_grapples(None, None, [0.; 3], 0., [XrGrappleInput::default(); 2]);
        game.reset_xr_grapples(scene);
        crate::rim_game::web_hud::update(scene, game, None);
    }

    fn restart(
        &mut self,
        scene: &mut SceneManager,
        player: &mut XrPlayer,
        game: &mut Game,
        head: Mat4,
        yaw: f32,
    ) -> Result<(), String> {
        let config = serde_json::from_str(&self.config).map_err(|error| error.to_string())?;
        let skills = game.blade_skills();
        game.teardown(scene);
        player.reset_tracking(scene);
        let mut next = Game::new(config, scene)?;
        next.player.yaw = yaw;
        next.set_xr(true);
        next.restore_permanent_skills(skills);
        // Re-anchor the actual headset to the safe spawn even if the player
        // walked away from the original tracking-space origin.
        let head_position = head.w_axis.truncate();
        let floor_offset = Vec3::new(head_position.x, 0., head_position.z);
        let offset = next.xr_origin.transform_vector3(floor_offset);
        next.xr_origin.w_axis -= offset.extend(0.);
        next.input(
            Input {
                start: true,
                ..Default::default()
            },
            scene,
        )?;
        *game = next;
        self.input = Buttons::default();
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn sample(
        &mut self,
        scene: &mut SceneManager,
        player: &mut XrPlayer,
        game: &mut Game,
        head: &[f32],
        grips: [&[f32]; 2],
        rays: [&[f32]; 2],
        controls: [f32; 11],
        dt: f32,
    ) -> Result<(), String> {
        let head = pose(head);
        let grips = grips.map(|m| head.and(pose(m)));
        let rays = rays.map(|m| head.and(pose(m)));
        self.head = head;
        self.grips = grips;
        // Axes, analogue grips and tracked buttons come from xr-standard.
        // -1 marks an absent control, distinct from a tracked release (0).
        let [walk_x, walk_y, turn, left_grip, right_grip, guard, focus, dash, a, b, x] = controls;
        let valid_time = dt > 0. && dt <= 0.1;
        let button = |hand: usize, value: f32| {
            (valid_time && grips[hand].is_some() && (0. ..=1.).contains(&value))
                .then_some(value > 0.5)
        };
        let primary = button(1, a);
        let held = advance_hold(&mut self.input.restart, primary, dt);
        if let Some(head) = head.filter(|_| self.input.restart.is_some_and(|t| t >= 2. - 1e-5)) {
            self.restart(scene, player, game, head, reset_yaw(head))?;
        } else if held.is_some_and(|t| t > 0. && t < 2.) {
            game.activate_blade_skill(SkillButton::A);
        }
        if pressed(&mut self.input.boost_armed, button(1, b)) {
            game.activate_blade_skill(SkillButton::B);
        }
        let safe_hold = advance_hold(&mut self.input.safety, button(0, x), dt);
        if safe_hold.is_some_and(|t| t > 0. && t < 0.5) && game.xr_return_to_safety() {
            game.reset_xr_grapples(scene);
            player.reset_tracking(scene);
        }
        game.xr_guard(button(0, guard) == Some(true));
        let dash = pressed(&mut self.input.dash_armed, button(1, dash));
        game.xr_buttons(button(1, focus) == Some(true), dash);
        let axis = |value: f32| {
            if value.is_finite() {
                value.clamp(-1., 1.)
            } else {
                0.
            }
        };
        let walk = if grips[0].is_some() {
            [axis(walk_x), axis(walk_y)]
        } else {
            [0.; 2]
        };
        let turn = if grips[1].is_some() { axis(turn) } else { 0. };
        let squeeze = [left_grip, right_grip].map(|v| (0. ..=1.).contains(&v).then_some(v));
        let grapples = std::array::from_fn(|hand| XrGrappleInput {
            grip: grips[hand],
            ray: rays[hand],
            squeeze: squeeze[hand],
        });
        // A missing trigger or grip invalidates the aim ray so focus loss
        // cannot be interpreted as the deliberate launch on trigger release.
        let aim = button(1, focus).and(rays[1]);
        game.xr_move_with_grapples(head, aim, [walk[0], walk[1], turn], dt, grapples);
        Ok(())
    }

    pub(super) fn tick(
        &mut self,
        scene: &mut SceneManager,
        player: &mut XrPlayer,
        game: &mut Game,
        dt: f32,
    ) -> Result<(), String> {
        let world_head = self.head.map(|pose| game.xr_origin * pose);
        let world_grips = self
            .grips
            .map(|grip| grip.map(|pose| game.xr_origin * pose));
        let rig = (game.player.yaw, game.player.pitch);
        if let Some(head) = world_head {
            let forward = -head.z_axis.truncate();
            game.player.yaw = (-forward.x).atan2(-forward.z);
            game.player.pitch = forward.y.clamp(-1., 1.).asin();
        }
        game.tick(scene, dt, world_head, world_grips);
        (game.player.yaw, game.player.pitch) = rig;
        if let Some(head) = self.head {
            if game.is_dead() {
                self.restart(scene, player, game, head, rig.0)?;
            } else if game.court_hp() == Some(0) && game.blade_skills().restart_left == 0. {
                self.restart(scene, player, game, head, reset_yaw(head))?;
            }
        }
        game.sync_xr_grapples(scene, self.grips);
        let head = self.head.map(|pose| game.xr_origin * pose);
        crate::rim_game::web_hud::update(scene, game, head);
        // Freeze one sample for both eye draws. Tracking loss hides the effect
        // without discarding a charge or the permanent boost.
        let phase = self.blade_frame.get().phase + dt;
        self.blade_frame.set(BladeFrame {
            phase,
            skills: head.map(|_| game.blade_skills()).unwrap_or_default(),
            head: head.map(|h| h.w_axis.truncate()).unwrap_or_default(),
            held: std::array::from_fn(|i| {
                self.grips[i].is_some()
                    && player.hand(i).is_some()
                    && player.controllers[i].object_id() == Some(self.swords[i])
            }),
        });
        Ok(())
    }
}

fn pose(matrix: &[f32]) -> Option<Mat4> {
    let matrix: &[f32; 16] = matrix.try_into().ok()?;
    let pose = Mat4::from_cols_array(matrix);
    valid_pose(pose).then_some(pose)
}

fn reset_yaw(head: Mat4) -> f32 {
    let forward = -head.z_axis.truncate();
    forward.x.atan2(-forward.z)
}

fn pressed(armed: &mut bool, down: Option<bool>) -> bool {
    let pressed = *armed && down == Some(true);
    *armed = down == Some(false);
    pressed
}

fn advance_hold(held: &mut Option<f32>, down: Option<bool>, dt: f32) -> Option<f32> {
    match down {
        Some(true) => {
            if let Some(seconds) = held {
                *seconds += dt;
            }
            None
        }
        Some(false) => held.replace(0.),
        None => {
            *held = None;
            None
        }
    }
}
