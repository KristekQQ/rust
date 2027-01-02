//! Spectator playback. Interpolate two rendered poses, never the contacts,
//! skill decisions or positions used by the fixed-step simulation.
#[cfg(any(test, target_arch = "wasm32"))]
use super::SpectatorFrame;
use super::{turn, Duel, SceneManager, Setup, H, PI};
use crate::{gltf_model::NodeTrs, rim_game::duel::BladeSkills, scene::Transform};
use glam::{EulerRot, Quat, Vec3};

fn ease(x: f32) -> f32 {
    let t = x.clamp(0., 1.);
    (t * t * t * (10. + t * (6. * t - 15.))).clamp(0., 1.)
}

// Keep only the last 67 ms of the real tip path, in world space.
// A new hand, lost swing or parry cannot bridge into the next stroke.
#[derive(Default)]
pub(super) struct TipTrace {
    hand: Option<usize>,
    path: [Vec3; 7],
}
impl TipTrace {
    pub(super) fn sample(&mut self, sample: Option<(usize, Vec3, Vec3)>) {
        let Some((i, from, to)) = sample else {
            self.hand = None;
            return;
        };
        if self.hand != Some(i) {
            self.path.fill(from);
        }
        self.hand = Some(i);
        self.path.rotate_left(1);
        self.path[6] = to;
    }
}

/// The trail and its hand stay together through frame interpolation.
#[derive(Clone, Copy)]
pub(crate) struct BladeTrace {
    pub weapon: u32,
    pub grip: Vec3,
    pub tips: [Vec3; 3],
}

#[cfg(any(test, target_arch = "wasm32"))]
#[derive(Clone, Copy)]
pub(crate) struct Approach {
    pub blade: BladeTrace,
    pub vp: glam::Mat4,
    pub clock: f32,
    pub aspect: f32,
}

#[cfg(any(test, target_arch = "wasm32"))]
#[derive(Clone, Copy, Default)]
pub(crate) enum Stroke {
    #[default]
    None,
    Trail(BladeTrace),
    Cut(BladeHit),
}

/// Freeze the damaging sword at contact. Its tip can move almost at right
/// angles to the blade, especially when the hunter rolls their wrist.
#[derive(Clone, Copy, PartialEq)]
pub(crate) struct BladeHit {
    pub weapon: u32,
    pub contact: Vec3,
    pub travel: Vec3,
    anchor: Vec3,
    along: f32,
    tip_travel: Vec3,
}

impl BladeHit {
    pub(super) fn new(
        weapon: u32,
        (grip, tip): (Vec3, Vec3),
        previous: (Vec3, Vec3),
        contact: Vec3,
        tip_only: bool,
    ) -> Self {
        let edge = tip - grip;
        let along = if tip_only {
            1.
        } else {
            ((contact - grip).dot(edge) / edge.length_squared().max(1e-8)).clamp(0., 1.)
        };
        let travel = grip.lerp(tip, along) - previous.0.lerp(previous.1, along);
        Self {
            weapon,
            contact,
            travel,
            // A swept collision lies between poses. Its sparks belong in
            // the world there, but the ink must start on the visible steel.
            anchor: grip.lerp(tip, along),
            along,
            tip_travel: tip - previous.1,
        }
    }
}

