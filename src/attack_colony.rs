//! Cathedral brood encounter. The same 90 Hz clock drives contacts, healing,
//! the six planted legs, the hunter skeletons and the spectator's HUD.
use super::*;
use crate::{gltf_model::NodeTrs, two_bone::limb};
use glam::EulerRot;
#[cfg(any(test, target_arch = "wasm32"))]
use glam::Mat4;
#[path = "attack_colony_rig.rs"]
mod rig;
#[cfg(any(target_arch = "wasm32", feature = "native-render"))]
#[path = "attack_colony_xr.rs"]
pub(crate) mod xr;
use rig::{Pose, Queen};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ColonySetup {
    queen: u32,
    pool: u32,
    pulse: u32,
    guards: Vec<u32>,
    nurses: Vec<u32>,
    links: Vec<u32>,
    pub(crate) hunters: Vec<HunterSpec>,
    hunter_colors: [[u8; 3]; MAX_HUNTERS],
    loadout: Loadout,
    hero_hp: u32,
    boss_hp: u32,
    #[serde(default)]
    nurse_heal: NurseHeal,
    chains: bool,
    seed: u32,
    scenery: architecture::Scenery,
    radius: f32,
}
const ANT_Y: f32 = 0.15;
const ANT_RADIUS: f32 = 0.14;
// One bead per pulse. Recovery starts on the last bead or on interruption.
#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase")]
struct NurseHeal {
    hp: u32,
    interval: f32,
    pulses: u32,
    cooldown: f32,
    range: f32,
}
impl NurseHeal {
    fn validate(self) -> Result<(), String> {
        if !(1..=1000).contains(&self.hp)
            || !(1..=16).contains(&self.pulses)
            || !(0.1..=4.).contains(&self.interval)
            || !(0.1..=60.).contains(&self.cooldown)
            || !(1.0..=50.).contains(&self.range)
        {
            return Err("Invalid nurse heal skill".into());
        }
        Ok(())
    }
}
impl Default for NurseHeal {
    fn default() -> Self {
        Self {
            hp: 4,
            interval: 0.4,
            pulses: 3,
            cooldown: 2.8,
            range: 5.35,
        }
    }
}
#[derive(Clone, Copy)]
struct Channel {
    start: f32,
    delivered: u32,
    interval: f32,
}
impl Channel {
    fn flight(self, now: f32) -> f32 {
        ((now - self.start) / self.interval - self.delivered as f32).clamp(0., 1.)
    }
}
const BITE_TIME: f32 = 0.36;
const CYCLE: f32 = 5.8;
fn ray(a: f32) -> Vec3 {
    Vec3::new(a.sin(), 0., a.cos())
}
fn envelope(t: f32, a: f32, b: f32, c: f32) -> f32 {
    smooth((t - a) / (b - a)) * (1. - smooth((t - b) / (c - b)))
}

// A live player and an autonomous hunter expose the same physical target.
// No third-person skeleton or AI navigation is needed for tracked hands.
#[derive(Clone, Copy)]
struct TargetPose {
    slot: usize,
    pos: Vec3,
    vel: Vec3,
    perch: Option<Vec3>,
    last_weak: f32,
    hp: u32,
}
trait Quarry {
    fn observed(&self) -> TargetPose;
    fn hurt(&mut self, now: f32, amount: u32, source: Vec3);
}
impl Quarry for Hunter {
    fn observed(&self) -> TargetPose {
        TargetPose {
            slot: self.slot,
            pos: self.pos,
            vel: self.vel,
            perch: self.perch,
            last_weak: self.last_weak,
            hp: self.hp,
        }
    }
    fn hurt(&mut self, now: f32, amount: u32, source: Vec3) {
        Hunter::hurt(self, now, amount, source);
    }
}

