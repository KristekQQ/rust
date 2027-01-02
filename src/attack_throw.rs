//! A committed counter. The solver drives both the visible left arm and its
//! contact capsule. Only the rig's right hand keeps the weapon during the cast.
use super::*;

const REACH: f32 = 0.46;
const CLOSE: f32 = 0.62;
const RELEASE: f32 = 1.30;
const SHOVE_FROM: f32 = 0.43;
const SHOVE_UNTIL: f32 = 0.68;
const COVER_FROM: f32 = 0.51;
const COVER_UNTIL: f32 = 0.88;
pub(super) const DAMAGE: u32 = 34;
pub(super) const SHOVE_DAMAGE: u32 = 24;
const CHEST: Vec3 = Vec3::new(0., 0.215, 0.);

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Counter {
    Throw,
    Shove,
    Cover,
}

#[derive(Clone, Copy, PartialEq)]
pub(super) struct Throw {
    pub target: usize,
    pub(super) kind: Counter,
    // Frozen in shoulder space before the reach. No homing after commitment.
    clasp: Vec3,
    pub(super) caught: Option<(f32, Vec3)>,
    pub(super) shoved: bool,
    pub(super) landed: bool,
}

impl Throw {
    pub(super) fn attempt(g: &Anatomy, target: usize, f: &Fighter) -> Option<Self> {
        if f.vitals.hp == 0 || f.hold <= 0. || f.dash.is_some() {
            return None;
        }
        Self::aimed(g, target, f.player.position + CHEST)
    }

    pub(super) fn aimed(g: &Anatomy, target: usize, chest: Vec3) -> Option<Self> {
        let delta = chest - g.weak;
        if delta.length_squared() > 1.38 * 1.38 || delta.dot(g.rear) <= 0. {
            return None;
        }
        let clasp = g.shell.rotation.inverse() * (g.weak + g.rear * 0.48 - g.anchor[0]);
        Some(Self {
            target,
            kind: Counter::Throw,
            clasp,
            caught: None,
            shoved: false,
            landed: false,
        })
    }

    pub(super) fn end(self) -> f32 {
        match self.kind {
            Counter::Shove => 1.10,
            Counter::Cover => 1.24,
            Counter::Throw if self.caught() => 2.22,
            Counter::Throw => 1.16,
        }
    }

