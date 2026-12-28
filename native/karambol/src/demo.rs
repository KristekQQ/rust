//! The WebGPU spectator and Quest use the same search and shot simulation.
//! Keep the spectator's position and points separate from the human game.
use crate::{
    cue::Strike,
    player::{Player, STEP},
};

#[derive(Default)]
pub struct Demo {
    pub player: Player,
    fraction: f32,
}

impl Demo {
    pub fn tick(&mut self, dt: f32) -> (Option<Strike>, f32, [f32; 3]) {
        self.fraction += dt;
        let mut stroke = None;
        let mut elapsed = 0.;
        while self.fraction >= STEP {
            self.fraction -= STEP;
            elapsed += STEP;
            if let Some(shot) = self.player.step() {
                elapsed = 0.;
                stroke = Some(shot);
            }
        }
        let sounds = std::mem::take(&mut self.player.sounds);
        (stroke, elapsed, sounds)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn demo_follows_the_browser_at_headset_rates() {
        let mut reference = None;
        for hz in [72, 90, 120] {
            let mut demo = Demo::default();
            let mut strikes = 0;
            let mut heard = [false; 3];
            for _ in 0..hz * 20 {
                let (shot, _, sounds) = demo.tick(1. / hz as f32);
                strikes += u32::from(shot.is_some());
                for i in 0..3 {
                    heard[i] |= sounds[i] > 0.;
                }
            }
            let g = &demo.player.game;
            assert_eq!(strikes, g.shots);
            assert!(g.score >= 2);
            assert!(heard.into_iter().all(|v| v));
            let (shots, points) = *reference.get_or_insert((g.shots, g.score));
            assert_eq!((shots, points), (g.shots, g.score));
        }
    }
}
