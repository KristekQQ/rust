//! Optional practice encounter. Asset IDs and encounter placement
//! come from the example. Tethers and weapon poses share the locomotion clock.
#[path = "rim_city.rs"]
mod city;
#[path = "rim_demolition.rs"]
pub(crate) mod demolition;
#[path = "rim_patrol.rs"]
mod patrol;
#[path = "rim_streets.rs"]
mod streets;
use super::{Input, Player, SceneManager, World, HIDDEN};
#[cfg(any(target_arch = "wasm32", feature = "native-render"))]
use crate::attack::duel::colony::xr as brood;
use glam::{EulerRot, Mat4, Quat, Vec3};
use serde::Deserialize;
use serde_json::{json, Value};

#[derive(Deserialize)]
pub struct Setup {
    #[cfg(target_arch = "wasm32")]
    #[serde(rename = "xrHud")]
    pub(crate) xr_hud: Option<super::web_hud::Hud>,
    #[cfg(any(target_arch = "wasm32", feature = "native-render"))]
    pub(crate) porcelain: Option<crate::attack::duel::tracked::Recipe>,
    #[cfg(any(target_arch = "wasm32", feature = "native-render"))]
    pub(crate) amber: Option<brood::Recipe>,
    #[serde(default, rename = "loadouts")]
    pub loadout: super::loadout::Loadout,
    pub warden: u32,
    pub shield: u32,
    pub pistol: u32,
    pub ropes: [u32; 2],
    pub pulse: u32,
    pub origin: [f32; 3],
    #[serde(default = "unit_scale")]
    pub scale: f32,
    #[serde(default)]
    pub patrol: Option<patrol::Patrol>,
    /// Spawn facing a stationary, repeatable grapple target instead of a patrol.
    #[serde(default, rename = "trainingSpawn")]
    pub training_spawn: Option<[f32; 3]>,
    /// Optional marked catch points for a course with swinging on scenery.
    #[serde(default, rename = "swingTargets")]
    pub swing_targets: Vec<[f32; 3]>,
    /// Optional walkable x/z limits for the boss center, supplied by the arena.
    #[serde(default)]
    pub court: Option<[f32; 4]>,
    /// Street pitch in x/z, columns, rows, and half the road's width.
    #[serde(default, rename = "streetGrid")]
    pub street_grid: Option<[f32; 5]>,
    /// Destructible scenery instances with authored x, vertical scale and z.
    #[serde(default, rename = "cityBlocks")]
    pub city_blocks: Vec<(u32, [f32; 3])>,
    #[serde(default)]
    pub checkpoints: Vec<[f32; 3]>,
}
fn unit_scale() -> f32 {
    1.
}
pub(super) const PRACTICE_SPAWN: Vec3 = Vec3::new(0., 0., 42.);
const FALL_HEIGHT: f32 = -7.;
const CHECKPOINT_RADIUS: f32 = 3.5;

impl Setup {
    fn max_hp(&self) -> u32 {
        #[cfg(any(target_arch = "wasm32", feature = "native-render"))]
        if let Some(recipe) = &self.amber {
            return recipe.hp;
        }
        #[cfg(any(target_arch = "wasm32", feature = "native-render"))]
        if let Some(recipe) = &self.porcelain {
            return recipe.hp;
        }
        if self.street_grid.is_some() {
            1000
        } else {
            100
        }
    }

    pub fn ids(&self) -> impl Iterator<Item = u32> + '_ {
        let ids = [
            self.warden,
            self.shield,
            self.pistol,
            self.ropes[0],
            self.ropes[1],
            self.pulse,
        ]
        .into_iter()
        .chain(self.patrol.iter().flat_map(patrol::Patrol::ids));
        #[cfg(any(target_arch = "wasm32", feature = "native-render"))]
        let ids = ids.chain(self.porcelain.iter().flat_map(|recipe| recipe.ids()));
        #[cfg(any(target_arch = "wasm32", feature = "native-render"))]
        let ids = ids.chain(self.amber.iter().flat_map(brood::Recipe::ids));
        #[cfg(target_arch = "wasm32")]
        let ids = ids.chain(self.xr_hud.iter().flat_map(super::web_hud::Hud::ids));
        ids
    }
    pub(super) fn prepare_boss(&mut self, shapes: &mut Vec<super::Shape>) -> Result<(), String> {
        let origin = Vec3::from_array(self.origin);
        if self.swing_targets.len() > 64
            || self.swing_targets.iter().flatten().any(|v| !v.is_finite())
        {
            return Err("Invalid swing targets".into());
        }
        if let Some([l, b, r, f]) = self.court {
            if ![l, b, r, f].into_iter().all(f32::is_finite)
                || !(l < r && b < f)
                || !(l..=r).contains(&origin.x)
                || !(b..=f).contains(&origin.z)
                || self.training_spawn.is_none()
                || self.swing_targets.is_empty()
            {
                return Err("Invalid warden court".into());
            }
        }
        if self.street_grid.is_some()
            && !self.streets().is_some_and(|streets| {
                !self.city_blocks.is_empty() || streets.can_move(origin, origin)
            })
        {
            return Err("Invalid warden street grid or spawn".into());
        }
        if self.training_spawn.is_some() {
            if self.patrol.is_some() || !self.checkpoints.is_empty() {
                return Err("Grapple training uses a single spawn and no patrol".into());
            }
            if self.court.is_none() {
                shapes.push(patrol::warden_body(origin, self.scale));
            }
        } else if let Some(patrol) = &mut self.patrol {
            patrol.prepare(shapes, origin, self.scale)?;
        }
        Ok(())
    }
    fn streets(&self) -> Option<streets::Streets> {
        streets::Streets::new(self.street_grid?, self.court?, self.scale)
    }
    pub(super) fn mobile_body(&self) -> Option<super::Shape> {
        #[cfg(any(target_arch = "wasm32", feature = "native-render"))]
        if self.porcelain.is_some() || self.amber.is_some() {
            return None;
        }
        self.court
            .map(|_| patrol::warden_body(Vec3::from_array(self.origin), self.scale))
    }
    pub(super) fn flight_guard(&self) -> Option<super::Shape> {
        #[cfg(any(target_arch = "wasm32", feature = "native-render"))]
        if self.amber.is_some() {
            return None;
        }
        #[cfg(any(target_arch = "wasm32", feature = "native-render"))]
        if self.porcelain.is_some() {
            let origin = Vec3::from_array(self.origin);
            let scale = 0.78 * self.scale;
            return Some(patrol::warden_body(
                origin + Vec3::Z * (0.30 * scale),
                scale,
            ));
        }
        // The large collar projects forward of the chest at head-on dive
        // height. Keep the camera out of it without moving hook hit points.
        (self.training_spawn.is_some() && !self.swing_targets.is_empty()).then(|| {
            let origin = Vec3::from_array(self.origin);
            patrol::warden_body(origin + Vec3::Z * (0.30 * self.scale), self.scale)
        })
    }
    pub(super) fn spawn(&self) -> Vec3 {
        self.training_spawn.map_or(PRACTICE_SPAWN, Vec3::from_array)
    }
    pub(super) fn prepare_checkpoints(&mut self, world: &World) -> Result<(), String> {
        for checkpoint in self.training_spawn.iter_mut().chain(&mut self.checkpoints) {
            let feet = Vec3::from_array(*checkpoint);
            if !feet.is_finite() {
                return Err("Non-finite practice spawn".into());
            }
            let ground = world.move_body(feet, Vec3::NEG_Y * 0.25, 1.7);
            if !world.clear(feet, 1.7)
                || !ground.grounded
                || ground.position.y <= FALL_HEIGHT
                || !world.clear(ground.position, 1.7)
            {
                return Err("Practice checkpoints require a clear landing on solid ground".into());
            }
            *checkpoint = ground.position.to_array();
        }
        Ok(())
    }
}
#[path = "rim_blade_skills.rs"]
mod blade_skills;
pub(crate) use blade_skills::SkillState;
pub use blade_skills::{BladeSkills, SkillButton, BLADE_IMPACT_SECONDS};

