//! Optional inspection of the same shapes used by the fixed-step simulation.
//! No projection or BVH replay when the layer is closed.
use super::super::wire::Wire;
use super::*;
use glam::Mat4;

const BODY: u32 = 1;
const HOOKS: u32 = 2;
const WEAPONS: u32 = 4;
const SKILLS: u32 = 8;
const AABBS: u32 = 16;
const BVH: u32 = 32;

fn layer(w: &mut Wire, paths: &mut Vec<Value>, kind: &str) {
    let edges = w.take();
    let fill = w.take_fill();
    if !edges.is_empty() || !fill.is_empty() {
        paths.push(json!([kind, edges, fill]));
    }
}
fn draw_box(w: &mut Wire, Box3(min, max): Box3) {
    w.aabb(min, max);
}
fn shape(w: &mut Wire, v: Volume) {
    match v {
        Volume::Column {
            base,
            radius,
            height,
            yaw,
            half,
        } => w.sector(base, radius, height, yaw, half),
        Volume::Orb { center, radius } => w.sphere(center, radius),
    }
}
fn dimensions(v: Volume) -> Value {
    match v {
        Volume::Column {
            radius,
            height,
            half,
            ..
        } => json!([radius, height, 2. * half.to_degrees()]),
        Volume::Orb { radius, .. } => json!([radius, 2. * radius, 0.]),
    }
}

