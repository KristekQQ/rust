//! Contact planning in the arena frame, before the rig's existing two-bone IK.
//! Advance exactly once per accepted simulation tick. Rendering and hit queries
//! can then sample the same pose any number of times without advancing a step.
use super::{flat, smooth, turn, Boss, Key, Phase, Quat, Vec3, Weapon, H, PI};

// Authored metres to arena metres. Import units cancel between Rig::pose and Boss::scale.
const SCALE: f32 = 3.36;

#[derive(Clone, Copy)]
struct Plant {
    point: Vec3,
    yaw: f32,
}

impl Plant {
    fn world(local: [f32; 4], pos: Vec3, yaw: f32, flip: f32) -> Self {
        let [x, y, z, angle] = local;
        Self {
            point: pos + Quat::from_rotation_y(yaw) * Vec3::new(x * flip, y, z) * SCALE,
            yaw: yaw + angle.to_radians() * flip,
        }
    }

    fn local(self, pos: Vec3, yaw: f32, flip: f32) -> [f32; 4] {
        let p = Quat::from_rotation_y(-yaw) * (self.point - pos) / SCALE;
        [
            p.x * flip,
            p.y,
            p.z,
            turn(0., self.yaw - yaw, PI).to_degrees() * flip,
        ]
    }
}

struct Step {
    leg: usize,
    from: Plant,
    phase: f32,
    duration: f32,
    lift: f32,
    goal: Plant,
}

pub(super) struct Footwork {
    feet: [Plant; 2],
    step: Option<Step>,
    last_leg: Option<usize>,
    pos: Vec3,
    yaw: f32,
    weight: f32,
    twist: f32,
    look: f32,
    turn_rate: f32,
    exit: Option<(Key, usize)>,
}

impl Boss {
    pub(super) fn advance_footwork(&mut self) {
        let a = &self.actions[self.index].pose;
        if self.phase != Phase::Pursue {
            // A hand counter owns its own entry pose. Never blend a walking
            // correction into an active weapon, stomp or subsequent round.
            if matches!(self.phase, Phase::Throw(_)) || self.time >= self.entry_duration() {
                self.walk = None;
            }
            return;
        }
        let guard = &a.clip.keys[0];
        let flip = a.rig.flip;
        let home = [guard.left, guard.right];
        let pos = self.pos;
        let yaw = self.yaw;
        let rest = home.map(|foot| Plant::world(foot, pos, yaw, flip));
        let walk = self.walk.get_or_insert(Footwork {
            feet: rest,
            step: None,
            last_leg: None,
            pos,
            yaw,
            weight: 0.,
            twist: 0.,
            look: 0.,
            turn_rate: 0.,
            exit: None,
        });
        let velocity = flat(pos - walk.pos) / H;
        let omega = turn(0., yaw - walk.yaw, PI) / H;
        walk.pos = pos;
        walk.yaw = yaw;
        let pace = (velocity.length() / 2.15).min(1.);
        let pivot = (omega.abs() / 2.12).min(1.);
        // Prefer the trailing foot. When rotating, open the outside leg first
        // and alternate, so the ankles never turn like a single rigid base.
        if walk.step.is_none() {
            let error = std::array::from_fn::<_, 2, _>(|i| {
                let d = flat(rest[i].point - walk.feet[i].point);
                d.length()
                    .max(turn(0., rest[i].yaw - walk.feet[i].yaw, PI).abs() * 0.8)
            });
            let moving = pace.max(pivot) > 0.13;
            if error[0].max(error[1]) > if moving { 0.075 } else { 0.165 } {
                let lead = if pivot > pace {
                    usize::from(omega * flip > 0.)
                } else {
                    usize::from(velocity.dot(rest[1].point - rest[0].point) > 0.)
                };
                let leg = match walk.last_leg {
                    Some(i) if error[1 - i] > 0.06 => 1 - i,
                    None if moving => lead,
                    _ => usize::from(error[1] > error[0]),
                };
                let (seconds, height) = match a.rig.weapon {
                    Weapon::Tachi => (0.36, 0.075),
                    Weapon::Staff => (0.395, 0.067),
                    Weapon::Sword => (0.395, 0.084),
                    _ => (0.435, 0.092),
                };
                walk.step = Some(Step {
                    leg,
                    from: walk.feet[leg],
                    goal: rest[leg],
                    phase: 0.,
                    duration: seconds - pivot * 0.092,
                    lift: height * (0.45 + 0.55 * pace.max(pivot * 0.64)),
                });
            }
        }
        let mut shift = 0.;
        let mut rotation = 0.;
        if let Some(step) = &mut walk.step {
            let i = step.leg;
            step.phase = (step.phase + H / step.duration).min(1.);
            let u = step.phase;
            let load = 4. * u * (1. - u);
            let side = if i == 0 { -1. } else { 1. };
            let mut landing = home[i];
            landing[2] *= 1. - pace * 0.63;
            let lead = step.duration * (1. - u + 0.38);
            let future = Plant::world(landing, pos + velocity * lead, yaw + omega * lead, flip);
            // Lock in the landing point near touchdown. A sudden change of
            // heading or collision must not whip the free ankle sideways.
            let adapt = 0.32 * smooth((1. - u) / 0.34);
            let goal = &mut step.goal;
            goal.point = goal.point.lerp(future.point, adapt);
            goal.yaw += turn(0., future.yaw - goal.yaw, PI) * adapt;
            let foot = &mut walk.feet[i];
            let t = smooth(u);
            foot.point = step.from.point.lerp(goal.point, t);
            foot.point.y += step.lift * SCALE * load * load;
            foot.yaw = step.from.yaw + turn(0., goal.yaw - step.from.yaw, PI) * t;
            shift = -side * load;
            rotation = side * (2. * t - 1.) * pace;
            if u >= 1. {
                walk.last_leg = Some(i);
                walk.step = None;
            }
        }
        // The pelvis settles over the support before the shoulders unwind.
        walk.weight += (shift - walk.weight) * 0.24;
        walk.twist += (rotation - walk.twist) * 0.15;
        // The gaze finds the target while the pelvis is still transferring
        // weight. Drive lag from accepted rotation even on a stationary pivot.
        let rate = omega.clamp(-2.12, 2.12) * flip;
        walk.turn_rate += (rate - walk.turn_rate) * 0.13;
        walk.look += (rate - walk.look) * 0.34;
    }

