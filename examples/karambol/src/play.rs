use crate::{
    anchor::Anchor,
    cue::{Cue, Pose, SpinControl},
    game::Game,
    live::{Frame, Live},
    navigation::Navigation,
    table::{self, Gloves, Hint, Table},
};
use glam::{Mat4, Vec2, Vec3};
use webgpu_wasm::scene::SceneManager;

struct Input {
    squeeze: [f32; 2],
    triggers: [bool; 2],
    axes: [f32; 3],
    primary: bool,
    help: bool,
    optical: bool,
}

impl Input {
    fn read(controls: &[f32]) -> Option<Self> {
        let &[left, right, bridge, stroke, x, y, turn, primary, help, optical] =
            controls.first_chunk::<10>()?;
        if !controls[..10].iter().all(|v| v.is_finite()) {
            return None;
        }
        let optical = optical > 0.5;
        Some(Self {
            squeeze: [left, right],
            triggers: [!optical && bridge > 0.5, !optical && stroke > 0.5],
            axes: if optical { [0.; 3] } else { [x, y, turn] },
            primary: !optical && primary > 0.5,
            help: !optical && help > 0.5,
            optical,
        })
    }
}

pub struct Play {
    pub game: Game,
    anchor: Anchor,
    tentative_floor: Mat4,
    navigation: Navigation,
    live: Live,
    cue: Cue,
    spin: SpinControl,
    optical: bool,
    direct_ready: bool,
    guided_bridge: bool,
    reset_time: Option<f32>,
    help_down: bool,
}

impl Play {
    pub fn new() -> Result<Self, String> {
        Ok(Self {
            game: Game::default(),
            anchor: Anchor::default(),
            tentative_floor: Mat4::IDENTITY,
            navigation: Navigation::new()?,
            live: Live::default(),
            cue: Cue::default(),
            spin: SpinControl::default(),
            optical: false,
            direct_ready: false,
            guided_bridge: false,
            reset_time: None,
            help_down: true,
        })
    }

    pub fn reference(&self) -> Mat4 {
        self.navigation.origin() * self.anchor.floor.unwrap_or(self.tentative_floor)
    }

    pub fn recenter(&mut self) {
        self.anchor = Anchor::default();
        self.tentative_floor = Mat4::IDENTITY;
        self.navigation.reset();
        self.cancel_input();
    }

    fn cancel_input(&mut self) {
        self.live = Live::default();
        self.direct_ready = false;
        self.cue.reset();
        self.guided_bridge = false;
        self.spin = SpinControl::default();
        self.navigation.cancel();
        self.reset_time = None;
        self.help_down = true;
    }

    pub fn interrupt(&mut self, sc: &mut SceneManager, table: &mut Table, gloves: &mut Gloves) {
        self.anchor.interrupt();
        self.cancel_input();
        table.hide_cue(sc);
        gloves.hide(sc);
    }

    fn update_floor(&mut self, head: Mat4, dt: f32) -> bool {
        if self.anchor.floor.is_none() {
            // Centre the table immediately while Anchor waits for a stable
            // upright headset. Keep the tracking origin's measured eye height.
            let forward = head.z_axis.truncate();
            let right = head.x_axis.truncate();
            let yaw = if forward.x.hypot(forward.z) > 0.1 {
                forward.x.atan2(forward.z)
            } else {
                (-right.z).atan2(right.x)
            };
            let horizontal = Vec3::new(head.w_axis.x, 0., head.w_axis.z);
            self.tentative_floor = Mat4::from_translation(Vec3::Z * 0.12)
                * Mat4::from_rotation_y(-yaw)
                * Mat4::from_translation(-horizontal);
        }
        self.anchor.observe(head, dt).is_some()
    }

    fn reset_button(&mut self, pressed: bool, dt: f32) -> bool {
        if !pressed {
            self.reset_time = Some(0.);
        } else if let Some(elapsed) = &mut self.reset_time {
            *elapsed += dt;
            if *elapsed >= 1.2 {
                self.reset_time = None;
                return true;
            }
        }
        false
    }

