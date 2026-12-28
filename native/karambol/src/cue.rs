//! A virtual bridge keeps the cue on the selected line. Only motion along
//! the shaft transfers energy. XR distances and times are metres and seconds.
use crate::game::{Game, R};
use glam::{Mat4, Vec2, Vec3, Vec3Swizzles};

pub(crate) const TIP: f32 = 0.006;
pub(crate) const REACH: f32 = R + TIP;
const INITIAL_GAP: f32 = 0.045;
#[derive(Clone, Copy, Debug)]
pub struct Aim {
    pub dir: Vec2,
    pub offset: Vec2,   // side and height in the plane normal to the shaft
    pub elevation: f32, // positive when the rear grip is raised, radians
}
impl Aim {
    // Effective mass includes rotation of a solid sphere. Ball/cue
    // mass ratio ~0.39, tip restitution ~0.81.
    pub fn speed(self, axial: f32) -> f32 {
        (1.30 * axial / (1. + 1.8 * self.offset.length_squared() / (R * R))).min(4.5)
    }
    pub fn axis(self) -> Vec3 {
        let (s, c) = self.elevation.sin_cos();
        Vec3::new(self.dir.x * c, -s, self.dir.y * c)
    }
    pub fn on_ball(self) -> Vec2 {
        Vec2::new(self.offset.x / R, self.contact().y / REACH)
    }

    // Equivalent spherical tip. If the requested shaft impulse lies outside
    // the chalk friction cone, the tip slides along the ball. The impulse
    // turns toward the inward normal, progressively losing grip and spin.
    // The static/dynamic friction limits are estimates, not measured data.
    fn transfer(self) -> (Vec3, f32) {
        let n = -self.contact() / REACH;
        let axis = self.axis();
        let normal = axis.dot(n);
        let tangent = axis - normal * n;
        let ratio = tangent.length() / normal;
        let slip = ((ratio - 0.64) / 0.23).clamp(0., 1.);
        if slip == 0. {
            return (axis, 1.);
        }
        let mu = 0.64 - 0.27 * slip * slip * (3. - 2. * slip);
        let impulse = (n + tangent.normalize() * mu).normalize();
        // Keep only the component of the stroke along the transmitted impulse.
        (impulse, axis.dot(impulse))
    }
    pub fn guide(self) -> Vec2 {
        // With pitch, initial sliding against the cloth may redirect the
        // ball too. Preview the same impulse at a representative speed.
        if self.elevation == 0. {
            return self.transfer().0.xz().normalize();
        }
        let mut sample = Game::default();
        let strike = Strike {
            aim: self,
            speed: 3.,
            remaining: 0.,
        };
        if strike.apply(&mut sample) {
            sample.vel[0].normalize_or(self.dir)
        } else {
            self.dir
        }
    }
    pub fn scoop(self) -> bool {
        self.transfer().0.y > 0.035
    }
    pub fn steep(self) -> bool {
        self.elevation >= 18_f32.to_radians()
    }
    pub fn contact(self) -> Vec3 {
        self.tip(INITIAL_GAP)
    }
    pub fn tip(self, travel: f32) -> Vec3 {
        let d = self.axis();
        let right = Vec3::new(-self.dir.y, 0., self.dir.x);
        let lateral = (right * self.offset.x + right.cross(d) * self.offset.y) * (REACH / R);
        lateral + d * (travel - INITIAL_GAP - (REACH * REACH - lateral.length_squared()).sqrt())
    }
}
#[derive(Clone, Copy)]
pub struct Pose {
    pub aim: Aim,
    pub tip: Vec3,
}
#[derive(Debug)]
pub struct Strike {
    pub aim: Aim,
    pub speed: f32,
    pub remaining: f32,
}

impl Strike {
    pub fn apply(&self, game: &mut Game) -> bool {
        let (direction, efficiency) = self.aim.transfer();
        if self.aim.elevation == 0. && efficiency == 1. {
            return game.shoot_at(
                self.aim.dir,
                self.speed,
                self.aim.offset.y,
                self.aim.offset.x,
            );
        }
        let velocity = direction * (self.speed * efficiency);
        let contact = self.aim.contact() * (R / REACH);
        let horizontal = velocity.xz();
        if !game.shoot_3d(
            horizontal,
            horizontal.length(),
            contact.y,
            self.aim.offset.x,
            velocity.y.max(0.),
        ) {
            return false;
        }
        // I=2mR²/5. Use the actual cue impulse, including its downward
        // component, before applying the table's separate reaction impulse.
        game.omega[0] = contact.cross(velocity) * (2.5 / (R * R));
        if velocity.y < 0. {
            game.rebound_from_cloth(0, -velocity.y);
        }
        true
    }
}

