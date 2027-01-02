//! Optional sentries and a throne entrance for the browser practice encounter.
#[path = "rim_pose.rs"]
mod rig;
use super::{Player, SceneManager, World, HIDDEN, REACH};
use crate::rim_movement::{Bounds, Plane, Shape};
use glam::Vec3;
use serde::Deserialize;
use serde_json::{json, Value};

#[derive(Deserialize)]
pub struct Patrol {
    pub seated: u32,
    pub far: u32,
    pub throne: [f32; 3],
    pub guards: Vec<Guard>,
    #[serde(skip)]
    time: f32,
    #[serde(skip)]
    pub flight: f32,
    #[serde(skip)]
    pub landed: bool,
    #[serde(skip)]
    pub near: bool,
    #[serde(skip)]
    alternate: Option<World>,
}

#[derive(Deserialize)]
pub struct Guard {
    id: u32,
    far: u32,
    position: [f32; 3],
    hunter: bool,
    #[serde(skip)]
    damage_taken: u32,
    #[serde(skip)]
    near: bool,
    #[serde(skip)]
    swing: f32,
    #[serde(skip)]
    flinch: f32,
    #[serde(skip)]
    stride: rig::Stride,
    #[serde(skip)]
    speed: f32,
    #[serde(skip)]
    attack_pose: [f32; 2],
    #[serde(skip)]
    interrupted: [f32; 2],
}
impl Guard {
    fn max_hp(&self) -> u32 {
        if self.hunter {
            120
        } else {
            80
        }
    }
    fn hp(&self) -> u32 {
        self.max_hp().saturating_sub(self.damage_taken)
    }
    fn alive(&self) -> bool {
        self.hp() > 0
    }
    fn stats(&self) -> Value {
        json!({"id":self.id,"hunter":self.hunter,"hp":self.hp(),"maxHp":self.max_hp()})
    }
}

/// Grapples, movement and hits use the same body in training and after the leap.
pub(super) fn warden_body(origin: Vec3, scale: f32) -> Shape {
    let lo = origin - Vec3::new(1.1, 0., 0.87) * scale;
    let hi = origin + Vec3::new(1.1, 6.1, 0.87) * scale;
    let planes = [Vec3::X, Vec3::Y, Vec3::Z]
        .into_iter()
        .flat_map(|axis| {
            [
                Plane {
                    x: axis.x,
                    y: axis.y,
                    z: axis.z,
                    d: axis.dot(hi),
                },
                Plane {
                    x: -axis.x,
                    y: -axis.y,
                    z: -axis.z,
                    d: -axis.dot(lo),
                },
            ]
        })
        .collect();
    Shape {
        bounds: Bounds {
            min_x: lo.x,
            min_y: lo.y,
            min_z: lo.z,
            max_x: hi.x,
            max_y: hi.y,
            max_z: hi.z,
        },
        planes,
    }
}

pub(super) fn idle_warden(scene: &mut SceneManager, id: u32, time: f32) {
    rig::pose(
        scene,
        id,
        &rig::Motion {
            giant: true,
            time,
            ..Default::default()
        },
    );
}

pub(super) fn march_warden(
    scene: &mut SceneManager,
    id: u32,
    time: f32,
    travel: f32,
    velocity: Vec3,
    attack: Option<f32>,
) {
    rig::pose(
        scene,
        id,
        &rig::warden_march(time, travel, velocity, attack),
    );
}