impl Duel {
    pub(crate) fn debug_shapes(
        &self,
        vp: Mat4,
        width: f32,
        height: f32,
        mask: u32,
        cursor: [f32; 2],
    ) -> String {
        let mut w = Wire::new(vp, width, height);
        let mut paths = vec![];
        let b = &self.boss;
        let f = self.focused();
        let hunters = || std::iter::once(&self.fighter).chain(&self.partners);
        let alive = hunters()
            .enumerate()
            .fold(0u8, |mask, (i, h)| mask | (u8::from(h.vitals.hp > 0) << i));
        let death = smooth(self.over / 0.92);
        let g = b.geom(b.key(self.time, if b.vitals.hp == 0 { death } else { 0. }));
        let a = &b.actions[b.index];
        let r = blade_radius(a.pose.rig.weapon);
        let mut trace = Value::Null;
        let [x, y] = cursor;
        let pick =
            mask & (HOOKS | BVH) != 0 && (0. ..width).contains(&x) && (0. ..height).contains(&y);
        let mut measure = Value::Null;
        if mask & AABBS != 0 {
            draw_box(&mut w, g.body_box());

            draw_box(&mut w, Box3::segment(g.blade, r));
            for f in hunters() {
                draw_box(&mut w, f.hurt_body().bounds());
                for blade in f.blades {
                    draw_box(&mut w, Box3::segment(blade, 0.));
                }
                if let Some(s) = f.sweep {
                    draw_box(&mut w, Box3::segment(s, 0.));
                }
            }
            layer(&mut w, &mut paths, "box");
        }
        if mask & BODY != 0 {
            for ((a, b), r) in g.body.0 {
                w.capsule(a, b, r);
            }
            layer(&mut w, &mut paths, "body");
            for ((a, b), r) in hunters().flat_map(|f| f.hurt_body().0) {
                w.capsule(a, b, r);
            }
            layer(&mut w, &mut paths, "hunter");
        }
        if mask & HOOKS != 0 {
            for (i, frame) in g.armor_frames.iter().enumerate() {
                let (min, max) = f.armor.bounds(i);
                w.obb(*frame, min, max);
                if let Some(bb) = f.armor.mixed_bounds(&g.armor_frames, i) {
                    w.aabb(bb.center - bb.half_extent, bb.center + bb.half_extent);
                }
            }
            layer(&mut w, &mut paths, "grip");
            for anchor in hunters().flat_map(|f| f.player.hooks.iter().flatten()) {
                w.sphere(*anchor, 0.088);
            }
            layer(&mut w, &mut paths, "hit");
        }
        if mask & (HOOKS | BODY) != 0 {
            w.sphere(g.weak, SEAL_RADIUS);
            w.line(g.weak, g.weak + g.rear * 0.52);
            layer(&mut w, &mut paths, "weak");
        }
        if pick || mask & BVH != 0 {
            let inspection = if pick {
                let inv = vp.inverse();
                let near =
                    inv.project_point3(Vec3::new(2. * x / width - 1., 1. - 2. * y / height, 0.));
                let mid =
                    inv.project_point3(Vec3::new(2. * x / width - 1., 1. - 2. * y / height, 0.5));
                f.armor.probe(
                    &g.armor_frames,
                    near,
                    near + (mid - near).normalize_or_zero() * 100.,
                )
            } else {
                f.plate.map(|point| {
                    (
                        f.slot,
                        f.armor.contact(&g.armor_frames, f.slot, point),
                        f.armor.trace(f.slot, f.aim_local, f.end_local),
                    )
                })
            };
            if let Some((slot, impact, t)) = inspection {
                let frame = g.armor_frames[slot];
                let mut passed = 0;
                for keep in [false, true] {
                    for (bb, ok) in &t.nodes {
                        if *ok != keep {
                            continue;
                        }
                        if keep {
                            passed += 1;
                        }
                        if mask & BVH != 0 {
                            w.obb(
                                frame,
                                bb.center - bb.half_extent,
                                bb.center + bb.half_extent,
                            );
                        }
                    }
                    layer(&mut w, &mut paths, if keep { "pass" } else { "prune" });
                }
                if !pick {
                    w.line(frame.transform_point3(f.aim_local), impact);
                }
                w.sphere(impact, if pick { 0.085 } else { 0.043 });
                layer(&mut w, &mut paths, "ray");
                if let Some(tri) = t.hit {
                    w.triangle(tri.map(|p| frame.transform_point3(p)));
                    layer(&mut w, &mut paths, "hit");
                }
                trace = json!([t.nodes.len(), passed, t.candidates, t.total, slot]);
            } else if !pick {
                for (i, frame) in g.armor_frames.iter().enumerate() {
                    let (min, max) = f.armor.bounds(i);
                    w.obb(*frame, min, max);
                }
                layer(&mut w, &mut paths, "pass");
            }
        }
        if mask & WEAPONS != 0 {
            w.capsule(g.blade.0, g.blade.1, r);
            layer(&mut w, &mut paths, "weapon");
            for f in hunters() {
                for (h, t) in f.blades {
                    w.line(h, t);
                }
                if let Some((h, t)) = f.sweep {
                    w.line(h, t);
                }
            }
            layer(&mut w, &mut paths, "edge");
        }
        if mask & (SKILLS | AABBS) != 0 && self.over <= 0. {
            let mut display = |v: Volume, active: bool, spent: bool| {
                if mask & AABBS != 0 {
                    draw_box(&mut w, v.bounds());
                    layer(&mut w, &mut paths, "box");
                }
                if mask & SKILLS != 0 {
                    measure = dimensions(v);
                    shape(&mut w, v);
                    layer(
                        &mut w,
                        &mut paths,
                        if spent {
                            "spent"
                        } else if active {
                            "danger"
                        } else {
                            "forecast"
                        },
                    );
                }
            };
            let mut blade = false;
            let mut armed = false;
            let mut live_blade = false;
            if b.phase == Phase::Stomp && b.time <= 0.77 + H {
                display(b.stomp(), b.time >= 0.77, false);
            }
            if b.phase == Phase::Strike {
                for (i, s) in a.pose.clip.strikes.iter().enumerate() {
                    if i == 0 && a.id == "parry" {
                        if b.time <= s.end {
                            display(b.guard(&g), b.guarding(), false);
                        }
                        continue;
                    }
                    if b.time < s.start - 0.85 {
                        continue;
                    }
                    if let Some(v) = b.area(i, true) {
                        display(v, b.time >= s.at, (b.fired[i] & alive) == alive);
                    }
                    if contact_kind(s.kind) && b.time <= s.end {
                        blade = true;
                        live_blade |= (b.fired[i] & alive) != alive;
                        armed |= b.time >= s.start && (b.fired[i] & alive) != alive;
                    }
                }
            }
            if mask & SKILLS != 0 && blade {
                w.capsule(g.blade.0, g.blade.1, r);
                layer(
                    &mut w,
                    &mut paths,
                    if !live_blade {
                        "spent"
                    } else if armed {
                        "danger"
                    } else {
                        "forecast"
                    },
                );
            }
            for f in hunters() {
                if let Some((h, t)) = f.sweep.filter(|_| mask & SKILLS != 0) {
                    w.line(h, t);
                    if let Some((i, _)) = f.swing {
                        w.line(f.blades[i].0, t);
                    }
                }
                layer(&mut w, &mut paths, "edge");
            }
            if let Phase::Throw(grab) = b.phase {
                let (palm, r) = Throw::palm(&g);
                if mask & AABBS != 0 {
                    draw_box(&mut w, Box3::segment(palm, r));
                    layer(&mut w, &mut paths, "box");
                }
                if mask & SKILLS != 0 {
                    w.capsule(palm.0, palm.1, r);
                    layer(
                        &mut w,
                        &mut paths,
                        if grab.active(b.time) {
                            "danger"
                        } else {
                            "forecast"
                        },
                    );
                }
            }
        }
        json!({"paths":paths,"trace":trace,"measure":measure,"pick":pick}).to_string()
    }
}
