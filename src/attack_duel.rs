//! One giant and one, two or four autonomous hunters. All distances are in metres, all clocks in
//! simulation seconds. No damage is scheduled by the presentation layer.
use super::{
    armor::{Armor, Cast, ARMOR_NODES},
    chain::{Route, Shell},
    contact,
    fx::Effects,
    hero::Hero,
    smooth, Attack, Clip, Key, SceneManager, StrikeKind, Vitals, Weapon,
};
use crate::{
    rim_game::{
        duel::{SkillButton, SkillState},
        loadout::Loadout,
    },
    rim_movement::{Bounds, Plane, Player, Shape, World},
};
use glam::{Quat, Vec3};
#[path = "attack_colony.rs"]
pub mod colony;
#[path = "attack_contacts.rs"]
mod contacts;
use contacts::*;
#[path = "attack_aim.rs"]
mod aim;
#[path = "attack_architecture.rs"]
mod architecture;
#[path = "attack_dash.rs"]
mod dash;
#[cfg(any(test, target_arch = "wasm32"))]
#[path = "attack_debug.rs"]
mod debug;
#[path = "attack_destruction.rs"]
mod destruction;
#[path = "attack_footwork.rs"]
mod footwork;
#[path = "attack_throw.rs"]
mod hand;
#[path = "attack_shot.rs"]
mod shot;
#[cfg(any(test, target_arch = "wasm32"))]
pub(crate) use shot::{Approach, PageCut, Stroke};
#[cfg(any(target_arch = "wasm32", feature = "native-render"))]
#[path = "attack_tracked.rs"]
pub(crate) mod tracked;
use hand::{blend_entry, Counter, Throw};
use serde::Deserialize;
use serde_json::{json, Value};
use std::f32::consts::{PI, TAU};
pub(crate) const MAX_HUNTERS: usize = 4;
const H: f32 = 1. / 90.;
const SWING_CLEARANCE: f32 = 1.87;
const MIN_SWING: f32 = 1.13;
const PASS_SECONDS: f32 = 0.34;
const PUSH_OFF: f32 = 0.11;
const PASS_CONTACT: f32 = 0.54 * PASS_SECONDS;
pub(super) const BELOW: Vec3 = Vec3::new(0., -340., 0.);
type Blades = [(Vec3, Vec3); 2];

#[derive(Deserialize)]
pub struct MoveDef {
    id: String,
    clip: Clip,
    effect: Option<u32>,
    damage: u32,
    cooldown: f32,
    range: f32,
}
#[derive(Deserialize, Clone, Copy)]
pub(crate) struct HunterSpec {
    hero: u32,
    pub(crate) blades: [u32; 2],
    ropes: [u32; 2],
    feedback: u32,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Setup {
    #[serde(default)]
    pub(crate) partners: Vec<HunterSpec>,
    #[serde(default)]
    hunter_colors: Option<[[u8; 3]; MAX_HUNTERS]>,
    boss: u32,
    weapon: Weapon,
    weapon_model: Option<u32>,
    hero: u32,
    pub(crate) blades: [u32; 2],
    ropes: [u32; 2],
    feedback: u32,
    seal: u32,
    pulse: u32,
    loadout: Loadout,
    moves: Vec<MoveDef>,
    radius: f32,
    scenery: Option<architecture::Scenery>,
    boss_hp: u32,
    hero_hp: u32,
    chains: bool,
    #[serde(default)]
    hand_throw: bool,
    seed: u32,
}
struct Action {
    id: String,
    pose: Attack,
    damage: u32,
    cooldown: f32,
    ready: f32,
    range: f32,
}
#[derive(Clone, Copy, PartialEq)]
enum Phase {
    Pursue,
    Strike,
    Stomp,
    Throw(Throw),
}
// A real contact, stored in the victim's frame. The load reaches the
// shoulders before the pelvis settles and the neck catches up.
#[derive(Clone, Copy)]
struct Blow {
    at: f32,
    side: f32,
    forward: f32,
    strength: f32,
}
impl Blow {
    fn apply(self, k: &mut Key, now: f32, death: f32) {
        let t = now - self.at;
        if !(0. ..0.48).contains(&t) {
            return;
        }
        let push = self.strength * (1. - death);
        let snap = push * smooth(t / 0.063) * (1. - smooth((t - 0.063) / 0.174));
        let yield_knee = push * smooth((t - 0.022) / 0.129) * (1. - smooth((t - 0.151) / 0.329));
        let chin = push * smooth((t - 0.041) / 0.077) * (1. - smooth((t - 0.118) / 0.217));
        k.hip[0] -= 0.045 * self.side * yield_knee;
        k.hip[1] -= 0.062 * yield_knee;
        k.hip[2] += 0.043 * self.forward * yield_knee;
        k.torso[0] += self.forward * (5.2 * snap + 3.1 * yield_knee);
        k.torso[1] += self.side * (7. * snap - 3. * yield_knee);
        k.torso[2] += self.side * (4. * snap + 2.5 * yield_knee);
        k.torso[3] += self.side * (14. * chin - 6. * snap);
        k.neck = [15. * chin - 5. * snap, self.side * (9. * chin - 5. * snap)];
        k.grip[1] += 0.057 * yield_knee - 0.036 * snap;
    }
}
struct Boss {
    pos: Vec3,
    yaw: f32,
    velocity: Vec3,
    scale: f32,
    nape_depth: f32,
    phase: Phase,
    time: f32,
    walk: Option<footwork::Footwork>,
    index: usize,
    actions: Vec<Action>,
    // A bit per hunter for each strike, reset by the next cast.
    fired: Vec<u8>,
    target: Vec3,
    seen: Vec3,
    motion: Vec3,
    tension: bool,
    // Observed starts of separate climbs. Regripping the same leg during
    // a single swing is not evidence that the hunter repeats a tactic.
    flank_seen: Option<(f32, f32)>,
    last_pull: f32,
    contact_at: f32,
    search_side: f32,
    brace_at: f32,
    brace_side: f32,
    reads: u32,
    think: f32,
    vitals: Vitals,
    blow: Option<Blow>,
    step_side: f32,
    // The same left-arm track serves every skin and interrupts the current clip.
    hand_throw: bool,
    counter_ready: f32,
    previous_counter: Option<Counter>,
    interrupted: Option<Key>,

    last_hit: f32,
}
// A shot from the free wrist keeps its own skinned contact while the
// previous cable is still carrying the hunter around its moving pivot.
struct PlateShot {
    hit: Cast,
    start: Vec3,
    end: Vec3,
}

struct Fighter {
    ropes: [u32; 2],
    feedback: Effects,
    flash: Option<(Vec3, f32)>,
    hurt_at: f32,
    down_at: Option<f32>,
    fall_height: f32,
    hits: u32,
    weak_hits: u32,
    hook_uses: u32,
    body: Hero,
    armor: Armor,
    slot: usize,
    history: [Option<usize>; 3],
    last_grip_was_seal: bool,
    plate: Option<Vec3>,
    relay: Option<PlateShot>,
    crossing: bool,
    aim_local: Vec3,
    end_local: Vec3,
    flank: usize,
    paths: [Route; 2],
    coast: bool,
    detach: bool,
    blocked: f32,
    stroke: Option<f32>,
    last_tug: f32,
    last_escape: f32,
    failed_side: Option<usize>,
    player: Player,
    skills: SkillState,
    vitals: Vitals,
    blades: Blades,
    sweep: Option<Segment>,
    velocity: Vec3,
    yaw: f32,
    stride: f32,
    side: f32,
    advance: f32,
    strafe: f32,
    swing: Option<(usize, f32)>,
    pass: Option<usize>,
    last_cut: f32,
    cut_slot: usize,
    hand: usize,
    landed: bool,
    stagger: f32,
    dodge: f32,
    dash: Option<dash::FloorDash>,
    evade_at: f32,
    masonry_at: f32,
    recharge: f32,
    think: f32,
    attack_cd: f32,
    retreat: f32,
    hook_cd: f32,
    hold: f32,
    latched_at: f32,
    circling: bool,
    line: f32,
    arc: f32,
    transfer_at: f32,
    flight: Vec3,
    last_seal: Vec3,
    seal_speed: Vec3,
    weak_at: f32,
    salvo: u8,
    outbound: [Option<Vec3>; 2],
    last_hit: f32,
    contact_point: Vec3,
    cut_angle: f32,
    trail: shot::TipTrace,
    blade_hit: Option<shot::BladeHit>,
}
#[derive(Default)]
struct Stats {
    hero_hits: u32,
    boss_hits: u32,
    ground_hits: u32,
    air_hits: u32,
    attempts: u32,
    early: u32,
    crossovers: u32,
    charged_weak: u32,
    weak_hits: u32,
    casts: u32,
    dodges: u32,
    dashes: u32,
    building_hooks: u32,
    uses: u32,
    tugs: u32,
    escapes: u32,
    last_damage: f32,
    longest: f32,
}
// A spectator shot, evaluated on the combat clock so stepping or pausing
// preserves the exact pose. Keep tracking the wide shot underneath it.
#[derive(Default)]
struct NapeShot {
    opened: f32,
    brush: f32,
    blend: f32,
    side: f32,
    focus: Vec3,
    seal: Vec3,
    yaw: f32,
    span: f32,
}
impl NapeShot {
    fn track(&mut self, f: &Fighter, g: &Anatomy, now: f32, wide_yaw: f32) {
        let chest = f.player.position + Vec3::Y * 0.215;
        let offset = chest - g.weak;
        let since = now - f.weak_at;
        let attacking = f.latched_seal()
            && offset.length_squared() < 1.45 * 1.45
            && offset.dot(g.rear) > 0.
            && since > 0.7;
        let rear = facing(g.rear);
        if self.blend == 0. {
            if !attacking && since > 0.15 {
                return;
            }
            self.opened = now;
            self.brush = 0.;
            // Stay on the same side of the action through the follow-through.
            self.side = if (wide_yaw - rear).sin() < 0. {
                -1.
            } else {
                1.
            };
            self.yaw = turn(wide_yaw, rear + self.side * 0.64, PI);
        }
        self.blend = if attacking || since <= 0.20 {
            (self.blend + H / 0.21).min(1.)
        } else {
            (self.blend - H / 0.365).max(0.)
        };
        // Ride over the shoulder, then open out to a profile as the
        // blade crosses the neck. Keep the actual impact in the frame
        // even while the head recoils independently of the hunter.
        let arc = if since < 0.65 {
            1.
        } else {
            f.swing.map_or(0., |(_, phase)| smooth(phase / 0.51))
        };
        let bearing = rear + self.side * (0.64 + 0.46 * arc);
        self.yaw = turn(self.yaw, bearing, 3.5 * H);
        let pin = 1. - smooth((since - 0.046) / 0.15);
        self.seal = g.weak.lerp(f.contact_point, pin);
        self.focus = chest.lerp(self.seal, 0.46) - Vec3::Y * 0.015;
        self.span = 0.615 + 0.78 * chest.distance(self.seal);
    }
}
#[cfg(any(test, target_arch = "wasm32"))]
#[derive(Clone, Copy, Default)]
pub(crate) struct SpectatorFrame {
    pub clock: f32,
    pub skills: crate::rim_game::duel::BladeSkills,
    pub partner_skills: [crate::rim_game::duel::BladeSkills; MAX_HUNTERS - 1],
    pub seal: Vec3,
    pub stroke: Stroke,
    pub cut_phase: f32,
    pub ink: f32,
    pub wipe: f32,
    pub impact: f32,
}

pub struct Duel {
    boss: Boss,
    fighter: Fighter,
    partners: Vec<Fighter>,
    hunter_fx: bool,
    boss_fx: bool,
    target_hunter: usize,
    focus_hunter: usize,
    next_target: f32,
    world: World,
    district: Option<Box<destruction::District>>,
    anchors: Vec<Vec3>,
    gear: Loadout,
    chains: bool,
    radius: f32,
    pulse: u32,
    seal: Effects,
    time: f32,
    accumulator: f32,
    rng: u32,
    over: f32,
    round: u32,
    stats: Stats,
    focus: Vec3,
    span: f32,
    camera_angle: f32,
    orbit_tilt: f32,
    nape: NapeShot,
    hurt_at: f32,
    hurt_angle: f32,
    motion: shot::Motion,
}
fn flat(v: Vec3) -> Vec3 {
    v.with_y(0.)
}
fn facing(v: Vec3) -> f32 {
    v.x.atan2(v.z)
}
fn turn(current: f32, target: f32, max: f32) -> f32 {
    current + ((target - current + PI).rem_euclid(TAU) - PI).clamp(-max, max)
}
fn full(hp: u32) -> Vitals {
    Vitals {
        hp,
        max_hp: hp,
        ..Vitals::default()
    }
}
fn roll(seed: &mut u32) -> f32 {
    *seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
    (*seed >> 8) as f32 / 16777216.
}
fn floor(radius: f32) -> Result<World, String> {
    let bounds = Bounds {
        min_x: -radius,
        max_x: radius,
        min_y: -1.,
        max_y: 0.,
        min_z: -radius,
        max_z: radius,
    };
    let planes = [Vec3::X, -Vec3::X, Vec3::Y, -Vec3::Y, Vec3::Z, -Vec3::Z]
        .into_iter()
        .map(|n| Plane {
            x: n.x,
            y: n.y,
            z: n.z,
            d: if n.y > 0. {
                0.
            } else if n.y < 0. {
                1.
            } else {
                radius
            },
        })
        .collect();
    World::new(vec![Shape { bounds, planes }])
}
fn fresh_player(gear: &Loadout) -> Player {
    let mut p = Player::new(Vec3::new(1.2, 0., 5.4));
    p.set_practice();
    p.swing_course = true;
    p.hook_tuning = gear.hooks;
    p
}
impl Action {
    fn bind(
        scene: &mut SceneManager,
        actor: u32,
        weapon: Weapon,
        weapon_model: Option<u32>,
        moves: Vec<MoveDef>,
        ids: &[u32],
    ) -> Result<Vec<Action>, String> {
        let mut actions = vec![];
        for m in moves {
            if m.effect.is_some_and(|id| ids.contains(&id))
                || !(1. ..=40.).contains(&m.range)
                || m.cooldown < 0.
            {
                return Err("Invalid duel move".into());
            }
            let pose = Attack::bind_with_weapon_model(
                scene,
                actor,
                weapon,
                m.clip,
                m.effect,
                weapon_model,
            )?;
            actions.push(Action {
                id: m.id,
                pose,
                damage: m.damage,
                cooldown: m.cooldown,
                ready: 0.,
                range: m.range,
            });
        }
        Ok(actions)
    }
}

impl Boss {
    // All attacks belong to one physical actor. Inertia follows the body
    // through a clip change, even if the previous attack was interrupted.
    fn select_action(&mut self, next: usize) {
        if self.index != next {
            let [old, new] = self.actions.get_disjoint_mut([self.index, next]).unwrap();
            new.pose.inherit_motion(&mut old.pose);
            self.index = next;
        }
    }
    fn new(actions: Vec<Action>, armor: &Armor, target: Vec3, hp: u32, hand_throw: bool) -> Self {
        let unit = actions[0].pose.rig.unit;
        Self {
            pos: Vec3::new(-0.4, 0., -2.9),
            yaw: 0.1,
            velocity: Vec3::ZERO,
            scale: 3.36 / unit,
            nape_depth: armor.nape_depth(NAPE_HEIGHT, unit),
            phase: Phase::Pursue,
            time: 0.,
            walk: None,
            index: 0,
            actions,
            fired: vec![],
            target: Vec3::ZERO,
            seen: target,
            motion: Vec3::ZERO,
            tension: false,
            flank_seen: None,
            last_pull: -10.,
            contact_at: 0.,
            search_side: 1.,
            brace_at: -10.,
            brace_side: 0.,
            reads: 0,
            think: 0.,
            vitals: full(hp),
            blow: None,
            step_side: 1.,
            hand_throw,
            counter_ready: 0.,
            previous_counter: None,
            interrupted: None,
            last_hit: 0.,
        }
    }
}

// Both controllers expose the same observations to the giant. A hidden
// hunter only reveals the pull at the attached end of the chain.
struct Sighting {
    position: Vec3,
    velocity: Vec3,
    tether: Option<(Vec3, Vec3)>,
}

impl Duel {
    pub fn bind(scene: &mut SceneManager, s: Setup) -> Result<Self, String> {
        // Embedded weapons are rigid under joint 15 even on the mirrored axe.
        // A separate mirrored axe would attach to the reaching wrist instead.
        if s.hand_throw && s.weapon_model.is_some() && matches!(s.weapon, Weapon::HookAxe) {
            return Err("Hand counter requires the weapon on the right wrist".into());
        }
        if s.moves.is_empty()
            || !(10. ..=100.).contains(&s.radius)
            || s.hero_hp == 0
            || s.boss_hp == 0
        {
            return Err("Invalid combat setup".into());
        }
        let multiplier = match s.partners.len() {
            0 => 1,
            1 => 3,
            3 => 6,
            _ => return Err("Choose one, two or four hunters".into()),
        };
        let boss_hp = s
            .boss_hp
            .checked_mul(multiplier)
            .ok_or("Boss HP overflow")?;
        let mut ids = vec![
            s.boss,
            s.hero,
            s.feedback,
            s.seal,
            s.pulse,
            s.blades[0],
            s.blades[1],
            s.ropes[0],
            s.ropes[1],
        ];
        ids.extend(s.weapon_model);
        for other in &s.partners {
            ids.extend([other.hero, other.feedback]);
            ids.extend(other.blades);
            ids.extend(other.ropes);
        }
        ids.sort_unstable();
        if ids.windows(2).any(|p| p[0] == p[1]) || ids.iter().any(|id| scene.model(*id).is_none()) {
            return Err("Duel requires distinct model handles".into());
        }
        if s.ropes
            .iter()
            .chain(s.partners.iter().flat_map(|other| other.ropes.iter()))
            .any(|id| scene.model(*id).unwrap().asset.nodes.len() != super::chain::LINKS + 1)
        {
            return Err("Each cable needs a root and 48 independently posed links".into());
        }
        let motion = shot::Motion::new(&s);
        let actions = Action::bind(scene, s.boss, s.weapon, s.weapon_model, s.moves, &ids)?;
        let bind_hunter =
            |scene: &mut SceneManager, rig: HunterSpec, armor: Armor| -> Result<Fighter, String> {
                Ok(Fighter {
                    ropes: rig.ropes,
                    feedback: Effects::new(scene, rig.feedback)?,
                    flash: None,
                    hurt_at: -2.,
                    down_at: None,
                    fall_height: 0.,
                    hits: 0,
                    weak_hits: 0,
                    hook_uses: 0,
                    body: Hero::bind(scene, rig.hero, rig.blades)?,
                    armor,
                    slot: 0,
                    history: [None; 3],
                    last_grip_was_seal: false,
                    plate: None,
                    relay: None,
                    crossing: false,
                    aim_local: Vec3::ZERO,
                    end_local: Vec3::ZERO,
                    flank: 0,
                    paths: [Route::default(); 2],
                    coast: false,
                    detach: false,
                    blocked: 0.,
                    stroke: None,
                    last_tug: -1.,
                    last_escape: -1.,
                    failed_side: None,
                    player: fresh_player(&s.loadout),
                    skills: SkillState::default(),
                    vitals: full(s.hero_hp),
                    blades: [(Vec3::ZERO, Vec3::ZERO); 2],
                    sweep: None,
                    velocity: Vec3::ZERO,
                    yaw: PI,
                    stride: 0.,
                    side: 1.,
                    advance: 0.,
                    strafe: 0.,
                    swing: None,
                    pass: None,
                    last_cut: -2.,
                    cut_slot: 0,
                    hand: 1,
                    landed: false,
                    stagger: 0.,
                    dodge: 0.,
                    dash: None,
                    evade_at: 0.,
                    masonry_at: 0.,
                    recharge: 0.,
                    think: 0.,
                    attack_cd: 0.,
                    retreat: 0.,
                    hook_cd: 0.,
                    hold: 0.,
                    latched_at: 0.,
                    circling: false,
                    line: 0.,
                    arc: 0.,
                    transfer_at: 0.,
                    flight: Vec3::ZERO,
                    last_seal: Vec3::ZERO,
                    seal_speed: Vec3::ZERO,
                    weak_at: -2.,
                    salvo: 0,
                    outbound: [None; 2],
                    last_hit: 0.,
                    contact_point: Vec3::ZERO,
                    cut_angle: 0.,
                    trail: Default::default(),
                    blade_hit: None,
                })
            };
        let armor = Armor::bind(scene, s.boss)?;
        let colors = s.hunter_colors.filter(|_| !s.partners.is_empty());
        let partners = s
            .partners
            .into_iter()
            .map(|rig| bind_hunter(scene, rig, armor.for_partner()))
            .collect::<Result<Vec<_>, _>>()?;
        let fighter = bind_hunter(
            scene,
            HunterSpec {
                hero: s.hero,
                blades: s.blades,
                ropes: s.ropes,
                feedback: s.feedback,
            },
            armor,
        )?;
        let mut boss = Boss::new(
            actions,
            &fighter.armor,
            fighter.player.position,
            boss_hp,
            s.hand_throw,
        );
        if let Some(extra) = &mut boss.actions[0].pose.secondary {
            extra.seed = s.seed;
        }
        let mut scenery = s.scenery;
        let blocks = scenery
            .as_mut()
            .map(|s| std::mem::take(&mut s.blocks))
            .unwrap_or_default();
        let (world, anchors) = architecture::bind(scenery, s.radius)?;
        let district = destruction::District::bind(scene, &world, blocks, 1.)?;
        let mut d = Self {
            boss,
            fighter,
            partners,
            hunter_fx: true,
            boss_fx: true,
            target_hunter: 0,
            focus_hunter: 0,
            next_target: 0.,
            world,
            district,
            anchors,
            gear: s.loadout,
            chains: s.chains,
            radius: s.radius,
            pulse: s.pulse,
            seal: Effects::new(scene, s.seal)?,
            time: 0.,
            accumulator: 0.,
            rng: s.seed,
            over: 0.,
            round: 0,
            stats: Stats::default(),
            focus: Vec3::new(0., 3.2, 0.),
            span: 12.3,
            camera_angle: -1.17,
            orbit_tilt: 0.263,
            nape: NapeShot::default(),
            hurt_at: -2.,
            hurt_angle: 0.,
            motion,
        };
        d.reset(scene);
        d.render(scene)?;
        d.set_hunter_colors(scene, colors);
        Ok(d)
    }

    pub(crate) fn set_hunter_colors(
        &self,
        scene: &mut SceneManager,
        colors: Option<[[u8; 3]; MAX_HUNTERS]>,
    ) {
        for (i, hunter) in std::iter::once(&self.fighter)
            .chain(&self.partners)
            .enumerate()
        {
            hunter.body.set_dye(scene, colors.map(|palette| palette[i]));
        }
    }

    pub fn clear_city(&mut self, scene: &mut SceneManager) {
        if let Some(mut city) = self.district.take() {
            city.clear(scene);
        }
    }