struct Worker {
    id: u32,
    link: Option<u32>,
    slot: usize,
    pos: Vec3,
    yaw: f32,
    phase: f32,
    ready: f32,
    bite: Option<(usize, Vec3, f32)>,
    hp: u32,
    dead: f32,
    channel: Option<Channel>,
}
impl Worker {
    fn new(id: u32, link: Option<u32>, slot: usize) -> Self {
        Self {
            id,
            link,
            slot,
            pos: Vec3::ZERO,
            yaw: 0.,
            phase: slot as f32,
            ready: 0.,
            bite: None,
            hp: 0,
            dead: 0.,
            channel: None,
        }
    }
    fn reset(&mut self, seed: &mut u32, pose: Pose, max_hp: u32) {
        let s = self.slot as f32;
        self.pos = if self.link.is_some() {
            self.station(pose, 0.)
        } else {
            let sign = if self.slot.is_multiple_of(2) { 1. } else { -1. };
            pose.root + Vec3::new(sign * (1.72 + (s * 1.72).sin() * 0.72), 0., 3.45 - 0.48 * s)
        };
        self.yaw = if self.link.is_some() {
            facing(pose.sac - self.pos)
        } else {
            0.
        };
        self.hp = max_hp;
        self.dead = 0.;
        self.channel = None;
        self.bite = None;
        self.phase = TAU * roll(seed);
        self.ready = 1.1 + roll(seed) * 1.8;
        if self.link.is_some() {
            self.ready = 0.;
        }
    }
    fn station(&self, pose: Pose, t: f32) -> Vec3 {
        let j = self.slot as f32;
        let a = 0.78 + j * 0.49 + 0.18 * (t * 0.88 + j).sin();
        flat(pose.sac) + ray(a + pose.yaw) * (3.76 + 0.22 * (t * 1.3 + j * 2.).cos())
    }
    fn segment(&self) -> Segment {
        let mid = self.pos + Vec3::Y * ANT_Y;
        let axis = ray(self.yaw) * 0.167;
        (mid - axis, mid + axis)
    }
    fn advance(
        &mut self,
        heroes: &mut [impl Quarry],
        pose: Pose,
        now: f32,
        space: Vec3,
        world: &World,
        scale: f32,
    ) {
        if self.hp == 0 {
            return;
        }
        let mut speed = 1.65;
        let goal = if self.link.is_some() {
            self.station(pose, now)
        } else if let Some((i, mark, start)) = self.bite {
            let age = now - start;
            if age >= BITE_TIME {
                let h = heroes[i].observed();
                if h.hp > 0
                    && h.pos.y < 0.44
                    && flat(h.pos - self.pos).length() < 0.57
                    && (h.pos - self.pos).dot(ray(self.yaw)) > -0.07
                {
                    heroes[i].hurt(now, 7, self.pos);
                }
                self.bite = None;
                self.ready = now + 1.6 + self.slot as f32 * 0.077;
            }
            speed = if age > 0.22 { 4.65 } else { 0. };
            mark
        } else {
            let target = heroes
                .iter()
                .map(Quarry::observed)
                .filter(|h| h.hp > 0)
                .min_by(|a, b| {
                    self.pos
                        .distance_squared(a.pos)
                        .total_cmp(&self.pos.distance_squared(b.pos))
                });
            let Some(h) = target else { return };
            let delta = flat(h.pos) - self.pos;
            let d = delta.length();
            let k = self.slot as f32;
            let angle = k * 2.4 + now * 0.55;
            let attack = now > self.ready && h.pos.y < 0.48;
            let goal = if attack && d < 0.71 {
                self.bite = Some((h.slot, flat(h.pos + h.vel * 0.14), now));
                flat(h.pos)
            } else if attack {
                flat(h.pos) + ray(angle) * (d * 0.22).min(1.12)
            } else {
                flat(h.pos) + ray(angle) * (1.08 + 0.2 * (k * 3.).sin())
            };
            speed = 1.99 + 0.34 * (k * 4.8).cos();
            goal
        };
        let delta = goal - self.pos + space;
        let old = self.pos;
        let movement = delta.clamp_length_max(H * speed);
        if delta.length() > 0.03 {
            self.yaw = turn(self.yaw, facing(delta), H * 8.);
        }
        self.pos = pose.outside(self.pos + movement, 0.12);
        if self.pos.x.abs() > 10. || self.pos.z.abs() > 11. {
            self.pos = world
                .move_body(old * scale, (self.pos - old) * scale, 0.32 * scale)
                .position
                / scale;
        }
        self.phase += old.distance(self.pos) * 18.;
    }
    fn wound(&mut self, damage: u32, now: f32, skill: NurseHeal) {
        self.hp = self.hp.saturating_sub(damage);
        self.interrupt(now, skill);
        if self.hp == 0 {
            self.dead = now;
            self.channel = None;
            self.bite = None;
        }
    }
    fn interrupt(&mut self, now: f32, skill: NurseHeal) {
        if self.channel.take().is_some() {
            self.ready = now + skill.cooldown;
        }
    }
    fn in_range(&self, pose: Pose, skill: NurseHeal) -> bool {
        self.hp > 0
            && self.link.is_some()
            && self.pos.distance_squared(pose.sac) <= skill.range * skill.range
    }
    fn pulse(&mut self, now: f32, skill: NurseHeal) -> u32 {
        let Some(c) = &mut self.channel else { return 0 };
        if c.flight(now) < 1. {
            return 0;
        }
        c.delivered += 1;
        if c.delivered == skill.pulses {
            self.interrupt(now, skill);
        }
        skill.hp
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Target {
    Ant(usize),
    Head,
    Amber,
}
struct Line {
    hand: usize,
    tip: Vec3,
    anchor: Vec3,
    latched: Option<f32>,
    path: Route,
    back: bool,
    follow: Vec3,
}
struct Hunter {
    slot: usize,
    rig: Hero,
    fx: Effects,
    ropes: [u32; 2],
    hp: u32,
    pos: Vec3,
    vel: Vec3,
    yaw: f32,
    stride: f32,
    skills: SkillState,
    next_a: f32,
    last_hurt: f32,
    hit: Option<(Vec3, f32, bool)>,
    kills: u32,
    blades: Blades,
    swing: Option<(usize, f32)>,
    landed: bool,
    next_swing: f32,
    target: Target,
    cable: Option<Line>,
    next_shot: f32,
    hooks: u32,
    strikes: u32,
    weak: u32,
    received: u32,
    down: f32,
    last_weak: f32,
    air: u32,
    // Coordinates of the planted feet on the animated abdomen, in its unit frame.
    perch: Option<Vec3>,
    vaults: u32,
    top_hits: u32,
    repelled_until: f32,
}
impl Hunter {
    fn new(scene: &SceneManager, s: HunterSpec, slot: usize) -> Result<Self, String> {
        Ok(Self {
            slot,
            rig: Hero::bind(scene, s.hero, s.blades)?,
            fx: Effects::new(scene, s.feedback)?,
            ropes: s.ropes,
            hp: 0,
            pos: Vec3::ZERO,
            vel: Vec3::ZERO,
            yaw: PI,
            stride: 0.,
            skills: SkillState::default(),
            next_a: 0.,
            last_hurt: -10.,
            hit: None,
            kills: 0,
            blades: [(Vec3::ZERO, Vec3::ZERO); 2],
            swing: None,
            landed: false,
            next_swing: 0.,
            target: Target::Head,
            cable: None,
            next_shot: 0.,
            hooks: 0,
            strikes: 0,
            weak: 0,
            received: 0,
            down: 0.,
            last_weak: -2.,
            air: 0,
            perch: None,
            vaults: 0,
            top_hits: 0,
            repelled_until: 0.,
        })
    }
    fn reset(&mut self, scene: &mut SceneManager, hp: u32, gear: &Loadout, seed: &mut u32) {
        self.hp = hp;
        let lane = [0.35, -1.2, 1.9, -2.55][self.slot];
        self.pos = Vec3::new(lane, 0., 6.15 + roll(seed) * 0.6);
        self.vel = Vec3::ZERO;
        self.yaw = PI;
        self.stride = 0.;
        self.skills = SkillState::default();
        self.skills.activate(SkillButton::B, gear.skills[1]);
        self.next_a = 0.;
        self.down = 0.;
        self.last_hurt = -10.;
        self.last_weak = -2.;
        self.hit = None;
        self.kills = 0;
        self.rig.wound = None;
        self.rig.landing = None;
        self.rig.contact = None;
        self.rig.release = None;
        self.target = Target::Head;
        self.swing = None;
        self.next_swing = 0.;
        self.cable = None;
        self.landed = false;
        self.next_shot = 0.38 + roll(seed) * 0.33;
        self.hooks = 0;
        self.strikes = 0;
        self.weak = 0;
        self.received = 0;
        self.air = 0;
        self.perch = None;
        self.vaults = 0;
        self.top_hits = 0;
        self.repelled_until = 0.;
        self.pose(scene, 0., None);
    }
    fn alive(&self) -> bool {
        self.hp != 0
    }
    fn hurt(&mut self, now: f32, amount: u32, source: Vec3) {
        if !self.alive() || now - self.last_hurt < 0.61 {
            return;
        }
        self.perch = None;
        self.last_hurt = now;
        self.received += 1;
        self.hp = self.hp.saturating_sub(amount);
        if !self.alive() {
            self.down = now;
        }
        let away = flat(self.pos - source).normalize_or(Vec3::Z);
        self.rig.wound = Some((now, away.dot(ray(self.yaw + PI * 0.5)).signum(), 1.));
        self.vel = away * 3.1 + Vec3::Y * 2.1;
        self.swing = None;
        if let Some(c) = &mut self.cable {
            c.back = true;
        }
        self.hit = Some((self.pos + Vec3::Y * 0.25, now, true));
    }
    fn pose(&mut self, scene: &mut SceneManager, now: f32, aim: Option<Vec3>) {
        let (mut attached, mut out) = ([None; 2], [None; 2]);
        let mut tug = 0.;
        if let Some(c) = self.cable.as_ref().filter(|c| !c.back) {
            if let Some(at) = c.latched {
                attached[c.hand] = Some(c.anchor);
                tug = smooth((now - at) / 0.16);
            } else {
                out[c.hand] = Some(c.tip);
            }
        }
        self.rig.support_y = if self.perch.is_some() { self.pos.y } else { 0. };
        self.blades = self.rig.pose(
            scene,
            self.pos,
            self.yaw,
            self.vel,
            self.stride,
            attached,
            out,
            false,
            tug,
            self.swing,
            aim,
            now,
            if self.alive() {
                0.
            } else {
                smooth((now - self.down) / 0.8)
            },
        );
    }
    fn select(&self, workers: &[Worker], now: f32, healing: bool) -> Target {
        // Strike the queen once, then cut off the supply. Raid in pairs:
        // the second hunter can draw off the guard screen.
        let mut score = f32::MAX;
        let mut target = if self.strikes == 0 && now < 4. {
            Target::Head
        } else {
            Target::Amber
        };
        for (i, w) in workers.iter().enumerate().filter(|(_, w)| w.hp > 0) {
            let d = self.pos.distance(w.pos);
            let nurse = w.link.is_some();
            let priority = match (nurse, self.slot % 2) {
                (true, 0) if healing || now > 3.1 => d * 0.37,
                (true, _) if now > 5. => d,
                (false, _) if d < 0.76 && self.pos.y < 0.38 => d - 3.,
                (false, 1) if d < 3.6 => d,
                _ => continue,
            };
            let s = priority + 0.36 * ((self.slot + w.slot) % 3) as f32;
            if s < score {
                score = s;
                target = Target::Ant(i);
            }
        }
        target
    }
}

impl Hunter {
    fn navigate(
        &mut self,
        scene: &mut SceneManager,
        sim: &mut Field,
        space: Vec3,
        world: &World,
        gear: &Loadout,
        chains: bool,
    ) {
        let now = sim.t;
        self.skills.advance(H);
        let p = sim.pose;
        let back = p.shell(true);
        let mut reserve_dodge = false;
        if let Some(local) = self.perch {
            let previous = self.pos;
            self.pos = back.center + back.rotation * (local * back.radii);
            if let Some(shake) = sim.defense.shake {
                let age = shake.age(now);
                // Only commit if the edge can arrive before takeoff.
                // Keep a short window to dive when the weapon is free.
                reserve_dodge = age < THROW_AT
                    && (age + 0.49 * 0.48 >= THROW_AT || now - self.last_weak < 0.42);
                let escape = (0.342..THROW_AT).contains(&age) && self.swing.is_none();
                if escape || (THROW_AT..THROW_AT + H).contains(&age) {
                    let lateral = ray(p.yaw + PI * 0.5) * shake.side;
                    let outward = flat(self.pos - p.sac).normalize_or(lateral);
                    // The previous feet position is this exact material point
                    // in the previous fixed tick. Rear riders trace a longer arc.
                    let carried = (self.pos - previous) / H;
                    let arc = flat(carried);
                    if !escape {
                        self.hurt(now, 10, p.sac);
                    }
                    if let Some(c) = &mut self.cable {
                        c.back = true;
                    }
                    self.vel = if escape {
                        outward * 4.85 + arc.clamp_length_max(1.7) + Vec3::Y * 3.2
                    } else {
                        arc / (1. + arc.length_squared() / 81.).sqrt()
                            + outward * 1.10
                            + Vec3::Y * (1.55 + carried.y.clamp(0., 2.05))
                    };
                    self.perch = None;
                    self.repelled_until = now + if escape { 0.52 } else { 0.84 };
                    self.swing = None;
                }
            }
        }
        let old = self.pos;
        let origin = old + Vec3::Y * 0.25;
        let stunned = now - self.last_hurt < 0.24;
        // Preserve the impulse under gravity, including after hit stun ends.
        if !self.alive() || stunned || now < self.repelled_until {
            self.vel.y -= H * 14.;
            let moved = world.move_body(old, self.vel * H, 0.44);
            self.pos = p.outside(moved.position, 0.09);
            if moved.grounded {
                self.vel = flat(self.vel) * 0.84;
            } else if now >= self.repelled_until {
                self.vel *= 0.96;
            }
            self.pose(scene, now, None);
            self.reel(gear, p);
            return;
        }
        let busy = self.cable.as_ref().is_some_and(|c| !c.back);
        if self.perch.is_some() {
            self.target = Target::Amber;
        } else if self.swing.is_none()
            && !busy
            && (self.pos.y < 0.55 || !matches!(self.target, Target::Amber))
        {
            self.target = if self.slot == 2 && chains {
                // In a squad one flanker commits to the high route from the start.
                Target::Amber
            } else {
                self.select(&sim.workers, now, sim.hp < sim.max_hp)
            };
        }
        let queen = !matches!(self.target, Target::Ant(_));
        let amber = self.target == Target::Amber;
        let shell = p.shell(amber);
        let from = origin - shell.center;
        let climbing = queen && chains;
        let hand = (self.hooks as usize + self.slot) % 2;
        let wrist = self.blades[hand].0;
        let grapple = climbing.then(|| rig::purchase(shell, wrist)).flatten();
        let outward = flat(from).normalize_or(Vec3::Z);
        let mark = match self.target {
            Target::Ant(i) => sim.workers[i].pos + Vec3::Y * ANT_Y,
            _ => grapple.unwrap_or_else(|| rig::surface(shell, origin)),
        };
        let mut dest = flat(mark);
        if queen {
            dest = flat(mark) + outward * 0.205;
            if climbing {
                let local = shell.rotation.inverse() * outward;
                let lane = if self.slot.is_multiple_of(2) { 1. } else { -1. };
                let rim = 1. / (local / shell.radii).length();
                let above = old.y > shell.center.y + 0.26;
                if amber && above {
                    // Four distinct cutting lanes, away from the wing roots.
                    let lane = [0.67, -0.66, 0.51, -0.54][self.slot];
                    let along = [0.06, 0.33, -0.93, -1.12][self.slot];
                    dest = flat(
                        p.sac
                            + shell.rotation
                                * Vec3::new(lane, 0., along + 0.15 * (now * 1.7).sin()),
                    );
                } else if grapple.is_none() && !busy {
                    dest = flat(shell.center) + outward * (rim + 1.24);
                }
                // Reach a flank before firing at the abdomen. A shot through
                // the face would hide both the chain and the ascent.
                if amber && local.z > 0.64 && !above && !busy {
                    dest = flat(p.sac + shell.rotation * Vec3::new(lane * 3.4, 0., 0.74));
                }
            } else if amber {
                dest = flat(rig::surface(shell, origin.with_y(0.1))) + outward * 0.08;
            }
        }
        let shock = now.rem_euclid(CYCLE);
        let evade = (3.56..4.21).contains(&shock) && self.pos.distance(sim.mark) < 1.76;
        // Walk round the abdomen instead of aiming through the brood chamber.
        if !queen {
            let a = flat(sim.pose.sac);
            let d = flat(dest - old);
            let near = closest(a, (flat(old), flat(dest)));
            if flat(old - dest).length() > 1. && (near - a).length() < 2.1 && d.length() > 0.01 {
                let u = flat(old - a).normalize_or(Vec3::X);
                let tangent = Vec3::Y.cross(u);
                dest = a + 2.6 * u + tangent * 1.35 * if d.dot(tangent) > 0. { 1. } else { -1. };
            }
        }
        let distance = origin.distance(mark);
        let mut aim = if queen {
            rig::surface(shell, origin)
        } else {
            mark
        };
        let launch = grapple.is_some()
            && self.perch.is_none()
            && old.y < shell.center.y + 0.48
            && (!amber || (shell.rotation.inverse() * outward).z <= 0.64);
        if chains
            && self.cable.is_none()
            && self.swing.is_none()
            && now > self.next_shot
            && (launch || !queen && distance > 3.1)
        {
            let mut end = if queen { mark } else { dest };
            if !queen {
                if let Some(hit) = world.cast(origin, dest - Vec3::Y * 0.1) {
                    end = hit.point;
                }
            }
            if world.cast(wrist, end.lerp(wrist, 0.02)).is_none() {
                if queen && old.y < 0.06 {
                    self.vel.y = 3.55;
                }
                self.cable = Some(Line {
                    hand,
                    tip: self.blades[hand].0,
                    anchor: end,
                    latched: None,
                    path: Route::default(),
                    back: false,
                    follow: if queen {
                        shell.rotation.inverse() * (end - shell.center) / shell.radii
                    } else {
                        Vec3::ZERO
                    },
                });
            }
        }
        let mut steer = true;
        if let Some(c) = self.cable.as_mut().filter(|c| !c.back) {
            if queen {
                c.anchor = shell.center + shell.rotation * (c.follow * shell.radii);
            }
            if c.latched.is_none() {
                // Recheck the first intersection as the living shell moves.
                // A moving target may have brought the near side across our shot.
                if queen {
                    let local = shell.rotation.inverse() * (c.tip - shell.center) / shell.radii;
                    if local.dot(c.follow) < 1. {
                        let d = c.follow - local;
                        let hit = ((local.length_squared() - 1.) / d.length_squared().max(1e-8))
                            .clamp(0., 1.);
                        c.follow = (local + hit * d).normalize_or(c.follow);
                        c.anchor = shell.center + shell.rotation * (c.follow * shell.radii);
                    }
                }
                c.tip += (c.anchor - c.tip).clamp_length_max(gear.hooks.shot_mps * H);
                if c.tip.distance_squared(c.anchor) < 1e-5 {
                    c.latched = Some(now);
                    self.hooks += 1;
                }
            }
            if let Some(start) = c.latched {
                steer = false;
                let ray = if queen {
                    let path = Route::routed(origin, c.anchor, shell, None);
                    path.free().map_or(c.anchor - origin, |(a, b)| b - a)
                } else {
                    c.anchor - origin
                };
                let age = now - start;
                let dir = ray.normalize_or_zero();
                let force = 12. + 36. * smooth(age / gear.hooks.ramp_seconds.max(0.12));
                // Release on the upswing. Horizontal pulls into the floor can
                // brake, but a vault must retain its tangential speed.
                let past = self.vel.dot(dir) < -0.18 && age > 0.18;
                if age > 0.76
                    || ray.length() < 0.46
                    || past
                    || (queen && origin.y > c.anchor.y + 0.06)
                {
                    c.back = true;
                    self.next_shot = now + if queen { 0.32 } else { 0.65 };
                    self.rig.release = Some((
                        now,
                        std::array::from_fn(|i| (i == c.hand).then_some(c.anchor)),
                    ));
                    if !queen {
                        self.vel *= 0.46;
                    }
                } else if queen {
                    let tangent = (Vec3::Y - dir * dir.y).normalize_or_zero();
                    let tug = smooth(age / 0.12);
                    let pull = dir * force + tangent * (32. * tug);
                    self.vel += pull * H;
                    self.vel = self.vel.clamp_length_max(9.7);
                } else {
                    self.vel = (self.vel.lerp(dir * self.vel.length(), 0.102) + dir * force * H)
                        .clamp_length_max((5.95 * ray.length()).clamp(2.2, 9.3));
                }
            }
        }
        if steer {
            let delta = flat(dest - old);
            let mut wish = delta.normalize_or_zero()
                * (7. * (delta.length() - if queen { 0. } else { 0.24 })).clamp(-1.2, 5.25);
            if evade && old.y < 0.8 {
                wish = flat(old - sim.mark).normalize_or(ray(self.yaw + PI * 0.5)) * 5.9;
            }
            let accel = if old.y > 0.1 { 14. } else { 34. };
            self.vel += (wish + space - flat(self.vel)).clamp_length_max(accel * H);
            self.vel.y = (self.vel.y - H * 12.7).max(-8.);
        }
        let moved = world.move_body(old, self.vel * H, 0.42);
        let support = rig::back_height(back, moved.position).filter(|&y| {
            self.perch.is_some() || (old.y >= y - 0.18 && moved.position.y <= y && self.vel.y <= 0.)
        });
        if let Some(y) = support {
            if self.perch.is_none() {
                self.rig.landing = Some(now);
                self.vaults += 1;
            }
            self.pos = moved.position.with_y(y);
            self.vel.y = 0.;
            self.perch = Some(back.rotation.inverse() * (self.pos - back.center) / back.radii);
        } else {
            self.perch = None;
            self.pos = p.outside(moved.position, 0.09);
        }
        if moved.grounded {
            if old.y > 0.001 {
                self.rig.landing = Some(now);
            }
            self.vel.y = self.vel.y.max(0.);
        }
        self.stride += flat(self.pos - old).length() * 9.4;
        if queen {
            aim = rig::surface(shell, self.pos + Vec3::Y * 0.25);
            if self.perch.is_some() {
                aim = rig::surface(shell, self.pos + Vec3::Y * 0.09 - outward * 0.16);
            }
        }
        let delta = aim - (self.pos + Vec3::Y * 0.252);
        self.yaw = turn(self.yaw, facing(delta), H * 10.8);
        if self.swing.is_none()
            && !reserve_dodge
            && now >= self.next_swing
            && (!evade || self.perch.is_some())
            && (delta.length() < if queen { 0.53 } else { 0.43 }
                || self.vel.dot(delta.normalize_or_zero()) > 2. && delta.length() < 1.25)
        {
            let side = self
                .cable
                .as_ref()
                .filter(|c| !c.back)
                .map_or((self.strikes as usize + self.slot) % 2, |c| 1 - c.hand);
            self.landed = false;
            self.swing = Some((side, 0.));
            if amber && now > self.next_a && self.skills.activate(SkillButton::A, gear.skills[0]) {
                self.next_a = now + 5.4;
            }
        }
        if let Some((_, u)) = &mut self.swing {
            *u += H / 0.49;
            if *u >= 1. {
                self.swing = None;
                self.next_swing = now + 0.12;
            }
        }
        let before = self.blades;
        let line = delta.normalize_or(ray(self.yaw));
        self.pose(scene, now, Some(line));
        self.reel(gear, p);
        let Some((side, _)) = self
            .swing
            .filter(|&(_, t)| !self.landed && (0.34..0.8).contains(&t))
        else {
            return;
        };
        let edge = self.blades[side];
        let sweep = [edge, (before[side].1, edge.1), (before[side].0, edge.0)];
        let mut dealt = false;
        // A sweep may cut several ants. Test each capsule only once and
        // consume the charge on the first actual contact.
        let mut point = Vec3::ZERO;
        let bounds = Box3::segment(edge, 0.04).union(Box3::segment(before[side], 0.04));
        for w in sim.workers.iter_mut().filter(|w| w.hp > 0) {
            let axis = w.segment();
            if !bounds.intersects(Box3::segment(axis, ANT_RADIUS))
                || !sweep
                    .iter()
                    .any(|&s| segment_gap(s, axis) < ANT_RADIUS + 0.025)
            {
                continue;
            }
            let amount = if dealt {
                16
            } else {
                self.skills.strike(gear.weapon.body + 4)
            };
            w.wound(amount, now, sim.nurse_heal);
            if w.hp == 0 {
                self.kills += 1;
            }
            point = closest(w.pos + Vec3::Y * ANT_Y, edge);
            dealt = true;
        }
        if !dealt {
            for weak in [true, false] {
                let s = p.shell(weak);
                if !sweep.iter().any(|&blade| rig::touches(s, blade)) {
                    continue;
                }
                let damage = self.skills.strike(if weak {
                    gear.weapon.critical
                } else {
                    gear.weapon.dive
                });
                sim.hp = sim.hp.saturating_sub(damage);
                if weak {
                    self.weak += 1;
                    self.last_weak = now;
                    if self.perch.is_some() {
                        self.top_hits += 1;
                    }
                }
                point = closest(s.center, edge);
                dealt = true;
                if self.pos.y > 0.28 && self.perch.is_none() {
                    self.air += 1;
                }
                break;
            }
        }
        if dealt {
            self.rig.contact = Some((now, line));
            self.strikes += 1;
            self.landed = true;
            self.hit = Some((point, now, false));
            self.skills.impact = Some((point, 0.));
        }
    }
    fn reel(&mut self, gear: &Loadout, pose: Pose) {
        if let Some(c) = &mut self.cable {
            let grip = self.blades[c.hand].0;
            if c.back {
                c.path.retract(grip, H * gear.hooks.return_mps);
                if c.path.length <= 0.001 {
                    self.cable = None;
                }
            } else if c.follow != Vec3::ZERO {
                c.path = Route::routed(
                    grip,
                    if c.latched.is_some() { c.anchor } else { c.tip },
                    pose.shell(self.target == Target::Amber),
                    None,
                );
            } else {
                c.path = Route::straight(grip, if c.latched.is_some() { c.anchor } else { c.tip });
            }
        }
    }
}

// A wing stroke dislodges riders. During recovery the queen singles out a
// rear attacker, plants in alternating tripods and commits to a jaw strike.
// Sight and damage are separate: only the moving jaw capsules can hurt anyone.
const THROW_AT: f32 = 0.444;
#[derive(Clone, Copy)]
struct Shake {
    start: f32,
    side: f32,
    wing_assisted: bool,
}
impl Shake {
    fn age(self, now: f32) -> f32 {
        // During the wave the legs are already braced and wings loaded.
        // Begin at zero displacement on the upstroke, never mid-swing.
        now - self.start + if self.wing_assisted { 0.30 } else { 0. }
    }
}
#[derive(Default)]
struct Defense {
    shake: Option<Shake>,
    shake_ready: f32,
    victim: usize,
    spin: f32,
    gait: f32,
    step: Vec3,
    takeoff: Vec3,
    lunge: Vec3,
    counter: bool,
    buck: bool,
    turns: u32,
    bites: u32,
}
impl Defense {
    fn pose(&self, now: f32, death: f32, root: Vec3, yaw: f32, bank: f32) -> Pose {
        let p = Pose::oriented(now, death, root, yaw, bank, self.buck);
        self.shake
            .map_or(p, |s| p.shake(s.age(now), s.side, s.wing_assisted))
    }
    fn advance(&mut self, now: f32, last: Pose, hunters: &[impl Quarry]) -> Pose {
        let phase = now.rem_euclid(CYCLE);
        let mut root = last.root;
        let mut yaw = last.yaw;
        let pivot = 4.28;
        if (pivot..pivot + H).contains(&phase) || hunters[self.victim].observed().hp == 0 {
            let priority = |h: &TargetPose| {
                let d = flat(h.pos - last.root);
                let rear = 1. - ray(last.yaw).dot(d.normalize_or(Vec3::Z));
                let fresh = 1. - smooth((now - h.last_weak) / 3.);
                rear * 2.7 + fresh * 3. + if h.perch.is_some() { 1.2 } else { 0. }
                    - 0.14 * d.length()
            };
            if let Some(h) = hunters
                .iter()
                .map(Quarry::observed)
                .filter(|h| h.hp > 0)
                .max_by(|a, b| priority(a).total_cmp(&priority(b)))
            {
                self.victim = h.slot;
                self.counter = flat(h.pos - last.root).dot(ray(yaw)) < -0.5;
                if self.counter {
                    self.turns += 1;
                }
            }
        }
        let victim = hunters[self.victim].observed();
        // React to anyone on the back, even a flanker who is not the bite target.
        // Leave the committed bite intact. The wave can mask a second windup,
        // so fold the shake into its landing instead of firing twice.
        if self.shake.is_some_and(|s| s.age(now) >= 1.17) {
            self.shake = None;
        }
        let wave = (3.86..4.10).contains(&phase);
        let free = !(0.78..2.13).contains(&phase) && !(3.42..3.86).contains(&phase);
        if self.shake.is_none() && now >= self.shake_ready && free {
            if let Some(local) = hunters
                .iter()
                .map(Quarry::observed)
                .filter(|h| h.hp > 0)
                .find_map(|h| h.perch)
            {
                self.shake = Some(Shake {
                    start: now,
                    wing_assisted: wave,
                    side: if local.x < 0. { -1. } else { 1. },
                });
                self.shake_ready = now + 2.45;
            }
        }
        if phase >= 2.38 {
            self.buck = false;
        } else if (0.78..0.78 + H).contains(&phase) {
            self.buck = self.shake.is_some_and(|s| s.age(now) < THROW_AT);
        }
        let track = phase >= pivot || phase < 1.10;
        if track && victim.perch.is_none() && !self.buck && self.shake.is_none() {
            let clock = (phase - pivot).rem_euclid(CYCLE);
            let ramp = smooth(clock / 0.32) * smooth((CYCLE - pivot + 1.10 - clock) / 0.31);
            let lead = if self.counter { 0.39 } else { 0.18 };
            let aim = flat(victim.pos + victim.vel.clamp_length_max(5.) * lead - root);
            let goal = facing(aim)
                + if self.victim.is_multiple_of(2) {
                    0.078
                } else {
                    -0.078
                };
            let delta = turn(yaw, goal, PI) - yaw;
            let intended = (delta * 6.6).clamp(-2.04, 2.04) * ramp;
            self.spin += (intended - self.spin).clamp(-H * 9., H * 9.);
            yaw += self.spin * H;
            let stride = (aim.length() - 4.96).clamp(-0.93, 1.68);
            let desired = ray(yaw) * stride * ramp * smooth(1. - delta.abs() / 1.9);
            self.step += (desired - self.step).clamp_length_max(H * 6.);
            root = (root + self.step * H).clamp_length_max(3.8);
            self.takeoff = root;
            self.lunge = ray(yaw) * (aim.length() - 4.12).clamp(0.20, 1.42);
        } else {
            self.spin = 0.;
            self.step = Vec3::ZERO;
            if track {
                self.takeoff = root;
                self.lunge = Vec3::ZERO;
            }
            let thrust = envelope(phase, 1.10, 1.45, 2.38);
            root = self.takeoff + self.lunge * thrust;
        }
        let velocity = (root - last.root) / H;
        if let Some(s) = self.shake.filter(|s| s.age(now) < 0.80) {
            // Complete the airborne tripod, stop immediately before the
            // opposite three feet would lift. Preserve world-space contacts.
            let left = (0.46 - self.gait.rem_euclid(0.5)).max(0.);
            self.gait += left.min(H * if s.wing_assisted { 4.4 } else { 2.25 });
        } else {
            self.gait += H * (0.66 + 0.89 * self.spin.abs() + 0.38 * velocity.length()).min(2.84);
        }
        self.pose(now, 0., root, yaw, self.spin / 2.04)
    }
}
struct Field {
    t: f32,
    pose: Pose,
    defense: Defense,
    hp: u32,
    max_hp: u32,
    guard_max_hp: u32,
    nurse_max_hp: u32,
    healed: u32,
    nurse_heal: NurseHeal,
    next_channel: f32,
    last_heal: f32,
    burst: u32,
    mark: Vec3,
    workers: Vec<Worker>,
}
impl Field {
    #[allow(clippy::too_many_arguments)]
    fn draw_enemies(
        &self,
        scene: &mut SceneManager,
        queen: &mut Queen,
        pool: u32,
        pulse_id: u32,
        over: f32,
        intruder: Option<Vec3>,
        scale: f32,
    ) -> Option<(Vec3, f32)> {
        let f = self;
        let t = f.t + over;
        let death = if f.hp == 0 { smooth(over / 1.26) } else { 0. };
        let pose = f
            .defense
            .pose(f.t, death, f.pose.root, f.pose.yaw, f.pose.bank);
        let pulse = 1. - smooth((t - f.last_heal) / 0.38);
        queen.flow(scene, Some((t, pulse)));
        queen.draw(scene, pose, t, f.t, intruder, scale);
        // The soft footprint follows the luminous sac, not the thorax.
        // Match the broad ventral wave and let each sap bead flash on the water.
        let radii = pose.shell(true).radii;
        let strength = (0.59
            + 0.14 * (3. * t).sin()
            + 0.07 * (5.7 * t).sin()
            + 0.36 * pulse
            + 0.12 * pose.beat)
            .min(1.)
            * (1. - death);
        if strength > 0. {
            scene.set_emissive_flow(pool, Some((0, t, strength)));
            scene.set_object_transform(
                pool,
                pose.sac.with_y(0.016) * scale,
                Vec3::Y * (pose.yaw + pose.twist),
                Vec3::new(2.42 * radii.x, 1., 1.71 * radii.z) * scale,
            );
        } else {
            scene.set_object_position(pool, BELOW);
        }
        let phase = f.t.rem_euclid(CYCLE);
        let warning = if (3.17..4.16).contains(&phase) && over == 0. {
            Some((f.mark, 1.76))
        } else {
            None
        };
        if (4.16..4.7).contains(&phase) && over == 0. {
            let u = (phase - 4.16) / 0.54;
            scene.set_object_transform(
                pulse_id,
                f.mark.with_y(0.08) * scale,
                Vec3::ZERO,
                Vec3::new(1.76 * u, 1. - u, 1.76 * u) * scale,
            );
        } else {
            scene.set_object_position(pulse_id, BELOW);
        }
        for w in &f.workers {
            w.draw(scene, pose, t, scale);
        }
        warning
    }

    fn advance_enemies(
        &mut self,
        queen: &mut Queen,
        hunters: &mut [impl Quarry],
        world: &World,
        scale: f32,
    ) {
        let f = self;
        f.t += H;
        let last = f.pose;
        f.pose = f.defense.advance(f.t, last, hunters);
        queen.step_feet(
            f.pose,
            f.defense.gait,
            (f.pose.root - last.root) / H,
            f.defense.spin,
        );
        let now = f.t;
        let phase = now.rem_euclid(CYCLE);
        let target = hunters[f.defense.victim].observed().pos;
        if (3.17..3.17 + H).contains(&phase) {
            f.mark = flat(target);
        }
        for target in hunters.iter_mut() {
            let h = target.observed();
            if h.hp == 0 {
                continue;
            }
            let body = (h.pos + Vec3::Y * 0.07, h.pos + Vec3::Y * 0.34);
            if !f.defense.buck
                && (1.22..1.56).contains(&phase)
                && f.pose.jaws(now).iter().any(|jaw| {
                    jaw.windows(2)
                        .any(|s| segment_gap(body, (s[0], s[1])) < 0.24)
                })
            {
                let hp = h.hp;
                target.hurt(now, 21, f.pose.head);
                if target.observed().hp < hp && f.defense.counter {
                    f.defense.bites += 1;
                }
            }
            if (4.16..4.16 + H).contains(&phase)
                && flat(h.pos - f.mark).length() < 1.76
                && h.pos.y < 0.78
            {
                target.hurt(now, 26, f.mark);
            }
        }
        // Each unordered pair is considered once in a small fixed pool.
        let mut space = [Vec3::ZERO; 44];
        for (i, a) in f.workers.iter().enumerate().filter(|(_, w)| w.hp > 0) {
            for (j, b) in f
                .workers
                .iter()
                .enumerate()
                .skip(i + 1)
                .filter(|(_, w)| w.hp > 0)
            {
                let d = a.pos - b.pos;
                if d.length_squared() < 0.47 * 0.47 {
                    let push = d.normalize_or(Vec3::X) * (0.47 - d.length()) * 0.7;
                    space[i] += push;
                    space[j] -= push;
                }
            }
        }
        for (w, offset) in f.workers.iter_mut().zip(space) {
            w.advance(hunters, f.pose, now, offset, world, scale);
        }
    }

    // Resolve blade damage before any pulse on the same tick. Reserve outstanding
    // beads so the whole colony does not burn seven cooldowns on a small wound.
    fn mend(&mut self) {
        let skill = self.nurse_heal;
        let now = self.t;
        let mut reserved = 0;
        for w in self.workers.iter_mut().filter(|w| w.channel.is_some()) {
            if self.hp == 0 || self.hp == self.max_hp || !w.in_range(self.pose, skill) {
                w.interrupt(now, skill);
                continue;
            }
            let gained = w.pulse(now, skill).min(self.max_hp - self.hp);
            if gained > 0 {
                self.hp += gained;
                self.healed = self.healed.saturating_add(gained);
                if now - self.last_heal > 0.65 {
                    self.burst = 0;
                }
                self.burst = self.burst.saturating_add(gained);
                self.last_heal = now;
            }
            if let Some(c) = w.channel {
                reserved += (skill.pulses - c.delivered) * skill.hp;
            }
        }
        if self.hp == 0 || self.hp == self.max_hp {
            for w in &mut self.workers {
                w.interrupt(now, skill);
            }
        } else if now >= self.next_channel && self.max_hp - self.hp > reserved {
            let closest = self
                .workers
                .iter_mut()
                .filter(|w| w.channel.is_none() && w.ready <= now && w.in_range(self.pose, skill))
                .min_by(|a, b| {
                    a.pos
                        .distance_squared(self.pose.sac)
                        .total_cmp(&b.pos.distance_squared(self.pose.sac))
                });
            if let Some(w) = closest {
                w.channel = Some(Channel {
                    start: now,
                    delivered: 0,
                    interval: skill.interval,
                });
                self.next_channel = now + skill.interval * 0.55;
            }
        }
    }
}

pub struct Colony {
    gear: Loadout,
    chains: bool,
    world: World,
    field: Field,
    queen: Queen,
    pool: u32,
    pulse: u32,
    hunters: Vec<Hunter>,
    hero_hp: u32,
    round: u32,
    seed: u32,
    over: f32,
    accumulator: f32,
    hero_fx: bool,
    boss_fx: bool,
    camera: Vec3,
    span: f32,
    angle: f32,
    high_view: f32,
    subject: usize,
    hold_until: f32,
}
impl Colony {
    pub fn bind(scene: &mut SceneManager, s: ColonySetup) -> Result<Self, String> {
        let scale = match s.hunters.len() {
            1 => 1,
            2 => 3,
            4 => 6,
            _ => return Err("Expected one, two or four hunters".into()),
        };
        let heal = s.nurse_heal;
        heal.validate()?;
        if s.boss_hp == 0
            || s.hero_hp == 0
            || s.nurses.is_empty()
            || s.nurses.len() != s.links.len()
            || s.nurses.len() > 12
            || s.guards.is_empty()
            || s.guards.len() > 32
        {
            return Err("Invalid colony capacity".into());
        }
        let max_hp = s.boss_hp.checked_mul(scale).ok_or("Queen HP overflow")?;
        let mut ids = vec![s.queen, s.pulse, s.pool];
        ids.extend(&s.guards);
        ids.extend(&s.nurses);
        ids.extend(&s.links);
        for h in &s.hunters {
            ids.extend([h.hero, h.feedback]);
            ids.extend(h.ropes);
            ids.extend(h.blades);
        }
        ids.sort_unstable();
        if ids.windows(2).any(|p| p[0] == p[1]) || ids.iter().any(|&i| scene.model(i).is_none()) {
            return Err("Colony requires unique model handles".into());
        }
        let count = |id: &u32| scene.model(*id).unwrap().asset.nodes.len();
        if s.links.iter().any(|id| count(id) != 2)
            || s.guards.iter().chain(&s.nurses).any(|id| count(id) != 4)
            || s.hunters
                .iter()
                .flat_map(|h| &h.ropes)
                .any(|id| count(id) != super::super::chain::LINKS + 1)
        {
            return Err("Invalid colony mesh rig".into());
        }
        let (world, _) = architecture::bind(Some(s.scenery), s.radius)?;
        let queen = Queen::bind(scene, s.queen)?;
        let workers = s
            .guards
            .into_iter()
            .enumerate()
            .map(|(i, id)| Worker::new(id, None, i))
            .chain(
                s.nurses
                    .into_iter()
                    .zip(s.links)
                    .enumerate()
                    .map(|(i, (id, link))| Worker::new(id, Some(link), i)),
            )
            .collect();
        let hunters = s
            .hunters
            .into_iter()
            .enumerate()
            .map(|(i, s)| Hunter::new(scene, s, i))
            .collect::<Result<Vec<_>, _>>()?;
        for (i, h) in hunters.iter().enumerate() {
            h.rig
                .set_dye(scene, (hunters.len() > 1).then_some(s.hunter_colors[i]));
        }
        let mut battle = Self {
            gear: s.loadout,
            world,
            chains: s.chains,
            field: Field {
                t: 0.,
                pose: Pose::at(0., 0.),
                defense: Defense::default(),
                hp: max_hp,
                max_hp,
                // Lock durability to the starting party, even if a hunter dies.
                guard_max_hp: 14 * scale,
                nurse_max_hp: 18 * scale,
                workers,
                mark: Vec3::ZERO,
                healed: 0,
                nurse_heal: s.nurse_heal,
                next_channel: 0.,
                last_heal: -10.,
                burst: 0,
            },
            queen,
            pool: s.pool,
            pulse: s.pulse,
            hunters,
            hero_hp: s.hero_hp,
            seed: s.seed,
            round: 0,
            over: 0.,
            accumulator: 0.,
            hero_fx: true,
            boss_fx: true,
            camera: Vec3::ZERO,
            span: 9.4,
            angle: 1.07,
            high_view: 0.,
            subject: 0,
            hold_until: 0.,
        };
        battle.reset(scene);
        battle.render(scene);
        Ok(battle)
    }
    pub fn clear(&self, scene: &mut SceneManager) {
        self.queen.flow(scene, None);
        scene.set_emissive_flow(self.pool, None);
        for w in &self.field.workers {
            scene.set_rigid_dissolve(w.id, None);
        }
        for h in &self.hunters {
            h.rig.set_dye(scene, None);
        }
    }
    fn reset(&mut self, scene: &mut SceneManager) {
        self.round += 1;
        self.over = 0.;
        let f = &mut self.field;
        f.t = 0.;
        f.pose = Pose::at(0., 0.);
        f.defense = Defense::default();
        self.queen.step_feet(f.pose, 0., Vec3::ZERO, 0.);
        f.hp = f.max_hp;
        f.healed = 0;
        f.next_channel = 0.;
        f.last_heal = -10.;
        f.burst = 0;
        f.mark = Vec3::ZERO;
        for w in &mut f.workers {
            let hp = if w.link.is_some() {
                f.nurse_max_hp
            } else {
                f.guard_max_hp
            };
            w.reset(&mut self.seed, f.pose, hp);
        }
        for h in &mut self.hunters {
            h.reset(scene, self.hero_hp, &self.gear, &mut self.seed);
        }
        self.camera = Vec3::new(0., 2.15, -1.26);
        self.span = 10.4;
        self.angle = 1.32;
        self.high_view = 0.;
        self.subject = 0;
        self.hold_until = 0.;
    }
    fn tick(&mut self, scene: &mut SceneManager) {
        if self.over > 0. {
            self.over += H;
            if self.over >= 3. {
                self.reset(scene);
                return;
            }
            for h in &mut self.hunters {
                if let Some(c) = &mut h.cable {
                    c.back = true;
                }
                let clock = self.field.t + self.over;
                if h.perch.take().is_some() {
                    h.vel = flat(h.pos - self.field.pose.sac).normalize_or(Vec3::X) * 4.65
                        + Vec3::Y * 1.9;
                }
                h.vel.y -= H * 12.7;
                let stepped = self.world.move_body(h.pos, h.vel * H, 0.42);
                if stepped.grounded {
                    if h.pos.y > 0.001 {
                        h.rig.landing = Some(clock);
                    }
                    h.vel = flat(h.vel) * 0.84;
                }
                h.pos = self.field.pose.outside(stepped.position, 0.09);
                h.stride += flat(h.vel).length() * 9.4 * H;
                if let Some((_, u)) = &mut h.swing {
                    *u += H / 0.49;
                    if *u >= 1. {
                        h.swing = None;
                    }
                }
                h.skills.advance(H);
                h.pose(scene, clock, None);
                h.reel(&self.gear, self.field.pose);
            }
            return;
        }
        let f = &mut self.field;
        f.advance_enemies(&mut self.queen, &mut self.hunters, &self.world, 1.);
        let now = f.t;
        let phase = now.rem_euclid(CYCLE);
        let focus = self
            .hunters
            .iter()
            .position(|h| h.alive())
            .unwrap_or_default();
        let positions: [Vec3; 4] =
            std::array::from_fn(|i| self.hunters.get(i).map_or(BELOW, |h| h.pos));
        for h in &mut self.hunters {
            let mut split = Vec3::ZERO;
            for x in positions {
                let d = h.pos - x;
                if d.length_squared() < 0.42 * 0.42 {
                    split += flat(d) * 6.;
                }
            }
            h.navigate(scene, f, split, &self.world, &self.gear, self.chains);
        }
        if f.hp == 0 || !self.hunters.iter().any(|h| h.alive()) {
            self.over = H;
            for w in &mut f.workers {
                w.channel = None;
            }
            return;
        }
        f.mend();
        // A cutaway to a climber must never retarget the queen's pending wave.
        let ascent = |h: &Hunter| {
            h.alive()
                && h.target == Target::Amber
                && (h.perch.is_some() || h.vel.y > 3. || h.pos.y > 2. && h.vel.y > -3.)
        };
        let current = &self.hunters[self.subject];
        let rider = self
            .hunters
            .iter()
            .position(|h| h.alive() && h.perch.is_some());
        if let Some(slot) = rider {
            if current.perch.is_none() {
                self.subject = slot;
            }
            self.hold_until = now + 0.82;
        } else if !current.alive() || (now >= self.hold_until && !ascent(current)) {
            let next = self.hunters.iter().position(ascent).unwrap_or(focus);
            if next != self.subject {
                self.subject = next;
                self.hold_until = now + 1.46;
            }
        }
        let answering = rider.is_none()
            && f.defense.counter
            && f.defense.shake.is_none()
            && !f.defense.buck
            && (phase >= 4.68 || phase < 2.1);
        let hero = &self.hunters[if answering {
            f.defense.victim
        } else {
            self.subject
        }];
        let center = (f.pose.head + f.pose.sac) * 0.5;
        let approaching = if hero.target == Target::Amber {
            smooth((now - 0.8) / 1.8)
        } else {
            0.
        };
        let close = smooth((now - 2.8) / 2.6).max(approaching);
        let raid = smooth((now - 6.) / 2.).max(approaching);
        let windup = if answering {
            envelope((phase - 4.68).rem_euclid(CYCLE), 0., 1.62, 3.22)
        } else {
            0.
        };
        let mid = center
            .lerp(f.pose.sac, raid * 0.68)
            .lerp(f.pose.head, windup);
        // Lead the ascent, then hold a rear three-quarter view. The camera
        // must not circle rapidly when a hunter crosses the top of the sac.
        let lift = smooth((hero.pos.y + hero.vel.y.max(0.) * 0.18 - 0.68) / 2.45) * raid;
        let shaking = f.defense.shake.is_some();
        let show_back = shaking || rider.is_some();
        self.high_view += (if show_back { 1. } else { lift } - self.high_view)
            * H
            * if show_back { 9.0 } else { 4.65 };
        let high = self.high_view;
        let towards = mid.lerp(hero.pos, close * (0.54 + 0.2 * high));
        let height = 2.06 - 0.88 * close + hero.pos.y * (0.44 + high * 0.22);
        // Keep the pivot in frame. A camera that follows the shell itself
        // cancels out the very lateral movement the spectator needs to see.
        let goal = if show_back {
            let rest = f.pose.root - ray(f.pose.yaw) * 3.8;
            rest.lerp(hero.pos, 0.28)
                .with_y(3.21 + 0.14 * (hero.pos.y - 3.4))
        } else {
            towards.with_y(height)
        };
        self.camera = self.camera.lerp(goal, H * (3.4 + high * 2.6));
        let spread = flat(hero.pos - mid).length();
        let wanted = (5.0 + 0.52 * spread).min(9.8);
        let width = if show_back {
            7.72
        } else {
            wanted + (3.36 + 0.40 * (hero.pos.y - 3.4).max(0.) - wanted) * high + 2.05 * windup
        };
        self.span +=
            H * (if show_back { 7.15 } else { 2.8 }) * (9.5 + (width - 9.5) * close - self.span);
        let orbit = facing(hero.pos - f.pose.sac);
        let flank = if orbit.sin() >= 0. { 1. } else { -1. };
        let ground = turn(orbit + 0.46 * flank, f.pose.yaw + 1.15 * flank, windup * PI);
        let rear = f.pose.yaw
            + if (self.angle - f.pose.yaw).sin() >= 0. {
                2.76
            } else {
                -2.76
            };
        let aim = if show_back {
            rear
        } else if now < 4. && high < 0.1 {
            1.32 + 0.33 * close
        } else {
            turn(ground, rear, high * PI)
        };
        let delta = (aim - self.angle).sin().atan2((aim - self.angle).cos());
        let limit = if show_back { 1.65 } else { 1.32 };
        self.angle += H * (2.45 * delta).clamp(-limit, limit);
    }
    fn render(&mut self, scene: &mut SceneManager) {
        let f = &self.field;
        let t = f.t + self.over;
        let pose = f.pose;
        let intruder = self
            .hunters
            .iter()
            .filter(|h| h.alive())
            .min_by(|a, b| {
                a.pos
                    .distance_squared(pose.sac)
                    .total_cmp(&b.pos.distance_squared(pose.sac))
            })
            .map(|h| h.pos);
        let warning = f.draw_enemies(
            scene,
            &mut self.queen,
            self.pool,
            self.pulse,
            self.over,
            intruder,
            1.,
        );
        for h in &mut self.hunters {
            for (i, &id) in h.ropes.iter().enumerate() {
                if let Some(c) = h.cable.as_ref().filter(|c| c.hand == i) {
                    c.path.draw(scene, id);
                } else {
                    scene.set_object_position(id, BELOW);
                }
            }
            let flash = h.hit.filter(|&(_, at, incoming)| {
                t - at < 0.32 && if incoming { self.boss_fx } else { self.hero_fx }
            });
            h.fx.feedback(
                scene,
                flash.map(|(point, at, _)| (point, t - at)),
                warning.filter(|_| h.slot == 0),
                flash.is_some_and(|(_, _, incoming)| incoming),
            );
        }
    }
    pub fn step(&mut self, scene: &mut SceneManager, dt: f32) -> Result<String, String> {
        if !dt.is_finite() || dt < 0. {
            return Err("Invalid colony time step".into());
        }
        self.accumulator += dt.min(0.12);
        while self.accumulator >= H {
            self.accumulator -= H;
            self.tick(scene);
        }
        self.render(scene);
        Ok(self.status().to_string())
    }
    #[cfg(any(test, target_arch = "wasm32"))]
    pub(crate) fn set_hit_effects(&mut self, hunter: bool, boss: bool) {
        self.hero_fx = hunter;
        self.boss_fx = boss;
    }
    #[cfg(any(test, target_arch = "wasm32"))]
    pub(crate) fn spectator_frame(&self) -> SpectatorFrame {
        SpectatorFrame {
            clock: self.field.t + self.over,
            skills: self.hunters[0].skills.snapshot(),
            partner_skills: std::array::from_fn(|i| {
                self.hunters
                    .get(i + 1)
                    .map(|h| h.skills.snapshot())
                    .unwrap_or_default()
            }),
            seal: BELOW,
            ..Default::default()
        }
    }
    fn status(&self) -> Value {
        let f = &self.field;
        let phase = f.t.rem_euclid(CYCLE);
        let h = self
            .hunters
            .iter()
            .find(|h| h.alive())
            .unwrap_or(&self.hunters[0]);
        let skill = h.skills.snapshot();
        let hooks: u32 = self.hunters.iter().map(|h| h.hooks).sum();
        let hits: u32 = self.hunters.iter().map(|h| h.strikes).sum();
        let received: u32 = self.hunters.iter().map(|h| h.received).sum();
        let weak: u32 = self.hunters.iter().map(|h| h.weak).sum();
        let n = f
            .workers
            .iter()
            .filter(|w| w.link.is_some() && w.hp > 0)
            .count();
        let guards = f
            .workers
            .iter()
            .filter(|w| w.link.is_none() && w.hp > 0)
            .count();
        let casting = f.workers.iter().filter(|w| w.channel.is_some()).count();
        let healing = casting as f32 * f.nurse_heal.hp as f32 / f.nurse_heal.interval;
        let next_ready = f
            .workers
            .iter()
            .filter(|w| w.link.is_some() && w.hp > 0 && w.ready > f.t)
            .map(|w| w.ready - f.t)
            .reduce(f32::min)
            .unwrap_or(0.);
        let recovered = if f.t - f.last_heal < 0.95 && self.over == 0. {
            f.burst
        } else {
            0
        };
        let mut cables = [("idle", 0., 0.); 2];
        if let Some(c) = &h.cable {
            cables[c.hand] = (
                if c.back {
                    "back"
                } else if c.latched.is_some() {
                    "attached"
                } else {
                    "out"
                },
                c.path.length,
                0.,
            );
        }
        let action = if f.hp == 0 {
            "fallen"
        } else if f.defense.shake.is_some() {
            "shake"
        } else if f.defense.counter && (phase >= 4.85 || phase < 0.52) {
            "turn-bite"
        } else if !f.defense.buck && (0.52..2.13).contains(&phase) {
            "mandibles"
        } else if (3.17..4.85).contains(&phase) {
            "brood-wave"
        } else {
            "brood"
        };
        let activity = if h.perch.is_some() {
            "carapace"
        } else if h.swing.is_some() {
            "slash"
        } else if h.cable.is_some() {
            "winch"
        } else if let Target::Ant(i) = h.target {
            if f.workers[i].link.is_some() {
                "raid"
            } else {
                "guard"
            }
        } else {
            "approach"
        };
        // A low three-quarter opening lets the spectator see the feeding
        // hooks spread. Rejoin the live tracking camera before the wing wave.
        let reveal = 1. - smooth((f.t - 1.07) / 2.26);
        let target = self.camera.lerp(Vec3::new(0., 1.94, 1.52), reveal);
        let yaw = self.angle + (0.32 - self.angle) * reveal;
        let span = self.span + (7.2 - self.span) * reveal;
        let tilt = 0.048 + 0.245 * smooth((f.t - 2.) / 3.) + 0.49 * self.high_view - 0.083 * reveal;
        let mut s = json!({"colony":{"nurses":n,"guards":guards,
            "guardMaxHp":f.guard_max_hp,"nurseMaxHp":f.nurse_max_hp,
            "rate":if f.hp==f.max_hp||self.over>0.{0.}else{healing},"healed":f.healed,
            "casting":casting,"nextReady":next_ready,"recentHeal":recovered,
            "turns":f.defense.turns,"counterHits":f.defense.bites,"vaults":self.hunters.iter().map(|h|h.vaults).sum::<u32>(),"topHits":self.hunters.iter().map(|h|h.top_hits).sum::<u32>()},
            "time":f.t,"round":self.round,"over":self.over,"hero":h.hp,"boss":f.hp,"bossMax":f.max_hp,"shield":0,
            "heroAction":activity,"action":action,"heroHits":hits,"bossHits":received,"phase":phase,
            "focusHunter":self.subject,"bossTarget":f.defense.victim,"charge":skill.charged,"empower":skill.empowered,
            "hunter":h.pos.to_array(),"cables":cables,"hookUses":hooks,"grappling":h.cable.is_some(),
            "weakHits":weak,"weakHit":f.t-h.last_weak<0.39,"airHits":h.air,"speed":h.vel.length(),
            "target":target.to_array(),"yaw":yaw,"span":span,"tilt":tilt,
            "wide":{"target":[0.,2.15,-1.26],"yaw":1.39,"tilt":0.054,"span":10.25}});
        let flags = json!({"slow":0,"wipe":0,"cut":0,"bank":0,"hurt":0,"nape":0,"grip":null,"grips":[],"gripAge":5,"grippedSeal":false,"airHit":null,"arc":0,"brace":0,"tugging":false,"tugs":0,
            "early":0,"dashes":0,"escapes":0,"escaping":false,"opening":false,"dodgeCount":0,
            "lettering":null,"retort":null,"quip":null,"destroyedBlocks":0,"buildingHooks":0});
        if let (Value::Object(state), Value::Object(flags)) = (&mut s, flags) {
            state.extend(flags);
        }
        if self.hunters.len() > 1 {
            s["team"]=Value::Array(self.hunters.iter().map(|h|json!({"position":h.pos.to_array(),"hp":h.hp,"hits":h.strikes,
                "weakHits":h.weak,"hookUses":h.hooks,"empower":h.skills.snapshot().empowered,"charge":h.skills.snapshot().charged})).collect());
        }
        s
    }
    #[cfg(any(test, target_arch = "wasm32"))]
    pub(crate) fn debug_shapes(&self, vp: Mat4, width: f32, height: f32, mask: u32) -> String {
        use super::super::wire::Wire;
        let mut wire = Wire::new(vp, width, height);
        let mut layers = Vec::new();
        let mut add =
            |w: &mut Wire, kind: &str| layers.push(json!([kind, w.take(), w.take_fill()]));
        let p = self.field.pose;
        if mask & 3 != 0 {
            for amber in [false, true] {
                let s = p.shell(amber);
                for axis in 0..3 {
                    let point = |i: usize| {
                        let (u, v) = (i as f32 * TAU / 32.).sin_cos();
                        let d = [
                            Vec3::new(0., u, v),
                            Vec3::new(u, 0., v),
                            Vec3::new(u, v, 0.),
                        ][axis];
                        s.center + s.rotation * (s.radii * d)
                    };
                    for i in 0..32 {
                        wire.line(point(i), point(i + 1));
                    }
                }
                add(&mut wire, if amber { "weak" } else { "grip" });
            }
            for h in &self.hunters {
                if let Some(c) = &h.cable {
                    wire.sphere(c.anchor, 0.085);
                }
            }
            add(&mut wire, "grip");
        }
        for w in self.field.workers.iter().filter(|w| w.hp > 0) {
            let (a, b) = w.segment();
            if mask & 1 != 0 {
                wire.capsule(a, b, ANT_RADIUS);
            }
            if mask & 8 != 0 && w.channel.is_some() {
                wire.line(w.pos, p.sac);
            }
            if mask & 8 != 0 && w.bite.is_some() {
                wire.sphere(w.pos, 0.57);
            }
        }
        add(&mut wire, "body");
        if mask & 1 != 0 {
            for h in &self.hunters {
                wire.capsule(h.pos + Vec3::Y * 0.08, h.pos + Vec3::Y * 0.34, 0.073);
            }
            add(&mut wire, "hunter");
        }
        if mask & 4 != 0 {
            for h in &self.hunters {
                for (a, b) in h.blades {
                    wire.capsule(a, b, 0.018);
                }
            }
            add(&mut wire, "weapon");
        }
        if mask & 8 != 0 {
            let phase = self.field.t.rem_euclid(CYCLE);
            if (3.17..4.7).contains(&phase) {
                wire.sector(self.field.mark, 1.76, 0.78, 0., PI);
            }
            if !self.field.defense.buck && (0.52..2.13).contains(&phase) {
                for jaw in p.jaws(self.field.t) {
                    for edge in jaw.windows(2) {
                        wire.capsule(edge[0], edge[1], 0.17);
                    }
                }
            }
            add(&mut wire, "danger");
        }
        if mask & 16 != 0 {
            for w in self.field.workers.iter().filter(|w| w.hp > 0) {
                let Box3(a, b) = Box3::segment(w.segment(), ANT_RADIUS);
                wire.aabb(a, b);
            }
            add(&mut wire, "box");
        }
        json!({"paths":layers,"pick":false,"trace":null,"measure":null}).to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::attack::tests::load;
    fn setup(scene: &mut SceneManager, chains: bool, count: usize) -> ColonySetup {
        let mut data = super::super::tests::setup(scene, "tachi", chains, 17);
        let map = std::fs::read_to_string("examples/thalassa-attacks/cathedral.json").unwrap();
        let mut hunters = vec![HunterSpec {
            hero: data.hero,
            blades: data.blades,
            ropes: data.ropes,
            feedback: data.feedback,
        }];
        for _ in 1..count {
            hunters.push(HunterSpec {
                hero: load(scene, "thalassa-attacks/duelist"),
                blades: [
                    load(scene, "thalassa/blade-left"),
                    load(scene, "thalassa/blade-right"),
                ],
                ropes: [
                    load(scene, "thalassa-attacks/chain"),
                    load(scene, "thalassa-attacks/chain"),
                ],
                feedback: load(scene, "thalassa-attacks/ember"),
            });
        }
        let rules: Value =
            serde_json::from_str(include_str!("../examples/thalassa-attacks/duel.json")).unwrap();
        let brood = &rules["brood"];
        let roster = &brood["byHunters"][count.to_string()];
        let guards = roster["guards"].as_u64().unwrap();
        let nurses = roster["nurses"].as_u64().unwrap();
        let mut model = |name: &str| load(scene, &format!("thalassa-attacks/amber-{name}"));
        ColonySetup {
            queen: model("queen"),
            pool: model("pool"),
            pulse: data.pulse,
            guards: (0..guards).map(|_| model("guard")).collect(),
            nurses: (0..nurses).map(|_| model("nurse")).collect(),
            links: (0..nurses).map(|_| model("silk")).collect(),
            hunters,
            hunter_colors: data.hunter_colors.take().unwrap(),
            loadout: data.loadout,
            hero_hp: data.hero_hp,
            boss_hp: serde_json::from_value(brood["hp"].clone()).unwrap(),
            nurse_heal: serde_json::from_value(brood["nurseHeal"].clone()).unwrap(),
            chains,
            seed: 17,
            scenery: serde_json::from_str(&map).unwrap(),
            radius: 70.,
        }
    }
    #[test]
    fn amber_spectator_tracks_partner_skills_and_shell() {
        let mut scene = SceneManager::default();
        let s = setup(&mut scene, true, 2);
        let mut duel = Colony::bind(&mut scene, s).unwrap();
        duel.set_hit_effects(false, true);
        assert!(!duel.hero_fx && duel.boss_fx);
        duel.hunters[1].skills.restart_left = 1.25;
        let frame = duel.spectator_frame();
        assert_eq!(frame.partner_skills[0].restart_left, 1.25);
        assert_eq!(frame.partner_skills[1].restart_left, 0.);
        let vp =
            Mat4::from_scale_rotation_translation(Vec3::splat(0.01), Quat::IDENTITY, Vec3::Z * 0.5);
        let json = duel.debug_shapes(vp, 800., 800., 1);
        let layers = serde_json::from_str::<Value>(&json).unwrap();
        assert!(!layers["paths"].as_array().unwrap().is_empty());
    }
    #[test]
    fn amber_raid() {
        let mut scene = SceneManager::default();
        let s = setup(&mut scene, true, 1);
        let mut duel = Colony::bind(&mut scene, s).unwrap();
        for i in 0..5400 {
            duel.tick(&mut scene);
            if i % 180 == 0 || duel.over > 0. {
                duel.render(&mut scene);
                let h = &duel.hunters[0];
                let f = &duel.field;
                println!(
                    "t {:.1} HP {} boss {} heals {} kills {} hits {} weak {} grabs {} at {:.1?}",
                    f.t,
                    h.hp,
                    f.hp,
                    f.healed,
                    h.kills,
                    h.strikes,
                    h.weak,
                    h.hooks,
                    h.pos.to_array()
                );
            }
            if duel.over > 0. {
                break;
            }
        }
        let h = &duel.hunters[0];
        assert!(h.vaults > 0 && h.top_hits > 0);
        println!("solo {}", duel.status()["colony"]);
        assert!(
            duel.field.healed > 0 && h.kills > 0 && h.received > 0 && h.hooks > 0 && h.weak > 0
        );
        assert!(duel.over > 0.);
        for _ in 0..180 {
            duel.tick(&mut scene);
        }
        assert!(duel.hunters[0].pos.y < 0.02);
        for _ in 0..91 {
            duel.tick(&mut scene);
        }
        assert_eq!(duel.round, 2);
        assert_eq!(duel.field.hp, 1000);
        assert!(duel.field.workers.iter().all(|w| w.hp > 0));
    }

    #[test]
    fn amber_hook_visibility() {
        for step in 0..90 {
            let pose = Pose::at(step as f32 * 0.07, 0.);
            let s = pose.shell(true);
            let dir = ray(step as f32 * 0.123);
            let wrist = flat(s.center) + dir * 4.3 + Vec3::Y * 0.25;
            let anchor = rig::purchase(s, wrist).unwrap();
            let local = |v| (s.rotation.inverse() * (v - s.center)) / s.radii;
            assert!((local(anchor).length() - 1.).abs() < 1e-5);
            assert!(local(anchor).dot(local(wrist)) >= 1.);
            assert!(anchor.y > s.center.y);
            assert!(rig::purchase(s, s.center).is_none());
        }
    }

    #[test]
    fn amber_rear_counter() {
        let mut scene = SceneManager::default();
        let data = setup(&mut scene, true, 1);
        let mut duel = Colony::bind(&mut scene, data).unwrap();
        for dodge in [false, true] {
            duel.reset(&mut scene);
            let f = &mut duel.field;
            for w in &mut f.workers {
                w.hp = 0;
                w.channel = None;
            }
            f.t = 4.26;
            f.pose = Pose::at(f.t, 0.);
            let mut committed = None;
            let mut peak = 0.0f32;
            for _ in 0..290 {
                // Script a ground target beyond the tip of the sac.
                let h = &mut duel.hunters[0];
                h.pos = Vec3::new(0.35, 0., -6.60);
                if dodge {
                    h.pos.x += ((duel.field.t - 6.91) * 6.0).clamp(0., 2.8);
                }
                h.vel = Vec3::ZERO;
                h.cable = None;
                h.perch = None;
                duel.tick(&mut scene);
                let p = duel.field.pose;
                peak = peak.max(p.yaw.abs());
                if duel.field.t > 6.91 {
                    let fixed = *committed.get_or_insert(p.yaw);
                    assert!((p.yaw - fixed).abs() < 0.001);
                }
            }
            println!(
                "rear dodge={dodge} yaw {peak} counters {} hp {}",
                duel.field.defense.bites, duel.hunters[0].hp
            );
            assert!(peak > 2.8);
            assert_eq!(duel.field.defense.bites, if dodge { 0 } else { 1 });
        }
    }

    #[test]
    fn amber_flank_shake_keeps_footing_until_release() {
        let mut scene = SceneManager::default();
        let data = setup(&mut scene, true, 4);
        let mut duel = Colony::bind(&mut scene, data).unwrap();
        for sign in [-1., 1.] {
            duel.reset(&mut scene);
            duel.field.t = 2.43;
            let shell = duel.field.pose.shell(true);
            for (slot, z) in [(1, -0.45), (3, 0.29)] {
                let local = Vec3::new(0.21 * sign, 1., z).normalize();
                let h = &mut duel.hunters[slot];
                h.pos = shell.center + shell.rotation * (local * shell.radii);
                h.perch = Some(local);
                h.target = Target::Amber;
                h.next_swing = 10.;
            }
            // The chosen bite target is on the floor, two flankers are not.
            for tick in 0..41 {
                if tick == 40 {
                    // Hold a known pair of contact points on the final tick.
                    // Ordinary lane steering otherwise swaps their z order.
                    let shell = duel.field.pose.shell(true);
                    for (slot, z) in [(1, -0.45), (3, 0.29)] {
                        let local = Vec3::new(0.21 * sign, 1., z).normalize();
                        let h = &mut duel.hunters[slot];
                        h.perch = Some(local);
                        h.pos = shell.center + shell.rotation * (local * shell.radii);
                    }
                }
                if tick == 19 {
                    for slot in [1, 3] {
                        duel.hunters[slot].swing = Some((1, 0.));
                    }
                }
                duel.tick(&mut scene);
                let p = duel.field.pose;
                assert_eq!(duel.field.defense.victim, 0);
                if tick == 27 {
                    assert!(p.twist * sign > 0.15);
                }
                if tick < 40 {
                    let h = &duel.hunters[1];
                    let local = h.perch.expect("release before reversal");
                    let s = p.shell(true);
                    assert!(h
                        .pos
                        .abs_diff_eq(s.center + s.rotation * (local * s.radii), 0.0001));
                }
            }
            assert!(duel.field.pose.twist * sign < -0.26);
            let tail = &duel.hunters[1];
            let base = &duel.hunters[3];
            assert!(tail.perch.is_none() && base.perch.is_none());
            assert!(
                tail.vel.x * sign > base.vel.x * sign && base.vel.x * sign > 1.,
                "tail {:?} base {:?}",
                tail.vel,
                base.vel
            );
            assert_eq!(tail.hp, duel.hero_hp - 10);
            let vx = tail.vel.x;
            for _ in 0..29 {
                duel.tick(&mut scene);
            }
            assert_eq!(duel.hunters[1].hp, duel.hero_hp - 10);
            assert!((duel.hunters[1].vel.x - vx).abs() < 0.001);
        }
    }

    #[test]
    fn amber_wing_warning() {
        let mut scene = SceneManager::default();
        let data = setup(&mut scene, true, 1);
        let mut duel = Colony::bind(&mut scene, data).unwrap();
        for ready in [true, false] {
            duel.reset(&mut scene);
            let f = &mut duel.field;
            f.t = 3.92;
            let h = &mut duel.hunters[0];
            h.perch = Some(Vec3::Y);
            h.target = Target::Amber;
            if !ready {
                h.swing = Some((1, 0.17));
            }
            for _ in 0..18 {
                duel.tick(&mut scene);
            }
            let h = &duel.hunters[0];
            assert!(h.perch.is_none() && h.pos.y > 3.);
            assert_eq!(
                h.hp,
                if ready {
                    duel.hero_hp
                } else {
                    duel.hero_hp - 10
                }
            );
        }
    }

    #[test]
    fn amber_water_follows_sac() {
        let mut scene = SceneManager::default();
        let s = setup(&mut scene, true, 1);
        let pool = s.pool;
        let mut duel = Colony::bind(&mut scene, s).unwrap();
        let flow = |sc: &SceneManager| sc.model(pool).unwrap().emissive_flow.unwrap();
        let initial = flow(&scene);
        assert!(initial.2 > 0.);
        duel.field.t = 0.54;
        duel.field.pose.yaw = 1.4;
        duel.field.pose.root = Vec3::new(1.2, 0., 0.6);
        duel.render(&mut scene);
        let quiet = flow(&scene);
        assert_ne!(initial, quiet);
        let pos = scene.objects()[&pool].transform.position;
        let pose = Pose::oriented(0.54, 0., duel.field.pose.root, 1.4, 0., false);
        assert!(flat(pos - pose.sac).length() < 1e-4);
        duel.field.last_heal = duel.field.t;
        duel.render(&mut scene);
        assert!(flow(&scene).2 > quiet.2);
        let flash = flow(&scene);
        duel.render(&mut scene);
        assert_eq!(flow(&scene), flash);
        duel.field.hp = 0;
        duel.over = 1.6;
        duel.render(&mut scene);
        assert_eq!(scene.objects()[&pool].transform.position, BELOW);
        duel.reset(&mut scene);
        duel.render(&mut scene);
        assert_eq!(flow(&scene), initial);
        duel.clear(&mut scene);
        assert!(scene.model(pool).unwrap().emissive_flow.is_none());
    }
    #[test]
    fn amber_nurse_cooldown() {
        let mut scene = SceneManager::default();
        let mut s = setup(&mut scene, true, 1);
        let sac = s.queen;
        s.nurses.truncate(1);
        s.links.truncate(1);
        let mut duel = Colony::bind(&mut scene, s).unwrap();
        let f = &mut duel.field;
        f.mend();
        assert!(f.workers.last().unwrap().channel.is_none());
        f.hp -= 60;
        for (t, healed) in [
            (0., 0),
            (0.39, 0),
            (0.41, 4),
            (0.81, 8),
            (1.21, 12),
            (3.99, 12),
        ] {
            f.t = t;
            f.mend();
            assert_eq!(f.healed, healed);
        }
        let nurse = f.workers.last().unwrap();
        assert!(nurse.channel.is_none() && nurse.ready > 4.);
        f.t = 4.02;
        f.mend();
        assert!(f.workers.last().unwrap().channel.is_some());
        let home = f.workers.last().unwrap().pos;
        f.workers.last_mut().unwrap().pos = Vec3::splat(35.);
        f.t = 4.5;
        f.mend();
        assert!(f.workers.last().unwrap().channel.is_none());
        f.workers.last_mut().unwrap().pos = home;
        f.t = 6.;
        f.mend();
        assert_eq!(f.healed, 12);
        f.t = 7.4;
        f.mend();
        f.hp = f.max_hp - 1;
        f.t = 7.85;
        f.mend();
        assert_eq!(f.hp, f.max_hp);
        assert_eq!(f.healed, 13);
        assert!(f.workers.last().unwrap().channel.is_none());
        f.t = 11.;
        f.hp = 0;
        f.mend();
        assert_eq!(f.hp, 0);
        duel.reset(&mut scene);
        assert_eq!(duel.field.healed, 0);
        assert_eq!(duel.field.workers.last().unwrap().ready, 0.);
        duel.field.t = 0.25;
        duel.field.last_heal = 0.25;
        duel.render(&mut scene);
        let flow = scene.model(sac).unwrap().emissive_flow.unwrap();
        assert_eq!((flow.1, flow.2), (0.25, 1.));
        duel.clear(&mut scene);
        assert!(scene.model(sac).unwrap().emissive_flow.is_none());
    }
    #[test]
    fn amber_worker_death() {
        let mut scene = SceneManager::default();
        let data = setup(&mut scene, true, 1);
        let mut duel = Colony::bind(&mut scene, data).unwrap();
        let f = &mut duel.field;
        let live_id = f.workers[0].id;
        let nurse = f.workers.last_mut().unwrap();
        let id = nurse.id;
        let thread_id = nurse.link.unwrap();
        nurse.channel = Some(Channel {
            start: 0.,
            delivered: 0,
            interval: 0.4,
        });
        nurse.interrupt(0., f.nurse_heal);
        assert!(nurse.channel.is_none());
        nurse.hp = 0;
        nurse.dead = 0.;
        nurse.channel = None;
        for t in [0., 0.22, 0.65, 1.3, 2.0] {
            nurse.draw(&mut scene, f.pose, t, 1.);
            assert_eq!(scene.objects()[&thread_id].transform.position, BELOW);
            assert_eq!(scene.objects()[&id].transform.scale, Vec3::ONE);
            assert!(scene.model(live_id).unwrap().rigid_dissolve.is_none());
            if t < 0.8 {
                assert!(scene.model(id).unwrap().rigid_dissolve.is_none());
            } else if t < 1.7 {
                assert!(scene.model(id).unwrap().rigid_dissolve.is_some());
            } else {
                assert_eq!(scene.objects()[&id].transform.position, BELOW);
            }
        }
        duel.reset(&mut scene);
        duel.render(&mut scene);
        assert!(scene.model(id).unwrap().rigid_dissolve.is_none());
        assert_ne!(scene.objects()[&id].transform.position, BELOW);
    }
    #[test]
    fn amber_jaw_clearance() {
        for i in 0..540 {
            let t = i as f32 * H;
            for k in [0., 0.5, 1.] {
                let pose = Pose::at(t, k);
                for jaw in pose.jaws(t) {
                    for tooth in jaw {
                        assert!(tooth.y >= 0.02, "{tooth:?} at {t}");
                    }
                }
            }
        }
    }

    #[test]
    fn amber_reinforcements_and_floor_mode() {
        for (n, chains, scale, guards, nurses) in [
            (1, false, 1, 12, 7),
            (2, true, 3, 15, 8),
            (4, true, 6, 18, 9),
        ] {
            let mut scene = SceneManager::default();
            let s = setup(&mut scene, chains, n);
            let mut battle = Colony::bind(&mut scene, s).unwrap();
            let check_hp = |battle: &Colony| {
                assert_eq!(battle.field.hp, 1000 * scale);
                assert_eq!(battle.field.max_hp, 1000 * scale);
                assert_eq!(battle.field.workers.len(), guards + nurses);
                assert_eq!(
                    battle
                        .field
                        .workers
                        .iter()
                        .filter(|w| w.link.is_some())
                        .count(),
                    nurses
                );
                for w in &battle.field.workers {
                    assert_eq!(w.hp, scale * if w.link.is_some() { 18 } else { 14 });
                }
                let hud = battle.status();
                assert_eq!(hud["colony"]["guards"], guards);
                assert_eq!(hud["colony"]["nurses"], nurses);
                assert_eq!(hud["colony"]["guardMaxHp"], 14 * scale);
                assert_eq!(hud["colony"]["nurseMaxHp"], 18 * scale);
                assert_eq!(battle.field.nurse_heal.hp, 4);
                assert!(battle.hunters.iter().all(|h| h.hp == 148));
            };
            check_hp(&battle);
            let mut interrupted = false;
            for i in 0..8100 {
                battle.tick(&mut scene);
                if i % 90 == 0 {
                    battle.render(&mut scene);
                }
                let f = &battle.field;
                if !f.workers.iter().any(|w| w.channel.is_some()) {
                    interrupted = true
                }
                if battle.over > 0. {
                    break;
                }
            }
            let v = battle.status();
            println!(
                "amber n {n} chains {chains} end {}, t {} hp {}, {}, {}",
                v["over"], v["time"], v["hero"], v["boss"], v["colony"]
            );
            for h in &battle.hunters {
                println!(
                    "slot {} hooks {} landings {} dorsal hits {}",
                    h.slot, h.hooks, h.vaults, h.top_hits
                );
                assert_eq!(h.vaults > 0, chains);
                assert_eq!(h.top_hits > 0, chains);
            }
            assert_eq!(v["hookUses"].as_u64().unwrap() > 0, chains);
            assert!(battle.over > 0. && interrupted);
            battle.reset(&mut scene);
            check_hp(&battle);
        }
    }
}
