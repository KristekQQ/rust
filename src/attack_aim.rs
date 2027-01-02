//! Short-horizon targeting for the hunter's existing physical sword swing.
use super::*;

const GROUND_CONTACT: f32 = 0.535 * 0.54;
const LOWER_LEGS: [usize; 4] = [5, 6, 12, 13];

impl Fighter {
    // Measure the animated arm and steel in metres. A capsule's surface
    // must enter this radius before starting a stroke.
    fn sword_origin_reach(&self, wrist: usize) -> (Vec3, f32) {
        let shoulder = 7 + 6 * wrist;
        let [upper, elbow, hand] = std::array::from_fn(|i| self.body.offsets[shoulder + i]);
        let blade = self.blades[wrist];
        (
            self.player.position + upper,
            upper.distance(elbow) + elbow.distance(hand) + blade.0.distance(blade.1),
        )
    }

    pub(super) fn cut_target(&self, g: &Anatomy, b: &Boss, wrist: usize) -> Option<usize> {
        let (origin, reach) = self.sword_origin_reach(wrist);
        // During a winch the velocity from the last few frames points
        // *through* the enemy just before the line banks away. Keep the
        // other wrist for a transfer unless the cut survives that turn.
        let taut = self.player.hooks.iter().any(Option::is_some);
        let speed = if taut { self.flight } else { self.velocity };
        let relative = speed - b.velocity;
        let bank = taut && !self.low_pivot();
        if bank && (self.circling && self.arc > 0.54 || relative.length() > 5.5) {
            return None;
        }
        let drift = if self.low_pivot() && self.hold > 0. {
            0.78
        } else {
            1.
        };

        // Search the useful centre of the swing window. Its endpoints
        // tolerate a brief crossing but are less likely to meet the edge.
        let mut best = None;
        let mut best_score = f32::INFINITY;
        for dt in [PASS_CONTACT, PASS_SECONDS * 0.50, PASS_SECONDS * 0.59] {
            let gravity = if self.coast { 4.9 * dt * dt } else { 0. };
            let predicted = origin + relative * (dt * drift) - Vec3::Y * gravity;
            if predicted.y < 0.48 || predicted.distance(g.weak) < 0.95 {
                continue;
            }

            for (slot, &(segment, radius)) in g.body.0.iter().enumerate() {
                let target = closest(predicted, segment);
                let delta = target - predicted;
                let distance = delta.length();
                let gap = distance - radius;
                if gap > reach * 0.76 {
                    continue;
                }
                if taut {
                    // A winch can redirect the body during the wind-up.
                    // Require an opening wider than a one-frame graze.
                    let near = origin + relative * (dt * 0.55);
                    let surface_gap = point_to_segment(near, segment) - radius;
                    if surface_gap > reach * if bank { 0.75 } else { 1.05 } {
                        continue;
                    }
                }
                let surface = predicted + delta * (gap.max(0.) / distance.max(1e-5));
                // The torso is itself a valid target. Penalize limbs hidden
                // behind it, without discarding exposed capsule edges.
                let hidden = slot >= 4 && !g.clear_chest(predicted, surface, 0.);
                let score = (gap - reach * 0.61).abs()
                    + 0.08 * (dt - PASS_CONTACT).abs() / PASS_CONTACT
                    + if hidden { 0.12 } else { 0. };
                if score < best_score {
                    best = Some((slot, predicted, delta.normalize_or_zero()));
                    best_score = score;
                }
            }
        }
        // The broad capsules are deliberately generous. Verify the one
        // best candidate against the actual mesh before committing a hand.
        let (slot, predicted, direction) = best?;
        if taut && self.low_pivot() && self.slot != 6 {
            let near = origin.lerp(predicted, 0.68);
            let aim = (closest(near, g.body.0[slot].0) - near).normalize_or_zero();
            self.armor.edge(&g.armor_frames, near, near + aim * reach)?;
        }
        self.armor
            .edge(&g.armor_frames, predicted, predicted + direction * reach)
            .map(|_| slot)
    }

    fn ankle_target(g: &Anatomy, origin: Vec3) -> (Vec3, f32) {
        LOWER_LEGS
            .into_iter()
            .map(|slot| {
                let (segment, radius) = g.body.0[slot];
                let nearest = closest(origin, segment);
                (nearest, nearest.distance(origin) - radius)
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .unwrap()
    }

    pub(super) fn in_sword_reach(&self, g: &Anatomy, b: &Boss, wrist: usize, seal: bool) -> bool {
        let (origin, reach) = self.sword_origin_reach(wrist);
        if seal {
            if (origin - g.weak).dot(g.rear) <= 0. {
                return false;
            }
            // The reel brakes at this offset instead of carrying the hunter
            // linearly through the seal. Test current and reeled reach.
            let goal = g.weak + g.rear * 0.353 - Vec3::Y * 0.253;
            let reeled = goal + (origin - self.player.position);
            let relative = (self.velocity - self.seal_speed) * GROUND_CONTACT;
            let predicted = origin + relative.clamp_length_max(origin.distance(reeled));
            let rear_surface = g.weak + g.rear * (0.65 * SEAL_RADIUS);
            return [origin, predicted].into_iter().any(|point| {
                (point - g.weak).dot(g.rear) > 0.
                    && point.distance(g.weak) <= reach + SEAL_RADIUS
                    && g.clear_chest(point, rear_surface, 0.)
            });
        }

        // Foot separation and the movement controller can brake the hunter
        // within the wind-up. Cap extrapolation and preserve the near limit.
        let drift = ((self.velocity - b.velocity) * GROUND_CONTACT).clamp_length_max(0.18);
        let now = Self::ankle_target(g, origin).1;
        let next = Self::ankle_target(g, origin + drift).1;
        next <= reach || now <= reach && next <= reach + 0.045
    }

    pub(super) fn aim_cut(&self, g: &Anatomy, b: &Boss) -> Option<Vec3> {
        let (wrist, phase) = self.swing?;
        let (origin, _) = self.sword_origin_reach(wrist);
        let target = if let Some(slot) = self.pass {
            let lead = ((self.velocity - b.velocity) * ((0.54 - phase).max(0.) * PASS_SECONDS))
                .clamp_length_max(0.22);
            closest(origin + lead, g.body.0[slot].0)
        } else if self.latched_seal() || self.player.position.y > 1.3 {
            g.weak
        } else {
            Self::ankle_target(g, origin).0
        };
        Some(target - origin)
    }
}