/// A cut belongs to the page on which it was printed. Keep its screen
/// coordinates through recoil, camera tracking and the entire opening.
/// A paused manual reframe (including the wide camera) makes a new print.
#[cfg(any(test, target_arch = "wasm32"))]
#[derive(Clone, Copy)]
pub(crate) struct PageCut {
    hit: BladeHit,
    clock: f32,
    vp: glam::Mat4,
    aspect: f32,
    pub stroke: [f32; 4],
}
#[cfg(any(test, target_arch = "wasm32"))]
impl PageCut {
    pub fn project(
        previous: Option<Self>,
        approach: Option<Approach>,
        hit: BladeHit,
        clock: f32,
        vp: glam::Mat4,
        aspect: f32,
    ) -> Option<Self> {
        if let Some(last) = previous {
            if hit == last.hit
                && aspect == last.aspect
                && (clock > last.clock || clock == last.clock && vp == last.vp)
            {
                return Some(Self { clock, vp, ..last });
            }
        }
        let p = vp * hit.anchor.extend(1.);
        if p.w <= 0.001 {
            return None;
        }
        let screen = |v: glam::Vec4| glam::Vec2::new(0.5 + 0.5 * v.x / v.w, 0.5 - 0.5 * v.y / v.w);
        let at = screen(p);
        let direction = |from: glam::Vec4| {
            if from.w <= 0.001 {
                return None;
            }
            let delta = (at - screen(from)) * glam::Vec2::new(aspect, 1.);
            (delta.length_squared() > 1e-8).then(|| delta.normalize())
        };
        // Follow the same part of this sword on the two images the viewer
        // saw. Previous and current projections can differ as the camera
        // follows the hunter. A seek or manual reframe has no prior image.
        let visible = approach
            .filter(|a| {
                a.blade.weapon == hit.weapon
                    && a.aspect == aspect
                    && clock > a.clock
                    && clock - a.clock <= 3. * H
            })
            .and_then(|a| {
                let from = a.blade.grip.lerp(a.blade.tips[0], hit.along);
                direction(a.vp * from.extend(1.))
            });
        let dir = visible
            .or_else(|| direction(vp * (hit.anchor - hit.travel).extend(1.)))
            .or_else(|| direction(vp * (hit.anchor - hit.tip_travel).extend(1.)))
            .unwrap_or(glam::Vec2::X);
        let stroke = [at.x, at.y, dir.x, dir.y];
        Some(Self {
            hit,
            clock,
            vp,
            aspect,
            stroke,
        })
    }
}

// At contact hold the two-ink print for a short beat. Let the cut open as
// the clock accelerates. The speed and page arrive together, including seeks.
const HOLD: f32 = 0.016;
const RECOVER: f32 = 0.19;
fn opening(age: f32) -> f32 {
    let t = ((age - HOLD) / RECOVER).clamp(0., 1.);
    1. + t * (0.68 + 0.32 * t * (3. - 2. * t))
}

#[derive(Clone, Copy, Default)]
pub(super) struct StrikeFrame {
    pub hp: u32,
    pub shield: u32,
    pub hits: u32,
    pub weak: u32,
    pub skills: BladeSkills,
    pub partners: [BladeSkills; super::MAX_HUNTERS - 1],
    #[cfg(any(test, target_arch = "wasm32"))]
    pub first_hits: u32,
    pub first_weak: u32,
}

#[derive(Clone, Copy, Default)]
pub(super) struct View {
    pub focus: Vec3,
    pub seal: Vec3,
    pub wide: (Vec3, f32, f32),
    pub trace: Option<BladeTrace>,
    pub span: f32,
    pub yaw: f32,
    pub close: f32,
    pub brush: f32,
    pub slow: f32,
    pub hurt: f32,
    pub cut: f32,
    pub bank: f32,
    pub tilt: f32,
    pub strike: StrikeFrame,
}
impl View {
    fn between(self, to: Self, t: f32) -> Self {
        Self {
            focus: self.focus.lerp(to.focus, t),
            seal: self.seal.lerp(to.seal, t),
            wide: (
                self.wide.0.lerp(to.wide.0, t),
                self.wide.1 + (to.wide.1 - self.wide.1) * t,
                self.wide.2 + (turn(self.wide.2, to.wide.2, PI) - self.wide.2) * t,
            ),
            trace: match (self.trace, to.trace) {
                (Some(a), Some(b)) if a.weapon == b.weapon => Some(BladeTrace {
                    weapon: a.weapon,
                    grip: a.grip.lerp(b.grip, t),
                    tips: std::array::from_fn(|i| a.tips[i].lerp(b.tips[i], t)),
                }),
                (a, b) => {
                    if t < 1. {
                        a
                    } else {
                        b
                    }
                }
            },
            span: self.span + (to.span - self.span) * t,
            yaw: self.yaw + (turn(self.yaw, to.yaw, PI) - self.yaw) * t,
            close: self.close + (to.close - self.close) * t,
            brush: self.brush + (to.brush - self.brush) * t,
            slow: self.slow + (to.slow - self.slow) * t,
            hurt: self.hurt + (to.hurt - self.hurt) * t,
            cut: self.cut + (to.cut - self.cut) * t,
            bank: self.bank + (to.bank - self.bank) * t,
            tilt: self.tilt + (to.tilt - self.tilt) * t,
            // A confirmed cut is discrete. Until the interpolated blade
            // reaches it, keep the charged aura, HUD and sound in sync.
            strike: if t < 1. && self.strike.hits != to.strike.hits {
                self.strike
            } else {
                to.strike
            },
        }
    }
    pub fn rate(self, base: f32) -> f32 {
        base + (base.min(0.1) - base) * self.slow
    }
}

