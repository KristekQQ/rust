use crate::{
    cue::{Pose, Strike},
    game::{Game, HALF, R, RAIL_TOP},
};
use glam::{vec3, EulerRot, Quat, Vec2, Vec3};
use std::f32::consts::{FRAC_PI_2, TAU};
use webgpu_wasm::gltf_loader::{ImportedMesh, ImportedVertex};
use webgpu_wasm::{
    cutting::CutMesh,
    scene::{RenderOptions, SceneManager},
};
const CLOTH: f32 = 0.78;
pub const Z: f32 = -1.53;
pub const RAIL: f32 = 0.133;
const HIDE: Vec3 = Vec3::new(0., -50., 0.);
const BRASS: Vec3 = vec3(0.66, 0.37, 0.105);
const BLACK: Vec3 = vec3(0.016, 0.019, 0.022);
const WOOD: Vec3 = vec3(0.185, 0.053, 0.021);
const FELT: Vec3 = vec3(0.012, 0.265, 0.162);
const IVORY: Vec3 = vec3(0.98, 0.89, 0.69);

#[derive(Default)]
struct Mesh {
    p: Vec<Vec3>,
    i: Vec<u32>,
    colors: Vec<Vec3>,
}
impl Mesh {
    fn tri(&mut self, a: u32, b: u32, c: u32, color: Vec3) {
        self.i.extend([a, b, c]);
        self.colors.push(color)
    }
    fn block(&mut self, p: Vec3, size: Vec3, color: Vec3) {
        let n = self.p.len() as u32;
        for i in 0..8 {
            let v = vec3((i & 1) as f32, ((i >> 1) & 1) as f32, ((i >> 2) & 1) as f32);
            self.p.push(p + (v - Vec3::splat(0.5)) * size);
        }
        for [a, b, c, d] in [
            [0, 2, 3, 1],
            [4, 5, 7, 6],
            [0, 1, 5, 4],
            [2, 6, 7, 3],
            [0, 4, 6, 2],
            [1, 3, 7, 5],
        ] {
            self.tri(n + a, n + b, n + c, color);
            self.tri(n + a, n + c, n + d, color);
        }
    }
    // Closed turned sections, bottom to top, on the local Y axis.
    fn turned(&mut self, p: Vec3, profile: &[(f32, f32, Vec3)], sides: u32) {
        let base = self.p.len() as u32;
        for (j, &(y, r, color)) in profile.iter().enumerate() {
            let row = base + sides * j as u32;
            for k in 0..sides {
                let (s, c) = (TAU * k as f32 / sides as f32).sin_cos();
                self.p.push(p + vec3(r * c, y, r * s));
                let a = row + k;
                let b = row + (k + 1) % sides;
                if j > 0 {
                    self.tri(a - sides, a, b, color);
                    self.tri(a - sides, b, b - sides, color);
                }
            }
        }
        let last = base + sides * (profile.len() as u32 - 1);
        for k in 1..sides - 1 {
            self.tri(base, base + k, base + k + 1, profile[0].2);
            self.tri(last, last + k + 1, last + k, profile.last().unwrap().2);
        }
    }
    fn add(self, sc: &mut SceneManager, smooth: bool, fixed: bool) -> Result<u32, String> {
        let mut mesh = CutMesh::new(self.p, &self.i, Vec3::ONE)?;
        for (tri, color) in mesh.triangles.iter_mut().zip(self.colors) {
            tri.color = color;
        }
        if smooth {
            mesh.smooth_normals();
        }
        let id = sc.add_triangle_mesh(mesh)?;
        sc.set_render_options(
            id,
            RenderOptions {
                is_static: fixed,
                casts_shadow: false,
                receives_shadow: false,
                ..Default::default()
            },
        );
        Ok(id)
    }
}
// A matte surface uses baked vertex colours. Hard point-light highlights
// belong on the balls and polished rail, not the weave or score display.
fn matte(
    sc: &mut SceneManager,
    half: Vec2,
    n: u32,
    shade: impl Fn(f32, f32) -> Vec3,
) -> Result<u32, String> {
    let mut mesh = ImportedMesh {
        vertices: vec![],
        indices: vec![],
        bounds_min: [-half.x, -half.y, 0.],
        bounds_max: [half.x, half.y, 0.001],
        warnings: vec![],
    };
    for j in 0..=n {
        for i in 0..=n {
            let x = 2. * i as f32 / n as f32 - 1.;
            let y = 2. * j as f32 / n as f32 - 1.;
            mesh.vertices.push(ImportedVertex {
                position: [half.x * x, half.y * y, 0.],
                normal: [0., 0., 1.],
                color: shade(x, y).to_array(),
            });
            if i < n && j < n {
                let a = j * (n + 1) + i;
                mesh.indices
                    .extend([a, a + 1, a + n + 2, a, a + n + 2, a + n + 1]);
            }
        }
    }
    sc.add_illustration_panel(mesh)
}
fn felt_shadow(sc: &mut SceneManager) -> Result<u32, String> {
    let mut m = ImportedMesh {
        vertices: vec![],
        indices: vec![],
        bounds_min: [-0.037, -0.037, 0.],
        bounds_max: [0.037, 0.037, 0.001],
        warnings: vec![],
    };
    for (r, shade) in [
        (0., 0.04),
        (0.012, 0.08),
        (0.023, 0.27),
        (0.032, 0.58),
        (0.037, 0.8),
    ] {
        for k in 0..32 {
            let (s, c) = (TAU * k as f32 / 32.).sin_cos();
            let a = m.vertices.len() as u32;
            m.vertices.push(ImportedVertex {
                position: [r * c, r * s, 0.],
                normal: [0., 0., 1.],
                color: (FELT * shade).to_array(),
            });
            if a >= 32 {
                let b = a / 32 * 32 + (k + 1) % 32;
                m.indices.extend([a - 32, a, b]);
                if a >= 64 {
                    m.indices.extend([a - 32, b, b - 32]);
                }
            }
        }
    }
    sc.add_illustration_panel(m)
}
fn furniture(sc: &mut SceneManager) -> Result<u32, String> {
    let mut m = Mesh::default();
    let w = HALF.x;
    let l = HALF.y;
    let rail = RAIL;
    let origin = vec3(0., CLOTH, Z);
    for x in [-0.48, 0.48] {
        for z in [-0.99, 0.99] {
            m.turned(
                vec3(x, 0., Z + z),
                &[
                    (0., 0.116, BLACK),
                    (0.035, 0.116, BLACK),
                    (0.049, 0.106, BRASS),
                    (0.062, 0.106, BLACK),
                    (0.085, 0.095, WOOD),
                    (0.38, 0.076, WOOD),
                    (0.413, 0.098, WOOD),
                    (0.425, 0.098, BRASS),
                    (0.46, 0.092, BLACK),
                    (0.53, 0.126, WOOD),
                    (0.6, 0.126, WOOD),
                ],
                24,
            );
        }
    }
    let mut trim = Mesh::default();
    let width = 2. * (w + rail);
    let length = 2. * (l + rail);
    for (y, h, inset, c) in [
        (-0.219, 0.037, 0.104, BLACK),
        (-0.197, 0.007, 0.086, BRASS),
        (-0.116, 0.155, 0.068, WOOD),
        (-0.045, 0.016, 0.046, BLACK),
        (-0.029, 0.014, 0.02, BRASS),
        (-0.015, 0.02, 0., BLACK),
    ] {
        m.block(
            origin + Vec3::Y * y,
            vec3(width - inset, h, length - inset),
            c,
        );
    }
    let cloth = matte(sc, HALF, 64, |x, y| {
        let edge = 1. - x.abs().max(y.abs());
        let pool = 1.04 - 0.15 * x * x - 0.23 * y * y - 0.28 * (-edge * 38.).exp();
        FELT * pool + vec3(0., 0.002, 0.018) * (x + 1.)
    })?;
    sc.set_object_transform(cloth, origin, vec3(-FRAC_PI_2, 0., 0.), Vec3::ONE);
    for side in [-1., 1.] {
        // Recessed gold pinstripe, inset ebony apron and ribs on all four
        // faces. Only the single trim mesh changes brightness after a point.
        let gold = vec3(0.84, 0.38, 0.054);
        for long in [true, false] {
            let (span, depth) = if long {
                (l + rail, w + rail)
            } else {
                (w + rail, l + rail)
            };
            let panel = |mesh: &mut Mesh,
                         along: f32,
                         y: f32,
                         out: f32,
                         length: f32,
                         h: f32,
                         t: f32,
                         color: Vec3| {
                let p = vec3(along, y, (depth + out) * side);
                let dim = vec3(length, h, t);
                let swap = |v: Vec3| if long { vec3(v.z, v.y, v.x) } else { v };
                mesh.block(origin + swap(p), swap(dim), color);
            };
            panel(
                &mut m,
                0.,
                -0.118,
                -0.032,
                2. * span - 0.28,
                0.105,
                0.009,
                BLACK,
            );
            panel(
                &mut m,
                0.,
                -0.118,
                -0.027,
                2. * span - 0.32,
                0.089,
                0.004,
                vec3(0.058, 0.020, 0.014),
            );
            for y in [-0.154, -0.082] {
                panel(&mut m, 0., y, -0.023, 2. * span - 0.36, 0.003, 0.005, BRASS);
            }
            for end in [-1., 1.] {
                for i in 0..3 {
                    panel(
                        &mut m,
                        (span - 0.211 - i as f32 * 0.018) * end,
                        -0.118,
                        -0.022,
                        0.006,
                        0.051,
                        0.008,
                        BRASS,
                    );
                }
            }
            panel(
                &mut trim,
                0.,
                -0.012,
                0.001,
                2. * span - 0.022,
                0.004,
                0.003,
                gold,
            );
            panel(
                &mut trim,
                0.,
                0.0445,
                -0.014,
                2. * span - 2. * rail,
                0.001,
                0.0025,
                gold,
            );
        }
        for (offset, wide, top, c) in [
            (0.017, 0.034, RAIL_TOP, FELT * 0.75),
            (0.04, 0.012, 0.043, BLACK),
            (0.048, 0.004, 0.044, BRASS),
            (0.087, 0.074, 0.044, WOOD),
            (0.127, 0.006, 0.042, BRASS),
            (0.1315, 0.003, 0.038, BLACK),
        ] {
            let height = top + 0.006;
            let y = top - height / 2.;
            m.block(
                origin + vec3((w + offset) * side, y, 0.),
                vec3(wide, height, 2. * l),
                c,
            );
            m.block(
                origin + vec3(0., y, (l + offset) * side),
                vec3(2. * w, height, wide),
                c,
            );
        }
        for end in [-1., 1.] {
            let p = origin + vec3(side * (w + rail / 2.), 0., end * (l + rail / 2.));
            m.block(p + Vec3::Y * 0.018, vec3(rail, 0.054, rail), BLACK);
            m.turned(
                p,
                &[
                    (0.045, 0.026, BRASS),
                    (0.047, 0.024, BRASS),
                    (0.048, 0.016, WOOD),
                ],
                24,
            );
        }
        for i in -3_i32..=3 {
            let d = i as f32 * l / 4.;
            let mark =
                |m: &mut Mesh, p| m.turned(p, &[(0.044, 0.009, BRASS), (0.045, 0.008, IVORY)], 4);
            mark(&mut m, origin + vec3(side * (w + 0.084), 0., d));
            if i.abs() < 2 {
                mark(&mut m, origin + vec3(d, 0., side * (l + 0.084)));
            }
        }
    }
    m.add(sc, false, true)?;
    let id = trim.add(sc, false, false)?;
    sc.set_emission(id, 0.45);
    Ok(id)
}
fn ball(sc: &mut SceneManager, color: Vec3) -> Result<u32, String> {
    let mut m = Mesh::default();
    let profile: Vec<_> = (0..=32)
        .map(|i| {
            let angle = (i as f32 / 32. - 0.5) * (std::f32::consts::PI - 0.012);
            (angle.sin(), angle.cos(), color)
        })
        .collect();
    m.turned(Vec3::ZERO, &profile, 48);
    // Six small registration spots make draw and follow visible on the cue balls.
    if color.x > 0.8 {
        for (tri, c) in m.i.chunks_exact(3).zip(&mut m.colors) {
            let n =
                (m.p[tri[0] as usize] + m.p[tri[1] as usize] + m.p[tri[2] as usize]).normalize();
            if n.abs().max_element() > 0.993 {
                *c = vec3(0.48, 0.007, 0.006);
            }
        }
    }
    let id = m.add(sc, true, false)?;
    sc.set_emission(id, 0.16);
    Ok(id)
}
fn cue(sc: &mut SceneManager) -> Result<u32, String> {
    let mut m = Mesh::default();
    let maple = vec3(0.81, 0.51, 0.23);
    let blue = vec3(0.04, 0.27, 0.52);
    m.turned(
        Vec3::ZERO,
        &[
            (-0.006, 0.003, blue),
            (-0.004, 0.006, blue),
            (0.002, 0.006, blue),
            (0.019, 0.0062, IVORY),
            (0.022, 0.0063, BLACK),
            (0.68, 0.0105, maple),
            (0.69, 0.0106, BRASS),
            (0.71, 0.0107, BLACK),
            (0.72, 0.0108, IVORY),
            (0.945, 0.013, WOOD),
            (0.953, 0.013, BRASS),
            (1.32, 0.015, BLACK),
            (1.327, 0.015, BRASS),
            (1.389, 0.016, WOOD),
            (1.399, 0.016, IVORY),
            (1.41, 0.016, BLACK),
        ],
        24,
    );
    for p in &mut m.p {
        *p = Quat::from_rotation_x(FRAC_PI_2) * *p;
    }
    m.add(sc, false, false)
}
#[path = "club_ui.rs"]
mod club_ui;
pub use club_ui::Hint;
// Lift the butt when the line of the shaft crosses a nearby cushion.
// Keep the measured elevation for steep strokes, including during recoil.
fn cue_transform(contact: Vec3, axis: Vec3, tip: Vec3) -> (Vec3, Vec3) {
    let local = Vec2::new(contact.x, contact.z - Z);
    let back = Vec2::new(-axis.x, -axis.z).normalize();
    let mut run = 1.41_f32;
    for a in 0..2 {
        if back[a].abs() > 1e-5 {
            run = run.min((HALF[a] * back[a].signum() - local[a]) / back[a]);
        }
    }
    let clearance = ((CLOTH + 0.056 - contact.y) / run.max(0.035)).clamp(0.071, 0.82);
    let pitch = (-axis.y).asin().max(clearance.atan());
    let draw = (contact - tip).dot(axis).max(0.);
    let mut lifted = tip + Vec3::Y * (draw * (pitch.sin() + axis.y).max(0.));
    if draw * pitch.cos() >= run {
        lifted.y = lifted.y.max(CLOTH + 0.055);
    }
    lifted.y = lifted.y.max(CLOTH + 0.006);
    (lifted, vec3(-pitch, back.x.atan2(back.y), 0.))
}