    pub(super) fn action(self, t: f32) -> &'static str {
        match self.kind {
            Counter::Shove => return "shove",
            Counter::Cover => return "cover",
            Counter::Throw => {}
        }
        if self.caught() {
            if self.landed {
                "ground-hit"
            } else if t < RELEASE {
                "grab"
            } else {
                "throw"
            }
        } else if t <= CLOSE {
            "reach"
        } else {
            "miss"
        }
    }

    pub(super) fn active(self, t: f32) -> bool {
        match self.kind {
            Counter::Throw => !self.caught() && (REACH - 0.095..=CLOSE).contains(&t),
            Counter::Shove => !self.shoved && (SHOVE_FROM..=SHOVE_UNTIL).contains(&t),
            Counter::Cover => self.covers(t),
        }
    }

    pub(super) fn covers(self, t: f32) -> bool {
        self.kind == Counter::Cover && (COVER_FROM..=COVER_UNTIL).contains(&t)
    }

    pub(super) fn pose(self, key: &mut Key, t: f32, death: f32) {
        // Peel off the hilt, sweep outside the ear and close on the collar.
        // The hand passes the release point at speed, then folds back to guard.
        let side = Vec3::new(-1.28, 0.56, 0.51);
        let over = Vec3::new(-0.74, 1.36, -0.79);
        let caught = self.caught();
        let drive = if caught {
            smooth((t - 1.04) / 0.43)
        } else if self.kind == Counter::Shove {
            0.30 * smooth((t - SHOVE_FROM) / 0.16)
        } else {
            0.
        };
        let load = if caught {
            smooth((t - 0.68) / 0.36)
        } else {
            0.
        };
        let mut wrist = side
            .lerp(over, smooth((t - 0.13) / 0.17))
            .lerp(self.clasp, smooth((t - 0.30) / (REACH - 0.30)));
        let back = self.end() - t;
        match self.kind {
            Counter::Throw if caught => {
                // Keep the fist shut at the collar, lift wide of the head,
                // then accelerate through release on a single descending arc.
                let u = smooth((t - 0.68) / 0.84);
                let high = Vec3::new(-1.76, 2.02, -1.08);
                let forward = Vec3::new(-0.88, 1.89, 2.40);
                let down = Vec3::new(-0.30, -1.18, 1.56);
                let mid = high.lerp(forward, u);
                wrist = wrist
                    .lerp(high, u)
                    .lerp(mid, u)
                    .lerp(mid.lerp(forward.lerp(down, u), u), u)
                    .lerp(side, smooth((t - 1.56) / 0.48));
            }
            Counter::Throw => {
                // Retract over the ear after missing the grab.
                wrist = wrist
                    .lerp(over, smooth((t - CLOSE) / 0.18))
                    .lerp(side, smooth((t - 0.80) / 0.19));
            }
            Counter::Shove => {
                let press = self.clasp + Vec3::new(0., -0.22, -0.61);
                wrist = wrist
                    .lerp(press, smooth((t - SHOVE_FROM) / 0.16))
                    .lerp(over, smooth((t - SHOVE_UNTIL) / 0.15))
                    .lerp(side, smooth((t - 0.82) / 0.18));
            }
            Counter::Cover => {
                let shield = self.clasp + Vec3::new(0., 0.04, 0.28);
                wrist = wrist
                    .lerp(shield, smooth((t - REACH) / 0.10))
                    .lerp(over, smooth((t - COVER_UNTIL) / 0.14))
                    .lerp(side, smooth((t - 1.01) / 0.15));
            }
        }
        let weight = smooth(t / 0.17) * smooth(back / 0.19) * (1. - death);
        key.free_hand = Some((wrist / 3.36, weight));
        let turn = smooth(t / REACH) * smooth(back / 0.49) * (1. - death);
        key.hip[0] += (0.023 - 0.079 * drive) * turn;
        key.hip[1] -= (0.035 - 0.03 * load + 0.065 * drive) * turn;
        key.hip[3] += (5. - 17. * drive) * turn;
        key.torso[0] += (-5. - 6. * load + 21. * drive) * turn;
        let unwind = if caught { 22. } else { 40. };
        key.torso[1] += (8. + 10. * load - unwind * drive) * turn;
        key.torso[2] += (-9. + 23. * drive) * turn;
        key.torso[3] -= 29. * turn;
        key.grip[0] += 0.17 * weight;
        key.grip[1] -= 0.085 * weight;
    }

    // The left palm is capsule index 10 in Body::from_points.
    pub(super) fn palm(g: &Anatomy) -> (Segment, f32) {
        g.body.0[10]
    }

    pub(super) fn catch(&mut self, f: &mut Fighter, g: &Anatomy, t: f32) {
        let (hand, radius) = Self::palm(g);
        if self.kind != Counter::Throw || !self.active(t) || !f.hurt_body().contact(hand, radius) {
            return;
        }
        self.caught = Some((t, f.player.position + f.body.offsets[2] - hand.0));
        Self::release_hunter(f);
    }

    pub(super) fn shove(&mut self, f: &mut Fighter, g: &Anatomy, t: f32, now: f32) -> u32 {
        let (hand, radius) = Self::palm(g);
        if self.kind != Counter::Shove
            || !self.active(t)
            || f.vitals.hp == 0
            || !f.hurt_body().contact(hand, radius)
        {
            return 0;
        }
        self.shoved = true;
        Self::release_hunter(f);
        let away = flat(f.player.position - g.hip).normalize_or(g.rear);
        f.flight = away * 6.4 + Vec3::Y * 0.6;
        f.velocity = f.flight;
        f.player.carry_flight(f.flight);
        f.coast = true;
        f.hook_cd = now + 0.48;
        f.attack_cd = 0.28;
        f.think = now + 0.24;
        f.evade_at = now + 0.34;
        SHOVE_DAMAGE
    }

    // Leave the chain paths in place for their configured retraction.
    fn release_hunter(f: &mut Fighter) {
        f.swing = None;
        f.body.contact = None;
        f.sweep = None;
        f.pass = None;
        f.hold = 0.;
        f.player.hooks = [None; 2];
        f.outbound = [None; 2];
        f.relay = None;
        f.detach = false;
        f.circling = false;
        f.transfer_at = 0.;
        f.stroke = None;
        f.dash = None;
        f.coast = false;
        f.dodge = 0.;
    }

    pub(super) fn caught(self) -> bool {
        self.kind == Counter::Throw && self.caught.is_some()
    }

    pub(super) fn holding(self, t: f32) -> bool {
        self.caught() && t < RELEASE
    }

    pub(super) fn grip_point(self, g: &Anatomy, t: f32) -> Vec3 {
        let (at, offset) = self.caught.unwrap();
        let ((palm, _), _) = Self::palm(g);
        // The socket turns with the gauntlet, even as the elbow comes over
        // the shoulder. Keep the chest inside the palm with the limbs visible.
        const LEFT_HAND: usize = 11;
        debug_assert_eq!(ARMOR_NODES[LEFT_HAND], super::super::ARMS[0] + 2);
        let grip = g.armor_frames[LEFT_HAND]
            .transform_vector3(Vec3::new(-1., -0.5, 0.))
            .normalize()
            * 0.225;
        palm + offset.lerp(grip, smooth((t - at) / 0.12))
    }

    // Aim at the floor in the boss's facing frame, independent of torso twist
    // and which side the hunter approached from. Only the launch is planned.
    pub(super) fn launch(feet: Vec3, origin: Vec3, yaw: f32, scale: f32) -> Vec3 {
        let target = (origin + Quat::from_rotation_y(yaw) * Vec3::Z * 4.8) * scale;
        let dt = 0.36 * scale.sqrt();
        (target - feet) / dt + Vec3::Y * (4.9 * dt)
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn carry(
        &mut self,
        f: &mut Fighter,
        scene: &mut SceneManager,
        g: &Anatomy,
        t: f32,
        now: f32,
        gear: &Loadout,
        world: &World,
        origin: Vec3,
        yaw: f32,
    ) -> u32 {
        let attached = self.holding(t - H);
        let before = f.player.position;
        if attached {
            f.player.position = self.grip_point(g, t) - f.body.offsets[2];
            f.velocity = f.velocity.lerp((f.player.position - before) / H, 0.42);
        } else {
            // No new hook or dodge can steer a committed throw before impact.
            f.player
                .step(world, H, [0.; 2], false, false, false, 0.6, None);
            f.velocity = (f.player.position - before) / H;
        }
        f.last_seal = g.weak;
        f.seal_speed = Vec3::ZERO;
        f.skills.advance(H);
        f.blades = f.body.pose(
            scene,
            f.player.position,
            f.yaw,
            f.velocity,
            f.stride,
            [None; 2],
            [None; 2],
            false,
            0.,
            None,
            None,
            now,
            0.,
        );
        if attached {
            // Pin the animated chest, not a fixed point above the feet.
            // Translate the skinned mesh and both sword sockets together.
            let delta = self.grip_point(g, t) - (f.player.position + f.body.offsets[2]);
            f.player.position += delta;
            for (base, tip) in &mut f.blades {
                *base += delta;
                *tip += delta;
            }
            f.body.shift(scene, f.player.position, f.blades);
            if !self.holding(t) {
                f.flight = Self::launch(f.player.position, origin, yaw, 1.);
                f.velocity = f.flight;
                f.player.carry_flight(f.flight);
                f.coast = true;
            }
        }
        for (path, blade) in f.paths.iter_mut().zip(f.blades) {
            path.retract(blade.0, gear.hooks.return_mps * H);
        }
        if attached || !f.player.grounded() {
            return 0;
        }
        self.landed = true;
        f.body.landing = Some(now);
        f.coast = false;
        f.flight = Vec3::ZERO;
        f.velocity = Vec3::ZERO;
        f.hook_cd = now + 0.65;
        f.attack_cd = 0.38;
        f.think = now + 0.32;
        f.evade_at = now + 0.45;
        DAMAGE
    }
}

