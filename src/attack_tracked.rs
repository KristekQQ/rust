//! Tracked VR adapter for the courtyard fight. The giant works in the same authored
//! units and fixed steps as the spectator duel. Only the player is replaced.
use super::*;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Recipe {
    #[serde(default)]
    weapon: Option<Weapon>,
    #[serde(default)]
    blocks: Vec<destruction::Binding>,
    radius: Option<f32>,
    weapon_model: Option<u32>,
    seal: u32,
    moves: Vec<MoveDef>,
    pub(crate) hp: u32,
}
impl Recipe {
    pub(crate) fn ids(&self) -> impl Iterator<Item = u32> {
        self.weapon_model.into_iter().chain([self.seal])
    }
}

pub(crate) struct Opponent {
    boss: Boss,
    district: Option<Box<destruction::District>>,
    armor: Armor,
    g: Anatomy,
    anchors: [Option<Cast>; 2],
    seal: Effects,
    pulse: u32,
    scale: f32,
    radius: Option<f32>,
    spawn: Vec3,
    last: Vec3,
    engaged: bool,
    elapsed: f32,
    remainder: f32,
    death: f32,
    seed: u32,
}

impl Opponent {
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn bind(
        scene: &mut SceneManager,
        recipe: &mut Recipe,
        world: &World,
        actor: u32,
        pulse: u32,
        scale: f32,
        origin: Vec3,
        spawn: Vec3,
    ) -> Result<Box<Self>, String> {
        if recipe.moves.is_empty() || recipe.hp == 0 {
            return Err("Empty courtyard encounter".into());
        }
        let armor = Armor::bind(scene, actor)?;
        let actions = Action::bind(
            scene,
            actor,
            recipe.weapon.unwrap_or(Weapon::Sword),
            recipe.weapon_model,
            std::mem::take(&mut recipe.moves),
            &[
                actor,
                recipe.weapon_model.unwrap_or(actor),
                recipe.seal,
                pulse,
            ],
        )?;
        let mut boss = Boss::new(actions, &armor, spawn / scale, recipe.hp, true);
        boss.pos = origin / scale;
        boss.yaw = facing(spawn - origin);
        boss.counter_ready = 5.2;
        boss.advance_footwork();
        let g = boss.geom(boss.key(0., 0.));
        let mut this = Box::new(Self {
            boss,
            district: None,
            g,
            armor,
            anchors: [None; 2],
            seal: Effects::new(scene, recipe.seal)?,
            pulse,
            scale,
            radius: recipe.radius,
            spawn,
            last: spawn,
            engaged: false,
            elapsed: 0.,
            remainder: 0.,
            death: 0.,
            seed: 17,
        });
        this.draw(scene)?;
        this.district =
            destruction::District::bind(scene, world, std::mem::take(&mut recipe.blocks), scale)?;
        Ok(this)
    }

    pub(crate) fn last_city_cut(&self) -> Option<[f32; 3]> {
        self.district.as_ref()?.blade_cut.map(|p| p.to_array())
    }

    pub(crate) fn destroyed_blocks(&self) -> u32 {
        self.district.as_ref().map_or(0, |c| c.destroyed)
    }

    pub(crate) fn clear(&mut self, scene: &mut SceneManager) {
        if let Some(mut city) = self.district.take() {
            city.clear(scene);
        }
        for a in &self.boss.actions {
            if let Some(fx) = &a.pose.effects {
                scene.set_object_position(fx.id, BELOW);
            }
        }
    }

    pub(crate) fn holding(&self) -> bool {
        matches!(self.boss.phase, Phase::Throw(grab) if grab.holding(self.boss.time))
    }