pub struct Duel {
    #[cfg(any(target_arch = "wasm32", feature = "native-render"))]
    porcelain: Option<Box<crate::attack::duel::tracked::Opponent>>,
    #[cfg(any(target_arch = "wasm32", feature = "native-render"))]
    amber: Option<Box<brood::Encounter>>,
    pub(super) skills: SkillState,
    pub setup: Setup,
    pub shield: bool,
    pub pistol: bool,
    pub guard: bool,
    pub awake: bool,
    hp: u32,
    clock: f32,
    travel: f32,
    yaw: f32,
    velocity: Vec3,
    streets: Option<streets::Streets>,
    city: Option<Box<city::City>>,
    tilt: f32,
    hit_wave: bool,
    flash: f32,
    message: String,
    attacks: [u64; 2],
    spawn_pitch: f32,
    falls: u32,
    checkpoint: usize,
}
const FALLEN_HEIGHT: f32 = 0.58;
const REACH: f32 = 26.;
const PERIOD: f32 = 5.0;
const WINDUP: f32 = 1.35;
const SPEED: f32 = 8.;

#[cfg(any(target_arch = "wasm32", feature = "native-render"))]
fn landed_warden_contact(
    world: &World,
    origin: Vec3,
    scale: f32,
    sweep: [Vec3; 3],
) -> Option<Vec3> {
    let [base, last, tip] = sweep;
    let is_body = |point: Vec3| {
        let d = (point - origin) / scale;
        d.x.abs() <= 1.101 && d.z.abs() <= 0.871 && (-0.001..=6.101).contains(&d.y)
    };
    [base, last]
        .into_iter()
        .filter_map(|from| {
            let hit = world.cast(from, tip).filter(|hit| is_body(hit.point))?;
            if from != base
                && world
                    .cast(base, hit.point)
                    .is_some_and(|cover| !is_body(cover.point))
            {
                return None;
            }
            Some(hit.point)
        })
        .min_by(|a, b| {
            base.distance_squared(*a)
                .total_cmp(&base.distance_squared(*b))
        })
}

#[cfg(all(test, feature = "native-render"))]
mod tests {
    use super::*;

    #[test]
    fn rim_hell_xr_warden_contact_respects_cover_and_preserves_seal_damage() {
        let origin = Vec3::ZERO;
        let boss = patrol::warden_body(origin, 1.);
        let wall = patrol::warden_body(Vec3::new(0., 5.3, -1.3), 0.3);
        let covered = World::new(vec![boss.clone(), wall]).unwrap();
        let world = World::new(vec![boss]).unwrap();
        let sweep = [
            Vec3::new(0., 5.55, -1.6),
            Vec3::new(0., 5.55, -0.98),
            Vec3::new(0., 5.55, -0.75),
        ];
        assert!(landed_warden_contact(&covered, origin, 1., sweep).is_none());
        assert!(landed_warden_contact(&world, origin, 1., sweep.map(|p| p + Vec3::Y)).is_none());
        let mut duel = Duel::new(
            serde_json::from_value(json!({
                "warden":1,"shield":2,"pistol":3,"ropes":[4,5],"pulse":6,"origin":[0,0,0]
            }))
            .unwrap(),
        );
        let player = Player::new(Vec3::new(0., 4., -1.8));
        let hit = landed_warden_contact(&world, origin, 1., sweep).unwrap();
        duel.deal_blade_damage(&player, hit);
        assert_eq!(duel.hp, 45);
        let hit =
            landed_warden_contact(&world, origin, 1., sweep.map(|p| p - 1.3 * Vec3::Y)).unwrap();
        duel.deal_blade_damage(&player, hit);
        assert_eq!(duel.hp, 35);
    }
}

impl Duel {
    #[cfg(any(target_arch = "wasm32", feature = "native-render"))]
    pub(super) fn activate(&mut self, button: SkillButton) -> bool {
        self.hp > 0
            && (self.setup.court.is_some() || self.setup.patrol.is_some())
            && self
                .skills
                .activate(button, self.setup.loadout.skills[button as usize])
    }
    #[cfg(any(target_arch = "wasm32", feature = "native-render"))]
    pub(super) fn court_health(&self) -> Option<(u32, u32)> {
        self.setup.court.map(|_| (self.hp, self.setup.max_hp()))
    }
    #[cfg(any(target_arch = "wasm32", feature = "native-render"))]
    pub(super) fn landing_seal_active(&self) -> bool {
        self.porcelain.is_none()
            && self.amber.is_none()
            && self.hp > 0
            && (self.setup.training_spawn.is_some()
                || self.setup.patrol.as_ref().is_some_and(|p| p.landed))
    }

