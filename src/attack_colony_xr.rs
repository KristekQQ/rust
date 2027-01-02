//! OpenXR is another source of real positions, not another simulated hunter.
//! Colony time and poses use authored metres. Only the boundary uses XR metres.
use super::*;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Recipe {
    pub(crate) hp: u32,
    guards: Vec<u32>,
    nurses: Vec<u32>,
    links: Vec<u32>,
    pool: u32,
    nurse_heal: NurseHeal,
}
impl Recipe {
    pub(crate) fn ids(&self) -> impl Iterator<Item = u32> + '_ {
        self.guards
            .iter()
            .chain(&self.nurses)
            .chain(&self.links)
            .copied()
            .chain([self.pool])
    }
}
struct Human {
    pose: TargetPose,
    last_hurt: f32,
    guarding: Option<Vec3>,
}
impl Quarry for Human {
    fn observed(&self) -> TargetPose {
        self.pose
    }
    fn hurt(&mut self, now: f32, amount: u32, source: Vec3) {
        if now - self.last_hurt < 0.61
            || self.guarding.is_some_and(|forward| {
                forward.dot(flat(source - self.pose.pos).normalize_or_zero()) > 0.32
            })
        {
            return;
        }
        self.pose.hp = self.pose.hp.saturating_sub(amount);
        self.last_hurt = now;
    }
}

#[derive(Clone, Copy)]
struct Grip {
    part: usize,
    local: Vec3,
}
fn hulls(p: Pose) -> [Shell; 3] {
    [
        p.shell(true),
        p.shell(false),
        Shell {
            center: p.thorax,
            rotation: Quat::from_rotation_y(p.yaw),
            radii: Vec3::new(0.94, 0.84, 1.22),
        },
    ]
}
fn local(shell: Shell, point: Vec3) -> Vec3 {
    (shell.rotation.inverse() * (point - shell.center)) / shell.radii
}
fn contact(shell: Shell, unit: Vec3) -> Vec3 {
    shell.center + shell.rotation * (unit * shell.radii)
}
// Segment / posed ellipsoid, parameterized in the same fraction as the map BVH.
// A ray ending on a column cannot grab through it.
fn first(shell: Shell, a: Vec3, b: Vec3) -> Option<f32> {
    let p = local(shell, a);
    let d = local(shell, b) - p;
    let c = p.length_squared() - 1.;
    if c <= 0. {
        return Some(0.);
    }
    let aa = d.length_squared();
    let bb = d.dot(p);
    let disc = bb * bb - aa * c;
    if aa < 1e-10 || disc < 0. || bb >= 0. {
        return None;
    }
    let u = c / (-bb + disc.sqrt());
    (0.0..=1.0).contains(&u).then_some(u)
}
pub(crate) struct Encounter {
    field: Field,
    queen: Queen,
    human: Human,
    scale: f32,
    pool: u32,
    pulse: u32,
    anchors: [Option<Grip>; 2],
    spawn: Vec3,
    engaged: bool,
    remainder: f32,
    death: f32,
    repelled_until: f32,
}
impl Encounter {
    pub(crate) fn bind(
        scene: &mut SceneManager,
        r: &Recipe,
        actor: u32,
        pulse: u32,
        scale: f32,
        spawn: Vec3,
    ) -> Result<Box<Self>, String> {
        if r.hp == 0
            || r.guards.is_empty()
            || r.guards.len() > 32
            || r.nurses.is_empty()
            || r.nurses.len() > 12
            || r.nurses.len() != r.links.len()
        {
            return Err("Invalid tracked colony roster".into());
        }
        let count = |id: &u32| scene.model(*id).map(|m| m.asset.nodes.len());
        if r.links.iter().any(|id| count(id) != Some(2))
            || r.guards
                .iter()
                .chain(&r.nurses)
                .any(|id| count(id) != Some(4))
        {
            return Err("Invalid tracked ant rig".into());
        }
        r.nurse_heal.validate()?;
        let mut queen = Queen::bind(scene, actor)?;
        let pose = Pose::at(0., 0.);
        queen.step_feet(pose, 0., Vec3::ZERO, 0.);
        let mut seed = 17;
        let workers = r
            .guards
            .iter()
            .copied()
            .enumerate()
            .map(|(i, id)| Worker::new(id, None, i))
            .chain(
                r.nurses
                    .iter()
                    .copied()
                    .zip(r.links.iter().copied())
                    .enumerate()
                    .map(|(i, (id, link))| Worker::new(id, Some(link), i)),
            )
            .map(|mut w| {
                w.reset(&mut seed, pose, if w.link.is_some() { 18 } else { 14 });
                w
            })
            .collect();
        let field = Field {
            t: 0.,
            pose,
            defense: Defense::default(),
            hp: r.hp,
            max_hp: r.hp,
            guard_max_hp: 14,
            nurse_max_hp: 18,
            healed: 0,
            nurse_heal: r.nurse_heal,
            next_channel: 0.,
            last_heal: -10.,
            burst: 0,
            mark: Vec3::ZERO,
            workers,
        };
        let human = Human {
            pose: TargetPose {
                slot: 0,
                pos: spawn / scale,
                vel: Vec3::ZERO,
                perch: None,
                last_weak: -10.,
                hp: 100,
            },
            last_hurt: -10.,
            guarding: None,
        };
        let mut this = Box::new(Self {
            field,
            queen,
            human,
            scale,
            spawn,
            pool: r.pool,
            pulse,
            anchors: [None; 2],
            engaged: false,
            remainder: 0.,
            death: 0.,
            repelled_until: 0.,
        });
        this.draw(scene);
        Ok(this)
    }
    pub(crate) fn hp(&self) -> u32 {
        self.field.hp
    }
    pub(crate) fn attached(&self, hand: usize) -> bool {
        self.anchors[hand].is_some()
    }
    pub(crate) fn obstructed(&mut self, hand: usize) {
        self.anchors[hand] = None;
    }
    pub(crate) fn aim(
        &mut self,
        hand: usize,
        from: Vec3,
        direction: Vec3,
        scenery: Option<Vec3>,
        fired: bool,
    ) -> Option<Vec3> {
        if self.hp() == 0 {
            return scenery;
        }
        let a = from / self.scale;
        let b = scenery.unwrap_or(from + direction * 225.) / self.scale;
        let parts = hulls(self.field.pose);
        let hit = parts
            .iter()
            .enumerate()
            .filter_map(|(i, &s)| first(s, a, b).map(|t| (i, t)))
            .min_by(|a, b| a.1.total_cmp(&b.1));
        if fired {
            self.anchors[hand] = hit.map(|(part, t)| Grip {
                part,
                local: local(parts[part], a.lerp(b, t)).normalize_or(Vec3::Y),
            });
        }
        hit.map(|(_, t)| a.lerp(b, t) * self.scale).or(scenery)
    }
    pub(crate) fn clear(&self, scene: &mut SceneManager) {
        self.queen.flow(scene, None);
        scene.set_emissive_flow(self.pool, None);
        for w in &self.field.workers {
            scene.set_rigid_dissolve(w.id, None);
            scene.set_object_position(w.id, BELOW);
            if let Some(link) = w.link {
                scene.set_object_position(link, BELOW);
            }
        }
    }
    pub(crate) fn draw(&mut self, scene: &mut SceneManager) {
        let s = self.scale;
        let warning = self.field.draw_enemies(
            scene,
            &mut self.queen,
            self.pool,
            self.pulse,
            self.death,
            Some(self.human.pose.pos),
            s,
        );
        if let Some((at, r)) = warning {
            let u = (self.field.t.rem_euclid(CYCLE) - 3.17).clamp(0., 1.);
            scene.set_object_transform(
                self.pulse,
                at.with_y(0.04) * s,
                Vec3::ZERO,
                Vec3::new(r, 0.10 + u * 0.18, r) * s,
            );
        }
    }