#[derive(Default)]
pub(super) struct Manga {
    // 0..1 inks the page from the left. 1..2 reveals the scene behind it.
    pub wipe: f32,
    // Side, scale, opacity. Keep playback, seeking and pausing on one clock.
    pub lettering: Option<(bool, f32, f32)>,
    pub quip: Option<(bool, f32, f32)>,
    pub retort: Option<(bool, f32, f32)>,
}

impl Duel {
    pub(super) fn manga(&self, view: View, clock: f32) -> Manga {
        if !self.hunter_fx || self.focus_hunter != 0 {
            return Manga::default();
        }
        let fighter = &self.fighter;
        let age = clock - fighter.weak_at;
        // The last line follows the killing stroke into the landing. It can
        // outlive the camera insert but never a reset or a different kill.
        if view.strike.hp == 0 && fighter.weak_at == self.time && age >= 0.188 {
            let a = ease((age - 0.188) / 0.054) * (1. - ease((age - 0.84) / 0.18));
            return Manga {
                retort: (a > 0.).then_some((self.nape.side > 0., 0.60 + 0.40 * a, 1.)),
                wipe: if view.close > 0. { opening(age) } else { 0. },
                ..Manga::default()
            };
        }
        if view.close <= 0. || view.hurt > 0. || view.cut > 0. {
            return Manga::default();
        }
        if view.strike.first_weak == self.fighter.weak_hits
            && fighter.weak_at >= self.nape.opened
            && age >= 0.
        {
            let size = 0.79 + 0.31 * ease(age / 0.018) - 0.10 * ease((age - 0.018) / 0.039);
            // Pull the lettering back into the page instead of fading ink
            // through grey on top of a two-colour frame.
            let release = ease((age - 0.119) / 0.069);
            return Manga {
                wipe: opening(age),
                // Keep the advancing cut clear of the lettering.
                lettering: (age < 0.188).then_some((
                    self.nape.side < 0.,
                    size - 0.45 * release,
                    1.,
                )),
                ..Manga::default()
            };
        }
        // A missed swing can start the brush stroke but cannot print a hit.
        // Cross the empty margins quickly, linger where both art styles
        // share the frame, then clear the blade before printing the line.
        let t = view.brush;
        let wipe = (t + 0.60 * t * (1. - t) * (1. - 2. * t)) * ease(view.close / 0.76);
        let enter = ease((wipe - 0.87) / 0.13);
        Manga {
            wipe,
            quip: (enter > 0.).then_some((self.nape.side > 0., 0.56 + 0.44 * enter, 1.)),
            ..Manga::default()
        }
    }

    #[cfg(any(test, target_arch = "wasm32"))]
    pub(crate) fn spectator_frame(&self) -> SpectatorFrame {
        let view = self.motion.view.unwrap_or_else(|| self.framing());
        let (clock, skills) = self.blade_frame();
        let partner_skills = view.strike.partners.map(|s| self.motion.adjust(s));
        let ink = if view.close > 0. && view.brush == 0. {
            0.
        } else {
            ease((view.slow - 0.18) / 0.70)
        };
        if view.hurt > 0. {
            return SpectatorFrame {
                clock,
                skills,
                partner_skills,
                seal: view.seal,
                stroke: Stroke::None,
                cut_phase: 0.,
                // Negative for high-contrast ink, positive for selective color.
                ink: -view.hurt,
                wipe: 0.,
                impact: 1. - ease(((clock - self.hurt_at) - 0.039) / 0.105),
            };
        }
        // A miss still gets the approach grade, never the impact accent.
        // Use the interpolated blade clock for the same onset as its sparks.
        let f = self.focused();
        let age = clock - f.last_hit;
        let impact = if self.hunter_fx
            && self.focus_hunter == 0
            && f.hits > 0
            && view.strike.first_hits == f.hits
            && age >= 0.
        {
            if f.last_hit == f.weak_at {
                1. - ease(age / 0.13)
            } else {
                0.66 * (1. - ease(age / 0.084))
            }
        } else {
            0.
        };
        let wipe = self.manga(view, clock).wipe;
        let confirmed = wipe >= 1.
            && f.last_hit == f.weak_at
            && age >= 0.
            && view.strike.first_weak == self.fighter.weak_hits
            && f.weak_at >= self.nape.opened;
        let stroke = if confirmed {
            f.blade_hit.map_or(Stroke::None, Stroke::Cut)
        } else if wipe > 0. {
            view.trace.map_or(Stroke::None, Stroke::Trail)
        } else {
            Stroke::None
        };
        SpectatorFrame {
            clock,
            skills,
            partner_skills,
            seal: if confirmed {
                f.contact_point
            } else {
                view.seal
            },
            stroke,
            // At 0.1x this gives the cutting front 160 ms to reach the lens.
            // At phase 1 the paper starts opening on the same combat clock.
            cut_phase: if confirmed { age / HOLD } else { 0. },
            ink,
            wipe,
            impact,
        }
    }

