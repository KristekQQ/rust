//! Authored points are suggestions. The first face in the same static BVH
//! that blocks movement is the only permitted point of attachment.
use super::*;

#[derive(Deserialize)]
pub(super) struct Scenery {
    #[serde(default)]
    pub(super) blocks: Vec<destruction::Binding>,
    shapes: Vec<Shape>,
    anchors: Vec<[f32; 3]>,
}

pub(super) fn bind(data: Option<Scenery>, radius: f32) -> Result<(World, Vec<Vec3>), String> {
    let Some(s) = data else {
        return Ok((floor(radius + 1.)?, Vec::new()));
    };
    if s.shapes.is_empty()
        || s.anchors.is_empty()
        || s.anchors.len() > 512
        || s.anchors.iter().flatten().any(|v| !v.is_finite())
    {
        return Err("Invalid arena geometry or grapple targets".into());
    }
    let world = World::new(s.shapes)?;
    Ok((world, s.anchors.into_iter().map(Vec3::from_array).collect()))
}

impl Fighter {
    pub(super) fn clear_masonry(&mut self, scene: &mut SceneManager, world: &World, now: f32) {
        let feet = world.course_clearance(self.player.position, 0.6);
        let shift = feet - self.player.position;
        if shift == Vec3::ZERO {
            return;
        }
        // Move both previous sword segments before recording the sweep.
        // Depenetration must not count as an attack or an impulse.
        self.player.position = feet;
        for (grip, tip) in &mut self.blades {
            *grip += shift;
            *tip += shift;
        }
        self.body.shift(scene, feet, self.blades);
        if shift.length_squared() > 0.01 {
            self.think = now;
        }
    }

    pub(super) fn bank_shot(
        &self,
        b: &Boss,
        g: &Anatomy,
        world: &World,
        anchors: &[Vec3],
        gear: &Loadout,
        now: f32,
    ) -> Option<dash::FloorDash> {
        if anchors.is_empty()
            || !self.hook_cd.is_finite()
            || self.hold > 0.
            || self.coast
            || self.stagger > 0.
            || self.dodge > 0.
            || self.swing.is_some()
            || self.pass.is_some()
            || now < self.masonry_at
            || !self.player.grounded()
            || self.player.position.y > 1.
        {
            return None;
        }
        let p = self.player.position;
        let to = flat(b.pos - p);
        let distance = to.length();
        let threat = b.danger().filter(|&t| t < 0.9);
        if distance < 1.7 || distance < 3.4 && threat.is_none() && self.failed_side.is_none() {
            return None;
        }
        let forward = to / distance;
        let side = Vec3::Y.cross(forward);
        let mut best = None;
        let mut score = f32::NEG_INFINITY;
        for &aim in anchors {
            let hand = usize::from((aim - p).dot(Quat::from_rotation_y(self.yaw) * Vec3::X) > 0.);
            let hand = if self.free_wrist(hand) {
                hand
            } else {
                1 - hand
            };
            if !self.free_wrist(hand) {
                continue;
            }
            let grip = self.blades[hand].0;
            let ray = aim - grip;
            if ray.length_squared() > 15.5 * 15.5 {
                continue;
            }
            let Some(hit) = world.cast(grip, aim) else {
                continue;
            };
            let target = hit.point;
            let cable = target - grip;
            let length = cable.length();
            if !(3.1..=15.4).contains(&length)
                || hit.normal.y.abs() > 0.74
                || cable.y < 1.85
                || !g.clear_chest(grip, target, 0.16)
                || self
                    .armor
                    .intersect(&g.armor_frames, grip, target)
                    .is_some()
            {
                continue;
            }
            let eta = length / gear.hooks.shot_mps;
            let lateral = flat(cable).normalize_or_zero().dot(side);
            let dir = cable / length;
            // Do not bank into an imminent strike or catapult straight at a corner.
            if threat.is_some_and(|t| t < eta + 0.17) || lateral.abs() < 0.29 {
                continue;
            }
            let launch = p + dir * (length * 0.42).min(3.2);
            let approach = flat(launch - b.pos).length();
            if approach < 2.
                || approach > distance + 1.45
                || !world.clear(launch, 0.6)
                || world.cast(launch + Vec3::Y * 0.28, g.hip).is_some()
            {
                continue;
            }
            let s = 1.35 * dir.dot(forward) + 1.1 * lateral.abs() + 0.38 * lateral * self.side
                - 0.24 * (approach - 4.3).abs()
                - 2.8 * (dir.y - 0.62).abs()
                - 0.62 * eta;
            if s > score {
                score = s;
                best = Some(dash::FloorDash {
                    hand,
                    target,
                    fired: now,
                    latched: None,
                    sliding: false,
                    velocity: flat(self.velocity).clamp_length_max(2.4),
                });
            }
        }
        best
    }