    // Only a fired shot owns a skin attachment. Aiming somewhere else while
    // squeezing must never slide the previous anchor along the surface.
    pub(crate) fn aim(
        &mut self,
        hand: usize,
        from: Vec3,
        direction: Vec3,
        scenery: Option<Vec3>,
        fired: bool,
    ) -> Option<Vec3> {
        if self.boss.vitals.hp == 0 {
            return scenery;
        }
        let end = scenery.unwrap_or(from + direction * 225.);
        let hit = self
            .armor
            .intersect(&self.g.armor_frames, from / self.scale, end / self.scale);
        if fired {
            self.anchors[hand] = hit;
        }
        hit.map(|c| c.contact(&self.g.armor_frames) * self.scale)
            .or(scenery)
    }
    pub(crate) fn obstructed(&mut self, hand: usize) {
        self.anchors[hand] = None;
    }
    pub(crate) fn attached(&self, hand: usize) -> bool {
        self.anchors[hand].is_some()
    }

    pub(crate) fn strike(&self, sweep: [Vec3; 3]) -> Option<(Vec3, bool)> {
        let [base, last, tip] = sweep.map(|p| p / self.scale);
        let g = &self.g;
        if self.boss.blocks_blade(g, (base, tip), (last, tip))
            || self.boss.guarding() && self.boss.guard(g).contains(base)
        {
            return None;
        }
        if g.strike((base, tip)) == Some(true) || g.strike((last, tip)) == Some(true) {
            return Some((g.weak * self.scale, true));
        }
        self.armor
            .edge(&g.armor_frames, base, tip)
            .or_else(|| self.armor.edge(&g.armor_frames, last, tip))
            .map(|(_, p)| (p * self.scale, false))
    }

    pub(crate) fn hit(&mut self, hp: u32, point: Vec3, critical: bool) {
        let b = &mut self.boss;
        let local = Quat::from_rotation_y(-b.yaw) * (point / self.scale - b.pos);
        b.blow = Some(Blow {
            at: self.elapsed,
            side: local.x.signum(),
            forward: local.z.signum(),
            strength: if critical { 1. } else { 0.52 },
        });
        b.vitals.hp = hp;
        self.engaged = true;
        if hp == 0 {
            self.anchors = [None; 2];
        }
    }

    pub(crate) fn transform(&self) -> (Vec3, f32) {
        (self.boss.pos * self.scale, self.boss.yaw)
    }

