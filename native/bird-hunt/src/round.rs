use glam::{Quat, Vec3};
#[path = "cover.rs"]
mod cover;
use cover::Cover;

pub const ROUND_SECONDS: f32 = 60.;
pub const SPECIES: usize = 6;
const MILL_PAIR_FIRST: usize = 16;
pub const COUNT: usize = MILL_PAIR_FIRST + 2;
pub const AMMO_CAPACITY: u8 = 6;
pub const BOLT_COUNT: usize = 24;
pub const BONUS_RADIUS: f32 = 0.23;
const BONUS_SECONDS: f32 = 10.;
const BONUS_FIRST_DELAY: f32 = 8.;
const BONUS_FLIGHT_SECONDS: f32 = 6.4;
const BONUS_REST_SECONDS: f32 = 16.;
pub const SUN: Vec3 = Vec3::from_array(include!("../assets/sun-position.json"));
pub const HUB: Vec3 = Vec3::new(-1.40, 4.45, -20.0);
const MILL_WINDOW: Vec3 = Vec3::new(-1.40, 3.17, -20.42);
const SHUTTER_SIZE: Vec3 = Vec3::new(0.575, 0.82, 0.082);
const SHUTTER_YAW: f32 = 2.15;
const MILL_FIRST_DELAY: f32 = 5.2;
const MILL_REPEAT_SECONDS: f32 = 13.2;
const MILL_FLIGHT_SECONDS: f32 = 8.4;
const MILL_SILL_SECONDS: f32 = 0.22;
pub const SIZE: f32 = 0.72;
pub const SIGN: (Vec3, Vec3) = (Vec3::new(0., 0.64, -3.05), Vec3::new(1.78, 0.25, 0.07));
pub const POST: (Vec3, Vec3) = (Vec3::new(0., 0.30, -3.08), Vec3::new(0.095, 0.60, 0.1));

pub fn golden(index: usize) -> bool {
    (14..MILL_PAIR_FIRST).contains(&index)
}

#[path = "bird_catalog.rs"]
pub mod catalog;
pub use catalog::species_points;

#[derive(Clone, Copy)]
pub struct BirdCatch {
    pub index: usize,
    pub fall: Fall,
    pub nutrition: [f32; 4],
    pub base_points: u32,
    pub points: u32,
    pub curve_percent: u32,
}

fn solid_distance(origin: Vec3, dir: Vec3, (center, size): (Vec3, Vec3)) -> Option<f32> {
    let local = origin - center;
    let mut near: f32 = 0.;
    let mut far = f32::INFINITY;
    for a in 0..3 {
        let half = size[a] * 0.5;
        if dir[a].abs() < 1e-6 {
            if local[a].abs() > half {
                return None;
            }
        } else {
            let first = (-half - local[a]) / dir[a];
            let second = (half - local[a]) / dir[a];
            near = near.max(first.min(second));
            far = far.min(first.max(second));
        }
    }
    (near <= far).then_some(near)
}
const DEPTH: [f32; 3] = [3.2, 5.5, 9.0];
pub const BOLT_SPEED: f32 = 144.;
const BOLT_RANGE: f32 = 30.;
const RELOAD_ENTER_Y: f32 = -0.766; // sin(-50°)
const RELOAD_RELEASE_Y: f32 = -0.643; // sin(-40°)
const RELOAD_HOLD_SECONDS: f32 = 0.12;

pub struct Mask {
    pub width: usize,
    pub height: usize,
    pub alpha: Vec<u8>,
}

impl Mask {
    fn opaque(&self, u: f32, v: f32, frame: usize) -> bool {
        let x = (frame % 4) as f32 * (self.width / 4) as f32 + u * (self.width / 4) as f32 - 0.5;
        let y = (frame / 4) as f32 * (self.height / 4) as f32 + v * (self.height / 4) as f32 - 0.5;
        let sample = |dx: i32, dy: i32| {
            let col = (x.floor() as i32 + dx).clamp(0, self.width as i32 - 1) as usize;
            let row = (y.floor() as i32 + dy).clamp(0, self.height as i32 - 1) as usize;
            self.alpha[row * self.width + col] as f32
        };
        let fx = x - x.floor();
        let fy = y - y.floor();
        let top = sample(0, 0) * (1. - fx) + sample(1, 0) * fx;
        let base = sample(0, 1) * (1. - fx) + sample(1, 1) * fx;
        top * (1. - fy) + base * fy >= 255. * 0.25
    }
}

#[derive(Clone, Copy, Default, PartialEq)]
enum Route {
    #[default]
    Cross,
    Dive,
    Climb,
    Window,
    Oak,
    Bale,
    FarPass,
    MillLoop,
    MillExit,
}

impl Route {
    fn shuttles(self) -> bool {
        matches!(self, Self::Cross | Self::Dive | Self::Climb | Self::FarPass)
    }
}