    fn reset(&mut self, scene: &mut SceneManager) {
        if let Some(city) = &mut self.district {
            city.reset(scene, &mut self.world);
        }
        let b = &mut self.boss;
        let f = &mut self.fighter;
        self.round += 1;
        self.over = 0.;
        self.time = 0.;
        self.stats = Stats::default();
        self.focus_hunter = 0;
        self.target_hunter = 0;
        self.next_target = 0.;
        self.hurt_at = -2.;
        b.vitals = full(b.vitals.max_hp);
        b.yaw = 0.1;
        b.pos = Vec3::new(-0.4, 0., -2.9);
        b.phase = Phase::Pursue;
        b.time = 0.;
        b.blow = None;
        b.velocity = Vec3::ZERO;
        b.walk = None;
        b.think = 0.;
        b.last_hit = 0.;
        b.previous_counter = None;
        b.interrupted = None;
        b.counter_ready = 5.2;
        b.select_action(0);
        if let Some(extra) = &mut b.actions[0].pose.secondary {
            extra.seed = self.rng;
        }
        b.fired.clear();
        for action in &mut b.actions {
            action.ready = 0.;
            if let Some(e) = &action.pose.effects {
                scene.set_object_position(e.id, BELOW);
            }
        }
        f.reset_hunter(scene, &self.gear, self.chains, &mut self.rng, 0);
        for (i, other) in self.partners.iter_mut().enumerate() {
            other.reset_hunter(scene, &self.gear, self.chains, &mut self.rng, i + 1);
            other.side = if i % 2 == 0 { -f.side } else { f.side };
        }
        b.seen = f.player.position;
        b.motion = Vec3::ZERO;
        b.tension = false;
        b.flank_seen = None;
        b.last_pull = -10.;
        b.contact_at = 0.;
        b.search_side = 1.;
        b.brace_at = -10.;
        b.brace_side = 0.;
        b.reads = 0;
        b.target = b.seen;
        b.advance_footwork();
        self.focus = Vec3::new(0., 3.1, 0.65);
        self.span = 12.3;
        self.camera_angle = if self.anchors.is_empty() {
            -1.17
        } else {
            -1.53
        };
        self.clear_lens(true);
        self.nape = NapeShot::default();
        self.motion.view = None;
        scene.set_object_position(self.pulse, BELOW);
    }
}

impl Fighter {
    fn reset_hunter(
        &mut self,
        scene: &mut SceneManager,
        gear: &Loadout,
        chains: bool,
        rng: &mut u32,
        slot: usize,
    ) {
        let f = self;
        f.flash = None;
        f.down_at = None;
        f.hurt_at = -2.;
        f.body.wound = None;
        f.body.contact = None;
        f.body.landing = None;
        f.body.release = None;
        f.hits = 0;
        f.weak_hits = 0;
        f.hook_uses = 0;
        f.player = fresh_player(gear);
        f.plate = None;
        f.relay = None;
        f.crossing = false;
        f.sweep = None;
        f.slot = 0;
        f.history = [None; 3];
        f.last_grip_was_seal = false;
        f.flank = 0;
        f.paths = [Route::default(); 2];
        f.coast = false;
        f.detach = false;
        f.blocked = 0.;
        f.stroke = None;
        f.last_tug = -1.;
        f.last_escape = -1.;
        f.failed_side = None;
        f.velocity = Vec3::ZERO;
        f.yaw = PI;
        f.stride = 0.;
        f.side = if roll(rng) < 0.5 { -1. } else { 1. };
        f.advance = 0.;
        f.strafe = 0.;
        f.hand = 1;
        f.stagger = 0.;
        f.vitals = full(f.vitals.max_hp);
        f.swing = None;
        f.pass = None;
        f.last_cut = -2.;
        f.think = 0.11;
        f.evade_at = 0.;
        f.masonry_at = 0.12 + slot as f32 * 0.26;
        f.dodge = 0.;
        f.dash = None;
        f.attack_cd = 0.;
        f.salvo = 0;
        f.retreat = 0.;
        f.last_hit = 0.;
        f.hook_cd = if chains {
            0.49 + roll(rng) * 0.30
        } else {
            f32::INFINITY
        };
        f.outbound = [None; 2];
        f.hold = 0.;
        f.latched_at = 0.;
        f.circling = false;
        f.arc = 0.;
        f.line = 0.;
        f.transfer_at = 0.;
        f.flight = Vec3::ZERO;
        f.last_seal = Vec3::ZERO;
        f.seal_speed = Vec3::ZERO;
        f.weak_at = -2.;
        f.trail = Default::default();
        f.blade_hit = None;
        f.recharge = 0.52;
        f.skills = SkillState::default();
        if slot > 0 {
            // Different approach lanes and launch times keep all four wrists
            // on each flank independent while preserving the original pair.
            f.player.position = match slot {
                1 => Vec3::new(-3.85, 0., 4.1),
                2 => Vec3::new(6.75, 0., 0.6),
                _ => Vec3::new(-7.3, 0., -0.5),
            };
            if slot > 1 {
                f.yaw = facing(Vec3::new(-0.4, 0., -2.9) - f.player.position);
            }
            f.think += 0.08 * slot as f32;
            f.hook_cd += 0.31 * slot as f32;
        }
        f.blades = f.body.pose(
            scene,
            f.player.position,
            f.yaw,
            Vec3::ZERO,
            0.,
            [None; 2],
            [None; 2],
            false,
            0.,
            None,
            None,
            0.,
            0.,
        );
        for id in f.ropes {
            scene.set_object_position(id, BELOW);
        }
    }
}

impl Boss {
    fn read_pull(&mut self, now: f32, anchor: Vec3) {
        let local = Quat::from_rotation_y(-self.yaw) * (anchor - self.pos);
        let fresh = now - self.last_pull > 0.85;
        self.last_pull = now;
        if !fresh || local.x.abs() < 0.22 {
            return;
        }
        let side = local.x.signum();
        if self
            .flank_seen
            .is_some_and(|(at, last)| now - at < 9.0 && last == side)
            && now - self.brace_at > 3.1
            && self.phase != Phase::Stomp
        {
            self.brace_at = now;
            self.brace_side = side;
            self.reads += 1;
        }
        self.flank_seen = Some((now, side));
    }
    fn anticipation(&self, now: f32) -> f32 {
        let t = now - self.brace_at;
        self.brace_side * smooth(t / 0.28) * (1. - smooth((t - 0.78) / 0.31))
    }
    // Score from a delayed sighting (or the pull of a taut chain). No
    // access to the hunter's next attack, cooldowns or destination here.
    fn choose(&self, now: f32, dist: f32, seed: &mut u32) -> Option<usize> {
        let bearing = flat(self.seen - self.pos).normalize_or_zero();
        let outward = self.motion.dot(bearing);
        let lateral = self.motion.dot(Vec3::Y.cross(bearing)).abs();
        let climbing = self.motion.y > 1.15;
        let high = self.seen.y > 2.45;
        let grounded = self.seen.y < 1.24 && !climbing;
        let incoming = outward < -1.15;
        let flank = lateral > 1.35 || self.tension;
        let mut pick = None;
        let mut best = 0.28;
        for (i, a) in self.actions.iter().enumerate() {
            if a.ready > now {
                continue;
            }
            let hit = a.pose.clip.strikes[0];
            let arrival = (dist + outward * hit.at.min(0.68)).max(0.);
            // The head of the extended axe sweeps outside the shaft.
            // Inside that radius, favor a tighter cross / descending cut,
            // or step out before committing to a wide sweep.
            if matches!(a.id.as_str(), "axe-1" | "axe-2" | "spin")
                && arrival < if a.id == "spin" { 2.65 } else { 3.12 }
            {
                continue;
            }
            let can_reach = arrival < a.range + 1.23;
            let fit = (1. - (arrival - a.range).abs() / 4.).max(0.);
            let utility = match a.id.as_str() {
                "heal" => {
                    // A winch from the shoulder takes time, but healing
                    // while the hunter is already high invites interruption.
                    if self.vitals.hp * 2 >= self.vitals.max_hp
                        || self.tension
                        || climbing
                        || dist / (1.8 - outward.min(0.)) < hit.at * 0.89
                    {
                        continue;
                    }
                    3.65
                }
                "ward" => {
                    if self.vitals.shield != 0
                        || self.vitals.hp * 5 >= self.vitals.max_hp * 4
                        || high
                    {
                        continue;
                    }
                    if self.tension || incoming {
                        2.63
                    } else {
                        1.36
                    }
                }
                "cast" if !high && lateral < 2.8 && dist > 3.1 => 1.08 + fit * 0.42,
                // Punish a grounded approach with a projectile and a delayed slam.
                "tide" if grounded && incoming && (4.4..8.4).contains(&dist) => 2.45,
                "meteor" if grounded && lateral < 1.88 && dist > 3.75 && !self.tension => 1.65,
                "bolt" if dist > 2.4 || high => {
                    if lateral < 1.42 || climbing {
                        1.89
                    } else {
                        0.77
                    }
                }
                "nova" if grounded && arrival < 5.36 => {
                    if incoming || dist < 3.86 {
                        2.54
                    } else {
                        1.24
                    }
                }
                "leap" if grounded && (5.0..10.6).contains(&dist) => {
                    if outward > 0.42 {
                        2.97
                    } else {
                        1.48
                    }
                }
                // The tachi commits to a line or an arc. A climbing
                // hunter can clear the low return but risks the rising cut.
                "fangs" if can_reach && !high && arrival > 2. => {
                    if incoming || self.tension {
                        2.45
                    } else {
                        1.18 + fit * 0.64
                    }
                }
                "needle"
                    if !high
                        && dist > 4.65
                        && (3.4..=a.range).contains(&arrival)
                        && lateral < 2.05 =>
                {
                    if outward > 0. || dist > 5.7 {
                        2.96
                    } else {
                        1.38
                    }
                }
                "swallow" if can_reach && (climbing || high || self.tension) => 3.45,
                "silk" if !high && can_reach && (flank || incoming) => 2.53,
                "petal"
                    if grounded
                        && dist > 4.1
                        && (3.7..=a.range).contains(&arrival)
                        && lateral < 2.1 =>
                {
                    2.83
                }
                "fangs" | "needle" | "swallow" | "silk" | "petal" => continue,
                "sunder" | "execution" if grounded && arrival < 6.45 => {
                    if lateral < 1.25 {
                        1.88 + fit * 0.44
                    } else {
                        0.66
                    }
                }
                "cross" | "draw" if !high && can_reach => {
                    if flank {
                        1.9
                    } else {
                        0.78 + fit * 0.56
                    }
                }
                "spin" if can_reach && self.seen.y < 4.2 => {
                    if flank {
                        3.08
                    } else {
                        0.72
                    }
                }
                "thrust" if !high && can_reach && lateral < 1.95 => {
                    if incoming {
                        2.37
                    } else {
                        0.98 + fit * 0.54
                    }
                }
                "rising" if can_reach && (climbing || high || self.tension) => 314. / 100.,
                // Read a closing run from the last sighting. A runner who
                // cuts across the guard instead of coming in can outflank it.
                "parry"
                    if incoming
                        && self.seen.y < 1.8
                        && dist < 5.1
                        && (0.25..3.3).contains(&arrival)
                        && lateral < 2.6 =>
                {
                    3.05
                }
                "sword-3" | "tachi-3" if can_reach && (climbing || high) => 1.87,
                "axe-2" | "sword-2" | "tachi-2" if can_reach && flank && !high => 1.66,
                "staff-2" if grounded && dist < 3.7 => 1.81,
                _ if a.id.contains('-') && can_reach && !high => 0.78 + 0.65 * fit,
                // Data-driven fallback for a new weapon's physical attacks.
                _ if !matches!(
                    a.id.as_str(),
                    "thrust" | "rising" | "spin" | "parry" | "draw" | "cross"
                ) && matches!(hit.kind, StrikeKind::Slash | StrikeKind::Thrust)
                    && can_reach
                    && !high =>
                {
                    0.61 + fit * 0.55
                }
                _ => continue,
            };
            // Predict the crossing from a repeated approach, without
            // bypassing range, cooldown, or the weapon's actual hit window.
            let counter = match a.id.as_str() {
                "parry" | "spin" | "rising" | "nova" | "bolt" | "swallow" | "silk" => {
                    1. + self.anticipation(now).abs() * 0.72
                }
                _ => 1.,
            };
            // The long rising cut and full spin are poor answers once
            // the target is already moving past the weapon. Use the first
            // contact time to favor a short intercept during a close pass.
            let tempo = if dist < 4.8 && (climbing || flank || incoming) {
                (1.0 / hit.at.max(0.35)).powi(2).clamp(0.45, 3.8)
            } else {
                1.
            };
            let score = utility
                * tempo
                * counter
                * (0.84 + 0.32 * roll(seed))
                * if i == self.index && now > 2. {
                    0.51
                } else {
                    1.
                };
            if score > best {
                best = score;
                pick = Some(i);
            }
        }
        pick
    }
    fn guarding(&self) -> bool {
        if self.phase != Phase::Strike {
            return false;
        }
        let a = &self.actions[self.index];
        let h = a.pose.clip.strikes[0];
        a.id == "parry" && (h.start..=h.end).contains(&self.time)
    }
    fn advance(
        &mut self,
        scene: &mut SceneManager,
        f: &Fighter,
        radius: f32,
        now: f32,
        seed: &mut u32,
    ) {
        let observation = (now >= self.think && f.vitals.hp > 0).then(|| {
            let tether = f
                .player
                .hooks
                .iter()
                .position(Option::is_some)
                .filter(|_| f.dash.is_none())
                .map(|i| {
                    let path = &f.paths[i];
                    let end = f.player.hooks[i].unwrap();
                    let tangent = path.sample((path.length - 0.21).max(0.)) - end;
                    (end, tangent.normalize_or_zero() * path.length.min(2.4))
                });
            Sighting {
                position: f.player.position,
                velocity: f.velocity,
                tether,
            }
        });
        self.advance_observed(scene, observation, radius, now, seed);
    }
    fn advance_observed(
        &mut self,
        scene: &mut SceneManager,
        observation: Option<Sighting>,
        radius: f32,
        now: f32,
        seed: &mut u32,
    ) {
        let prev = self.time;
        self.time += H;
        if let Some(f) = observation {
            let to = flat(f.position - self.pos);
            let visible = to
                .normalize_or_zero()
                .dot(Quat::from_rotation_y(self.yaw) * Vec3::Z)
                > -0.18;
            self.tension = f.tether.is_some();
            if let Some((end, _)) = f.tether {
                self.read_pull(now, end);
            }
            if visible {
                self.motion = self.motion.lerp(f.velocity.clamp_length_max(7.), 0.74);
                self.seen = f.position + self.motion * (0.08 + 0.12 * roll(seed));
            } else if let Some((end, tangent)) = f.tether {
                self.seen = end + tangent;
                self.motion *= 0.52;
            } else {
                self.motion *= 0.46;
                self.seen += self.motion * 0.16;
            }
            if visible || self.tension {
                // Remember only the observed crossing. No steering from the
                // hidden hunter's position, landing, or instantaneous velocity.
                self.contact_at = now;
                let bearing = Quat::from_rotation_y(-self.yaw) * (self.seen - self.pos);
                let lateral = Quat::from_rotation_y(-self.yaw) * self.motion;
                let side = bearing.x + lateral.x * 0.35;
                if side.abs() > 0.12 {
                    self.search_side = side.signum();
                }
            }
            self.think = now + 0.18 + 0.09 * roll(seed);
        }
        let delta = flat(self.seen - self.pos);
        let dist = delta.length();
        let lean = self.anticipation(now);
        let face = facing(delta) + 0.38 * lean;
        let missed = (1.09..1.55).contains(&(now - self.brace_at));
        let dir = delta.normalize_or_zero();
        let mut desired = Vec3::ZERO;
        match self.phase {
            Phase::Pursue if now - self.contact_at > 0.60 => {
                // Give a successful flank its opening, then sweep for contact
                // at walking turn speed. No new attack while searching.
                self.vitals.tick(H);
                self.yaw += self.search_side * H * if missed { 0.24 } else { 2.12 };
            }
            Phase::Pursue => {
                self.vitals.tick(H);
                let turning_against_hook = self.seen.y > 1.5;
                self.yaw = turn(
                    self.yaw,
                    face,
                    H * if missed {
                        0.24
                    } else if turning_against_hook {
                        0.48 + lean.abs() * 1.08
                    } else {
                        2.12
                    },
                );
                let ready = !missed && (self.yaw - face).cos() > 0.86 && self.time > 0.34;
                // A loosened tether and a steep descent telegraph a landing.
                // Pick the foot before committing. A second grapple can still
                // carry the hunter clear of the fixed print during wind-up.
                let falling = !self.tension && self.motion.y < -1.6;
                let to_ground = (self.motion.y
                    + (self.motion.y.powi(2) + 19.6 * self.seen.y.max(0.)).sqrt())
                    / 9.8;
                let eta = if falling { to_ground.min(0.65) } else { 0.47 };
                let arrival = Quat::from_rotation_y(-self.yaw) * (delta + flat(self.motion) * eta);
                let foot = Vec3::new(0.68 * arrival.x.signum(), 0., 1.61);
                if ready
                    && (self.seen.y < 1.05 || falling && to_ground < 0.68)
                    && self.motion.y < 1.
                    && arrival.distance(foot) < 2.06
                    && now - self.last_hit > 3.24
                {
                    self.step_side = arrival.x.signum();
                    self.leave_walk(now, None);
                    self.phase = Phase::Stomp;
                    self.time = 0.;
                    self.last_hit = now;
                    self.target = self.pos
                        + Quat::from_rotation_y(self.yaw)
                            * Vec3::new(self.step_side * 0.68, 0., 1.61);
                    self.fired = vec![0];
                } else if let Some(i) = ready.then(|| self.choose(now, dist, seed)).flatten() {
                    self.leave_walk(now, Some(i));
                    self.phase = Phase::Strike;
                    self.select_action(i);
                    self.time = 0.;
                    let a = &mut self.actions[i];
                    a.ready = now + a.cooldown;
                    self.fired = vec![0; a.pose.clip.strikes.len()];
                    self.target = self.seen;
                    let clip = &mut a.pose.clip;
                    let hit = clip.strikes[0];
                    clip.aim_down = 0.;
                    if matches!(a.pose.rig.weapon, Weapon::Tachi) {
                        let approach = self.motion.dot(dir).clamp(-3., 3.);
                        let range = (dist + approach * hit.at.min(0.34)).max(1.7);
                        let height =
                            (self.seen.y + self.motion.y * hit.at.min(0.32)).max(0.) + 0.19;
                        clip.aim_tachi(&a.pose.rig, range / 3.36, height / 3.36);
                    } else if matches!(hit.kind, StrikeKind::Slash | StrikeKind::Thrust) {
                        // Choose the actual edge height once, before wind-up.
                        // The same constrained pose feeds the trail and damage.
                        let future_y =
                            (self.seen.y + self.motion.y * hit.at.min(0.35)).max(0.) + 0.19;
                        let mut best = (f32::INFINITY, 0.);
                        for bend in [0., 0.34, 0.68, 1.02, 1.36] {
                            clip.aim_down = bend;
                            let h = a
                                .pose
                                .rig
                                .pose(clip.at(hit.at), contact(clip, hit.at), false)
                                .1;
                            let error = (h.center.y * self.scale - future_y).abs();
                            if error < best.0 {
                                best = (error, bend);
                            }
                        }
                        clip.aim_down = best.1;
                    }
                    for (pose, hit) in a.pose.impacts.iter_mut().zip(&clip.strikes) {
                        *pose = a
                            .pose
                            .rig
                            .pose(clip.at(hit.at), contact(clip, hit.at), false)
                            .1;
                    }
                } else {
                    let inside = match self.actions[self.index].pose.rig.weapon {
                        Weapon::DoubleAxe | Weapon::HookAxe => 3.38,
                        _ => 2.35,
                    };
                    let space = if dist < inside {
                        -1.95
                    } else if dist > 3.9 {
                        2.15
                    } else {
                        0.
                    };
                    desired = dir * space;
                }
            }
            Phase::Strike => {
                let a = &mut self.actions[self.index];
                let clip = &a.pose.clip;
                let start = clip.strikes[0];
                // Commit before the strike. A late dodge beats the locked attack.
                if self.time < (start.at - 0.32).max(0.1) {
                    // Lead only from the last sighting and lock before
                    // contact. A reversal after commitment beats the lead.
                    let lead = flat(self.motion).clamp_length_max(4.) * 0.26;
                    let aim = facing(delta + lead) + 0.38 * lean;
                    self.yaw = turn(
                        self.yaw,
                        aim,
                        H * if self.seen.y > 1.5 { 0.82 } else { 1.79 },
                    );
                    if self.time < start.at - 0.62 {
                        self.target = self.seen;
                    }
                }
                clip.advance(&mut self.vitals, prev, self.time);
                if self.time >= clip.keys.last().unwrap().t {
                    self.phase = Phase::Pursue;
                    self.time = 0.;
                    if let Some(fx) = a.pose.effects.as_ref() {
                        scene.set_object_position(fx.id, BELOW);
                    }
                }
            }
            Phase::Stomp => {
                self.vitals.tick(H);
                if self.time > 1.57 {
                    self.phase = Phase::Pursue;
                    self.time = 0.;
                }
            }
            Phase::Throw(grab) => {
                self.vitals.tick(H);
                if self.time >= grab.end() {
                    self.phase = Phase::Pursue;
                    self.time = 0.;
                }
            }
        }
        self.velocity = self.velocity.lerp(desired, 0.12);
        self.pos = (self.pos + self.velocity * H).clamp_length_max(radius * 0.45);
    }
    fn base_key(&self, now: f32, death: f32) -> Key {
        let clip = &self.actions[self.index].pose.clip;
        let mut k = clip.at(if self.phase == Phase::Strike {
            self.time
        } else {
            0.
        });
        if self.phase == Phase::Pursue {
            let lean = self.anticipation(now);
            k.torso[1] += lean * 22.;
            k.torso[2] -= lean * 9.;
            k.grip[0] += lean * 0.13;
            k.grip[1] += lean.abs() * 0.15;
            k.hip[1] += 0.012 * (now * 2.7).sin();
            k.grip[1] += 0.013 * (now * 3.).sin();
        } else if self.phase == Phase::Stomp {
            let t = self.time;
            let s = self.step_side;
            let load = smooth(t / 0.49) * (1. - smooth((t - 0.49) / 0.28));
            let plant = smooth(t / 0.74) * (1. - smooth((t - 0.99) / 0.58));
            let weight = smooth((t - 0.49) / 0.32) * (1. - smooth((t - 0.89) / 0.68));
            let foot = if s < 0. { &mut k.left } else { &mut k.right };
            foot[1] =
                0.43 * load + 0.094 * smooth((t - 0.99) / 0.25) * (1. - smooth((t - 1.24) / 0.32));
            foot[2] += (0.48 - foot[2]) * plant;
            foot[0] += (s * 0.202 - foot[0]) * plant;
            k.hip[0] += s * (0.104 * weight - 0.18 * load);
            k.hip[2] += 0.172 * weight;
            k.hip[1] -= 0.179 * weight;
            k.torso[0] += 23. * weight - 10. * load;
            k.grip[1] += 0.22 * load;
            k.torso[2] += s * (10. * load - 8. * weight);
        }
        if let Phase::Throw(grab) = self.phase {
            if let Some(from) = self.interrupted {
                blend_entry(&mut k, from, self.time / 0.26);
            }
            grab.pose(&mut k, self.time, death);
        }
        self.apply_footwork(&mut k);
        if self.phase == Phase::Pursue && self.time < 0. {
            if let Some(from) = self.interrupted {
                blend_entry(&mut k, from, 1. + self.time / 0.31);
            }
        }
        k
    }
    fn key(&self, now: f32, death: f32) -> Key {
        let mut k = self.base_key(now, death);
        if let Some(blow) = self.blow {
            blow.apply(&mut k, now, death);
        }
        if death > 0. {
            // Settle from the current attack into a weighted kneel. A
            // finishing blow can catch a foot high in the middle of a stomp.
            let blend = |from: [f32; 4], to: [f32; 4]| {
                std::array::from_fn(|i| from[i] + (to[i] - from[i]) * death)
            };
            k.hip = blend(k.hip, [0.028, 0.445, -0.063, 8.]);
            k.left = blend(k.left, [-0.24, 0., 0.38, -14.]);
            k.right = blend(k.right, [0.19, 0., -0.44, 24.]);
            k.torso = blend(k.torso, [51., 11., -8., -10.]);
            k.neck[0] += 23. * death;
        }
        k
    }
    // Windup, contact and recovery are distinct. A second sweep
    // remains dangerous until the final active frames have passed.
    fn danger(&self) -> Option<f32> {
        match self.phase {
            Phase::Stomp if self.time < 1.05 => Some((0.77 - self.time).max(0.)),
            Phase::Strike => {
                let a = &self.actions[self.index];
                a.pose
                    .clip
                    .strikes
                    .iter()
                    .skip(usize::from(a.id == "parry"))
                    .find(|h| {
                        h.end > self.time && !matches!(h.kind, StrikeKind::Ward | StrikeKind::Heal)
                    })
                    .map(|h| (h.at - self.time).max(0.))
            }
            _ => None,
        }
    }
    fn geom(&self, key: Key) -> Anatomy {
        let a = &self.actions[self.index].pose;
        let t = if matches!(self.phase, Phase::Throw(_)) {
            0.
        } else {
            self.time
        };
        let (j, h) = a.rig.pose(key, contact(&a.clip, t), true);
        let q = Quat::from_rotation_y(self.yaw);
        let world = |p: Vec3| self.pos + q * (p * self.scale);
        let mut bones = [Vec3::ZERO; 16];
        let mut rotations = [Quat::IDENTITY; 16];
        for (n, p) in super::PARENTS.into_iter().enumerate() {
            bones[n + 1] = bones[p] + rotations[p] * j[n + 1].translation;
            rotations[n + 1] = rotations[p] * j[n + 1].rotation;
        }
        let head = world(bones[3]);
        // The warden wears a raised clasp. Other rigs can have a much
        // thinner neck. The contact patch moves with every chest turn.
        let rear = q * rotations[2] * Vec3::NEG_Z;
        let weak = world(bones[2])
            + q * rotations[2] * Vec3::new(0., NAPE_HEIGHT * 3.36, -self.nape_depth * 3.36);
        let anchor = [world(bones[7]), world(bones[13])];
        let center = self.pos + q * (h.center * 3.36);
        let blade = match a.rig.weapon {
            Weapon::Tachi => (
                center - q * h.shaft * ((super::TACHI_TIP - 0.13) * 3.36),
                center,
            ),
            Weapon::Sword => (center - q * h.shaft * 3.23, center),
            Weapon::Staff => (center - q * h.shaft * 1.85, center + q * h.shaft * 0.49),
            _ => (center - q * h.edge * 0.28, center + q * h.edge * 1.07),
        };
        let chest = q * rotations[2];
        let width = (anchor[0].distance(anchor[1]) * 0.5).clamp(0.7, 1.05);
        Anatomy {
            body: Body::from_points(
                super::body_points(bones.map(world), rotations.map(|r| q * r), 3.36),
                3.36,
            ),
            armor_frames: std::array::from_fn(|i| {
                glam::Mat4::from_scale_rotation_translation(
                    Vec3::splat(self.scale),
                    q * rotations[ARMOR_NODES[i]],
                    world(bones[ARMOR_NODES[i]]),
                )
            }),
            shell: Shell {
                center: world(bones[2]) + chest * Vec3::new(0., 0.65, 0.06),
                rotation: chest,
                // Keep the rear of the wrapping proxy inside the mounted seal.
                radii: Vec3::new(
                    width + 0.07,
                    1.42,
                    (width * 0.81).min(self.nape_depth * 3.36 + 0.11),
                ),
            },
            plates: std::array::from_fn(|i| {
                let r = q * rotations[super::ARMS[i]];
                Shell {
                    center: anchor[i]
                        + r * Vec3::new(if i == 0 { -0.185 } else { 0.185 }, -0.007, 0.059),
                    rotation: r,
                    radii: Vec3::new(0.57 * width / 0.92, 0.53, 0.5),
                }
            }),
            head,
            // End the drawn stroke inside the collar, following the chest bone.
            weak,
            rear,
            anchor,
            blade,
            hip: world(bones[1]),
            knees: [world(bones[5]), world(bones[11])],
            feet: [world(bones[6]), world(bones[12])],
        }
    }
}
const NAPE_HEIGHT: f32 = 5.55 / 3.36 - 1.19;
struct Anatomy {
    body: Body,
    armor_frames: [glam::Mat4; 15],
    shell: Shell,
    plates: [Shell; 2],
    head: Vec3,
    weak: Vec3,
    rear: Vec3,
    anchor: [Vec3; 2],
    blade: (Vec3, Vec3),
    hip: Vec3,
    knees: [Vec3; 2],
    feet: [Vec3; 2],
}
fn point_to_segment(p: Vec3, s: Segment) -> f32 {
    closest(p, s).distance(p)
}
fn closest(p: Vec3, (a, b): Segment) -> Vec3 {
    let ab = b - a;
    a + ab * ((p - a).dot(ab) / ab.length_squared().max(1e-6)).clamp(0., 1.)
}
impl Anatomy {
    fn clear_chest(&self, a: Vec3, b: Vec3, padding: f32) -> bool {
        let local = |v: Vec3| {
            (self.shell.rotation.inverse() * (v - self.shell.center))
                / (self.shell.radii + Vec3::splat(padding))
        };
        point_to_segment(Vec3::ZERO, (local(a), local(b))) > 1.
    }
    fn route(&self, grip: Vec3, anchor: Vec3, hand: usize, primary: usize, slot: usize) -> Route {
        if matches!(slot, 2..=5 | 13 | 14) {
            let side = if slot >= 13 { slot - 13 } else { slot % 2 };
            let knee = self.knees[side];
            let end = if !(4..13).contains(&slot) {
                self.feet[side]
            } else {
                self.hip
            };
            let shin = Shell {
                center: knee.lerp(end, 0.28),
                rotation: Quat::from_rotation_arc(Vec3::Y, (end - knee).normalize_or(Vec3::Y)),
                radii: Vec3::new(0.35, 0.81, 0.37),
            };
            return Route::routed(grip, anchor, shin, None);
        }
        Route::routed(
            grip,
            anchor,
            self.shell,
            (hand == primary && slot < 2).then(|| self.plates[slot]),
        )
    }
}

impl Fighter {
    fn free_wrist(&self, i: usize) -> bool {
        self.player.hooks[i].is_none()
            && self.outbound[i].is_none()
            && self.paths[i].tip().is_none()
    }
    fn ground_slash(&mut self, g: &Anatomy, b: &Boss) -> bool {
        if let Some(i) = [self.hand, 1 - self.hand]
            .into_iter()
            .find(|&i| self.free_wrist(i) && self.in_sword_reach(g, b, i, false))
        {
            self.swing = Some((i, 0.));
            self.hand = 1 - i;
            self.landed = false;
            return true;
        }
        false
    }
    fn low_pivot(&self) -> bool {
        matches!(self.slot, 2..=6 | 13 | 14)
    }
    // A requested bone is a direction, never a guaranteed attachment.
    // The local anchor is bound to the first actual triangle along that ray.
    fn plate_shot(&self, g: &Anatomy, desired: usize, from: Vec3) -> Option<PlateShot> {
        let frame = g.armor_frames[desired];
        let local = frame.inverse().transform_point3(from);
        let point = self.armor.surface(desired, local).unwrap_or_else(|| {
            let (lo, hi) = self.armor.bounds(desired);
            (lo + hi) * 0.5
        });
        let target = frame.transform_point3(point);
        let end = target + (target - from).normalize_or_zero() * 0.10;
        let hit = self.armor.intersect(&g.armor_frames, from, end)?;
        let inv = g.armor_frames[hit.slot].inverse();
        Some(PlateShot {
            hit,
            start: inv.transform_point3(from),
            end: inv.transform_point3(end),
        })
    }
    fn select_plate(&mut self, shot: PlateShot) {
        let slot = shot.hit.slot;
        self.armor.remember(shot.hit);
        self.aim_local = shot.start;
        self.end_local = shot.end;
        self.slot = slot;
        self.plate = Some(shot.hit.local);
        self.flank = match slot {
            0..=5 => slot % 2,
            9..=14 => (slot - 9) % 2,
            _ => self.flank,
        };
    }
    fn aim_plate(&mut self, g: &Anatomy, desired: usize, from: Vec3) -> bool {
        let Some(shot) = self.plate_shot(g, desired, from) else {
            return false;
        };
        self.select_plate(shot);
        true
    }