    pub(super) fn framing(&self) -> View {
        let f = self.focused();
        let hunter_fx = self.hunter_fx && self.focus_hunter == 0;
        let boss_fx = self.boss_fx && self.focus_hunter == 0;
        let close = if hunter_fx { ease(self.nape.blend) } else { 0. };
        let age = self.shot_clock() - f.weak_at;
        // Approach at half speed, reach the trough at the active edge of
        // the cut, linger briefly at contact, then ease out on the recoil.
        let slow = if !hunter_fx {
            0.
        } else if age < 0.7 {
            1. - ease((age - HOLD) / RECOVER)
        } else {
            let cut = f.swing.map_or(0., |(_, phase)| {
                ease((phase - 0.055) / 0.415) * (1. - ease((phase - 0.56) / 0.4))
            });
            close * (0.36 + 0.64 * cut)
        };
        let punch = if age < 0.38 {
            ease(age / 0.063) * (1. - ease((age - 0.088) / 0.255))
        } else {
            0.
        };
        let mut view = View {
            focus: self.focus.lerp(self.nape.focus, close),
            seal: self.nape.seal,
            wide: (self.focus, self.span, self.camera_angle),
            trace: f.trail.hand.map(|i| BladeTrace {
                weapon: f.body.blade_id(i),
                grip: f.blades[i].0,
                tips: [f.trail.path[6], f.trail.path[3], f.trail.path[0]],
            }),
            span: (self.span + (self.nape.span - self.span) * close)
                * (1. - close * (0.16 * ease(slow) + 0.135 * punch)),
            yaw: self.camera_angle
                + (turn(self.camera_angle, self.nape.yaw, PI) - self.camera_angle) * close,
            close,
            brush: self.nape.brush,
            slow,
            hurt: 0.,
            cut: 0.,
            bank: self.nape.side * close * (0.225 - 0.155 * slow - 0.20 * punch),
            tilt: 0.263 - 0.20 * close + (self.orbit_tilt - 0.263) * (1. - close),
            strike: StrikeFrame {
                hp: self.boss.vitals.hp,
                shield: self.boss.vitals.shield,
                hits: self.stats.hero_hits,
                weak: self.stats.weak_hits,
                skills: self.fighter.skills.snapshot(),
                partners: std::array::from_fn(|i| {
                    self.partners
                        .get(i)
                        .map(|p| p.skills.snapshot())
                        .unwrap_or_default()
                }),
                #[cfg(any(test, target_arch = "wasm32"))]
                first_hits: self.fighter.hits,
                first_weak: self.fighter.weak_hits,
            },
        };
        // Ease the spectator clock into the sweep independently of lens
        // framing. Keep the same pose, contact position and 0.1x impact.
        if age >= 0.7 && close > 0. {
            view.slow = view.slow.max(0.925 * close);
        }
        // A fly-by or leg hit earns a shorter insert. Only a confirmed
        // blade contact gets this shot. Keep the seal for the long take.
        let t = self.time + self.over - f.last_hit;
        if hunter_fx && f.hits > 0 && f.last_hit != f.weak_at && t < 0.345 && close == 0. {
            let weight = 1. - ease((t - 0.065) / 0.28);
            let chest = f.player.position + Vec3::Y * 0.215;
            let detail = 1.05 - 0.32 * ease(t / 0.062) + 0.68 * chest.distance(f.contact_point);
            view.cut = weight;
            view.seal = f.contact_point;
            view.focus = view.focus.lerp(chest.lerp(f.contact_point, 0.42), weight);
            view.yaw += (turn(view.yaw, f.cut_angle, PI) - view.yaw) * weight;
            view.span *= (detail / view.span).powf(weight);
            view.slow = 1. - ease((t - 0.033) / 0.175);
            view.bank = -0.134 * weight;
            view.tilt -= 0.13 * weight;
        }
        // Cut on actual HP loss. Hold the side of the impact, push in
        // during the recoil, then ease back to the continuing wide camera.
        let elapsed = self.time + self.over - self.hurt_at;
        if boss_fx && elapsed < 0.425 {
            let weight = 1. - ease((elapsed - 0.096) / 0.329);
            let chest = f.player.position + Vec3::Y * 0.214;
            let to_boss = super::flat(self.boss.pos - chest).normalize_or_zero();
            view.hurt = weight;
            view.bank = view.bank * (1. - weight) + weight * 0.135;
            view.tilt = view.tilt * (1. - weight) + 0.053 * weight;
            view.seal = chest;
            view.focus = view.focus.lerp(chest + to_boss * 0.105, weight);
            view.yaw += (turn(view.yaw, self.hurt_angle, PI) - view.yaw) * weight;
            let detail_span = 1.36 - 0.44 * ease(elapsed / 0.068);
            view.span *= (detail_span / view.span).powf(weight);
            view.slow = view.slow.max(1. - ease((elapsed - 0.045) / 0.195));
        }
        // On a throw the reaction insert would crop out the hand. Keep the
        // shoulder and palm in profile and widen to show the floor strike.
        if let super::Phase::Throw(grab) = self.boss.phase {
            if boss_fx && grab.target == 0 && grab.caught() && self.boss.vitals.hp > 0 {
                let t = self.boss.time + self.over;
                let weight = ease((t - 0.39) / 0.30) * ease((grab.end() - t) / 0.38);
                let chest = f.player.position + Vec3::Y * 0.215;
                let collar = self.boss.pos + Vec3::Y * 5.18;
                let travel = chest.distance(collar);
                let angle = self.boss.yaw - 2.54 + 1.26 * ease((t - 0.68) / 0.74);
                let widen = ease((t - 1.11) / 0.52);
                let center = collar.lerp(chest, 0.78 - 0.22 * widen);
                view.focus = view.focus.lerp(center, weight);
                view.yaw += (turn(view.yaw, angle, PI) - view.yaw) * weight;
                view.tilt += (0.13 - view.tilt) * weight;
                view.bank *= 1. - weight;
                let tight = 1.50 + 0.43 * travel;
                let wide = 2.40 + 1.08 * travel;
                view.span += (tight + (wide - tight) * widen - view.span) * weight;
                view.slow = view.slow.max(0.47 * weight);
            }
        }
        if hunter_fx
            && self.over >= 1.04
            && self.boss.vitals.hp == 0
            && f.vitals.hp > 0
            && self.partners.is_empty()
        {
            // Cut to the landing from just above the paving. Frame the
            // hunter in the foreground with the kneeling giant beyond.
            let feet = super::flat(f.player.position);
            let away = super::facing(feet - self.boss.pos);
            let drift = ease((self.over - 1.04) / 1.36);
            let yaw = away + 0.30 - 0.09 * drift;
            let distance = 1.74 - 0.31 * drift;
            let tilt: f32 = -0.234;
            let dir = |a| Quat::from_rotation_y(a) * Vec3::Z;
            let eye = feet + Vec3::Y * 0.155 + dir(yaw + 0.22) * distance;
            view.focus = eye - (dir(yaw) * tilt.cos() + Vec3::Y * tilt.sin()) * distance;
            view.span = distance / 1.35;
            view.yaw = yaw;
            view.tilt = tilt;
        }
        view
    }