const LEAP: f32 = 2.15;
const MELEE: f32 = 1.75;
impl Patrol {
    pub fn ids(&self) -> impl Iterator<Item = u32> + '_ {
        [self.seated, self.far]
            .into_iter()
            .chain(self.guards.iter().flat_map(|g| [g.id, g.far]))
    }
    pub fn prepare(&mut self, shapes: &[Shape], origin: Vec3, scale: f32) -> Result<(), String> {
        if self.guards.is_empty()
            || !Vec3::from_array(self.throne).is_finite()
            || self
                .guards
                .iter()
                .any(|g| !Vec3::from_array(g.position).is_finite())
        {
            return Err("Invalid guard or throne placement".into());
        }
        // Build once, never rebuild the spatial tree during the leap.
        let mut occupied = shapes.to_vec();
        occupied.push(warden_body(origin, scale));
        self.alternate = Some(World::new(occupied)?);
        Ok(())
    }
    pub fn state(&self, p: &Player, world: &World, ranged: bool) -> Value {
        let living: Vec<_> = self.guards.iter().filter(|g| g.alive()).collect();
        let target = living
            .iter()
            .map(|g| Vec3::from_array(g.position) - p.position)
            .min_by(|a, b| a.length_squared().total_cmp(&b.length_squared()))
            .map(|v| {
                let (s, c) = p.yaw.sin_cos();
                let a = (c * v.x - s * v.z).atan2(-s * v.x - c * v.z);
                json!({"distance":v.length().round(),"angle":a})
            });
        // HUD focus follows the viewed enemy; the navigation arrow still
        // points to the nearest living guard, even when behind the player.
        let eye = p.head(1.7);
        let focus = self
            .first_hit(p, world, ranged)
            .or_else(|| {
                if ranged {
                    None
                } else {
                    self.first_hit(p, world, true)
                }
            })
            .map(|index| self.guards[index].stats())
            .or_else(|| {
                living
                    .iter()
                    .filter_map(|g| {
                        let chest = Vec3::from_array(g.position) + Vec3::Y * 1.35;
                        let v = chest - eye;
                        let alignment = v.normalize_or_zero().dot(p.forward());
                        let visible = v.length_squared() <= REACH * REACH
                            && (alignment > 0.936 || (v.length_squared() < 9. && alignment > 0.63))
                            && world.cast(eye, chest).is_none();
                        // Near threats take priority when no target is under the reticle.
                        let priority =
                            alignment - 0.002 * v.length() + if g.flinch > 0. { 1. } else { 0. };
                        visible.then_some((g, priority))
                    })
                    .max_by(|a, b| a.1.total_cmp(&b.1))
                    .map(|(g, _)| g.stats())
            });
        json!({"phase":if self.landed{"battle"}else if living.is_empty(){"leap"}else{"throne"},
            "focus":focus,"health":self.guards.iter().map(Guard::stats).collect::<Vec<_>>(),
            "total":self.guards.len(),"remaining":living.len(),"target":target,
            "near":living.iter().filter(|g|g.near).count(),"bossNear":self.near,
            "guards":living.iter().map(|g|g.position).collect::<Vec<_>>()})
    }
    fn first_hit(&self, p: &Player, world: &World, ranged: bool) -> Option<usize> {
        let eye = p.head(1.7);
        let line = p.forward();
        self.guards
            .iter()
            .enumerate()
            .filter(|(_, g)| g.alive())
            .filter_map(|(i, g)| {
                let feet = Vec3::from_array(g.position);
                let d = feet + Vec3::Y * 1.1 - eye;
                if ranged {
                    // Clip the shot against the guard's upright cylinder, then
                    // check cover only as far as the first point on that ray.
                    if line.with_y(0.).length_squared() <= 1e-8 {
                        return None;
                    }
                    let enter = guard_entry(feet, eye, line, REACH)?;
                    world
                        .cast(eye, eye + line * enter)
                        .is_none()
                        .then_some((i, enter * enter))
                } else {
                    let hit = d.length() < 2.85
                        && (d.with_y(0.).length() < 0.52 || d.normalize_or_zero().dot(line) > 0.34);
                    (hit && world.cast(eye, eye + d).is_none()).then_some((i, d.length_squared()))
                }
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(i, _)| i)
    }
    pub fn attack(&mut self, p: &Player, world: &World, ranged: bool) -> (&'static str, bool) {
        let Some(index) = self.first_hit(p, world, ranged) else {
            return (if ranged { "Vedle" } else { "" }, false);
        };
        self.hit_guard(index, if ranged { 25 } else { 40 })
    }

    #[cfg(any(target_arch = "wasm32", feature = "native-render"))]
    pub(super) fn attack_xr(
        &mut self,
        world: &World,
        sweep: [Vec3; 3],
        skills: &mut super::SkillState,
    ) -> (&'static str, bool) {
        let [base, last, tip] = sweep;
        let target = self
            .guards
            .iter()
            .enumerate()
            .filter(|(_, g)| g.alive())
            .filter_map(|(index, g)| {
                let feet = Vec3::from_array(g.position);
                [base, last]
                    .into_iter()
                    .filter_map(|from| {
                        let delta = tip - from;
                        let hit = from + delta * guard_entry(feet, from, delta, 1.)?;
                        if world.cast(base, hit).is_some()
                            || (from != base && world.cast(from, hit).is_some())
                        {
                            return None;
                        }
                        Some(base.distance_squared(hit))
                    })
                    .min_by(f32::total_cmp)
                    .map(|distance| (index, distance))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(index, _)| index);
        target.map_or(("", false), |index| {
            self.hit_guard(index, skills.strike(40))
        })
    }

    fn hit_guard(&mut self, index: usize, damage: u32) -> (&'static str, bool) {
        let g = &mut self.guards[index];
        g.damage_taken = g.damage_taken.saturating_add(damage);
        g.interrupted = g.attack_pose;
        g.flinch = 0.26;
        g.swing = -0.28;
        if g.alive() {
            ("Zásah", false)
        } else {
            ("Hlídka padla", true)
        }
    }
    pub fn advance(
        &mut self,
        game: &mut super::super::Game,
        scene: &mut SceneManager,
        origin: Vec3,
        scale: f32,
        guard: bool,
    ) -> Option<&'static str> {
        let dt = if game.health > 0. { game.sim_dt } else { 0. };
        self.time += dt;
        let p = &game.player;
        let mut damage = 0.;
        let mut message = None;
        let mut any = false;
        for (i, g) in self.guards.iter_mut().enumerate() {
            if !g.alive() {
                if let Some(pair) = game.health_bars.get(i) {
                    for &id in pair {
                        scene.set_object_position(id, HIDDEN);
                    }
                }
                scene.set_object_position(g.id, HIDDEN);
                scene.set_object_position(g.far, HIDDEN);
                continue;
            }
            any = true;
            let mut feet = Vec3::from_array(g.position);
            let delta = p.position - feet;
            let flat = delta.with_y(0.);
            let dist = flat.length();
            let forward = flat.normalize_or_zero();
            g.near = delta.length() < if g.near { 19. } else { 15. };
            g.flinch = (g.flinch - dt).max(0.);
            let previous = feet;
            let wind = if g.hunter { 0.52 } else { 0.76 };
            if g.swing < 0. {
                g.swing = (g.swing + dt).min(0.);
            }
            let visible =
                dist < if g.damage_taken > 0 {
                    18.
                } else if g.hunter {
                    9.5
                } else {
                    6.5
                } && delta.y.abs() < 2.2
                    && game
                        .world
                        .cast(feet + Vec3::Y, p.position + Vec3::Y)
                        .is_none();
            if g.swing > 0. {
                g.swing += dt;
                if g.swing >= wind {
                    g.swing = -1.24;
                    if visible && dist < 2.6 && delta.y.abs() < 1.25 {
                        if guard && p.forward().dot(-forward) > 0.3 {
                            message = Some("Vykryto");
                        } else {
                            damage += if g.hunter { 16. } else { 10. };
                            message = Some("Úder hlídky");
                        }
                    }
                }
            } else if visible && g.flinch <= 0. {
                if dist > MELEE {
                    // Ease into pursuit and brake into the existing melee range.
                    let cruise = rig::pace(g.hunter);
                    let acceleration = cruise / 0.16;
                    let approach = (2. * acceleration * (dist - MELEE + 0.03)).sqrt();
                    g.speed = (g.speed + acceleration * dt).min(cruise).min(approach);
                    let next = game
                        .world
                        .move_body(feet, forward * dt * g.speed, 1.9)
                        .position;
                    let step = game.world.move_body(next, Vec3::NEG_Y * 0.16, 1.9);
                    if step.grounded {
                        g.position = step.position.to_array();
                        feet = step.position;
                    }
                } else if g.swing == 0. {
                    g.swing = 0.001;
                }
            }
            if feet == previous && dt > 0. {
                g.speed = 0.;
            }
            if let Some(&pair) = game.health_bars.get(i) {
                let eye = p.head(1.7);
                let center = feet + Vec3::Y * 2.52;
                if game.health > 0.
                    && (g.near || g.damage_taken > 0)
                    && delta.length_squared() < REACH * REACH
                    && game.world.cast(eye, feet + Vec3::Y * 1.35).is_none()
                {
                    super::super::position_health_bar(
                        scene,
                        pair,
                        eye,
                        center,
                        1.16,
                        g.hp() as f32 / g.max_hp() as f32,
                    );
                } else {
                    for id in pair {
                        scene.set_object_position(id, HIDDEN);
                    }
                }
            }
            let (id, hide) = if g.near { (g.id, g.far) } else { (g.far, g.id) };
            scene.set_object_position(hide, HIDDEN);
            let (yaw, mut motion) =
                g.stride
                    .step(&game.world, previous, feet, p.position, dt, g.hunter);
            motion.time = self.time + i as f32 * 1.73;
            motion.recoil = (std::f32::consts::PI * (g.flinch / 0.26).powi(2)).sin();
            motion.strike(
                if g.swing < 0. {
                    wind + 1.24 + g.swing
                } else {
                    g.swing
                },
                wind,
            );
            if g.flinch > 0. {
                let fade = rig::smooth((g.flinch - 0.085) / 0.175);
                [motion.wind, motion.hit] = g.interrupted.map(|v| v * fade);
            }
            g.attack_pose = [motion.wind, motion.hit];
            scene.set_object_transform(id, feet, Vec3::Y * yaw, Vec3::ONE);
            rig::pose(scene, id, &motion);
            if (feet - previous).with_y(0.).length() > 0.0001 {
                g.stride.remember(scene, id, feet, yaw);
            }
        }
        if damage > 0. {
            game.damage(damage);
        }
        if !any && !self.landed {
            self.flight += dt;
            if self.flight >= LEAP {
                self.landed = true;
                std::mem::swap(&mut game.world, self.alternate.as_mut().unwrap());
                let p = &mut game.player;
                if !game.world.clear(p.position, 1.7) {
                    let out = origin + Vec3::Z * (scale * 0.87 + 2.);
                    if !p.teleport(&game.world, out) {
                        p.teleport(&game.world, super::PRACTICE_SPAWN);
                    }
                }
                message = Some("Dopad · přeskoč vlnu!");
            }
        }
        message
    }
    #[allow(clippy::too_many_arguments)]
    pub fn render(
        &mut self,
        scene: &mut SceneManager,
        player: Vec3,
        id: u32,
        origin: Vec3,
        scale: f32,
        tilt: f32,
        clock: f32,
        dead: bool,
    ) {
        let throne = Vec3::from_array(self.throne);
        let anticipation = 0.56;
        let t = ((self.flight - anticipation) / (LEAP - anticipation)).clamp(0., 1.);
        let at = throne.lerp(origin, t) + Vec3::Y * (4. * t * (1. - t) * scale * 3.4);
        let watching = self.flight < anticipation;
        self.near = !watching && player.distance(at) < scale * if self.near { 11. } else { 9. };
        let shown = if watching {
            self.seated
        } else if self.near {
            id
        } else {
            self.far
        };
        let look = player - throne;
        let mut motion = rig::Motion {
            time: self.time + clock,
            giant: true,
            seated: watching,
            ..Default::default()
        };
        let rotation = if watching {
            motion.look =
                look.x.atan2(look.z.max(1.)).clamp(-0.49, 0.49) * (1. - self.flight / anticipation);
            motion.rise = rig::smooth(self.flight / anticipation);
            Vec3::ZERO
        } else if self.landed {
            motion.strike(clock, super::WINDUP);
            Vec3::X * tilt
        } else {
            motion.leap = (t * std::f32::consts::PI).sin();
            motion.strike(super::WINDUP * t, super::WINDUP);
            Vec3::X * (0.14 * motion.leap)
        };
        for model in [self.seated, self.far, id] {
            if model == shown && !dead {
                scene.set_object_transform(
                    model,
                    if watching { throne } else { at },
                    rotation,
                    Vec3::splat(scale),
                );
                rig::pose(scene, model, &motion);
            } else {
                scene.set_object_position(model, HIDDEN);
            }
        }
    }
    pub fn defeat(&mut self, world: &mut World) {
        std::mem::swap(world, self.alternate.as_mut().unwrap());
    }
}