    fn entry_duration(&self) -> f32 {
        if self.phase == Phase::Strike {
            let c = &self.actions[self.index].pose.clip;
            (c.strikes[0].start - H).min(0.35)
        } else {
            0.32
        }
    }

    pub(super) fn leave_walk(&mut self, now: f32, strike: Option<usize>) {
        if self.walk.is_none() {
            return;
        }
        let last = self.base_key(now, 0.);
        let lead = if let Some(i) = strike {
            self.actions[i]
                .pose
                .clip
                .keys
                .iter()
                .skip(1)
                .find_map(|k| {
                    (k.left[1] != k.right[1]).then_some(usize::from(k.right[1] > k.left[1]))
                })
                .unwrap_or(0)
        } else {
            usize::from(self.step_side > 0.)
        };
        if let Some(walk) = &mut self.walk {
            walk.exit = Some((last, lead));
        }
    }

    pub(super) fn apply_footwork(&self, k: &mut Key) {
        let Some(walk) = &self.walk else { return };
        let rig = &self.actions[self.index].pose.rig;
        let feet = walk.feet.map(|p| p.local(self.pos, self.yaw, rig.flip));
        if self.phase == Phase::Pursue {
            [k.left, k.right] = feet;
            k.hip[0] += 0.046 * walk.weight;
            k.hip[1] -= 0.026 * walk.weight.abs();
            k.hip[3] -= 5. * walk.twist + 3.8 * walk.turn_rate;
            k.torso[1] += 6. * walk.twist + 3. * walk.turn_rate;
            k.torso[2] -= 3.1 * walk.weight;
            k.torso[3] += 9. * walk.look;
            k.grip[1] += 0.012 * walk.weight;
            k.axis[0] -= 3. * walk.turn_rate;
            return;
        }
        let Some((last, lead)) = walk.exit else {
            return;
        };
        if !matches!(self.phase, Phase::Strike | Phase::Stomp) {
            return;
        }
        let u = self.time / self.entry_duration().max(H);
        if u >= 1. {
            return;
        }
        let authored = [k.left, k.right];
        super::blend_entry(k, last, u / 0.65);
        // A step may be interrupted on either leg. When the lifted foot
        // must lead the attack, plant it briefly before lifting it again.
        // Otherwise the support foot can leave for its recovery step while
        // the attacking knee is already up.
        let keys = &self.actions[self.index].pose.clip.keys;
        let guard = [keys[0].left, keys[0].right];
        let first = walk.step.as_ref().map_or(1 - lead, |s| s.leg);
        let reset = first == lead;
        let mid = if reset { 0.31 } else { 0.5 };
        let finish = if reset { 0.64 } else { 1. };
        for (i, p) in [&mut k.left, &mut k.right].into_iter().enumerate() {
            let t = if i == first {
                u / mid
            } else {
                (u - mid) / (finish - mid)
            };
            let f = smooth(t);
            let a = feet[i];
            let mut b = authored[i];
            if reset && i == first {
                let resume = smooth((u - finish) / (1. - finish));
                b = std::array::from_fn(|j| guard[i][j] + (b[j] - guard[i][j]) * resume);
            }
            *p = std::array::from_fn(|j| a[j] + (b[j] - a[j]) * f);
            let travel = (a[0] - b[0])
                .hypot(a[2] - b[2])
                .max((a[3] - b[3]).abs() * 0.002);
            p[1] += (travel * 0.36).min(0.065) * 4. * f * (1. - f);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::*;

    #[test]
    fn boss_footwork_in_motion() {
        for weapon in ["tachi", "sword", "axe", "staff"] {
            let mut scene = SceneManager::default();
            let setup = super::super::tests::setup(&mut scene, weapon, true, 17);
            let mut duel = Duel::bind(&mut scene, setup).unwrap();
            let mut feet = duel.boss.geom(duel.boss.key(0., 0.)).feet;
            let mut pursuing = false;
            let mut planted = [false; 2];
            let mut drift = 0_f32;
            let mut worst = 0_f32;
            let mut moving = 0;
            let mut steps = 0;
            let mut entry = 0_f32;
            let mut entries = 0;
            for _ in 0..90 * 60 {
                duel.tick(&mut scene);
                if duel.over > 0. {
                    break;
                }
                let b = &duel.boss;
                let key = b.key(duel.time, 0.);
                let g = b.geom(key);
                let walk = b.phase == Phase::Pursue;
                let contact = [key.left[1] < 0.00001, key.right[1] < 0.00001];
                if pursuing && !walk {
                    entries += 1;
                }
                for i in 0..2 {
                    let dist = flat(g.feet[i] - feet[i]).length();
                    if pursuing && walk {
                        if planted[i] && contact[i] {
                            drift += dist;
                            worst = worst.max(dist);
                            moving += 1;
                        }
                        if !planted[i] && contact[i] {
                            steps += 1;
                        }
                    } else if pursuing && !walk {
                        entry = entry.max(g.feet[i].distance(feet[i]));
                    }
                }
                feet = g.feet;
                planted = contact;
                pursuing = walk;
            }
            eprintln!("stance {weapon}: contacts={moving} slides={drift:.5}m peak={worst:.5}m step_count={steps} entry={entry:.4}m");
            assert!(moving > 90 && steps > 2 && entries > 1, "{weapon}");
            assert!(worst < 0.001 && drift < 0.01, "{weapon} support drift");
            assert!(entry < 0.08, "{weapon} snapped on entry by {entry} m");
        }
    }

    #[test]
    fn pivot_steps_with_one_sole_planted_and_settles_after_stop() {
        let mut scene = SceneManager::default();
        let data = super::super::tests::setup(&mut scene, "tachi", true, 17);
        let mut duel = Duel::bind(&mut scene, data).unwrap();
        let b = &mut duel.boss;
        let mut last = b.geom(b.key(0., 0.)).feet;
        let mut lifted = [0; 2];
        for i in 0..360 {
            if i < 180 {
                b.yaw = (b.yaw + H * 2.12 + PI).rem_euclid(TAU) - PI;
            }
            b.advance_footwork();
            let k = b.key(i as f32 * H, 0.);
            let feet = b.geom(k).feet;
            assert!(k.left[1].min(k.right[1]) < 0.00001);
            let d = [last[0].distance(feet[0]), last[1].distance(feet[1])];
            assert!(d[0].min(d[1]) < 0.001, "lost the support at tick {i}");
            if i >= 300 {
                assert!(d[0].max(d[1]) < 0.001, "stepping after stop");
            }
            for (j, f) in [k.left, k.right].iter().enumerate() {
                if f[1] > 0.02 {
                    lifted[j] += 1;
                }
            }
            last = feet;
        }
        assert!(lifted.into_iter().all(|n| n > 20));
        duel.reset(&mut scene);
        let walk = duel.boss.walk.as_ref().unwrap();
        assert!(walk.step.is_none() && walk.last_leg.is_none());
        assert_eq!((walk.pos, walk.yaw), (duel.boss.pos, duel.boss.yaw));
    }

    #[test]
    fn both_entry_legs_keep_support_until_the_attack_takes_over() {
        let mut scene = SceneManager::default();
        let data = super::super::tests::setup(&mut scene, "tachi", true, 17);
        let mut duel = Duel::bind(&mut scene, data).unwrap();
        for direction in [-1., 1.] {
            for stomp in [-1., 0., 1.] {
                duel.reset(&mut scene);
                let b = &mut duel.boss;
                for _ in 0..15 {
                    b.yaw += direction * H * 2.12;
                    b.advance_footwork();
                }
                let leg = b.walk.as_ref().unwrap().step.as_ref().unwrap().leg;
                assert_eq!(leg, usize::from(direction > 0.));
                if stomp == 0. {
                    let i = b.actions.iter().position(|a| a.id == "tachi-1").unwrap();
                    b.leave_walk(15. * H, Some(i));
                    b.select_action(i);
                    b.phase = Phase::Strike;
                } else {
                    b.step_side = stomp;
                    b.leave_walk(15. * H, None);
                    b.phase = Phase::Stomp;
                }
                for i in 0..=32 {
                    b.time = i as f32 * H;
                    b.advance_footwork();
                    let k = b.key(15. * H + b.time, 0.);
                    assert!(
                        k.left[1].min(k.right[1]) < 0.00001,
                        "both airborne at {} with leg {leg} and stomp {stomp}",
                        b.time
                    );
                    if b.phase == Phase::Strike
                        && b.time >= b.actions[b.index].pose.clip.strikes[0].start
                    {
                        let authored = b.actions[b.index].pose.clip.at(b.time);
                        assert_eq!(
                            (k.left, k.right, k.grip, k.axis),
                            (authored.left, authored.right, authored.grip, authored.axis)
                        );
                    }
                }
                assert!(b.walk.is_none());
            }
        }
    }

    #[test]
    fn petal_pushes_off_before_flight_and_absorbs_impact() {
        let mut scene = SceneManager::default();
        let data = super::super::tests::setup(&mut scene, "tachi", true, 17);
        let mut duel = Duel::bind(&mut scene, data).unwrap();
        let b = &mut duel.boss;
        b.index = b.actions.iter().position(|a| a.id == "petal").unwrap();
        let c = &b.actions[b.index].pose.clip;
        let [up, land, _] = c.flight.unwrap();
        let pose = |t| b.geom(c.at(t));
        let takeoff = pose(up);
        let landing = pose(land);
        assert!(takeoff.hip.y - pose(up - 0.13).hip.y > 0.65);
        assert!(takeoff.feet[1].y - takeoff.feet[0].y > 0.45);
        assert!(landing.feet[0].y - landing.feet[1].y > 0.1);
        assert!(landing.hip.y - pose(c.strikes[0].at).hip.y > 0.45);
        assert!(pose(land + 0.59).hip.y > pose(land + 0.25).hip.y + 0.24);
    }
}