    pub(crate) fn update(
        &mut self,
        scene: &mut SceneManager,
        world: &mut World,
        p: &mut Player,
        head: Vec3,
        dt: f32,
        guarding: bool,
    ) -> u32 {
        let h = (head - p.position).y.clamp(0.65, 2.4);
        let velocity = (p.position - self.last) / (self.scale * dt.max(0.001));
        self.engaged |= p.position.distance_squared(self.spawn) > 0.65 * 0.65
            || p.hooks.iter().any(Option::is_some);
        let mut damage = 0;
        self.remainder += dt.clamp(0., 0.10);
        while self.remainder >= H {
            self.remainder -= H;
            self.elapsed += H;
            if let Some(city) = &mut self.district {
                city.tick(scene, world, Some(p));
            }
            if self.boss.vitals.hp == 0 {
                self.death += H;
                continue;
            }
            if !self.engaged {
                continue;
            }
            let now = self.elapsed;
            let b = &mut self.boss;
            let body_at = |position: Vec3| {
                let feet = position / self.scale;
                let chest = feet + Vec3::Y * (0.6 * h / self.scale);
                let torso = (
                    feet + Vec3::Y * (0.18 / self.scale),
                    feet + Vec3::Y * ((h - 0.12) / self.scale),
                );
                (feet, chest, torso)
            };
            let (feet, chest, torso) = body_at(p.position);
            let observation = (now >= b.think).then(|| {
                let tether = (0..2).find_map(|i| {
                    let end = p.hooks[i].filter(|_| self.anchors[i].is_some())? / self.scale;
                    Some((end, (chest - end).clamp_length_max(2.4)))
                });
                Sighting {
                    position: feet,
                    velocity,
                    tether,
                }
            });
            if b.can_counter(now) {
                if let Some(grab) = Throw::aimed(&self.g, 0, chest) {
                    b.begin_counter(grab, false, now, &mut self.seed);
                }
            }
            if let Some(city) = &mut self.district {
                let debris = city.hazard(
                    world,
                    1,
                    (torso.0 * self.scale, torso.1 * self.scale),
                    0.19,
                    None,
                );
                damage += debris;
            }
            let old = (b.pos, b.yaw);
            b.advance_observed(
                scene,
                observation,
                self.radius.unwrap_or(15.7),
                now,
                &mut self.seed,
            );
            if self.radius.is_some() {
                b.pos = destruction::advance(
                    scene,
                    world,
                    self.district.as_deref_mut(),
                    old.0,
                    b.pos,
                    self.scale,
                    Some(p),
                );
                b.velocity = (b.pos - old.0) / H;
            }
            let orient = Quat::from_rotation_y(b.yaw);
            // Keep the locomotion guard out of the tracked head. Hook rays
            // and blade sweeps use the actual posed boss triangles.
            world.pose_target(b.pos * self.scale, orient, 0.78 * self.scale);
            if !world.clear(p.position, h) {
                (b.pos, b.yaw) = old;
                world.pose_target(
                    b.pos * self.scale,
                    Quat::from_rotation_y(b.yaw),
                    0.78 * self.scale,
                );
            }
            b.advance_footwork();
            self.g = b.geom(b.key(now, 0.));
            let g = &self.g;
            if let Some(city) = &mut self.district {
                city.strike(scene, world, b, g, Some(p));
            }
            // Pool pressure can settle another house during advance or strike.
            // Query hands and weapons against the corrected body in this tick.
            let (feet, chest, torso) = body_at(p.position);
            let touches = |edge, r| segment_gap(torso, edge) < r + 0.19 / self.scale;
            if let Phase::Throw(ref mut grip) = b.phase {
                let t = b.time;
                let (palm, r) = Throw::palm(g);
                if grip.kind != Counter::Cover && grip.active(t) && touches(palm, r) {
                    if grip.kind == Counter::Throw {
                        grip.caught = Some((t, chest - palm.0));
                    } else {
                        grip.shoved = true;
                        let away = flat(feet - g.hip).normalize_or(g.rear);
                        p.carry_flight(away * 9.6 + Vec3::Y * 0.6);
                        damage += hand::SHOVE_DAMAGE;
                    }
                    for i in 0..2 {
                        p.release_hook(i, None);
                    }
                    p.reset_xr_hand_motion();
                    self.anchors = [None; 2];
                }
                if grip.holding(t - H) {
                    let goal = grip.grip_point(g, t) * self.scale - Vec3::Y * (0.6 * h);
                    let moved = world.move_body(p.position, goal - p.position, h);
                    p.position = moved.position;
                    p.carry_flight(Vec3::ZERO);
                    if !grip.holding(t) {
                        p.carry_flight(Throw::launch(p.position, b.pos, b.yaw, self.scale));
                        p.reset_xr_hand_motion();
                    }
                } else if grip.caught() && !grip.landed && p.grounded() {
                    grip.landed = true;
                    damage += hand::DAMAGE;
                }
            } else {
                let contact = b.contact_damage(g, feet, 1, touches);
                if !guarding
                    || flat(p.forward())
                        .normalize_or_zero()
                        .dot(flat(b.pos - feet).normalize_or_zero())
                        <= 0.32
                {
                    damage += contact;
                }
            }
        }
        for i in 0..2 {
            if let Some(anchor) = self.anchors[i].as_ref() {
                let end = anchor.contact(&self.g.armor_frames) * self.scale;
                if let Some(at) = p.hooks[i].as_mut() {
                    *at = end;
                } else if let Some((_, target)) = p.xr_outbound[i].as_mut() {
                    *target = end;
                } else {
                    self.anchors[i] = None;
                }
            }
        }
        // The next observation must not mistake a correction for locomotion.
        self.last = p.position;
        damage
    }

