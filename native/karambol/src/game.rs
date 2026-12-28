use glam::{Vec2, Vec3};

pub const R: f32 = 0.03075;
pub const HALF: Vec2 = Vec2::new(0.61, 1.22);
pub const RAIL_TOP: f32 = 0.040;

const SPOTS: [Vec2; 3] = [
    Vec2::new(0.0, 0.78),
    Vec2::new(0.030, -0.28),
    Vec2::new(-0.38, -0.71),
];

const DIAMETER: f32 = 2.0 * R;
const MAX_SHOT_SPEED: f32 = 4.5;
const STOP_SPEED: f32 = 0.014;
const GRAVITY: f32 = 9.81;
const CLOTH_FRICTION: f32 = 0.20;
const CLOTH_RESTITUTION: f32 = 0.32;
const MIN_REBOUND_SPEED: f32 = 0.18;
const SLIDE_DECELERATION: f32 = CLOTH_FRICTION * GRAVITY;
const ROLL_DECELERATION: f32 = 0.16;
const SIDE_SPIN_DECELERATION: f32 = 0.35;
const MAX_TIP_OFFSET: f32 = 0.65 * R;
const INVERSE_INERTIA: f32 = 2.5;
const SLIP_IMPULSE_RATIO: f32 = 1.0 + INVERSE_INERTIA;
const BALL_RESTITUTION: f32 = 0.96;
const RAIL_RESTITUTION: f32 = 0.80;
const RAIL_FRICTION: f32 = 0.12;
const MAX_STEP: f32 = 1.0 / 720.0;
const BALL_FRICTION: f32 = 0.035;

#[derive(Clone, Copy)]
enum Contact {
    Rail(usize, usize, f32),
    Pair(usize, usize),
}

#[derive(Clone, Copy)]
enum FlightContact {
    Cloth(usize),
    Rail(usize, usize, f32, Vec3),
    Pair(usize, usize),
    Escape(usize),
}

pub struct Game {
    pub pos: [Vec2; 3],
    pub vel: [Vec2; 3],
    /// Clearance between the bottom of each ball and the cloth, in metres.
    pub height: [f32; 3],
    /// Upward velocity in metres per second.
    pub vertical: [f32; 3],
    /// Largest landing speed during the latest tick, in metres per second.
    pub landing: f32,
    /// Angular velocity in world xyz, in radians per second.
    pub omega: [Vec3; 3],
    pub shots: u32,
    pub score: u32,
    pub streak: u32,
    pub best: u32,
    pub hits: u8,
    pub(crate) impacts: [f32; 2],
    pub(crate) jump_shot: bool,
    pub(crate) foul: bool,
    pub(crate) point_pending: bool,
}

impl Default for Game {
    fn default() -> Self {
        Self {
            pos: SPOTS,
            vel: [Vec2::ZERO; 3],
            height: [0.; 3],
            vertical: [0.; 3],
            landing: 0.,
            omega: [Vec3::ZERO; 3],
            shots: 0,
            score: 0,
            streak: 0,
            best: 0,
            hits: 0,
            impacts: [0.; 2],
            jump_shot: false,
            foul: false,
            point_pending: false,
        }
    }
}

impl Game {
    pub fn shoot(&mut self, direction: Vec2, speed: f32) -> bool {
        self.shoot_at(direction, speed, 0.0, 0.0)
    }

    /// The cue offsets are in metres, measured up and right from the centre.
    pub fn shoot_at(&mut self, direction: Vec2, speed: f32, height: f32, side: f32) -> bool {
        self.shoot_3d(direction, speed, height, side, 0.)
    }

    /// The launch speeds are in metres per second. Offsets follow shoot_at.
    pub fn shoot_3d(
        &mut self,
        direction: Vec2,
        speed: f32,
        height: f32,
        side: f32,
        up: f32,
    ) -> bool {
        if self.moving()
            || !direction.is_finite()
            || !speed.is_finite()
            || speed <= STOP_SPEED
            || !height.is_finite()
            || !side.is_finite()
            || !up.is_finite()
            || up < 0.
        {
            return false;
        }
        let direction = direction.normalize_or_zero();
        if direction == Vec2::ZERO {
            return false;
        }
        let offset = Vec2::new(height, side).clamp_length_max(MAX_TIP_OFFSET);
        let speed = speed.min(MAX_SHOT_SPEED);
        self.vel[0] = direction * speed;
        let rolling = self.vel[0] * (INVERSE_INERTIA * offset.x / R);
        let side_spin = speed * (INVERSE_INERTIA * offset.y / R);
        self.omega[0] = Vec3::new(rolling.y, side_spin, -rolling.x) / R;
        let up = up.min(MAX_SHOT_SPEED);
        self.vertical[0] = up;
        if up > 0. {
            let forward = world(direction, 0.);
            let right = forward.cross(Vec3::Y);
            let back = (R * R - offset.length_squared()).sqrt();
            let arm = -back * forward + offset.x * Vec3::Y + offset.y * right;
            self.omega[0] = arm.cross(world(self.vel[0], up)) * (INVERSE_INERTIA / (R * R));
        }
        self.shots = self.shots.saturating_add(1);
        self.hits = 0;
        self.jump_shot = up > 0.;
        self.foul = false;
        self.point_pending = false;
        true
    }