    fn high_target(&self, b: &Boss, g: &Anatomy, now: f32) -> usize {
        let braced = b.phase == Phase::Pursue
            && b.anticipation(now).abs() > 0.33
            && (Quat::from_rotation_y(-b.yaw) * (g.anchor[self.flank] - b.pos)).x * b.brace_side
                > 0.;
        if braced {
            1 - self.flank
        } else if self.history[1] == Some(self.flank) {
            9 + self.flank
        } else {
            self.flank
        }
    }

    // Shoot ahead of a low release. Keep a hand available for a viable
    // passing cut, and avoid re-latching underneath the opponent's chest.
    fn plan_climb(&mut self, b: &Boss, g: &Anatomy, gear: &Loadout, now: f32) {
        let i = self.lead_hand();
        let other = 1 - i;
        if !self.low_pivot()
            || self.player.hooks[i].is_none()
            || !self.free_wrist(other)
            || self.swing.is_some()
            || self.detach
            || self.dodge > 0.
            || self.hold <= H
            || now - self.latched_at < 0.19
            || self.relay.is_some()
        {
            return;
        }
        let from = self.blades[other].0;
        let target = self.high_target(b, g, now);
        let to = g.anchor[if target < 2 { target } else { self.flank }];
        let eta = from.distance(to) / gear.hooks.shot_mps;
        let future = self.player.position + (self.flight - b.velocity) * eta;
        if flat(future - g.hip).length() < SWING_CLEARANCE - 0.18
            || self.flight.dot(Vec3::Y) < 0.35
            || self.line > 2.45 + self.flight.length() * eta
        {
            return;
        }
        let Some(shot) = self.plate_shot(g, target, from) else {
            return;
        };
        if matches!(shot.hit.slot, 2..=6 | 13 | 14)
            || shot.hit.contact(&g.armor_frames).y < from.y + 0.8
        {
            return;
        }
        self.relay = Some(shot);
        self.outbound[other] = Some(from);
    }
    fn decide(&mut self, b: &Boss, g: &Anatomy, now: f32, seed: &mut u32, stats: &mut Stats) {
        let distance = flat(self.player.position - g.hip).length();
        let range = flat(self.target(g) - self.player.position).length();
        // Decisions run on a perception clock, never once per render frame.
        self.think = now + 0.166 + 0.095 * roll(seed);
        let danger = b.danger();
        let exposed = b.phase != Phase::Pursue && danger.is_none();
        let wounded = self.vitals.hp * 3 < self.vitals.max_hp;
        let area = b.phase == Phase::Strike
            && matches!(
                b.actions[b.index].pose.clip.strikes[0].kind,
                StrikeKind::Meteor | StrikeKind::Bolt
            );
        let channel = b.phase == Phase::Strike
            && b.time < b.actions[b.index].pose.clip.strikes[0].at
            && matches!(
                b.actions[b.index].pose.clip.strikes[0].kind,
                StrikeKind::Heal | StrikeKind::Ward
            );
        let wary = if wounded || area { 0.72 } else { 0.51 };
        if self.stagger > 0. {
            self.advance = 0.;
            self.strafe = 0.;
            return;
        }
        // A visible channel gives a grounded hunter time to cut the
        // nearest ankle. Don't backpedal to set up a long climb instead.
        if channel
            && self.hold <= 0.
            && self.player.grounded()
            && self.hook_cd.is_finite()
            && !self.coast
            && range < 2.8
            && self.dodge <= 0.
        {
            self.advance = ((range - 0.64) * 1.6).clamp(-0.2, 1.);
            self.strafe = 0.;
            if range < 0.98 && self.attack_cd <= 0. && self.swing.is_none() {
                self.ground_slash(g, b);
            }
            return;
        }
        if self.swing.is_none()
            && now > self.evade_at
            && self.hold <= 0.
            && self.player.grounded()
            && danger.is_some_and(|eta| eta > 0.11 && eta < if area { 0.65 } else { 0.44 })
            && roll(seed) < wary
        {
            self.dodge = if area { 0.64 } else { 0.37 };
            self.evade_at = now + 1.86 + roll(seed);
            self.side = if self.player.position.length() > 10. {
                (flat(-self.player.position).dot(Quat::from_rotation_y(self.yaw) * Vec3::X))
                    .signum()
            } else {
                -self.side
            };
            stats.dodges += 1;
            self.retreat = 0.;
        }
        let far = distance > 5.1;
        let replan = self.failed_side.is_some();
        let last_exchange = self.last_hit.max(self.hurt_at);
        let retry = !replan && now - last_exchange > 4.5;
        let stalled = now - last_exchange > 6.8 && self.hook_uses > 0;
        let run_up = if replan && !stalled { 4.72 } else { 3.52 };
        let sweep = b.phase == Phase::Strike && b.actions[b.index].id == "spin" && !exposed;
        // Landing within a step of an exposed ankle is an opportunity.
        // Take one cut during recovery instead of backing up for yet
        // another failed climb. A reserved charge stays on the blade.
        if self.hold <= 0.
            && self.hook_cd.is_finite()
            && !self.coast
            && self.player.grounded()
            && self.dodge <= 0.
            && !self.skills.snapshot().charged
            && self.attack_cd <= 0.
            && self.swing.is_none()
            && (stalled || replan && (exposed || now < self.hook_cd))
            && range < 2.1
            && danger.is_none_or(|eta| eta > 0.62 + (range - 0.8).max(0.) / 2.5)
            && !b.guarding()
        {
            self.advance = ((range - 0.67) * 1.8).clamp(-0.2, 1.);
            self.strafe = 0.;
            if range < 0.92 && self.ground_slash(g, b) {
                self.salvo += 1;
            }
            return;
        }
        // Make room for a tangential run. Launching vertically underneath
        // a pauldron spends the whole line on the climb.
        if self.hold <= 0.
            && self.hook_cd.is_finite()
            && !self.coast
            && !retry
            && distance < run_up
            && self.swing.is_none()
            && self.dodge <= 0.
            && (!exposed || replan)
            && !(replan && now > self.last_escape + 3.25 && distance > 2.92)
        {
            self.advance = -0.92;
            self.strafe = self.side * 0.49;
            return;
        }
        // A failed pass need not cost both hands a full recovery. Take
        // a clear follow-up on the way out, before the fall gets too fast.
        let follow = replan
            && self.coast
            && self.hook_cd.is_finite()
            && now - self.last_escape > 0.11
            && distance > 3.2
            && self.velocity.y > -3.2
            && self.player.position.y > 1.0;
        if (now >= self.hook_cd || follow)
            && !(sweep && distance < 5.4)
            && self.swing.is_none()
            && self.dodge <= 0.
            && self.hold <= 0.
            && (self.free_wrist(0) || self.free_wrist(1))
            && (distance > 2.92 || exposed && distance > 1.82 || retry && distance > 1.42)
            && (!self.coast || self.velocity.y > -3.2)
        {
            self.hold = 5.36;
            self.circling = false;
            self.arc = 0.;
            self.line = 0.;
            self.transfer_at = 0.;
            self.hook_cd = f32::INFINITY;
            // A visible brace closes one lane. Take the other shoulder
            // when reachable instead of repeating the same entry.
            let lean = b.anticipation(now);
            let across = Quat::from_rotation_y(b.yaw) * Vec3::X;
            let cost = |i: usize| {
                g.anchor[i].distance(self.player.position)
                    + 1.9 * (lean * (g.anchor[i] - g.hip).dot(across)).max(0.)
                    + if self.failed_side == Some(i) {
                        1.65
                    } else {
                        0.
                    }
                    + if danger.is_some() {
                        (2.2 - point_to_segment(g.anchor[i], g.blade)).max(0.)
                    } else {
                        0.
                    }
            };
            let preferred = usize::from(cost(1) < cost(0));
            let primary = if self.free_wrist(preferred) {
                preferred
            } else {
                1 - preferred
            };
            self.side = if primary == 1 { 1. } else { -1. };
            let origin = self.blades[primary].0;
            let high_guard = b.phase == Phase::Strike
                && matches!(
                    b.actions[b.index].id.as_str(),
                    "rising" | "sword-3" | "swallow" | "tachi-3" | "cross" | "cast"
                );
            // Duck under a straight attack, then climb using the opposite
            // hand. Remember contacts, not intentions intercepted by armor.
            let thrust = b.phase == Phase::Strike
                && matches!(b.actions[b.index].id.as_str(), "thrust" | "needle");
            let recent_leg = self
                .history
                .iter()
                .flatten()
                .any(|&v| matches!(v, 2..=5 | 13 | 14));
            let repeat = self.history[0] == Some(primary);
            let alternate = replan
                && self.history.iter().all(Option::is_some)
                && self
                    .history
                    .iter()
                    .flatten()
                    .all(|&v| matches!(v, 0 | 1 | 9..=12));
            let low = (!replan || repeat || alternate || stalled)
                && !recent_leg
                && !sweep
                && !area
                && self.player.position.y < 1.38
                && (distance > 1.82 || retry)
                && b.phase != Phase::Stomp
                && (channel
                    || high_guard
                    || stalled
                    || thrust
                    || ((repeat || alternate) && distance > 3.6)
                    || distance < 3.35
                    || point_to_segment(g.anchor[primary], g.blade) < 1.07
                    || self.hook_uses > 0 && self.hook_uses > self.weak_hits && roll(seed) < 0.48);
            self.flank = primary;
            let near_arm = g.armor_frames[9 + primary].w_axis.truncate();
            let hand = g.armor_frames[11 + primary].w_axis.truncate();
            let desired = if low {
                if distance > 5.8 && high_guard {
                    13 + primary
                } else if distance > 4.1 {
                    2 + primary
                } else if distance < 2.1 {
                    6
                } else {
                    4 + primary
                }
            } else if exposed && (self.player.position.y > 3.1 || repeat && distance > 5.6) {
                8
            } else if (repeat || danger.is_some_and(|eta| eta > 0.52))
                && near_arm.distance(origin) + if repeat { 0.15 } else { 0.85 }
                    < g.anchor[primary].distance(origin)
            {
                if hand.distance(origin) + 0.38 < near_arm.distance(origin) {
                    11 + primary
                } else {
                    9 + primary
                }
            } else if repeat || !replan && point_to_segment(g.anchor[primary], g.blade) < 0.95 {
                7
            } else {
                primary
            };
            if !self.aim_plate(g, desired, origin) && !self.aim_plate(g, primary, origin) {
                self.hold = 0.;
                self.hook_cd = now + 0.3;
                return;
            }
            // The first visible triangle can be a belt in front of two
            // different targets. Change the ray after a failed interception.
            if self.history[0] == Some(self.slot) {
                if matches!(self.slot, 6 | 7) {
                    // A sweep can put the wrist outside the silhouette even
                    // when both shoulder rays hit the same torso plate.
                    for arm in [11 + primary, 9 + primary, 12 - primary] {
                        if self.aim_plate(g, arm, origin) && !matches!(self.slot, 6 | 7) {
                            break;
                        }
                    }
                } else if replan {
                    let alternative = match self.slot {
                        0 | 1 | 9..=12 if !sweep && !area && !recent_leg => 4 + primary,
                        _ => 1 - primary,
                    };
                    self.aim_plate(g, alternative, origin);
                }
            }
            // On a failed approach a swinging forearm often intercepts
            // the next ray. Prefer a visible upper pivot closer to the
            // nape, but keep the leg route and never hook through armor.
            if replan && !low && matches!(self.slot, 6 | 7 | 9..=12) {
                let mut gap = self
                    .armor
                    .contact(&g.armor_frames, self.slot, self.plate.unwrap())
                    .distance(g.weak);
                for slot in [primary, 1 - primary] {
                    let Some(shot) = self.plate_shot(g, slot, origin) else {
                        continue;
                    };
                    let at = shot.hit.contact(&g.armor_frames);
                    if self.history[0] == Some(shot.hit.slot)
                        || !matches!(shot.hit.slot, 0 | 1 | 9 | 10)
                        || at.distance(g.weak) + 0.18 >= gap
                        || danger.is_some() && point_to_segment(at, g.blade) < 0.95
                    {
                        continue;
                    }
                    gap = at.distance(g.weak);
                    self.select_plate(shot);
                }
            }
            self.outbound[primary] = Some(origin);
            self.flight = self.velocity;
            self.retreat = 0.;
            stats.uses += 1;
            self.hook_uses += 1;
        }
        // The narrow contact window for a passing cut is handled at 90 Hz.
        if self.hold > 0. {
            if !self.low_pivot()
                && !self.latched_seal()
                && !self.coast
                && now - self.latched_at > 2.55
                && self.player.hooks.iter().any(Option::is_some)
            {
                self.hold = H;
                return;
            }
            if self.low_pivot()
                && b.phase == Phase::Stomp
                && b.time < 0.7
                && self.player.hooks.iter().any(Option::is_some)
            {
                self.detach = true;
            }
            return;
        }
        if self.hook_cd.is_finite() && distance < 3.1 && !self.coast && (!retry || distance <= 1.42)
        {
            self.advance = -0.91;
            self.strafe = self.side * 0.47;
            return;
        }
        // The small duelist must close to blade reach before winding up.
        let in_reach = self.player.position.y < 0.53 && range < 0.92;
        if self.dodge > 0. {
            self.advance = -0.42;
            self.strafe = self.side;
            return;
        }
        if self.retreat > 0. && now - last_exchange < 3. && !exposed {
            self.advance = -0.86;
            self.strafe = 0.45 * self.side;
            return;
        }
        let bait = danger.is_some_and(|eta| eta < 0.52)
            && distance > 3.3
            && !far
            && now - last_exchange < 2.8;
        self.advance = if self.hold > 0. {
            0.78
        } else if bait {
            0.08
        } else if in_reach {
            ((range - 0.67) * 1.38).clamp(-0.25, 0.65)
        } else {
            0.94
        };
        self.strafe = self.side
            * if self.hold > 0. {
                0.04
            } else if bait {
                0.73
            } else if in_reach {
                0.15
            } else {
                0.24
            };
        let save_charge = self.skills.snapshot().charged
            && self.hook_cd.is_finite()
            && !matches!(
                b.actions[b.index].pose.clip.strikes[0].kind,
                StrikeKind::Heal | StrikeKind::Ward
            );
        if self.swing.is_none()
            && self.attack_cd <= 0.
            && in_reach
            && !bait
            && !sweep
            && !save_charge
            && self.ground_slash(g, b)
        {
            self.salvo += 1;
        }
    }
    fn seal_approach(&self, g: &Anatomy) -> (f32, f32) {
        let delta = g.weak - (self.player.position + Vec3::Y * 0.26);
        let closing = (self.velocity - self.seal_speed)
            .dot(delta.normalize_or_zero())
            .clamp(0., 5.);
        (delta.length(), closing)
    }

    // After committing to the second hook, time the free hand against
    // the moving nape. The winding arm is still occupied by the cable.
    fn plan_seal_cut(&mut self, g: &Anatomy, b: &Boss) {
        let hand = self.lead_hand();
        if self.hold <= H
            || self.stagger > 0.
            || self.attack_cd > 0.
            || self.swing.is_some()
            || !self.free_wrist(hand)
            || (self.player.position - g.weak).dot(g.rear) <= 0.
        {
            return;
        }
        let (distance, closing) = self.seal_approach(g);
        if distance < 0.63 + closing * 0.135 && self.in_sword_reach(g, b, hand, true) {
            self.swing = Some((hand, 0.));
            self.landed = false;
        }
    }

    // Anticipate one wind-up ahead, in the moving target's frame.
    // These capsules only choose the cut. Damage requires a real blade crossing.
    fn plan_cut(&mut self, g: &Anatomy, b: &Boss, stats: &mut Stats) {
        if self.swing.is_some()
            || self.attack_cd > 0.
            || self.stagger > 0.
            || self.skills.snapshot().charged
            || self.latched_seal()
            || self.outbound.iter().any(Option::is_some)
            || self.transfer_at > 0. && self.hold > 0.
            || self.player.position.y < 0.44
            || self.velocity.length_squared() < 3.
            || self.hold <= 0. && !self.coast
        {
            return;
        }
        // With both cables home the nearer shoulder can reach a passing
        // target that the far arm would miss. Never steal the reeling hand.
        let right = Quat::from_rotation_y(self.yaw) * Vec3::X;
        let side = usize::from((g.hip - self.player.position).dot(right) > 0.);
        for wrist in [side, 1 - side] {
            if self.free_wrist(wrist) {
                if let Some(target) = self.cut_target(g, b, wrist) {
                    self.pass = Some(target);
                    self.swing = Some((wrist, 0.));
                    self.landed = false;
                    stats.attempts += 1;
                    break;
                }
            }
        }
    }
    fn target(&self, g: &Anatomy) -> Vec3 {
        if self.hold > 0. || self.player.position.y > 1.3 {
            return g.weak;
        }
        let [l, r] = g.feet;
        if flat(l - self.player.position).length_squared()
            < flat(r - self.player.position).length_squared()
        {
            l
        } else {
            r
        }
    }
    fn lead_hand(&self) -> usize {
        usize::from(self.side > 0.)
    }
    fn latched_seal(&self) -> bool {
        self.hold > 0. && self.player.hooks[1 - self.lead_hand()].is_some()
    }
    // A moving winch, then a tangent-driven swing about the hooked shoulder.
    // Only the second cable can pull straight towards the seal.
    fn orbit(&mut self, g: &Anatomy, age: f32, gear: &Loadout) {
        let primary = self.lead_hand();
        let shoulder = g.anchor[self.flank];
        let center = (g.anchor[0] + g.anchor[1]) * 0.5;
        let rear = flat(g.rear).normalize_or(Vec3::NEG_Z);
        let side = flat(shoulder - center).normalize_or(Vec3::X);
        let dir = Vec3::Y.cross(-rear).dot(side).signum();
        let pos = self.player.position;
        let radial = flat(pos - center);
        let normal = radial.normalize_or(side);
        let tangent = dir * Vec3::Y.cross(normal);
        let cable = self.player.hooks[primary].unwrap_or(g.weak) - (pos + Vec3::Y * 0.23);
        let distance = cable.length();
        let pull = cable.normalize_or_zero();
        let on_seal = self.latched_seal();
        let ramp = smooth(age / gear.hooks.ramp_seconds.max(0.25));
        let (desired, accel) = if self.low_pivot() {
            // The leg is a short low pivot. Keep a lateral component before
            // releasing so the next hand can see past the elbow.
            self.line = (self.line - 3.85 * H * ramp).max(1.93).min(self.line);
            // Sample the motion of the *same* skinned contact between
            // ticks. A travelling hook's tip isn't a foot velocity.
            let carry = if age > H {
                self.paths[primary].tip().map_or(Vec3::ZERO, |tip| {
                    ((self.player.hooks[primary].unwrap() - tip) / H).clamp_length_max(3.)
                })
            } else {
                Vec3::ZERO
            };
            // Skim the outside of an exposed shin. Aim ahead of the calf
            // and release tangentially so the next shot can clear the hip.
            if matches!(self.slot, 2..=5) && !self.skills.snapshot().charged {
                let knee = g.knees[self.flank];
                let axis = if self.slot < 4 {
                    knee.lerp(g.feet[self.flank], 0.29)
                } else {
                    knee.lerp(g.hip, 0.28)
                };
                let outer = flat(knee - g.knees[1 - self.flank]).normalize_or(side);
                let centre = pos + Vec3::Y * 0.255;
                let offset = axis + outer * if self.slot < 4 { 0.13 } else { 0.26 } - centre;
                let leg = 4 + 7 * self.flank;
                let gap = g.body.0[leg..leg + 2]
                    .iter()
                    .map(|(s, r)| point_to_segment(centre, *s) - r)
                    .fold(f32::INFINITY, f32::min);
                let bank = smooth((0.85 - gap) / 0.8);
                let steer = offset.normalize_or(side) * 6.35 + carry * 0.62;
                let exit = (outer * 4.6 + Vec3::Y * 4.4 + rear * 1.8).clamp_length_max(6.6);
                if (gap < 0.32 || distance < 0.40) && age > 0.18 || age > 1.16 {
                    self.detach = true;
                }
                (steer.lerp(exit, bank).clamp_length_max(6.6), 48.)
            } else {
                let lifting = carry.y > 0.88 && self.flight.y > 1.4;
                // Reserve room for the free flight and the upper cable's shot.
                // Releasing only at minimum length carries us under the chest.
                let eta = 0.105 + pos.distance(shoulder) / gear.hooks.shot_mps;
                let inbound = self.flight.dot(pull).max(0.);
                let remaining = distance - inbound * eta;
                let clearance = if lifting { 2.28 } else { 1.86 };
                // The hips are already elevated and don't swing like the shin.
                // Keep a tighter turn if the ray caught the belt on the way.
                let (bank, lift) = if self.slot == 6 {
                    self.detach |= distance < 2.45 && age > 0.17 || age > 1.4;
                    (3.15, 1.98)
                } else {
                    self.detach |= remaining < clearance && age > 0.2 || age > 1.15;
                    (3.65, 2.45)
                };
                (
                    (pull * 4.8 + side * bank + Vec3::Y * lift + carry * 0.52)
                        .clamp_length_max(6.6),
                    26.,
                )
            }
        } else if on_seal {
            let goal = g.weak + g.rear * 0.353 - Vec3::Y * 0.253;
            let reel = (goal - pos) * 10. + self.seal_speed;
            (reel.clamp_length_max(6.6), 59.)
        } else if !self.circling {
            // Shorten measured line length instead of jumping to an orbit.
            // Bank outwards on approach, staying clear of chest and forearm.
            self.line = (self.line - 4.65 * H * ramp).max(2.9).min(self.line);
            let bank = side - pull * side.dot(pull);
            // After a leg pass, swinging straight up to the shoulder
            // puts the wrist under the pauldron. Preserve lateral speed.
            let from_leg = self.slot < 2 && matches!(self.history[1], Some(2..=5 | 13 | 14));
            // Start the turn early enough to keep room for a full swing.
            let stopping =
                self.flight.dot(pull).max(0.).powi(2) / (2. * Self::acceleration(gear, 29.));
            let motor = 5.7 * ramp + (distance - self.line) * 4.5;
            if distance < 2.93 + stopping.min(1.12) && pos.y > center.y - 2.42 {
                self.circling = true;
            }
            (
                pull * motor.clamp(0., 6.55)
                    + bank
                        * if self.failed_side.is_some() || from_leg {
                            4.3
                        } else {
                            3.
                        }
                    + Vec3::Y * 0.95,
                29.,
            )
        } else {
            // The winch locks at the start of the swing. Only the free
            // segment between wrist and first tangent is available to steer.
            let tension = ((distance - self.line) * 7.).clamp(0., 3.1);
            let height = (g.weak.y + 0.53 - pos.y) * 3.8;
            let toward = self.paths[primary]
                .free()
                .map_or(pull, |(a, b)| (b - a).normalize_or(pull));
            let swing = tangent * 5.95 + normal * (3.08 - radial.length()) * 3.8 + Vec3::Y * height;
            ((swing + toward * tension).clamp_length_max(6.55), 31.)
        };
        let accel = Self::acceleration(gear, accel);
        self.flight += (desired - self.flight).clamp_length_max(accel * H);
        self.player.position += self.flight * H;
        if !on_seal && !self.low_pivot() {
            // Keep the entire transfer on the outside of the giant. Count
            // only arc the fighter actually traversed, never torso yaw.
            let offset = flat(self.player.position - center);
            let safe = SWING_CLEARANCE;
            if offset.length() < safe {
                let n = offset.normalize_or(side);
                // This is a steering margin, not an instantaneous warp to an
                // orbit radius when climbing from below the boss's elbow.
                self.player.position += n * (safe - offset.length()).min(6. * H);
                self.flight -= n * self.flight.dot(n).min(0.);
            }
        }
    }