    // Footfalls and the skin use the same stride authored for the 4x rig.
    fn gait_distance(&self) -> f32 {
        self.travel * (4. / self.setup.scale)
    }
    pub(super) fn load_city(
        &mut self,
        scene: &mut SceneManager,
        world: &World,
    ) -> Result<(), String> {
        #[cfg(any(target_arch = "wasm32", feature = "native-render"))]
        {
            let spawn = self.setup.spawn();
            if let Some(recipe) = &self.setup.amber {
                if self.setup.porcelain.is_some() || self.setup.court.is_none() {
                    return Err("Invalid Amber encounter".into());
                }
                self.amber = Some(brood::Encounter::bind(
                    scene,
                    recipe,
                    self.setup.warden,
                    self.setup.pulse,
                    self.setup.scale,
                    spawn,
                )?);
            }
            if let Some(recipe) = self.setup.porcelain.as_mut() {
                self.porcelain = Some(crate::attack::duel::tracked::Opponent::bind(
                    scene,
                    recipe,
                    world,
                    self.setup.warden,
                    self.setup.pulse,
                    self.setup.scale,
                    Vec3::from_array(self.setup.origin),
                    spawn,
                )?);
            }
        }
        if !self.setup.city_blocks.is_empty() {
            self.city = Some(city::City::load(&self.setup, world, scene)?);
        }
        Ok(())
    }
    #[cfg(any(target_arch = "wasm32", feature = "native-render"))]
    pub(super) fn held(&self) -> bool {
        self.porcelain.as_ref().is_some_and(|boss| boss.holding())
    }
    fn destroyed_blocks(&self) -> u32 {
        #[cfg(any(target_arch = "wasm32", feature = "native-render"))]
        if let Some(boss) = &self.porcelain {
            return boss.destroyed_blocks();
        }
        self.city.as_ref().map_or(0, |c| c.destroyed)
    }
    pub(super) fn clear_city(&mut self, scene: &mut SceneManager) {
        #[cfg(any(target_arch = "wasm32", feature = "native-render"))]
        if let Some(boss) = self.amber.as_ref() {
            boss.clear(scene);
        }
        #[cfg(any(target_arch = "wasm32", feature = "native-render"))]
        if let Some(boss) = self.porcelain.as_mut() {
            boss.clear(scene);
        }
        if let Some(city) = self.city.as_mut() {
            city.clear(scene);
        }
    }
    #[cfg(any(target_arch = "wasm32", feature = "native-render"))]
    pub(super) fn warden_audio(&self) -> Option<(Vec3, f32, u32)> {
        let city = self.city.as_ref()?;
        (self.hp > 0).then(|| {
            (
                Vec3::from_array(self.setup.origin),
                self.gait_distance(),
                city.destroyed,
            )
        })
    }
    pub fn new(setup: Setup) -> Self {
        Self {
            skills: SkillState::default(),
            awake: setup.training_spawn.is_some(),
            shield: false,
            pistol: false,
            guard: false,
            hp: setup.max_hp(),
            clock: if setup.court.is_some() { -10.5 } else { 0. },
            streets: setup.streets(),
            city: None,
            #[cfg(any(target_arch = "wasm32", feature = "native-render"))]
            porcelain: None,
            #[cfg(any(target_arch = "wasm32", feature = "native-render"))]
            amber: None,
            setup,
            travel: 0.,
            yaw: 0.,
            velocity: Vec3::ZERO,
            tilt: 0.,
            hit_wave: false,
            flash: 0.,
            message: String::new(),
            attacks: [0; 2],
            spawn_pitch: 0.,
            falls: 0,
            checkpoint: 0,
        }
    }
    fn feedback(&mut self, text: &str) {
        self.flash = 0.68;
        self.message.clear();
        self.message.push_str(text);
    }
    pub(super) fn socket(head: Mat4, hand: usize) -> Vec3 {
        head.transform_point3(Vec3::new(
            if hand == 0 { -0.31 } else { 0.31 },
            -0.159,
            -0.435,
        ))
    }
    fn aim(p: &Player, world: &World) -> Option<Vec3> {
        let eye = p.head(1.7);
        Self::cast_hook(world, eye, p.forward())
    }
    fn cast_hook(world: &World, origin: Vec3, direction: Vec3) -> Option<Vec3> {
        world
            .cast(origin, origin + direction * REACH)
            .filter(|hit| hit.fraction * REACH > 0.35)
            .map(|hit| hit.point)
    }
    // A direct hit always wins. On a miss, desktop can reach out to
    // either side; tracked hands only get a small angular tolerance.
    fn assist(&self, world: &World, from: Vec3, aim: Vec3, hand: usize, xr: bool) -> Option<Vec3> {
        let right = aim.cross(Vec3::Y);
        let mut best = if xr { 0.982 } else { 0.78 };
        let mut result = None;
        for &point in &self.setup.swing_targets {
            let delta = Vec3::from_array(point) - from;
            let ray = delta.normalize_or_zero();
            let alignment = ray.dot(aim);
            if alignment <= best
                || delta.length_squared() > REACH * REACH
                || (!xr && (ray.dot(right) > 0.) != (hand == 1))
            {
                continue;
            }
            // The marker is just in front of the masonry. Reject hidden
            // targets instead of shooting through a roof or the boss.
            if let Some(hit) = Self::cast_hook(world, from, ray) {
                if hit.distance_squared(Vec3::from_array(point)) < 0.45 * 0.45 {
                    best = alignment;
                    result = Some(hit);
                }
            }
        }
        result
    }
    fn latch(&self, p: &mut Player, hand: usize, from: Vec3, hit: Option<Vec3>) {
        let line = hit.filter(|at| {
            let q = self.facing().inverse() * (*at - Vec3::from_array(self.setup.origin))
                / self.setup.scale;
            let body = Self::body_point(q);
            #[cfg(any(target_arch = "wasm32", feature = "native-render"))]
            let body = self
                .porcelain
                .as_ref()
                .map_or(body, |boss| boss.attached(hand));
            #[cfg(any(target_arch = "wasm32", feature = "native-render"))]
            let body = self.amber.as_ref().map_or(body, |a| a.attached(hand));
            !self.setup.swing_targets.is_empty() && !body
        });
        p.hooks[hand] = hit;
        p.set_winch(hand, line.map(|at| at.distance(from)));
    }
    #[cfg(any(target_arch = "wasm32", feature = "native-render"))]
    pub(super) fn xr_grapples(
        &mut self,
        p: &mut Player,
        world: &World,
        origin: Mat4,
        body_height: f32,
        dt: f32,
        inputs: [super::XrGrappleInput; 2],
    ) {
        if self.porcelain.as_ref().is_some_and(|boss| boss.holding()) {
            p.xr_pointer = [None; 2];
            p.xr_hook_target = [None; 2];
            return;
        }
        for (hand, input) in inputs.into_iter().enumerate() {
            let ray = input
                .ray
                .filter(|matrix| matrix.is_finite())
                .filter(|_| input.grip.is_some_and(|matrix| matrix.is_finite()))
                .and_then(|matrix| {
                    let ray = origin * matrix;
                    let direction = (-ray.z_axis.truncate()).try_normalize()?;
                    Some((ray.w_axis.truncate(), direction))
                });
            p.xr_hook_target[hand] = None;
            p.xr_pointer[hand] = None;
            if p.xr_hold_gap(hand, ray.is_some(), input.squeeze, dt) {
                continue;
            }
            // Capture the controller position before integrating this frame's
            // flight. The aiming ray and the wrist have different origins.
            let socket = input
                .grip
                .filter(|g| g.is_finite())
                .map(|g| origin.transform_point3(g.w_axis.truncate()));
            let pressed = p.xr_hook_press(hand, ray.and(input.squeeze), socket);
            let Some((mut from, direction)) = ray else {
                continue;
            };
            // Compute a single live ray for the pointer, assist and actual shot.
            // Keep aiming while attached or returning; the line state determines colour.
            if p.swing_course {
                let chest = p.head(body_height * 0.78);
                if let Some(hit) = world.cast(chest, from) {
                    from = hit.point + hit.normal * 0.025;
                }
            }
            let hit = if p.swing_course {
                world.course_hit(from, direction).map(|h| h.point)
            } else if pressed {
                Self::cast_hook(world, from, direction)
            } else {
                continue;
            };
            let hit = if let Some(boss) = self.porcelain.as_mut() {
                boss.aim(hand, from, direction, hit, pressed)
            } else if let Some(boss) = self.amber.as_mut() {
                boss.aim(hand, from, direction, hit, pressed)
            } else {
                hit
            }
            .or_else(|| self.assist(world, from, direction, hand, true));
            if p.swing_course {
                let grip = input.grip.unwrap();
                p.xr_pointer[hand] = Some((
                    grip.w_axis.truncate(),
                    hit.unwrap_or(from + direction * 18.),
                    hit.is_some(),
                ));
            }
            if let Some((tip, target)) = p.xr_outbound[hand] {
                let step = (target - tip).clamp_length_max(p.hook_tuning.shot_mps * dt.min(0.05));
                let next = tip + step;
                let contact = world.cast(tip, next).map(|h| h.point);
                if contact.is_some() || next.distance_squared(target) < 1e-6 {
                    p.xr_outbound[hand] = None;
                    if contact.is_some() {
                        if let Some(boss) = self.porcelain.as_mut() {
                            boss.obstructed(hand);
                        }
                        if let Some(boss) = self.amber.as_mut() {
                            boss.obstructed(hand);
                        }
                    }
                    self.latch(p, hand, from, contact.or(Some(target)));
                } else {
                    p.xr_outbound[hand] = Some((next, target));
                    p.xr_hook_target[hand] = Some(target);
                }
                continue;
            }
            if !pressed && !(p.swing_course && p.xr_hook_ready(hand)) {
                continue;
            }
            if pressed {
                // A held grip aimed into empty sky can sweep onto a surface.
                // Re-evaluate the live ray instead of storing a stale hit.
                if p.swing_course && hit.is_none() {
                    continue;
                }
                if let Some(target) =
                    hit.filter(|_| self.porcelain.is_some() || self.amber.is_some())
                {
                    p.xr_outbound[hand] = Some((from, target));
                    p.xr_hook_target[hand] = Some(target);
                    continue;
                }
                // Keep the original close-range response. Extra links pay out
                // in real time for targets beyond the old reach limit.
                if let Some(target) = hit.filter(|at| p.swing_course && from.distance(*at) > REACH)
                {
                    p.xr_outbound[hand] =
                        Some((from + (target - from).normalize() * REACH, target));
                    p.xr_hook_target[hand] = Some(target);
                    continue;
                }
                self.latch(p, hand, from, hit);
                if hit.is_none() {
                    self.feedback("Mimo dosah háku");
                }
            } else {
                p.xr_hook_target[hand] = hit;
            }
        }
    }
    #[cfg(any(target_arch = "wasm32", feature = "native-render"))]
    pub(super) fn sync_xr_ropes(
        &self,
        scene: &mut SceneManager,
        p: &Player,
        bases: [Option<Vec3>; 2],
    ) {
        for (hand, base) in bases.into_iter().enumerate() {
            rope(
                scene,
                self.setup.ropes[hand],
                base.zip(
                    p.hooks[hand]
                        .or(p.returning[hand])
                        .or(p.xr_outbound[hand].map(|(tip, _)| tip)),
                ),
            );
        }
    }
    pub fn input(&mut self, input: &Input, p: &mut Player, world: &World) {
        if input.start && !self.setup.swing_targets.is_empty() {
            self.spawn_pitch = p.pitch;
        }
        if input.reset || input.pause == Some(true) {
            self.guard = false;
            p.hooks = [None; 2];
            return;
        }
        if input.wake && self.hp > 0 && self.setup.patrol.is_none() {
            self.awake = true;
        }
        if let Some(slot) = input.swap {
            if slot == 0 {
                self.shield = !self.shield;
                self.guard = false;
            } else {
                self.pistol = !self.pistol;
            }
        }
        if let Some(guard) = input.guard {
            self.guard = guard && self.shield;
        }
        if let Some((hand, pressed)) = input.hook {
            if !pressed {
                let head = Mat4::from_rotation_translation(
                    Quat::from_rotation_y(p.yaw) * Quat::from_rotation_x(p.pitch),
                    p.head(1.7),
                );
                p.release_hook(hand, Some(Self::socket(head, hand)));
            } else if p.returning[hand].is_some() {
                self.feedback("Hák se ještě vrací");
            } else if p.hooks[hand].is_none() {
                let from = p.head(1.7);
                let hit = Self::aim(p, world)
                    .or_else(|| self.assist(world, from, p.forward(), hand, false));
                self.latch(p, hand, from, hit);
                if p.hooks[hand].is_none() {
                    self.feedback("Mimo dosah háku");
                }
            }
        }
    }
    pub fn state(&self, p: &Player, w: &World) -> Value {
        let aim = Self::aim(p, w);
        let assist = [0, 1].map(|hand| {
            p.returning[hand].is_none()
                && aim.is_none()
                && !self.setup.swing_targets.is_empty()
                && self
                    .assist(w, p.head(1.7), p.forward(), hand, false)
                    .is_some()
        });
        #[cfg(any(target_arch = "wasm32", feature = "native-render"))]
        let city_cut = self.porcelain.as_ref().and_then(|b| b.last_city_cut());
        #[cfg(not(any(target_arch = "wasm32", feature = "native-render")))]
        let city_cut: Option<[f32; 3]> = None;
        let skills = self.skills.snapshot();
        json!({"skills":{"charged":skills.charged,"empowered":skills.empowered,"impact":skills.impact.is_some()},
            "hooks":p.hooks.map(|a|a.map(|v|v.to_array())),"cityCut":city_cut,
            "character":self.setup.loadout.character, "weapon":self.setup.loadout.weapon_id,
            "shotMps":p.hook_tuning.shot_mps, "returnMps":p.hook_tuning.return_mps,
            "returning":p.returning.map(|v|v.is_some()),"bossPosition":self.setup.origin, "bossYaw":self.yaw,"bossTravel":self.travel,"destroyedBlocks":self.destroyed_blocks(),"bossScale":self.setup.scale,"anchor":aim.map(|v|v.to_array()),
            "assist":assist, "speed":p.flight_speed().round() as u32, "swinging":p.swinging(), "dive":p.diving(),
            "shield":self.shield,"pistol":self.pistol,"guard":self.guard,"awake":self.awake,"hp":self.hp,"maxHp":self.setup.max_hp(),
            "windup":self.awake && (self.setup.training_spawn.is_none()||self.setup.court.is_some()) && self.hp>0 && self.clock>=0. && self.clock<WINDUP,
            "feedback":if self.flash>0. {self.message.as_str()}else{""},"falls":self.falls,
            "patrol":self.setup.patrol.as_ref().map(|g|g.state(p,w,self.pistol)),"checkpoint":self.checkpoint})
    }
    fn attack(&mut self, p: &Player, world: &World, ranged: bool) {
        if self.hp == 0 {
            return;
        }
        let origin = Vec3::from_array(self.setup.origin);
        let scale = self.setup.scale;
        let eye = p.head(1.7);
        let line = p.forward();
        let delta = eye - origin;
        let facing = self.facing();
        let local = facing.inverse() * delta;
        let weak = facing * Quat::from_rotation_x(self.tilt) * (Vec3::new(0., 5.55, -0.78) * scale)
            - delta;
        let reach = if ranged { REACH } else { 2.45 };
        let is_body = |point: Vec3| {
            let d = facing.inverse() * (point - origin) / scale;
            d.x.abs() <= 1.17 && d.z.abs() <= 0.91 && (0.03..=6.16).contains(&d.y)
        };
        let hit = world.cast(eye, eye + line * reach);
        let body = hit.is_some_and(|h| is_body(h.point));
        let seal_radius = if ranged {
            0.44 * scale
        } else {
            1.05 * scale.sqrt()
        };
        let critical = local.z < -0.85 * scale
            && weak.dot(line) > 0.
            && weak.cross(line).length() < seal_radius
            && (body
                || (weak.length() < reach + 0.15
                    && hit.is_none_or(|h| h.fraction * reach + 0.15 >= weak.length())));
        // A sword sweeps a wider arc than the crosshair ray. Measure from the
        // nearest point of the authored collision body rather than its center.
        let surface = origin
            + facing
                * local.clamp(
                    Vec3::new(-1.10, 0., -0.87) * scale,
                    Vec3::new(1.10, 6.10, 0.87) * scale,
                );
        let close = eye.distance_squared(surface) < reach * reach
            && (-delta.with_y(0.)).normalize_or_zero().dot(line) > 0.42;
        let sweep = !ranged && close && world.cast(eye, surface).is_none_or(|h| is_body(h.point));
        if !(body || critical || sweep) {
            if ranged {
                self.feedback("Vedle");
            }
            return;
        }
        self.deal_damage(p, critical, ranged);
    }
    fn deal_damage(&mut self, p: &Player, critical: bool, ranged: bool) {
        self.awake = true;
        let weapon = self.setup.loadout.weapon;
        let base = match (critical, ranged) {
            (true, false) if p.diving() => weapon.dive_critical,
            (false, false) if p.diving() => weapon.dive,
            (true, true) => weapon.ranged_critical,
            (true, false) => weapon.critical,
            (false, true) => weapon.ranged,
            (false, false) => weapon.body,
        };
        let damage = if ranged {
            base
        } else {
            self.skills.strike(base)
        };
        self.hp = self.hp.saturating_sub(damage);
        if self.hp == 0 && self.setup.court.is_some() {
            self.skills.victory();
        }
        let aerial = !ranged && p.diving();
        if self.hp == 0 && self.setup.training_spawn.is_some() && self.setup.court.is_none() {
            self.hp = self.setup.max_hp();
            if !(critical && aerial) {
                self.feedback("Strážce poražen · další pokus");
                return;
            }
        }
        let label = match (critical, aerial) {
            (true, true) => "Pečeť za letu",
            (true, false) => "Pečeť",
            (false, true) => "Sek za letu",
            _ => "Zásah",
        };
        self.feedback(&format!("{label}  −{damage}"));
    }

