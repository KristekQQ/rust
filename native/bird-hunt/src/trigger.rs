// Each controller must report a release after tracking is acquired.
#[derive(Clone, Copy, Default)]
pub struct Trigger {
    armed: bool,
    down: bool,
    cooldown: f32,
}

impl Trigger {
    const INTERVAL: f32 = 1. / 6.;

    pub fn sample(&mut self, down: bool, bonus: bool, dt: f32) -> bool {
        if dt <= 0. {
            *self = Self::default();
        }
        if !down {
            self.armed = true;
            self.down = false;
            self.cooldown = 0.;
            return false;
        }
        if !self.armed || dt <= 0. {
            return false;
        }
        let pressed = !self.down;
        self.down = true;
        let remaining = self.cooldown - dt;
        self.cooldown = remaining.max(0.);
        if pressed {
            self.cooldown = Self::INTERVAL;
            return true;
        }
        if bonus && remaining <= 0. {
            // Carry frame rounding between shots, but never bank shots from before pickup.
            self.cooldown = if remaining <= -dt {
                Self::INTERVAL
            } else {
                Self::INTERVAL + remaining
            };
            return true;
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn held_trigger_switches_on_pickup_and_stops_on_expiry() {
        for hz in [72, 90, 120] {
            let dt = 1. / hz as f32;
            let mut trigger = Trigger::default();
            assert!(!trigger.sample(true, true, dt));
            assert!(!trigger.sample(false, false, dt));
            assert!(trigger.sample(true, false, dt));
            for _ in 0..hz {
                assert!(!trigger.sample(true, false, dt));
            }
            let shots = (0..hz * 2)
                .filter(|_| trigger.sample(true, true, dt))
                .count();
            assert_eq!(shots, 12);
            assert!(!trigger.sample(true, false, dt));
            assert!(!trigger.sample(false, false, dt));
            assert!(trigger.sample(true, false, dt));
            assert!(!trigger.sample(true, true, 0.));
            assert!(!trigger.sample(true, true, dt));
        }
    }
}