    pub(crate) fn draw(&mut self, scene: &mut SceneManager) -> Result<(), String> {
        let b = &mut self.boss;
        let live = b.vitals.hp > 0;
        let key = b.key(self.elapsed, smooth(self.death / 1.12));
        self.g = b.geom(key);
        let a = &mut b.actions[b.index].pose;
        let t = if b.phase == Phase::Strike { b.time } else { 0. };
        let marker = flat(b.target) + Vec3::Y * 0.07;
        if let Some(fx) = a.effects.as_mut() {
            fx.target = Some(Quat::from_rotation_y(-b.yaw) * (marker - b.pos) / 3.36);
        }
        scene.set_object_transform(
            a.actor,
            b.pos * self.scale,
            Vec3::Y * b.yaw,
            Vec3::splat(b.scale * self.scale),
        );
        a.sample_pose(
            scene,
            t,
            key,
            live && b.phase == Phase::Strike,
            self.elapsed,
            false,
        )?;
        self.seal.seal(
            scene,
            self.g.weak,
            self.g.rear,
            self.elapsed,
            [None; 2],
            if live { 1. } else { 0. },
        );
        scene.set_object_scale(self.seal.id, Vec3::splat(self.scale));
        if live && b.phase == Phase::Stomp && b.time < 1.15 {
            let r = if b.time < 0.77 {
                2.51
            } else {
                0.46 + 2.14 * smooth((b.time - 0.77) / 0.38)
            };
            scene.set_object_transform(
                self.pulse,
                marker * self.scale,
                Vec3::ZERO,
                Vec3::new(r, 0.3, r) * self.scale,
            );
        } else {
            scene.set_object_position(self.pulse, BELOW);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::attack::tests::load;
    #[test]
    fn porcelain_tracked_seal_grip_and_guarded_throw() {
        let mut scene = SceneManager::default();
        let data = super::super::tests::setup(&mut scene, "sword", true, 17);
        let actor = load(&mut scene, "thalassa-attacks/porcelain");
        let mut recipe = Recipe {
            weapon: Some(Weapon::Sword),
            radius: None,
            blocks: Vec::new(),
            weapon_model: Some(load(&mut scene, "thalassa-attacks/court-sword")),
            seal: data.seal,
            hp: data.boss_hp,
            moves: data.moves,
        };
        let spawn = Vec3::new(-1.6, 0., 15.);
        let mut o = Opponent::bind(
            &mut scene,
            &mut recipe,
            &super::super::floor(60.).unwrap(),
            actor,
            data.pulse,
            4.,
            Vec3::new(-1.6, 0., -11.6),
            spawn,
        )
        .unwrap();
        assert_eq!(o.boss.actions.len(), 8);
        let mut world = super::super::floor(60.).unwrap();
        let rear = o.g.rear;
        let seal = o.g.weak * 4.;
        assert_eq!(
            o.strike([seal + rear * 1.6, seal + rear * 1.8, seal])
                .unwrap()
                .1,
            true
        );
        assert!(o
            .strike([seal - rear * 2., seal - rear * 2., seal])
            .is_none_or(|(_, critical)| !critical));
        let mut p = Player::new(seal + rear * 1.92 - Vec3::Y * 0.99);
        p.swing_course = true;
        p.hooks = [Some(seal); 2];
        o.boss.time = 0.4;
        o.boss.counter_ready = 0.;
        let mut held = 0;
        let mut hits = vec![];
        let mut launched = false;
        for _ in 0..199 {
            if launched {
                p.step(&world, H, [0.; 2], false, false, false, 1.65, None);
            }
            let head = p.position + Vec3::Y * 1.65;
            let dmg = o.update(&mut scene, &mut world, &mut p, head, H, true);
            if o.holding() {
                held += 1;
                assert_eq!(p.hooks, [None; 2]);
                assert_eq!(dmg, 0);
            }
            if held > 0 && !o.holding() && !launched {
                assert!(p.flight_speed() > 10.);
                launched = true;
            }
            if dmg > 0 {
                assert!(launched && p.grounded());
                let (origin, yaw) = o.transform();
                assert!((p.position - origin).dot(Quat::from_rotation_y(yaw) * Vec3::Z) > 0.);
                hits.push(dmg);
            }
        }
        assert!(held > 20, "the palm must carry the tracked torso");
        assert_eq!(hits, [34]);
    }
}