    pub(super) fn wall_step(
        &mut self,
        scene: &mut SceneManager,
        g: &Anatomy,
        world: &World,
        gear: &Loadout,
        now: f32,
        stats: &mut Stats,
    ) {
        let mut d = self.dash.unwrap();
        let i = d.hand;
        let before = self.player.position;
        let grip = self.blades[i].0;
        let mut release = self.stagger > 0.
            || now - d.fired > 1.55
            || world
                .cast(
                    grip,
                    d.target + (d.target - grip).normalize_or_zero() * 0.03,
                )
                .is_none_or(|h| h.point.distance(d.target) > 0.04)
            || !g.clear_chest(grip, d.target, 0.04);
        if let Some(tip) = self.outbound[i] {
            let next = tip + (d.target - tip).clamp_length_max(H * gear.hooks.shot_mps);
            self.outbound[i] = Some(next);
            if !release && next.distance_squared(d.target) < 1e-6 {
                self.outbound[i] = None;
                self.player.hooks[i] = Some(d.target);
                d.latched = Some(now);
                self.latched_at = now;
                self.hook_uses += 1;
                stats.uses += 1;
                stats.building_hooks += 1;
            }
        }
        let age = d.latched.map_or(0., |t| now - t);
        let pull = smooth(age / 0.17);
        if d.latched.is_some() {
            let line = d.target - grip;
            let along = line.normalize_or_zero();
            let bank = flat(g.hip - before).normalize_or_zero();
            d.velocity += (along * (26. + 27. * pull) + bank * 6. - Vec3::Y * 1.8) * H;
            d.velocity = d.velocity.clamp_length_max(10.6);
            // Pay out no slack: release before the predicted coast meets the
            // wall. Free the other wrist to transfer to the moving rig.
            release |= age > 0.40
                || line.length() < 1.6 + d.velocity.length() * 0.18
                || age > 0.18 && flat(g.hip - before).dot(d.velocity) < -1.;
        }
        let step = world.move_body(before, d.velocity * H, 0.6);
        if flat(step.position - g.hip).length() > 0.9 || step.position.y > 2. {
            self.player.position = step.position;
        } else {
            release = true;
        }
        self.velocity = (self.player.position - before) / H;
        let facing_dir = (d.target - grip).lerp(g.hip - grip, smooth(age / 0.39));
        self.yaw = turn(self.yaw, facing(facing_dir), 6.7 * H);
        self.player.yaw = self.yaw + PI;
        self.stride += flat(self.velocity).length() * 8. * H;
        self.blades = self.body.pose(
            scene,
            self.player.position,
            self.yaw,
            self.velocity,
            self.stride,
            self.player.hooks,
            self.outbound,
            d.latched.is_none(),
            pull,
            None,
            None,
            now,
            0.,
        );
        let wrist = self.blades[i].0;
        release |= age > H && wrist.distance(d.target) > self.paths[i].length + 0.001;
        if release {
            self.body.release = Some((now, self.player.hooks));
            self.player.hooks[i] = None;
            self.outbound[i] = None;
            self.dash = None;
            self.coast = d.latched.is_some();
            if self.coast {
                self.flight = self.velocity;
                self.player.carry_flight(self.velocity);
            }
            self.think = now + 0.035;
            self.hook_cd = self.think;
            self.paths[i].retract(wrist, gear.hooks.return_mps * H);
        } else {
            self.dash = Some(d);
            self.paths[i] =
                Route::straight(wrist, self.player.hooks[i].or(self.outbound[i]).unwrap());
        }
        self.paths[1 - i].retract(self.blades[1 - i].0, gear.hooks.return_mps * H);
    }
}