    fn acceleration(gear: &Loadout, base: f32) -> f32 {
        base * (gear.hooks.acceleration_scale / 0.67).clamp(0.65, 1.35)
    }

    // Decide after collision and length constraints. An intended velocity
    // into the shell is not progress, and a turning boss earns no arc.
    fn plan_release(
        &mut self,
        g: &Anatomy,
        before: Vec3,
        now: f32,
        gear: &Loadout,
        radius: f32,
        stats: &mut Stats,
    ) {
        let age = now - self.latched_at;
        let pos = self.player.position;
        let step = pos - before;
        let primary = self.lead_hand();
        let seal = self.latched_seal();
        let moving = if seal {
            if self.swing.is_some() {
                return;
            }
            let target = g.weak + g.rear * 0.353 - Vec3::Y * 0.253;
            step.dot((target - pos).normalize_or_zero()) > 0.42 * H && age < 0.75
        } else if self.low_pivot() || !self.circling {
            let at = self.player.hooks[primary].unwrap();
            step.dot((at - pos).normalize_or_zero()) > H * 0.55
        } else {
            let center = (g.anchor[0] + g.anchor[1]) * 0.5;
            let rear = flat(g.rear).normalize_or(Vec3::NEG_Z);
            let side = flat(g.anchor[self.flank] - center).normalize_or(Vec3::X);
            let dir = Vec3::Y.cross(-rear).dot(side).signum();
            let from = flat(before - center).normalize_or(side);
            let normal = flat(pos - center).normalize_or(side);
            let radians = dir * from.cross(normal).y.atan2(from.dot(normal));
            self.arc = (self.arc + radians).max(0.);
            let other = 1 - primary;
            let wrist = self.blades[other].0;
            // Lead for both the free-flight gap and the next hook's travel.
            // Recheck line of sight again when firing and on actual contact.
            let eta = 0.18 + (wrist.distance(g.weak) / gear.hooks.shot_mps).min(0.16);
            let future = wrist + self.flight * eta - Vec3::Y * (4.9 * eta * eta);
            let lead = future - g.weak - self.seal_speed * eta;
            let crossing = self.flight.dot(rear) > 1.5 && normal.dot(rear) > -0.23;
            let clear = lead.dot(g.rear) > 0.16
                && lead.y.abs() < 1.52
                && (crossing || normal.dot(rear) > 0.10);
            // The arc at release need not be the arc at firing. Test a
            // ballistic coast to the opposite wrist's first viable shot.
            let ahead = self.arc < MIN_SWING
                && (self.failed_side.is_none() || self.arc > 0.84)
                && self.arc > 0.54
                && self.flight.dot(dir * Vec3::Y.cross(normal)) > 2.65
                && [0.18, 0.245, 0.31, 0.375].into_iter().any(|t| {
                    let drift = self.flight * t - Vec3::Y * (4.9 * t * t);
                    let projected = flat(pos + drift - center).normalize_or(normal);
                    let earned = dir * normal.cross(projected).y.atan2(normal.dot(projected));
                    let to_seal = g.weak + self.seal_speed * t - (wrist + drift);
                    let eta = t + to_seal.length() / gear.hooks.shot_mps;
                    let end = wrist + self.flight * eta - Vec3::Y * (4.9 * eta * eta);
                    let next = g.weak + self.seal_speed * eta;
                    self.arc + earned >= MIN_SWING
                        && to_seal.dot(g.rear) < -0.08
                        && (end - next).dot(g.rear) > 0.12
                        && (end - next).y.abs() < 1.45
                        && end.y > 1.
                        && flat(end).length() < radius - 0.8
                        && self.paths[other].length <= gear.hooks.return_mps * t
                        && g.clear_chest(wrist, end, 0.15)
                });
            if (ahead
                || self.arc >= MIN_SWING
                    && clear
                    && self.paths[other].length <= gear.hooks.return_mps * 0.18)
                && self.pass.is_none()
            {
                stats.early += u32::from(ahead);
                self.detach = true;
                return;
            }
            // Stop fighting a losing turn before the cable kills all momentum.
            let losing = self.paths[primary].length - self.paths[primary].wrapped() < 0.85
                && self.flight.dot(dir * Vec3::Y.cross(normal)) < 1.35;
            radians > 0.45 * H && self.arc < 3.25 && !losing
        };
        if moving || age < 0.18 {
            self.blocked = (self.blocked - H * 2.).max(0.);
        } else {
            self.blocked += H;
        }
        // Bail out of a pinned cable. This is a failed pass, not permission
        // to skip the orbit and shoot directly through the chest.
        if self.blocked >= 0.23 && !self.detach {
            self.hold = H;
            self.blocked = 0.;
            stats.escapes += 1;
        }
    }
    #[allow(clippy::too_many_arguments)]
    fn advance(
        &mut self,
        scene: &mut SceneManager,
        b: &Boss,
        g: &Anatomy,
        now: f32,
        world: &World,
        anchors: &[Vec3],
        gear: &Loadout,
        radius: f32,
        stats: &mut Stats,
        seed: &mut u32,
    ) {
        self.skills.advance(H);
        self.attack_cd -= H;
        self.retreat -= H;
        self.stagger = (self.stagger - H).max(0.);
        self.dodge -= H;
        if now >= 0.25 {
            self.skills.activate(SkillButton::B, gear.skills[1]);
        }
        let spell = b.phase == Phase::Strike
            && b.time < b.actions[b.index].pose.clip.strikes[0].at
            && matches!(
                b.actions[b.index].pose.clip.strikes[0].kind,
                StrikeKind::Ward | StrikeKind::Heal
            );
        if now >= self.recharge
            && self.pass.is_none()
            && self.swing.is_some_and(|(hand, t)| {
                !self.landed
                    && t < 0.55
                    && if self.latched_seal() {
                        self.in_sword_reach(g, b, hand, true)
                    } else {
                        (spell || !self.hook_cd.is_finite() && self.hold <= 0.)
                            && self.in_sword_reach(g, b, hand, false)
                    }
            })
            && self.skills.activate(SkillButton::A, gear.skills[0])
        {
            self.recharge = now + 3.65;
        }
        if now >= self.think && self.dash.is_none() {
            if let Some(d) = self
                .floor_escape(b, g, world, gear, radius, now)
                .or_else(|| self.bank_shot(b, g, world, anchors, gear, now))
            {
                // A telegraphed hit can invalidate an approach before
                // its hook lands. Abort that shot, pay its full return.
                if self.hold > 0. {
                    self.outbound[1 - d.hand] = None;
                    self.hold = 0.;
                    self.hook_cd = now + 0.35;
                    self.transfer_at = 0.;
                    self.circling = false;
                }
                self.outbound[d.hand] = Some(self.blades[d.hand].0);
                self.dash = Some(d);
                if d.is_wall() {
                    self.masonry_at = now + 4.8;
                } else {
                    self.evade_at = now + 3.45;
                    stats.dodges += 1;
                }
                self.think = now + 0.12;
                self.retreat = 0.;
            }
        }
        if self.dash.is_some() {
            if self.dash.is_some_and(|d| d.is_wall()) {
                self.wall_step(scene, g, world, gear, now, stats);
            } else {
                self.dash_step(scene, g, world, gear, radius, now, stats);
            }
            return;
        }
        let deciding = now >= self.think;
        if deciding {
            self.decide(b, g, now, seed, stats);
        }
        // The approach is already planned. A telegraphed counter or a
        // second attempt needs the same tick-level timing as a passing cut.
        if self.latched_seal()
            && (deciding || matches!(b.phase, Phase::Throw(_)) || self.failed_side.is_some())
        {
            self.plan_seal_cut(g, b);
        }
        self.plan_cut(g, b, stats);
        if deciding && self.stagger <= 0. {
            self.plan_climb(b, g, gear, now);
        }
        let old_yaw = self.yaw;
        let dir = flat(
            self.pass.map_or_else(
                || self.target(g),
                |i| closest(self.player.position + Vec3::Y * 0.25, g.body.0[i].0),
            ) - self.player.position,
        );
        let lock = self.swing.is_some_and(|(_, t)| t > 0.34 && t < 0.76);
        self.yaw = turn(self.yaw, facing(dir), H * if lock { 1.5 } else { 8.8 });
        self.player.yaw = self.yaw + PI;
        let before = self.player.position;
        let height = 0.6;
        let previous = self.hold;
        self.hold -= H;
        self.seal_speed = self
            .seal_speed
            .lerp(((g.weak - self.last_seal) / H).clamp_length_max(12.), 0.32);
        self.last_seal = g.weak;
        let primary = self.lead_hand();
        let other = 1 - primary;
        let release = previous > 0.
            && (self.hold <= 0.
                || (self.pass.is_none()
                    && self.landed
                    && self.swing.is_some_and(|(_, t)| t > 0.79)));
        // The second projectile travels while the first wrist is still
        // pulling. Handoff never adds a second velocity or a free latch.
        if let (Some(shot), Some(tip)) = (&self.relay, self.outbound[other]) {
            let at = shot.hit.contact(&g.armor_frames);
            self.detach |= tip.distance(at) <= gear.hooks.shot_mps * H;
        }
        let handoff = self.detach && self.relay.is_some() && !release;
        if self.detach || release {
            // The moving hand and the shoulder stop applying forces on
            // this tick. Preserve the last constrained world velocity.
            if self.player.hooks.iter().any(Option::is_some) {
                self.player.carry_flight(self.flight);
                self.coast = true;
            }
            self.player.hooks = [None; 2];
            self.detach = false;
            if release {
                self.hold = 0.;
                self.circling = false;
                self.outbound = [None; 2];
                self.relay = None;
                self.crossing = false;
                if self.landed && self.swing.is_some() {
                    self.failed_side = None;
                } else {
                    self.last_escape = now;
                    self.failed_side = Some(self.flank);
                }
                self.hook_cd = now
                    + if self.landed && self.swing.is_some() {
                        1.23 + roll(seed) * 0.68
                    } else {
                        0.92 + roll(seed) * 0.3
                    };
            } else if let Some(shot) = self.relay.take() {
                let old_side = self.flank;
                self.select_plate(shot);
                self.crossing = self.flank != old_side;
                self.side = -self.side;
                self.transfer_at = 0.;
                self.circling = false;
                self.arc = 0.;
            } else {
                self.transfer_at = now;
            }
        }
        if self.coast
            && self.transfer_at > 0.
            && self.hold > 0.
            && now - self.transfer_at > 0.56
            && self.outbound == [None; 2]
        {
            self.hold = H;
        }
        // The wrist that released the shoulder is still occupied. Aim
        // the free wrist while coasting, never pull from a travelling tip.
        if self.coast
            && self.hold > 0.
            && self.transfer_at > 0.
            && now - self.transfer_at > 0.105
            && !self.swing.is_some_and(|(hand, _)| hand == other)
            && self.paths[other].tip().is_none()
            && self.outbound[other].is_none()
        {
            let wrist = self.blades[other].0;
            if self.low_pivot() {
                let high = self.high_target(b, g, now);
                let crossover = high == 1 - self.flank;
                if self.aim_plate(g, high, wrist) && !self.low_pivot() {
                    self.crossing = crossover && self.flank == high;
                    self.outbound[other] = Some(wrist);
                    self.side = -self.side;
                    self.transfer_at = 0.;
                    self.circling = false;
                } else {
                    self.hold = H;
                }
            } else if now - self.transfer_at >= 0.18
                && self.arc >= MIN_SWING
                && (wrist - g.weak).dot(g.rear) > 0.02
                && g.clear_chest(wrist, g.weak, 0.)
            {
                self.outbound[other] = Some(wrist);
            }
        }
        let primary = self.lead_hand();
        for i in 0..2 {
            let grip = self.blades[i].0;
            if self.hold <= 0. {
                continue;
            }
            if i != primary {
                if let (Some(shot), Some(tip)) = (&self.relay, self.outbound[i]) {
                    let at = shot.hit.contact(&g.armor_frames);
                    self.outbound[i] =
                        Some(tip + (at - tip).clamp_length_max(gear.hooks.shot_mps * H));
                    continue;
                }
            }
            let anchor = if i == primary {
                self.armor.contact(
                    &g.armor_frames,
                    self.slot,
                    self.plate.expect("primary contact was acquired"),
                )
            } else {
                g.weak
            };
            if !anchors.is_empty()
                && (self.outbound[i].is_some() || self.player.hooks[i].is_some())
                && world.cast(grip, anchor).is_some_and(|h| h.fraction < 0.998)
            {
                self.outbound[i] = None;
                self.player.hooks[i] = None;
                self.hold = H;
                self.hook_cd = now + 0.24;
                continue;
            }
            if let Some(tip) = self.outbound[i] {
                let next = tip + (anchor - tip).clamp_length_max(gear.hooks.shot_mps * H);
                self.outbound[i] = Some(next);
                if anchor.distance(next) < 0.001 {
                    let center = (g.anchor[0] + g.anchor[1]) * 0.5;
                    let underneath = i == primary
                        && !self.low_pivot()
                        && flat(before - center).length() < SWING_CLEARANCE - 0.42;
                    if underneath
                        || i != primary
                            && ((grip - g.weak).dot(g.rear) <= 0.
                                || !g.clear_chest(grip, g.weak, 0.))
                    {
                        self.hold = H;
                        continue;
                    }
                    self.line = g.route(grip, anchor, i, primary, self.slot).length;
                    self.latched_at = now;
                    self.last_grip_was_seal = i != primary;
                    if i == primary {
                        stats.crossovers += u32::from(std::mem::take(&mut self.crossing));
                        self.history.rotate_right(1);
                        self.history[0] = Some(self.slot);
                    }
                    if !handoff {
                        self.flight = self.velocity.clamp_length_max(9.);
                    }
                    self.blocked = 0.;
                    self.stroke = None;
                    self.player.hooks[i] = Some(anchor);
                    self.outbound[i] = None;
                    self.coast = false;
                }
            } else if self.player.hooks[i].is_some() {
                self.player.hooks[i] = Some(anchor);
            }
        }
        let axes = if self.coast {
            [0.; 2]
        } else if self.stagger > 0. {
            [0., -0.42]
        } else if self.dodge > 0. {
            [self.side, -0.5]
        } else if self.hold <= 0.
            && self.pass.is_none()
            && self.swing.is_some_and(|(_, t)| t < 0.69)
            && self.player.grounded()
        {
            // Finish closing to the ankle through contact. The next
            // run-up decision used to backpedal in the middle of a cut.
            let range = flat(self.target(g) - self.player.position).length();
            [0., ((range - 0.50) * 3.8).clamp(0., 1.)]
        } else {
            [self.strafe, self.advance]
        };
        if self.hold > 0. && self.player.hooks.iter().any(Option::is_some) {
            self.orbit(g, now - self.latched_at, gear);
        } else {
            self.player
                .step(world, H, axes, false, false, false, height, None);
        }
        if self.coast && self.circling && self.transfer_at > 0. && self.hold > 0. {
            // Count only displacement, in a single frame of reference:
            // turning the boss underneath a stationary fighter earns no arc.
            let center = (g.anchor[0] + g.anchor[1]) * 0.5;
            let sign = Vec3::Y
                .cross(-g.rear)
                .dot(g.anchor[self.flank] - center)
                .signum();
            let a = flat(before - center);
            let d = flat(self.player.position - center);
            self.arc = (self.arc + sign * a.cross(d).y.atan2(a.dot(d))).max(0.);
        }
        if self.coast && self.player.grounded() {
            self.coast = false;
            if self.hold > 0. && self.outbound == [None; 2] {
                self.hold = H;
            }
        }
        let low_pivot = self.low_pivot();
        let p = &mut self.player.position;
        if p.y < 1.5 {
            let offset = flat(*p - g.hip);
            if offset.length() < 0.76 {
                *p += offset.normalize_or(Vec3::Z) * (0.76 - offset.length());
            }
            for foot in g.feet {
                let d = flat(*p - foot);
                if d.length() < 0.52 {
                    *p += d.normalize_or(Vec3::Z) * (0.52 - d.length());
                }
            }
        }
        *p = flat(*p).clamp_length_max(radius - 0.58).with_y(p.y.max(0.));
        if !anchors.is_empty() {
            let ideal = *p;
            *p = world.move_body(before, ideal - before, height).position;
            if p.distance_squared(ideal) > 0.00001 && self.hold > 0. {
                self.hold = H;
                self.flight = (*p - before) / H;
            }
        }
        let v = (*p - before) / H;
        self.velocity = self.velocity.lerp(v, 0.25);
        self.stride += flat(v).length() * H * 9.5;
        if let Some((_, u)) = self.swing.as_mut() {
            *u += H / if self.pass.is_some() {
                PASS_SECONDS
            } else {
                0.535
            };
            if *u >= 1. {
                self.swing = None;
                self.body.contact = None;
                // Recover a full overhead cut before beginning a new fly-by.
                self.attack_cd = if now - self.weak_at < 0.45 {
                    0.19
                } else {
                    0.079
                };
                if self.pass.take().is_some() {
                    self.attack_cd = 0.16;
                } else if self.hold <= 0.
                    && (self.salvo >= 2 || b.danger().is_some_and(|t| t < 0.56))
                {
                    self.retreat = 0.59 + roll(seed) * 0.29;
                    self.salvo = 0;
                    self.attack_cd = 0.37;
                    self.side = -self.side;
                }
            }
        }
        // A stroke is useful on the approach only if we can still brake
        // before the pivot. Use the same hand that actually hooked the plate.
        let prior = self.blades[primary].0 - before;
        if let Some(anchor) = self.player.hooks[primary] {
            let age = now - self.latched_at;
            let approach = (anchor - self.blades[primary].0).normalize_or_zero();
            let speed = self.flight.dot(approach).max(0.);
            let boosted = (speed + 2.4).min(8.5);
            let stop = boosted * boosted / (2. * Self::acceleration(gear, 29.));
            let run = self.line - self.paths[primary].wrapped();
            if self.stroke.is_none()
                && !self.circling
                && !self.detach
                && self.hold > 0.14
                && (0.055..0.32).contains(&age)
                && speed < 6.1
                && run > stop + boosted * 0.14 + if low_pivot { 1.65 } else { 2.65 }
                && self.stagger <= 0.
                && self.swing.is_none()
            {
                self.stroke = Some(now);
            }
        } else {
            self.stroke = None;
        }
        let stroke_age = self.stroke.map_or(1., |t| now - t);
        let tug = smooth(stroke_age / 0.14) * (1. - smooth((stroke_age - 0.18) / 0.24));
        let position = *p;
        let direction = self.aim_cut(g, b);
        self.blades = self.body.pose(
            scene,
            position,
            self.yaw,
            self.velocity,
            self.stride,
            self.player.hooks,
            self.outbound,
            false,
            tug,
            self.swing,
            direction,
            now,
            0.,
        );
        // Solve against the *animated* wrist, not a head-height surrogate.
        // Re-evaluate the contact after projecting around the two shells.
        for hand in 0..2 {
            let grip = self.blades[hand].0;
            if let Some(anchor) = self.player.hooks[hand] {
                let mut wrist = grip;
                let mut path = g.route(wrist, anchor, hand, primary, self.slot);
                let mut previous_error = f32::MAX;
                for _ in 0..5 {
                    let error = path.length - self.line;
                    if error <= 0.00005 || error >= previous_error {
                        break;
                    }
                    let Some((a, pivot)) = path.free() else {
                        break;
                    };
                    let free = (self.line - path.wrapped()).max(0.001);
                    wrist = pivot + (a - pivot).normalize_or_zero() * free;
                    path = g.route(wrist, anchor, hand, primary, self.slot);
                    previous_error = error;
                }
                let correction = wrist - grip;
                if path.length > self.line + 0.0001
                    || correction.length() > 0.18
                    || (!anchors.is_empty()
                        && correction.length_squared() > 1e-12
                        && !world.clear(self.player.position + correction, height))
                    || (!self.low_pivot()
                        && hand == primary
                        && flat(self.player.position + correction - g.hip).length() < 1.30)
                {
                    // A violent turn can consume the whole free span.
                    // Break contact rather than extending or teleporting.
                    self.player.hooks[hand] = None;
                    self.player.carry_flight(self.flight);
                    self.coast = true;
                    self.hold = H;
                    self.detach = false;
                    self.paths[hand].retract(grip, gear.hooks.return_mps * H);
                    continue;
                }
                self.line = self.line.min(path.length);
                if correction.length_squared() > 1e-12 {
                    self.player.position += correction;
                    for blade in &mut self.blades {
                        blade.0 += correction;
                        blade.1 += correction;
                    }
                    self.body.shift(scene, self.player.position, self.blades);
                    // Only cancel outward speed. A moving contact point
                    // can carry the fighter, but releasing never adds speed.
                    let d = correction.normalize();
                    let delta = ((self.player.position - before) / H - self.flight).dot(d);
                    // An animated boss can turn the pivot several times in
                    // quick succession. Never accumulate an unbounded launch.
                    self.flight = (self.flight + d * delta.clamp(0., 2.8)).clamp_length_max(10.5);
                }
                self.paths[hand] = path;
                if hand == primary && stroke_age < 0.14 && !self.circling {
                    // Ignore world travel and yaw. Only the animated hand
                    // pulling away from the first tangent can add momentum.
                    if let Some((a, pivot)) = path.free() {
                        let toward = (pivot - a).normalize_or_zero();
                        let arm = a - self.player.position;
                        let drawn =
                            (Quat::from_rotation_y(self.yaw - old_yaw) * prior - arm).dot(toward);
                        let kick = ((drawn - 0.08 * H) * 48.).clamp(0., 25. * H);
                        if kick > 0. && self.flight.dot(toward) < 8.5 {
                            self.flight += toward * kick;
                            if now - self.last_tug > 0.3 {
                                stats.tugs += 1;
                            }
                            self.last_tug = now;
                        }
                    }
                }
                self.plan_release(g, before, now, gear, radius, stats);
            } else if let Some(tip) = self.outbound[hand] {
                self.paths[hand] = Route::straight(grip, tip);
            } else {
                self.paths[hand].retract(grip, gear.hooks.return_mps * H);
            }
        }
    }
}
impl Boss {
    fn boss_damage(&mut self, g: &Anatomy, f: &Fighter, bit: u8) -> u32 {
        self.contact_damage(g, f.player.position, bit, |edge, r| {
            f.hurt_body().contact(edge, r)
        })
    }
    fn contact_damage(
        &mut self,
        g: &Anatomy,
        pos: Vec3,
        bit: u8,
        contact: impl Fn(Segment, f32) -> bool,
    ) -> u32 {
        let b = self;
        let center = pos + Vec3::Y * 0.19;
        if b.phase == Phase::Stomp {
            if b.fired[0] & bit == 0 && b.time >= 0.77 {
                b.fired[0] |= bit;
                if b.stomp().contains(pos) {
                    return 29;
                }
            }
            return 0;
        }
        if b.phase != Phase::Strike {
            return 0;
        }
        let a = &b.actions[b.index];
        for (i, s) in a.pose.clip.strikes.iter().enumerate() {
            if (i == 0 && a.id == "parry") || b.fired[i] & bit != 0 || b.time < s.start {
                continue;
            }
            let hit = contact_kind(s.kind)
                && b.time <= s.end
                && contact(g.blade, blade_radius(a.pose.rig.weapon))
                || b.area(i, false).is_some_and(|v| {
                    v.contains(if matches!(v, Volume::Orb { .. }) {
                        center
                    } else {
                        pos
                    })
                });
            if hit {
                b.fired[i] |= bit;
                return (a.damage as f32 * s.strength).round() as u32;
            }
        }
        0
    }
}

impl Fighter {
    fn info(&self, skills: crate::rim_game::duel::BladeSkills) -> Value {
        json!({"hp":self.vitals.hp,"hits":self.hits,"weakHits":self.weak_hits,"hookUses":self.hook_uses,
            "charge":skills.charged,"empower":skills.empowered,"position":self.player.position.to_array()})
    }
    // Let the winning stroke finish on the play-out clock. No further
    // combat decisions, contacts or damage can occur after the final hit.
    fn finish_cut(
        &mut self,
        boss: Vec3,
        seal: Option<Vec3>,
        now: f32,
        over: f32,
        reel: f32,
        falling: bool,
    ) {
        if self.down_at.is_some() {
            return;
        }
        if let Some((_, phase)) = &mut self.swing {
            *phase += H / if self.pass.is_some() {
                PASS_SECONDS
            } else {
                0.535
            };
            if *phase >= 1. {
                self.swing = None;
                self.pass = None;
                self.body.contact = None;
            }
        }
        if !falling && over <= PUSH_OFF {
            if let Some(seal) = seal.filter(|_| self.latched_seal()) {
                // Follow the moving clasp while braced. The same offset
                // on both ends preserves the remaining line length.
                let offset = seal - self.last_seal;
                self.player.position += offset;
                for anchor in self.player.hooks.iter_mut().flatten() {
                    *anchor += offset;
                }
                self.last_seal = seal;
            }
            return;
        }
        if !falling && over - H <= PUSH_OFF {
            self.body.release = Some((now, self.player.hooks));
            self.player.hooks = [None; 2];
            self.outbound = [None; 2];
            self.hold = 0.;
        }
        for (path, blade) in self.paths.iter_mut().zip(self.blades) {
            path.retract(blade.0, H * reel);
        }
        let p = &mut self.player.position;
        if p.y > 0. {
            if !falling && over - H <= PUSH_OFF {
                let away = flat(*p - boss).normalize_or(Vec3::Z);
                let tangent = self.velocity.reject_from_normalized(away);
                self.velocity = away * 2.45 + flat(tangent).clamp_length_max(1.8) + Vec3::Y * 1.15;
            }
            self.velocity.y -= 9.81 * H;
            *p += self.velocity * H;
            if p.y <= 0. {
                p.y = 0.;
                self.body.landing = Some(now);
                self.velocity.y = 0.;
            }
        } else {
            self.velocity = flat(self.velocity) * 0.84;
            *p += self.velocity * H;
        }
        self.stride += flat(self.velocity).length() * H * 9.5;
    }
    fn draw(&mut self, scene: &mut SceneManager, clock: f32, over: f32) -> [Option<Segment>; 2] {
        // over == H is the killing tick itself. The attacking pose has
        // already supplied the collision and is still in the scene. A
        // second pose without its aim target would move the winning hand.
        let resting = over > H || self.down_at.is_some();
        if resting {
            let age = self.down_at.map_or(over, |at| clock - at);
            self.blades = self.body.pose(
                scene,
                self.player.position,
                self.yaw,
                if self.down_at.is_some() {
                    Vec3::ZERO
                } else {
                    self.velocity
                },
                self.stride,
                self.player.hooks,
                [None; 2],
                false,
                0.,
                self.swing,
                None,
                clock,
                if self.vitals.hp == 0 {
                    smooth(age / 0.92)
                } else {
                    0.
                },
            );
        }
        std::array::from_fn(|i| {
            let mut path = self.paths[i];
            if resting {
                let grip = self.blades[i].0;
                if let Some(anchor) = self.player.hooks[i].filter(|_| self.latched_seal()) {
                    path = Route::straight(grip, anchor);
                } else {
                    path.retract(grip, 0.);
                }
            }
            path.draw(scene, self.ropes[i]);
            path.free()
        })
    }
    fn draw_hit(&mut self, scene: &mut SceneManager, clock: f32, warning: Option<(Vec3, f32)>) {
        let flash = self
            .flash
            .map(|(p, at)| (p, clock - at))
            .filter(|(_, age)| *age < 0.32);
        let received = self.flash.is_some_and(|(_, at)| at == self.hurt_at);
        self.feedback.feedback(scene, flash, warning, received);
    }
    #[allow(clippy::too_many_arguments)]
    fn resolve(
        &mut self,
        b: &Boss,
        g: &Anatomy,
        now: f32,
        gear: &Loadout,
        stats: &mut Stats,
        old: Blades,
        incoming: u32,
    ) -> (u32, bool) {
        let (mut outgoing, mut interrupt) = (0, false);
        let f = self;
        f.sweep = None;
        f.trail.sample(
            f.swing
                .filter(|_| !f.landed)
                .map(|(i, _)| (i, old[i].1, f.blades[i].1)),
        );
        if let Some((i, t)) = f.swing {
            // A hand drawn back beside the seal can already overlap its
            // volume. Wait for the blade to turn into the descending cut.
            let active = if f.latched_seal() { 0.47 } else { 0.34 };
            if !f.landed && (active..0.775).contains(&t) {
                // Sweep the actual segment between adjacent poses. A miss
                // leaves the shared one-shot charge untouched.
                let (p, q) = f.blades[i];
                f.sweep = Some((old[i].1, q));
                let (direct, swept, skin) = if f.pass.is_some() {
                    let blade = f.armor.edge(&g.armor_frames, p, q);
                    let tip = if blade.is_none() {
                        f.armor.edge(&g.armor_frames, old[i].1, q)
                    } else {
                        None
                    };
                    (blade.map(|_| false), tip.map(|_| false), blade.or(tip))
                } else {
                    (g.strike((p, q)), g.strike((old[i].1, q)), None)
                };
                let hit = direct.max(swept);
                if b.blocks_blade(g, (p, q), (old[i].1, q))
                    || hit.is_some() && b.guarding() && b.guard(g).contains(f.player.position)
                {
                    f.landed = true;
                    f.stagger = 0.16;
                    f.retreat = 0.43;
                    f.flash = Some((q, now));
                } else if let Some(critical) = hit {
                    let dive = f.player.diving()
                        || f.player.position.y > 0.62
                        || f.pass.is_some() && !f.player.grounded();
                    let blade = gear.weapon;
                    let base = match (dive, critical) {
                        (true, true) => blade.dive_critical,
                        (false, true) => blade.critical,
                        (true, false) => blade.dive,
                        _ => blade.body,
                    };
                    // Channeling spells leave the caster vulnerable to a
                    // charged cut. Interrupt before the marker, never undo a heal.
                    // Only spend a saved charge away from the seal to
                    // interrupt an actual heal before its effect goes off.
                    if f.pass.is_some()
                        && b.phase == Phase::Strike
                        && b.actions[b.index].id == "heal"
                        && b.time < b.actions[b.index].pose.clip.strikes[0].at
                        && now >= f.recharge
                        && f.skills.activate(SkillButton::A, gear.skills[0])
                    {
                        f.recharge = now + 3.65;
                    }
                    let charged = f.skills.snapshot().charged;
                    if b.phase == Phase::Strike && charged {
                        let a = &b.actions[b.index].pose;
                        let spell = a.clip.strikes[0];
                        if matches!(spell.kind, StrikeKind::Heal | StrikeKind::Ward)
                            && b.time < spell.at
                        {
                            interrupt = true;
                        }
                    }
                    // A swept tip can be closer but fail the rear-side check.
                    // Only sample the segment which actually earned this hit.
                    let tip_only = direct != hit;
                    let from = if tip_only { old[i].1 } else { p };
                    let contact = if critical {
                        closest(g.weak, (from, q))
                    } else {
                        skin.or_else(|| f.armor.edge(&g.armor_frames, from, q))
                            .map_or(q, |(_, point)| point)
                    };
                    if charged {
                        f.skills.impact = Some((contact, 0.));
                    }
                    outgoing = f.skills.strike(base);
                    f.landed = true;
                    f.body.contact =
                        Some((now, f.aim_cut(g, b).unwrap_or(q - p).normalize_or(Vec3::Z)));
                    f.last_hit = now;
                    f.contact_point = contact;
                    // The other wrist can already be preparing the next attack.
                    // Keep the winning weapon even after the swing is cleared.
                    f.blade_hit = Some(shot::BladeHit::new(
                        f.body.blade_id(i),
                        (p, q),
                        old[i],
                        contact,
                        tip_only,
                    ));
                    if !critical {
                        f.cut_angle = g.cut_angle(f.player.position + Vec3::Y * 0.215, contact, i);
                    }
                    stats.hero_hits += 1;
                    f.hits += 1;
                    if critical {
                        stats.weak_hits += 1;
                        f.weak_hits += 1;
                        stats.charged_weak += u32::from(charged);
                        f.weak_at = now;
                    }
                    if !dive {
                        stats.ground_hits += 1;
                    } else if let Some((slot, _)) = skin {
                        stats.air_hits += 1;
                        f.last_cut = now;
                        f.cut_slot = slot;
                    }
                    // A's blue discharge is drawn only by the shared blade shader.
                    if !charged {
                        f.flash = Some((contact, now));
                    }
                    stats.last_damage = now;
                }
            }
        }
        if incoming > 0 {
            let before = f.vitals.hp;
            f.vitals.hit(incoming);
            if f.vitals.hp < before {
                f.hurt_at = now;
                let chest = f.player.position + Vec3::Y * 0.22;
                let edge = closest(chest, g.blade);
                let from = if edge.distance_squared(chest) < 0.92 {
                    edge
                } else {
                    b.pos
                };
                let local = Quat::from_rotation_y(-f.yaw) * (from - chest);
                let shoulder = if local.x.abs() < 0.015 {
                    f.side
                } else {
                    local.x.signum()
                };
                f.body.wound = Some((now, shoulder, (incoming as f32 / 32.).clamp(0.63, 1.14)));
                if f.vitals.hp == 0 {
                    f.down_at = Some(now);
                    f.fall_height = f.player.position.y.max(0.);
                    if !matches!(b.phase, Phase::Throw(_)) {
                        f.velocity = Vec3::ZERO;
                    }
                    f.swing = None;
                    f.pass = None;
                    f.hold = 0.;
                    f.paths = [Route::default(); 2];
                    f.player.hooks = [None; 2];
                    f.outbound = [None; 2];
                    f.dash = None;
                    f.sweep = None;
                }
            }
            f.stagger = 0.21;
            f.flash = (!matches!(b.phase, Phase::Throw(_)))
                .then_some((f.player.position + Vec3::Y * 0.24, now));
            stats.boss_hits += 1;
            stats.last_damage = now;
        }
        (outgoing, interrupt)
    }
}

fn hunter<'a>(first: &'a Fighter, partners: &'a [Fighter], index: usize) -> &'a Fighter {
    if index == 0 {
        first
    } else {
        &partners[index - 1]
    }
}

impl Duel {
    fn focused(&self) -> &Fighter {
        hunter(&self.fighter, &self.partners, self.focus_hunter)
    }

