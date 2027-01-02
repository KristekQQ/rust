//! One-shot native performance run. Only a local debug launch with a run ID
//! in the app's private files directory may move the player automatically.
use crate::measurement::{Config, Setup};
use glam::{Mat4, Vec3};
use std::time::Instant;
use webgpu_wasm::{
    frame_input::FrameInput,
    rim_game::{Game, Input},
    scene::SceneManager,
};

#[derive(Default)]
pub struct Tour {
    pub setup: Option<Setup>,
    start: Option<Instant>,
    pub phase: u64,
    pub hands: usize,
    pub lift: f32,
    desk: bool,
    centered: bool,
    left_down: bool,
    next_attack: f32,
    pub strikes: u64,
}

impl Tour {
    pub fn scripted(&self) -> bool {
        self.setup.is_some() && self.phase != 6
    }

    pub fn new() -> Self {
        let mut tour = Self::default();
        #[cfg(all(target_os = "android", feature = "android-entry"))]
        {
            let dir = ndk_glue::native_activity()
                .internal_data_path()
                .to_path_buf();
            let request = dir.join("thalassa-tour");
            if let Ok(id) = std::fs::read_to_string(&request) {
                let config = Config {
                    run_id: id.trim().to_owned(),
                    warmup_s: 3.,
                    duration_s: 25.,
                };
                if config.validate().is_ok()
                    && !dir.join(format!("{}.json", config.run_id)).exists()
                    && std::fs::remove_file(request).is_ok()
                {
                    log::info!("One-shot Thalassa run {}", config.run_id);
                    tour.setup = Some(Setup {
                        config,
                        output_dir: dir,
                    });
                }
            }
        }
        tour
    }

    pub fn prepare(
        &mut self,
        input: &mut FrameInput,
        game: &mut Game,
        scene: &mut SceneManager,
    ) -> Result<(), String> {
        let hands = input.hands.iter().flatten().count();
        if cfg!(feature = "thalassa-belfry") && input.dt > 0. && self.hands != hands {
            log::info!("Belfry controllers {hands}");
        }
        self.hands = hands;

        let Some(head) = input.head.filter(|_| input.dt > 0.) else {
            return Ok(());
        };
        if !self.centered {
            // Align forward once at spawn, keeping both real eye poses and height.
            let f = -head.z_axis.truncate();
            let yaw = f.x.atan2(-f.z);
            let rot = Mat4::from_rotation_y(yaw);
            let shift =
                game.player.position - rot.transform_vector3(head.w_axis.truncate().with_y(0.));
            game.xr_origin = Mat4::from_translation(shift) * rot;
            game.player.yaw = yaw;
            // Opt-in table replay only. Never replace a live player's grips.
            self.desk = self
                .setup
                .as_ref()
                .is_some_and(|s| s.config.run_id.starts_with("standing_"))
                && head.w_axis.y < 0.85
                && self.hands == 0;
            if self.desk {
                log::info!("Desk replay: simulated 1.65 m eye height and two sword grips; OpenXR stereo views");
            }
            self.centered = true;
            log::info!(
                "Thalassa spawn height={:.2} pitch_deg={:.1} hands={}",
                head.w_axis.y,
                f.y.clamp(-1., 1.).asin().to_degrees(),
                self.hands
            );
        }
        let pressed = input.triggers[0] && !self.left_down;
        self.left_down = input.triggers[0];
        if !self.scripted() {
            if pressed && !cfg!(feature = "thalassa-belfry") {
                game.input(
                    Input {
                        slash: Some(0),
                        ..Default::default()
                    },
                    scene,
                )?;
            }
            return Ok(());
        }
        let elapsed = self
            .start
            .get_or_insert_with(Instant::now)
            .elapsed()
            .as_secs_f32();
        let (phase, point) = match elapsed {
            ..8. => (1, None),
            ..13. => (2, Some([-1.2, 0., 40.95])),
            ..18. => (3, Some([0., 0., 28.])),
            ..23. => (4, Some([4., 0., 18.7])),
            ..28.5 => (5, Some([0., 0., -5.])),
            _ => (6, Some([0., 0., 42.])),
        };
        if self.phase != phase {
            let s = game.state();
            log::info!("Tour previous={} enter={} t={:.2} hp={} kills={} near={} guards={} hands={} height={:.2} pitch_deg={:.1}",
                self.phase,phase,elapsed,s["health"],s["kills"],s["duel"]["patrol"]["near"],s["duel"]["patrol"]["remaining"],
                self.hands,head.w_axis.y,(-head.z_axis.y).clamp(-1.,1.).asin().to_degrees());
            self.phase = phase;
            if let Some(position) = point {
                game.input(
                    Input {
                        teleport: Some(position),
                        ..Default::default()
                    },
                    scene,
                )?;
            }
            self.next_attack = elapsed + 0.55;
        }
        if self.desk && (phase == 6 || self.hands != 0 || head.w_axis.y >= 0.85) {
            self.desk = false;
            self.lift = 0.;
        }
        if self.desk {
            self.lift = 1.65 - head.w_axis.y;
            let eye = Mat4::from_translation(Vec3::Y * self.lift) * head;
            input.head = Some(eye);
            for (i, hand) in input.hands.iter_mut().enumerate() {
                let side = if i == 0 { -1. } else { 1. };
                let swing = if matches!(phase, 2 | 4) {
                    let t = (elapsed + 0.52 - self.next_attack) / 0.38;
                    if self.strikes > 0
                        && self.strikes % 2 == 1 - i as u64
                        && (0.0..1.0).contains(&t)
                    {
                        (t * std::f32::consts::PI).sin()
                    } else {
                        0.
                    }
                } else {
                    0.
                };
                *hand = Some(
                    eye * Mat4::from_translation(Vec3::new(
                        side * (0.255 - 0.18 * swing),
                        -0.225 + 0.16 * swing,
                        -0.45 - 0.15 * swing,
                    )) * Mat4::from_rotation_y(side * (-0.39 + 1.12 * swing))
                        * Mat4::from_rotation_x(0.49 - 0.52 * swing)
                        * Mat4::from_rotation_z(side * (0.2 + 0.76 * swing)),
                );
            }
        }
        input.axes = if phase == 2 && elapsed < 10.0 {
            [0., -1., 0.]
        } else {
            [0.; 3]
        };
        input.primary = false;
        input.triggers = [false; 2];
        if matches!(phase, 2 | 4) && elapsed >= self.next_attack {
            game.input(
                Input {
                    slash: Some((self.strikes % 2) as usize),
                    ..Default::default()
                },
                scene,
            )?;
            self.next_attack = elapsed + 0.52;
            self.strikes += 1;
        }
        Ok(())
    }
}
