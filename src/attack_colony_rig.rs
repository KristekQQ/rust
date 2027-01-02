//! All shell contacts and grapples are in the same frame as the moving rig.
//! A foot stays in world space from touchdown to the next tripod lift.
use super::*;

const FEET: [Vec3; 3] = [
    Vec3::new(3.25, 0.04, 2.72),
    Vec3::new(3.67, 0.04, -0.05),
    Vec3::new(3.52, 0.04, -3.98),
];
// Rest radii of the authored mesh and its fuller in-game proportions.
const REST_SAC: Vec3 = Vec3::new(1.86, 1.72, 2.98);
const SAC: Vec3 = Vec3::new(2.07, 1.78, 3.48);
#[derive(Clone, Copy)]
pub(super) struct Pose {
    pub root: Vec3,
    pub yaw: f32,
    pub head: Vec3,
    pub sac: Vec3,
    pub thorax: Vec3,
    pub bite: f32,
    pub beat: f32,
    pub twist: f32,
    brace: f32,
    fan: f32,
    pub snap: f32,
    pub open: f32,
    focus: f32,
    pub collapse: f32,
    pub heave: f32,
    pub bank: f32,
}
impl Pose {
    pub fn at(t: f32, collapse: f32) -> Self {
        Self::oriented(t, collapse, Vec3::ZERO, 0., 0., false)
    }
    pub fn oriented(t: f32, collapse: f32, root: Vec3, yaw: f32, bank: f32, buck: bool) -> Self {
        let phase = t.rem_euclid(CYCLE);
        let bite = if buck {
            0.
        } else {
            envelope(phase, 1.11, 1.47, 2.13)
        };
        let beat = envelope(phase, 3.83, 4.16, 4.85);
        let open = envelope(phase, 0.52, 1.12, 1.51)
            * if buck {
                1. - smooth((phase - 0.78) / 0.28)
            } else {
                1.
            };
        // The defense commits to a bite or a wing buck at 0.78 s. Only
        // signal a bite once that decision is final, even on a rear turn.
        let focus = if buck {
            0.
        } else {
            smooth((phase - 0.80) / 0.19) * (1. - smooth((phase - 1.12) / 0.17))
        };
        let lift = envelope(phase, 3.02, 3.83, 4.14);
        let bob = 0.052 * (4.7 * t).sin() + 0.16 * open + 0.27 * lift
            - 0.18 * bite
            - 0.41 * beat
            - 1.42 * collapse;
        let thorax = root + Vec3::Y * (2.5 + bob);
        let q = Quat::from_rotation_y(yaw);
        let mut head = thorax
            + q * Vec3::new(
                0.,
                -0.60 + 0.24 * open + 0.31 * beat + 1.33 * collapse,
                1.65 + 0.41 * bite,
            );
        head.y = head.y.max(1.69 + 0.18 * bank.abs());
        let heave = 0.022 * (t * 3.).sin() + 0.083 * beat - 0.034 * lift;
        let sac = root
            + q * Vec3::new(
                0.,
                1.8 + 1.65 * heave + 0.09 * lift + 0.04 * (2.8 * t).sin() - 0.05 * collapse,
                -3.8,
            );
        Self {
            root,
            yaw,
            head,
            sac,
            thorax,
            bite,
            beat,
            twist: 0.,
            brace: 0.,
            fan: 0.,
            snap: 0.,
            open,
            focus,
            collapse,
            heave,
            bank,
        }
    }
    // Swing about the petiole. The support ellipsoid and every hook
    // use exactly this motion, including the small second, opposed flick.
    pub fn shake(mut self, age: f32, side: f32, wing_assisted: bool) -> Self {
        let load = if wing_assisted {
            0.
        } else {
            envelope(age, 0., 0.30, 0.49)
        };
        let snap = envelope(age, 0.30, 0.49, 0.69);
        let return_flick = envelope(age, 0.49, 0.69, 0.94);
        let tail = envelope(age, 0.69, 0.94, 1.17);
        // Open a lane for the outgoing body before the sac changes direction.
        // Never fold the wing guard through a rider during the snap.
        let flare = if wing_assisted {
            smooth((age - 0.30) / 0.139)
        } else {
            smooth(age / 0.285)
        };
        self.fan = flare * (1. - smooth((age - 0.735) / 0.40));
        self.brace = load;
        self.snap = snap + 0.54 * return_flick;
        self.twist = side * (0.17 * load - 0.37 * snap + 0.215 * return_flick - 0.064 * tail);
        let q = Quat::from_rotation_y(self.yaw);
        let arm = Vec3::NEG_Z * 3.06;
        self.sac += q * (Quat::from_rotation_y(self.twist) * arm - arm)
            + Vec3::Y * (0.53 * snap + 0.19 * return_flick + 0.035 * tail);
        self.heave -= 0.07 * load;
        self.thorax += q * Vec3::new(0.42 * self.twist, -0.21 * load - 0.08 * snap, 0.);
        self.head += q * Vec3::new(0.76 * self.twist, 0.09 * snap, -0.10 * load);
        self
    }
    fn wing_spread(&self, t: f32) -> f32 {
        let phase = t.rem_euclid(CYCLE);
        let guard = smooth((phase - 2.89) / 0.85) - smooth((phase - 3.98) / 0.33);
        (1. - guard * (1. - self.fan)) * (1. - self.collapse)
    }
    fn nod(&self, t: f32) -> Quat {
        // The mandibles cross the committed lane. Both the mesh and the
        // narrow-phase tooth segments use this head transform.
        let sweep = self.bite * 0.34 * (1. - 2. * smooth((t.rem_euclid(CYCLE) - 1.28) / 0.31));
        Quat::from_rotation_y(sweep + 0.38 * self.twist)
            * Quat::from_rotation_x(
                0.055 * self.bite - 0.16 * self.open - 0.075 * self.collapse
                    + 0.025 * (t * 3.).sin(),
            )
            * Quat::from_rotation_z(-0.15 * self.bank)
    }
    fn clench(&self, t: f32, sign: f32) -> Quat {
        Quat::from_rotation_y(
            sign * (0.41 * self.open - 0.24 * self.bite
                + 0.04 * (t * 4.).sin()
                + 0.17 * self.collapse),
        )
    }
    // Freeze the searching tips for a tell, then flare on the snap. The
    // short maxillae feed inside the damaging arcs and never extend the reach.
    fn feeler(&self, t: f32, sign: f32) -> Quat {
        let search = (1. - self.focus) * (1. - self.bite) * (1. - self.collapse);
        let flick = (t * 1.83 + sign).sin().max(0.).powi(10) * (t * 18. + sign).sin();
        Quat::from_euler(
            EulerRot::YXZ,
            sign * (search * (0.18 * (t * 1.72 + sign).sin() + 0.055 * flick) - 0.39 * self.focus
                + 0.29 * self.bite),
            search * (0.11 * (t * 2.7 + sign).sin() + 0.05 * flick) + 0.16 * self.focus
                - 0.17 * self.bite,
            sign * (0.31 * self.collapse - 0.12 * self.focus),
        )
    }
    fn maxilla(&self, t: f32, sign: f32) -> Quat {
        let pulse = (t * 6.8 + sign * 0.67).sin() * (0.6 + 0.4 * (t * 2.1).sin());
        let feed = pulse * (1. - self.focus) * (1. - self.bite);
        Quat::from_euler(
            EulerRot::YXZ,
            sign * (0.108 * feed + 0.51 * self.focus - 0.13 * self.bite + 0.21 * self.collapse),
            0.055 * feed - 0.17 * self.focus + 0.12 * self.bite,
            sign * (0.11 * self.focus - 0.07 * self.bite),
        )
    }
    // Same local pivots and tooth curve as the rigid segments of amber-queen.
    pub fn jaws(&self, t: f32) -> [[Vec3; 4]; 2] {
        std::array::from_fn(|i| {
            let sign = i as f32 * 2. - 1.;
            let pivot = Vec3::new(sign * 0.64, -0.34, 0.57);
            let q = Quat::from_rotation_y(self.yaw) * self.nod(t);
            [
                [0., 0., 0.],
                [0.53, -0.41, 0.56],
                [0.6, -0.95, 1.09],
                [-0.215, -1.10, 1.52],
            ]
            .map(|[x, y, z]| {
                self.head + q * (pivot + self.clench(t, sign) * Vec3::new(sign * x, y, z))
            })
        })
    }
    pub fn shell(&self, amber: bool) -> Shell {
        Shell {
            center: if amber { self.sac } else { self.head },
            rotation: Quat::from_rotation_y(self.yaw + if amber { self.twist } else { 0. }),
            radii: if amber {
                SAC * Vec3::new(1. - self.heave * 0.36, 1. + self.heave, 1.)
            } else {
                Vec3::new(0.99, 0.93, 0.94)
            },
        }
    }
    pub fn outside(&self, mut p: Vec3, gap: f32) -> Vec3 {
        for amber in [true, false] {
            let s = self.shell(amber);
            let d = s.rotation.inverse() * (p + Vec3::Y * 0.2 - s.center);
            let y = d.y / s.radii.y;
            if y.abs() >= 1. {
                continue;
            }
            let edge = s.radii * (1. - y * y).sqrt() + Vec3::splat(gap);
            let local = flat(d) / edge;
            if local.length_squared() < 1. {
                p = s.center.with_y(p.y) + s.rotation * (local.normalize_or(Vec3::X) * edge);
            }
        }
        p
    }
}
// Highest visible purchase from the wrist in the vertical section of the shell.
// In unit sphere coordinates the horizon satisfies dot(origin, point) = 1.
pub(super) fn purchase(shell: Shell, from: Vec3) -> Option<Vec3> {
    let v = shell.rotation.inverse() * (from - shell.center) / shell.radii;
    if v.length_squared() <= 1.0001 {
        return None;
    }
    let elevation = v.y.atan2(flat(v).length());
    let horizon = elevation + v.length_recip().acos();
    if horizon < 0.10 {
        return None;
    }
    let a = (horizon - 0.06).clamp(0.04, 1.12);
    let direction = flat(v).normalize_or(Vec3::Z) * a.cos() + Vec3::Y * a.sin();
    Some(shell.center + shell.rotation * (direction * shell.radii))
}
// Only the upper cap supports a standing hunter. Below the shoulder the
// existing side collision still allows a hunter to run under the overhang.
pub(super) fn back_height(shell: Shell, feet: Vec3) -> Option<f32> {
    let d = flat(shell.rotation.inverse() * (feet - shell.center)) / shell.radii;
    let rise = 1. - d.length_squared();
    (rise > 0.17).then(|| shell.center.y + shell.radii.y * rise.sqrt())
}
pub(super) fn surface(shell: Shell, from: Vec3) -> Vec3 {
    let n = (shell.rotation.inverse() * (from - shell.center) / shell.radii).normalize_or(Vec3::Z);
    shell.center + shell.rotation * (n * shell.radii)
}
pub(super) fn touches(shell: Shell, (a, b): Segment) -> bool {
    let local =
        |v| shell.rotation.inverse() * (v - shell.center) / (shell.radii + Vec3::splat(0.025));
    point_to_segment(Vec3::ZERO, (local(a), local(b))) <= 1.
}