    fn deal_blade_damage(&mut self, p: &Player, hit: Vec3) {
        let origin = Vec3::from_array(self.setup.origin);
        let scale = self.setup.scale;
        let facing = self.facing();
        let seal = origin
            + facing * Quat::from_rotation_x(self.tilt) * (Vec3::new(0., 5.55, -0.78) * scale);
        let critical = (facing.inverse() * (p.position - origin)).z < -0.85 * scale
            && hit.distance(seal) < 1.05 * scale.sqrt();
        if self.setup.court.is_some() && self.skills.charged() {
            self.skills.impact = Some((hit, 0.));
        }
        self.deal_damage(p, critical, false);
    }
    fn facing(&self) -> Quat {
        Quat::from_rotation_y(self.yaw)
    }

    fn body_point(q: Vec3) -> bool {
        q.x.abs() <= 1.11 && q.z.abs() <= 0.88 && (-0.01..=6.11).contains(&q.y)
    }

    // One rigid motion for the skin, armour, collision and attached lines.
    // Free tips and architectural anchors stay in world space.
    fn march(&mut self, player: &mut Player, world: &mut World, dt: f32, time: f32) {
        let Some([left, back, right, front]) = self.setup.court else {
            return;
        };
        if self.hp == 0 || dt <= 0. {
            return;
        }
        let origin = Vec3::from_array(self.setup.origin);
        let aim = player.position;
        let to_player = (aim - origin).with_y(0.);
        let range = to_player.length();
        let direction = to_player.normalize_or_zero();
        let side = if ((self.travel / 22.) as u32).is_multiple_of(2) {
            1.
        } else {
            -1.
        };
        // Give the opening transfer a stationary target. Close in continuously
        // across the wide court instead of stopping for out-of-range slams.
        let opening = self.travel == 0. && self.clock < -4.65;
        if range > 16. && self.clock < 0. {
            self.clock = self.clock.min(-1.);
        }
        let planted = opening || self.clock >= -0.5;
        let flank = Vec3::new(direction.z, 0., -direction.x) * side;
        let goal = if self.city.is_some() {
            // Chase through mapped buildings. Leave room for an approach to
            // the shins, even on a diagonal and with the enlarged collar.
            origin + direction * (range - (self.setup.scale * 1.17 + 2.4)).max(0.)
        } else if let Some(streets) = &self.streets {
            let target = Vec3::new(aim.x.clamp(left, right), aim.y, aim.z.clamp(back, front));
            streets.waypoint(origin, target)
        } else if aim.z > front + 40. {
            // Patrol the far end of the approach while the player is still
            // on the long causeway, remaining visible from the first terrace.
            Vec3::new(aim.x + 19. * (time * 0.30).sin(), origin.y, front - 6.)
        } else if (time < 7.25 && aim.z > origin.z && range < 36.)
            || (self.clock < -3.2 && range < 12.)
        {
            origin - direction * 7. + flank * 4.
        } else {
            aim.with_y(origin.y) - direction * 8. + flank * (range * 0.2).min(4.5)
        };
        let goal = Vec3::new(
            goal.x.clamp(left, right),
            origin.y,
            goal.z.clamp(back, front),
        );
        let speed = if self.city.is_some() {
            (range * 0.34).clamp(4.5, 28.)
        } else {
            (range * 0.21).clamp(3.6, 6.8)
        };
        let desired = if planted {
            Vec3::ZERO
        } else {
            (goal - origin).clamp_length_max(speed)
        };
        let velocity = self.velocity + (desired - self.velocity).clamp_length_max(14. * dt);
        // Keep the back attack possible on a close pass. Never rotate or
        // translate through the tracked player, even while the boss brakes.
        let mut yaw = self.yaw;
        if !planted && range > 9. {
            let turn = direction.x.atan2(direction.z) - yaw;
            let turn = turn.sin().atan2(turn.cos());
            yaw += turn.clamp(-1.35 * dt, 1.35 * dt);
            yaw = yaw.sin().atan2(yaw.cos());
        }
        let facing = Quat::from_rotation_y(yaw);
        let size = self.setup.scale;
        let mut next = origin + velocity * dt;
        // The rotating collar projects beyond the axis-aligned footprint at
        // diagonal angles. Reserve only the extra overhang at the outer steps.
        let x = facing * Vec3::X;
        let z = facing * Vec3::Z;
        let half = (x.abs() * 1.1 + z.abs() * 0.87) * size;
        let extension = z * (0.30 * size);
        let lo = half + (-extension).max(Vec3::ZERO);
        let hi = half + extension.max(Vec3::ZERO);
        let limit = |v: f32, a: f32, b: f32, extra_lo: f32, extra_hi: f32| {
            let mid = (a + b) * 0.5;
            v.clamp(
                (a + extra_lo.max(0.)).min(mid),
                (b - extra_hi.max(0.)).max(mid),
            )
        };
        next.x = limit(next.x, left, right, lo.x - 1.10 * size, hi.x - 1.10 * size);
        next.z = limit(next.z, back, front, lo.z - 0.87 * size, hi.z - 1.17 * size);
        if self.city.is_none()
            && self
                .streets
                .as_ref()
                .is_some_and(|streets| !streets.can_move(origin, next))
        {
            next = origin;
        }
        let clearance = facing.inverse() * (aim - next);
        let pad = 0.321 * (x.x.abs() + x.z.abs());
        if clearance.y < 6.1 * size
            && clearance.x.abs() < 1.1 * size + pad
            && clearance.z > -0.87 * size - pad
            && clearance.z < 1.17 * size + pad
        {
            self.velocity = Vec3::ZERO;
            return;
        }
        let delta = next - origin;
        self.velocity = delta / dt;
        if delta.length_squared() == 0. && yaw == self.yaw {
            return;
        }
        let inverse = self.facing().inverse();
        let follow = |h: &mut Vec3| {
            let q = inverse * (*h - origin);
            if Self::body_point(q / size) {
                *h = next + facing * q;
            }
        };
        player.hooks.iter_mut().flatten().for_each(follow);
        #[cfg(any(target_arch = "wasm32", feature = "native-render"))]
        for (_, target) in player.xr_outbound.iter_mut().flatten() {
            follow(target);
        }
        world.pose_target(next, facing, size);
        self.travel += delta.length();
        self.yaw = yaw;
        self.setup.origin = next.to_array();
    }
    fn advance_windup(&mut self, sim: f32, active: bool) {
        if !active {
            self.tilt = 0.;
            return;
        }
        self.clock += sim;
        if self.clock >= PERIOD {
            self.clock -= if self.setup.court.is_some() {
                PERIOD + 5.4
            } else {
                PERIOD
            };
            self.hit_wave = false;
        }
        let tilt = if self.clock < 0. {
            0.
        } else if self.clock < WINDUP {
            -0.16 * (self.clock / WINDUP).powi(2)
        } else {
            0.23 * (-(self.clock - WINDUP) * 4.).exp()
        };
        self.tilt = tilt / self.setup.scale.max(1.);
    }

