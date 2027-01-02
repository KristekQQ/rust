//! A single independent 128-joint skin for the entire effect. The curved
//! ribbon samples the actual articulated axe path, even on a seek or a slow frame.
use super::{contact, Clip, Head, NodeTrs, Quat, Rig, SceneManager, StrikeKind, Vec3};
use std::f32::consts::TAU;
pub(super) struct Effects {
    pub(super) id: u32,
    pub(super) target: Option<Vec3>,
    joints: Vec<NodeTrs>,
}
const TINY: NodeTrs = NodeTrs {
    translation: Vec3::new(0., -0.18, 0.),
    rotation: Quat::IDENTITY,
    scale: Vec3::splat(0.001),
};
fn noise(i: usize) -> f32 {
    let mut x = (i as u32 + 61).wrapping_mul(0x9e3779b9);
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb352d);
    x ^= x >> 15;
    (x & 65535) as f32 / 65535.
}
fn ray(a: f32) -> Vec3 {
    Vec3::new(a.sin(), 0., a.cos())
}
fn envelope(x: f32) -> f32 {
    let t = x.clamp(0., 1.);
    t * t * (3. - 2. * t)
}
fn aim(v: Vec3) -> Quat {
    Quat::from_rotation_arc(Vec3::Y, v.normalize_or(Vec3::Y))
}
impl Effects {
    pub(super) fn new(scene: &SceneManager, id: u32) -> Result<Self, String> {
        let model = scene.model(id).ok_or("Missing effects")?;
        if model.asset.nodes.len() != 129
            || model.asset.nodes[0].name.as_deref() != Some("AttackFX")
            || model.playback.is_some()
        {
            return Err("Expected AttackFX skin".into());
        }
        Ok(Self {
            id,
            target: None,
            joints: model.asset.nodes.iter().map(|n| n.trs).collect(),
        })
    }
    fn put(&mut self, i: usize, p: Vec3, q: Quat, size: Vec3) {
        if size.max_element() > 0.0005 {
            self.joints[i + 1] = NodeTrs {
                translation: p,
                rotation: q,
                scale: size.max(Vec3::splat(0.001)),
            };
        }
    }
    pub(super) fn sample(
        &mut self,
        scene: &mut SceneManager,
        time: f32,
        head: Head,
        clip: &Clip,
        rig: &Rig,
        impacts: &[Head],
    ) {
        self.joints[1..].fill(TINY);
        // The current trail may start while debris from the last hit is falling.
        let idx = clip
            .strikes
            .partition_point(|s| s.start <= time)
            .saturating_sub(1);
        let s = clip.strikes[idx];
        let staff = matches!(rig.weapon, super::Weapon::Staff);
        let cast = staff && !matches!(s.kind, StrikeKind::Slash);
        let sword = matches!(rig.weapon, super::Weapon::Sword | super::Weapon::Tachi);
        let dt = time - s.at;
        let strength = s.strength;
        let grow = envelope((time - s.start + 0.29) / 0.38);
        let hot = grow * (1. - envelope((dt - 0.06) / 0.46));
        if !cast && !matches!(s.kind, StrikeKind::Thrust) && time >= s.start && time < s.end + 0.26
        {
            let last = time.min(s.end);
            let start = if idx > 0 && s.start <= clip.strikes[idx - 1].end + 0.001 {
                clip.strikes[idx - 1].start
            } else {
                s.start
            };
            let first = (time - 0.26).max(start);
            let power = envelope((last - first) / 0.096) * strength.sqrt();
            for i in 0..22 {
                let u = i as f32 / 21.;
                let t = first + (last - first) * u;
                let sample = rig.pose(clip.at(t), contact(clip, t), false).1;
                self.put(
                    i,
                    if sword {
                        sample.center - sample.shaft * 0.32
                    } else if staff {
                        sample.center
                    } else {
                        sample.center + sample.edge * 0.135
                    },
                    aim(sample.shaft),
                    Vec3::splat((0.053 + 0.20 * u.sqrt()) * power),
                );
            }
        }
        let magic_charge = if cast {
            envelope((time - s.start) / (s.at - s.start))
        } else {
            0.
        };
        let charge = hot * (0.067 + 0.01 * (time * 37.).sin() + 0.115 * magic_charge);
        let origin = if sword && !matches!(s.kind, StrikeKind::Thrust) {
            head.center - head.shaft * 0.11
        } else if staff || sword {
            head.center
        } else {
            head.center + head.edge * 0.247
        };
        if hot > 0. {
            self.put(
                116,
                origin,
                Quat::from_rotation_y(time * 3.),
                Vec3::splat(charge),
            );
            for i in 0..8 {
                let a = TAU * (i as f32 / 8.) + time * 4.8;
                let v = ray(a) * 0.84 + Vec3::Y * (a * 2. + time * 5.).sin();
                let p = origin + v * charge * (1.15 + 0.75 * (time * 9. + a).sin());
                self.put(
                    117 + i,
                    p,
                    aim(Vec3::Y.cross(v)),
                    Vec3::new(0.09, 0.46, 0.09) * charge,
                );
            }
        }
        let target = self.target.unwrap_or(Vec3::new(-0.02, 0.036, 1.44));
        if matches!(s.kind, StrikeKind::Heal | StrikeKind::Ward) {
            let heal = matches!(s.kind, StrikeKind::Heal);
            let rise = envelope((time - s.start) / 0.88);
            let sustain = rise * (1. - envelope((dt - 0.98) / 0.83));
            let size = envelope((dt + 0.16) / 0.39) * sustain;
            if heal {
                self.put(
                    126,
                    Vec3::new(0., 1.16 + dt * 0.38, 0.39),
                    Quat::from_rotation_y(0.32 * dt),
                    Vec3::splat(size * 0.217),
                );
            } else {
                self.put(
                    125,
                    Vec3::new(0., 0.88, 0.03),
                    Quat::from_rotation_y(dt * 0.19),
                    Vec3::new(1.11, 1.26, 1.11) * size,
                );
            }
            self.put(
                115,
                Vec3::Y * 0.016,
                Quat::IDENTITY,
                Vec3::splat(1.08 * sustain),
            );
            self.put(
                114,
                Vec3::Y * 0.019,
                Quat::from_rotation_y(time * 0.82),
                Vec3::new(0.85, 0.37, 0.85) * sustain,
            );
            for i in 38..72 {
                let u = (noise(i) + time * (0.39 + 0.11 * noise(i + 2))).fract();
                let a = i as f32 * 2.39 + time * (1.53 + noise(i));
                let p =
                    ray(a) * (0.45 + 0.21 * (u * TAU).cos() + 0.14 * noise(i)) + Vec3::Y * u * 2.33;
                let shape = if heal {
                    Vec3::new(0.021, 0.086, 0.021)
                } else {
                    Vec3::new(0.013, 0.21, 0.013)
                };
                self.put(
                    i,
                    p,
                    aim(Vec3::Y + ray(a + 1.57) * 0.46),
                    shape * sustain * (u * std::f32::consts::PI).sin(),
                );
            }
            // An unbroken helix of light follows the updraft around the armour.
            for i in 0..22 {
                let u = i as f32 / 21.;
                let a = time * 2.78 - u * 8.95;
                let point = ray(a) * (0.63 + 0.15 * (u * TAU).sin()) + Vec3::Y * (0.1 + 1.95 * u);
                self.put(
                    i,
                    point,
                    Quat::IDENTITY,
                    Vec3::splat((0.028 + 0.027 * u) * sustain),
                );
            }
            scene.pose_model(self.id, &self.joints);
            return;
        }
        if matches!(s.kind, StrikeKind::Meteor) && (-0.91..0.).contains(&dt) {
            let u = ((dt + 0.91) / 0.91).clamp(0., 1.);
            let fall = Vec3::new(0.82, 3.8, -0.5);
            let p = target + fall * (1. - u * u);
            let gain = envelope(u / 0.26);
            self.put(
                72,
                p,
                Quat::from_rotation_y(time * 7.),
                Vec3::splat(0.29 * gain),
            );
            self.put(
                127,
                p,
                Quat::from_rotation_y(time * 2.5),
                Vec3::splat(0.34 * gain),
            );
            for i in 86..101 {
                let v = ray(i as f32 * 2.38) * (0.13 + noise(i) * 0.18);
                self.put(
                    i,
                    p + v,
                    aim(fall + v),
                    Vec3::new(0.098, 0.47 + u * 1.17 * noise(i), 0.12) * gain,
                );
            }
            self.put(
                115,
                target,
                Quat::IDENTITY,
                Vec3::splat(gain * (0.18 + 0.69 * u)),
            );
        }
        if matches!(s.kind, StrikeKind::Bolt) && (-0.14..0.42).contains(&dt) {
            let gain = envelope((dt + 0.14) / 0.14) * (1. - envelope((dt - 0.09) / 0.33));
            let flicker = ((time * 25.).floor() as usize) * 73;
            for i in 0..22 {
                let t = i as f32 / 21.;
                let err = ray(noise(flicker + i) * TAU) * (0.043 + 0.18 * noise(i)) * t.sqrt();
                self.put(
                    i,
                    target + Vec3::Y * t * 4.8 + err,
                    aim(Vec3::X),
                    Vec3::splat((0.027 + noise(i + flicker) * 0.07) * gain),
                );
            }
            let v = target - head.center;
            for i in 86..101 {
                let u = (i - 86) as f32 / 15.;
                let point = head.center + v * u + ray(noise(i + flicker) * TAU) * 0.036;
                self.put(i, point, aim(v), Vec3::new(0.031, 0.177, 0.035) * gain);
            }
        }
        let Some(k) = clip.strikes.iter().rposition(|hit| time >= hit.at) else {
            scene.pose_model(self.id, &self.joints);
            return;
        };
        let event = clip.strikes[k];
        let age = time - event.at;
        let slam = matches!(
            event.kind,
            StrikeKind::Slam | StrikeKind::Nova | StrikeKind::Meteor | StrikeKind::Bolt
        );
        let magic = matches!(event.kind, StrikeKind::Cast);
        let h = impacts[k];
        let base = if matches!(event.kind, StrikeKind::Meteor | StrikeKind::Bolt) {
            target
        } else if slam {
            h.tip.with_y(0.014)
        } else if magic {
            h.center + h.shaft * (age * 5.7)
        } else if staff || matches!(event.kind, StrikeKind::Thrust) {
            h.center
        } else if sword {
            h.center - h.shaft * 0.18
        } else {
            h.center + h.edge * 0.15
        };
        let size = event.strength
            * if slam {
                1.
            } else if magic {
                0.65
            } else {
                0.31
            };
        if age < 1.6 {
            for i in 22..114 {
                let n = noise(i);
                let m = noise(i + 212);
                let a = i as f32 * 2.39996 + n * 0.37;
                let dir = ray(a);
                let t = age - m * 0.037;
                if t < 0. {
                    continue;
                }
                if i < 38 {
                    if !slam || matches!(event.kind, StrikeKind::Bolt | StrikeKind::Nova) {
                        continue;
                    }
                    let f = envelope(t / 0.115) * (1. - envelope((t - 0.16 - m * 0.16) / 0.44));
                    let p = base + dir * (0.22 + 0.41 * m) * size;
                    let up = (dir * (0.4 + n * 1.1) + Vec3::Y).normalize();
                    self.put(
                        i,
                        p - Vec3::Y * 0.044,
                        aim(up),
                        Vec3::new(0.038 + 0.06 * m, 0.12 + n * 0.33, 0.069) * f * size,
                    );
                } else if i < 86 {
                    let stone = i >= 72;
                    if stone && !slam {
                        continue;
                    }
                    let v = if magic {
                        dir * 1.4 + Vec3::Y * (m - 0.5) * 3. - h.shaft * (2. + n)
                    } else {
                        (dir * (0.82 + 3.32 * n) + Vec3::Y * (1.24 + 3.93 * m)) * size.sqrt()
                    };
                    let g = if magic { 0.6 } else { 5.3 };
                    let p = base + v * t - Vec3::Y * (g * t * t);
                    let f = (1. - envelope((t - 0.24 - m * 0.31) / 0.32)) * size;
                    if p.y > 0. && f > 0. {
                        if stone {
                            self.put(
                                i,
                                p,
                                Quat::from_axis_angle(
                                    (dir + Vec3::Y).normalize(),
                                    t * (5. + 13. * n),
                                ),
                                Vec3::splat((0.033 + 0.071 * n) * f),
                            );
                        } else {
                            self.put(
                                i,
                                p,
                                aim(v - Vec3::Y * (2. * g * t)),
                                Vec3::new(0.014, 0.055 + 0.18 * n, 0.014) * f,
                            );
                        }
                    }
                } else if i < 101 {
                    if matches!(event.kind, StrikeKind::Bolt) {
                        continue;
                    }
                    let f = envelope(t / 0.052) * (1. - envelope((t - 0.05) / 0.38));
                    let v = if magic {
                        h.shaft * -1. + dir * 0.22
                    } else {
                        dir * (0.23 + n * 2.4) + Vec3::Y * (0.76 + m)
                    };
                    self.put(
                        i,
                        base + dir * t * size * 0.53,
                        aim(v),
                        Vec3::new(0.068 + 0.078 * n, 0.39 + 0.86 * m, 0.058) * size * f,
                    );
                } else if slam {
                    let f = envelope(t / 0.15) * (1. - envelope((t - 0.45 - m * 0.2) / 0.8));
                    self.put(
                        i,
                        base + Vec3::Y * (n * 0.003),
                        Quat::from_rotation_y(a),
                        Vec3::new((0.65 + n) * f, 1., (0.76 + 1.24 * m) * f) * size,
                    );
                }
            }
            if slam {
                let radius = (0.12 + 2.67 * (1. - (-age * 3.1).exp())) * size;
                let fade = 1. - envelope((age - 0.11) / 0.52);
                if fade > 0.001 {
                    self.put(
                        114,
                        base,
                        Quat::from_rotation_y(age * 0.4),
                        Vec3::new(radius, size * fade, radius),
                    );
                }
                self.put(
                    115,
                    base,
                    Quat::IDENTITY,
                    Vec3::splat(size * 1.46 * (1. - envelope(age / 0.63))),
                );
            }
            for i in 127..128 {
                let a = i as f32 * 2.095 + time;
                let f = (1. - envelope((age - 0.06) / if magic { 0.67 } else { 0.34 })) * size;
                let p = base + ray(a) * age * 0.51 + Vec3::Y * age * 0.6;
                self.put(
                    i,
                    p,
                    Quat::from_rotation_y(a) * Quat::from_rotation_z(time * 1.9),
                    Vec3::splat((0.41 + age * 0.77) * f),
                );
            }
        }
        scene.pose_model(self.id, &self.joints);
    }
}