fn ease(value: f32) -> f32 {
    let t = value.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

#[derive(Clone, Copy, Default)]
pub struct Flight {
    pub age: f32,
    route: Route,
    duration: f32,
    lane: usize,
    direction: f32,
    altitude: f32,
    phase: f32,
}

impl Flight {
    pub fn visible(self) -> bool {
        if self.route == Route::MillExit {
            (-MILL_SILL_SECONDS..self.duration + MILL_SILL_SECONDS).contains(&self.age)
        } else {
            self.duration > 0. && self.age >= 0.
        }
    }
    fn shuttle_angle(self) -> f32 {
        self.age / self.duration * std::f32::consts::PI
    }
    pub fn center(self) -> Vec3 {
        let depth = DEPTH[self.lane];
        // The lateral speed goes to zero at each end while the bird curves through depth.
        let (t, turn_depth) = if self.route.shuttles() {
            let (sin, cos) = self.shuttle_angle().sin_cos();
            ((1. - cos) * 0.5, sin)
        } else {
            ((self.age / self.duration).rem_euclid(1.), 0.)
        };
        let rise = match self.route {
            Route::Oak => {
                0.38 * ease((t - 0.04) / 0.08) * (1. - ease((t - 0.13) / 0.07))
                    + ease((t - 0.26) / 0.10) * (1. - ease((t - 0.68) / 0.09))
            }
            Route::Bale => ease((t - 0.18) / 0.13) * (1. - ease((t - 0.62) / 0.21)),
            _ => ease((t - 0.08) / 0.19) * (1. - ease((t - 0.69) / 0.14)),
        };
        let wave = self.age * 2.4 + self.phase;
        let across = (2. * t - 1.) * self.direction;
        match self.route {
            Route::Cross => Vec3::new(
                across * depth * 1.45,
                self.altitude + 0.22 * wave.sin(),
                -depth + 0.85 * turn_depth,
            ),
            Route::Dive => {
                let arc = (t * std::f32::consts::PI).sin();
                Vec3::new(
                    across * 8.,
                    3.9 - 2.15 * arc + 0.12 * wave.sin(),
                    -9.5 + 6.6 * arc + 0.85 * turn_depth,
                )
            }
            Route::Climb => Vec3::new(
                across * depth * 1.35,
                1.1 + 2.8 * t + 0.38 * (wave * 1.35).sin(),
                -depth + 0.85 * turn_depth,
            ),
            Route::FarPass => {
                let distance = 15. + 3.9 * self.lane as f32;
                let a = (std::f32::consts::PI * t).sin();
                Vec3::new(
                    across * distance * 0.82,
                    self.altitude + 1.75 + a * 1.25 + 0.46 * (wave * 0.58).sin(),
                    -distance + 1.9 * a + 1.4 * turn_depth,
                )
            }
            Route::MillLoop => {
                let angle = t * std::f32::consts::TAU;
                // The circuit begins in the lee of the tower and passes around the sails.
                HUB + Vec3::new(
                    self.direction * (3.8 + 0.65 * self.lane as f32) * angle.sin(),
                    -1.0 + 2.0 * (1. - angle.cos()) + 0.32 * (angle * 2.).sin(),
                    -1.85 + 2.1 * (1. - angle.cos()),
                )
            }
            Route::MillExit => {
                // Follow the same sill passage in both directions. The depth
                // offset stays in motion when lateral travel reverses.
                let phase = (self.age / self.duration).clamp(0., 1.);
                let leg = self.age.min(self.duration - self.age);
                let across = (std::f32::consts::PI * phase).sin().max(0.);
                let around = (std::f32::consts::TAU * phase).sin();
                let below = ease(-leg / MILL_SILL_SECONDS);
                MILL_WINDOW
                    + Vec3::new(
                        self.direction * (0.225 + 10.5 * across * ease(leg / 0.7)),
                        self.direction * 0.035 + 1.38 * ease(leg / 1.45) - 0.96 * below,
                        -0.04 + (2.45 + 1.08 * around) * ease(leg / 0.52) - 0.73 * below,
                    )
            }
            Route::Window => Vec3::new(
                2.78 + 0.11 * rise * wave.sin(),
                0.46 + rise * (1.00 + 0.045 * wave.sin()),
                -9.87,
            ),
            Route::Oak => Vec3::new(
                6.52 - self.direction * rise * 1.03,
                1.79 + rise * (0.15 + 0.08 * wave.sin()),
                -6.27,
            ),
            Route::Bale => Vec3::new(
                -0.46 + rise * 0.18 * wave.sin(),
                0.54 + rise * (1.02 + 0.10 * wave.sin()),
                -7.48,
            ),
        }
    }
    pub fn tilt(self) -> f32 {
        let tilt = match self.route {
            Route::Window | Route::Oak | Route::Bale => 0.16 * (2.3 * self.age + self.phase).sin(),
            Route::Dive => self.shuttle_angle().cos() * 0.46,
            Route::Climb => 0.16 * (self.age * 3.24 + self.phase).cos() - 0.18,
            Route::MillLoop => {
                let (sin, cos) = (2. * self.shuttle_angle()).sin_cos();
                -0.23 * sin * ease(cos.abs() * 2.)
            }
            Route::MillExit => {
                let turning = (std::f32::consts::PI * self.age / self.duration).cos();
                self.direction * (0.16 * turning + 0.08 * (self.age * 5.).sin())
            }
            Route::FarPass => 0.10 * (self.age * 1.4 + self.phase).cos(),
            Route::Cross => 0.06 * (self.age * 2.4 + self.phase).cos(),
        };
        if self.route.shuttles() {
            // Level the side-view artwork as it changes sides at the lateral stop.
            let (sin, cos) = self.shuttle_angle().sin_cos();
            let sideways = sin.abs();
            tilt * ease(sideways * 2.) + 0.68 * sideways * cos.powi(3)
        } else {
            tilt
        }
    }
    pub fn frame(self) -> usize {
        let speed = match self.route {
            Route::Cross => 1.9,
            Route::Climb => 2.3,
            Route::Dive => 1.15,
            Route::Window => 0.42,
            Route::Oak => 0.65,
            Route::Bale => 0.85,
            Route::MillLoop => 1.34,
            Route::MillExit => 2.25,
            Route::FarPass => 1.4 + 0.15 * self.lane as f32,
        };
        ((self.age * speed + self.phase).rem_euclid(1.) * 16.) as usize
    }
    pub fn size(self) -> f32 {
        match self.route {
            Route::FarPass => 1.02,
            Route::MillLoop => 0.95,
            Route::MillExit => 0.64,
            _ => SIZE,
        }
    }
    pub fn mirrored(self) -> bool {
        let direction = if self.route.shuttles() {
            self.shuttle_angle().sin() * self.direction
        } else if self.route == Route::MillLoop {
            (2. * self.shuttle_angle()).cos() * self.direction
        } else if self.route == Route::MillExit && self.age > self.duration * 0.5 {
            -self.direction
        } else {
            self.direction
        };
        direction < 0.
    }
}

pub const SPIN_SECONDS: f32 = 0.62;
pub const SPENT_BIRD_FRAME: usize = 4;
const FEATHER_FPS: f32 = 30.;
const FEATHER_FRAMES: usize = 40;
// The native model keeps its empty scene at 16, followed by the Neon feather clip.
const FEATHER_FIRST_SCENE: usize = 17;
const FALL_SECONDS: f32 = SPIN_SECONDS + FEATHER_FRAMES as f32 / FEATHER_FPS;

#[derive(Clone, Copy)]
pub struct Fall {
    pub bird: Flight,
    center: Vec3,
    drift: Vec3,
    age: f32,
}

impl Fall {
    fn new(bird: Flight) -> Self {
        let center = bird.center();
        let next = Flight {
            age: bird.age + 0.01,
            ..bird
        };
        let drift = ((next.center() - center) / 0.01).clamp_length_max(3.);
        Self {
            bird,
            center,
            drift,
            age: 0.,
        }
    }

    pub fn transfer_pose(self) -> (Vec3, f32, usize, Vec3) {
        Self {
            age: SPIN_SECONDS - f32::EPSILON,
            ..self
        }
        .pose()
    }

    pub fn pose(self) -> (Vec3, f32, usize, Vec3) {
        let t = self.age.min(SPIN_SECONDS);
        let recoil = (1. - (-12. * t).exp()) * (-5. * t).exp();
        let drop = (t - 0.14).max(0.);
        let center = self.center
            + self.drift * (0.23 * (1. - (-t / 0.23).exp()))
            + Vec3::new(0., 0.40 * recoil - 4.9 * drop * drop, -0.22 * recoil);
        let center = center.with_y(center.y.max(self.center.y.min(self.bird.size() * 0.55)));
        if self.age >= SPIN_SECONDS {
            let elapsed = self.age - SPIN_SECONDS;
            let frame = ((elapsed * FEATHER_FPS) as usize).min(FEATHER_FRAMES - 1);
            let center = center - Vec3::Y * (0.12 * elapsed * FEATHER_FPS / FEATHER_FRAMES as f32);
            return (
                center,
                0.,
                FEATHER_FIRST_SCENE + frame,
                Vec3::splat(self.bird.size() * 1.55),
            );
        }
        let roll = self.bird.tilt() + 0.35 * recoil - 3.7 * ease(drop / 0.61);
        let frame = if t < 0.06 {
            self.bird.frame()
        } else if t < 0.17 {
            0
        } else if t < 0.23 {
            2
        } else {
            SPENT_BIRD_FRAME
        };
        let size = self.bird.size() * (1. - 0.28 * ease((t - 0.53) / 0.09));
        let scale = Vec3::new(1. + recoil * 0.40, 1. - recoil * 0.35, 1.) * size;
        (center, roll, frame, scale)
    }
}

// The upward draw is available after refilling the blaster. Its tip can rise by
// lifting the hand, pitching the controller, or combining both motions.
#[derive(Clone, Copy)]
struct ReloadDraw {
    remaining: f32,
    lift: f32,
    elapsed: f32,
    peak_speed: f32,
}

impl ReloadDraw {
    const DRAW_WINDOW: f32 = 1.25;

    fn new() -> Self {
        Self {
            remaining: Self::DRAW_WINDOW,
            lift: 0.,
            elapsed: 0.,
            peak_speed: 0.,
        }
    }

    fn sample(&mut self, rise: f32, forward: Vec3, dt: f32) -> Vec3 {
        let speed = rise / dt;
        if self.lift == 0. && forward.y <= RELOAD_ENTER_Y && speed.abs() < 0.30 {
            self.remaining = Self::DRAW_WINDOW;
        } else {
            self.remaining -= dt;
        }
        if self.remaining <= 0. {
            self.remaining = 0.;
            return Vec3::ZERO;
        }
        if speed < 0.30 {
            self.lift = 0.;
            self.elapsed = 0.;
            self.peak_speed = 0.;
        } else {
            self.lift += rise;
            self.elapsed += dt;
            self.peak_speed = self.peak_speed.max(speed);
            if forward.y >= RELOAD_RELEASE_Y
                && self.lift >= 0.16
                && self.elapsed >= 0.10
                && self.peak_speed >= 1.05
                && speed >= 0.80
            {
                let progress = ((self.lift - 0.16) / 0.14)
                    .min((self.peak_speed - 1.05) / 0.75)
                    .clamp(0., 1.);
                return (Vec3::Y - forward * forward.y).normalize_or_zero()
                    * (0.50 + 0.50 * ease(progress));
            }
        }
        Vec3::ZERO
    }
}

// A curve is earned by one continuous lateral stroke or an upward reload draw.
#[derive(Clone, Copy, Default)]
pub struct Flick {
    last: Option<(Vec3, Vec3, Vec3)>,
    reload_draw: Option<ReloadDraw>,
    stroke: Vec3,
    elapsed: f32,
    velocity: Vec3,
    peak_speed: f32,
}

impl Flick {
    const TIP_LEVER: f32 = 0.36;

    pub fn after_reload(&mut self) {
        *self = Self {
            reload_draw: Some(ReloadDraw::new()),
            ..Self::default()
        };
    }

    pub fn sample(&mut self, hand: Vec3, eye: Vec3, forward: Vec3, dt: f32) -> Vec3 {
        let pose = (hand, eye, forward);
        let previous = self.last.replace(pose);
        if !(dt > 0. && dt <= 0.05) {
            *self = Self {
                last: Some(pose),
                ..Self::default()
            };
            return Vec3::ZERO;
        }
        let Some((old_hand, old_eye, old_forward)) = previous else {
            return Vec3::ZERO;
        };
        let hand_delta = hand - old_hand;
        let head_delta = eye - old_eye;
        let head_dir = head_delta.normalize_or_zero();
        let shared = hand_delta.dot(head_dir).clamp(0., head_delta.length());
        let delta = hand_delta - head_dir * shared;
        if delta.length_squared() > 0.25 * 0.25 {
            *self = Self {
                last: Some(pose),
                ..Self::default()
            };
            return Vec3::ZERO;
        }
        let step = delta - forward * delta.dot(forward);
        let pitch_tip_delta = (forward - old_forward) * Self::TIP_LEVER;
        let draw = if let Some(draw) = &mut self.reload_draw {
            let bend = draw.sample(delta.y + pitch_tip_delta.y, forward, dt);
            if draw.remaining <= 0. {
                self.reload_draw = None;
            }
            bend
        } else {
            Vec3::ZERO
        };
        let lateral = self.sample_stroke(step, pitch_tip_delta, forward, dt);
        if draw.length_squared() > lateral.length_squared() {
            draw
        } else {
            lateral
        }
    }

    fn sample_stroke(&mut self, step: Vec3, pitch_tip_delta: Vec3, forward: Vec3, dt: f32) -> Vec3 {
        let speed = step.length() / dt;
        if speed < 0.30 {
            self.stroke = Vec3::ZERO;
            self.elapsed = 0.;
            self.peak_speed = 0.;
            self.velocity = Vec3::ZERO;
            return Vec3::ZERO;
        }
        if self.stroke.dot(step) < 0.5 * self.stroke.length() * step.length() {
            *self = Self {
                last: self.last,
                reload_draw: self.reload_draw,
                ..Self::default()
            };
        }
        self.stroke += step;
        self.elapsed += dt;
        self.peak_speed = self.peak_speed.max(speed);
        let tip_speed = (step + pitch_tip_delta) / dt;
        self.velocity = self.velocity.lerp(tip_speed, 1. - (-dt / 0.032).exp());
        // Count the acceleration and deceleration as part of the same sweep.
        // Only this tracking sample can authorize bending the current shot.
        if self.stroke.length() >= 0.18
            && self.elapsed >= 0.13
            && self.peak_speed >= 1.05
            && speed >= 0.80
        {
            let progress = ((self.stroke.length() - 0.18) / 0.10)
                .min((self.peak_speed - 1.05) / 0.65)
                .clamp(0., 1.);
            let lateral = self.velocity - forward * self.velocity.dot(forward);
            return lateral.normalize_or_zero() * (0.50 + 0.50 * ease(progress));
        }
        Vec3::ZERO
    }
}

#[derive(Clone, Copy)]
pub struct Bolt {
    pub pos: Vec3,
    pub dir: Vec3,
    pub hand: usize,
    remaining: f32,
    turn: Vec3,
}

impl Bolt {
    const MAX_CURVATURE: f32 = 0.027625;

    fn score_percent(self) -> u32 {
        let fraction = (self.turn.length() / Self::MAX_CURVATURE).clamp(0., 1.);
        100 + (400. * fraction).round() as u32
    }

    pub fn distance_travelled(self) -> f32 {
        BOLT_RANGE - self.remaining
    }
}

#[derive(Clone, Copy, Default)]
enum ReloadGesture {
    #[default]
    Raised,
    Lowered(f32),
    Reloaded,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Target {
    Bird(usize),
    Bonus,
}

pub struct Round {
    pub birds: [Flight; COUNT],
    pub falls: [Option<Fall>; COUNT],
    pub seconds: f32,
    pub score: u32,
    pub haul_grams: u32,
    haul_finalized: bool,
    pub ammo: [u8; 2],
    pub unlimited_seconds: f32,
    pub bolts: [Option<Bolt>; BOLT_COUNT],
    bonus_age: f32,
    mill_window_age: f32,
    mill_pair_spent: [bool; COUNT - MILL_PAIR_FIRST],
    reload_gesture: [ReloadGesture; 2],
    next_bolt: usize,
    rng: u32,
    cover: Cover,
    rotor: Cover,
    pub rotor_angle: f32,
    pub viewer: Vec3,
    glare: f32,
    sun_visibility: f32,
    glare_clouds: Option<Cover>,
    sun_sample_in: f32,
}

impl Round {
    pub fn new(seed: u32) -> Self {
        let rotor = Cover::load(include_bytes!("rotor-cover.bin"));
        Self {
            birds: Default::default(),
            falls: [None; COUNT],
            seconds: 0.,
            score: 0,
            haul_grams: 0,
            haul_finalized: false,
            ammo: [AMMO_CAPACITY; 2],
            unlimited_seconds: 0.,
            bolts: [None; BOLT_COUNT],
            bonus_age: -BONUS_FIRST_DELAY,
            mill_window_age: -MILL_FIRST_DELAY,
            mill_pair_spent: [false; COUNT - MILL_PAIR_FIRST],
            reload_gesture: Default::default(),
            next_bolt: 0,
            rng: seed,
            cover: Cover::load(include_bytes!("cover.bin")),
            rotor,
            rotor_angle: 1.02,
            viewer: Vec3::new(0., 1.58, 0.),
            glare: 0.,
            sun_visibility: 0.,
            glare_clouds: None,
            sun_sample_in: 0.,
        }
    }
    pub fn sun_glare(&mut self, eye: Vec3, forward: Vec3, dt: f32) -> (Vec3, f32) {
        let sun = eye + (SUN - Vec3::Y * 1.58);
        let axis = (sun - eye).normalize_or_zero();
        let alignment = axis.dot(forward.normalize_or_zero());
        let focus = ((alignment - 0.94) / (0.999 - 0.94)).clamp(0., 1.);
        self.sun_sample_in -= dt;
        if focus > 0. && self.sun_sample_in <= 0. {
            let inv = glam::Quat::from_rotation_z(-self.rotor_angle);
            let local_eye = inv * (eye - HUB);
            // The apparent sun follows the sky. The cloud bank lies beyond
            // the glare sprite, so its visibility ray continues past the sprite.
            let clouds = self
                .glare_clouds
                .get_or_insert_with(|| Cover::load(include_bytes!("sun-cloud-cover.bin")));
            let mut clear = 0;
            for (x, y) in [
                (-0.85, 0.28),
                (0.85, 0.28),
                (0., 0.32),
                (-0.36, 0.92),
                (0.36, 0.92),
            ] {
                let delta = sun + Vec3::new(x, y, 0.) * 0.38 - eye;
                let distance = delta.length();
                let dir = delta / distance;
                if self.cover.nearest(eye, dir, distance) >= distance
                    && self.rotor.nearest(local_eye, inv * dir, distance) >= distance
                    && clouds.nearest(eye, dir, f32::INFINITY).is_infinite()
                {
                    clear += 1;
                }
            }
            self.sun_visibility = clear as f32 / 5.;
            self.sun_sample_in = 1. / 30.;
        }
        let target = focus.powi(3) * self.sun_visibility;
        self.glare += (target - self.glare) * (1. - (-dt * 8.).exp());
        (sun, sun.distance(eye) * 0.27 * self.glare)
    }
    fn random(&mut self) -> f32 {
        self.rng = self.rng.wrapping_mul(1664525).wrapping_add(1013904223);
        (self.rng >> 8) as f32 / 16777216.
    }
    fn flight(&mut self, index: usize, age: f32) -> Flight {
        if index >= MILL_PAIR_FIRST {
            let side = index - MILL_PAIR_FIRST;
            return Flight {
                age,
                route: Route::MillExit,
                duration: MILL_FLIGHT_SECONDS,
                direction: if side == 0 { -1. } else { 1. },
                phase: side as f32 * 0.25,
                ..Flight::default()
            };
        }
        let lane = (self.random() * 3.) as usize;
        let route = [
            Route::Cross,
            Route::Oak,
            Route::Window,
            Route::Climb,
            Route::Bale,
            Route::Dive,
            Route::FarPass,
            Route::FarPass,
            Route::MillLoop,
            Route::FarPass,
            Route::MillLoop,
            Route::FarPass,
            Route::FarPass,
            Route::MillLoop,
            Route::FarPass,
            Route::Dive,
        ][index];
        let duration = if index < SPECIES {
            3.9 + self.random() * 2.8
        } else {
            6.8 + self.random() * 3.5
        };
        Flight {
            route,
            age,
            lane,
            duration: if golden(index) {
                duration * 0.52
            } else {
                duration
            },
            direction: if self.random() < 0.5 { -1. } else { 1. },
            altitude: 1.65 + self.random() * (0.5 + 0.27 * DEPTH[lane]),
            phase: self.random() * std::f32::consts::TAU,
        }
    }
    pub fn start(&mut self) {
        self.falls.fill(None);
        self.seconds = ROUND_SECONDS;
        self.score = 0;
        self.haul_grams = 0;
        self.haul_finalized = false;
        self.ammo = [AMMO_CAPACITY; 2];
        self.unlimited_seconds = 0.;
        self.bonus_age = -BONUS_FIRST_DELAY;
        self.mill_window_age = -MILL_FIRST_DELAY;
        self.mill_pair_spent.fill(false);
        self.bolts.fill(None);
        self.reload_gesture = Default::default();
        self.next_bolt = 0;
        for (i, age) in [
            1.8,
            0.3,
            1.5,
            -0.9,
            -2.4,
            -2.1,
            2.4,
            4.8,
            1.65,
            3.6,
            5.5,
            0.75,
            2.9,
            4.25,
            1.15,
            2.65,
            -MILL_FIRST_DELAY,
            -MILL_FIRST_DELAY,
        ]
        .into_iter()
        .enumerate()
        {
            self.birds[i] = self.flight(i, age);
        }
    }
    /// Align the first shutter opening with a completed entry countdown.
    pub fn cue_opening_pair(&mut self) {
        self.mill_window_age = -0.65;
        for bird in &mut self.birds[MILL_PAIR_FIRST..] {
            bird.age = self.mill_window_age;
        }
    }

    pub fn finish_round(&mut self) {
        self.seconds = 0.;
        self.bolts.fill(None);
        self.unlimited_seconds = 0.;
        if !self.haul_finalized {
            self.score += self.haul_bonus();
            self.haul_finalized = true;
        }
    }

    pub fn haul_bonus(&self) -> u32 {
        self.haul_grams / 100
    }

    pub fn score_before_haul(&self) -> u32 {
        if self.haul_finalized {
            self.score - self.haul_bonus()
        } else {
            self.score
        }
    }

    pub fn haul_verdict(&self) -> &'static str {
        match self.haul_grams {
            0 => "I WEIGHED THE BREEZE",
            1..=999 => "MOSTLY FEATHERS",
            1_000..=4_999 => "FETCH ME A SACK",
            5_000..=14_999 => "FETCH ME THE CART",
            _ => "PUT WHEELS ON THE MILL",
        }
    }

    pub fn tick(&mut self, dt: f32) {
        for slot in &mut self.falls {
            if let Some(fall) = slot {
                fall.age += dt;
                if fall.age >= FALL_SECONDS {
                    *slot = None;
                }
            }
        }
        // The meadow keeps moving while the scale displays the final haul.
        self.animate_flights(dt);
        if self.seconds <= 0. {
            return;
        }
        let elapsed = dt.min(self.seconds);
        self.seconds = (self.seconds - dt).max(0.);
        self.unlimited_seconds = (self.unlimited_seconds - elapsed).max(0.);
        self.bonus_age += elapsed;
        if self.bonus_age >= BONUS_FLIGHT_SECONDS {
            self.bonus_age = (self.bonus_age - BONUS_FLIGHT_SECONDS)
                .rem_euclid(BONUS_FLIGHT_SECONDS + BONUS_REST_SECONDS)
                - BONUS_REST_SECONDS;
        }
        if self.seconds == 0. {
            self.finish_round();
        }
    }
    pub fn advance_rotor(&mut self, dt: f32) {
        self.rotor_angle = (self.rotor_angle + dt * 0.68).rem_euclid(std::f32::consts::TAU);
    }
    pub fn animate_flights(&mut self, dt: f32) {
        self.advance_rotor(dt);
        for bird in &mut self.birds[..MILL_PAIR_FIRST] {
            bird.age += dt;
        }
        self.mill_window_age += dt;
        if self.mill_window_age >= MILL_REPEAT_SECONDS - 1. {
            self.mill_window_age = (self.mill_window_age + 1.).rem_euclid(MILL_REPEAT_SECONDS) - 1.;
            self.mill_pair_spent.fill(false);
        }
        for (bird, spent) in self.birds[MILL_PAIR_FIRST..]
            .iter_mut()
            .zip(self.mill_pair_spent)
        {
            if !spent {
                bird.age = self.mill_window_age;
            }
        }
    }
    pub fn shutter_open(&self) -> f32 {
        ease((self.mill_window_age + 0.65) / 0.55)
            * (1. - ease((self.mill_window_age - MILL_FLIGHT_SECONDS - MILL_SILL_SECONDS) / 0.45))
    }
    pub fn shutter_pose(&self, index: usize) -> (Vec3, f32) {
        let side = if index == 0 { -1. } else { 1. };
        let yaw = side * SHUTTER_YAW * self.shutter_open();
        let hinge = MILL_WINDOW + Vec3::X * (side * SHUTTER_SIZE.x);
        let center = hinge + Quat::from_rotation_y(yaw) * Vec3::X * (-side * SHUTTER_SIZE.x * 0.5);
        (center, yaw)
    }
    pub fn bonus_position(&self) -> Option<Vec3> {
        if self.seconds <= 0.
            || self.unlimited_seconds > 0.
            || !(0. ..BONUS_FLIGHT_SECONDS).contains(&self.bonus_age)
        {
            return None;
        }
        let t = self.bonus_age / BONUS_FLIGHT_SECONDS;
        let angle = t * std::f32::consts::TAU;
        Some(Vec3::new(
            -4.5 + 9. * t,
            2.92 + 0.36 * (2. * angle).sin(),
            -5.9 + 0.7 * angle.cos(),
        ))
    }
    pub fn billboard_rotation(&self, center: Vec3, mirrored: bool, roll: f32) -> Vec3 {
        let sight = self.viewer - center;
        let yaw = sight.x.atan2(sight.z);
        let pitch = -sight.y.atan2(sight.x.hypot(sight.z));
        if mirrored ^ (sight.z < 0.) {
            Vec3::new(-pitch, yaw + std::f32::consts::PI, roll)
        } else {
            Vec3::new(pitch, yaw, roll)
        }
    }
    fn target(
        &self,
        origin: Vec3,
        dir: Vec3,
        masks: &[Mask],
        limit: f32,
    ) -> Option<(Option<Target>, f32)> {
        let mut nearest = [SIGN, POST]
            .into_iter()
            .filter_map(|solid| solid_distance(origin, dir, solid))
            .fold(limit, f32::min);
        for index in 0..2 {
            let (center, yaw) = self.shutter_pose(index);
            let inverse = Quat::from_rotation_y(-yaw);
            if let Some(distance) = solid_distance(
                inverse * (origin - center),
                inverse * dir,
                (Vec3::ZERO, SHUTTER_SIZE),
            ) {
                nearest = nearest.min(distance);
            }
        }
        let mut target = None;
        for (i, &bird) in self.birds.iter().enumerate() {
            if !bird.visible() {
                continue;
            }
            let center = bird.center();
            let normal = (self.viewer - center).normalize_or(Vec3::Z);
            let incidence = dir.dot(normal);
            if incidence.abs() < 1e-6 {
                continue;
            }
            let t = (center - origin).dot(normal) / incidence;
            if t <= 0. || t >= nearest {
                continue;
            }
            let local = (origin + dir * t - center) / bird.size();
            // Rotation and mirroring preserve the sprite square's bounding circle.
            if local.length_squared() > 0.5001 {
                continue;
            }
            let r = self.billboard_rotation(center, bird.mirrored(), bird.tilt());
            let basis = Quat::from_euler(glam::EulerRot::YXZ, r.y, r.x, r.z);
            let pixel = basis.conjugate() * local;
            let u = 0.5 + pixel.x;
            let v = 0.5 - pixel.y;
            if !(0.0..1.).contains(&u) || !(0.0..1.).contains(&v) {
                continue;
            }
            if masks[i % SPECIES].opaque(u, v, bird.frame()) {
                nearest = t;
                target = Some(Target::Bird(i));
            }
        }
        if let Some(center) = self.bonus_position() {
            let offset = center - origin;
            let along = offset.dot(dir);
            let radius_squared = BONUS_RADIUS * BONUS_RADIUS;
            let inside = radius_squared - (offset - dir * along).length_squared();
            if inside >= 0. {
                let half_chord = inside.sqrt();
                let distance = (along - half_chord).max(0.);
                if along + half_chord >= 0. && distance < nearest {
                    nearest = distance;
                    target = Some(Target::Bonus);
                }
            }
        }
        let inv = glam::Quat::from_rotation_z(-self.rotor_angle);
        let scenery = self.cover.nearest(origin, dir, nearest);
        let visible = self.rotor.nearest(inv * (origin - HUB), inv * dir, scenery);
        if visible < nearest {
            target = None;
        }
        (visible < limit).then_some((target, visible))
    }
    pub fn aim_distance(&self, origin: Vec3, dir: Vec3, masks: &[Mask]) -> Option<f32> {
        if self.seconds <= 0. || dir.z >= -0.001 {
            return None;
        }
        self.target(origin, dir, masks, f32::INFINITY)
            .map(|(_, t)| t)
    }
    pub fn reset_gesture(&mut self, hand: usize) {
        if let Some(gesture @ ReloadGesture::Lowered(_)) = self.reload_gesture.get_mut(hand) {
            *gesture = ReloadGesture::Raised;
        }
    }
    pub fn lower_to_reload(&mut self, hand: usize, dir_y: f32, dt: f32) -> bool {
        if self.seconds <= 0. || hand >= self.ammo.len() {
            return false;
        }
        if !dir_y.is_finite() || !dt.is_finite() {
            self.reset_gesture(hand);
            return false;
        }
        if dir_y >= RELOAD_RELEASE_Y {
            self.reload_gesture[hand] = ReloadGesture::Raised;
            return false;
        }
        let held = match self.reload_gesture[hand] {
            ReloadGesture::Raised if dir_y <= RELOAD_ENTER_Y => 0.,
            ReloadGesture::Lowered(held) => held,
            _ => return false,
        } + dt.max(0.);
        if held < RELOAD_HOLD_SECONDS {
            self.reload_gesture[hand] = ReloadGesture::Lowered(held);
            return false;
        }
        self.reload_gesture[hand] = ReloadGesture::Reloaded;
        let needs_ammo = self.ammo[hand] < AMMO_CAPACITY;
        self.ammo[hand] = AMMO_CAPACITY;
        needs_ammo
    }
    pub fn shoot(&mut self, hand: usize, muzzle: Vec3, dir: Vec3) -> bool {
        self.shoot_with_flick(hand, muzzle, dir, Vec3::ZERO)
    }

    pub fn shoot_with_flick(&mut self, hand: usize, muzzle: Vec3, dir: Vec3, flick: Vec3) -> bool {
        let unlimited = self.unlimited_seconds > 0.;
        if self.seconds <= 0.
            || self
                .ammo
                .get(hand)
                .is_none_or(|&ammo| ammo == 0 && !unlimited)
        {
            return false;
        }
        let Some(dir) = dir.try_normalize() else {
            return false;
        };
        if !muzzle.is_finite() {
            return false;
        }
        let Some(index) = (0..BOLT_COUNT)
            .map(|offset| (self.next_bolt + offset) % BOLT_COUNT)
            .find(|&index| self.bolts[index].is_none())
        else {
            return false;
        };
        self.bolts[index] = Some(Bolt {
            pos: muzzle,
            dir,
            hand,
            remaining: BOLT_RANGE,
            turn: dir.cross(flick).clamp_length_max(1.) * Bolt::MAX_CURVATURE,
        });
        self.next_bolt = (index + 1) % BOLT_COUNT;
        if !unlimited {
            self.ammo[hand] -= 1;
        }
        true
    }
    pub fn advance_bolts(
        &mut self,
        dt: f32,
        masks: &[Mask],
        mut on_hit: impl FnMut(usize, Vec3, u32),
    ) {
        self.advance_bolts_traced(
            dt,
            masks,
            |hand, pos, points, _| on_hit(hand, pos, points),
            |_, _, _| {},
        );
    }

    pub fn advance_bolts_traced(
        &mut self,
        dt: f32,
        masks: &[Mask],
        mut on_hit: impl FnMut(usize, Vec3, u32, u32),
        on_travel: impl FnMut(Bolt, f32, f32),
    ) {
        self.advance_bolts_traced_with_catch(
            dt,
            masks,
            |hand, point, points, percent, _| on_hit(hand, point, points, percent),
            on_travel,
        );
    }

    pub fn advance_bolts_traced_with_catch(
        &mut self,
        dt: f32,
        masks: &[Mask],
        mut on_hit: impl FnMut(usize, Vec3, u32, u32, Option<BirdCatch>),
        mut on_travel: impl FnMut(Bolt, f32, f32),
    ) {
        if self.seconds <= 0. || !dt.is_finite() || dt <= 0. {
            return;
        }
        for offset in 0..BOLT_COUNT {
            let index = (self.next_bolt + offset) % BOLT_COUNT;
            let Some(mut bolt) = self.bolts[index].take() else {
                continue;
            };
            let mut budget = (BOLT_SPEED * dt).min(bolt.remaining);
            let mut age = dt;
            while budget > 0. {
                let curved = bolt.turn != Vec3::ZERO && bolt.distance_travelled() < 12.;
                let step = if curved {
                    budget.min(1.2).min(12. - bolt.distance_travelled())
                } else {
                    budget
                };
                let mut segment = bolt;
                let mut chord = step;
                if curved {
                    let half_angle = bolt.turn.length() * step * 0.5;
                    let half_turn = glam::Quat::from_scaled_axis(bolt.turn * (step * 0.5));
                    segment.dir = half_turn * bolt.dir;
                    bolt.dir = (half_turn * segment.dir).normalize();
                    if half_angle > 0.00001 {
                        chord *= half_angle.sin() / half_angle;
                    }
                }
                if let Some((target, distance)) =
                    self.target(segment.pos, segment.dir, masks, chord.next_up())
                {
                    on_travel(segment, distance.min(chord), age);
                    let percent = bolt.score_percent();
                    let (points, catch) = match target {
                        Some(Target::Bird(index)) => {
                            let nutrition = self.nutrition(index);
                            let base_points = self.bird_base_points(index);
                            let points = self.score_bird(index, percent);
                            let catch = self.falls[index].map(|fall| BirdCatch {
                                index,
                                fall,
                                nutrition,
                                base_points,
                                points,
                                curve_percent: percent,
                            });
                            (points, catch)
                        }
                        Some(Target::Bonus) => {
                            self.unlimited_seconds = BONUS_SECONDS;
                            self.ammo = [AMMO_CAPACITY; 2];
                            self.bonus_age = -BONUS_REST_SECONDS;
                            (0, None)
                        }
                        None => (0, None),
                    };
                    on_hit(
                        bolt.hand,
                        segment.pos + segment.dir * distance,
                        points,
                        percent,
                        catch,
                    );
                    break;
                }
                on_travel(segment, chord, age);
                age -= step / BOLT_SPEED;
                bolt.pos += segment.dir * chord;
                bolt.remaining -= step;
                budget -= step;
                if budget <= 0. && bolt.remaining > 0. {
                    self.bolts[index] = Some(bolt);
                }
            }
        }
    }
    pub fn nutrition(&self, index: usize) -> [f32; 4] {
        let seed = self.seconds.to_bits() ^ self.score.rotate_left(9) ^ index as u32;
        catalog::nutrition(index, seed)
    }

    pub fn bird_base_points(&self, index: usize) -> u32 {
        catalog::base_points_at_depth(index, -self.birds[index].center().z)
    }

    pub(crate) fn score_bird(&mut self, i: usize, percent: u32) -> u32 {
        let bird = self.birds[i];
        let base = self.bird_base_points(i);
        let multiplier = if golden(i) {
            catalog::gold_multiplier()
        } else {
            1
        };
        let points = (base * multiplier * percent + 50) / 100;
        self.haul_grams += self.nutrition(i)[0] as u32;
        self.falls[i] = Some(Fall::new(bird));
        self.score += points;
        if i >= MILL_PAIR_FIRST {
            self.mill_pair_spent[i - MILL_PAIR_FIRST] = true;
            self.birds[i].age = -1.;
        } else {
            let wait = -FALL_SECONDS - self.random() * 2.5;
            self.birds[i] = self.flight(i, wait);
        }
        points
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn result_screen_keeps_birds_flying_with_the_score_closed() {
        for timeout in [true, false] {
            let mut game = Round::new(168);
            game.start();
            game.score_bird(2, 100);
            if timeout {
                game.seconds = 0.02;
                game.tick(0.02);
            } else {
                game.finish_round();
            }
            let score = game.score;
            let mass = game.haul_grams;
            let bird = game.birds[0];
            assert!(bird.visible());
            game.tick(0.21);
            assert!(game.birds[0].visible());
            assert!(game.birds[0].center().distance(bird.center()) > 0.01);
            assert_ne!(game.birds[0].frame(), bird.frame());
            assert!(!game.shoot(0, game.viewer, Vec3::NEG_Z));
            assert_eq!(
                (game.seconds, game.score, game.haul_grams),
                (0., score, mass)
            );
            game.start();
            assert_eq!((game.seconds, game.score, game.haul_grams), (60., 0, 0));
        }
    }

    #[test]
    fn peekers_loop_behind_the_mesh_and_emerge_into_clear_view() {
        let mut game = Round::new(168);
        game.start();
        let eye = Vec3::new(0., 1.58, 0.);
        for index in [1, 2, 4] {
            let mut bird = game.birds[index];
            for (progress, hidden) in [
                (0.01, true),
                (0.47, false),
                (0.96, true),
                (1.01, true),
                (1.47, false),
            ] {
                bird.age = progress * bird.duration;
                assert!(bird.visible());
                let ray = bird.center() - eye;
                assert_eq!(
                    game.cover.nearest(eye, ray.normalize(), ray.length()) < ray.length(),
                    hidden,
                    "slot {index} at {progress}"
                );
            }
        }
    }
    #[test]
    fn far_flock_is_present_throughout_a_round_and_wings_change_pose() {
        let mut game = Round::new(168);
        game.start();
        let mut phases = [0u16; COUNT];
        for _ in 0..600 {
            let previous = game.birds;
            game.tick(0.1);
            let distant = &game.birds[SPECIES..MILL_PAIR_FIRST];
            assert!(distant.iter().all(|bird| bird.visible()));
            for (i, bird) in game.birds.iter().enumerate() {
                if i < MILL_PAIR_FIRST {
                    assert_eq!(bird.age, previous[i].age + 0.1);
                }
                if bird.visible() {
                    phases[i] |= 1 << bird.frame();
                    assert!(bird.center().is_finite());
                }
            }
        }
        assert!(phases.iter().all(|bits| bits.count_ones() >= 12));
    }
    #[test]
    fn mill_shutters_cue_two_shootable_exits_on_each_cycle() {
        let mut game = Round::new(168);
        game.start();
        let pair = MILL_PAIR_FIRST..COUNT;
        let masks: Vec<_> = (0..SPECIES)
            .map(|_| Mask {
                width: 4,
                height: 4,
                alpha: vec![255; 16],
            })
            .collect();
        let closed = game.shutter_pose(0);
        assert_eq!(game.shutter_open(), 0.);
        game.tick(MILL_FIRST_DELAY - 0.4);
        assert!((0. ..1.).contains(&game.shutter_open()));
        assert!(game.shutter_open() > 0.);
        assert!(game.shutter_pose(0).0.z > closed.0.z);
        assert!(game.birds[pair.clone()].iter().all(|bird| !bird.visible()));

        game.tick(0.41);
        assert_eq!(game.shutter_open(), 1.);
        let travel = 0.15;
        let mut expected = Vec::new();
        for (hand, i) in pair.clone().enumerate() {
            let bird = game.birds[i];
            assert!(bird.visible());
            assert_eq!(bird.mirrored(), hand == 0);
            assert!((bird.center().x - MILL_WINDOW.x).abs() < 0.575);
            let arrival = Flight {
                age: bird.age + travel,
                ..bird
            }
            .center();
            let muzzle = Vec3::new(bird.direction * 0.2, 1.25, -0.15);
            assert!(game.shoot(hand, muzzle, arrival - muzzle));
            expected.push((hand, arrival, [37, 40][hand]));
        }
        game.tick(travel);
        let mut hits = Vec::new();
        game.advance_bolts(travel, &masks, |hand, point, points| {
            hits.push((hand, point, points));
        });
        hits.sort_by_key(|hit| hit.0);
        assert_eq!(hits.len(), expected.len());
        for ((hand, point, points), (expected_hand, arrival, award)) in
            hits.into_iter().zip(expected)
        {
            assert_eq!((hand, points), (expected_hand, award), "impact at {point}");
            assert!(point.abs_diff_eq(arrival, 1e-5));
        }
        assert_eq!(game.score, 77);
        assert!(game.falls[pair.clone()].iter().all(Option::is_some));
        assert!(game.birds[pair.clone()].iter().all(|bird| !bird.visible()));

        let closed_age = MILL_FLIGHT_SECONDS + MILL_SILL_SECONDS + 0.5;
        game.tick(closed_age - 0.16);
        assert_eq!(game.shutter_open(), 0.);
        assert!(game.birds[pair.clone()].iter().all(|bird| !bird.visible()));
        game.tick(MILL_REPEAT_SECONDS - closed_age + 0.01);
        assert_eq!(game.shutter_open(), 1.);
        assert!(game.birds[pair.clone()].iter().all(|bird| bird.visible()));
        assert!(game.falls[pair.clone()].iter().all(Option::is_none));
        let [left, right] = [game.birds[MILL_PAIR_FIRST], game.birds[COUNT - 1]];
        game.tick(0.8);
        assert!(game.birds[MILL_PAIR_FIRST].center().x < left.center().x - 1.);
        assert!(game.birds[COUNT - 1].center().x > right.center().x + 1.);
        game.birds[..MILL_PAIR_FIRST].fill(Flight::default());
        game.tick(MILL_FLIGHT_SECONDS * 0.5 - 0.86);
        let before_turn = game.birds;
        game.tick(0.10);
        let after_turn = game.birds;
        let origin = Vec3::new(0., 1.25, 0.);
        for i in pair.clone() {
            assert_ne!(before_turn[i].mirrored(), after_turn[i].mirrored());
            assert!(before_turn[i].center().distance(after_turn[i].center()) < 0.1);
            let dir = (after_turn[i].center() - origin).normalize();
            assert_eq!(
                game.target(origin, dir, &masks, BOLT_RANGE)
                    .and_then(|(target, _)| target),
                Some(Target::Bird(i))
            );
        }
        game.tick(MILL_FLIGHT_SECONDS * 0.5 - 0.05 + MILL_SILL_SECONDS - 0.01);
        for bird in &game.birds[pair.clone()] {
            assert!(bird.visible());
            let delta = bird.center() - origin;
            assert!(
                game.cover
                    .nearest(origin, delta.normalize(), delta.length())
                    < delta.length()
            );
        }
        game.tick(0.02);
        assert!(game.birds[pair.clone()].iter().all(|bird| !bird.visible()));
        game.start();
        assert_eq!(game.shutter_open(), 0.);
        assert!(game.birds[pair].iter().all(|bird| !bird.visible()));
    }

    #[test]
    fn mill_shutters_block_projectiles_at_their_rotated_positions() {
        let mut game = Round::new(168);
        game.start();
        game.birds.fill(Flight::default());
        game.rotor = Cover::load(&[]);
        for time in [0., MILL_FIRST_DELAY - 0.36] {
            game.tick(time);
            for index in 0..2 {
                let center = game.shutter_pose(index).0;
                let muzzle = Vec3::new(0., 1.25, 0.);
                assert!(game.shoot(index, muzzle, center - muzzle));
                let mut hit = None;
                game.advance_bolts(0.2, &[], |_, point, points| hit = Some((point, points)));
                let (point, points) = hit.unwrap();
                assert_eq!(points, 0);
                assert!(
                    (center - point).length() < 0.15,
                    "impact {point}, leaf {center}"
                );
            }
        }
    }
    #[test]
    fn free_fliers_turn_back_continuously_and_remain_targets() {
        let mut game = Round::new(168);
        game.start();
        let flights = game.birds;
        game.cover = Cover::load(&[]);
        game.rotor = Cover::load(&[]);
        let masks: Vec<_> = (0..SPECIES)
            .map(|_| Mask {
                width: 1,
                height: 1,
                alpha: vec![255; 16],
            })
            .collect();
        let eye = Vec3::new(0., 1.58, 0.);
        for (index, bird) in flights.into_iter().enumerate() {
            if !bird.route.shuttles() {
                continue;
            }
            game.birds.fill(Flight::default());
            for turn in [bird.duration, 2. * bird.duration] {
                let [before, at, after] =
                    [turn - 0.04, turn, turn + 0.04].map(|age| Flight { age, ..bird });
                let approach = at.center() - before.center();
                let departure = after.center() - at.center();
                assert!(approach.x * departure.x < 0.);
                assert!(approach.z * departure.z > 0.);
                assert!(approach.length() < 0.1 && departure.length() < 0.1);
                assert_eq!(before.mirrored(), approach.x < 0.);
                assert_eq!(after.mirrored(), departure.x < 0.);
                assert!(at.tilt().abs() < 1e-5);
                for flight in [before, at, after] {
                    game.birds[index] = flight;
                    let direction = (flight.center() - eye).normalize();
                    let hit = game.target(eye, direction, &masks, BOLT_RANGE);
                    assert_eq!(
                        hit.and_then(|(target, _)| target),
                        Some(Target::Bird(index))
                    );
                }
            }
        }
    }
    #[test]
    fn side_view_hits_only_visible_sprite_pixels() {
        let mut game = Round::new(5);
        let masks: Vec<_> = (0..SPECIES)
            .map(|_| Mask {
                width: 8,
                height: 4,
                alpha: [0, 255].repeat(16),
            })
            .collect();
        for direction in [-1., 1.] {
            let bird = Flight {
                route: Route::Cross,
                age: 2.,
                duration: 4.,
                lane: 0,
                direction,
                altitude: 2.,
                phase: -4.8,
            };
            game.birds[0] = bird;
            let center = bird.center();
            for offset in [Vec3::new(2., 0., 0.), Vec3::new(-2., 1., -0.5)] {
                game.viewer = center + offset;
                let r = game.billboard_rotation(center, bird.mirrored(), bird.tilt());
                let basis = Quat::from_euler(glam::EulerRot::YXZ, r.y, r.x, r.z);
                assert!((basis * Vec3::Z).dot(offset.normalize()).abs() > 0.99999);
                for (u, opaque) in [(-0.25, false), (0.25, true)] {
                    let point = center + basis * Vec3::X * (bird.size() * u);
                    let dir = (point - game.viewer).normalize();
                    let hit = game.target(game.viewer, dir, &masks, BOLT_RANGE);
                    assert_eq!(
                        hit.and_then(|(target, _)| target),
                        opaque.then_some(Target::Bird(0))
                    );
                }
            }
        }
    }

    #[test]
    fn bolts_reach_the_nearest_opaque_bird_after_travelling() {
        let mut game = Round::new(5);
        game.start();
        let masks: Vec<_> = (0..COUNT)
            .map(|_| Mask {
                width: 8,
                height: 4,
                alpha: [0, 255].repeat(16),
            })
            .collect();
        game.birds.fill(Flight::default());
        for i in 0..2 {
            game.birds[i] = Flight {
                route: Route::Cross,
                age: 2.,
                duration: 4.,
                lane: 2 - i * 2,
                direction: 1.,
                altitude: 2.,
                phase: -4.8,
            };
        }
        let origin = Vec3::new(0.1, 2., 0.);
        // Through a transparent feather pixel the ray can reach the barn behind the bird.
        let through = game.target(Vec3::new(-0.1, 2., 0.), Vec3::NEG_Z, &masks, f32::INFINITY);
        assert!(through.and_then(|(bird, _)| bird).is_none());
        let near = game.aim_distance(origin, Vec3::NEG_Z, &masks).unwrap();
        assert!(game.shoot(0, origin, Vec3::NEG_Z * 2.));
        assert!(game.shoot(1, origin, Vec3::NEG_Z));
        assert_eq!(game.ammo, [5, 5]);
        game.advance_bolts(1. / 120., &masks, |_, _, _| panic!("arrived too early"));
        for bolt in game.bolts.iter().flatten() {
            assert!(bolt.pos.abs_diff_eq(origin + Vec3::NEG_Z * 1.2, 1e-6));
        }
        let mut hits = Vec::new();
        game.advance_bolts(0.02, &masks, |hand, pos, points| {
            hits.push((hand, pos, points))
        });
        assert_eq!(hits, [(0, origin + Vec3::NEG_Z * near, 8)]);
        assert_eq!(game.bolts.iter().flatten().count(), 1);
        game.advance_bolts(0.1, &masks, |hand, _, points| {
            assert_eq!((hand, points), (1, 25));
        });
        assert_eq!(game.score, 33);
        let impact = game.falls[1].unwrap();
        assert_eq!(impact.pose().0, impact.bird.center());
        assert!(!game.birds[1].visible());
        game.tick(0.12);
        assert!(game.falls[1].unwrap().pose().0.y > impact.center.y);
        game.tick(0.46);
        let (center, roll, _, _) = game.falls[1].unwrap().pose();
        assert!(center.y < impact.center.y && roll.abs() > 1.5);
        game.tick(0.05);
        assert_eq!(game.falls[1].unwrap().pose().2, FEATHER_FIRST_SCENE);
        game.tick(1.29);
        assert_eq!(game.falls[1].unwrap().pose().2, FEATHER_FIRST_SCENE + 39);
        assert!(!game.birds[1].visible());
        game.tick(0.04);
        assert!(game.falls.iter().all(Option::is_none));
        assert!(!game.birds[1].visible());
        assert!(game.bolts.iter().all(Option::is_none));
    }

    #[test]
    fn flick_requires_continuous_fast_hand_travel_before_the_trigger() {
        for hz in [60., 72., 90., 120.] {
            let dt = 1. / hz;
            let sweep = |speed: f32, duration: f32| {
                let mut flick = Flick::default();
                let mut bend = Vec3::ZERO;
                for i in 0..=(duration * hz) as usize {
                    bend = flick.sample(
                        Vec3::X * (i as f32 * dt * speed),
                        Vec3::ZERO,
                        Vec3::NEG_Z,
                        dt,
                    );
                }
                bend
            };
            assert_eq!(sweep(0.7, 0.55), Vec3::ZERO);
            assert_eq!(sweep(2.5, 0.12), Vec3::ZERO);
            assert_eq!(sweep(0.98, 0.20), Vec3::ZERO);
            assert!(sweep(1.7, 0.26).x > 0.95);
            assert!(sweep(-1.7, 0.26).x < -0.95);

            let mut wrist = Flick::default();
            let mut body = Flick::default();
            let mut stroke = Flick::default();
            for i in 0..=(0.30 * hz) as usize {
                let t = i as f32 * dt;
                let arm = Vec3::X * (1.7 * t);
                let aim = glam::Quat::from_rotation_y(3. * t) * Vec3::NEG_Z;
                assert_eq!(wrist.sample(Vec3::ZERO, Vec3::ZERO, aim, dt), Vec3::ZERO);
                assert_eq!(body.sample(arm, arm, aim, dt), Vec3::ZERO);
                stroke.sample(arm, Vec3::ZERO, Vec3::NEG_Z, dt);
            }
            let end = stroke.last.unwrap().0;
            let mut stop = stroke;
            assert_eq!(stop.sample(end, Vec3::ZERO, Vec3::NEG_Z, dt), Vec3::ZERO);
            let mut drift = stroke;
            assert_eq!(
                drift.sample(end + Vec3::X * (0.4 * dt), Vec3::ZERO, Vec3::NEG_Z, dt),
                Vec3::ZERO
            );
            // Fire in motion and then with the same controller held still.
            let mut natural = Flick::default();
            let mut x = 0.;
            let mut peak_bend = Vec3::ZERO;
            for i in 0..=(0.26 * hz) as usize {
                x += 1.65 * (std::f32::consts::PI * i as f32 * dt / 0.26).sin() * dt;
                let bend = natural.sample(Vec3::X * x, Vec3::ZERO, Vec3::NEG_Z, dt);
                if bend.length_squared() > peak_bend.length_squared() {
                    peak_bend = bend;
                }
            }
            let mut game = Round::new(1);
            game.start();
            assert!(game.shoot_with_flick(0, Vec3::ZERO, Vec3::NEG_Z, peak_bend));
            assert!(game.bolts[0].unwrap().turn.length() > 0.0125);
            let settled = natural.sample(Vec3::X * x, Vec3::ZERO, Vec3::NEG_Z, dt);
            assert!(game.shoot_with_flick(0, Vec3::ZERO, Vec3::NEG_Z, settled));
            assert_eq!(game.bolts[1].unwrap().turn, Vec3::ZERO);
            assert_eq!(
                stroke.sample(end - Vec3::X * (1.7 * dt), Vec3::ZERO, Vec3::NEG_Z, dt),
                Vec3::ZERO
            );
        }
    }

    #[test]
    fn reload_draw_curves_up_after_a_fast_lift_or_pitch() {
        for hz in [60., 72., 90., 120.] {
            let dt = 1. / hz;
            let replay = |needs_ammo: bool, lift: f32, pitch: f32, duration: f32| {
                let mut game = Round::new(1);
                game.start();
                if needs_ammo {
                    assert!(game.shoot(0, Vec3::ZERO, Vec3::NEG_Z));
                }
                let mut flick = Flick::default();
                let down = -55_f32.to_radians();
                let mut aim = Quat::from_rotation_x(down) * Vec3::NEG_Z;
                let mut reloads = 0;
                for _ in 0..(0.40 * hz) as usize {
                    if game.lower_to_reload(0, aim.y, dt) {
                        flick.after_reload();
                        reloads += 1;
                    }
                    assert_eq!(flick.sample(Vec3::ZERO, Vec3::ZERO, aim, dt), Vec3::ZERO);
                }
                assert_eq!(reloads, usize::from(needs_ammo));

                let frames = (duration * hz).round() as usize;
                let mut hand = Vec3::ZERO;
                let mut upward_turn: f32 = 0.;
                for frame in 1..=frames {
                    let progress = ease(frame as f32 / frames as f32);
                    hand = Vec3::Y * (lift * progress);
                    aim = Quat::from_rotation_x(down + pitch.to_radians() * progress) * Vec3::NEG_Z;
                    assert!(!game.lower_to_reload(0, aim.y, dt));
                    let bend = flick.sample(hand, Vec3::ZERO, aim, dt);
                    upward_turn =
                        upward_turn.max(aim.cross(bend).cross(aim).y * Bolt::MAX_CURVATURE);
                }
                let settled = flick.sample(hand, Vec3::ZERO, aim, dt);
                assert!(game.shoot_with_flick(0, hand, aim, settled));
                assert_eq!(game.bolts.iter().flatten().last().unwrap().turn, Vec3::ZERO);
                upward_turn
            };
            assert!(replay(true, 0., 55., 0.20) > 0.012, "{hz} Hz fast pitch");
            assert!(replay(true, 0.24, 21., 0.20) > 0.010, "{hz} Hz hand lift");
            assert_eq!(replay(true, 0.24, 55., 0.92), 0., "{hz} Hz slow lift");
            assert_eq!(replay(false, 0., 55., 0.20), 0., "{hz} Hz full ammo");
        }
    }

    #[test]
    fn curved_trail_and_collision_agree_across_frame_rates() {
        let fire = |strength: f32, hz: f32| {
            let mut game = Round::new(5);
            game.start();
            game.birds.fill(Flight::default());
            // Aim past the right edge of the sign. Only a leftward arc can hit it.
            let start = Vec3::new(0.98, SIGN.0.y, 0.);
            assert!(game.shoot_with_flick(0, start, Vec3::NEG_Z, Vec3::X * strength));
            let mut impact = None;
            let mut trail = start;
            for _ in 0..(hz * 0.04).ceil() as usize {
                game.advance_bolts_traced(
                    1. / hz,
                    &[],
                    |_, p, _, _| impact = Some(p),
                    |bolt, length, _| {
                        assert!(bolt.pos.distance(trail) < 0.001);
                        trail = bolt.pos + bolt.dir * length;
                    },
                );
                if impact.is_some() {
                    break;
                }
            }
            if let Some(hit) = impact {
                assert!(hit.distance(trail) < 0.001);
            }
            impact
        };
        assert!(fire(0., 120.).is_none());
        assert!(fire(1., 120.).is_none());
        assert!(fire(-1., 120.).unwrap().distance(fire(-1., 72.).unwrap()) < 0.02);
    }

    #[test]
    fn two_bolts_at_one_bird_only_score_and_catch_once() {
        let mut game = Round::new(5);
        game.start();
        game.cover = Cover::load(&[]);
        game.rotor = Cover::load(&[]);
        game.birds.fill(Flight::default());
        let index = 1;
        game.birds[index] = Flight {
            route: Route::Cross,
            age: 2.,
            duration: 4.,
            lane: 0,
            direction: 1.,
            altitude: 2.,
            phase: -4.8,
        };
        let masks: Vec<_> = (0..SPECIES)
            .map(|_| Mask {
                width: 4,
                height: 4,
                alpha: vec![255; 16],
            })
            .collect();
        let muzzle = Vec3::new(0.1, 2., 0.);
        let aim = game.birds[index].center() - muzzle;
        let expected_nutrition = game.nutrition(index);
        assert!(game.shoot(0, muzzle, aim));
        assert!(game.shoot(1, muzzle, aim));

        let mut catches = Vec::new();
        game.advance_bolts_traced_with_catch(
            0.1,
            &masks,
            |_, _, points, _, catch| {
                if let Some(catch) = catch {
                    catches.push((points, catch));
                } else {
                    assert_eq!(points, 0);
                }
            },
            |_, _, _| {},
        );

        assert_eq!(catches.len(), 1);
        let (points, catch) = catches[0];
        assert_eq!(game.score, points);
        assert!(points > 0);
        assert_eq!(catch.index, index);
        assert_eq!(catch.nutrition, expected_nutrition);
        assert_eq!(catch.points, points);
        assert_eq!(catch.base_points, points);
        assert_eq!(catch.curve_percent, 100);
        assert!(game.falls[index].is_some());
        assert!(!game.birds[index].visible());
    }

    #[test]
    fn bolts_stop_at_cover_and_expire_at_maximum_range() {
        let mut game = Round::new(5);
        game.start();
        game.birds.fill(Flight::default());
        let origin = Vec3::new(0., SIGN.0.y, 0.);
        assert!(game.shoot(1, origin, Vec3::NEG_Z));
        let mut hit = None;
        let mut trail_end = None;
        game.advance_bolts_traced(
            0.5,
            &[],
            |hand, pos, points, _| hit = Some((hand, pos, points)),
            |bolt, step, _| trail_end = Some(bolt.pos + bolt.dir * step),
        );

        let (hand, pos, points) = hit.unwrap();
        assert_eq!(trail_end, Some(pos));
        assert_eq!((hand, points), (1, 0));
        assert!((pos.z - (SIGN.0.z + SIGN.1.z * 0.5)).abs() < 1e-6);
        assert_eq!(game.score, 0);
        assert!(game.bolts.iter().all(Option::is_none));
        assert!(game.shoot(0, Vec3::Y * 40., Vec3::Y));
        game.advance_bolts(0.2, &[], |_, _, _| {
            panic!("unexpected cover above the scene")
        });
        assert!(game.bolts.iter().any(Option::is_some));
        game.advance_bolts(0.05, &[], |_, _, _| {
            panic!("unexpected cover above the scene")
        });
        assert!(game.bolts.iter().all(Option::is_none));
    }

    #[test]
    fn gold_birds_fly_faster_and_score_triple_on_a_bolt_hit() {
        assert_eq!(
            (0..COUNT).filter(|&i| golden(i)).collect::<Vec<_>>(),
            [14, 15]
        );
        let mut game = Round::new(168);
        let mut same_seed = Round::new(168);
        let regular = same_seed.flight(6, 0.);
        let gold = game.flight(14, 0.);
        assert!(matches!(
            (regular.route, gold.route),
            (Route::FarPass, Route::FarPass)
        ));
        assert!(gold.center().abs_diff_eq(regular.center(), 1e-6));
        let advanced = |bird: Flight| Flight { age: 1., ..bird }.center();
        assert!(
            advanced(gold).distance(gold.center()) > advanced(regular).distance(regular.center())
        );

        game.start();
        game.cover = Cover::load(&[]);
        game.rotor = Cover::load(&[]);
        game.birds.fill(Flight::default());
        game.birds[14] = Flight {
            age: gold.duration * 0.5,
            ..gold
        };
        let masks: Vec<_> = (0..SPECIES)
            .map(|_| Mask {
                width: 4,
                height: 4,
                alpha: vec![255; 16],
            })
            .collect();
        let eye = Vec3::Y * 1.58;
        let ray = game.birds[14].center() - eye;
        // A curved shot carries its own reward through the hit and popup callback.
        for (index, strength, percent, expected) in [
            (0, 0., 100, 25),
            (0, -0.375, 250, 63),
            (0, 0.5, 300, 75),
            (0, 1., 500, 125),
            (14, -1., 500, 480),
            (14, 2., 500, 480),
        ] {
            let mut curved = Round::new(5);
            curved.start();
            curved.birds.fill(Flight::default());
            curved.birds[index] = game.birds[14];
            let muzzle = curved.birds[index].center() + Vec3::Z * 0.5;
            assert!(curved.shoot_with_flick(0, muzzle, Vec3::NEG_Z, Vec3::X * strength));
            let mut award = None;
            curved.advance_bolts_traced(
                0.1,
                &masks,
                |_, _, points, multiplier| {
                    award = Some((points, multiplier));
                },
                |_, _, _| {},
            );
            assert_eq!(award, Some((expected, percent)));
            assert_eq!(curved.score, expected);
        }
        assert!(game.shoot(0, eye, ray));
        let mut award = None;
        game.advance_bolts(0.2, &masks, |_, _, points| award = Some(points));
        assert_eq!(award, Some(96));
        assert_eq!(game.score, 96);
        assert!(game.falls[14].is_some());
        assert!(!game.birds[14].visible());
        game.tick(FALL_SECONDS + 2.5);
        assert!(game.birds[14].visible());
    }

    #[test]
    fn bonus_aim_and_swept_bolt_respect_cover_and_award_unlimited_ammo() {
        let mut game = Round::new(5);
        game.start();
        game.birds.fill(Flight::default());
        assert!(game.bonus_position().is_none());
        game.tick(BONUS_FIRST_DELAY);
        let start = game.bonus_position().unwrap();
        game.tick(BONUS_FLIGHT_SECONDS * 0.5);
        let center = game.bonus_position().unwrap();
        assert!(center.x > start.x + 4.);

        let eye = Vec3::Y * 1.58;
        let eye_ray = center - eye;
        let sight = game.aim_distance(eye, eye_ray.normalize(), &[]).unwrap();
        assert!((sight - (eye_ray.length() - BONUS_RADIUS)).abs() < 1e-5);

        game.cover = Cover::load(&[]);
        game.rotor = Cover::load(&[]);
        let behind_cover = center + (SIGN.0 - center) * 2.;
        let covered_ray = (center - behind_cover).normalize();
        let cover_distance = game.aim_distance(behind_cover, covered_ray, &[]).unwrap();
        assert!(cover_distance < center.distance(behind_cover) - BONUS_RADIUS);
        assert!(game.shoot(0, behind_cover, covered_ray));
        game.advance_bolts(0.1, &[], |_, _, points| assert_eq!(points, 0));
        assert_eq!(game.unlimited_seconds, 0.);
        assert_eq!(game.bonus_position(), Some(center));

        let muzzle = center + Vec3::Z * 4.;
        assert!(game
            .aim_distance(muzzle + Vec3::X * (BONUS_RADIUS + 0.01), Vec3::NEG_Z, &[])
            .is_none());
        let distance = game.aim_distance(muzzle, Vec3::NEG_Z, &[]).unwrap();
        assert!((distance - (4. - BONUS_RADIUS)).abs() < 1e-5);
        game.ammo = [0, 2];
        game.score = 15;
        assert!(game.shoot(1, muzzle, Vec3::NEG_Z));
        assert_eq!(game.ammo, [0, 1]);
        game.advance_bolts(0.01, &[], |_, _, _| panic!("arrived too early"));
        let mut hit = None;
        game.advance_bolts(0.03, &[], |hand, pos, points| {
            hit = Some((hand, pos, points))
        });
        let (hand, pos, points) = hit.unwrap();
        assert_eq!((hand, points), (1, 0));
        assert!(pos.abs_diff_eq(muzzle + Vec3::NEG_Z * distance, 1e-6));
        assert_eq!(game.score, 15);
        assert!(game.bonus_position().is_none());
        assert_eq!(game.unlimited_seconds, 10.);
        assert_eq!(game.ammo, [AMMO_CAPACITY; 2]);

        for hand in 0..2 {
            for _ in 0..=AMMO_CAPACITY {
                assert!(game.shoot(hand, Vec3::Y * 40., Vec3::Y));
                game.advance_bolts(0.25, &[], |_, _, _| panic!("unexpected cover"));
            }
            assert!(!game.lower_to_reload(hand, -0.8, 0.15));
        }
        game.tick(9.75);
        assert_eq!(game.unlimited_seconds, 0.25);
        assert_eq!(game.ammo, [AMMO_CAPACITY; 2]);
        game.tick(0.25);
        assert_eq!(game.unlimited_seconds, 0.);
        assert!(game.shoot(0, muzzle, Vec3::NEG_Z));
        assert_eq!(game.ammo, [AMMO_CAPACITY - 1, AMMO_CAPACITY]);
        game.tick(BONUS_REST_SECONDS - BONUS_SECONDS);
        assert_eq!(game.bonus_position(), Some(start));
        game.start();
        assert!(game.bonus_position().is_none());
        assert_eq!(game.unlimited_seconds, 0.);
    }

    #[test]
    fn each_hand_reloads_once_per_deliberate_lowering() {
        let mut game = Round::new(5);
        game.start();
        for _ in 0..AMMO_CAPACITY {
            assert!(game.shoot(0, Vec3::ZERO, Vec3::NEG_Z));
        }
        assert!(!game.shoot(0, Vec3::ZERO, Vec3::NEG_Z));
        assert!(game.shoot(1, Vec3::ZERO, Vec3::NEG_Z));
        game.tick(1.2);
        assert_eq!(game.ammo, [0, 5]);
        assert!(!game.lower_to_reload(0, -0.71, 0.2));
        assert!(!game.lower_to_reload(0, -0.8, 0.1));
        game.reset_gesture(0);
        assert!(!game.lower_to_reload(0, -0.8, 0.1));
        assert!(!game.lower_to_reload(0, -0.71, 0.019));
        assert!(game.lower_to_reload(0, -0.71, 0.002));
        assert_eq!(game.ammo, [6, 5]);
        assert!(game.shoot(0, Vec3::ZERO, Vec3::NEG_Z));
        assert!(!game.lower_to_reload(0, -0.8, 0.2));
        game.reset_gesture(0);
        assert!(!game.lower_to_reload(0, -0.8, 0.08));
        assert!(!game.lower_to_reload(0, -0.6, 0.2));
        assert!(game.lower_to_reload(0, -0.8, 0.12));
        assert!(game.lower_to_reload(1, -0.8, 0.12));
        assert_eq!(game.ammo, [6, 6]);
        game.tick(60.);
        assert!(!game.shoot(0, Vec3::ZERO, Vec3::NEG_Z));
        assert!(game.bolts.iter().all(Option::is_none));
        game.start();
        assert_eq!((game.score, game.seconds, game.ammo), (0, 60., [6, 6]));
    }
}