struct Stroke {
    aim: Aim,
    // Keep measuring arm motion along the physical bridge, even when the
    // player trims the virtual direction by a few degrees with the stick.
    physical_axis: Vec3,
    original: Vec2,
    degrees: f32,
    centered: bool,
    origin: Vec3,
    last: Vec3,
    travel: f32,
    drawn: bool,
    samples: [(f32, f32); 5],
}
// The left thumbstick changes function at the bridge trigger. A stick
// carried over from walking must be released before choosing a contact.
#[derive(Default)]
pub struct SpinControl {
    armed: bool,
}
impl SpinControl {
    pub fn read(&mut self, bridge: bool, stick: Vec2) -> Vec2 {
        if !bridge || !stick.is_finite() {
            self.armed = false;
        } else if stick.length_squared() <= 0.12 * 0.12 {
            self.armed = true;
        }
        if self.armed {
            stick
        } else {
            Vec2::ZERO
        }
    }
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum Source {
    Bridge,
    Ray,
    Grip,
}
#[derive(Default)]
pub struct Cue {
    stroke: Option<Stroke>,
    filtered: Option<(Source, Vec2, f32)>,
    ready: bool,
}
impl Cue {
    pub fn reset(&mut self) {
        *self = Self::default();
    }
    pub fn drawn(&self) -> bool {
        self.stroke.as_ref().is_some_and(|s| s.drawn)
    }
    pub fn locked(&self) -> bool {
        self.stroke.is_some()
    }

    pub fn trim_degrees(&self) -> f32 {
        self.stroke.as_ref().map_or(0., |s| s.degrees)
    }