    // Settings affect presentation only. Clear the interpolated insert even
    // when paused, without advancing combat or changing the round seed.
    pub fn set_hit_effects(&mut self, scene: &mut SceneManager, hunter: bool, boss: bool) {
        if (self.hunter_fx, self.boss_fx) == (hunter, boss) {
            return;
        }
        self.motion.finish(scene);
        self.hunter_fx = hunter;
        self.boss_fx = boss;
        if !hunter {
            self.nape = NapeShot::default();
        }
        if !boss {
            self.hurt_at = -2.;
        }
    }

    // A committed strike never homes onto a different hunter. While pursuing,
    // score every living opponent, retaining the target on near ties.
    fn choose_target(&mut self) {
        let b = &mut self.boss;
        if self.partners.is_empty() || b.phase != Phase::Pursue {
            return;
        }
        let current = hunter(&self.fighter, &self.partners, self.target_hunter);
        if current.vitals.hp > 0 && self.time < self.next_target {
            return;
        }
        let forward = Quat::from_rotation_y(b.yaw) * Vec3::Z;
        let threat = |f: &Fighter| {
            let delta = flat(f.player.position - b.pos);
            let sight = delta.normalize_or_zero().dot(forward) > -0.18;
            let pulling = f.player.hooks.iter().any(Option::is_some) && f.dash.is_none();
            if !sight && !pulling {
                return 0.;
            }
            let close = if sight {
                (8. - delta.length()).max(0.)
            } else {
                0.
            };
            close
                + if pulling { 2.1 } else { 0. }
                + if f.hits > 0 && self.time - f.last_hit < 0.62 {
                    1.8
                } else {
                    0.
                }
        };
        let mut best = if current.vitals.hp == 0 {
            -1.
        } else {
            threat(current) + 0.87
        };
        let mut next = self.target_hunter;
        for (i, f) in std::iter::once(&self.fighter)
            .chain(&self.partners)
            .enumerate()
        {
            if i == self.target_hunter || f.vitals.hp == 0 {
                continue;
            }
            let score = threat(f);
            if score > best {
                next = i;
                best = score;
            }
        }
        self.next_target = self.time + 0.28;
        if next == self.target_hunter {
            return;
        }
        self.target_hunter = next;
        self.next_target = self.time + 1.15;
        b.think = self.time;
        b.motion = Vec3::ZERO;
        b.flank_seen = None;
    }

    // A trade can end the fight on the same tick as a hunter's death.
    // Finish their reaction before tracking the living teammates.
    fn follow_survivor(&mut self, now: f32) {
        if self.fighter.vitals.hp == 0
            && now - self.hurt_at >= 0.425
            && self.focused().vitals.hp == 0
        {
            if let Some(i) = self.partners.iter().position(|f| f.vitals.hp > 0) {
                self.focus_hunter = i + 1;
                self.nape = NapeShot::default();
            }
        }
    }