struct Leg {
    upper: usize,
    lower: usize,
    foot: Vec3,
    toe: Vec3,
    lift: Vec3,
    land: Vec3,
    swinging: bool,
}
struct Side {
    jaw: usize,
    feeler: usize,
    maxilla: usize,
    wings: [usize; 2],
    legs: Vec<Leg>,
}
pub(super) struct Queen {
    id: u32,
    thorax: usize,
    head: usize,
    sac: usize,
    watcher: usize,
    lids: [usize; 2],
    gaze: Vec3,
    last_look: f32,
    sides: Vec<Side>,
    joints: Vec<NodeTrs>,
    rest: Vec<NodeTrs>,
}
impl Queen {
    pub fn bind(scene: &SceneManager, id: u32) -> Result<Self, String> {
        let nodes = &scene.model(id).ok_or("Missing queen")?.asset.nodes;
        let named = |name: &str| {
            nodes
                .iter()
                .position(|n| n.name.as_deref() == Some(name))
                .ok_or_else(|| format!("Missing queen joint {name}"))
        };
        let rest: Vec<_> = nodes.iter().map(|n| n.trs).collect();
        let mut sides = Vec::new();
        for (s, k) in [("l", -1.), ("r", 1.)] {
            let mut legs = Vec::new();
            for (i, pair) in ["front", "mid", "back"].iter().enumerate() {
                legs.push(Leg {
                    upper: named(&format!("leg_{s}_{pair}_upper"))?,
                    lower: named(&format!("leg_{s}_{pair}_lower"))?,
                    foot: FEET[i] * Vec3::new(k, 1., 1.),
                    toe: Vec3::ZERO,
                    lift: Vec3::ZERO,
                    land: Vec3::ZERO,
                    swinging: false,
                });
            }
            sides.push(Side {
                jaw: named(&format!("jaw_{s}"))?,
                feeler: named(&format!("antenna_{s}"))?,
                maxilla: named(&format!("maxilla_{s}"))?,
                wings: [
                    named(&format!("wing_{s}_front"))?,
                    named(&format!("wing_{s}_back"))?,
                ],
                legs,
            });
        }
        Ok(Self {
            id,
            thorax: named("thorax")?,
            head: named("head")?,
            sac: named("abdomen")?,
            watcher: named("watcher")?,
            lids: [named("lid_crown")?, named("lid_cheek")?],
            gaze: Vec3::ZERO,
            last_look: 0.,
            sides,
            joints: rest.clone(),
            rest,
        })
    }
    pub fn flow(&self, scene: &mut SceneManager, signal: Option<(f32, f32)>) {
        scene.set_emissive_flow(self.id, signal.map(|(t, pulse)| (self.sac, t, pulse)));
    }
    // Two alternating tripods. World-space contact is advanced by the
    // fixed simulation tick, independent of how often the scene is rendered.
    pub fn step_feet(&mut self, p: Pose, gait: f32, velocity: Vec3, spin: f32) {
        let moving = (spin.abs() * 0.54 + velocity.length() * 0.21).min(1.);
        let lead = 0.34 - 0.18 * moving;
        for (side, row) in self.sides.iter_mut().enumerate() {
            for (i, leg) in row.legs.iter_mut().enumerate() {
                if gait == 0. {
                    leg.toe = p.root + Quat::from_rotation_y(p.yaw) * leg.foot;
                    leg.swinging = false;
                    continue;
                }
                let phase = (gait + ((i + side) % 2) as f32 * 0.5).fract();
                if phase < 0.46 {
                    if !leg.swinging {
                        leg.lift = leg.toe;
                        leg.land = p.root
                            + velocity * lead
                            + Quat::from_rotation_y(p.yaw + spin * lead) * leg.foot;
                        leg.swinging = true;
                    }
                    let u = phase / 0.46;
                    leg.toe = leg.lift.lerp(leg.land, smooth(u))
                        + Vec3::Y * (PI * u).sin() * (0.13 + 0.31 * moving);
                } else if leg.swinging {
                    leg.toe = leg.land;
                    leg.swinging = false;
                }
            }
        }
    }
    pub fn draw(
        &mut self,
        scene: &mut SceneManager,
        p: Pose,
        clock: f32,
        t: f32,
        watch: Option<Vec3>,
        scale: f32,
    ) {
        let j = &mut self.joints;
        let frame = Quat::from_rotation_y(p.yaw);
        j[self.thorax].translation = p.thorax - p.root;
        j[self.head].translation = frame.inverse() * (p.head - p.thorax);
        j[self.head].rotation = p.nod(t);
        j[self.sac].translation = frame.inverse() * (p.sac - p.thorax);
        let shell = p.shell(true);
        j[self.sac].scale = shell.radii / REST_SAC;
        j[self.sac].rotation = Quat::from_rotation_y(p.twist);
        let gaze = watch.map_or(Vec3::ZERO, |target| {
            let at = shell.rotation.inverse() * (target - p.sac) / j[self.sac].scale;
            (at - j[self.watcher].translation).normalize_or_zero()
        });
        if clock <= 0. || clock < self.last_look {
            self.gaze = Vec3::ZERO;
        }
        self.gaze = self
            .gaze
            .lerp(gaze, 1. - (-17. * (clock - self.last_look).max(0.)).exp());
        self.last_look = clock;
        let aim = Vec3::new(
            (0.63 * self.gaze.x).clamp(-0.37, 0.37),
            1.,
            (0.37 * self.gaze.z).clamp(-0.23, 0.19),
        );
        j[self.watcher].rotation = Quat::from_rotation_arc(Vec3::Y, aim.normalize());
        let b = (clock + 0.38).rem_euclid(3.83);
        let blink = (smooth(b / 0.067) - smooth((b - 0.10) / 0.17))
            .max(p.collapse)
            .max(p.snap);
        j[self.lids[0]].rotation = Quat::from_rotation_x(-0.51 * blink);
        j[self.lids[1]].rotation = Quat::from_rotation_x(0.292 * blink);
        let spread = p.wing_spread(t);
        for (side, row) in self.sides.iter().enumerate() {
            let sign = side as f32 * 2. - 1.;
            j[row.jaw].rotation = p.clench(t, sign);
            j[row.feeler].rotation = p.feeler(t, sign);
            j[row.maxilla].rotation = p.maxilla(t, sign);
            for (i, &w) in row.wings.iter().enumerate() {
                let (raise, sweep, bank) = if i == 0 {
                    (0.31, 0.747, 0.34)
                } else {
                    (0.236, 0.39, 0.24)
                };
                let a = clock * 3.1 - i as f32 * 0.79;
                let flutter = 0.034 * a.sin() + 0.09 * p.open + 0.086 * (a * 4.6).sin() * p.beat;
                j[w].rotation = Quat::from_euler(
                    EulerRot::XYZ,
                    (raise + flutter - 0.12 * p.brace) * spread + 0.08 * p.snap,
                    -sign * spread * (sweep + 0.235 * p.fan),
                    sign * (spread * bank + 0.14 * p.snap) - 0.32 * p.twist,
                );
            }
            for leg in &row.legs {
                let toe = leg.toe;
                let mut local = [
                    self.rest[leg.upper],
                    self.rest[leg.lower],
                    self.rest[leg.lower],
                ];
                local[2].translation = leg.foot
                    - self.rest[self.thorax].translation
                    - local[0].translation
                    - local[1].translation;
                let goal = frame.inverse() * (toe - p.thorax);
                let pole = local[1].translation;
                limb(&mut local, 0, goal, pole, Quat::IDENTITY);
                j[leg.upper].rotation = local[0].rotation;
                j[leg.lower].rotation = local[1].rotation;
            }
        }
        scene.set_object_transform(self.id, p.root * scale, Vec3::Y * p.yaw, Vec3::splat(scale));
        scene.pose_model(self.id, j);
    }
}