fn guard_entry(feet: Vec3, from: Vec3, delta: Vec3, limit: f32) -> Option<f32> {
    let start = from - feet;
    let horizontal = delta.with_y(0.);
    let offset = start.with_y(0.);
    let a = horizontal.length_squared();
    let c = offset.length_squared() - 0.52 * 0.52;
    let mut enter: f32 = 0.;
    let mut exit = limit;
    if a > 1e-8 {
        let b = horizontal.dot(offset);
        let discriminant = b * b - a * c;
        if discriminant < 0. {
            return None;
        }
        let root = discriminant.sqrt();
        enter = enter.max((-b - root) / a);
        exit = exit.min((-b + root) / a);
    } else if c > 0. {
        return None;
    }
    if delta.y.abs() > 1e-6 {
        let bottom = (0.03 - start.y) / delta.y;
        let top = (2.05 - start.y) / delta.y;
        enter = enter.max(bottom.min(top));
        exit = exit.min(bottom.max(top));
    } else if !(0.03..=2.05).contains(&start.y) {
        return None;
    }
    (enter <= exit).then_some(enter)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(any(target_arch = "wasm32", feature = "native-render"))]
    #[test]
    fn rim_patrol_xr_sweep_damages_one_guard_and_respects_cover() {
        let mut skills = super::super::SkillState::default();
        let mut patrol: Patrol = serde_json::from_value(json!({
            "throne":[0,8,-54],"seated":1,"far":2,
            "guards":[{"id":3,"far":4,"position":[0,0,0],"hunter":false}]
        }))
        .unwrap();
        let world = World::new(vec![]).unwrap();
        let wall = World::new(vec![warden_body(Vec3::new(0.7, 0.75, 0.), 0.1)]).unwrap();
        let sweep = [
            Vec3::new(1.05, 1., 0.),
            Vec3::new(0.3, 1., 0.05),
            Vec3::new(0.2, 1., 0.),
        ];
        skills.activate(
            super::super::SkillButton::A,
            crate::rim_game::loadout::Skill::NextHit { bonus: 20 },
        );
        assert_eq!(patrol.attack_xr(&wall, sweep, &mut skills), ("", false));
        assert_eq!(
            patrol.attack_xr(&world, sweep.map(|p| p + Vec3::Y * 2.), &mut skills),
            ("", false)
        );
        assert_eq!(patrol.guards[0].hp(), 80);
        assert!(skills.charged());
        assert_eq!(
            patrol.attack_xr(&world, sweep, &mut skills),
            ("Zásah", false)
        );
        assert!(!skills.charged());
        assert_eq!(patrol.guards[0].hp(), 20);
        let tip_crossing = [
            Vec3::new(1., 1., 0.15),
            Vec3::new(0.5, 1., -0.15),
            Vec3::new(0.5, 1., 0.15),
        ];
        assert_eq!(
            patrol.attack_xr(&world, tip_crossing, &mut skills),
            ("Hlídka padla", true)
        );
        assert_eq!(patrol.attack_xr(&world, sweep, &mut skills), ("", false));
    }

    #[test]
    fn rim_patrol_cover_follows_the_pistol_ray() {
        let mut patrol: Patrol = serde_json::from_value(json!({
            "throne":[0,8,-54],"seated":1,"far":2,
            "guards":[{"id":3,"far":4,"position":[0,0,-10],"hunter":false}]
        }))
        .unwrap();
        let player = Player::new(Vec3::ZERO);
        let wall = |bottom: f32, top: f32| {
            World::new(vec![serde_json::from_value(json!({
                "bounds":{"minX":-2,"maxX":2,"minY":bottom,"maxY":top,"minZ":-6,"maxZ":-5},
                "planes":[{"x":1,"y":0,"z":0,"d":2},{"x":-1,"y":0,"z":0,"d":2},
                  {"x":0,"y":1,"z":0,"d":top},{"x":0,"y":-1,"z":0,"d":-bottom},
                  {"x":0,"y":0,"z":1,"d":-5},{"x":0,"y":0,"z":-1,"d":6}]
            }))
            .unwrap()])
            .unwrap()
        };
        assert_eq!(patrol.attack(&player, &wall(1.6, 2.), true).0, "Vedle");
        assert_eq!(patrol.guards[0].hp(), 80);
        assert_eq!(patrol.attack(&player, &wall(0., 1.5), true).0, "Zásah");
        assert_eq!(patrol.guards[0].hp(), 55);
        assert_eq!(
            patrol.state(&player, &wall(0., 1.58), true)["focus"]["hp"],
            55
        );
    }

    #[test]
    fn rim_patrol_hud_and_shot_select_the_same_foreground_guard() {
        let mut patrol: Patrol = serde_json::from_value(json!({
            "throne":[0,8,-54],"seated":1,"far":2,
            "guards":[{"id":3,"far":4,"position":[0,0,-12],"hunter":false},
                {"id":5,"far":6,"position":[0.32,0,-5],"hunter":true}]
        }))
        .unwrap();
        let player = Player::new(Vec3::ZERO);
        let world = World::new(vec![]).unwrap();
        assert_eq!(patrol.state(&player, &world, true)["focus"]["id"], 5);
        patrol.attack(&player, &world, true);
        assert_eq!(patrol.guards[0].hp(), 80);
        assert_eq!(patrol.guards[1].hp(), 95);
        assert_eq!(patrol.state(&player, &world, true)["focus"]["hp"], 95);
    }
}