    #[allow(clippy::too_many_arguments)]
    pub fn step(
        &mut self,
        sc: &mut SceneManager,
        table: &mut Table,
        gloves: &mut Gloves,
        dt: f32,
        head: Mat4,
        grips: [Option<Mat4>; 2],
        rays: [Option<Mat4>; 2],
        controls: &[f32],
        fingers: &[f32],
    ) -> [f32; 3] {
        let Some(input) =
            Input::read(controls).filter(|_| head.is_finite() && dt > 0. && dt <= 0.05)
        else {
            self.interrupt(sc, table, gloves);
            return [0.; 3];
        };

        if input.optical != self.optical {
            self.cancel_input();
            self.optical = input.optical;
        }
        table.board.hands = input.optical;
        if input.help && !self.help_down {
            table.board.open = !table.board.open;
        }
        self.help_down = input.help;

        let anchored = self.update_floor(head, dt);
        if self.reset_button(input.primary, dt) {
            self.game = Game::default();
            self.live.release();
            self.direct_ready = false;
            table.hide_cue(sc);
            table.mode(sc, false);
        }

        self.live.squeeze(input.squeeze);
        let side_grip = self.live.grips.iter().any(|&pressed| pressed);
        let [bridge, stroke] = if side_grip {
            [false; 2]
        } else {
            input.triggers
        };
        let before_walk = self.navigation.origin();
        let blocked = input.primary || bridge || stroke;
        if anchored
            && self
                .navigation
                .step(self.anchor.floor.unwrap() * head, input.axes, blocked, dt)
        {
            self.cue.reset();
        }

        self.live.relocate(before_walk, self.navigation.origin());
        let reference = self.reference();
        table.board.viewer((reference * head).w_axis.truncate());
        let local = |pose: Option<Mat4>| pose.filter(Mat4::is_finite).map(|p| reference * p);
        let hands = grips.map(local);
        let complete = hands.iter().all(Option::is_some);
        let both = self.live.grips == [true; 2];
        if !anchored || !complete || input.primary {
            self.direct_ready = false;
        } else if !both {
            self.direct_ready = true;
        }
        let direct = both && self.direct_ready;
        if !direct {
            self.live.release();
        }

        let white = table::world(self.game.pos[0]);
        let rolling = self.game.moving();
        let english = self
            .spin
            .read(bridge, Vec2::new(input.axes[0], -input.axes[1]));
        let mut frame = None;
        let (pose, shot) = if direct {
            self.cue.reset();
            let positions = hands.map(|p| p.map(|m| m.w_axis.truncate()));
            let (held, shot) = self.live.sample(dt, positions, white, rolling);
            frame = held;
            (
                held.and_then(|f| {
                    f.target.map(|aim| Pose {
                        aim,
                        tip: f.tip - white,
                    })
                }),
                shot,
            )
        } else if !anchored
            || rolling
            || input.optical
            || side_grip
            || input.primary
            || ((bridge || self.guided_bridge) && hands[0].is_none())
        {
            self.cue.reset();
            (None, None)
        } else {
            let locked = self.cue.locked();
            let result = self.cue.sample(
                dt,
                hands[1],
                local(rays[1]),
                hands[0].filter(|_| bridge),
                stroke,
                english,
                false,
                input.axes[2],
            );
            if !locked && self.cue.locked() {
                self.guided_bridge = bridge;
            }
            (result.0.filter(|_| bridge || stroke), result.1)
        };
        self.guided_bridge &= self.cue.locked();

        let mut physics_dt = dt;
        let mut tip_sound = 0.;
        if let Some(shot) = shot {
            if shot.apply(&mut self.game) {
                if frame.is_none() {
                    table.strike(self.game.pos[0], &shot);
                }
                physics_dt = shot.remaining;
                tip_sound = shot.speed;
            }
        }

        let locked = self.cue.locked();
        if locked || frame.is_some() || input.optical {
            table.board.open = false;
        }
        table.board.angle = self.cue.trim_degrees();
        table.board.idle = if let Some(frame) = frame {
            live_hint(frame)
        } else if both && (!self.direct_ready || self.live.interrupted) {
            Hint::LetGo
        } else if both || (bridge && hands[0].is_none()) {
            Hint::PlaceBridge
        } else if input.optical {
            if self.live.grips[1] {
                Hint::PinchBridge
            } else {
                Hint::Grab
            }
        } else if side_grip {
            if self.live.grips[1] {
                Hint::TakeLeft
            } else {
                Hint::TakeRight
            }
        } else if self.reset_time.is_some_and(|t| t > 0.28) {
            Hint::Reset
        } else if self.cue.drawn() {
            Hint::Push
        } else if locked {
            Hint::Draw
        } else if stroke {
            Hint::Release
        } else if bridge {
            pose.map_or(Hint::PlaceBridge, |p| {
                if p.aim.scoop() {
                    Hint::Scoop
                } else if p.aim.steep() {
                    Hint::Jump
                } else {
                    Hint::Bridge
                }
            })
        } else if hands[1].is_none() {
            Hint::Controller
        } else {
            Hint::Aim
        };

        self.game.tick(physics_dt);
        table.update(
            sc,
            &self.game,
            physics_dt,
            pose,
            locked || frame.is_some(),
            false,
        );
        if let Some(f) = frame {
            table.hold(sc, f);
        }
        let joints = input.optical.then(|| {
            std::array::from_fn(|i| {
                let data = fingers.get(i * 75..i * 75 + 75)?;
                let mut points = [None; 26];
                for (slot, xyz) in points[1..].iter_mut().zip(data.chunks_exact(3)) {
                    let v = Vec3::from_slice(xyz);
                    *slot = v.is_finite().then(|| reference.transform_point3(v));
                }
                points[0] = hands[i].map(|m| m.w_axis.truncate());
                points.iter().any(Option::is_some).then_some(points)
            })
        });
        gloves.tracked(
            sc,
            reference * head,
            hands,
            joints.as_ref(),
            frame.map(|f| f.axis),
        );
        [tip_sound, self.game.impacts[0], self.game.impacts[1]]
    }
}

fn live_hint(frame: Frame) -> Hint {
    if frame.spent {
        Hint::LetGo
    } else if frame.target.is_none() {
        Hint::OffLine
    } else if frame.drawn {
        Hint::HandPush
    } else {
        Hint::Live
    }
}