struct Follow {
    start: Vec3,
    direction: Vec3,
    speed: f32,
    elapsed: f32,
}
impl Follow {
    fn tip(&self) -> Vec3 {
        let t = self.elapsed;
        let retract = ((t - 0.085) / 0.155).clamp(0., 1.);
        let reach = 0.042 * self.speed * (1. - (-t * 15.).exp());
        let clearance = (self.start.y - CLOTH - 0.006).max(0.) / (-self.direction.y).max(0.001);
        let reach = reach.min(clearance) - 0.22 * retract * retract;
        self.start + self.direction * reach + Vec3::Y * (0.075 * retract)
    }
}
// Geometric first contact only. The direction of the white after impact
// depends on stroke speed and spin and is deliberately not predicted here.
fn first_contact(pos: [Vec2; 3], d: Vec2) -> (f32, bool) {
    let edge = HALF - Vec2::splat(R);
    let mut distance = f32::INFINITY;
    for a in 0..2 {
        if d[a].abs() > 1e-6 {
            distance = distance.min((edge[a] * d[a].signum() - pos[0][a]) / d[a]);
        }
    }
    let mut ball = false;
    for target in &pos[1..] {
        let v = *target - pos[0];
        let along = v.dot(d);
        let lateral = v.perp_dot(d);
        let square = (2. * R).powi(2) - lateral * lateral;
        if along > 0. && square >= 0. {
            let at = along - square.sqrt();
            if at < distance {
                distance = at;
                ball = true;
            }
        }
    }
    (distance.max(0.), ball)
}