// Interrupt from the sampled pose rather than snapping the torso, feet
// and weapon back to the first keyframe. Spins take the short way home.
pub(super) fn blend_entry(k: &mut Key, from: Key, progress: f32) {
    let t = smooth(progress);
    if t >= 1. {
        return;
    }
    let blend = |to: &mut [f32], start: &[f32], angle: usize| {
        for (i, (v, &a)) in to.iter_mut().zip(start).enumerate() {
            let d = a - *v;
            *v += (1. - t)
                * if i < angle {
                    d
                } else {
                    (d + 180.).rem_euclid(360.) - 180.
                };
        }
    };
    blend(&mut k.hip, &from.hip, 3);
    blend(&mut k.torso, &from.torso, 0);
    blend(&mut k.neck, &from.neck, 0);
    blend(&mut k.balance, &from.balance, 3);
    // Interpolate the casting target only while both poses use it. A zero
    // weight is a re-grip, not a destination at the shoulder.
    if k.gesture[3] == 0. {
        k.gesture = from.gesture;
        k.gesture[3] *= 1. - t;
    } else if from.gesture[3] == 0. {
        k.gesture[3] *= t;
    } else {
        blend(&mut k.gesture, &from.gesture, 4);
    }
    blend(&mut k.grip, &from.grip, 3);
    blend(&mut k.axis, &from.axis, 0);
    blend(&mut k.left, &from.left, 3);
    blend(&mut k.right, &from.right, 3);
}

