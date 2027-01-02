//! A short floor winch for the duel. No invulnerable frames or jump impulse.
use super::*;

const ACCEL: f32 = 39.;
const BRAKE: f32 = 22.;
const SPEED: f32 = 8.6;

#[derive(Clone, Copy)]
pub(super) struct FloorDash {
    pub hand: usize,
    pub target: Vec3,
    pub fired: f32,
    pub latched: Option<f32>,
    pub sliding: bool,
    pub(super) velocity: Vec3,
}

impl FloorDash {
    // All floor shots land at the authored y=0 plane. Elevated winch
    // targets are on static masonry, never a mobile anatomy slot.
    pub(super) fn is_wall(self) -> bool {
        self.target.y > 0.5
    }
}

impl Boss {
    // Estimate the dangerous patch from the wind-up. The final hit still
    // uses the animated weapon / live spell volume in boss_damage.
    pub(super) fn warning(&self) -> Option<(Segment, f32, f32)> {
        let eta = self.danger()?;
        if !(0.36..=0.76).contains(&eta) {
            return None;
        }
        if self.phase == Phase::Stomp {
            return Some(((flat(self.target), flat(self.target)), 2.51, eta));
        }
        let a = &self.actions[self.index];
        let (i, s) = a.pose.clip.strikes.iter().enumerate().find(|(i, s)| {
            self.fired[*i] == 0
                && (s.at - self.time - eta).abs() < 0.001
                && !(a.id == "parry" && *i == 0)
        })?;
        let rotation = Quat::from_rotation_y(self.yaw);
        match self.area(i, true) {
            Some(Volume::Column { base, radius, .. }) => {
                Some(((flat(base), flat(base)), radius, eta))
            }
            Some(Volume::Orb { center, radius }) => {
                let path = (
                    flat(center),
                    flat(center + rotation * a.pose.impacts[i].shaft * 11.),
                );
                Some((path, radius, eta))
            }
            None if contact_kind(s.kind) => {
                let p = flat(self.pos + rotation * a.pose.impacts[i].center * 3.36);
                let centre = (self.pos, p);
                // A thrust can skewer us along its line from the very
                // first active frame, before the point reaches full extension.
                if matches!(s.kind, StrikeKind::Thrust) {
                    Some((centre, 0.92, s.start - self.time))
                } else {
                    Some((centre, 1.7, eta))
                }
            }
            _ => None,
        }
    }
}