    // The hand sweep and target poses are sampled in the very same frame.
    pub(crate) fn strike(
        &mut self,
        sweep: [Vec3; 3],
        skills: &mut SkillState,
        gear: &Loadout,
        diving: bool,
    ) -> Option<(Vec3, u32)> {
        let f = &mut self.field;
        if f.hp == 0 {
            return None;
        }
        let [base, last, tip] = sweep.map(|p| p / self.scale);
        let edges = [(base, tip), (last, tip)];
        let mut impact = None;
        for w in f.workers.iter_mut().filter(|w| w.hp > 0) {
            let axis = w.segment();
            let Some(&edge) = edges
                .iter()
                .find(|&&e| segment_gap(e, axis) < ANT_RADIUS + 0.025)
            else {
                continue;
            };
            let hp = w.hp;
            let dmg = skills.strike(gear.weapon.body + 4);
            w.wound(dmg, f.t, f.nurse_heal);
            impact.get_or_insert((
                closest(w.pos + Vec3::Y * ANT_Y, edge) * self.scale,
                hp - w.hp,
            ));
        }
        if impact.is_none() {
            for (part, mut shell) in hulls(f.pose).into_iter().enumerate() {
                shell.radii += Vec3::splat(0.025);
                if let Some(point) = edges
                    .iter()
                    .find_map(|&(a, b)| first(shell, a, b).map(|t| a.lerp(b, t)))
                {
                    let base = match (part == 0, diving) {
                        (true, true) => gear.weapon.dive_critical,
                        (true, false) => gear.weapon.critical,
                        (false, true) => gear.weapon.dive,
                        (false, false) => gear.weapon.body,
                    };
                    let dealt = skills.strike(base).min(f.hp);
                    f.hp -= dealt;
                    if part == 0 {
                        self.human.pose.last_weak = f.t;
                    }
                    if f.hp == 0 {
                        self.anchors = [None; 2];
                        for w in &mut f.workers {
                            w.channel = None;
                        }
                    }
                    impact = Some((point * self.scale, dealt));
                    break;
                }
            }
        }
        if impact.is_some() {
            self.engaged = true;
        }
        impact
    }
    pub(crate) fn advance(
        &mut self,
        world: &World,
        p: &mut Player,
        dt: f32,
        health: f32,
        guard: bool,
    ) -> u32 {
        if self.hp() == 0 {
            self.death += dt;
            return 0;
        }
        self.engaged |=
            p.position.distance_squared(self.spawn) > 0.42 || p.hooks.iter().any(Option::is_some);
        let s = self.scale;
        let start_hp = health.ceil() as u32;
        let human = &mut self.human;
        human.pose.hp = start_hp;
        human.guarding = guard.then(|| flat(p.forward()).normalize_or_zero());
        let next = p.position / s;
        human.pose.vel = ((next - human.pose.pos) / dt.max(0.001)).clamp_length_max(12.);
        human.pose.pos = next;
        let f = &mut self.field;
        if self.engaged && start_hp > 0 {
            // X recovery and jumps happen before this tick. Drop stale support
            // before the queen can carry or throw someone already off her back.
            let supported = |back, feet: Vec3| {
                rig::back_height(back, feet).filter(|y| (feet.y - y).abs() < 0.22)
            };
            let descending = human.pose.vel.y < 0.65;
            if human.pose.perch.is_some()
                && (!descending || supported(f.pose.shell(true), next).is_none())
            {
                human.pose.perch = None;
            }
            self.remainder += dt.clamp(0., 0.1);
            while self.remainder >= H {
                self.remainder -= H;
                let old = f.pose.shell(true);
                f.advance_enemies(&mut self.queen, std::slice::from_mut(human), world, s);
                let back = f.pose.shell(true);
                if human.pose.perch.is_some() {
                    // Carry the current contact, including any joystick displacement.
                    let foot = contact(back, local(old, human.pose.pos));
                    if let Some(shake) = f
                        .defense
                        .shake
                        .filter(|q| (THROW_AT..THROW_AT + H).contains(&q.age(f.t)))
                    {
                        let sideways = ray(f.pose.yaw + PI * 0.5) * shake.side;
                        let carry = flat(foot - human.pose.pos) * (s / H);
                        let out = flat(foot - back.center).normalize_or(sideways);
                        human.hurt(f.t, 10, back.center);
                        for hand in 0..2 {
                            p.release_hook(hand, None);
                        }
                        self.anchors = [None; 2];
                        p.reset_xr_hand_motion();
                        p.carry_flight(carry.clamp_length_max(9.) + out * 5. + Vec3::Y * 6.);
                        human.pose.perch = None;
                        self.repelled_until = f.t + 0.46;
                    } else {
                        human.pose.pos = foot;
                    }
                }
                f.mend();
            }
            let mut feet = human.pose.pos;
            let back = f.pose.shell(true);
            let mut standing = false;
            if f.t >= self.repelled_until && descending {
                if let Some(y) = supported(back, feet) {
                    feet.y = y;
                    human.pose.perch = Some(local(back, feet));
                    p.on_carapace();
                    standing = true;
                }
            }
            if !standing {
                human.pose.perch = None;
                // Resolve in the shell's normal direction, not by ejecting a
                // descending player from the top all the way to its outer rim.
                for part in hulls(f.pose) {
                    let chest = feet + Vec3::Y * 0.23;
                    let mut n = local(part, chest);
                    if n.length_squared() < 1.10 {
                        if feet.y >= part.center.y
                            && self.anchors.iter().flatten().any(|g| g.part == 0)
                            && part.center == back.center
                        {
                            n.y += dt * 1.65;
                        }
                        let surface = contact(part, n.normalize_or(Vec3::Z));
                        feet = surface + (surface - part.center).normalize_or(Vec3::Z) * 0.10
                            - Vec3::Y * 0.23;
                        feet.y = feet.y.max(0.);
                    }
                }
            }
            let delta = feet * s - p.position;
            if delta.length_squared() > 1e-8 {
                p.position = world.move_body(p.position, delta, 1.7).position;
            }
            human.pose.pos = p.position / s;
        }
        let parts = hulls(f.pose);
        for (i, anchor) in self.anchors.iter_mut().enumerate() {
            if let Some(g) = anchor {
                let end = contact(parts[g.part], g.local) * s;
                if let Some(at) = p.hooks[i].as_mut() {
                    *at = end;
                } else if let Some((_, target)) = p.xr_outbound[i].as_mut() {
                    *target = end;
                } else {
                    *anchor = None;
                }
            }
        }
        start_hp - human.pose.hp
    }
}