    pub fn moving(&self) -> bool {
        (0..3).any(|i| self.airborne(i))
            || self.vel.iter().any(|&velocity| velocity != Vec2::ZERO)
            || self
                .omega
                .iter()
                .any(|&spin| spin.x != 0.0 || spin.z != 0.0)
    }

    pub fn tick(&mut self, dt: f32) -> f32 {
        self.impacts = [0.; 2];
        self.landing = 0.;
        if !dt.is_finite() || dt <= 0.0 || !self.moving() {
            return 0.0;
        }
        let dt = dt.min(0.1);
        let steps = (dt / MAX_STEP).ceil() as u32;
        let step = dt / steps as f32;
        let mut impact: f32 = 0.0;

        for _ in 0..steps {
            if (0..3).any(|i| self.airborne(i)) {
                impact = impact.max(self.advance_flight(step));
            } else {
                impact = impact.max(self.advance(step));
                for index in 0..3 {
                    self.apply_cloth(index, step);
                }
            }
            if self.point_pending && !(0..3).any(|i| self.airborne(i)) {
                self.point_pending = false;
                self.award_point();
            }
            if !self.moving() {
                self.omega = [Vec3::ZERO; 3];
                if self.shots > 0 && self.hits != 0b11 {
                    self.streak = 0;
                }
                break;
            }
        }

        impact
    }

    // Drift to the first contact, resolve at its actual normal, then consume
    // the remainder. Friction is integrated once per short drift interval.
    fn advance(&mut self, mut remaining: f32) -> f32 {
        let limits = HALF - Vec2::splat(R);
        let mut strongest = 0.0_f32;
        // A bounded loop also handles simultaneous corner and clustered hits.
        for _ in 0..16 {
            let mut first = remaining;
            let mut event = None;
            for a in 0..3 {
                for axis in 0..2 {
                    let v = self.vel[a][axis];
                    if v.abs() < 1e-7 {
                        continue;
                    }
                    let wall = limits[axis] * v.signum();
                    let t = (wall - self.pos[a][axis]) / v;
                    if t <= first {
                        first = t.max(0.);
                        event = Some(Contact::Rail(a, axis, wall));
                    }
                }
                for b in a + 1..3 {
                    let p = self.pos[b] - self.pos[a];
                    let v = self.vel[a] - self.vel[b];
                    let speed2 = v.length_squared();
                    let pv = p.dot(v);
                    if pv <= 1e-8 || speed2 < 1e-12 {
                        continue;
                    }
                    let c = p.length_squared() - DIAMETER * DIAMETER;
                    if c > 2. * pv * first {
                        continue;
                    }
                    let discr = pv * pv - speed2 * c;
                    if discr <= 0. {
                        continue;
                    }
                    // Stable form of the smaller quadratic root.
                    let t = c.max(0.) / (pv + discr.sqrt());
                    if t <= first {
                        first = t;
                        event = Some(Contact::Pair(a, b));
                    }
                }
            }
            for i in 0..3 {
                self.pos[i] += self.vel[i] * first;
            }
            remaining -= first;
            let speed = match event {
                None => break,
                Some(Contact::Rail(a, axis, wall)) => {
                    self.pos[a][axis] = wall;
                    self.bounce_rails(a)
                }
                Some(Contact::Pair(a, b)) => self.collide(a, b),
            };
            let channel = usize::from(matches!(event, Some(Contact::Rail(..))));
            self.impacts[channel] = self.impacts[channel].max(speed);
            strongest = strongest.max(speed);
            if remaining <= 0. {
                break;
            }
        }
        strongest
    }

    fn airborne(&self, index: usize) -> bool {
        self.height[index] > 0. || self.vertical[index] != 0.
    }

    fn set_velocity(&mut self, index: usize, velocity: Vec3) {
        self.vel[index] = Vec2::new(velocity.x, velocity.z);
        self.vertical[index] = velocity.y;
    }