    pub fn play_frame(
        &mut self,
        scene: &mut SceneManager,
        elapsed: f32,
        rate: f32,
    ) -> Result<String, String> {
        if !elapsed.is_finite() || elapsed < 0. || !(0. ..=1.).contains(&rate) {
            return Err("Invalid spectator time or speed".into());
        }
        let view = self.motion.view.unwrap_or_else(|| self.framing());
        self.accumulator += elapsed.min(0.12) * view.rate(rate);
        while self.accumulator >= H {
            self.accumulator -= H;
            self.tick(scene);
            let f = &self.fighter;
            let hunter_shot = self.hunter_fx
                && (self.nape.blend > 0.
                    || f.hits > 0 && self.time + self.over - f.last_hit < 0.345);
            let boss_shot = self.boss_fx
                && (matches!(self.boss.phase, super::Phase::Throw(grab) if grab.target == 0 && grab.caught())
                    || self.time + self.over - self.hurt_at < 0.425);
            if self.focus_hunter == 0 && (hunter_shot || boss_shot) {
                self.render(scene)?;
                self.motion.capture(scene, self.framing());
            } else {
                self.motion.view = None;
            }
        }
        if self.motion.view.is_some() {
            self.motion.present(scene, self.accumulator / H);
        } else {
            self.render(scene)?;
        }
        Ok(self.status().to_string())
    }
}