impl Boss {
    pub(super) fn can_counter(&self, now: f32) -> bool {
        self.hand_throw
            && self.vitals.hp > 0
            && now >= self.counter_ready
            && !matches!(self.phase, Phase::Throw(_))
            && (self.phase != Phase::Pursue || self.time > 0.34)
    }

    pub(super) fn begin_counter(
        &mut self,
        mut grab: Throw,
        incoming: bool,
        now: f32,
        seed: &mut u32,
    ) {
        // Commit once. After a grab, protect against a raised blade or
        // swat away the climber. A spent guard cannot repeat indefinitely.
        grab.kind = match self.previous_counter {
            Some(Counter::Throw) if incoming || self.phase == Phase::Strike => Counter::Cover,
            Some(Counter::Throw) => Counter::Shove,
            Some(Counter::Cover) => Counter::Shove,
            Some(Counter::Shove) if incoming => Counter::Cover,
            _ => Counter::Throw,
        };
        self.interrupted = Some(self.key(now, 0.));
        self.blow = None;
        self.previous_counter = Some(grab.kind);
        self.phase = Phase::Throw(grab);
        self.time = 0.;
        self.fired.clear();
        self.counter_ready = now + grab.end() + 3.2 + 1.32 * roll(seed);
    }

    pub(super) fn blocks_blade(&self, g: &Anatomy, blade: Segment, swept: Segment) -> bool {
        let Phase::Throw(grab) = self.phase else {
            return false;
        };
        if !grab.covers(self.time) {
            return false;
        }
        let (palm, r) = Throw::palm(g);
        segment_gap(palm, blade) < r || segment_gap(palm, swept) < r
    }
}