fn aim_circle(sc: &mut SceneManager, color: Vec3) -> Result<u32, String> {
    let mut mesh = ImportedMesh {
        vertices: vec![],
        indices: vec![],
        bounds_min: [-R, -R, 0.],
        bounds_max: [R, R, 0.001],
        warnings: vec![],
    };
    for k in 0..48 {
        let (s, c) = (TAU * k as f32 / 48.).sin_cos();
        for r in [R - 0.0045, R] {
            mesh.vertices.push(ImportedVertex {
                position: [c * r, s * r, 0.],
                normal: [0., 0., 1.],
                color: color.to_array(),
            });
        }
        let a = k * 2;
        let b = (a + 2) % 96;
        mesh.indices.extend([a, a + 1, b + 1, a, b + 1, b]);
    }
    let id = sc.add_illustration_panel(mesh)?;
    sc.set_object_position(id, HIDE);
    Ok(id)
}

#[path = "gloves.rs"]
mod gloves;
pub use gloves::Gloves;

pub struct Table {
    balls: [u32; 3],
    shadows: [u32; 3],
    spin: [Quat; 3],
    cue: u32,
    line: u32,
    marker: [u32; 2],
    guide: bool,
    pub board: club_ui::Board,
    watching: bool,
    trim: u32,
    flash: f32,
    foul_time: f32,
    was_foul: bool,
    follow: Option<Follow>,
    points: u32,
}
impl Table {
    pub fn new(sc: &mut SceneManager) -> Result<Self, String> {
        let trim = furniture(sc)?;
        sc.add_light(vec3(0.48, 2.52, -1.23), vec3(0.74, 0.65, 0.52));
        sc.add_light(vec3(-1.85, 1.98, -2.84), vec3(0.14, 0.23, 0.35));
        sc.add_light(vec3(-0.9, 1.58, 0.37), vec3(0.25, 0.143, 0.073));
        let balls = [
            ball(sc, IVORY)?,
            ball(sc, vec3(0.99, 0.52, 0.009))?,
            ball(sc, vec3(0.76, 0.012, 0.015))?,
        ];
        let mut shadows = [0; 3];
        for id in &mut shadows {
            *id = felt_shadow(sc)?;
        }
        let mut line = Mesh::default();
        for i in 0..22 {
            line.block(
                vec3(0., 0., -(i as f32 * 0.037 + 0.067)),
                vec3(0.0028, 0.001, 0.019),
                IVORY,
            );
        }
        let line = line.add(sc, false, false)?;
        sc.set_emission(line, 0.35);
        let board = club_ui::Board::new(sc)?;
        Ok(Self {
            balls,
            shadows,
            spin: [Quat::IDENTITY; 3],
            cue: cue(sc)?,
            line,
            marker: [
                aim_circle(sc, IVORY)?,
                aim_circle(sc, vec3(1., 0.63, 0.04))?,
            ],
            guide: true,
            board,
            watching: false,
            trim,
            flash: 0.,
            foul_time: 0.,
            was_foul: false,
            follow: None,
            points: 0,
        })
    }
    #[cfg(target_arch = "wasm32")]
    pub fn help(&mut self, _: &mut SceneManager, on: bool) {
        self.guide = on;
    }
    pub fn mode(&mut self, sc: &mut SceneManager, watching: bool) {
        self.watching = watching;
        self.board.open = false;
        self.flash = 0.;
        self.points = 0;
        self.foul_time = 0.;
        self.was_foul = false;
        sc.set_emission(self.trim, 0.45);
    }
    #[cfg(target_arch = "wasm32")]
    pub fn demo_hands(&self, white: Vec2, pose: Option<Pose>) -> Option<(Vec3, Vec3, Vec3)> {
        let (contact, axis, tip) = if let Some(pose) = pose {
            let p = world(white);
            (p + pose.aim.contact(), pose.aim.axis(), p + pose.tip)
        } else {
            let f = self.follow.as_ref().filter(|f| f.elapsed < 0.24)?;
            (f.start, f.direction, f.tip())
        };
        let (tip, rot) = cue_transform(contact, axis, tip);
        let back = Quat::from_euler(EulerRot::YXZ, rot.y, rot.x, 0.) * Vec3::Z;
        Some((contact + back * 0.215, tip + back * 0.64, -back))
    }
    pub fn hold(&mut self, sc: &mut SceneManager, frame: crate::live::Frame) {
        // A live shaft passes through the measured grips, even at the rail.
        let axis = frame.axis;
        let rot = vec3(axis.y.clamp(-1., 1.).asin(), (-axis.x).atan2(-axis.z), 0.);
        sc.set_object_transform(self.cue, frame.tip, rot, Vec3::ONE);
    }
    pub fn strike(&mut self, white: Vec2, strike: &Strike) {
        self.follow = Some(Follow {
            start: world(white) + strike.aim.contact(),
            direction: strike.aim.axis(),
            speed: strike.speed,
            elapsed: 0.,
        });
    }
    fn clear_marker(&self, sc: &mut SceneManager) {
        for id in self.marker {
            sc.set_object_position(id, HIDE);
        }
    }
    pub fn hide_cue(&mut self, sc: &mut SceneManager) {
        self.clear_marker(sc);
        self.follow = None;
        sc.set_object_position(self.cue, HIDE);
        sc.set_object_position(self.line, HIDE);
    }
    pub fn update(
        &mut self,
        sc: &mut SceneManager,
        g: &Game,
        dt: f32,
        pose: Option<Pose>,
        locked: bool,
        _reverse: bool,
    ) {
        for i in 0..3 {
            self.spin[i] = (Quat::from_scaled_axis(g.omega[i] * dt) * self.spin[i]).normalize();
            let (y, x, z) = self.spin[i].to_euler(EulerRot::YXZ);
            let p = world(g.pos[i]);
            sc.set_object_transform(
                self.balls[i],
                p + Vec3::Y * g.height[i],
                vec3(x, y, z),
                Vec3::splat(R),
            );
            sc.set_object_transform(
                self.shadows[i],
                p - Vec3::Y * (R - 0.00035),
                vec3(-FRAC_PI_2, 0., 0.),
                Vec3::splat((1. + g.height[i] / R).sqrt().recip()),
            );
        }
        if let Some(pose) = pose {
            let d = pose.aim.guide();
            let yaw = (-d.x).atan2(-d.y);
            let p = world(g.pos[0]);
            let (tip, rot) = cue_transform(p + pose.aim.contact(), pose.aim.axis(), p + pose.tip);
            sc.set_object_transform(self.cue, tip, rot, Vec3::ONE);
            let (distance, ball) = first_contact(g.pos, d);
            // Actual clearance depends on the speed of the upcoming stroke.
            let tuning =
                self.guide && locked && !self.watching && !pose.aim.steep() && !pose.aim.scoop();
            let length = if tuning { distance } else { distance.min(0.88) };
            if tuning && distance > 0.012 {
                let centre = world(g.pos[0] + d * distance) - Vec3::Y * (R - 0.0017);
                sc.set_object_transform(
                    self.marker[ball as usize],
                    centre,
                    vec3(-FRAC_PI_2, 0., 0.),
                    Vec3::ONE,
                );
                sc.set_object_position(self.marker[(!ball) as usize], HIDE);
            } else {
                self.clear_marker(sc);
            }
            if self.guide && !self.watching && length > 0.09 {
                sc.set_object_transform(
                    self.line,
                    p - Vec3::Y * (R - 0.0012),
                    vec3(0., yaw, 0.),
                    vec3(1., 1., length / 0.88),
                );
            } else {
                sc.set_object_position(self.line, HIDE);
            }
        } else if let Some(f) = self
            .follow
            .as_mut()
            .filter(|f| g.moving() && f.elapsed < 0.24)
        {
            // Complete the visible stroke from the contact location. It is
            // disconnected from the ball now, even on an immediate rebound.
            for id in self.marker {
                sc.set_object_position(id, HIDE);
            }
            f.elapsed += dt;
            let tip = f.tip();
            let (tip, rot) = cue_transform(f.start, f.direction, tip);
            sc.set_object_transform(self.cue, tip, rot, Vec3::ONE);
            sc.set_object_position(self.line, HIDE);
        } else {
            self.hide_cue(sc);
        }
        if g.score > self.points && (g.moving() || g.jump_shot) {
            self.flash = 0.65;
        }
        if self.flash > 0. {
            self.flash = (self.flash - dt).max(0.);
            sc.set_emission(self.trim, 0.45 + 2.55 * (self.flash / 0.65).powi(2));
        }
        self.points = g.score;
        if g.foul && !self.was_foul {
            self.foul_time = 1.6;
        }
        self.was_foul = g.foul;
        self.foul_time = (self.foul_time - dt).max(0.);
        if g.foul && !locked && self.foul_time > 0. {
            self.board.idle = Hint::Out;
        }
        let spin = pose
            .filter(|p| {
                locked
                    || self.board.idle == Hint::Bridge
                    || p.aim.elevation > 0.
                    || p.aim.offset != Vec2::ZERO
            })
            .map(|p| p.aim.on_ball());
        self.board.update(sc, g, self.watching, spin);
    }
}
pub fn world(p: Vec2) -> Vec3 {
    vec3(p.x, CLOTH + R, p.y + Z)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn guide_stops_at_first_ball_or_at_playable_edge() {
        let pos = [Vec2::ZERO, vec2(0., -0.9), vec2(R, -0.5)];
        let (distance, hit) = first_contact(pos, Vec2::NEG_Y);
        assert!(hit);
        assert!((distance - (0.5 - 3_f32.sqrt() * R)).abs() < 1e-6);
        for d in [Vec2::X, Vec2::NEG_X, Vec2::Y] {
            let (distance, hit) = first_contact(pos, d);
            assert!(!hit);
            assert!((distance - (HALF.dot(d.abs()) - R)).abs() < 1e-6);
        }
        let d = Vec2::new(0.7, 0.4).normalize();
        let (distance, hit) = first_contact(pos, d);
        assert!(!hit);
        assert!((distance * d.x - (HALF.x - R)).abs() < 1e-6);
    }
    use glam::vec2;
    #[test]
    fn shaft_clears_all_four_rails_during_backswing() {
        for d in [Vec2::X, Vec2::NEG_X, Vec2::Y, Vec2::NEG_Y] {
            let axis = vec3(d.x, 0., d.y);
            let contact = world(-d * (HALF - Vec2::splat(0.14)));
            for draw in [0., 0.07, 0.18] {
                let (p, r) = cue_transform(contact, axis, contact - axis * draw);
                let shaft = Quat::from_euler(EulerRot::YXZ, r.y, r.x, r.z) * Vec3::Z;
                let crossing = p + shaft * ((0.14_f32 - draw).max(0.) / shaft.dot(-axis));
                assert!(crossing.y > CLOTH + 0.053);
                assert!(shaft.dot(-axis) > 0.88);
            }
        }
    }
}