impl Effects {
    /// One depth-tested mark on the surface of the animated neck.
    pub(super) fn seal(
        &mut self,
        scene: &mut SceneManager,
        point: Vec3,
        rear: Vec3,
        time: f32,
        chains: [Option<(Vec3, Vec3)>; 2],
        visibility: f32,
    ) {
        if visibility <= 0. {
            scene.set_object_position(self.id, super::duel::BELOW);
            return;
        }
        self.joints[1..].fill(TINY);
        scene.set_object_transform(self.id, Vec3::ZERO, Vec3::ZERO, Vec3::ONE);
        // Specular glints on long, taut links make the approach legible at
        // courtyard scale. They fade at arm's length, clear of the blades.
        for (hand, chain) in chains.into_iter().enumerate() {
            let Some((grip, anchor)) = chain else {
                continue;
            };
            let v = anchor - grip;
            let len = v.length();
            let glint = envelope((len - 1.6) / 2.);
            if glint <= 0. {
                continue;
            }
            let orientation = aim(-v);
            for j in 0..12 {
                let u = (j as f32 / 12. + time * 0.49).fract();
                let width = 0.024 * glint * (0.6 + 0.4 * (u * 16. + time * 6.).cos());
                self.put(
                    38 + hand * 12 + j,
                    grip + v * (0.08 + 0.91 * u),
                    orientation,
                    Vec3::new(width, 0.058 * len * glint, width),
                );
            }
        }
        let q = aim(rear);
        let center = point + rear * 0.024;
        let r = 0.25 + 0.02 * (time * 6.).sin();
        self.put(115, center, q, Vec3::new(r, 0.12, r) * visibility);
        self.put(116, center, Quat::IDENTITY, Vec3::splat(0.082 * visibility));
        self.put(114, center, q, Vec3::new(0.258, 0.145, 0.258) * visibility);
        scene.pose_model(self.id, &self.joints);
    }
    pub(super) fn feedback(
        &mut self,
        scene: &mut SceneManager,
        flash: Option<(Vec3, f32)>,
        warning: Option<(Vec3, f32)>,
        received: bool,
    ) {
        if flash.is_none() && warning.is_none() {
            scene.set_object_position(self.id, Vec3::new(0., -340., 0.));
            return;
        }
        self.joints[1..].fill(TINY);
        scene.set_object_transform(self.id, Vec3::ZERO, Vec3::ZERO, Vec3::ONE);
        if let Some((point, age)) = flash {
            let u = (age / 0.32).clamp(0., 1.);
            // The hunter is only 0.39 m tall. Keep the impact at the edge
            // of the armor instead of covering the silhouette with a flare.
            let size = if received { 0.21 } else { 0.24 };
            self.put(
                116,
                point,
                Quat::IDENTITY,
                Vec3::splat(size * 0.67 * (1. - u).powi(3)),
            );
            for i in 0..15 {
                let dir = (ray(i as f32 * 2.39) + Vec3::Y * (noise(i) * 2. - 0.7)).normalize();
                self.put(
                    i + 86,
                    point + dir * u * (1. + noise(i) * 0.82) - Vec3::Y * 0.32 * u * u,
                    aim(dir),
                    Vec3::new(0.055, 0.43, 0.055) * (size * (1. - u)),
                );
            }
        }
        if let Some((target, r)) = warning {
            self.put(
                114,
                target.with_y(0.053),
                Quat::IDENTITY,
                Vec3::new(r, 0.54, r),
            );
        }
        scene.pose_model(self.id, &self.joints);
    }
}