fn identity() -> NodeTrs {
    NodeTrs {
        translation: Vec3::ZERO,
        rotation: Quat::IDENTITY,
        scale: Vec3::ONE,
    }
}
impl Worker {
    pub(super) fn draw(&self, scene: &mut SceneManager, p: Pose, t: f32, scale: f32) {
        let age = if self.hp == 0 {
            (t - self.dead).max(0.)
        } else {
            p.collapse * 1.85
        };
        let fall = smooth(age / 0.39);
        let burn = smooth((age - 0.80) / 1.18);
        if let Some(id) = self.link {
            if let Some(c) = self.channel.filter(|_| self.hp > 0 && p.collapse == 0.) {
                let base = self.pos + Vec3::Y * 0.2;
                let mark = surface(p.shell(true), self.pos.with_y(2.5));
                let d = mark - base;
                let a = -d.y.atan2(flat(d).length());
                let u = smooth(c.flight(t));
                let mut nodes = [identity(); 2];
                nodes[1].translation = Vec3::new(0., 4. * u * (1. - u), u);
                scene.set_object_transform(
                    id,
                    base * scale,
                    Vec3::new(a, facing(d), 0.),
                    Vec3::new(
                        1.75,
                        0.64 + 0.08 * (t * 4. + self.slot as f32).sin(),
                        d.length(),
                    ) * scale,
                );
                scene.pose_model(id, &nodes);
            } else {
                scene.set_object_position(id, BELOW);
            }
        }
        if burn >= 1. {
            scene.set_object_position(self.id, BELOW);
            return;
        }
        // Same smooth step and square-root front as the Roman cut pieces.
        // Match their relative cell size on the much smaller worker.
        scene.set_rigid_dissolve(self.id, (burn > 0.).then_some([burn.sqrt(), 4.4]));
        let mut nodes = [identity(); 4];
        let motion = self.phase;
        let sign = if self.slot.is_multiple_of(2) { 1. } else { -1. };
        for (i, j) in nodes[1..3].iter_mut().enumerate() {
            let a = motion + PI * i as f32;
            let twitch = (age * 39. + i as f32).sin() * fall * (1. - smooth(age / 0.75));
            j.translation = Vec3::new(0., 0.047 * a.sin().max(0.), 0.069 * a.cos()) * (1. - fall);
            // Fold both tripods under the thorax, preserving the carapace.
            j.scale.x = 1. - 0.56 * fall + 0.17 * twitch;
            j.rotation = Quat::from_rotation_x(0.23 * twitch);
        }
        let rear = self
            .bite
            .map_or(0., |(_, _, at)| envelope(t - at, 0., 0.21, BITE_TIME));
        let roll = sign * (2.37 * fall + 0.18 * envelope(age, 0.38, 0.46, 0.61));
        let rotation = Vec3::new(-0.49 * rear, self.yaw, roll);
        let q = Quat::from_euler(EulerRot::YXZ, self.yaw, rotation.x, roll);
        let hop = 0.15 * (PI * fall).sin() + 0.043 * envelope(age, 0.39, 0.46, 0.58);
        let offset = Vec3::new(sign * 0.15 * fall, hop - 0.008 * fall, -0.046 * fall);
        let pivot = Vec3::Y * 0.143;
        let position = self.pos + Quat::from_rotation_y(self.yaw) * offset + pivot - q * pivot
            + Vec3::Y * (0.008 * (motion * 2.).sin() * (1. - fall) + 0.057 * rear);
        scene.set_object_transform(self.id, position * scale, rotation, Vec3::splat(scale));
        scene.pose_model(self.id, &nodes);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn amber_guard_opens_before_throw() {
        for (start, assisted) in [(3.30, false), (3.86, true)] {
            let at = |age| start + age - if assisted { 0.30 } else { 0. };
            for age in [THROW_AT, 0.49, 0.69] {
                let t = at(age);
                let p = Pose::at(t, 0.).shake(age, -1., assisted);
                assert!(p.wing_spread(t) > 0.99);
            }
            let t = at(1.17);
            let p = Pose::at(t, 0.);
            let end = p.shake(1.17, -1., assisted);
            assert_eq!(p.wing_spread(t), end.wing_spread(t));
            assert_eq!(p.sac, end.sac);
        }
    }

    #[test]
    fn amber_bite_tell() {
        let ready = Pose::at(1.05, 0.);
        let snap = Pose::at(1.47, 0.);
        let buck = Pose::oriented(1.05, 0., Vec3::ZERO, 0., 0., true);
        assert_eq!(buck.focus, 0.);
        assert_eq!(ready.focus, 1.);
        assert_eq!(snap.focus, 0.);
        for sign in [-1., 1.] {
            let tip = Vec3::new(sign * 2.79, -0.45, 2.35);
            let held = ready.feeler(1.05, sign) * tip;
            let released = snap.feeler(1.47, sign) * tip;
            assert!(held.abs_diff_eq(ready.feeler(1.10, sign) * tip, 1e-5));
            assert!(sign * (released.x - held.x) > 1.);
            let fang = Vec3::new(-sign * 0.22, -0.67, 0.45);
            let aperture = |p: Pose, t| 0.39 + sign * (p.maxilla(t, sign) * fang).x;
            assert!(aperture(ready, 1.05) > aperture(snap, 1.47) + 0.2);
            assert!(aperture(snap, 1.47) > 0.);
        }
    }
}