    fn advance_flight(&mut self, mut remaining: f32) -> f32 {
        let mut strongest = 0.0_f32;
        let mut cloth_time = [0.; 3];
        for _ in 0..24 {
            let flying = std::array::from_fn::<_, 3, _>(|i| self.airborne(i));
            let (time, event) = self.first_flight_contact(remaining, flying);
            for (i, &in_air) in flying.iter().enumerate() {
                self.pos[i] += self.vel[i] * time;
                if in_air {
                    self.height[i] =
                        (self.height[i] + (self.vertical[i] - 0.5 * GRAVITY * time) * time).max(0.);
                    self.vertical[i] -= GRAVITY * time;
                } else {
                    cloth_time[i] += time;
                }
            }
            remaining -= time;

            let (channel, speed) = match event {
                None => break,
                Some(FlightContact::Cloth(i)) => {
                    let speed = (-self.vertical[i]).max(0.);
                    self.landing = self.landing.max(speed);
                    self.rebound_from_cloth(i, speed);
                    (None, speed)
                }
                Some(FlightContact::Rail(i, axis, sign, normal)) => {
                    let speed = if !flying[i] {
                        self.pos[i][axis] = sign * (HALF[axis] - R);
                        self.bounce_rails(i)
                    } else {
                        if normal.y == 0. {
                            self.pos[i][axis] = sign * (HALF[axis] - R);
                        }
                        self.surface_impact(i, normal, RAIL_RESTITUTION, RAIL_FRICTION)
                    };
                    (Some(1), speed)
                }
                Some(FlightContact::Pair(a, b)) => {
                    let speed = if flying[a] || flying[b] {
                        self.collide_flight(a, b)
                    } else {
                        self.collide(a, b)
                    };
                    (Some(0), speed)
                }
                Some(FlightContact::Escape(i)) => {
                    self.respot(i);
                    (None, 0.)
                }
            };
            if let Some(channel) = channel {
                self.impacts[channel] = self.impacts[channel].max(speed);
            }
            strongest = strongest.max(speed);
            if remaining <= 0. {
                break;
            }
        }
        for (i, time) in cloth_time.into_iter().enumerate() {
            if time > 0. && !self.airborne(i) {
                self.apply_cloth(i, time);
            }
        }
        strongest
    }

    fn first_flight_contact(&self, step: f32, flying: [bool; 3]) -> (f32, Option<FlightContact>) {
        let mut first = step;
        let mut event = None;
        let mut consider = |time: f32, contact| {
            if time >= 0. && (time < first || (time == first && event.is_none())) {
                first = time;
                event = Some(contact);
            }
        };
        for i in 0..3 {
            let height = self.height[i];
            let dy = self.vertical[i];
            let acceleration = if flying[i] { -GRAVITY } else { 0. };
            let vertical_at = |t| height + (dy + 0.5 * acceleration * t) * t;
            if flying[i] {
                let speed_at_cloth = (dy * dy + 2. * GRAVITY * height).sqrt();
                let time = if dy < 0. {
                    2. * height / (speed_at_cloth - dy)
                } else {
                    (dy + speed_at_cloth) / GRAVITY
                };
                consider(time, FlightContact::Cloth(i));
            }

            for axis in 0..2 {
                for sign in [-1., 1.] {
                    let x = sign * self.pos[i][axis] - HALF[axis];
                    let dx = sign * self.vel[i][axis];
                    let mut out = Vec2::ZERO;
                    out[axis] = sign;
                    let face_normal = world(-out, 0.);
                    if dx > 0. {
                        let time = ((-R - x) / dx).max(0.);
                        if time <= step && vertical_at(time) + R <= RAIL_TOP {
                            consider(time, FlightContact::Rail(i, axis, sign, face_normal));
                        }
                        let time = (-x / dx).max(0.);
                        if time <= step && vertical_at(time) >= RAIL_TOP {
                            consider(time, FlightContact::Escape(i));
                        }
                    }
                    // The sphere-expanded rail has a rounded inner edge
                    // transitioning from the vertical face to the top.
                    if flying[i] {
                        let edge = Vec3::new(x, height + R - RAIL_TOP, 0.);
                        let velocity = Vec3::new(dx, dy, 0.);
                        let gravity = Vec3::Y * acceleration;
                        if let Some(time) = swept_contact(edge, velocity, gravity, R, step) {
                            let edge_x = x + dx * time;
                            let edge_y = vertical_at(time) + R - RAIL_TOP;
                            if edge_x <= 0. && edge_y >= 0. {
                                let normal = world(out * edge_x, edge_y).normalize_or_zero();
                                consider(time, FlightContact::Rail(i, axis, sign, normal));
                            }
                        }
                    }
                }
            }
            for b in i + 1..3 {
                let separation = world(self.pos[b] - self.pos[i], self.height[b] - height);
                let relative = world(self.vel[b] - self.vel[i], self.vertical[b] - dy);
                let other_acceleration = if flying[b] { -GRAVITY } else { 0. };
                let gravity = Vec3::Y * (other_acceleration - acceleration);
                if let Some(time) = swept_contact(separation, relative, gravity, DIAMETER, step) {
                    consider(time, FlightContact::Pair(i, b));
                }
            }
        }
        (first, event)
    }