// Buffers are allocated once on the first close-up and reused. Independent
// root rotations (including both swords) take the short arc across +/- pi.
struct Track {
    id: u32,
    old: Vec<NodeTrs>,
    current: Vec<NodeTrs>,
    display: Vec<NodeTrs>,
    skinned: bool,
}
fn root_pose(root: Transform) -> NodeTrs {
    let r = root.rotation;
    NodeTrs {
        translation: root.position,
        rotation: Quat::from_euler(EulerRot::YXZ, r.y, r.x, r.z),
        scale: root.scale,
    }
}
impl Track {
    fn capture(&mut self, scene: &SceneManager, first: bool) {
        std::mem::swap(&mut self.current, &mut self.old);
        self.current.clear();
        self.current
            .push(root_pose(scene.objects()[&self.id].transform));
        if self.skinned {
            self.current
                .extend_from_slice(&scene.model(self.id).unwrap().pose.local_trs);
        }
        if first {
            self.old.clone_from(&self.current);
        }
    }
    fn show(&mut self, scene: &mut SceneManager, t: f32) {
        self.display.clear();
        self.display
            .extend(self.old.iter().zip(&self.current).map(|(&a, &b)| {
                // Invisible links and FX live at a parking transform. Never fly
                // them across the shot when they are enabled or retired.
                if t >= 1. || a.translation.distance_squared(b.translation) > 1. {
                    return b;
                }
                NodeTrs {
                    translation: a.translation.lerp(b.translation, t),
                    rotation: a.rotation.slerp(b.rotation, t),
                    scale: a.scale.lerp(b.scale, t),
                }
            }));
        let root = self.display[0];
        let (y, x, z) = root.rotation.to_euler(EulerRot::YXZ);
        scene.set_object_transform(self.id, root.translation, Vec3::new(x, y, z), root.scale);
        if self.skinned {
            scene.pose_model(self.id, &self.display[1..]);
        }
    }
}
pub(super) struct Motion {
    tracks: Vec<Track>,
    old: View,
    current: View,
    pub view: Option<View>,
    lag: f32,
}
impl Motion {
    pub fn new(s: &Setup) -> Self {
        let mut tracks = Vec::new();
        let mut add = |id, skinned| {
            tracks.push(Track {
                id,
                skinned,
                old: vec![],
                current: vec![],
                display: vec![],
            })
        };
        for id in [s.hero, s.boss, s.ropes[0], s.ropes[1], s.seal, s.feedback] {
            add(id, true);
        }
        for other in &s.partners {
            for id in [other.hero, other.ropes[0], other.ropes[1], other.feedback] {
                add(id, true);
            }
            for id in other.blades {
                add(id, false);
            }
        }
        for id in s.blades.into_iter().chain(s.weapon_model) {
            add(id, false);
        }
        Self {
            tracks,
            old: View::default(),
            current: View::default(),
            view: None,
            lag: 0.,
        }
    }
    fn capture(&mut self, scene: &SceneManager, view: View) {
        let first = self.view.is_none()
            || (view.hurt > 0. && self.current.hurt == 0.)
            || (view.cut > 0. && self.current.cut == 0.);
        for track in &mut self.tracks {
            track.capture(scene, first);
        }
        self.old = if first { view } else { self.current };
        self.current = view;
        self.view = Some(view);
    }
    fn present(&mut self, scene: &mut SceneManager, alpha: f32) {
        let t = 1.
            - (1. - alpha)
                * self
                    .current
                    .close
                    .max(self.current.hurt)
                    .max(self.current.cut);
        for track in &mut self.tracks {
            track.show(scene, t);
        }
        self.view = Some(self.old.between(self.current, t));
        self.lag = H * (1. - t);
    }
    pub fn finish(&mut self, scene: &mut SceneManager) {
        if self.view.take().is_some() {
            for track in &mut self.tracks {
                track.show(scene, 1.);
            }
        }
    }
    pub fn blades(&self, clock: f32, skills: BladeSkills) -> (f32, BladeSkills) {
        let Some(view) = self.view else {
            return (clock, skills);
        };
        (clock - self.lag, self.adjust(view.strike.skills))
    }
    fn adjust(&self, mut skills: BladeSkills) -> BladeSkills {
        if self.view.is_none() {
            return skills;
        }
        if let Some((point, age)) = skills.impact {
            skills.impact = Some((point, (age - self.lag).max(0.)));
        }
        skills
    }
}
