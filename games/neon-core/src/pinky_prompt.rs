//! World-space lettering emitted by Pinky. The flight path stays put as the viewer turns.
use glam::{EulerRot, Mat4, Quat, Vec3};
use webgpu_wasm::{audio::AudioScene, scene::SceneManager, xp_drink::DrinkCarrier};

const RISE: f32 = 2.0;
const SCATTER: f32 = 0.70;
const MIN_MEOW_INTERVAL: f64 = 3.;
const MAX_MEOW_INTERVAL: f64 = 5.;

#[derive(Clone, Copy, PartialEq)]
enum Request {
    Pet,
    Drink,
    Praise,
    Cuddle,
}

impl Request {
    fn artwork(self) -> usize {
        match self {
            Self::Pet => 0,
            Self::Drink => 1,
            Self::Praise | Self::Cuddle => 2,
        }
    }
}

struct Flight {
    origin: Vec3,
    top: Vec3,
    kind: Request,
    age: f32,
}

impl Flight {
    fn new(kind: Request, origin: Vec3, head: Mat4) -> Self {
        let eye = head.w_axis.truncate();
        let forward = (-head.z_axis.truncate()).with_y(0.);
        // Near a vertical gaze the projected forward direction is unstable.
        let forward = if forward.length_squared() > 0.04 {
            forward.normalize()
        } else {
            Vec3::Y
                .cross(head.x_axis.truncate())
                .try_normalize()
                .unwrap_or(Vec3::NEG_Z)
        };
        let right = forward.cross(Vec3::Y);
        let side = (origin - eye).dot(right).clamp(-0.38, 0.38);
        let top = eye + forward * 1.30 + right * side;
        Self {
            origin,
            top,
            kind,
            age: 0.,
        }
    }

    fn position(&self) -> Vec3 {
        let t = (self.age / RISE).clamp(0., 1.);
        // Rise quickly into the fruit lane and slow enough to read the lettering.
        self.origin.lerp(self.top, 1. - (1. - t).powi(2))
    }
}

pub(super) struct PinkyPrompt {
    cat: u32,
    // Intact word and three prebuilt pieces for each caption, reused across visits.
    panels: [[u32; 4]; 3],
    seen: Option<(u32, Request)>,
    until_meow: f64,
    cadence_seed: u32,
    flight: Option<Flight>,
}

impl PinkyPrompt {
    pub fn new(scene: &mut SceneManager, cat: u32) -> Result<Self, String> {
        let panels = [
            super::pinky_ink::load(scene, super::pinky_ink::PET)?,
            super::pinky_ink::load(scene, super::pinky_ink::BOOST)?,
            super::pinky_ink::load(scene, super::pinky_ink::PRAISE)?,
        ];
        Ok(Self {
            cat,
            panels,
            seen: None,
            until_meow: 0.,
            cadence_seed: cat,
            flight: None,
        })
    }

    pub fn hide(&mut self, scene: &mut SceneManager) {
        if let Some(flight) = self.flight.take() {
            for id in self.panels[flight.kind.artwork()] {
                scene.set_object_position(id, super::game::HIDDEN);
            }
        }
    }

    pub fn update(
        &mut self,
        scene: &mut SceneManager,
        audio: &mut AudioScene,
        head: Mat4,
        dt: f32,
        offer: Option<DrinkCarrier>,
    ) {
        let eye = head.w_axis.truncate();
        let event = match offer {
            Some(c) => Some((c.visit.1, Request::Drink)),
            None => scene
                .pet_praise(self.cat)
                .map(|id| (id, Request::Praise))
                .or_else(|| {
                    scene
                        .pet_cuddle_praise(self.cat)
                        .map(|id| (id, Request::Cuddle))
                })
                .or_else(|| scene.pet_invitation(self.cat).map(|id| (id, Request::Pet))),
        };
        if let Some(key) = event {
            let first = self.seen != Some(key);
            self.until_meow -= f64::from(dt);
            if first || (key.1 != Request::Praise && self.until_meow <= 0.) {
                if let Some(origin) = scene.pet_mouth_position(self.cat, eye) {
                    self.hide(scene);
                    self.seen = Some(key);
                    self.flight = Some(Flight::new(key.1, origin, head));
                    audio.emit("cat_meow", Some(origin.to_array()), 0.6, 1., 3);
                    self.cadence_seed = self
                        .cadence_seed
                        .wrapping_mul(1_664_525)
                        .wrapping_add(1_013_904_223);
                    let fraction = f64::from(self.cadence_seed) / f64::from(u32::MAX);
                    self.until_meow =
                        MIN_MEOW_INTERVAL + (MAX_MEOW_INTERVAL - MIN_MEOW_INTERVAL) * fraction;
                }
            }
        }
        let Some(flight) = self.flight.as_mut() else {
            return;
        };
        if flight.age >= RISE + SCATTER || (flight.kind == Request::Drink && offer.is_none()) {
            self.hide(scene);
            return;
        }
        if flight.age < RISE {
            // A crouch changes the landing height; turning never moves its world-space lane.
            flight.top.y += (eye.y - flight.top.y) * (1. - (-8. * dt).exp());
        }
        let pos = flight.position();
        let towards = (eye - pos).normalize_or_zero();
        let yaw = towards.x.atan2(towards.z);
        let pitch = -towards.y.atan2(towards.x.hypot(towards.z));
        let face = Quat::from_euler(EulerRot::YXZ, yaw, pitch, 0.);
        let [word, left, center, right] = self.panels[flight.kind.artwork()];
        if flight.age < RISE {
            let size = 0.4 + 0.6 * (flight.age / 0.42).min(1.);
            scene.set_object_transform(word, pos, Vec3::new(pitch, yaw, 0.), Vec3::splat(size));
        } else {
            scene.set_object_position(word, super::game::HIDDEN);
            let t = ((flight.age - RISE) / SCATTER).min(1.);
            for (id, side) in [(left, -1.0f32), (center, 0.), (right, 1.)] {
                // Shrink around each group's own ink, then fan the pieces away.
                let pivot = Vec3::X * side * 0.13;
                let roll = side * t * 0.55;
                let scale = 1. - t * t;
                let offset = Vec3::new(side * 0.17, 0.075 + (1. - side.abs()) * 0.10, 0.) * t;
                let drift = pivot + offset - Quat::from_rotation_z(roll) * pivot * scale;
                scene.set_object_transform(
                    id,
                    pos + face * drift,
                    Vec3::new(pitch, yaw, roll),
                    Vec3::splat(scale),
                );
            }
        }
        flight.age += dt;
    }
}