    /// Apply a cloth impulse to a ball at cloth level. Initial cue-induced
    /// bounces use the same contact response without emitting a landing sound.
    pub(crate) fn rebound_from_cloth(&mut self, index: usize, down_speed: f32) {
        self.height[index] = 0.;
        self.vertical[index] = -down_speed;
        let restitution = if down_speed * CLOTH_RESTITUTION >= MIN_REBOUND_SPEED {
            CLOTH_RESTITUTION
        } else {
            0.
        };
        self.surface_impact(index, Vec3::Y, restitution, CLOTH_FRICTION);
        if restitution == 0. {
            self.vertical[index] = 0.;
        }
        self.jump_shot |= self.vertical[index] > 0.;
    }

    fn surface_impact(&mut self, i: usize, normal: Vec3, restitution: f32, friction: f32) -> f32 {
        let velocity = world(self.vel[i], self.vertical[i]);
        let closing = -velocity.dot(normal);
        if closing <= 0. {
            return 0.;
        }
        let arm = -R * normal;
        let contact = velocity + self.omega[i].cross(arm);
        let slip = contact - contact.dot(normal) * normal;
        let normal_impulse = (1. + restitution) * closing;
        let tangent_impulse =
            (-slip / SLIP_IMPULSE_RATIO).clamp_length_max(friction * normal_impulse);
        self.set_velocity(i, velocity + normal_impulse * normal + tangent_impulse);
        self.omega[i] += arm.cross(tangent_impulse) * (INVERSE_INERTIA / (R * R));
        closing
    }

    fn collide_flight(&mut self, a: usize, b: usize) -> f32 {
        let va = world(self.vel[a], self.vertical[a]);
        let vb = world(self.vel[b], self.vertical[b]);
        let separation = world(self.pos[b] - self.pos[a], self.height[b] - self.height[a]);
        let normal = separation
            .try_normalize()
            .or_else(|| (va - vb).try_normalize())
            .unwrap_or(Vec3::X);
        let closing = (va - vb).dot(normal);
        if closing <= 0. {
            return 0.;
        }
        let arm = R * normal;
        let contact = va - vb + (self.omega[a] + self.omega[b]).cross(arm);
        let slip = contact - contact.dot(normal) * normal;
        let j = closing * (1. + BALL_RESTITUTION) * 0.5;
        let tangent = (slip / (2. * SLIP_IMPULSE_RATIO)).clamp_length_max(BALL_FRICTION * j);
        let impulse = j * normal + tangent;
        self.set_velocity(a, va - impulse);
        self.set_velocity(b, vb + impulse);
        let spin = arm.cross(-tangent) * (INVERSE_INERTIA / (R * R));
        self.omega[a] += spin;
        self.omega[b] += spin;
        self.record_contact(a, b);
        closing
    }

    fn respot(&mut self, index: usize) {
        self.foul = true;
        self.point_pending = false;
        self.hits = 0;
        self.streak = 0;
        self.vel[index] = Vec2::ZERO;
        self.height[index] = 0.;
        self.vertical[index] = 0.;
        self.omega[index] = Vec3::ZERO;
        // The three candidates are more than two diameters apart. Two other
        // balls can block at most two spots, even when projected onto the cloth.
        for offset in [0., 0.14, -0.14] {
            let candidate = SPOTS[index] + Vec2::Y * offset;
            if (0..3).all(|i| i == index || self.pos[i].distance(candidate) >= DIAMETER) {
                self.pos[index] = candidate;
                break;
            }
        }
    }

    fn apply_cloth(&mut self, index: usize, step: f32) {
        let velocity = &mut self.vel[index];
        let spin = &mut self.omega[index];
        // At the cloth, this angular velocity rolls without slipping at q.
        let mut rolling = Vec2::new(-spin.z, spin.x) * R;
        let slip = *velocity - rolling;
        let slip_speed = slip.length();
        let mut rolling_time = step;
        if slip_speed > 1e-6 {
            let sliding_time = step.min(slip_speed / (SLIDE_DECELERATION * SLIP_IMPULSE_RATIO));
            let impulse = slip * (-SLIDE_DECELERATION * sliding_time / slip_speed);
            *velocity += impulse;
            rolling -= impulse * INVERSE_INERTIA;
            rolling_time -= sliding_time;
        }
        if rolling_time > 0.0 {
            let speed = velocity.length();
            let remaining = speed - ROLL_DECELERATION * rolling_time;
            *velocity = if remaining > STOP_SPEED {
                *velocity * (remaining / speed)
            } else {
                Vec2::ZERO
            };
            rolling = *velocity;
        }
        spin.x = rolling.y / R;
        spin.z = -rolling.x / R;
        spin.y = spin.y.signum() * (spin.y.abs() - SIDE_SPIN_DECELERATION * step / R).max(0.0);
    }