impl Duel {
    /// Lift the orbit over intervening roofs, using the same BVH as the hook.
    /// Anticipate both edges of the camera path so we rise before turning a corner.
    pub(super) fn clear_lens(&mut self, snap: bool) {
        if self.anchors.is_empty() {
            return;
        }
        let p = self.focused().player.position + Vec3::Y * 0.26;
        let hip = self.boss.pos + Vec3::Y * 2.4;
        let offset = Quat::from_rotation_y(self.camera_angle) * Vec3::Z;
        let distance = self.span * 1.35;
        let mut tilt = 0.245f32;
        while tilt < 1.16 {
            let at = self.focus + distance * (offset * tilt.cos() + Vec3::Y * tilt.sin());
            let side = Vec3::Y.cross(offset) * distance * 0.16;
            if [at, at - side, at + side].iter().all(|&eye| {
                self.world.cast(p, eye).is_none() && self.world.cast(hip, eye).is_none()
            }) {
                break;
            }
            tilt += 0.095;
        }
        let change = tilt - self.orbit_tilt;
        self.orbit_tilt += if snap {
            change
        } else {
            change.clamp(-0.88 * H, 3.9 * H)
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn geometry(scene: &mut SceneManager, json: &str) -> Scenery {
        let mut data: Scenery = serde_json::from_str(json).unwrap();
        let map: Value = serde_json::from_str(json).unwrap();
        for model in map["models"].as_array().unwrap() {
            let Some(hulls) = model["hulls"].as_array() else {
                continue;
            };
            let places = model["places"].as_array().unwrap();
            assert_eq!(hulls.len(), places.len());
            let folder = std::path::Path::new("examples/thalassa-attacks");
            let glb =
                std::fs::read(folder.join(format!("{}.glb", model["name"].as_str().unwrap())))
                    .unwrap();
            let atlas = std::fs::read(folder.join("city-guilds.png")).unwrap();
            let asset =
                std::sync::Arc::new(crate::gltf_loader::parse_model(&glb, &[], &[atlas]).unwrap());
            let pool = std::array::from_fn(|_| {
                let id = scene.add_model(asset.clone()).unwrap();
                scene.set_object_position(id, Vec3::new(0., -10000., 0.));
                id
            });
            for (p, h) in places.iter().zip(hulls) {
                let [x, _, z, _, sy, _]: [f32; 6] = serde_json::from_value(p.clone()).unwrap();
                let [first, count] = serde_json::from_value(h.clone()).unwrap();
                data.blocks.push(destruction::Binding {
                    id: scene.add_model(asset.clone()).unwrap(),
                    pool,
                    first,
                    count,
                    at: [x, sy, z],
                });
            }
        }
        data
    }

    #[test]
    fn masonry_approach_second_hit_keeps_all_four_active_roofs() {
        let mut scene = SceneManager::default();
        let mut data = super::super::tests::setup(&mut scene, "tachi", true, 17);
        let map = std::fs::read_to_string("examples/thalassa-attacks/city.json").unwrap();
        data.scenery = Some(geometry(&mut scene, &map));
        let mut d = Duel::bind(&mut scene, data).unwrap();
        d.district
            .as_mut()
            .unwrap()
            .test_saturated_followup(&mut scene, &mut d.world);
    }

    #[test]
    fn masonry_approach_breaks_only_contacted_house_and_releases_line() {
        let mut scene = SceneManager::default();
        let mut data = super::super::tests::setup(&mut scene, "tachi", true, 17);
        let map = std::fs::read_to_string("examples/thalassa-attacks/city.json").unwrap();
        data.scenery = Some(geometry(&mut scene, &map));
        let objects = scene.objects().len();
        let mut d = Duel::bind(&mut scene, data).unwrap();
        let from = Vec3::new(0., 2., 7.);
        let to = Vec3::new(8., 2., 7.);
        let far = Vec3::new(16., 2., 7.);
        let tip = d.world.cast(from, to).unwrap().point;
        let gate = Vec3::new(0., 2., 90.);
        let gate_tip = d.world.cast(Vec3::Y * 2., gate).unwrap().point;
        let mut player = Player::new(from);
        player.swing_course = true;
        player.hooks = [Some(tip), Some(gate_tip)];
        for i in 0..2 {
            player.set_winch(i, Some(12.));
        }
        let at = destruction::advance(
            &mut scene,
            &mut d.world,
            d.district.as_deref_mut(),
            flat(from),
            flat(to),
            1.,
            Some(&mut player),
        );
        assert_eq!(at, flat(to));
        assert_eq!(d.district.as_ref().unwrap().destroyed, 1);
        assert!(d.world.cast(from, to).is_none());
        assert!(d.world.cast(from, far).unwrap().point.x > 9.9);
        assert_eq!(player.hooks, [None, Some(gate_tip)]);
        assert_eq!(player.returning[0], Some(tip));
        assert!(d.world.cast(tip, tip - Vec3::Y * 3.).is_some());
        assert_eq!(d.world.cast(Vec3::Y * 2., gate).unwrap().point, gate_tip);
        let city = d.district.as_mut().unwrap();
        city.test_contacts(&mut scene, &mut d.world);
        for _ in 0..260 {
            city.tick(&mut scene, &mut d.world, None);
        }
        city.test_settled(&mut scene, &mut d.world);
        let p = tip + Vec3::Y * 0.7;
        assert_eq!(
            d.district
                .as_mut()
                .unwrap()
                .hazard(&d.world, 1, (p, p + Vec3::Y * 0.2), 0.1, None),
            0
        );
        d.reset(&mut scene);
        assert_eq!(d.world.cast(from, to).unwrap().point, tip);
        d.district
            .as_mut()
            .unwrap()
            .test_high_cut(&mut scene, &mut d.world);
        d.clear_city(&mut scene);
        assert_eq!(objects, scene.objects().len());
    }

    #[test]
    fn masonry_approach_settling_house_cannot_bury_hunters() {
        let mut scene = SceneManager::default();
        let mut data = super::super::tests::setup(&mut scene, "tachi", true, 17);
        let map = std::fs::read_to_string("examples/thalassa-attacks/city.json").unwrap();
        data.radius = 52.;
        data.scenery = Some(geometry(&mut scene, &map));
        let mut d = Duel::bind(&mut scene, data).unwrap();
        // City, seed 17, round 33. A hunter entered the cleared footprint
        // after the wall was cut but before the last fragments settled.
        let under = Vec3::new(6.725746, 0., -6.542951);
        assert!(!d.world.clear(under, 0.6));
        let from = under.with_z(-3.);
        destruction::advance(
            &mut scene,
            &mut d.world,
            d.district.as_deref_mut(),
            from,
            under,
            1.,
            None,
        );
        assert!(d.world.clear(under, 0.6));
        let mut tracked = Player::new(under);
        let city = d.district.as_mut().unwrap();
        for _ in 0..260 {
            city.tick(&mut scene, &mut d.world, Some(&mut tracked));
        }
        assert!(!d.world.clear(under, 0.6));
        d.fighter.player.position = under;
        let hp = (d.fighter.vitals.hp, d.boss.vitals.hp);
        d.tick(&mut scene);
        assert_eq!(hp, (d.fighter.vitals.hp, d.boss.vitals.hp));
        let exit = d.fighter.player.position;
        assert!(d.world.clear(exit, 0.6), "AI still buried at {exit:?}");
        assert!(
            d.world.clear(tracked.position, 1.7),
            "tracked body still buried"
        );
        assert!(exit.distance(under) < 2. && tracked.position.distance(under) < 2.);
        for _ in 0..90 {
            d.tick(&mut scene);
        }
        assert!(d.fighter.player.position.distance(exit) > 0.35);
    }

    #[test]
    fn masonry_approach_and_release() {
        for name in ["city", "cathedral"] {
            let path = format!("examples/thalassa-attacks/{name}.json");
            let json = std::fs::read_to_string(path).unwrap();
            let radius = serde_json::from_str::<Value>(&json).unwrap()["radius"]
                .as_f64()
                .unwrap() as f32;
            for (seed, chains) in [(17, true), (42, true), (117, true), (17, false)] {
                let mut scene = SceneManager::default();
                let mut data = super::super::tests::setup(&mut scene, "tachi", chains, seed);
                data.radius = radius;
                data.scenery = Some(geometry(&mut scene, &json));
                let mut d = Duel::bind(&mut scene, data).unwrap();
                let mut latched = 0;
                let mut peak = 0f32;
                let mut exit = false;
                let mut shot = false;
                let mut transfer = false;
                let mut wall_release = None;
                let mut peak_lift = 0f32;
                let mut max_pull = 0f32;
                let mut start = Vec3::ZERO;
                for _ in 0..(90 * 24) {
                    let before = d.fighter.dash;
                    d.tick(&mut scene);
                    let f = &d.fighter;
                    if let Some(line) = f.dash.filter(|l| l.is_wall()) {
                        let hand = line.hand;
                        if let Some(at) = line.latched {
                            if at == d.time {
                                assert!(shot && at - line.fired > 0.1);
                                latched += 1;
                                start = f.player.position;
                            }
                            let a = f.blades[hand].0;
                            let hit = d.world.cast(a, line.target.lerp(a, -0.02)).unwrap();
                            assert!(hit.point.distance(line.target) < 0.05);
                            assert_eq!(f.player.hooks[hand], Some(line.target));
                            max_pull = max_pull.max(start.distance(f.player.position));
                            peak_lift = peak_lift.max(f.player.position.y - start.y);
                        } else {
                            shot = true;
                            assert!(f.player.hooks[hand].is_none());
                        }
                    } else if let Some(prev) = before.filter(|d| d.is_wall() && d.latched.is_some())
                    {
                        exit = true;
                        wall_release = Some((d.time, prev.hand));
                        assert!(f.paths[prev.hand].length > 0.);
                    } else if let Some((at, h)) = wall_release {
                        transfer |= d.time - at < 1.2
                            && f.player.hooks[1 - h].is_some()
                            && f.dash.is_none();
                    }
                    peak = peak.max(f.player.position.y);
                    if d.over > 0. {
                        break;
                    }
                }
                let destroyed = d.district.as_ref().map_or(0, |c| c.destroyed);
                println!("scenery {name} seed {seed} destroyed {destroyed} chains {chains} latch {latched} pull {max_pull:.2} lift {peak_lift:.2} exit {exit} transfer {transfer} peak {peak:.1} hits {} weak {} boss_hits {} time {:.1}",d.stats.hero_hits,d.stats.weak_hits,d.stats.boss_hits,d.time);
                assert_eq!(destroyed > 0, name == "city");
                assert_eq!(latched, d.stats.building_hooks);
                if chains {
                    assert!(latched > 0 && exit && max_pull > 0.5 && peak_lift > 0.15);
                    assert!(d.stats.hero_hits + d.stats.boss_hits > 0);
                } else {
                    assert_eq!(latched, 0);
                    assert_eq!(d.stats.uses, 0);
                }
            }
        }
    }
}