    fn tick(&mut self, scene: &mut SceneManager) {
        if let Some(city) = &mut self.district {
            city.tick(scene, &mut self.world, None);
        }
        for f in std::iter::once(&mut self.fighter).chain(&mut self.partners) {
            if let Some(at) = f.down_at {
                let age = self.time + self.over + H - at;
                if f.player.position.y > 0. {
                    f.player.position += flat(f.velocity) * H;
                    f.player.position.y =
                        (f.fall_height + f.velocity.y * age - 4.905 * age * age).max(0.);
                }
            }
        }
        if self.over > 0. {
            self.over += H;
            self.follow_survivor(self.time + self.over);
            let seal = (self.over <= PUSH_OFF && self.boss.vitals.hp == 0).then(|| {
                let key = self
                    .boss
                    .key(self.time + self.over, smooth(self.over / 0.92));
                let g = self.boss.geom(key);
                g.weak
            });
            let before = self.focused().player.position;
            for (i, f) in std::iter::once(&mut self.fighter)
                .chain(&mut self.partners)
                .enumerate()
            {
                // If a teammate kills the giant, drop the captured hunter
                // immediately. Never give them the winner's push-off impulse.
                let falling = matches!(self.boss.phase, Phase::Throw(grab) if grab.target==i && grab.caught());
                f.finish_cut(
                    self.boss.pos,
                    seal,
                    self.time + self.over,
                    self.over,
                    self.gear.hooks.return_mps,
                    falling,
                );
                f.skills.advance(H);
            }
            if self.nape.blend > 0. {
                self.nape.focus += (self.focused().player.position - before) * 0.72;
            }
            let p = self.focused().player.position + Vec3::Y * 0.21;
            if self.over > 0.165 {
                self.nape.blend = (self.nape.blend - H / 0.48).max(0.);
            }
            let mid = p.lerp(self.boss.pos + Vec3::Y * 2.1, 0.52);
            self.focus = self.focus.lerp(mid, 0.084);
            let span = (mid.distance(p) * 2.25 + 2.8).clamp(6.7, 12.5);
            self.span += (span - self.span) * 0.074;
            self.camera_angle += H * 0.19 * smooth((self.over - 0.24) / 0.55);
            if self.over >= 3. {
                self.reset(scene);
            }
            return;
        }
        self.time += H;
        let now = self.time;
        self.choose_target();
        // Commit before advancing the skill clock. A cancelled spell cannot
        // fire or apply its buff on the tick the hand leaves the weapon.
        if self.boss.can_counter(now) {
            let g = self.boss.geom(self.boss.key(now, 0.));
            if let Some((grab, threat)) = std::iter::once(&self.fighter)
                .chain(&self.partners)
                .enumerate()
                .filter_map(|(i, f)| Some((Throw::attempt(&g, i, f)?, f)))
                .min_by(|(_, a), (_, b)| {
                    a.player
                        .position
                        .distance_squared(g.weak)
                        .total_cmp(&b.player.position.distance_squared(g.weak))
                })
            {
                self.target_hunter = grab.target;
                let incoming = threat.swing.is_some() || threat.skills.snapshot().charged;
                self.boss.begin_counter(grab, incoming, now, &mut self.rng);
            }
        }
        let target = hunter(&self.fighter, &self.partners, self.target_hunter);
        let old_pos = self.boss.pos;
        self.boss
            .advance(scene, target, self.radius, now, &mut self.rng);
        if !self.anchors.is_empty() {
            self.boss.pos = destruction::advance(
                scene,
                &mut self.world,
                self.district.as_deref_mut(),
                old_pos,
                self.boss.pos,
                1.,
                None,
            );
            self.boss.velocity = (self.boss.pos - old_pos) / H;
        }
        self.boss.advance_footwork();
        let g = self.boss.geom(self.boss.key(now, 0.));
        let b = &mut self.boss;
        if let Some(city) = &mut self.district {
            city.strike(scene, &mut self.world, b, &g, None);
        }
        let mut old = [self.fighter.blades; MAX_HUNTERS];
        let mut damage = [0; MAX_HUNTERS];
        // Freeze the giant's pose for both contact queries. Neither hunter
        // changes the other's pending hit by interrupting a spell first.
        for (i, f) in std::iter::once(&mut self.fighter)
            .chain(&mut self.partners)
            .enumerate()
        {
            if f.vitals.hp == 0 {
                // In a continuing round retire a fallen hunter's auras after
                // the hit frame. The final pose keeps its charges until reset.
                f.skills = SkillState::default();
                continue;
            }
            // A falling house leaves an open footprint until the rubble
            // settles. A throw owns the chest only while the palm is closed.
            if self.district.is_some()
                && !matches!(b.phase, Phase::Throw(grab) if grab.target == i && grab.holding(b.time - H))
            {
                f.clear_masonry(scene, &self.world, now);
            }
            old[i] = f.blades;
            if let Phase::Throw(grab) = &mut b.phase {
                if grab.target == i && grab.caught() && !grab.landed {
                    damage[i] = grab.carry(
                        f,
                        scene,
                        &g,
                        b.time,
                        now,
                        &self.gear,
                        &self.world,
                        b.pos,
                        b.yaw,
                    );
                    continue;
                }
            }
            // A hand may interrupt the hunter after the wrist solver ran.
            // In that tick retract from the previous paid-out path, just as
            // on a manual release, without a second pull or a free extra tick.
            let interrupted_paths = match b.phase {
                Phase::Throw(hand)
                    if hand.target == i && hand.kind != Counter::Cover && hand.active(b.time) =>
                {
                    Some(f.paths)
                }
                _ => None,
            };
            f.advance(
                scene,
                b,
                &g,
                now,
                &self.world,
                &self.anchors,
                &self.gear,
                self.radius,
                &mut self.stats,
                &mut self.rng,
            );
            damage[i] = b.boss_damage(&g, f, 1 << i);
            if let Phase::Throw(grab) = &mut b.phase {
                if grab.target == i {
                    match grab.kind {
                        Counter::Throw => grab.catch(f, &g, b.time),
                        Counter::Shove => damage[i] = grab.shove(f, &g, b.time, now),
                        Counter::Cover => {}
                    }
                    if let Some(paths) = interrupted_paths {
                        if grab.caught() || damage[i] != 0 {
                            f.paths = paths;
                            for (path, blade) in f.paths.iter_mut().zip(f.blades) {
                                path.retract(blade.0, self.gear.hooks.return_mps * H);
                            }
                        }
                    }
                }
            }
        }
        let mut response = None;
        let mut combined_damage = 0u32;
        let mut strongest = 0;
        let mut interrupt = false;
        for (i, f) in std::iter::once(&mut self.fighter)
            .chain(&mut self.partners)
            .enumerate()
        {
            if f.vitals.hp == 0 {
                continue;
            }
            if let Some(city) = &mut self.district {
                let p = f.player.position;
                let debris = city.hazard(
                    &self.world,
                    1 << i,
                    (p + Vec3::Y * 0.05, p + Vec3::Y * 0.37),
                    0.075,
                    Some(f),
                );
                damage[i] = damage[i].max(debris);
            }
            let (dealt, break_cast) =
                f.resolve(b, &g, now, &self.gear, &mut self.stats, old[i], damage[i]);
            if dealt > 0 && dealt >= strongest {
                strongest = dealt;
                let critical = f.weak_at == now;
                let hand = f.swing.map_or(1, |(i, _)| i);
                let from = Quat::from_rotation_y(-b.yaw) * (f.player.position - b.pos);
                let side = if from.x.abs() > 0.15 {
                    from.x.signum()
                } else if hand == 1 {
                    1.
                } else {
                    -1.
                };
                response = Some(Blow {
                    at: now,
                    side: side * b.actions[b.index].pose.rig.flip,
                    forward: if critical { 1. } else { -from.z.signum() },
                    strength: if critical {
                        1.
                    } else if f.player.position.y > 1. {
                        0.50
                    } else {
                        0.29
                    },
                });
            }
            combined_damage = combined_damage.saturating_add(dealt);
            interrupt |= break_cast;
        }
        if combined_damage > 0 {
            b.vitals.hit(combined_damage);
            b.blow = response;
        }
        if interrupt {
            b.interrupted = Some(b.base_key(now, 0.));
            b.walk = None;
            b.phase = Phase::Pursue;
            b.time = -0.31;
            if let Some(fx) = b.actions[b.index].pose.effects.as_ref() {
                scene.set_object_position(fx.id, BELOW);
            }
        }
        if b.phase == Phase::Strike && b.time == 0. {
            self.stats.casts += 1;
        }
        self.stats.longest = self.stats.longest.max(now - self.stats.last_damage);
        // Only player one's contacts own time, ink and inserts. If they fall,
        // keep the surviving squad visible, without inheriting those effects.
        let first = &self.fighter;
        if self.boss_fx
            && first.hurt_at == now
            && (first.weak_at != now
                || first.vitals.hp == 0
                || self.partners.is_empty()
                || !self.hunter_fx)
        {
            self.hurt_at = now;
            let away = facing(flat(first.player.position - b.pos));
            self.hurt_angle = away
                + if (self.camera_angle - away).sin() < 0. {
                    -1.09
                } else {
                    1.09
                };
        }
        self.follow_survivor(now);
        let b = &self.boss;
        let first = &self.fighter;
        let f = hunter(first, &self.partners, self.focus_hunter);
        if b.vitals.hp == 0
            || (first.vitals.hp == 0 && self.partners.iter().all(|o| o.vitals.hp == 0))
        {
            self.over = H;
        }
        // Track the visible side of the giant. Anticipate the flight so
        // the silhouette stays clear while the camera closes on the seal.
        let p = f.player.position + Vec3::Y * 0.2;
        let delta = flat(p - g.hip);
        let wide = flat(p.lerp(g.hip, 0.54)).with_y(3.12 + 0.25 * (g.head.y - 5.3) + 0.13 * p.y);
        let dive = smooth((p.y - 0.9) / 2.95) * smooth((5.38 - p.distance(g.weak)) / 3.35);
        let pivot = f.player.hooks[f.lead_hand()].filter(|_| f.dash.is_none() && f.low_pivot());
        let focus = pivot.map_or_else(
            || wide.lerp(p.lerp(g.weak, 0.39), dive),
            |leg| p.lerp(leg, 0.5) + Vec3::Y * 0.68,
        );

        let wide_span = (delta.length() * 0.88 + 5.25).clamp(10.43, 18.3);
        let close = 1.28 + 1.4 * p.distance(g.weak).min(3.6);
        let span = pivot.map_or(wide_span + (close - wide_span) * dive, |leg| {
            (p.distance(leg) + 3.6).clamp(5.65, 10.43)
        });
        // Include every surviving fighter in the wide shot. The downed
        // player's final reaction may briefly keep them in frame as well.
        let team = || {
            std::iter::once(first)
                .chain(&self.partners)
                .enumerate()
                .filter_map(|(i, o)| (o.vitals.hp > 0 || i == self.focus_hunter).then_some(o))
                .map(|o| o.player.position + Vec3::Y * 0.2)
        };
        let group = if !self.partners.is_empty() {
            let (sum, n) = team().fold((Vec3::ZERO, 0), |(sum, n), p| (sum + p, n + 1));
            (n > 1).then(|| sum / n as f32)
        } else {
            None
        };
        let (focus, span) = if let Some(mid) = group {
            let wide = mid
                .lerp(g.hip, 0.44)
                .with_y((mid.y * 0.54 + 1.86).clamp(2.35, 4.6));
            let extent = team().fold(wide.distance(g.head), |r, p| r.max(wide.distance(p)));
            (wide, (extent * 2.15 + 1.25).clamp(8.7, 35.))
        } else {
            (focus, span)
        };
        self.focus = self.focus.lerp(focus, 0.064 + 0.108 * dive);
        self.span += (span - self.span) * if self.span < span { 0.127 } else { 0.082 };
        let facing_hunter = facing(delta);
        let side = if (facing_hunter - self.camera_angle).sin() > 0. {
            -1.
        } else {
            1.
        };
        let chase = facing_hunter + side * 0.93;
        let angle = if let Some(mid) = group {
            let toward = flat(mid - g.hip);
            if toward.length_squared() > 2.25 {
                facing(toward) - 0.58
            } else {
                self.camera_angle
            }
        } else if f.hold > 0. && !f.latched_seal() {
            // Travel beside the fighter. Turning to face the rear before
            // the swing would hide the initial latch behind the giant.
            let flank = flat(g.anchor[f.flank] - g.anchor[1 - f.flank]).normalize_or(Vec3::X);
            // Start the camera turn on the climb. Waiting for the arc
            // alone puts both the wrist and the chain over the pauldron.
            let climb = smooth((p.y - 1.85) / 1.9);
            let weight = climb * (0.32 + 0.58 * smooth(f.arc / 0.88));
            facing(flank.lerp(flat(g.rear), weight))
        } else if f.latched_seal() || dive > 0.5 {
            let from_back = facing(g.rear);
            let behind = turn(self.camera_angle, from_back, PI);
            behind + (self.camera_angle - behind).signum() * 0.68
        } else {
            chase
        };
        self.camera_angle = turn(
            self.camera_angle,
            angle,
            H * if group.is_some() {
                0.63
            } else if f.circling && !f.latched_seal() {
                2.92
            } else if f.hold > 0. {
                2.28
            } else {
                1.36
            },
        );
        if self.hunter_fx && self.focus_hunter == 0 {
            self.nape.track(f, &g, now, self.camera_angle);
        }
        self.clear_lens(false);
        // Start at arm's reach, once the camera is behind the hunter.
        // The wipe runs on the viewer clock, including the slowdown on approach.
        if self.nape.blend > 0.
            && self.nape.brush < 1.
            && (self.nape.brush > 0. || (self.nape.blend >= 0.8 && self.nape.span < 1.33))
        {
            let rate = self.framing().rate(1.);
            self.nape.brush = (self.nape.brush + H / (0.44 * rate)).min(1.);
        }
    }
}

impl Duel {
    fn shot_clock(&self) -> f32 {
        // The first nonzero over value marks contact, not a second tick.
        self.time + (self.over - H).max(0.)
    }
    fn render(&mut self, scene: &mut SceneManager) -> Result<(), String> {
        let death = smooth(self.over / 0.92);
        let clock = self.shot_clock();
        // The translucent gold target is drawn after FXAA. Fold it into
        // the clasp as the ink edge reaches the centre of the composition.
        // The rendered contact, attachment and damage volumes stay intact.
        let seal_size = if self.nape.blend > 0. {
            let wipe = self.manga(self.framing(), clock).wipe;
            1. - smooth((wipe - 0.08) / 0.25) + smooth((wipe - 1.64) / 0.25)
        } else {
            1.
        };
        let b = &mut self.boss;
        let mut chains = self.fighter.draw(scene, clock, self.over);
        for other in &mut self.partners {
            let more = other.draw(scene, clock, self.over);
            // The shared seal has two slots for travelling glints.
            if let Some(link) = more.into_iter().flatten().next() {
                chains = [chains.into_iter().flatten().next(), Some(link)];
            }
        }
        let key = b.key(clock, if b.vitals.hp == 0 { death } else { 0. });
        let a = &mut b.actions[b.index].pose;
        let t = if b.phase == Phase::Strike { b.time } else { 0. };
        let rotation = Quat::from_rotation_y(b.yaw);
        let marker = flat(b.target) + Vec3::Y * 0.07;
        if let Some(fx) = a.effects.as_mut() {
            fx.target = Some(rotation.inverse() * (marker - b.pos) / 3.36);
        }
        scene.set_object_transform(a.actor, b.pos, Vec3::Y * b.yaw, Vec3::splat(b.scale));
        a.sample_pose(
            scene,
            t,
            key,
            b.phase == Phase::Strike && self.over < 0.24,
            clock,
            false,
        )?;
        let hit = a.clip.strikes[0];
        let warning = if b.phase == Phase::Stomp && b.time < 0.77 {
            Some((marker, 2.51))
        } else if b.phase == Phase::Strike && (0. ..0.74).contains(&(hit.at - t)) {
            match hit.kind {
                StrikeKind::Meteor => Some((marker, 3.78)),
                StrikeKind::Bolt => Some((marker, 1.47)),
                _ => None,
            }
        } else {
            None
        };
        if b.phase == Phase::Stomp && (0.77..1.15).contains(&b.time) {
            let v = (b.time - 0.77) / 0.38;
            let r = 0.46 + 2.14 * smooth(v);
            scene.set_object_transform(self.pulse, marker, Vec3::ZERO, Vec3::new(r, 1. - v, r));
        } else {
            scene.set_object_position(self.pulse, BELOW);
        }
        let g = b.geom(key);
        self.seal
            .seal(scene, g.weak, g.rear, clock, chains, seal_size);
        self.fighter.draw_hit(scene, clock, warning);
        for other in &mut self.partners {
            other.draw_hit(scene, clock, None);
        }
        Ok(())
    }
    pub fn step(&mut self, scene: &mut SceneManager, dt: f32) -> Result<String, String> {
        if !dt.is_finite() || dt < 0. {
            return Err("Invalid elapsed duel time".into());
        }
        self.motion.finish(scene);
        self.accumulator += dt.min(0.12);
        while self.accumulator >= H {
            self.accumulator -= H;
            self.tick(scene);
        }
        self.render(scene)?;
        Ok(self.status().to_string())
    }
    pub(crate) fn blade_frame(&self) -> (f32, crate::rim_game::duel::BladeSkills) {
        self.motion
            .blades(self.shot_clock(), self.fighter.skills.snapshot())
    }
    fn status(&self) -> Value {
        let f = self.focused();
        let b = &self.boss;
        let action = match b.phase {
            Phase::Strike => b.actions[b.index].id.as_str(),
            Phase::Stomp => "stomp",
            Phase::Throw(_) if b.vitals.hp == 0 => "fallen",
            Phase::Throw(grab) => grab.action(b.time),
            _ => "chase",
        };
        let player = if self.over == 0.
            && matches!(b.phase, Phase::Throw(grab) if grab.target==self.focus_hunter && grab.holding(b.time))
        {
            "caught"
        } else if f.stagger > 0. {
            "hurt"
        } else if let Some(d) = f.dash {
            if d.is_wall() {
                if d.latched.is_some() {
                    "wall"
                } else {
                    "wallShot"
                }
            } else if d.sliding {
                "slide"
            } else if d.latched.is_some() {
                "dash"
            } else {
                "floor"
            }
        } else if f.pass.is_some() {
            "pass"
        } else if f.swing.is_some() {
            if f.player.position.y > 0.52 {
                "dive"
            } else {
                "slash"
            }
        } else if f.coast && f.outbound.iter().all(Option::is_none) {
            "coast"
        } else if f.hold <= 0. && f.paths.iter().any(|route| route.tip().is_some()) {
            "retract"
        } else if f.hold > 0. {
            if f.low_pivot() && f.player.hooks.iter().any(Option::is_some) {
                match f.slot {
                    2 | 3 => "shin",
                    4 | 5 => "thigh",
                    6 => "hip",
                    _ => "foot",
                }
            } else if f.latched_seal() {
                "transfer"
            } else if f.circling && f.outbound.iter().any(Option::is_some) {
                "second"
            } else if f.circling {
                "hook"
            } else if f.player.hooks.iter().any(Option::is_some) {
                "winch"
            } else {
                "fire"
            }
        } else if f.dodge > 0. {
            "dodge"
        } else if f.retreat > 0. {
            "retreat"
        } else {
            "approach"
        };
        let view = self.motion.view.unwrap_or_else(|| self.framing());
        let strike = view.strike;
        let over = if strike.hits == self.stats.hero_hits {
            self.over
        } else {
            0.
        };
        let skills = if self.focus_hunter == 0 {
            strike.skills
        } else {
            strike.partners[self.focus_hunter - 1]
        };
        let mut state = json!({"round":self.round,"time":self.time,"over":over,"hero":f.vitals.hp,"boss":strike.hp,"bossMax":b.vitals.max_hp,
            "shield":strike.shield,"charge":skills.charged,"empower":skills.empowered,
            "action":action,"heroAction":player,"arc":f.arc.to_degrees().round() as u32,"phase":b.time,"heroHits":strike.hits,
            "destroyedBlocks":self.district.as_ref().map_or(0,|c|c.destroyed),
            "cityCut":self.district.as_ref().and_then(|c|c.blade_cut).map(|p|p.to_array()),
            "bossHits":self.stats.boss_hits,"weakHits":strike.weak,"weakHit":strike.weak==self.stats.weak_hits && self.time-f.weak_at<0.64,"hookUses":self.stats.uses,"dodgeCount":self.stats.dodges,
            "brace":if b.phase==Phase::Pursue && b.anticipation(self.time).abs()>0.12 {b.brace_side}else{0.},
            "opening":b.phase==Phase::Pursue && (1.09..1.55).contains(&(self.time-b.brace_at)),
            "buildingHooks":self.stats.building_hooks, "dashes":self.stats.dashes,"early":self.stats.early,
            "airHits":self.stats.air_hits,"airHit":if self.time-f.last_cut<0.7 {Some(f.cut_slot)} else {None},
            "grappling":f.player.hooks.iter().any(Option::is_some),
            "grips":f.history,"gripAge":self.time-f.latched_at,"grippedSeal":f.last_grip_was_seal,
            "grip":if f.dash.is_none() && f.player.hooks[f.lead_hand()].is_some(){Some(f.slot)}else{None},
            "speed":f.velocity.length(), "tugging":self.time-f.last_tug<0.24,
            "tugs":self.stats.tugs, "escaping":self.time-f.last_escape<0.39, "escapes":self.stats.escapes,
            "cables":std::array::from_fn::<_,2,_>(|i| {
                let line=&f.paths[i];
                let phase=if f.player.hooks[i].is_some(){"attached"}else if f.outbound[i].is_some(){"out"}else if line.length>0.{"back"}else{"idle"};
                json!([phase,line.length,line.wrapped()])
            }),
            "hunter":(f.player.position + Vec3::Y*0.215).to_array()});
        state["focusHunter"] = self.focus_hunter.into();
        if !self.partners.is_empty() {
            state["team"] = Value::Array(
                std::iter::once(self.fighter.info(strike.skills))
                    .chain(
                        self.partners
                            .iter()
                            .zip(strike.partners)
                            .map(|(f, skills)| f.info(skills)),
                    )
                    .collect(),
            );
            state["bossTarget"] = self.target_hunter.into();
        }
        state["wide"] = json!({"target":view.wide.0.to_array(),"span":view.wide.1,"yaw":view.wide.2,"tilt":self.orbit_tilt});
        state["target"] = json!(view.focus.to_array());
        state["span"] = view.span.into();
        state["yaw"] = view.yaw.into();
        state["nape"] = view.close.into();
        let panel = self.manga(view, self.blade_frame().0);
        state["wipe"] = panel.wipe.into();
        state["quip"] = json!(panel.quip);
        state["retort"] = json!(panel.retort);
        state["lettering"] = panel.lettering.map(|v| json!(v)).unwrap_or(Value::Null);
        state["slow"] = view.slow.into();
        state["hurt"] = view.hurt.into();
        state["bank"] = view.bank.into();
        state["tilt"] = view.tilt.into();
        state["cut"] = view.cut.into();
        state
    }
}

#[cfg(test)]
#[path = "attack_bouts.rs"]
mod bouts;
#[cfg(test)]
mod tests {
    use super::super::tests::load;
    use super::*;
    pub(super) fn setup(scene: &mut SceneManager, weapon: &str, chains: bool, seed: u32) -> Setup {
        let mut d: Value =
            serde_json::from_str(include_str!("../examples/thalassa-attacks/duel.json")).unwrap();
        let kit = d["kit"].take();
        d["bossHp"] = d["health"][weapon].take();
        let defs = [
            include_str!("../examples/thalassa-attacks/attacks.json"),
            include_str!("../examples/thalassa-attacks/basic.json"),
            include_str!("../examples/thalassa-attacks/spells.json"),
            include_str!("../examples/thalassa-attacks/swords.json"),
            include_str!("../examples/thalassa-attacks/tachi.json"),
        ];
        let moves = defs
            .iter()
            .flat_map(|data| serde_json::from_str::<Vec<Value>>(data).unwrap())
            .filter(|m| m["weapon"] == weapon)
            .map(|m| {
                let id = m["id"].as_str().unwrap();
                let v = &kit[id];
                json!({"clip":m["clip"],"id":id,"damage":v[0],"cooldown":v[1],"range":v[2]})
            })
            .collect::<Vec<_>>();
        let mut actor = |name: &str| load(scene, name);
        d["boss"] = json!(actor(match weapon {
            "axe" | "staff" => "thalassa-attacks/warden-body",
            "tachi" => "thalassa-attacks/mukade",
            _ => "thalassa-attacks/warden-sword",
        }));
        if weapon == "tachi" {
            d["weaponModel"] = json!(actor("thalassa-attacks/mukade-tachi"));
        } else if weapon == "axe" || weapon == "staff" {
            d["weaponModel"] = json!(actor(if weapon == "axe" {
                "thalassa-attacks/court-axe"
            } else {
                "thalassa-attacks/star-staff"
            }));
        }
        d["hero"] = json!(actor("thalassa-attacks/duelist"));
        d["blades"] = json!([actor("thalassa/blade-left"), actor("thalassa/blade-right")]);
        d["ropes"] = json!([
            actor("thalassa-attacks/chain"),
            actor("thalassa-attacks/chain")
        ]);
        d["feedback"] = json!(actor("thalassa-attacks/ember"));
        d["seal"] = json!(actor("thalassa-attacks/gold"));
        d["pulse"] = json!(actor("thalassa/pulse"));
        d["moves"] = json!(moves);
        d["loadout"] =
            serde_json::from_str(include_str!("../examples/thalassa/loadouts.json")).unwrap();
        for key in ["shotMps", "returnMps"] {
            d["loadout"]["hooks"]["standard"][key] = d["chainsPreview"][key].clone();
        }
        d["weapon"] = json!(if weapon == "axe" { "doubleAxe" } else { weapon });
        d["chains"] = json!(chains);
        d["handThrow"] = json!(true);
        d["seed"] = json!(seed);
        serde_json::from_value(d).unwrap()
    }
    fn duo(scene: &mut SceneManager, weapon: &str, seed: u32) -> Duel {
        group(scene, weapon, seed, 2)
    }
    fn group(scene: &mut SceneManager, weapon: &str, seed: u32, count: usize) -> Duel {
        let mut data = setup(scene, weapon, true, seed);
        if weapon == "sword" {
            data.boss = load(scene, "thalassa-attacks/porcelain");
            data.hand_throw = true;
            data.weapon_model = Some(load(scene, "thalassa-attacks/court-sword"));
        }
        for _ in 1..count {
            data.partners.push(HunterSpec {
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
        let hp = data.boss_hp
            * match count {
                1 => 1,
                2 => 3,
                4 => 6,
                _ => unreachable!(),
            };
        let duel = Duel::bind(scene, data).unwrap();
        assert_eq!(duel.boss.vitals.max_hp, hp);
        assert_eq!(duel.boss.vitals.hp, hp);
        duel
    }

    #[test]
    fn tachi_pommel_clears_the_sword_arm() {
        let mut scene = SceneManager::default();
        let data = setup(&mut scene, "tachi", true, 17);
        let mut duel = Duel::bind(&mut scene, data).unwrap();
        for action in &mut duel.boss.actions {
            let rig = &action.pose.rig;
            let clip = &mut action.pose.clip;
            let duration = clip.keys.last().unwrap().t;
            for range in [0., 1.1, 1.8] {
                if range > 0. {
                    clip.aim_tachi(rig, range, 0.22);
                }
                let mut last: Option<Quat> = None;
                for step in 0..=(duration * 60.).ceil() as usize {
                    let t = (step as f32 / 60.).min(duration);
                    let (j, head) = rig.pose(clip.at(t), contact(clip, t), true);
                    let arm = j[1].rotation * j[2].rotation * j[13].rotation * j[14].rotation;
                    let forearm = arm * j[15].translation.normalize();
                    let at = || format!("{} at {t}s, range {range}", action.id);
                    // At 11 cm behind the fist, leave room for both the
                    // 33 mm cuff and the 26 mm pommel, plus a small gap.
                    assert!(
                        forearm.cross(head.shaft).length() * 0.11 > 0.065,
                        "{}",
                        at()
                    );
                    assert!(forearm.dot(head.edge) > 0., "reversed grip {}", at());
                    if let Some(q) = last {
                        assert!(
                            q.angle_between(j[15].rotation).abs() < 0.66,
                            "wrist flip {}",
                            at()
                        );
                    }
                    last = Some(j[15].rotation);
                }
            }
        }
    }

    #[test]
    fn tachi_grip_and_damage_follow_the_single_hand() {
        let mut scene = SceneManager::default();
        let data = setup(&mut scene, "tachi", true, 17);
        let model = data.weapon_model.unwrap();
        let actor = data.boss;
        let mut duel = Duel::bind(&mut scene, data).unwrap();
        let b = &mut duel.boss;
        assert_eq!(b.actions.len(), 8);
        b.phase = Phase::Strike;
        b.yaw = 0.63;
        let root = crate::scene::Transform::new(b.pos, Vec3::Y * b.yaw, Vec3::splat(b.scale));
        scene.set_object_transform(actor, root.position, root.rotation, root.scale);
        for i in 0..b.actions.len() {
            b.select_action(i);
            let duration = b.actions[i].pose.clip.keys.last().unwrap().t;
            let mut closest = f32::INFINITY;
            let mut min_y = f32::INFINITY;
            let mut previous_arm: Option<Quat> = None;
            let mut elbow_turn = 0f32;
            for step in 0..=(duration * 60.).ceil() as usize {
                let t = (step as f32 / 60.).min(duration);
                b.time = t;
                let key = b.key(t, 0.);
                let g = b.geom(key);
                let a = &mut b.actions[i].pose;
                a.sample(&mut scene, t).unwrap();
                let blade = scene.objects()[&model].transform.model();
                let joints = &scene.model(actor).unwrap().pose.world_matrices;
                let wrist = |id: usize| (root.model() * joints[id]).w_axis.truncate();
                let origin = blade.transform_point3(Vec3::ZERO);
                let tip = blade.transform_point3(Vec3::Y * super::super::TACHI_TIP);
                assert!(origin.distance(wrist(15)) < 0.0001);
                assert!(
                    tip.distance(g.blade.1) < 0.002,
                    "tip {i} {t}: {tip:?} vs {:?}",
                    g.blade.1
                );
                assert!(blade.transform_point3(Vec3::Y * 0.13).distance(g.blade.0) < 0.002);
                let arm = scene.model(actor).unwrap().pose.local_trs[7].rotation;
                if let Some(last) = previous_arm {
                    elbow_turn = elbow_turn.max(last.angle_between(arm).abs().to_degrees());
                }
                previous_arm = Some(arm);
                min_y = min_y.min(tip.y);
                closest = closest.min(point_to_segment(wrist(9), (origin, tip)));
                let mut other = key;
                other.balance = [-0.31, -0.22, 0.18];
                let arm = a.rig.pose(other, contact(&a.clip, t), true);
                assert!((root.model().transform_point3(arm.1.center) - tip).length() < 0.002);
            }
            eprintln!(
                "{}: min tip {min_y:.3}, free hand clearance {closest:.3}, elbow {elbow_turn:.2}",
                b.actions[i].id
            );
            assert!(min_y > -0.005 && closest > 0.48);
            assert!(
                elbow_turn < 30.,
                "Free arm flipped during {}",
                b.actions[i].id
            );
        }
    }

    #[test]
    fn tachi_ai_uses_live_blade_and_recovers() {
        let mut contacts = 0;
        let mut seen = std::collections::BTreeSet::new();
        for seed in [17, 71, 701, 1241] {
            let mut scene = SceneManager::default();
            let data = setup(&mut scene, "tachi", true, seed);
            let mut d = Duel::bind(&mut scene, data).unwrap();
            let mut actions = Vec::new();
            for _ in 0..90 * 80 {
                let hits = d.stats.boss_hits;
                d.tick(&mut scene);
                if d.boss.phase == Phase::Strike {
                    let id = &d.boss.actions[d.boss.index].id;
                    if d.boss.time < H * 0.5 {
                        actions.push(id.clone());
                        seen.insert(id.clone());
                    }
                    if hits != d.stats.boss_hits
                        && !matches!(
                            d.boss.actions[d.boss.index].pose.clip.strikes[0].kind,
                            StrikeKind::Slam
                        )
                    {
                        contacts += 1;
                    }
                }
                if d.over > 0. {
                    break;
                }
            }
            eprintln!(
                "{seed}: {:.2}s hunter {} boss {} weak {} {actions:?}",
                d.time, d.stats.hero_hits, d.stats.boss_hits, d.stats.weak_hits
            );
            assert!(d.over > 0. && d.stats.hero_hits > 0);
        }
        assert!(contacts > 0 && seen.len() >= 4);
    }

    #[test]
    fn squad_shared_target_and_independent_contacts() {
        let mut scene = SceneManager::default();
        let mut d = group(&mut scene, "sword", 17, 4);
        assert_eq!(d.status()["bossMax"], 3900);
        let mut targets = 0_u8;
        let mut partner_hits = 0;
        for _ in 0..90 * 180 {
            let prev_primary = d.fighter.hits;
            let prev_team = d.stats.hero_hits;
            d.tick(&mut scene);
            if d.fighter.vitals.hp > 0 {
                assert_eq!(d.focus_hunter, 0);
            }
            if prev_team != d.stats.hero_hits && prev_primary == d.fighter.hits {
                partner_hits += 1;
                if d.time - d.fighter.last_hit > 0.7
                    && d.time - d.hurt_at > 0.425
                    && d.nape.blend == 0.
                    && !matches!(d.boss.phase,Phase::Throw(g) if g.caught() && g.target==0)
                {
                    let view = d.framing();
                    assert_eq!((view.slow, view.hurt, view.cut), (0., 0., 0.));
                    assert_eq!(d.spectator_frame().ink, 0.);
                }
            }
            targets |= 1 << d.target_hunter;
            if d.over > 0. {
                break;
            }
        }
        let team = d.status()["team"].as_array().unwrap().clone();
        println!(
            "4v1 {:.2}s targets {targets:04b} boss {} team {team:?}",
            d.time, d.boss.vitals.hp
        );
        assert_eq!(team.len(), 4);
        assert!(partner_hits > 0 && d.over > 0.);
        assert!(team
            .iter()
            .all(|h| h["hits"].as_u64().unwrap() > 0 && h["hookUses"].as_u64().unwrap() > 0));
        assert_eq!(
            team.iter()
                .map(|h| h["hits"].as_u64().unwrap())
                .sum::<u64>(),
            d.stats.hero_hits as u64
        );
        assert_eq!(targets, 15);
        d.reset(&mut scene);
        assert_eq!(d.boss.vitals.hp, 3900);
        assert!(d.partners.iter().all(|p| p.hits == 0 && p.vitals.hp == 148));
    }

    #[test]
    fn squad_stomp_has_four_damage_bits_and_no_inherited_slow_motion() {
        let mut scene = SceneManager::default();
        let mut d = group(&mut scene, "staff", 17, 4);
        for (i, p) in d.partners.iter_mut().enumerate() {
            p.player.position = d.fighter.player.position + Vec3::X * (i as f32 * 0.4 + 0.3);
        }
        d.fighter.vitals.hp = 1;
        d.boss.phase = Phase::Stomp;
        d.boss.time = 0.769;
        d.boss.target = d.fighter.player.position;
        d.boss.fired = vec![0];
        d.tick(&mut scene);
        assert_eq!(d.boss.fired, [15]);
        assert_eq!(d.stats.boss_hits, 4);
        assert!(d.partners.iter().all(|f| f.vitals.hp == 119));
        assert!(d.framing().hurt > 0.);
        for _ in 0..90 * 8 {
            d.tick(&mut scene);
            if d.time > 0.47 {
                assert!(d.focus_hunter > 0);
                assert_eq!(d.framing().slow, 0.);
                assert_eq!(d.spectator_frame().ink, 0.);
            }
        }
        assert!(d.over == 0. && d.target_hunter > 0);
    }

    #[test]
    fn squad_trade_follows_survivor_during_playout() {
        let mut scene = SceneManager::default();
        let mut d = group(&mut scene, "sword", 17, 4);
        d.boss.vitals.hp = 0;
        d.fighter.vitals.hp = 0;
        d.partners[0].vitals.hp = 0;
        d.hurt_at = d.time;
        d.over = H;
        d.tick(&mut scene);
        assert!(d.framing().hurt > 0.);
        for _ in 0..45 {
            d.tick(&mut scene);
        }
        assert_eq!(d.focus_hunter, 2);
        assert_eq!(d.framing().slow, 0.);
    }

    #[test]
    fn spectator_projects_only_enabled_debug_layers() {
        let mut scene = SceneManager::default();
        let mut d = group(&mut scene, "sword", 17, 1);
        d.tick(&mut scene);
        let layers = |mask| {
            let vp = glam::Mat4::from_scale_rotation_translation(
                Vec3::splat(0.01),
                Quat::IDENTITY,
                Vec3::Z * 0.5,
            );
            let json = d.debug_shapes(vp, 800., 800., mask, [400., 400.]);
            serde_json::from_str::<Value>(&json).unwrap()["paths"]
                .as_array()
                .unwrap()
                .len()
        };
        assert_eq!(layers(0), 0);
        assert!(layers(1 | 2 | 4 | 8 | 16 | 32) > 0);
    }

    #[test]
    fn live_hit_switches_cancel_only_their_own_insert() {
        let mut scene = SceneManager::default();
        let mut d = group(&mut scene, "sword", 17, 1);
        for _ in 0..90 * 12 {
            d.play_frame(&mut scene, H, 1.).unwrap();
            if d.spectator_frame().wipe > 0.8 {
                break;
            }
        }
        assert!(d.spectator_frame().wipe > 0.8);
        let snapshot = (
            d.time,
            d.round,
            d.fighter.vitals.hp,
            d.boss.vitals.hp,
            d.stats.hero_hits,
        );
        d.set_hit_effects(&mut scene, false, true);
        let frame = d.spectator_frame();
        assert_eq!(
            (frame.ink, frame.wipe, frame.impact, d.framing().slow),
            (0., 0., 0., 0.)
        );
        assert_eq!(
            snapshot,
            (
                d.time,
                d.round,
                d.fighter.vitals.hp,
                d.boss.vitals.hp,
                d.stats.hero_hits
            )
        );
        d.hurt_at = d.time;
        assert!(d.spectator_frame().ink < 0.);
        d.set_hit_effects(&mut scene, true, false);
        assert_eq!(d.framing().hurt, 0.);
        assert_eq!(d.spectator_frame().ink, 0.);
        d.set_hit_effects(&mut scene, false, false);
        for _ in 0..90 * 30 {
            d.tick(&mut scene);
            assert_eq!(d.framing().slow, 0.);
            let frame = d.spectator_frame();
            assert_eq!((frame.ink, frame.wipe, frame.impact), (0., 0., 0.));
            if d.over > 0. {
                break;
            }
        }
        assert!(d.stats.hero_hits > 0 && d.stats.boss_hits > 0);
    }

    #[test]
    fn duo_shared_giant_independent_hunters() {
        for weapon in ["sword", "staff", "axe"] {
            let mut scene = SceneManager::default();
            let mut d = duo(&mut scene, weapon, 17);
            let mut targets = 0;
            let mut both_cast = false;
            for _ in 0..90 * 180 {
                d.tick(&mut scene);
                targets |= 1 << d.target_hunter;
                let other = &d.partners[0];
                both_cast |= d.fighter.paths.iter().any(|r| r.length > 0.)
                    && other.paths.iter().any(|r| r.length > 0.);
                if d.over > 0. {
                    break;
                }
            }
            d.render(&mut scene).unwrap();
            let status = d.status();
            let a = &d.fighter;
            let b = &d.partners[0];
            println!(
                "2v1 {weapon} {:.2}s hp {}+{} vs {}, hits {}+{}, hooks {}+{}, targets {targets}",
                d.time,
                a.vitals.hp,
                b.vitals.hp,
                d.boss.vitals.hp,
                a.hits,
                b.hits,
                a.hook_uses,
                b.hook_uses
            );
            assert!(d.over > 0. && both_cast);
            assert!(a.hits > 0 && b.hits > 0 && a.hook_uses > 0 && b.hook_uses > 0);
            assert_eq!(a.hits + b.hits, d.stats.hero_hits);
            assert_eq!(a.weak_hits + b.weak_hits, d.stats.weak_hits);
            assert_eq!(status["team"].as_array().unwrap().len(), 2);
            assert_eq!(targets, 3);
            let round = d.round;
            for _ in 0..271 {
                d.tick(&mut scene);
            }
            assert_eq!(d.round, round + 1);
            assert_eq!(d.partners[0].hits, 0);
            assert_eq!(d.boss.vitals.hp, d.boss.vitals.max_hp);
        }
    }

    #[test]
    fn duo_one_stomp_hits_each_once_and_survivor_fights_on() {
        let mut scene = SceneManager::default();
        let mut d = duo(&mut scene, "sword", 17);
        let other = &mut d.partners[0];
        other.player.position = d.fighter.player.position + Vec3::X * 0.8;
        d.fighter.vitals.hp = 1;
        d.boss.phase = Phase::Stomp;
        d.boss.time = 0.769;
        d.boss.target = d.fighter.player.position;
        d.boss.fired = vec![0];
        d.tick(&mut scene);
        assert_eq!(d.boss.fired, [3]);
        assert_eq!(d.fighter.vitals.hp, 0);
        assert_eq!(d.partners[0].vitals.hp, 119);
        for _ in 0..50 {
            d.tick(&mut scene);
        }
        assert_eq!(d.over, 0.);
        assert_eq!(d.target_hunter, 0); // stomp still in progress
        assert_eq!(d.focus_hunter, 1);
        for _ in 0..30 {
            d.tick(&mut scene);
        }
        assert_eq!(d.target_hunter, 1);
        assert_eq!(d.partners[0].vitals.hp, 119);
        assert_eq!(d.stats.boss_hits, 2);
        assert_eq!(d.fighter.hook_uses, 0);
    }
    #[test]
    fn duel_weapon_follows_the_boss_through_locomotion_and_death() {
        let mut scene = SceneManager::default();
        let mut data = setup(&mut scene, "staff", true, 17);
        data.boss = load(&mut scene, "thalassa-attacks/porcelain");
        let weapon = load(&mut scene, "thalassa-attacks/moon-staff");
        data.weapon_model = Some(weapon);
        let actor = data.boss;
        let mut duel = Duel::bind(&mut scene, data).unwrap();
        assert!(
            duel.boss.nape_depth < 0.105,
            "Porcelain clasp floats behind neck: {}",
            duel.boss.nape_depth
        );
        let expected = |scene: &SceneManager| {
            let hand = scene.model(actor).unwrap().pose.world_matrices[15];
            scene.objects()[&actor]
                .transform
                .model()
                .transform_point3(hand.w_axis.truncate())
        };
        duel.step(&mut scene, 0.05).unwrap();
        let standing = scene.objects()[&weapon].transform.position;
        assert!(standing.abs_diff_eq(expected(&scene), 1e-5));
        duel.boss.vitals.hp = 0;
        duel.over = 0.6;
        duel.render(&mut scene).unwrap();
        let fallen = scene.objects()[&weapon].transform.position;
        assert!(fallen.abs_diff_eq(expected(&scene), 1e-5));
        assert!(standing.distance(fallen) > 0.1);
    }

    #[test]
    fn blind_search_uses_last_contact_and_resets() {
        let mut scene = SceneManager::default();
        let data = setup(&mut scene, "sword", true, 17);
        let mut duel = Duel::bind(&mut scene, data).unwrap();
        for x in [-2., 2.] {
            duel.reset(&mut scene);
            let b = &mut duel.boss;
            assert_eq!(b.contact_at, 0.);
            assert_eq!(b.search_side, 1.);
            b.time = 1.;
            b.yaw = 0.;
            b.search_side = -1.;
            b.seen = b.pos + Vec3::new(0., 4., 3.);
            let memory = b.seen;
            duel.fighter.player.position = b.pos + Vec3::new(x, 0., -5.);
            for tick in 0..15 {
                b.advance(
                    &mut scene,
                    &duel.fighter,
                    duel.radius,
                    0.7 + tick as f32 * H,
                    &mut duel.rng,
                );
                assert!(b.phase == Phase::Pursue);
                assert_eq!(b.seen, memory);
                assert!((b.yaw + 2.12 * (tick + 1) as f32 * H).abs() < 0.0001);
            }
            duel.fighter.player.position = b.pos + Vec3::Z * 5.;
            b.advance(&mut scene, &duel.fighter, duel.radius, 1.1, &mut duel.rng);
            assert_eq!(b.contact_at, 1.1);
        }
    }

    #[test]
    fn thrust_warning_uses_first_active_frame() {
        let mut scene = SceneManager::default();
        let data = setup(&mut scene, "sword", true, 17);
        let mut duel = Duel::bind(&mut scene, data).unwrap();
        let b = &mut duel.boss;
        b.phase = Phase::Strike;
        b.index = b.actions.iter().position(|a| a.id == "thrust").unwrap();
        b.fired = vec![0];
        let strike = b.actions[b.index].pose.clip.strikes[0];
        b.time = strike.at - 0.64;
        let (_, _, eta) = b.warning().unwrap();
        assert!((eta - (strike.start - b.time)).abs() < 0.0001);
        assert!(eta < b.danger().unwrap());
    }

    #[test]
    fn offhand_climb_respects_flight_retraction_and_cancellation() {
        let mut scene = SceneManager::default();
        let setup = setup(&mut scene, "sword", true, 17);
        let mut d = Duel::bind(&mut scene, setup).unwrap();
        for cancel in [false, true] {
            d.rng = 17;
            d.reset(&mut scene);
            for _ in 0..270 {
                d.tick(&mut scene);
                if d.fighter.relay.is_some() {
                    break;
                }
            }
            let f = &mut d.fighter;
            let low = f.lead_hand();
            let high = 1 - low;
            let tip = f.outbound[high].expect("fire the free wrist during the leg pull");
            assert!(f.relay.is_some() && f.low_pivot() && f.player.hooks[low].is_some());
            assert!(!f.free_wrist(low) && !f.free_wrist(high));
            let length = f.paths[low].length;
            let cross = d.stats.crossovers;
            if cancel {
                f.hold = H;
            } else {
                f.detach = true;
            }
            d.tick(&mut scene);
            let f = &d.fighter;
            assert!(f.relay.is_none());
            assert_eq!(f.player.hooks, [None; 2]);
            assert_eq!(d.stats.crossovers, cross);
            assert!(
                (f.paths[low].length - (length - d.gear.hooks.return_mps * H).max(0.)).abs()
                    < 0.0001
            );
            if cancel {
                assert_eq!(f.outbound, [None; 2]);
                assert!(!f.crossing);
                continue;
            }
            assert!(f.coast && !f.low_pivot() && f.lead_hand() == high);
            assert!(
                (f.outbound[high].unwrap().distance(tip) - d.gear.hooks.shot_mps * H).abs()
                    < 0.0001
            );
            for _ in 0..45 {
                d.tick(&mut scene);
                if d.fighter.player.hooks[high].is_some() {
                    break;
                }
            }
            assert!(d.fighter.player.hooks[high].is_some());
            assert!(!d.fighter.latched_seal());
        }
    }

    #[test]
    fn incoming_hit_panel_tracks_real_damage_then_clears() {
        let mut scene = SceneManager::default();
        let mut data = setup(&mut scene, "sword", true, 88);
        data.boss = load(&mut scene, "thalassa-attacks/porcelain");
        data.weapon_model = Some(load(&mut scene, "thalassa-attacks/court-sword"));
        let mut duel = Duel::bind(&mut scene, data).unwrap();
        let hp = duel.fighter.vitals.hp;
        for _ in 0..240 {
            duel.play_frame(&mut scene, 1. / 60., 1.).unwrap();
            if duel.fighter.vitals.hp < hp {
                break;
            }
            assert_eq!(duel.spectator_frame().ink, 0.);
        }
        assert_eq!(duel.fighter.vitals.hp, 110);
        let frame = duel.spectator_frame();
        assert!(frame.ink < -0.99 && frame.impact > 0.95);
        assert!(duel.framing().span < 1.4);
        let start = duel.time;
        for _ in 0..180 {
            duel.play_frame(&mut scene, 1. / 60., 1.).unwrap();
            if duel.time - start > 0.48 {
                break;
            }
        }
        assert_eq!(duel.spectator_frame().ink, 0.);
        assert_eq!(duel.framing().rate(1.), 1.);
        duel.reset(&mut scene);
        assert_eq!(duel.spectator_frame().impact, 0.);
    }

    #[test]
    fn blade_alignment_distinguishes_a_swept_tip_from_a_direct_edge_hit() {
        let edge = (Vec3::ZERO, Vec3::X);
        let previous = (Vec3::ZERO, Vec3::Y);
        let point = (previous.1 + edge.1) * 0.5;
        let tip = shot::BladeHit::new(12, edge, previous, point, true);
        let steel = shot::BladeHit::new(14, edge, previous, Vec3::X * 0.5, false);
        assert_eq!(tip.travel, Vec3::X - Vec3::Y);
        assert_eq!(steel.travel, tip.travel * 0.5);
        let first = PageCut::project(None, None, tip, 1., glam::Mat4::IDENTITY, 1.).unwrap();
        let [x, y, dx, dy] = first.stroke;
        assert_eq!([x, y], [1., 0.5]);
        assert!(dx > 0.7 && dy > 0.7);
        let along = PageCut::project(None, None, steel, 1., glam::Mat4::IDENTITY, 1.).unwrap();
        assert_eq!(along.stroke, [0.75, 0.5, dx, dy]);
        let turn = glam::Mat4::from_rotation_z(1.1);
        let pinned = PageCut::project(Some(first), None, tip, 1.08, turn, 1.).unwrap();
        assert_eq!(first.stroke, pinned.stroke);
        let paused =
            PageCut::project(Some(pinned), None, tip, 1.08, glam::Mat4::IDENTITY, 1.).unwrap();
        let orbit = PageCut::project(Some(paused), None, tip, 1.08, turn, 1.).unwrap();
        assert_ne!(orbit.stroke, pinned.stroke);
        let next = PageCut::project(Some(first), None, steel, 2., turn, 1.).unwrap();
        assert_ne!(next.stroke, first.stroke);
    }

    #[test]
    fn blade_alignment_follows_the_moving_contact_in_both_camera_directions() {
        let projection = glam::camera::rh::proj::directx::perspective(0.82, 1.65, 0.05, 100.);
        for side in [-1., 1.] {
            let grip = Vec3::new(0.1, -0.07, 0.);
            let tip = grip + Vec3::new(0.16 * side, 0.089, -0.09);
            let previous = (grip, tip + Vec3::new(-side * 0.087, 0.074, 0.));
            let hit = shot::BladeHit::new(7, (grip, tip), previous, grip.lerp(tip, 0.8), false);
            for z in [-1.4, 1.4] {
                let vp = projection
                    * glam::camera::rh::view::look_at_mat4(
                        Vec3::new(0.4, 0.12, z),
                        Vec3::ZERO,
                        Vec3::Y,
                    );
                let pixel = |p| {
                    let ndc = vp.project_point3(p);
                    glam::Vec2::new(1.65 * (0.5 + 0.5 * ndc.x), 0.5 - 0.5 * ndc.y)
                };
                let line = PageCut::project(None, None, hit, 2., vp, 1.65)
                    .unwrap()
                    .stroke;
                let from = previous.0.lerp(previous.1, 0.8);
                let axis = (pixel(hit.contact) - pixel(from)).normalize();
                assert!(axis.dot(glam::Vec2::new(line[2], line[3])) > 0.99999);
                assert!(
                    pixel(hit.contact).abs_diff_eq(glam::Vec2::new(line[0] * 1.65, line[1]), 1e-5)
                );
            }
        }
        let end_on = shot::BladeHit::new(
            7,
            (Vec3::ZERO, Vec3::Z),
            (Vec3::ZERO, Vec3::Z - Vec3::Y),
            Vec3::Z,
            false,
        );
        assert_eq!(
            PageCut::project(None, None, end_on, 0., glam::Mat4::IDENTITY, 1.)
                .unwrap()
                .stroke,
            [0.5, 0.5, 0., -1.]
        );
    }

    #[test]
    fn blade_alignment_uses_previous_camera_only_for_the_winning_weapon() {
        let tip = Vec3::new(-0.2, 0.2, 0.);
        let from = Vec3::new(-0.1, 0.4, 0.);
        let hit = shot::BladeHit::new(21, (Vec3::ZERO, tip), (Vec3::ZERO, from), tip, false);
        let prior = Approach {
            blade: shot::BladeTrace {
                weapon: 21,
                grip: Vec3::ZERO,
                tips: [from; 3],
            },
            vp: glam::Mat4::from_translation(Vec3::new(0.1, -0.1, 0.)),
            clock: 1. - H,
            aspect: 1.5,
        };
        let direction = |a| {
            let p = PageCut::project(None, Some(a), hit, 1., glam::Mat4::IDENTITY, 1.5).unwrap();
            glam::Vec2::new(p.stroke[2], p.stroke[3])
        };
        // Forward is down-left on screen. The tilted sword points up-left.
        let expected = glam::Vec2::new(-0.2 * 1.5, 0.1).normalize();
        assert!(direction(prior).dot(expected) > 0.99999);
        let mut other = prior;
        other.blade.weapon = 22;
        let fallback = glam::Vec2::new(-0.1 * 1.5, 0.2).normalize();
        assert!(direction(other).dot(fallback) > 0.99999);
        assert!(
            direction(Approach {
                clock: 0.1,
                ..prior
            })
            .dot(fallback)
                > 0.99999
        );
    }

    #[test]
    fn blade_alignment_locks_each_winning_cut_despite_wrist_rotation() {
        let mut scene = SceneManager::default();
        let mut data = setup(&mut scene, "sword", true, 17);
        data.boss = load(&mut scene, "thalassa-attacks/porcelain");
        data.weapon_model = Some(load(&mut scene, "thalassa-attacks/court-sword"));
        data.hand_throw = true;
        let ids = data.blades;
        let mut d = Duel::bind(&mut scene, data).unwrap();
        let mut hits = 0;
        let mut winner = None;
        let mut followed = [false; 2];
        let mut print = None;
        for _ in 0..6000 {
            d.play_frame(&mut scene, 1. / 60., 1.).unwrap();
            let f = &d.fighter;
            if d.stats.hero_hits < hits {
                // A round reset clears both blades' hit history.
                hits = 0;
                winner = None;
                print = None;
            }
            if hits != d.stats.hero_hits {
                hits = d.stats.hero_hits;
                let (i, _) = f.swing.unwrap();
                let (grip, tip) = f.blades[i];
                let hit = f.blade_hit.unwrap();
                assert_eq!(hit.weapon, ids[i]);
                assert_eq!(hit.contact, f.contact_point);
                winner = Some((i, tip - grip));
                print = None;
            }
            let frame = d.spectator_frame();
            if let Stroke::Cut(hit) = frame.stroke {
                let (i, start) = winner.unwrap();
                assert_eq!(hit.weapon, ids[i]);
                let camera = glam::Mat4::from_rotation_z(frame.clock);
                let current =
                    PageCut::project(print, None, hit, frame.clock, camera, 1.65).unwrap();
                if let Some(last) = print {
                    assert_eq!(last.stroke, current.stroke);
                }
                print = Some(current);
                let m = scene.objects()[&hit.weapon].transform.model();
                let live = m.transform_vector3(Vec3::NEG_Z);
                if live.angle_between(start) > 0.6 {
                    followed[i] = true;
                }
                if followed == [true, true] {
                    break;
                }
            }
        }
        assert_eq!(followed, [true, true]);
        d.reset(&mut scene);
        assert!(d.fighter.blade_hit.is_none());
        assert!(matches!(d.spectator_frame().stroke, Stroke::None));
    }

    #[test]
    fn slow_motion_interpolates_the_blade_and_recovers_without_changing_damage() {
        let mut scene = SceneManager::default();
        let mut data = setup(&mut scene, "sword", true, 17);
        data.boss = load(&mut scene, "thalassa-attacks/porcelain");
        data.weapon_model = Some(load(&mut scene, "thalassa-attacks/court-sword"));
        let blades = data.blades;
        let mut duel = Duel::bind(&mut scene, data).unwrap();
        let mut minimum = 1.0_f32;
        let mut fine_steps = 0;
        let mut delayed = false;
        let mut flashed = false;
        let mut peak_ink = 0.0_f32;
        let mut peak_impact = 0.0_f32;
        let mut swipe = 0.;
        let mut mid_swipe = false;
        let mut wipe_frames = 0;
        let mut traced = false;
        let mut impact_weapon = None;
        let mut approach_frames = 0;
        let mut last_phase = 0.;
        let mut restored = false;
        let mut speech_frames = 0;
        let mut printed = false;
        let mut exit = false;
        let mut rates = Vec::new();
        for _ in 0..900 {
            let before = duel.time;
            let old = blades.map(|id| scene.objects()[&id].transform.position);
            duel.play_frame(&mut scene, 1. / 60., 1.).unwrap();
            let frame = duel.spectator_frame();
            let view = duel.motion.view.unwrap_or_else(|| duel.framing());
            let panel = duel.manga(view, frame.clock);
            assert!((0. ..=2.).contains(&panel.wipe));
            if panel.wipe > 0. {
                if panel.wipe < 1. {
                    wipe_frames += 1;
                }
                if panel.quip.is_some() {
                    assert_eq!(view.strike.weak, 0);
                    assert!(panel.lettering.is_none());
                    speech_frames += 1;
                }
                assert!(panel.wipe + 0.0001 >= swipe);
                swipe = panel.wipe;
                mid_swipe |= (0.25..0.75).contains(&swipe);
                exit |= swipe > 1.8;
            }
            if before != duel.time && duel.fighter.weak_at == duel.time {
                let (hand, _) = duel.fighter.swing.unwrap();
                impact_weapon = Some(blades[hand]);
            }
            match frame.stroke {
                Stroke::Trail(trace) => {
                    let [tip, mid, tail] = trace.tips;
                    assert_eq!(view.strike.weak, 0);
                    assert!(tip.is_finite() && mid.is_finite() && tail.is_finite());
                    traced |= tip.distance(tail) > 0.025;
                }
                Stroke::Cut(hit) => {
                    assert_eq!(view.strike.weak, 1);
                    assert_eq!(frame.seal, duel.fighter.contact_point);
                    assert_eq!(Some(hit.weapon), impact_weapon);
                    assert_eq!(frame.seal, hit.contact);
                    assert!(hit.travel.is_finite());
                    assert!(frame.cut_phase >= last_phase);
                    last_phase = frame.cut_phase;
                    if frame.cut_phase < 1. {
                        assert_eq!(frame.wipe, 1.);
                        approach_frames += 1;
                    } else if frame.cut_phase > 1.001 {
                        assert!(frame.wipe > 1.);
                    }
                    if frame.wipe >= 2. {
                        assert!(view.slow < 0.005);
                        restored = true;
                    }
                }
                Stroke::None => {}
            }
            if panel.lettering.is_some() {
                assert_eq!(view.strike.weak, 1);
                assert!(panel.wipe >= 1. && frame.clock >= duel.fighter.weak_at);
                printed = true;
            } else if view.strike.weak == 0 {
                assert!(!printed);
            }
            if before != duel.time && duel.fighter.weak_at == duel.time {
                let [a, b] = duel.fighter.blades;
                assert!(
                    (a.1 - a.0).angle_between(b.1 - b.0) > 0.6,
                    "offhand must clear the overhead cut"
                );
            }
            assert!(frame.seal.is_finite() && frame.clock.is_finite());
            assert!(
                (0. ..=1.).contains(&frame.ink) && (0. ..=1.).contains(&frame.impact),
                "time {} ink {} impact {} weak {} boss {}",
                duel.time,
                frame.ink,
                frame.impact,
                duel.stats.weak_hits,
                duel.stats.boss_hits
            );
            peak_ink = peak_ink.max(frame.ink);
            peak_impact = peak_impact.max(frame.impact);
            if frame.skills.impact.is_none() {
                assert_eq!(frame.impact, 0.);
            }
            if duel.stats.weak_hits > 0 {
                let (clock, skills) = duel.blade_frame();
                if clock < duel.fighter.weak_at {
                    delayed = true;
                    assert!(skills.charged && skills.impact.is_none());
                    assert_eq!(duel.status()["boss"], 650);
                } else if skills.impact.is_some() {
                    flashed = true;
                    assert_eq!(duel.status()["boss"], 470);
                }
            }
            let rate = duel.motion.view.unwrap_or_else(|| duel.framing()).rate(1.);
            minimum = minimum.min(rate);
            if rate < 0.999 || !rates.is_empty() {
                rates.push(rate);
            }
            if rate < 0.14
                && duel.time == before
                && blades
                    .iter()
                    .enumerate()
                    .any(|(i, id)| scene.objects()[id].transform.position.distance(old[i]) > 1e-6)
            {
                fine_steps += 1;
            }
            if duel.stats.weak_hits > 0 && duel.time - duel.fighter.weak_at > 0.6 {
                break;
            }
        }
        assert_eq!(duel.stats.weak_hits, 1);
        assert_eq!(duel.boss.vitals.hp, 470);
        assert!(delayed && flashed);
        assert!(mid_swipe && printed && exit);
        assert!(traced && restored);
        assert!(
            (8..=11).contains(&approach_frames),
            "{approach_frames} contact frames"
        );
        println!("60 Hz ink transition {wipe_frames} frames, speech {speech_frames} frames");
        assert!((23..=31).contains(&wipe_frames) && speech_frames > 20);
        assert!(duel.manga(duel.framing(), duel.time).lettering.is_none());
        assert!(peak_ink > 0.99 && peak_impact > 0.99);
        assert_eq!(duel.spectator_frame().ink, 0.);
        assert!((minimum - 0.1).abs() < 0.001 && fine_steps >= 12);
        assert_eq!(rates.last(), Some(&1.));
        let delta = rates
            .windows(2)
            .map(|p| (p[1] - p[0]).abs())
            .fold(0., f32::max);
        println!("60 Hz spectator rate min {minimum:.3}, maximum delta {delta:.3}, {fine_steps} intermediate blade frames");
        assert!(delta < 0.15);
    }

    #[test]
    fn shared_nape_track_uses_real_contact_and_cancels_the_skill() {
        for (skin, weapon, prop) in [
            ("thalassa-attacks/warden-sword", "sword", None),
            ("thalassa/hunter", "axe", None),
            ("thalassa-attacks/porcelain", "staff", Some("moon-staff")),
            ("thalassa-attacks/mukade", "sword", Some("court-sword")),
        ] {
            let mut scene = SceneManager::default();
            let mut data = setup(&mut scene, weapon, true, 17);
            data.boss = load(&mut scene, skin);
            if skin == "thalassa/hunter" {
                data.weapon = Weapon::HookAxe;
            }
            data.weapon_model =
                prop.map(|name| load(&mut scene, &format!("thalassa-attacks/{name}")));
            let mut d = Duel::bind(&mut scene, data).unwrap();
            let b = &mut d.boss;
            let f = &mut d.fighter;
            for expected in [Counter::Throw, Counter::Cover, Counter::Shove] {
                b.phase = Phase::Strike;
                b.time = 0.25;
                let original = b.key(20., 0.);
                let g = b.geom(original);
                f.player.position = g.weak + g.rear * 0.52 - Vec3::Y * 0.215;
                f.hold = 1.;
                let hand = Throw::attempt(&g, 0, f).unwrap();
                b.begin_counter(hand, true, 20., &mut d.rng);
                assert!(!b.can_counter(20.1));
                assert!(b.fired.is_empty() && b.danger().is_none());
                let start = b.geom(b.key(20., 0.));
                assert!(g.blade.0.distance(start.blade.0) < 0.001, "{skin}");
                let Phase::Throw(mut hand) = b.phase else {
                    panic!()
                };
                assert_eq!(hand.kind, expected);
                b.time = 0.56;
                let pose = b.geom(b.key(20.56, 0.));
                assert_eq!(
                    b.contact_damage(&pose, f.player.position, 1, |_, _| true),
                    0
                );
                let ((palm, _), r) = Throw::palm(&pose);
                assert!(palm.distance(pose.weak) < 1.25, "{skin} {expected:?}");
                let blade = (palm + pose.rear, palm);
                let miss = (palm + pose.rear, palm + pose.rear * (2. * r));
                assert!(!b.blocks_blade(&pose, miss, miss));
                assert_eq!(
                    b.blocks_blade(&pose, blade, miss),
                    expected == Counter::Cover
                );
                assert_eq!(
                    b.blocks_blade(&pose, miss, blade),
                    expected == Counter::Cover
                );
                if expected == Counter::Shove {
                    f.player.position = palm + Vec3::X * 4.;
                    assert_eq!(hand.shove(f, &pose, b.time, 20.56), 0);
                    f.player.position = palm - f.body.offsets[2];
                    f.player.hooks = [Some(pose.weak); 2];
                    f.swing = Some((1, 0.4));
                    assert_eq!(hand.shove(f, &pose, b.time, 20.56), 24);
                    assert_eq!(hand.shove(f, &pose, b.time, 20.57), 0);
                    assert!(!hand.caught() && f.swing.is_none() && f.player.hooks == [None; 2]);
                    assert!(f.coast && f.flight.dot(pose.rear) > 0.);
                }
                b.time = 0.99;
                assert!(!b.blocks_blade(&pose, blade, blade));
            }
        }
    }

    #[test]
    fn porcelain_arm_moves_continuously_with_each_weapon() {
        let mut scene = SceneManager::default();
        for (weapon, model) in [
            ("sword", "court-sword"),
            ("axe", "court-axe"),
            ("staff", "moon-staff"),
        ] {
            let mut data = setup(&mut scene, weapon, true, 17);
            data.boss = load(&mut scene, "thalassa-attacks/porcelain");
            data.weapon_model = Some(load(&mut scene, &format!("thalassa-attacks/{model}")));
            data.hand_throw = true;
            let mut d = Duel::bind(&mut scene, data).unwrap();
            let b = &mut d.boss;
            for index in 0..b.actions.len() {
                b.index = index;
                b.phase = Phase::Pursue;
                let g = b.geom(b.key(d.time, 0.));
                let f = &mut d.fighter;
                f.hold = 1.;
                f.player.position = g.weak + g.rear * 0.5 - Vec3::Y * 0.215;
                let mut grab = Throw::attempt(&g, 0, f).unwrap();
                let mut last = None;
                let mut peaks = [(0f32, 0f32); 3];
                for step in 0..203 {
                    let t = step as f32 * H;
                    b.time = t;
                    b.phase = Phase::Throw(grab);
                    let key = b.key(t, 0.);
                    let joints = b.actions[b.index].pose.rig.pose(key, 0., true).0;
                    let rotations = [joints[7].rotation, joints[8].rotation, joints[9].rotation];
                    if let Some(previous) = last {
                        for ((a, b), peak) in rotations.into_iter().zip(previous).zip(&mut peaks) {
                            let delta = a.angle_between(b).to_degrees();
                            assert!(delta.is_finite());
                            if delta > peak.0 {
                                *peak = (delta, t);
                            }
                        }
                    }
                    last = Some(rotations);
                    if step == 45 {
                        let g = b.geom(key);
                        let ((palm, _), _) = Throw::palm(&g);
                        f.player.position = palm - f.body.offsets[2];
                        grab.catch(f, &g, t);
                        assert!(grab.caught());
                    }
                }
                assert!(
                    peaks.iter().all(|(delta, _)| *delta < 26.),
                    "{weapon} {index} angular steps {peaks:?}"
                );
            }
        }
    }

    #[test]
    fn porcelain_arm_carries_then_throws_once() {
        let mut scene = SceneManager::default();
        // This approach reaches the palm on the first attempt.
        let mut data = setup(&mut scene, "sword", true, 112055);
        data.boss = load(&mut scene, "thalassa-attacks/porcelain");
        data.weapon_model = Some(load(&mut scene, "thalassa-attacks/court-sword"));
        data.hand_throw = true;
        let mut d = Duel::bind(&mut scene, data).unwrap();
        let mut start = None;
        let mut released = None;
        let mut landed = None;
        let mut held = 0;
        for _ in 0..90 * 40 {
            d.tick(&mut scene);
            let b = &d.boss;
            let f = &d.fighter;
            assert_ne!(d.status()["action"], "repel");
            let Phase::Throw(grab) = b.phase else {
                if start.is_some() {
                    break;
                }
                continue;
            };
            let (hp, hits, casts) =
                *start.get_or_insert((f.vitals.hp, d.stats.boss_hits, d.stats.casts));
            assert_eq!(casts, d.stats.casts);
            assert!(b.danger().is_none());
            if grab.holding(b.time) {
                held += 1;
                let g = b.geom(b.key(d.time, 0.));
                let (palm, r) = Throw::palm(&g);
                if held == 1 {
                    assert!(f.hurt_body().contact(palm, r));
                }
                if held > 14 {
                    let chest = f.player.position + f.body.offsets[2];
                    assert!(chest.distance(grab.grip_point(&g, b.time)) < 0.0001);
                    assert!(chest.distance(palm.0) < r);
                    assert!(f.hurt_body().contact(palm, r));
                }
                assert!(
                    f.swing.is_none() && f.player.hooks == [None; 2] && f.outbound == [None; 2]
                );
            }
            let front = Quat::from_rotation_y(b.yaw) * Vec3::Z;
            if grab.caught() && !grab.holding(b.time) && !grab.landed {
                assert!(f.coast && !f.player.grounded() && f.velocity.y < 0.);
                assert!(f.velocity.dot(front) > 0.);
                assert!(f.swing.is_none() && f.player.hooks == [None; 2]);
                released.get_or_insert(f.player.position);
            }
            if grab.landed {
                if landed.is_none() {
                    let dist = (f.player.position - b.pos).dot(front);
                    assert!(f.player.grounded() && dist > 4. && f.player.position.y < 0.01);
                    assert!(f.flash.is_none());
                    landed = Some(f.player.position);
                    println!("ground contact {dist:.2} m ahead");
                }
                assert_eq!(
                    (f.vitals.hp, d.stats.boss_hits),
                    (hp - hand::DAMAGE, hits + 1)
                );
            } else {
                assert_eq!((f.vitals.hp, d.stats.boss_hits), (hp, hits));
            }
        }
        let displacement = landed.unwrap() - released.unwrap();
        assert!(held > 55 && displacement.y < -1. && flat(displacement).length() > 2.);
        assert!(d.boss.phase == Phase::Pursue);
        println!("held {held} ticks, displacement {displacement:?} after release");
    }

    #[test]
    fn porcelain_missed_hand_cannot_hit_and_duo_drop_keeps_momentum() {
        let mut scene = SceneManager::default();
        let mut d = duo(&mut scene, "sword", 17);
        let b = &mut d.boss;
        let g = b.geom(b.key(d.time, 0.));
        let f = &mut d.fighter;
        let saved = f.player.position;
        f.player.position = g.weak + g.rear * 0.6 - Vec3::Y * 0.215;
        f.hold = 1.;
        let grab = Throw::attempt(&g, 0, f).unwrap();
        f.player.position = saved;
        f.hold = 0.;
        b.phase = Phase::Throw(grab);
        let hp = f.vitals.hp;
        for _ in 0..106 {
            d.tick(&mut scene);
        }
        assert!(d.boss.phase == Phase::Pursue);
        assert_eq!((d.fighter.vitals.hp, d.stats.boss_hits), (hp, 0));
        // A partner can finish the giant before the hand opens.
        let mut grab = grab;
        d.boss.phase = Phase::Throw(grab);
        d.boss.time = 0.5;
        let g = d.boss.geom(d.boss.key(d.time, 0.));
        let f = &mut d.fighter;
        let ((palm, _), _) = Throw::palm(&g);
        f.player.position = palm - f.body.offsets[2];
        grab.catch(f, &g, d.boss.time);
        assert!(grab.caught());
        d.boss.phase = Phase::Throw(grab);
        d.boss.vitals.hp = 0;
        d.over = H;
        f.velocity = Vec3::new(-3., 0., 1.);
        let from = f.player.position;
        for _ in 0..16 {
            d.tick(&mut scene);
        }
        let delta = d.fighter.player.position - from;
        assert!(delta.x < -0.5 && delta.y < -0.1);
        assert_eq!(d.fighter.vitals.hp, hp);
    }

    #[test]
    fn porcelain_finish_continues_the_stroke_and_lands() {
        let mut scene = SceneManager::default();
        // This pairing has both a passing cut and a lethal nape strike.
        let mut data = setup(&mut scene, "sword", true, 701);
        data.boss = load(&mut scene, "thalassa-attacks/porcelain");
        data.hand_throw = true;
        data.weapon_model = Some(load(&mut scene, "thalassa-attacks/court-sword"));
        let mut d = Duel::bind(&mut scene, data).unwrap();
        let mut inserts = 0;
        for _ in 0..90 * 85 {
            d.tick(&mut scene);
            if d.fighter.last_hit == d.time && d.fighter.weak_at != d.time {
                let v = d.framing();
                assert!(v.cut > 0.99 && v.span < 1.8 && v.slow > 0.99);
                assert!(v.seal.abs_diff_eq(d.fighter.contact_point, 1e-5));
                inserts += 1;
            }
            if d.over > 0. {
                break;
            }
        }
        assert!(inserts > 0);
        assert!(d.fighter.vitals.hp > 0 && d.boss.vitals.hp == 0);
        assert_eq!(d.fighter.weak_at, d.time);
        let steel = d.fighter.blades;
        d.render(&mut scene).unwrap();
        assert_eq!(d.fighter.blades, steel, "no re-pose on the fatal contact");
        assert_eq!(d.spectator_frame().cut_phase, 0.);
        assert!(d.fighter.player.position.y > 4.);
        let first = d.fighter.swing.unwrap().1;
        let wrist = 1 - d.fighter.lead_hand();
        let link = d.fighter.ropes[wrist];
        assert!(d.fighter.latched_seal());
        let counts = (d.stats.hero_hits, d.stats.boss_hits);
        for i in 1..=174 {
            d.tick(&mut scene);
            d.render(&mut scene).unwrap();
            if d.over <= PUSH_OFF {
                assert!(d.fighter.latched_seal());
                assert!(scene.objects()[&link]
                    .transform
                    .position
                    .abs_diff_eq(d.fighter.blades[wrist].0, 0.0001));
            } else {
                assert!(!d.fighter.latched_seal());
            }
            if i == 9 {
                assert!(d.fighter.swing.unwrap().1 > first + 0.12);
            }
            assert!(d.fighter.player.position.y >= 0.);
            assert_eq!(counts, (d.stats.hero_hits, d.stats.boss_hits));
        }
        assert_eq!(d.fighter.player.position.y, 0.);
        assert!(d.fighter.body.landing.is_some() && d.fighter.swing.is_none());
        assert_eq!(d.framing().rate(1.), 1.);
    }

    #[test]
    fn nape_shot_precedes_the_hit_then_releases() {
        let mut scene = SceneManager::default();
        let setup = setup(&mut scene, "sword", true, 17);
        let mut duel = Duel::bind(&mut scene, setup).unwrap();
        let mut approached = false;
        for _ in 0..90 * 50 {
            duel.tick(&mut scene);
            if duel.stats.weak_hits != 0 {
                break;
            }
            approached |= duel.nape.blend > 0.5;
        }
        assert!(approached && duel.stats.weak_hits == 1);
        let shot = duel.status();
        assert!(shot["nape"].as_f64().unwrap() > 0.95);
        assert!(shot["span"].as_f64().unwrap() < 1.65);
        let paused = duel.step(&mut scene, 0.).unwrap();
        assert_eq!(paused, shot.to_string());
        for _ in 0..55 {
            duel.tick(&mut scene);
        }
        assert_eq!(duel.nape.blend, 0.);
        duel.reset(&mut scene);
        assert_eq!(duel.status()["nape"], 0.);
    }

    #[test]
    fn seeded_battles() {
        let (mut legs, mut wrapped) = (false, false);
        let (mut escapes, mut coast_steps) = (0, 0);
        let (mut air, mut attempts, mut early, mut dashes, mut reads) = (0, 0, 0, 0, 0);
        for weapon in ["sword", "axe", "staff"] {
            let mut scene = SceneManager::default();
            let setup = setup(&mut scene, weapon, true, 17);
            let mut d = Duel::bind(&mut scene, setup).unwrap();
            // Exercise two-way damage with and without hooks. With the new
            // staff guard, 701 is a no-damage win for the airborne hunter.
            let exchange = if weapon == "staff" { 71 } else { 701 };
            for seed in [17, exchange, 9631, 112055, 1241] {
                for chains in [true, false] {
                    d.rng = seed;
                    d.chains = chains;
                    d.reset(&mut scene);
                    let mut airborne_step = None;
                    let mut moves = std::collections::BTreeSet::new();
                    let mut slots = vec![];
                    for i in 0..90 * 85 {
                        let (_, before) = d.blade_frame();
                        let old_pos = d.fighter.player.position;
                        let was_coasting = d.fighter.coast;
                        let was_pinned = d.fighter.hold == H
                            && d.fighter.player.hooks.iter().any(Option::is_some);
                        let attached = d.fighter.player.hooks;
                        let old_paths = d.fighter.paths;
                        let count = d.stats.hero_hits;
                        let weak = d.stats.weak_hits;
                        let transfer = d.fighter.transfer_at;
                        let old_arc = d.fighter.arc;
                        let shooting = d.fighter.outbound;
                        d.tick(&mut scene);
                        let (_, after) = d.blade_frame();
                        let lead = d.fighter.lead_hand();
                        if d.fighter.dash.is_none()
                            && d.fighter.player.hooks[lead].is_some()
                            && attached[lead].is_none()
                        {
                            slots.push(((d.time * 100.).round() as u32, d.fighter.slot));
                            assert_eq!(d.fighter.history[0], Some(d.fighter.slot));
                        }
                        for hand in 0..2 {
                            let path = d.fighter.paths[hand];
                            if shooting[hand].is_none() && d.fighter.outbound[hand].is_some() {
                                assert!(
                                    old_paths[hand].tip().is_none() && attached[hand].is_none(),
                                    "fired from a busy wrist"
                                );
                            }
                            if let (Some(a), Some(b)) = (shooting[hand], d.fighter.outbound[hand]) {
                                assert!(a.distance(b) <= d.gear.hooks.shot_mps * H + 0.0001);
                            }
                            if attached[hand].is_some() && d.fighter.player.hooks[hand].is_some() {
                                assert!(
                                    path.length <= old_paths[hand].length + 0.00015,
                                    "line grew while attached"
                                );
                            }
                            if d.fighter.outbound[hand].is_none()
                                && d.fighter.player.hooks[hand].is_none()
                                && old_paths[hand].length > 0.
                            {
                                // Death retires the wrist, including any flying or
                                // reeling line. A living hand must still reel at speed.
                                if d.fighter.down_at == Some(d.time) {
                                    assert_eq!(path.length, 0.);
                                    assert!(path.tip().is_none());
                                    continue;
                                }
                                assert!(
                                    (path.length
                                        - (old_paths[hand].length - d.gear.hooks.return_mps * H)
                                            .max(0.))
                                    .abs()
                                        < 0.0001
                                );
                            }
                        }
                        let f = &d.fighter;
                        if f.transfer_at > 0. && transfer == 0. {
                            if !f.low_pivot() {
                                assert!(f.arc >= 0.54 && f.circling);
                                if seed == 17 && weapon == "sword" {
                                    println!(
                                        "release {:.2}s at {:.1} deg, speed {:.2}",
                                        d.time,
                                        f.arc.to_degrees(),
                                        f.flight.length()
                                    );
                                }
                            }
                            assert!(f.coast && f.player.hooks == [None; 2]);
                        }
                        let second = 1 - f.lead_hand();
                        if f.circling && shooting[second].is_none() && f.outbound[second].is_some()
                        {
                            assert!(
                                old_arc >= MIN_SWING && d.time - transfer >= 0.18,
                                "premature nape shot"
                            );
                        }
                        if let Some((hand, _)) = f.swing {
                            assert!(
                                f.free_wrist(hand),
                                "occupied sword hand {weapon} {seed} {}",
                                d.time
                            );
                        }
                        if f.pass.is_some() {
                            assert!(
                                !after.charged && !before.charged,
                                "spent the nape charge during a pass"
                            );
                        }
                        if weak != d.stats.weak_hits {
                            assert!(f.latched_seal());
                        }
                        if let Some(dash) = f.dash {
                            if dash.latched == Some(d.time) {
                                println!(
                                    "floor {weapon} {seed} {:.2}s {:?} {:?}",
                                    d.time,
                                    dash.target,
                                    d.status()["action"]
                                );
                            }
                            if dash.latched.is_none() {
                                assert!(
                                    f.velocity.length() < 2.51
                                        && f.player.hooks[dash.hand].is_none()
                                );
                            }
                            assert!(
                                f.player.position.length() <= d.radius - 0.57
                                    && dash.target.y.abs() < 0.001
                            );
                        }
                        if f.dash.is_none() && f.player.hooks.iter().any(Option::is_some) {
                            if matches!(f.slot, 2..=5 | 13 | 14) && !legs {
                                println!("leg attachment {weapon} {seed} {:.2}s", d.time);
                            }
                            legs |= matches!(f.slot, 2..=5 | 13 | 14);
                            wrapped |= f.paths.iter().any(|r| r.wrapped() > 0.12);
                        }
                        if was_pinned {
                            assert_eq!(f.player.hooks, [None; 2], "blocked chain still pulling");
                            escapes += 1;
                        }
                        if old_pos.y > 2. && f.player.position.y > 2. {
                            assert!(
                                f.player.position.distance(old_pos) < 0.36,
                                "jump on rehook at {}",
                                d.time
                            );
                        }
                        if f.coast
                            && was_coasting
                            && f.latched_at < d.time
                            && old_pos.y > 2.
                            && flat(old_pos).length() < d.radius - 1.1
                        {
                            let delta = f.player.position - old_pos;
                            if let Some(last) = airborne_step {
                                let error: Vec3 = delta - last + Vec3::Y * (9.8 * H * H);
                                assert!(
                                    error.length() < 0.000025,
                                    "force during coast {error:?} at {} {weapon} {seed}",
                                    d.time
                                );
                                coast_steps += 1;
                            }
                            airborne_step = Some(delta);
                        } else {
                            airborne_step = None;
                        }
                        if before.charged && count != d.stats.hero_hits {
                            assert!(!after.charged && after.empowered);
                            assert_eq!(after.impact.unwrap().1, 0.);
                        } else if before.charged {
                            assert!(after.charged);
                        }
                        if before.empowered {
                            assert!(after.empowered);
                        }
                        if d.boss.phase == Phase::Strike {
                            moves.insert(d.boss.index);
                        }
                        if i % 90 == 0 {
                            d.render(&mut scene).unwrap();
                        }
                        assert!(d.fighter.player.position.is_finite() && d.focus.is_finite());
                        if d.over > 0. {
                            break;
                        }
                    }
                    let st = &d.stats;
                    if chains {
                        air += st.air_hits;
                        attempts += st.attempts;
                        early += st.early;
                        dashes += st.dashes;
                        reads += d.boss.reads;
                        println!(
                            "reads {weapon} {seed} {} early {} cross {}",
                            d.boss.reads, st.early, st.crossovers
                        );
                        println!("dashes {weapon} {seed} {}", st.dashes);
                        println!("pass {weapon} {seed} tries {} cuts {} A {} weak {} hits {}:{} time {:.1}",st.attempts,st.air_hits,st.charged_weak,st.weak_hits,st.hero_hits,st.boss_hits,d.time);
                    }
                    println!("bout {weapon} {seed} hooks {chains} time {:.1} HP {}:{} hits {}:{} ground {} dodges {} hooks {} idle {:.1} variety {} tugs {} escapes {} weak {}",d.time,d.fighter.vitals.hp,d.boss.vitals.hp,st.hero_hits,st.boss_hits,st.ground_hits,st.dodges,st.uses,st.longest,moves.len(),st.tugs,st.escapes,st.weak_hits);
                    if chains {
                        println!("grips {weapon} {seed} {:?}", slots);
                        if weapon == "sword" && seed == 17 {
                            // Actual skin contacts. The second hand must have time
                            // for release, free flight and shooting the high hook.
                            let &(leg, low) = slots.first().unwrap();
                            let (upper, high) = slots[1];
                            assert!(leg < 200 && matches!(low, 2..=5 | 13 | 14));
                            assert!(
                                upper > leg + 30
                                    && upper < leg + 160
                                    && matches!(high, 0 | 1 | 7..=12)
                            );
                            assert!(slots.iter().any(|&(_, v)| matches!(v, 9..=12)));
                        }
                    }
                    assert!(
                        d.over > 0. && st.boss_hits > 0 && st.hero_hits > 0,
                        "unfinished or one-sided bout {weapon} {seed} {chains}"
                    );
                    if chains {
                        assert!(st.uses >= 2 && st.weak_hits > 0 && st.tugs > 0);
                    } else {
                        assert_eq!((st.uses, st.weak_hits, st.tugs), (0, 0, 0));
                    }
                    let round = d.round;
                    for _ in 0..268 {
                        d.tick(&mut scene);
                    }
                    assert_eq!(d.round, round);
                    for _ in 0..3 {
                        d.tick(&mut scene);
                    }
                    assert_eq!(d.round, round + 1);
                    assert_eq!(d.fighter.vitals.hp, d.fighter.vitals.max_hp);
                    assert_eq!(d.boss.vitals.hp, d.boss.vitals.max_hp);
                    assert!(d.blade_frame().1.impact.is_none());
                    assert_eq!(d.stats.weak_hits, 0);
                    assert_eq!(d.fighter.history, [None; 3]);
                }
            }
        }
        assert!(legs && wrapped && escapes > 0 && coast_steps > 100);
        assert!(
            air > 0 && attempts > air,
            "flybys need both real hits and misses"
        );
        assert!(early > 0 && dashes > 0 && reads > 0);
    }

    #[test]
    fn arm_stroke_accelerates_only_after_attachment() {
        let mut scene = SceneManager::default();
        // The sword opener now starts with a floor dash. Use the axe's
        // unobstructed long shoulder shot for the same-speed A/B control.
        let s = setup(&mut scene, "axe", true, 17);
        let mut duel = Duel::bind(&mut scene, s).unwrap();
        let mut approach = |pull: bool| {
            duel.rng = 17;
            duel.reset(&mut scene);
            let mut first = None;
            let mut speeds = vec![];
            for _ in 0..270 {
                duel.tick(&mut scene);
                let f = &mut duel.fighter;
                if f.dash.is_none() && f.player.hooks.iter().any(Option::is_some) {
                    let start = *first.get_or_insert(duel.time);
                    // In the control run keep the arm extended for the same shot.
                    if !pull {
                        f.stroke = Some(-2.);
                    }
                    speeds.push(f.flight.length());
                    if duel.time - start > 0.22 {
                        break;
                    }
                } else {
                    assert_eq!(duel.stats.tugs, 0);
                }
            }
            assert_eq!(duel.stats.tugs, u32::from(pull));
            speeds
        };
        let control = approach(false);
        let boosted = approach(true);
        assert_eq!(control.len(), boosted.len());
        assert_eq!(control[0], boosted[0]);
        let (a, b) = control
            .iter()
            .zip(&boosted)
            .max_by(|(x, y), (u, v)| (*y - *x).total_cmp(&(*v - *u)))
            .unwrap();
        println!("same approach speed without arm {a:.2} m/s with arm {b:.2} m/s");
        assert!(b - a > 0.3);
    }
}