    pub fn sample(
        &mut self,
        dt: f32,
        hand: Option<Mat4>,
        ray: Option<Mat4>,
        bridge: Option<Mat4>,
        trigger: bool,
        english: Vec2,
        reverse: bool,
        horizontal: f32,
    ) -> (Option<Pose>, Option<Strike>) {
        let Some(hand) = hand.filter(|m| m.is_finite() && dt > 0. && dt <= 0.05) else {
            self.reset();
            return (None, None);
        };
        let grip = hand.w_axis.truncate();
        if !trigger {
            self.stroke = None;
            self.ready = true;
        }
        if self.stroke.is_none() {
            if !self.ready {
                return (None, None);
            }
            let (source, line) = if let Some(left) = bridge {
                (Source::Bridge, left.w_axis.truncate() - grip)
            } else if let Some(ray) = ray.filter(|r| r.is_finite()) {
                (Source::Ray, -ray.z_axis.truncate())
            } else {
                (Source::Grip, -hand.z_axis.truncate())
            };
            let raw = line.xz();
            if !line.is_finite() || raw.length() < 0.16 {
                self.filtered = None;
                return (None, None);
            }
            let dir = raw.normalize() * if reverse { -1. } else { 1. };
            // Only a support hand establishes pitch. A pointing ray normally
            // looks down at the table, which must not trigger a jump.
            let pitch = if source == Source::Bridge {
                (-line.y)
                    .atan2(raw.length())
                    .clamp(-0.65, 65_f32.to_radians())
            } else {
                0.
            };
            let (prev, last_pitch) = self
                .filtered
                .filter(|(last, v, _)| *last == source && v.dot(dir) > 0.85)
                .map_or((dir, pitch), |(_, v, p)| (v, p));
            let alpha = 1. - (-dt * 28.).exp();
            let dir = prev.lerp(dir, alpha).normalize();
            let pitch = last_pitch + alpha * (pitch - last_pitch);
            self.filtered = Some((source, dir, pitch));
            let stick = if english.is_finite() && english.length() > 0.12 {
                english.clamp_length_max(1.)
            } else {
                Vec2::ZERO
            };
            // The guided bridge holds a nearly level cue steady. To reach
            // below centre without a stick, lower the rear hand. The shaft
            // stays on the cloth side of level instead of going through it.
            let low = ((-pitch.to_degrees() - 6.) / 18.).clamp(0., 1.);
            let mut offset = stick * 0.62;
            if stick.y < 0. {
                offset.y *= 0.66 / 0.62;
            }
            if stick == Vec2::ZERO {
                offset.y = -0.66 * low;
            }
            let elevation = pitch.max(0.) * ((pitch.to_degrees() - 4.) / 4.).clamp(0., 1.);
            let aim = Aim {
                dir,
                offset: offset * R,
                elevation,
            };
            if trigger {
                self.stroke = Some(Stroke {
                    aim,
                    physical_axis: {
                        let d = if reverse { -dir } else { dir };
                        let (s, c) = pitch.sin_cos();
                        Vec3::new(d.x * c, -s, d.y * c)
                    },
                    original: dir,
                    degrees: 0.,
                    centered: horizontal.abs() <= 0.18,
                    origin: grip,
                    last: grip,
                    travel: 0.,
                    drawn: false,
                    samples: [(0., 0.); 5],
                });
                self.ready = false;
            }
            return (
                Some(Pose {
                    aim,
                    tip: aim.tip(0.),
                }),
                None,
            );
        }
        let s = self.stroke.as_mut().unwrap();
        let delta = grip - s.last;
        let travel = (grip - s.origin).dot(s.physical_axis);
        if delta.length() > 0.12 || delta.length() > dt * 7. || travel.abs() > 0.65 {
            self.reset();
            return (None, None);
        }
        s.drawn |= travel < -0.022;
        // A stick still held after a snap turn must first return to centre.
        // Small deflections move at sub-degree speed, full travel at 12°/s.
        // A backswing latches both angle and spin until release or contact.
        if !s.drawn && horizontal.is_finite() {
            if horizontal.abs() <= 0.18 {
                s.centered = true;
            } else if s.centered {
                let x = ((horizontal.abs() - 0.18) / 0.82).min(1.);
                let rate = 0.6 * x + 11.4 * x * x * x;
                s.degrees = (s.degrees + dt * rate * horizontal.signum()).clamp(-15., 15.);
                s.aim.dir = Vec2::from_angle(s.degrees.to_radians()).rotate(s.original);
            }
        }
        let aim = s.aim;
        let previous = s.travel;

        let b = aim.tip(travel);
        s.samples.rotate_right(1);
        s.samples[0] = (travel - s.travel, dt);
        s.travel = travel;
        s.last = grip;
        // Exact segment/sphere entrance for the constrained straight path.
        // Clamping the visible tip also prevents a poke through a stationary ball.
        if s.drawn
            && previous < INITIAL_GAP
            && travel >= INITIAL_GAP
            && delta.dot(s.physical_axis) > 0.65 * delta.length()
        {
            let (mut dist, mut elapsed) = (0., 0.);
            for (dx, t) in s.samples {
                if dx <= 0. || elapsed >= 0.027 {
                    break;
                }
                let used = t.min(0.027 - elapsed);
                dist += dx * used / t;
                elapsed += used;
            }
            let axial = dist / elapsed.max(0.0001);
            if axial >= 0.05 {
                let speed = aim.speed(axial);
                self.reset();
                let remaining = dt * ((travel - INITIAL_GAP) / (travel - previous)).clamp(0., 1.);
                return (
                    None,
                    Some(Strike {
                        aim,
                        speed,
                        remaining,
                    }),
                );
            }
        }
        (
            Some(Pose {
                aim,
                tip: if travel > INITIAL_GAP {
                    aim.tip(INITIAL_GAP)
                } else {
                    b
                },
            }),
            None,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn drive(c: &mut Cue, z: f32, pressed: bool, hz: f32) -> Option<Strike> {
        c.sample(
            1. / hz,
            Some(Mat4::from_translation(Vec3::Z * z)),
            None,
            None,
            pressed,
            Vec2::ZERO,
            false,
            0.,
        )
        .1
    }
    #[test]
    fn swept_strike_once_at_all_refresh_rates() {
        for hz in [72., 90., 120.] {
            let mut cue = Cue::default();
            drive(&mut cue, 0., false, hz);
            drive(&mut cue, 0., true, hz);
            let mut strikes = vec![];
            let mut impact_time = 0.;
            for i in 1..=(hz as i32 / 4) {
                let t = i as f32 / hz;
                let z = if t < 0.1 { t } else { 0.1 - (t - 0.1) * 1.8 };
                if let Some(strike) = drive(&mut cue, z, true, hz) {
                    impact_time = t - strike.remaining;
                    strikes.push(strike);
                }
            }
            assert_eq!(strikes.len(), 1);
            assert!((strikes[0].speed - 2.34).abs() < 0.002);
            let hit_time = 0.1_f32 + 0.145 / 1.8;
            assert!((impact_time - hit_time).abs() < 1e-5);
        }
    }
    #[test]
    fn no_teleport_or_tracking_recovery_strike() {
        let mut c = Cue::default();
        for (z, p) in [
            (0., false),
            (0., true),
            (0.035, true),
            (0.06, true),
            (-0.2, true),
            (-0.22, true),
        ] {
            assert!(drive(&mut c, z, p, 90.).is_none());
        }
        assert!(!c.locked());
        drive(&mut c, 0., false, 90.);
        drive(&mut c, 0., true, 90.);
        drive(&mut c, 0.04, true, 90.);
        c.sample(0.011, None, None, None, true, Vec2::ZERO, false, 0.);
        for i in 0..15 {
            assert!(drive(&mut c, 0.04 - i as f32 * 0.012, true, 90.).is_none());
        }
    }

    #[test]
    fn reversed_shot_uses_the_same_physical_stroke_and_locks_spin() {
        let mut c = Cue::default();
        let mut hit = None;
        for (z, down) in [
            (0., false),
            (0., true),
            (0.035, true),
            (0.010, true),
            (-0.02, true),
            (-0.05, true),
        ] {
            let stick = if z == 0. { Vec2::Y } else { Vec2::ZERO };
            let (_, strike) = c.sample(
                1. / 90.,
                Some(Mat4::from_translation(Vec3::Z * z)),
                None,
                None,
                down,
                stick,
                true,
                0.,
            );
            if strike.is_some() {
                hit = strike;
            }
        }
        let s = hit.unwrap();
        assert_eq!(s.aim.dir, Vec2::Y);
        assert!(s.aim.offset.y > 0.6 * R);
        assert!((s.aim.contact().length() - REACH).abs() < 1e-6);
    }

    #[test]
    fn fine_angle_latches_at_backswing_without_changing_impulse_or_spin() {
        for hz in [72, 90, 120] {
            for sign in [-1., 1.] {
                let mut c = Cue::default();
                let input = |c: &mut Cue, z, stick, down| {
                    c.sample(
                        1. / hz as f32,
                        Some(Mat4::from_translation(Vec3::Z * z)),
                        None,
                        None,
                        down,
                        Vec2::Y,
                        false,
                        stick,
                    )
                };
                input(&mut c, 0., 0., false);
                input(&mut c, 0., 0., true);
                for _ in 0..hz / 2 {
                    input(&mut c, 0., sign, true);
                }
                assert!((c.trim_degrees() - 6. * sign).abs() < 0.0001);
                let (preview, _) = input(&mut c, 0., 0., true);
                let d = preview.unwrap().aim.dir;
                assert!((d.x - sign * 6_f32.to_radians().sin()).abs() < 1e-5);
                for i in 1..=4 {
                    input(
                        &mut c,
                        i as f32 * 0.01,
                        if i >= 3 { -sign } else { 0. },
                        true,
                    );
                }
                let mut impact = None;
                for i in 1..=20 {
                    let (_, hit) = input(&mut c, 0.04 - i as f32 / hz as f32, -sign, true);
                    if let Some(hit) = hit {
                        assert!(impact.is_none());
                        impact = Some(hit);
                    }
                }
                let hit = impact.unwrap();
                assert_eq!(hit.aim.dir, d);
                assert!((hit.speed - 1.30 / (1. + 1.8 * 0.62 * 0.62)).abs() < 0.0001);
                assert_eq!(c.trim_degrees(), 0.);
            }
        }
    }
    #[test]
    fn no_turn_bleed_drift_or_angle_after_cancel() {
        let mut c = Cue::default();
        let input = |c: &mut Cue, horizontal, trigger| {
            c.sample(
                1. / 90.,
                Some(Mat4::IDENTITY),
                None,
                None,
                trigger,
                Vec2::ZERO,
                false,
                horizontal,
            )
        };
        input(&mut c, 1., false);
        for _ in 0..40 {
            input(&mut c, 1., true);
        }
        assert_eq!(c.trim_degrees(), 0.);
        for _ in 0..90 {
            input(&mut c, 0.12, true);
        }
        assert_eq!(c.trim_degrees(), 0.);
        for _ in 0..90 {
            input(&mut c, 0.4, true);
        }
        assert!((0.2..0.6).contains(&c.trim_degrees()));
        for _ in 0..160 {
            input(&mut c, 1., true);
        }
        assert_eq!(c.trim_degrees(), 15.);
        input(&mut c, 0., false);
        assert_eq!(c.trim_degrees(), 0.);
    }

    #[test]
    fn walking_never_leaks_into_spin() {
        let mut spin = SpinControl::default();
        for v in [Vec2::X, Vec2::Y, Vec2::new(0.7, -0.5)] {
            assert_eq!(spin.read(false, v), Vec2::ZERO);
            assert_eq!(spin.read(true, v), Vec2::ZERO);
            assert_eq!(spin.read(true, v * 0.4), Vec2::ZERO);
            assert_eq!(spin.read(true, Vec2::ZERO), Vec2::ZERO);
            assert_eq!(spin.read(true, v), v);
        }
    }

    #[test]
    fn new_bridge_locks_exactly_on_first_frame() {
        for hz in [72., 90., 120.] {
            let mut cue = Cue::default();
            let ray = Mat4::from_rotation_y(25_f32.to_radians());
            let left = Mat4::from_translation(Vec3::NEG_Z * 0.44);
            let sample = |cue: &mut Cue, bridge, trigger| {
                cue.sample(
                    1. / hz,
                    Some(Mat4::IDENTITY),
                    Some(ray),
                    bridge,
                    trigger,
                    Vec2::ZERO,
                    false,
                    0.,
                )
                .0
                .unwrap()
                .aim
                .dir
            };
            let single = sample(&mut cue, None, false);
            assert!(single.x < -0.4);
            assert!(sample(&mut cue, Some(left), true).abs_diff_eq(Vec2::NEG_Y, 1e-6));
            assert!(sample(&mut cue, None, false).abs_diff_eq(single, 1e-6));
        }
    }

    fn pitched_shot(hz: f32, degrees: f32, stick: Vec2, speed: f32, reverse: bool) -> Strike {
        let mut c = Cue::default();
        let (sin, cos) = degrees.to_radians().sin_cos();
        let axis = Vec3::new(0., -sin, -cos);
        let sample = |cue: &mut Cue, travel, down| {
            cue.sample(
                1. / hz,
                Some(Mat4::from_translation(axis * travel)),
                None,
                Some(Mat4::from_translation(axis * 0.52)),
                down,
                stick,
                reverse,
                0.,
            )
            .1
        };
        sample(&mut c, 0., false);
        sample(&mut c, 0., true);
        for i in 1..=10 {
            sample(&mut c, -0.01 * i as f32, true);
        }
        for i in 1..=80 {
            if let Some(s) = sample(&mut c, -0.1 + speed * i as f32 / hz, true) {
                return s;
            }
        }
        panic!("no shot at {hz}Hz, {degrees} deg")
    }

    #[test]
    fn level_draw_scoop_and_steep_stroke_have_distinct_launches() {
        for hz in [72., 90., 120.] {
            for reverse in [false, true] {
                let launch = |angle, stick, speed| {
                    let s = pitched_shot(hz, angle, stick, speed, reverse);
                    let mut g = Game::default();
                    assert!(s.apply(&mut g));
                    assert_eq!(g.vel[0].y.is_sign_positive(), reverse);
                    g
                };
                let draw = launch(0., Vec2::NEG_Y * 0.73, 3.5);
                assert_eq!(draw.vertical[0], 0.);
                assert!(draw.omega[0].x.abs() > 50.);
                let scoop = launch(0., Vec2::NEG_Y, 3.5);
                let hands = launch(-24., Vec2::ZERO, 3.5);
                assert!(scoop.vertical[0] > 0.75);
                assert!((scoop.vertical[0] - hands.vertical[0]).abs() < 1e-5);
                let jump = launch(55., Vec2::ZERO, 3.5);
                assert!((jump.vertical[0] - 4.5 * 55_f32.to_radians().sin() * 0.32).abs() < 2e-5);
                assert!(jump.vertical[0].powi(2) / (2. * 9.81) > 2. * R);
                assert_eq!(launch(12., Vec2::ZERO, 0.65).vertical[0], 0.);
            }
        }
    }

    #[test]
    fn tip_and_cloth_never_create_energy_or_cross_through_each_other() {
        for angle in [0_f32, 8., 30., 50., 65.] {
            for i in 0..32 {
                for radius in [0., 0.35, 0.5, 0.62, 0.66] {
                    let aim = Aim {
                        dir: Vec2::NEG_Y,
                        elevation: angle.to_radians(),
                        offset: Vec2::from_angle(i as f32 * std::f32::consts::TAU / 32.)
                            * (radius * R),
                    };
                    let arm = aim.contact();
                    assert!((arm.length() - REACH).abs() < 1e-6);
                    assert!(arm.y + R >= TIP - 1e-6);
                    assert!((aim.axis().length() - 1.).abs() < 1e-6);
                    let speed = 1.30 * 3. / (1. + 1.8 * radius * radius);
                    let strike = Strike {
                        aim,
                        speed,
                        remaining: 0.,
                    };
                    let mut g = Game::default();
                    assert!(strike.apply(&mut g));
                    let energy = g.vel[0].length_squared()
                        + g.vertical[0].powi(2)
                        + 0.4 * R * R * g.omega[0].length_squared();
                    assert!(energy <= speed.powi(2) * (1. + 2.5 * radius * radius) + 1e-4);
                    assert!(g.vertical[0] >= 0.);
                }
            }
        }
    }

    #[test]
    fn guide_tracks_both_miscue_directions_and_the_cloth_impulse() {
        for side in [-1., 1.] {
            for angle in [0_f32, 15., 45.] {
                let aim = Aim {
                    dir: Vec2::NEG_Y,
                    elevation: angle.to_radians(),
                    offset: Vec2::X * (side * R * 0.62),
                };
                let mut g = Game::default();
                assert!(Strike {
                    aim,
                    speed: 3.,
                    remaining: 0.
                }
                .apply(&mut g));
                assert!(aim.guide().abs_diff_eq(g.vel[0].normalize(), 1e-6));
                if angle == 0. {
                    assert!(aim.guide().x * side < -0.1);
                }
            }
        }
    }

    #[test]
    fn same_obstacle_is_hit_or_cleared_by_the_actual_stroke() {
        for hz in [72., 90., 120.] {
            for (speed, hit) in [(2.6, true), (3.5, false)] {
                let mut g = Game::default();
                g.pos[1] = g.pos[0] + Vec2::NEG_Y * 0.222;
                let s = pitched_shot(hz, 55., Vec2::ZERO, speed, false);
                assert!(s.apply(&mut g));
                g.tick(s.remaining);
                for _ in 0..(hz * 0.23) as usize {
                    g.tick(1. / hz);
                }
                assert_eq!(g.hits & 1 != 0, hit);
                assert_eq!(g.vel[1] != Vec2::ZERO, hit);
                if !hit {
                    assert!(g.pos[0].y < g.pos[1].y);
                }
            }
        }
    }

    #[test]
    fn assorted_jump_shots_finish_on_table_without_adding_energy() {
        let energy = |g: &Game| {
            (0..3)
                .map(|i| {
                    g.vel[i].length_squared()
                        + g.vertical[i].powi(2)
                        + 19.62 * g.height[i]
                        + 0.4 * R * R * g.omega[i].length_squared()
                })
                .sum::<f32>()
        };
        for n in 0..120 {
            let mut g = Game::default();
            let angle = (n * 43 % 360) as f32;
            let dir = Vec2::from_angle(angle.to_radians());
            g.pos[0] = Vec2::ZERO;
            g.pos[1] = dir * (0.075 + 0.006 * (n * 29 % 68) as f32);
            g.pos[2] = -dir * 0.24;
            let offset = Vec2::from_angle((n * 17) as f32) * (R * 0.1 * (n % 7) as f32);
            let aim = Aim {
                dir,
                offset,
                elevation: ((n * 23 % 64) as f32).to_radians(),
            };
            assert!(Strike {
                aim,
                speed: 4.5,
                remaining: 0.
            }
            .apply(&mut g));
            let mut before = energy(&g);
            for _ in 0..360 {
                if !g.moving() {
                    break;
                }
                g.tick(1. / 90.);
                let after = energy(&g);
                assert!(
                    after <= before + 0.0001,
                    "Shot {n}, energy {before} -> {after}"
                );
                before = after;
                for i in 0..3 {
                    assert!(g.height[i] >= 0.);
                    assert!(
                        g.pos[i].abs().cmple(crate::game::HALF).all(),
                        "Shot {n}, outside"
                    );
                }
            }
            assert_eq!(g.height, [0.; 3], "Shot {n}, still airborne");
            assert_eq!(g.vertical, [0.; 3]);
        }
    }
}