    fn bounce_rails(&mut self, index: usize) -> f32 {
        let limits = HALF - Vec2::splat(R);
        let position = &mut self.pos[index];
        let velocity = &mut self.vel[index];
        let spin = &mut self.omega[index];
        let mut impact: f32 = 0.0;
        for axis in 0..2 {
            let limit = limits[axis];
            if position[axis].abs() < limit {
                continue;
            }

            let outward = position[axis].signum();
            position[axis] = outward * limit;
            let closing = velocity[axis] * outward;
            if closing <= 0.0 {
                continue;
            }

            impact = impact.max(closing);
            let mut normal = Vec2::ZERO;
            normal[axis] = -outward;
            let tangent = Vec2::new(-normal.y, normal.x);
            let normal_impulse = (1.0 + RAIL_RESTITUTION) * closing;
            let friction_limit = RAIL_FRICTION * normal_impulse;
            let slip = velocity.dot(tangent) + spin.y * R;
            let tangent_impulse =
                (-slip / SLIP_IMPULSE_RATIO).clamp(-friction_limit, friction_limit);
            *velocity += normal * normal_impulse + tangent * tangent_impulse;
            spin.y += tangent_impulse * INVERSE_INERTIA / R;
        }
        impact
    }

    fn collide(&mut self, a: usize, b: usize) -> f32 {
        let separation = self.pos[b] - self.pos[a];
        let distance_squared = separation.length_squared();

        let distance = distance_squared.sqrt();
        let relative = self.vel[a] - self.vel[b];
        let normal = if distance > f32::EPSILON {
            separation / distance
        } else {
            relative.try_normalize().unwrap_or(Vec2::X)
        };

        let correction = normal * ((DIAMETER - distance) * 0.5);
        self.pos[a] -= correction;
        self.pos[b] += correction;

        let closing = relative.dot(normal);
        if closing <= 0.0 {
            return 0.0;
        }
        // The three balls have equal mass, so the impulse is shared equally.
        let j = closing * (1.0 + BALL_RESTITUTION) * 0.5;
        let tangent = Vec2::new(-normal.y, normal.x);
        let slip = relative.dot(tangent) - R * (self.omega[a].y + self.omega[b].y);
        let jt = (slip / (2. * SLIP_IMPULSE_RATIO)).clamp(-BALL_FRICTION * j, BALL_FRICTION * j);
        let impulse = normal * j + tangent * jt;
        // Both contact torques have the same sign (opposite arms and impulses).
        let spin_delta = jt * INVERSE_INERTIA / R;
        self.omega[a].y += spin_delta;
        self.omega[b].y += spin_delta;
        self.vel[a] -= impulse;
        self.vel[b] += impulse;

        self.record_contact(a, b);
        closing
    }

    fn record_contact(&mut self, a: usize, b: usize) {
        if a == 0 && self.shots > 0 && !self.foul && self.hits != 0b11 {
            self.hits |= 1 << (b - 1);
            if self.hits == 0b11 {
                if (0..3).any(|i| self.airborne(i)) {
                    self.point_pending = true;
                } else {
                    self.award_point();
                }
            }
        }
    }

    fn award_point(&mut self) {
        self.score = self.score.saturating_add(1);
        self.streak = self.streak.saturating_add(1);
        self.best = self.best.max(self.streak);
    }
}

fn world(planar: Vec2, vertical: f32) -> Vec3 {
    Vec3::new(planar.x, vertical, planar.y)
}