    pub fn tick(
        &mut self,
        game: &mut super::Game,
        scene: &mut SceneManager,
        mut head: Mat4,
        dt: f32,
        #[cfg(any(target_arch = "wasm32", feature = "native-render"))] hands: [Option<Mat4>; 2],
    ) {
        let sim = game.sim_dt;
        let p = &mut game.player;
        self.flash -= dt;
        let spawn = self.setup.spawn();
        if p.position.y < FALL_HEIGHT {
            let target = self
                .checkpoint
                .checked_sub(1)
                .and_then(|index| self.setup.checkpoints.get(index))
                .map_or(spawn, |point| Vec3::from_array(*point));
            let restored = p.teleport(&game.world, target);
            if restored || p.teleport(&game.world, spawn) {
                if !restored {
                    self.checkpoint = 0;
                }
                if !game.xr {
                    p.yaw = 0.;
                    p.pitch = self.spawn_pitch;
                    head = Mat4::from_rotation_translation(
                        Quat::from_rotation_x(p.pitch),
                        p.head(1.7),
                    );
                }
                self.falls += 1;
                self.feedback(if self.setup.training_spawn.is_some() {
                    "Zpět v aréně"
                } else if self.checkpoint == 0 {
                    "Zpět na mostě"
                } else {
                    "Zpět u záchytného bodu"
                });
            }
        } else if p.grounded() {
            let nearest = std::iter::once(spawn)
                .chain(self.setup.checkpoints.iter().copied().map(Vec3::from_array))
                .enumerate()
                .map(|(index, point)| (index, point.distance_squared(p.position)))
                .filter(|&(_, distance)| distance <= CHECKPOINT_RADIUS * CHECKPOINT_RADIUS)
                .min_by(|a, b| a.1.total_cmp(&b.1));
            if let Some((index, _)) = nearest.filter(|&(index, _)| index != self.checkpoint) {
                self.checkpoint = index;
                self.feedback("Záchytný bod uložen");
            }
        }
        #[cfg(any(target_arch = "wasm32", feature = "native-render"))]
        if let Some(boss) = self.amber.as_mut() {
            let before = p.position;
            let damage = boss.advance(&game.world, p, sim, game.health, self.guard);
            scene.set_object_position(self.setup.shield, HIDDEN);
            // Enemy contacts were resolved first. A lethal hit cancels both
            // swings before they can consume a charge or start a victory reset.
            if game.xr && game.xr_grapples_active && game.health > damage as f32 && boss.hp() > 0 {
                let shift = Mat4::from_translation(p.position - before);
                for (hand, grip) in hands.into_iter().enumerate() {
                    if hand == 0 && self.shield {
                        continue;
                    }
                    let Some(sweep) = grip
                        .filter(|g| g.is_finite())
                        .and_then(|g| p.xr_blade_sweep(hand, shift * game.xr_origin, shift * g))
                    else {
                        continue;
                    };
                    if let Some((at, _)) =
                        boss.strike(sweep, &mut self.skills, &self.setup.loadout, p.diving())
                    {
                        self.skills.impact = Some((at, 0.));
                        p.xr_finish_swing(hand);
                    }
                }
            }
            if self.hp > 0 && boss.hp() == 0 {
                game.kills += 1;
                self.skills.victory();
                for hand in 0..2 {
                    p.release_hook(hand, None);
                }
            }
            self.hp = boss.hp();
            boss.draw(scene);
            if damage > 0 {
                game.damage(damage as f32);
            }
            return;
        }
        #[cfg(any(target_arch = "wasm32", feature = "native-render"))]
        if let Some(mut boss) = self.porcelain.take() {
            let damage = boss.update(
                scene,
                &mut game.world,
                p,
                head.w_axis.truncate(),
                sim,
                self.guard,
            );
            scene.set_object_position(self.setup.shield, HIDDEN);
            let (origin, yaw) = boss.transform();
            self.setup.origin = origin.to_array();
            self.yaw = yaw;
            if game.xr && game.xr_grapples_active && !boss.holding() && game.health > 0. {
                for (hand, grip) in hands.into_iter().enumerate() {
                    if self.hp == 0 || (hand == 0 && self.shield) {
                        continue;
                    }
                    let Some(sweep) = grip
                        .filter(|g| g.is_finite())
                        .and_then(|g| p.xr_blade_sweep(hand, game.xr_origin, g))
                    else {
                        continue;
                    };
                    let Some((point, critical)) = boss.strike(sweep) else {
                        continue;
                    };
                    p.xr_finish_swing(hand);
                    if self.skills.charged() {
                        self.skills.impact = Some((point, 0.));
                    }
                    self.deal_damage(p, critical, false);
                    boss.hit(self.hp, point, critical);
                    if self.hp == 0 {
                        game.kills += 1;
                        game.world.lower_target(FALLEN_HEIGHT);
                        for i in 0..2 {
                            p.release_hook(i, None);
                        }
                    }
                }
            }
            if damage > 0 {
                game.damage(damage as f32);
            }
            if let Err(message) = boss.draw(scene) {
                self.feedback(&message);
            }
            self.porcelain = Some(boss);
            return;
        }
        #[cfg(any(target_arch = "wasm32", feature = "native-render"))]
        let previous_center = Vec3::from_array(self.setup.origin);
        #[cfg(any(target_arch = "wasm32", feature = "native-render"))]
        let previous_facing = self.facing();
        // Preserve the opening view while the headset is waiting on the
        // dock. Once the player engages, returning here never freezes pursuit.
        let waiting = self.city.is_some()
            && game.xr
            && self.travel == 0.
            && self.hp == self.setup.max_hp()
            && p.position.distance_squared(self.setup.spawn()) < 0.65 * 0.65
            && p.hooks == [None; 2]
            && self.clock <= -10.5;
        if game.health > 0. && !waiting {
            // Keep the smaller precision course's transfer window. The giant
            // on the main route begins pursuing after a short wind-up.
            if self.city.is_some() && self.setup.scale > 4. && self.clock <= -10.5 {
                self.clock = -5.65;
            }
            self.march(p, &mut game.world, sim, game.age);
        }
        let origin = Vec3::from_array(self.setup.origin);
        let scale = self.setup.scale;
        if let Some(city) = self.city.as_mut() {
            city.advance(scene, &mut game.world, p, origin, self.velocity, scale, sim);
        }
        let roaming = self.setup.court.is_some();
        if roaming {
            // Collide with the pose submitted for this very frame.
            let active = self.awake && self.hp > 0 && game.health > 0.;
            if !waiting {
                self.advance_windup(sim, active);
            }
            patrol::march_warden(
                scene,
                self.setup.warden,
                game.age,
                self.gait_distance(),
                self.facing().inverse() * self.velocity * (4. / scale),
                (active && self.clock >= 0.).then_some(self.clock),
            );
        }
        for (h, strike_id) in game.strikes.into_iter().enumerate() {
            #[cfg(not(any(target_arch = "wasm32", feature = "native-render")))]
            let contact: Option<Vec3> = None;
            #[cfg(any(target_arch = "wasm32", feature = "native-render"))]
            let mut contact = if game.xr && game.xr_grapples_active && roaming {
                if self.hp == 0 || game.health <= 0. {
                    continue;
                }
                let Some(hit) = hands[h].filter(|g| g.is_finite()).and_then(|grip| {
                    p.xr_blade_contact(
                        h,
                        &game.world,
                        grip,
                        scene
                            .model(self.setup.warden)
                            .map(|m| m.pose.world_matrices.as_slice()),
                        Mat4::from_scale_rotation_translation(
                            Vec3::splat(scale),
                            self.facing() * Quat::from_rotation_x(self.tilt),
                            origin,
                        ),
                        Mat4::from_rotation_translation(
                            self.facing() * previous_facing.inverse(),
                            origin,
                        ) * Mat4::from_translation(-previous_center),
                    )
                }) else {
                    continue;
                };
                Some(hit)
            } else {
                None
            };
            let strike = strike_id != self.attacks[h];
            self.attacks[h] = strike_id;
            #[cfg(any(target_arch = "wasm32", feature = "native-render"))]
            let mut strike = strike;
            #[cfg(any(target_arch = "wasm32", feature = "native-render"))]
            if game.xr && game.xr_grapples_active && self.setup.patrol.is_some() {
                let ranged = h == 1 && self.pistol;
                if !ranged {
                    strike = false;
                }
                if game.health > 0. && self.hp > 0 && !(h == 0 && self.shield) && !ranged {
                    if let Some(sweep) = hands[h]
                        .filter(|grip| grip.is_finite())
                        .and_then(|grip| p.xr_blade_sweep(h, game.xr_origin, grip))
                    {
                        if let Some(patrol) = self.setup.patrol.as_mut().filter(|g| !g.landed) {
                            let (msg, killed) =
                                patrol.attack_xr(&game.world, sweep, &mut self.skills);
                            if !msg.is_empty() {
                                p.xr_finish_swing(h);
                                game.kills += u32::from(killed);
                                self.feedback(msg);
                            }
                        } else {
                            contact = landed_warden_contact(&game.world, origin, scale, sweep);
                            if contact.is_some() {
                                p.xr_finish_swing(h);
                            }
                        }
                    }
                }
            }
            if (contact.is_some() || strike)
                && game.health > 0.
                && self.hp > 0
                && !(h == 0 && self.shield)
            {
                let ranged = h == 1 && self.pistol;
                if let Some(patrol) = self.setup.patrol.as_mut().filter(|g| !g.landed) {
                    let (msg, killed) = patrol.attack(p, &game.world, ranged);
                    if killed {
                        game.kills += 1;
                    }
                    if !msg.is_empty() {
                        self.feedback(msg);
                    }
                } else {
                    if let Some(hit) = contact {
                        self.deal_blade_damage(p, hit);
                    } else {
                        self.attack(p, &game.world, ranged);
                    }
                    if self.hp == 0 {
                        if self.setup.court.is_some() {
                            game.kills += 1;
                            game.world.lower_target(FALLEN_HEIGHT);
                            for hand in 0..2 {
                                p.release_hook(hand, None);
                            }
                            self.velocity = Vec3::ZERO;
                        }
                        if let Some(patrol) = &mut self.setup.patrol {
                            patrol.defeat(&mut game.world);
                            p.hooks = [None; 2];
                            game.kills += 1;
                        }
                    }
                }
            }
        }
        if let Some(patrol) = &mut self.setup.patrol {
            if !patrol.landed {
                let before = game.player.position;
                let feedback = patrol.advance(game, scene, origin, scale, self.guard);
                if patrol.landed {
                    self.awake = true;
                    self.clock = WINDUP;
                    head.w_axis += (game.player.position - before).extend(0.);
                    #[cfg(any(target_arch = "wasm32", feature = "native-render"))]
                    if game.xr_grapples_active {
                        game.player.clear_xr_grapples();
                    }
                }
                if let Some(msg) = feedback {
                    self.feedback(msg);
                }
            }
        }
        let p = &game.player;
        let training = self.setup.training_spawn.is_some();
        let active = (!training || roaming) && self.awake && self.hp > 0 && game.health > 0.;
        let mut radius = 0.;
        if !roaming {
            self.advance_windup(sim, active);
        }
        if active && self.clock >= WINDUP {
            let t = self.clock - WINDUP;
            radius = t * SPEED * scale.sqrt() + 0.87 * (scale - 1.).max(0.);
            let to_boss = origin - p.position;
            if !self.hit_wave && to_boss.with_y(0.).length() <= radius + 0.18 {
                self.hit_wave = true;
                if p.position.y > origin.y + 0.54 {
                    self.feedback("Přeskočeno");
                } else if self.guard
                    && p.forward()
                        .with_y(0.)
                        .normalize_or_zero()
                        .dot(to_boss.with_y(0.).normalize_or_zero())
                        > 0.32
                {
                    self.feedback("Vykryto");
                } else {
                    let damage = (20. * scale.sqrt()).clamp(20., 60.).round();
                    game.damage(damage);
                    self.feedback(&format!("Rázová vlna  −{damage}"));
                }
            }
        }
        let p = &game.player;
        if let Some(patrol) = &mut self.setup.patrol {
            patrol.render(
                scene,
                p.position,
                self.setup.warden,
                origin,
                scale,
                self.tilt,
                self.clock,
                self.hp == 0,
            );
        } else {
            if !roaming && training {
                patrol::idle_warden(scene, self.setup.warden, game.age);
            }
            scene.set_object_transform(
                self.setup.warden,
                origin,
                Vec3::new(self.tilt, self.yaw, 0.),
                if self.hp == 0 {
                    Vec3::new(1., FALLEN_HEIGHT, 1.)
                } else {
                    Vec3::ONE
                } * scale,
            );
        }
        if radius > 0.02 {
            scene.set_object_transform(
                self.setup.pulse,
                origin,
                Vec3::ZERO,
                Vec3::new(radius, 1., radius),
            );
        } else {
            scene.set_object_position(self.setup.pulse, HIDDEN);
        }
        if game.xr {
            // In XR the grip samples own both swords, never the desktop camera.
            for id in [self.setup.shield, self.setup.pistol] {
                scene.set_object_position(id, HIDDEN);
            }
            #[cfg(any(target_arch = "wasm32", feature = "native-render"))]
            if game.xr_grapples_active {
                return;
            }
            for id in self.setup.ropes {
                scene.set_object_position(id, HIDDEN);
            }
            return;
        }
        let view = Quat::from_mat4(&head);
        for h in 0..2 {
            let side = if h == 0 { -1. } else { 1. };
            let t = game.swing[h];
            let swing = (std::f32::consts::PI * t.max(0.) / 0.38).sin();
            let blade = game.config_ids.0[h];
            let alt = if h == 0 {
                self.setup.shield
            } else {
                self.setup.pistol
            };
            let using = if h == 0 { self.shield } else { self.pistol };
            let (id, hidden) = if using { (alt, blade) } else { (blade, alt) };
            scene.set_object_position(hidden, HIDDEN);
            let (offset, yaw, pitch, roll) = if h == 0 && using {
                if self.guard {
                    (Vec3::new(-0.115, -0.09, -0.49), 0., 0., 0.)
                } else {
                    (Vec3::new(-0.37, -0.27, -0.54), 0.49, 0.12, -0.22)
                }
            } else if h == 1 && using {
                (
                    Vec3::new(0.245, -0.19, -0.46 + swing * 0.055),
                    0.105,
                    0.095 + swing * 0.19,
                    0.,
                )
            } else {
                (
                    Vec3::new(
                        side * (0.255 - 0.18 * swing),
                        -0.225 + 0.16 * swing,
                        -0.45 - 0.15 * swing,
                    ),
                    side * (-0.39 + 1.12 * swing),
                    0.49 - 0.52 * swing,
                    side * (0.2 + swing * 0.76),
                )
            };
            let q = view * Quat::from_euler(EulerRot::YXZ, yaw, pitch, roll);
            pose(scene, id, head.transform_point3(offset), q, Vec3::ONE);
            let base = Self::socket(head, h);
            rope(
                scene,
                self.setup.ropes[h],
                p.hooks[h].or(p.returning[h]).map(|target| (base, target)),
            );
        }
    }
}
pub(crate) fn rope(scene: &mut SceneManager, id: u32, endpoints: Option<(Vec3, Vec3)>) {
    if let Some((base, target)) = endpoints {
        let dir = target - base;
        let len = dir.length().max(0.01);
        let angle = Quat::from_rotation_arc(Vec3::Z, dir.try_normalize().unwrap_or(Vec3::Z));
        // The fixed link count compresses near the hand as we reel in.
        let width = (len / 6.).sqrt().clamp(0.65, 1.12);
        pose(scene, id, base, angle, Vec3::new(width, width, len));
    } else {
        scene.set_object_position(id, HIDDEN);
    }
}
fn pose(scene: &mut SceneManager, id: u32, p: Vec3, q: Quat, s: Vec3) {
    let (y, x, z) = q.to_euler(EulerRot::YXZ);
    scene.set_object_transform(id, p, Vec3::new(x, y, z), s);
}
