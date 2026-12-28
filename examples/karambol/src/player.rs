//! Deterministic lookahead. Trials and live shots use identical contact and cloth rules.
use crate::{
    cue::{Aim, Pose, Strike},
    game::{Game, R},
};
use glam::Vec2;

pub const STEP: f32 = 1. / 120.;
#[derive(Clone, Copy)]
struct Shot {
    aim: Aim,
    speed: f32,
}
impl Shot {
    fn play(self, g: &mut Game) -> bool {
        g.shoot_at(
            self.aim.dir,
            self.speed,
            self.aim.offset.y,
            self.aim.offset.x,
        )
    }
}
pub struct Player {
    pub game: Game,
    plan: Option<Shot>,
    best: Option<(f32, Shot)>,
    trials: u32,
    age: f32,
    pub pose: Option<Pose>,
    pub sounds: [f32; 3],
}
impl Default for Player {
    fn default() -> Self {
        Self {
            game: Game::default(),
            plan: None,
            best: None,
            trials: 0,
            age: 0.,
            pose: None,
            sounds: [0.; 3],
        }
    }
}
impl Player {
    fn candidate(&self, n: u32) -> Shot {
        // Sample both first balls by impact parameter, not global angle.
        let to = self.game.pos[1 + (n % 2) as usize] - self.game.pos[0];
        let k = n / 2;
        let cut = (((k * 43 + 17) % 101) as f32 - 50.) / 51.;
        let angle = (cut * 2. * R / to.length()).clamp(-0.997, 0.997).asin();
        let dir = Vec2::from_angle(angle).rotate(to.normalize());
        let speed = [1.6, 2.1, 2.65, 1.9, 3.05][(k % 5) as usize];
        let offset = [
            Vec2::ZERO,
            Vec2::new(0., 0.27),
            Vec2::new(0., -0.31),
            Vec2::new(0.35, 0.14),
            Vec2::new(-0.35, 0.14),
            Vec2::ZERO,
            Vec2::new(0., 0.46),
        ][(k % 7) as usize]
            * R;
        Shot {
            aim: Aim {
                dir,
                offset,
                elevation: 0.,
            },
            speed,
        }
    }
    fn trial(&self, shot: Shot) -> f32 {
        let mut sim = Game {
            pos: self.game.pos,
            ..Game::default()
        };
        shot.play(&mut sim);
        let mut miss = 4.0_f32;
        let mut rails = 0;
        for i in 0..420 {
            sim.tick(STEP);
            if sim.impacts[1] > 0.1 {
                rails += 1;
            }
            if sim.hits == 3 {
                // Prefer a quick carom, occasionally favour a bank.
                let bonus = if rails > 0 && self.game.shots % 3 == 2 {
                    1.6
                } else {
                    0.
                };
                return 10. + bonus - i as f32 * STEP - 0.24 * shot.speed;
            }
            if sim.hits != 0 {
                let other = if sim.hits == 1 { 2 } else { 1 };
                miss = miss.min(sim.pos[0].distance(sim.pos[other]));
            }
            if !sim.moving() {
                break;
            }
        }
        -miss
    }
    fn plan(&mut self) {
        if self.game.shots == 0 {
            self.plan = Some(Shot {
                aim: Aim {
                    dir: Vec2::NEG_Y,
                    elevation: 0.,
                    offset: Vec2::ZERO,
                },
                speed: 2.4,
            });
            return;
        }
        // Spread the search over frames while the shooter addresses the ball.
        for _ in 0..3 {
            let shot = self.candidate(self.trials);
            self.trials += 1;
            let value = self.trial(shot);
            if self.best.is_none_or(|(v, _)| value > v) {
                self.best = Some((value, shot));
            }
        }
        if let Some((score, shot)) = self.best {
            if (self.trials >= 90 && score > 0.) || self.trials >= 360 {
                self.plan = Some(shot);
            }
        }
    }
    #[cfg(target_arch = "wasm32")]
    pub fn addressing(&self) -> bool {
        self.plan.is_some()
    }
    pub fn step(&mut self) -> Option<Strike> {
        if self.game.moving() {
            self.game.tick(STEP);
            for i in 0..2 {
                self.sounds[i + 1] = self.sounds[i + 1].max(self.game.impacts[i]);
            }
            return None;
        }
        if self.plan.is_none() {
            self.plan();
        }
        let shot = self.plan.or(self.best.map(|(_, s)| s))?;
        let mut aim = shot.aim;
        if self.plan.is_some() {
            self.age += STEP;
        }
        let t = self.age;
        let stroke_time = 0.25 / shot.speed;
        let windup = ((t - 0.78) / 0.52).clamp(0., 1.);
        let push = ((t - 1.30) / stroke_time).clamp(0., 1.);
        let back = 0.13 * windup * windup * (3. - 2. * windup);
        let travel = -back + 0.175 * push * push;
        aim.dir = Vec2::from_angle(0.105 * (1. - t / 0.75).max(0.).powi(2)).rotate(aim.dir);
        self.pose = Some(Pose {
            aim,
            tip: aim.tip(travel),
        });
        if push >= 1. && shot.play(&mut self.game) {
            self.sounds[0] = shot.speed;
            self.plan = None;
            self.best = None;
            self.trials = 0;
            self.pose = None;
            self.age = 0.;
            return Some(Strike {
                aim,
                speed: shot.speed,
                remaining: 0.,
            });
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn plays_from_rest_without_repositioning() {
        let mut p = Player::default();
        for _ in 0..120 * 180 {
            let before = p.game.pos;
            if p.step().is_some() {
                assert_eq!(before, p.game.pos);
                eprintln!("shot {} points {}", p.game.shots, p.game.score);
                if p.game.shots == 9 {
                    break;
                }
            }
        }
        assert_eq!(p.game.shots, 9);
        assert!(p.game.score >= 6);
    }
}