// First approaching intersection of a ballistic relative trajectory with a
// sphere. Equal accelerations cancel, leaving the usual quadratic sweep.
fn swept_contact(p: Vec3, v: Vec3, a: Vec3, radius: f32, step: f32) -> Option<f32> {
    let travel = (v.length() + 0.5 * a.length() * step) * step;
    if p.length_squared() > (radius + travel).powi(2) {
        return None;
    }
    let dot = |u: Vec3, w: Vec3| {
        f64::from(u.x) * f64::from(w.x)
            + f64::from(u.y) * f64::from(w.y)
            + f64::from(u.z) * f64::from(w.z)
    };
    let step = f64::from(step);
    let c = dot(p, p) - f64::from(radius).powi(2);
    let pv = dot(p, v);
    let vv = dot(v, v);
    let aa = dot(a, a);
    if aa == 0. {
        if pv >= -1e-9 {
            return None;
        }
        let discriminant = pv * pv - vv * c;
        if discriminant <= 0. {
            return None;
        }
        let time = c.max(0.) / (-pv + discriminant.sqrt());
        return (time <= step).then_some(time as f32);
    }

    // The squared distance is quartic and its derivative is cubic. Split
    // the cubic at its extrema so each interval has at most one turning
    // point of the distance. Test the descending parts for entry.
    let slope1 = vv + dot(p, a);
    let slope2 = 1.5 * dot(v, a);
    let slope3 = 0.5 * aa;
    let slope = |t| pv + t * (slope1 + t * (slope2 + t * slope3));
    let separation = |t| c + t * (2. * pv + t * (slope1 + t * (dot(v, a) + 0.25 * aa * t)));
    let extrema = slope2 * slope2 - 3. * slope3 * slope1;
    let mut breaks = [step; 3];
    if extrema > 0. {
        for (i, sign) in [-1., 1.].into_iter().enumerate() {
            breaks[i] = ((-slope2 + sign * extrema.sqrt()) / (3. * slope3)).clamp(0., step);
        }
    }

    let mut left = 0.;
    for right in breaks {
        if right <= left {
            continue;
        }
        let left_slope = slope(left);
        let right_slope = slope(right);
        if left_slope < 0. || right_slope < 0. {
            let from = if left_slope > 0. {
                zero_between(slope, left, right)
            } else {
                left
            };
            let to = if right_slope > 0. {
                zero_between(slope, left, right)
            } else {
                right
            };
            if separation(to) < 0. {
                let time = if separation(from) <= 0. {
                    from
                } else {
                    zero_between(separation, from, to)
                };
                if slope(time) < -1e-9 {
                    return Some(time as f32);
                }
            }
        }
        left = right;
    }
    None
}