impl Fighter {
    pub(super) fn floor_escape(
        &self,
        b: &Boss,
        g: &Anatomy,
        world: &World,
        gear: &Loadout,
        radius: f32,
        now: f32,
    ) -> Option<FloorDash> {
        let approach = self.hold > 0.
            && self.outbound[self.lead_hand()].is_some()
            && self.player.hooks == [None; 2];
        if (!approach && (self.hold > 0. || !self.hook_cd.is_finite()))
            || self.coast
            || !self.player.grounded()
            || self.swing.is_some()
            || self.stagger > 0.
            || self.dodge > 0.
            || now < self.evade_at
            || !(self.free_wrist(0) || self.free_wrist(1))
        {
            return None;
        }
        let p = flat(self.player.position);
        // Between the feet the chase can keep steering both fighters
        // into the same separation constraint. Pull sideways to a new
        // approach lane when the blade has been out of reach for too long.
        let hip = flat(g.hip);
        let trapped = !approach
            && now - self.last_hit > 6.8
            && p.distance(hip) < 1.05
            && now - self.last_escape > 1.5;
        let (path, risk, time) = b
            .warning()
            .or_else(|| trapped.then_some(((hip, hip), 2.45, 0.76)))?;
        let gap = point_to_segment(p, path);
        // Save the floor line if a regular sidestep already clears the
        // narrow attack. Flight and recovery occupy the wrist for real.
        if gap > risk + 0.12 || risk - gap + 0.16 < (time - 0.18) * 2.22 {
            return None;
        }
        let away = (p - if trapped { hip } else { b.pos }).normalize_or(Vec3::Z);
        let side = Vec3::Y.cross(away);
        let mut best = 0.;
        let mut choice = None;
        for angle in [0., 1.4, -1.4, 0.78, -0.78, 2.1, -2.1] {
            let dir = Quat::from_rotation_y(angle) * away;
            let preferred = usize::from(dir.dot(Quat::from_rotation_y(self.yaw) * Vec3::X) > 0.);
            let hand = if self.free_wrist(preferred) {
                preferred
            } else {
                1 - preferred
            };
            let origin = self.blades[hand].0;
            let dest = p + dir * 3.9;
            // Inside the usual planning margin only permit lines which
            // move away from the obstruction, never across it.
            let blocked = |c: Vec3, margin: f32| {
                if trapped && p.distance(c) < margin {
                    (p - c).dot(dir) <= 0.
                } else {
                    point_to_segment(c, (p, dest)) < margin
                }
            };
            if dest.length() > radius - 0.92
                || blocked(hip, 0.92)
                || g.feet.iter().any(|&v| blocked(flat(v), 0.62))
            {
                continue;
            }
            let fly = origin.distance(dest) / gear.hooks.shot_mps;
            let available = time - fly;
            if available < 0.13 {
                continue;
            }
            let accel = available.min(SPEED / ACCEL);
            let travel = (0.5 * ACCEL * accel * accel + SPEED * (available - accel)).min(3.43);
            let margin = point_to_segment(p + dir * travel, path) - risk;
            // The warning already pads the physical blade. Require the
            // body to be outside at contact and clear by 30 cm at the pin.
            if margin <= 0. || point_to_segment(dest, path) < risk + 0.3 {
                continue;
            }
            // After clearing the entire strike, favor a route away from
            // the predicted contact that keeps the boss in grapple range.
            let clearance = (p + dir * travel).distance(closest(p, path)) - risk;
            let score = clearance.min(1.3) + 0.4 * side.dot(dir).abs()
                - 0.12 * (dest.distance(b.pos) - 4.5).abs();
            if score <= best {
                continue;
            }
            let Some(hit) = world.cast(origin, origin + (dest - origin) * 1.06) else {
                continue;
            };
            if hit.normal.y < 0.9 || hit.point.distance(dest) > 0.1 {
                continue;
            }
            best = score;
            choice = Some(FloorDash {
                hand,
                target: hit.point,
                fired: now,
                latched: None,
                sliding: false,
                velocity: if trapped {
                    Vec3::ZERO
                } else {
                    flat(self.velocity).clamp_length_max(2.5)
                },
            });
        }
        choice
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn dash_step(
        &mut self,
        scene: &mut SceneManager,
        g: &Anatomy,
        world: &World,
        gear: &Loadout,
        radius: f32,
        now: f32,
        stats: &mut Stats,
    ) {
        let mut d = self.dash.unwrap();
        let i = d.hand;
        let p = self.player.position;
        let grip = self.blades[i].0;
        if let Some(tip) = self.outbound[i] {
            let next = tip + (d.target - tip).clamp_length_max(gear.hooks.shot_mps * H);
            self.outbound[i] = Some(next);
            if next.distance(d.target) < 0.001 {
                self.player.hooks[i] = Some(d.target);
                self.outbound[i] = None;
                d.latched = Some(now);
                stats.dashes += 1;
            }
        }
        let delta = flat(d.target - p);
        let dir = delta.normalize_or_zero();
        let brake = d.velocity.length_squared() / (2. * BRAKE);
        if delta.length() < brake + 0.48 || self.stagger > 0. || now - d.fired > 0.95 {
            d.sliding = true;
            self.player.hooks[i] = None;
            self.outbound[i] = None;
        }
        if d.sliding {
            d.velocity -= d.velocity.clamp_length_max(BRAKE * H);
        } else if self.player.hooks[i].is_some() {
            d.velocity = (d.velocity + dir * ACCEL * H).clamp_length_max(SPEED);
        }
        let next = world.move_body(p, d.velocity * H, 0.6).position;
        if next.length() < radius - 0.58
            && flat(next - g.hip).length() >= 0.76 - 0.00001
            && g.feet
                .iter()
                .all(|&foot| flat(next - foot).length() >= 0.52 - 0.00001)
        {
            self.player.position = next;
        } else {
            d.sliding = true;
            d.velocity = Vec3::ZERO;
            self.player.hooks[i] = None;
            self.outbound[i] = None;
        }
        self.velocity = (self.player.position - p) / H;
        self.stride += self.velocity.length() * H * 9.5;
        let pull = d.latched.map_or(0., |t| smooth((now - t) / 0.17));
        self.blades = self.body.pose(
            scene,
            self.player.position,
            self.yaw,
            self.velocity,
            self.stride,
            self.player.hooks,
            self.outbound,
            true,
            pull,
            None,
            None,
            now,
            0.,
        );
        let wrist = self.blades[i].0;
        if self.player.hooks[i].is_some()
            && d.latched != Some(now)
            && wrist.distance(d.target) > grip.distance(d.target) + 0.0001
        {
            self.player.hooks[i] = None;
            d.sliding = true;
        }
        if let Some(tip) = self.player.hooks[i].or(self.outbound[i]) {
            self.paths[i] = Route::straight(wrist, tip);
        } else {
            self.paths[i].retract(wrist, gear.hooks.return_mps * H);
        }
        self.paths[1 - i].retract(self.blades[1 - i].0, gear.hooks.return_mps * H);
        self.dash = if d.sliding && d.velocity.length() < 0.01 {
            None
        } else {
            Some(d)
        };
    }
}