fn zero_between(function: impl Fn(f64) -> f64, mut lo: f64, mut hi: f64) -> f64 {
    let positive_left = function(lo) > 0.;
    for _ in 0..28 {
        let middle = (lo + hi) * 0.5;
        if (function(middle) > 0.) == positive_left {
            lo = middle;
        } else {
            hi = middle;
        }
    }
    (lo + hi) * 0.5
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settle(game: &mut Game) {
        for _ in 0..(60 * 20) {
            game.tick(1.0 / 60.0);
            if !game.moving() {
                return;
            }
        }
        panic!("balls did not come to rest");
    }

    #[test]
    fn straight_opening_scores_once_and_miss_ends_streak() {
        let mut game = Game::default();
        assert!(game.shoot(Vec2::NEG_Y, 2.4));
        for _ in 0..120 {
            game.tick(1.0 / 60.0);
            if game.score == 1 {
                break;
            }
        }
        assert!(game.moving());
        assert_eq!((game.hits, game.shots, game.score), (0b11, 1, 1));
        assert_eq!((game.streak, game.best), (1, 1));
        settle(&mut game);
        assert_eq!(game.score, 1);

        assert!(game.shoot(Vec2::Y, 0.03));
        settle(&mut game);
        assert_eq!((game.hits, game.shots, game.score), (0, 2, 1));
        assert_eq!((game.streak, game.best), (0, 1));
    }

    #[test]
    fn rail_bounce_reports_impact_and_keeps_balls_on_cloth() {
        let mut game = Game::default();
        game.pos[0].x = HALF.x - R - 0.002;
        assert!(game.shoot(Vec2::X, 2.0));
        assert!(game.tick(1.0 / 60.0) > 1.9);
        assert!(game.vel[0].x < 0.0);
        settle(&mut game);
        assert!(game
            .pos
            .iter()
            .all(|pos| pos.abs().cmple(HALF - Vec2::splat(R)).all()));
        assert_eq!((game.hits, game.score), (0, 0));
    }

    #[test]
    fn contact_between_object_balls_does_not_complete_a_carom() {
        let mut game = Game::default();
        game.pos = [Vec2::new(0.0, 0.78), Vec2::new(0.0, 0.5), Vec2::ZERO];
        assert!(game.shoot(Vec2::NEG_Y, 1.2));
        for _ in 0..60 {
            game.tick(1.0 / 60.0);
            if game.vel[2].length() > 0.1 {
                break;
            }
        }
        assert!(game.vel[2].y < -0.1);
        assert_eq!((game.hits, game.score), (0b01, 0));
    }

    #[test]
    fn center_strike_settles_into_rolling_at_five_sevenths_speed() {
        let mut game = Game::default();
        assert!(game.shoot(Vec2::NEG_Y, 2.4));
        for _ in 0..21 {
            game.tick(1.0 / 60.0);
        }
        let speed = game.vel[0].length();
        assert!((speed - 2.4 * 5.0 / 7.0).abs() < 0.002);
        assert!((game.omega[0].x * R - game.vel[0].y).abs() < 1e-5);
    }

    #[test]
    fn draw_reverses_the_cue_ball_after_a_full_hit() {
        let mut game = Game::default();
        game.pos = [Vec2::new(0.0, 0.78), Vec2::new(0.0, 0.67), Vec2::ZERO];
        assert!(game.shoot_at(Vec2::NEG_Y, 1.5, -0.5 * R, 0.0));
        for _ in 0..10 {
            game.tick(1.0 / 60.0);
        }
        assert_eq!(game.hits, 0b01);
        assert!(game.vel[0].y > 0.1);
        assert!(game.vel[1].y < -0.5);
    }

    #[test]
    fn opposite_side_spin_deflects_opposite_ways_at_the_same_rail() {
        for side in [-0.012, 0.012] {
            let mut game = Game::default();
            game.pos[0].x = HALF.x - R - 0.002;
            assert!(game.shoot_at(Vec2::X, 2.0, 0.0, side));
            assert!(game.tick(1.0 / 60.0) > 1.9);
            assert!(game.vel[0].y * side.signum() > 0.1);
        }
    }

    #[test]
    fn impacts_and_cloth_do_not_add_kinetic_energy() {
        let mut game = Game::default();
        assert!(game.shoot_at(Vec2::NEG_Y, 3.2, 0.012, -0.012));
        let energy = |game: &Game| -> f32 {
            game.vel
                .iter()
                .zip(game.omega.iter())
                .map(|(v, spin)| {
                    v.length_squared() + spin.length_squared() * R * R / INVERSE_INERTIA
                })
                .sum()
        };
        let mut previous = energy(&game);
        for _ in 0..(60 * 20) {
            game.tick(1.0 / 60.0);
            let current = energy(&game);
            assert!(current <= previous + 1e-5);
            previous = current;
            if !game.moving() {
                assert_eq!(game.omega, [Vec3::ZERO; 3]);
                return;
            }
        }
        panic!("balls did not come to rest");
    }

    #[test]
    fn invalid_inputs_never_start_or_advance_a_shot() {
        let mut game = Game::default();
        assert!(!game.shoot(Vec2::NAN, 1.0));
        assert!(!game.shoot(Vec2::ZERO, 1.0));
        assert!(!game.shoot(Vec2::NEG_Y, f32::INFINITY));
        assert!(!game.shoot_at(Vec2::NEG_Y, 1.0, f32::NAN, 0.0));
        assert_eq!(game.shots, 0);
        assert!(game.shoot(Vec2::NEG_Y, 1.0));
        assert!(!game.shoot(Vec2::Y, 1.0));
        let before = game.pos;
        assert_eq!(game.tick(f32::NAN), 0.0);
        assert_eq!(game.tick(-1.0), 0.0);
        assert_eq!(game.pos, before);
    }
    #[test]
    fn fast_graze_between_disjoint_endpoints_counts() {
        let mut g = Game::default();
        g.pos = [Vec2::new(-0.0046875, 0.0614), Vec2::ZERO, Vec2::Y * 0.5];
        g.shoot(Vec2::X, 4.5);
        assert!(g.advance(1. / 480.) > 0.);
        assert_eq!(g.hits, 1);
        assert!(g.vel[1].y < 0.);
    }
    #[test]
    fn rail_preserves_time_after_impact() {
        let mut g = Game::default();
        let limit = HALF.x - R;
        g.pos[0].x = limit - 0.001;
        g.shoot(Vec2::X, 4.);
        g.advance(0.002);
        assert!((g.pos[0].x - (limit - 0.007 * RAIL_RESTITUTION)).abs() < 1e-6);
    }
    #[test]
    fn same_opening_across_refresh_rates() {
        let mut reference = None;
        for hz in [72, 90, 120] {
            let mut g = Game::default();
            g.shoot(Vec2::NEG_Y, 2.4);
            for _ in 0..hz * 2 {
                g.tick(1. / hz as f32);
            }
            assert_eq!(g.hits, 3);
            let r = reference.get_or_insert(g.pos);
            for i in 0..3 {
                assert!(r[i].distance(g.pos[i]) < 0.001);
            }
        }
    }

    #[test]
    fn jump_with_two_metres_per_second_has_ballistic_height_and_exact_landing() {
        let mut game = Game::default();
        assert!(game.shoot_3d(Vec2::X, 1., 0., 0., 2.));
        let spin = game.omega[0];
        let origin = game.pos[0];
        game.tick(0.1);
        game.tick(0.1);
        assert!((game.height[0] - (2. * 0.2 - 0.5 * GRAVITY * 0.2 * 0.2)).abs() < 1e-6);
        assert!((game.vertical[0] - (2. - GRAVITY * 0.2)).abs() < 4e-6);
        assert!(game.pos[0].distance(origin + Vec2::X * 0.2) < 1e-6);
        assert_eq!(game.vel[0], Vec2::X);
        assert_eq!(game.omega[0], spin);
        game.tick(0.1);
        game.tick(0.1);
        assert_eq!(game.landing, 0.);
        game.tick(0.01);
        let rebound_time = 0.41 - 4. / GRAVITY;
        assert!((game.landing - 2.).abs() < 4e-6);
        assert!(
            (game.height[0]
                - (2. * CLOTH_RESTITUTION - 0.5 * GRAVITY * rebound_time) * rebound_time)
                .abs()
                < 3e-6
        );
        // Cloth friction converts some of the launch topspin to forward speed.
        assert!(game.vel[0].x > 1.);
    }

    #[test]
    fn swept_airborne_ball_clears_one_path_and_grazes_the_other_between_endpoints() {
        let step = 1. / 480.;
        let lateral = 0.03_f32;
        let clearance = (DIAMETER * DIAMETER - lateral * lateral).sqrt();
        for (offset, hit) in [(0.00007, false), (-0.00007, true)] {
            let mut game = Game::default();
            game.pos = [
                Vec2::new(-4.5 * step * 0.5, lateral),
                Vec2::ZERO,
                Vec2::Y * 0.5,
            ];
            assert!(game.shoot_3d(Vec2::X, 4.5, 0., 0., GRAVITY * step * 0.5));
            game.height[0] = clearance + offset;
            for x in [-4.5 * step * 0.5, 4.5 * step * 0.5] {
                assert!(Vec3::new(x, game.height[0], lateral).length() > DIAMETER);
            }
            game.advance_flight(step);
            assert_eq!(game.hits == 1, hit);
            assert_eq!(game.vel[1] != Vec2::ZERO, hit);
        }
    }

    #[test]
    fn rail_lip_deflects_a_jump_and_rail_clearance_fouls_even_after_two_contacts() {
        let mut game = Game::default();
        game.pos[0].x = HALF.x - R - 0.002;
        assert!(game.shoot_3d(Vec2::X, 2., 0., 0., 0.05));
        game.height[0] = 0.020;
        game.tick(0.01);
        assert!(game.impacts[1] > 1.);
        assert!(game.vel[0].x < 0.);
        assert!(game.vertical[0] > 0.3);
        assert!(!game.foul);

        let mut game = Game::default();
        game.pos[0].x = HALF.x - 0.010;
        game.pos[1] = SPOTS[0];
        game.pos[2] = SPOTS[0] + Vec2::Y * 0.14;
        game.streak = 2;
        assert!(game.shoot_3d(Vec2::X, 2., 0., 0., 0.5));
        game.height[0] = 0.080;
        game.record_contact(0, 1);
        game.record_contact(0, 2);
        assert_eq!((game.hits, game.score), (3, 0));
        game.tick(0.01);
        assert!(game.foul);
        assert_eq!(game.pos[0], SPOTS[0] - Vec2::Y * 0.14);
        assert_eq!((game.hits, game.score, game.streak), (0, 0, 0));
        assert!(!game.moving());
    }

    #[test]
    fn jump_loses_mechanical_energy_and_is_consistent_across_refresh_rates() {
        let energy = |game: &Game| -> f32 {
            (0..3)
                .map(|i| {
                    game.vel[i].length_squared()
                        + game.vertical[i].powi(2)
                        + 2. * GRAVITY * game.height[i]
                        + game.omega[i].length_squared() * R * R / INVERSE_INERTIA
                })
                .sum()
        };
        let mut reference: Option<[Vec2; 3]> = None;
        for hz in [72, 90, 120] {
            let mut game = Game::default();
            game.pos = [Vec2::new(0., 0.7), Vec2::new(0., 0.17), Vec2::new(0., -0.5)];
            assert!(game.shoot_3d(Vec2::NEG_Y, 2.5, -0.012, 0.009, 2.));
            let mut previous = energy(&game);
            for _ in 0..hz * 2 {
                game.tick(1. / hz as f32);
                let current = energy(&game);
                assert!(
                    current <= previous + 2e-5,
                    "{hz} Hz: {previous} -> {current}"
                );
                previous = current;
            }
            assert!(game.height.iter().all(|&h| h == 0.));
            assert!(!game.foul);
            let baseline = reference.get_or_insert(game.pos);
            for (p, baseline) in game.pos.iter().zip(baseline) {
                assert!(p.distance(*baseline) < 0.001);
            }
            settle(&mut game);
        }
    }
}
