//! An external study rig, +Z forward. Hook timing, player root and damage
//! come from the game. The aerial roll is isolated from the first-person view.
use super::{transfer, App, Mat4, RenderView, Result, Vec3, START, STEP};
use glam::{vec3, EulerRot, Quat};
use std::{
    f32::consts::{PI, TAU},
    path::Path,
    sync::Arc,
};
use webgpu_wasm::{
    gltf_loader,
    gltf_model::{
        AnimationChannel, AnimationClip, AnimationProperty, Interpolation, ModelAsset, NodeTrs,
    },
    scene::SceneManager,
};

#[path = "accents.rs"]
mod accents;
const AXIS: Vec3 = vec3(-0.62, 0.653, 0.439);
const BONES: usize = 16;
fn ease(t: f32, from: f32, to: f32) -> f32 {
    let x = ((t - from) / (to - from)).clamp(0., 1.);
    x * x * (3. - 2. * x)
}
fn pulse(t: f32, start: f32, peak: f32, end: f32) -> f32 {
    ease(t, start, peak) * (1. - ease(t, peak, end))
}

// Two-link solve from bind offsets. The pole steers knees and elbows,
// clamping reach before the singular case of a perfectly straight joint.
fn reach(j: &mut [NodeTrs; BONES], root: usize, target: Vec3, pole: Vec3, end: Quat) {
    let a = j[root + 1].translation;
    let b = j[root + 2].translation;
    let (u, v) = (a.length(), b.length());
    let goal = target - j[root].translation;
    let dir = goal.normalize_or(Vec3::NEG_Y);
    let d = goal.length().clamp((u - v).abs() + 0.002, u + v - 0.002);
    let k = (u * u - v * v + d * d) / (2. * d);
    let bend = (pole - dir * dir.dot(pole)).normalize_or(dir.any_orthonormal_vector());
    let joint = dir * k + bend * (u * u - k * k).max(0.).sqrt();
    let upper = Quat::from_rotation_arc(a / u, joint.normalize());
    let lower = Quat::from_rotation_arc(b / v, (dir * d - joint).normalize());
    j[root].rotation = upper;
    j[root + 1].rotation = upper.inverse() * lower;
    j[root + 2].rotation = lower.inverse() * end;
}

fn time(frame: f32, arc: bool, switch: bool) -> f32 {
    if switch {
        // During the long crossing keep a driven, compact pose, then
        // synchronise the sword with the recorded right-hand strike.
        if frame < 60. {
            frame
        } else if frame < 320. {
            60. + (frame - 60.) * 0.38
        } else {
            frame - 161.2
        }
    } else if arc {
        frame - 103. * ease(frame, 52., 286.)
    } else {
        frame
    }
}
fn pose(mut j: [NodeTrs; BONES], frame: f32, arc: bool, switch: bool) -> [NodeTrs; BONES] {
    let t = time(frame, arc, switch);
    // Countermovement, extension, knee drive, release and a compact aerial turn.
    let load = pulse(t, -66., -7., 27.);
    let thrust = ease(t, -22., 17.);
    let flight = ease(t, -2., 58.);
    let lift = pulse(t, 7., 69., 152.);
    let tuck = pulse(t, 110., 168., 220.);
    let wind = pulse(t, 160., 218., 249.);
    let sweep = ease(t, 219., 258.);
    let settle = ease(t, 259., 328.);
    let follow = sweep * (1. - 0.72 * settle);
    let lean = 0.13 + 0.29 * load + flight * 0.63 - 0.23 * lift + 0.26 * tuck - 0.43 * wind
        + 0.4 * follow
        - 0.29 * settle;
    let bank = 0.13 * load - 0.42 * lift + 0.32 * wind - 0.34 * follow;
    let twist = 0.09 + 0.13 * load - 0.28 * lift - 0.35 * wind - 0.12 * tuck + 0.49 * follow;
    // Rotation about the tangent to the climb, with hips leading the shoulders.
    let roll = if switch {
        -0.34 * pulse(frame, -12., 67., 112.) + 1.03 * pulse(frame, 56., 156., 255.)
            - 0.77 * pulse(frame, 212., 277., 386.)
    } else if arc {
        -0.66 * pulse(frame, 10., 139., 252.) + 0.49 * pulse(frame, 156., 222., 292.)
    } else {
        TAU * ease(t, 123., 226.)
    };
    j[1].translation.y -= 0.07 + 0.25 * load - 0.065 * thrust + 0.03 * settle;
    j[1].rotation = Quat::from_axis_angle(vec3(0., 0.46, 1.).normalize(), roll)
        * Quat::from_euler(EulerRot::ZYX, bank, twist, lean);
    j[2].rotation = Quat::from_euler(
        EulerRot::YXZ,
        0.28 * load - 0.21 * lift + 0.23 * tuck - 0.59 * wind + 0.55 * follow,
        0.16 * load + 0.29 * tuck - 0.14 * wind,
        -0.16 * wind + 0.15 * follow,
    );
    j[3].rotation = Quat::from_euler(
        EulerRot::YXZ,
        -0.21 * load + 0.27 * lift + 0.44 * wind - 0.54 * follow,
        -0.24 - 0.57 * lean - 0.13 * lift + 0.51 * tuck,
        0.08 * thrust - 0.23 * wind,
    );
    for (n, s) in [(0, -1.), (1, 1.)] {
        let hip = 4 + n * 6;
        let front = n == 0;
        // Pin both planted ankles to the launch deck until the winch lifts us.
        let foot = vec3(s * 0.226, 0.13, if front { 0.17 } else { -0.14 });
        let planted = j[1].rotation.inverse() * (foot - j[1].translation);
        let heel = if front {
            vec3(
                -0.23 - 0.1 * tuck,
                -0.72 + 0.53 * lift + 0.44 * tuck + 0.28 * wind,
                0.04 + 0.26 * lift - 0.16 * tuck - 0.34 * follow,
            )
        } else {
            vec3(
                0.26 + 0.09 * tuck,
                -0.74 + 0.19 * lift + 0.44 * tuck + 0.17 * wind + 0.28 * follow,
                -0.41 - 0.25 * lift + 0.26 * tuck + 0.58 * follow,
            )
        };
        let airborne = ease(
            t,
            if front { 0. } else { 9. },
            if front { 42. } else { 56. },
        );
        let toe = j[1].rotation.inverse().slerp(
            Quat::from_rotation_x(0.58 + 0.37 * tuck + 0.24 * lift),
            airborne,
        );
        reach(
            &mut j,
            hip,
            planted.lerp(heel, airborne),
            vec3(s * 0.24, 0., 1.),
            toe,
        );
        let cast = if arc && !front {
            pulse(frame, 141., 180., 228.)
        } else {
            pulse(
                t,
                if front { -53. } else { -46. },
                -4.,
                if front { 51. } else { 39. },
            )
        };
        let mut hand = vec3(s * 0.43, -0.17, 0.16).lerp(vec3(s * 0.57, 0.56, 0.51), cast);
        let mut blade = vec3(s * 0.48, -0.49, 0.74).lerp(vec3(s * 0.65, 0.27, 0.68), cast);
        let spread = if front {
            vec3(-0.65, 0.32, 0.44)
        } else {
            vec3(0.7, 0.06, -0.27)
        };
        hand = hand.lerp(spread, flight);
        blade = blade.lerp(vec3(s * 0.58, -0.24, -0.82), flight);
        hand = hand.lerp(vec3(s * 0.31, 0.15, 0.35), tuck);
        blade = blade.lerp(vec3(s * 0.33, -0.91, -0.31), tuck);
        if front {
            hand = hand
                .lerp(vec3(-0.57, 0.38, 0.49), wind)
                .lerp(vec3(-0.68, 0.13, -0.28), follow);
            blade = blade
                .lerp(vec3(-0.43, 0.01, 0.94), wind)
                .lerp(vec3(-0.48, -0.23, -0.88), follow);
        } else {
            hand = hand.lerp(vec3(0.68, 0.71, -0.03), wind);
            blade = blade.lerp(vec3(0.6, 0.65, -0.51), wind);
            let cut = pulse(t, 214., 246., 270.);
            // Keep the edge travelling through the target as the torso banks.
            let chest = (j[1].rotation * j[2].rotation).inverse();
            let finish = ease(t, 246., 268.) * (1. - settle);
            hand = hand
                .lerp(j[13].translation + chest * vec3(-0.02, 0.02, 0.63), cut)
                .lerp(j[13].translation + chest * vec3(-0.45, -0.36, 0.17), finish);
            blade = blade
                .lerp(chest * vec3(0.06, 0.13, 1.), cut)
                .lerp(chest * vec3(-0.67, -0.74, 0.04), finish);
        }
        if switch {
            let shoot = if front {
                pulse(frame, 187., 234., 298.)
            } else {
                pulse(frame, 45., 96., 158.) + pulse(frame, 221., 248., 293.)
            };
            let chest = (j[1].rotation * j[2].rotation).inverse();
            hand = hand.lerp(
                j[hip + 3].translation + chest * vec3(s * 0.43, 0.28, 0.33),
                shoot,
            );
            blade = blade.lerp(chest * vec3(s * 0.83, 0.39, 0.4), shoot);
        }
        if arc {
            let shoot = if front {
                pulse(frame, 176., 212., 251.)
            } else {
                pulse(frame, 148., 180., 224.)
            };
            let chest = (j[1].rotation * j[2].rotation).inverse();
            hand = hand.lerp(
                j[hip + 3].translation + chest * vec3(0.11, 0.28, 0.53),
                shoot,
            );
            blade = blade.lerp(chest * vec3(s * 0.44, 0.16, 0.94), shoot);
        }
        let grip = Quat::from_rotation_arc(AXIS.normalize(), blade.normalize());
        reach(&mut j, hip + 3, hand, vec3(s * 0.49, -0.91, -0.54), grip);
    }
    j
}

// A long flight uses the actual alternating casts. Lead with the eyes and
// shoulder, load the hips as line tension builds, then let the legs follow.
use transfer::Run;
fn bank(line: Run, t: f32) -> f32 {
    match line {
        Run::Gates => {
            0.17 * pulse(t, 22., 152., 292.) - 0.31 * pulse(t, 244., 369., 498.)
                + 0.22 * pulse(t, 485., 577., 657.)
        }
        Run::Weave => {
            0.58 * pulse(t, -20., 76., 152.) - 0.87 * pulse(t, 93., 205., 319.)
                + 0.93 * pulse(t, 244., 351., 450.)
                - 0.54 * pulse(t, 368., 445., 526.)
                - 0.51 * pulse(t, 521., 633., 723.)
        }
    }
}
fn long_pose(mut j: [NodeTrs; BONES], t: f32, line: Run) -> [NodeTrs; BONES] {
    let rest = j;
    let rise = ease(t, -3., 58.);
    let load = pulse(t, -64., -8., 34.);
    let banked = bank(line, t);
    let pull = |hand: usize, lead: f32| -> f32 {
        line.casts()
            .iter()
            .filter(|c| c.2 == hand)
            .map(|&(a, b, _, _)| {
                let (a, b) = (a as f32, b as f32);
                ease(t + lead, a - 28., a + 5.) * (1. - ease(t + lead, b - 34., b + 17.))
            })
            .fold(0., f32::max)
    };
    let tuck = match line {
        Run::Gates => {
            0.7 * pulse(t, 15., 76., 142.)
                + 0.93 * pulse(t, 230., 313., 407.)
                + 0.58 * pulse(t, 457., 529., 615.)
        }
        Run::Weave => {
            0.73 * pulse(t, 30., 89., 162.)
                + pulse(t, 217., 313., 410.)
                + 0.62 * pulse(t, 449., 520., 642.)
        }
    };
    let brake = if line == Run::Weave {
        ease(t, 540., 723.)
    } else {
        0.
    };
    let dive = if line == Run::Gates {
        pulse(t, 310., 446., 569.)
    } else {
        0.
    };
    let lean = 0.11 + 0.32 * load + rise * (0.68 + 0.28 * tuck + 0.51 * dive - 0.74 * brake);
    let twist = bank(line, t + 18.) - banked;
    j[1].translation.y -= 0.06 + 0.28 * load - 0.05 * rise;
    j[1].rotation = Quat::from_euler(EulerRot::ZXY, banked, lean, 0.12 + 0.35 * twist);
    j[2].rotation = Quat::from_euler(
        EulerRot::YXZ,
        0.35 * twist - 0.16 * banked,
        0.12 + 0.28 * tuck - 0.18 * brake,
        -0.23 * banked,
    );
    j[3].rotation = Quat::from_euler(
        EulerRot::YXZ,
        -0.43 * bank(line, t + 34.),
        -0.19 - 0.6 * lean,
        0.28 * banked,
    );
    for n in 0..2 {
        let hip = 4 + n * 6;
        let s = 2. * n as f32 - 1.;
        let airborne = ease(t, n as f32 * 11., 45. + n as f32 * 15.);
        let planted =
            j[1].rotation.inverse() * (vec3(s * 0.225, 0.13, -s * 0.16) - j[1].translation);
        let knee = (0.33 + 0.37 * s * bank(line, t - 26.) + 0.46 * tuck - 0.3 * dive).clamp(0., 1.);
        let heel = vec3(
            s * (0.21 + 0.15 * knee),
            -0.78 + 0.53 * knee,
            -0.46 + 0.54 * knee + 0.26 * brake - s * 0.09,
        );
        let ankle = j[1]
            .rotation
            .inverse()
            .slerp(Quat::from_rotation_x(0.52 + 0.53 * knee), airborne);
        reach(
            &mut j,
            hip,
            planted.lerp(heel, airborne),
            vec3(s * 0.26, 0., 1.),
            ankle,
        );
        let arm = hip + 3;
        let chest = (j[1].rotation * j[2].rotation).inverse();
        // +Z model faces -Z in the game. Map the casting wrist to world left/right.
        let tension = pull(1 - n, 6.);
        let shoulder = j[arm].translation;
        let trail = vec3(0.53 * s, -0.34 + 0.19 * rise, -0.03 - 0.35 * rise);
        let reach_for = chest * vec3(s * 0.25, 0.31 - 0.47 * dive + 0.11 * brake, 0.54);
        let hand = shoulder + trail.lerp(reach_for, tension);
        let blade = chest
            * vec3(
                s * 0.57,
                -0.54 + 0.65 * tension,
                0.44 - 1.19 * rise + 1.13 * tension,
            );
        reach(
            &mut j,
            arm,
            hand,
            vec3(s * 0.63, -0.62, -0.67),
            Quat::from_rotation_arc(AXIS.normalize(), blade.normalize()),
        );
    }
    if line == Run::Gates && t > 551. {
        let strike = pose(rest, t - 395. + 161.2, false, true);
        let blend = ease(t, 551., 617.);
        for k in 1..BONES {
            j[k].rotation = j[k].rotation.slerp(strike[k].rotation, blend);
        }
    }
    j
}

fn approach_view(line: Run, t: f32, p: Vec3, aspect: f32) -> RenderView {
    let (eye, focus, fov) = if line == Run::Gates {
        let wide = ease(t, -61., 100.);
        let over = ease(t, 157., 352.) * (1. - ease(t, 420., 550.));
        let slash = ease(t, 532., 645.);
        let eye = p + vec3(
            -2.7 + 3.45 * wide - 4.1 * slash,
            1.34 + 2.36 * wide + 4.4 * over - 2.8 * slash,
            3.8 + 2.26 * wide - 4.32 * slash,
        );
        (
            eye,
            p + vec3(0., 1.16 - 1.4 * over, -1.23 - 1.4 * wide + 1.58 * slash),
            54. + 6. * wide - 12. * slash,
        )
    } else {
        let wide = ease(t, -46., 87.) * (1. - ease(t, 491., 670.));
        let high = ease(t, 202., 282.) * (1. - ease(t, 390., 507.));
        let end = ease(t, 550., 729.);
        let eye = vec3(
            p.x * (1. - 0.68 * wide) + 1.2 - 4.4 * end,
            p.y + 1.15 + 2.45 * wide + 2.21 * high + 1.2 * end,
            p.z + 4.4 + 4.9 * wide - 1.66 * end,
        );
        (
            eye,
            vec3(
                p.x * (1. - 0.48 * wide),
                p.y + 1.28 - 0.68 * high,
                p.z - 1.46,
            ),
            56. + 5. * wide - 5. * end,
        )
    };
    let view = glam::camera::rh::view::look_at_mat4(eye, focus, Vec3::Y);
    let proj = glam::camera::rh::proj::directx::perspective(fov.to_radians(), aspect, 0.06, 350.);
    RenderView {
        view_projection: proj * view,
        camera_position: eye,
    }
}

fn animate(asset: &mut ModelAsset, end: i32, arc: bool, switch: bool, run: Option<Run>) {
    let rest = std::array::from_fn(|i| asset.nodes[i].trs);
    let samples: Vec<_> = (START..=end)
        .step_by(2)
        .map(|t| match run {
            Some(line) => long_pose(rest, t as f32, line),
            None => pose(rest, t as f32, arc, switch),
        })
        .collect();
    let times: Vec<_> = (START..=end)
        .step_by(2)
        .map(|t| (t - START) as f32 * STEP)
        .collect();
    let mut channels = vec![];
    for node in 1..BONES {
        channels.push(AnimationChannel {
            node,
            property: AnimationProperty::Rotation,
            interpolation: Interpolation::Linear,
            times: times.clone(),
            components: 4,
            values: samples
                .iter()
                .flat_map(|j| j[node].rotation.to_array())
                .collect(),
        });
    }
    channels.push(AnimationChannel {
        node: 1,
        property: AnimationProperty::Translation,
        interpolation: Interpolation::Linear,
        times: times.clone(),
        components: 3,
        values: samples
            .iter()
            .flat_map(|j| j[1].translation.to_array())
            .collect(),
    });
    asset.animations = vec![AnimationClip {
        name: Some("Belfry aerial cut".into()),
        duration: *times.last().unwrap(),
        channels,
    }];
}

fn place(scene: &mut SceneManager, id: u32, p: Vec3, q: Quat, s: Vec3) {
    let (y, x, z) = q.to_euler(EulerRot::YXZ);
    assert!(scene.set_object_transform(id, p, vec3(x, y, z), s));
}
pub struct Actor {
    root: u32,
    arc: bool,
    switch: bool,
    accents: accents::Accents,
    ropes: [u32; 2],
    run: Option<Run>,
}
impl Actor {
    pub fn load(
        app: &mut App,
        out: &Path,
        end: i32,
        arc: bool,
        switch: bool,
        run: Option<Run>,
    ) -> Result<Self> {
        let mut asset =
            gltf_loader::parse_model(&std::fs::read(out.join("art/courier.glb"))?, &[], &[])?;
        assert_eq!(asset.nodes.len(), BONES);
        animate(&mut asset, end, arc, switch, run);
        let scene = &mut app.renderer.scene;
        let pair = app
            .content
            .game
            .grapple_models()
            .ok_or("Tether pair missing")?;
        let root = scene.add_model(Arc::new(asset))?;
        scene.play_model_animation(root, 0, false, 0.)?;
        scene.pause_model_animation(root, true)?;
        app.renderer.register_gltf_model(root)?;
        Ok(Self {
            root,
            arc,
            switch,
            accents: accents::Accents::new(&mut app.renderer.scene)?,
            ropes: pair,
            run,
        })
    }
    pub fn frame(&mut self, app: &mut App, i: i32, aspect: f32) -> Result<RenderView> {
        let t = i as f32;
        let p = app.content.game.player.position;
        let scene = &mut app.renderer.scene;
        let yaw = if let Some(line) = self.run {
            match line {
                Run::Gates => -0.13 * bank(line, t) + 0.4 * pulse(t, 555., 614., 660.),
                Run::Weave => -0.53 * bank(line, t - 55.) + 0.41 * ease(t, 487., 637.),
            }
        } else if self.switch {
            0.41 * pulse(t, -20., 59., 124.) - 1.19 * pulse(t, 101., 209., 284.)
                + 0.97 * pulse(t, 225., 303., 421.)
        } else if self.arc {
            app.content.game.player.yaw + 0.34 * pulse(t, -20., 69., 180.)
        } else {
            0.
        };
        let facing = Quat::from_rotation_y(PI + yaw);
        place(scene, self.root, p, facing, Vec3::ONE);
        scene.seek_model_animation(self.root, (i - START) as f32 * STEP)?;
        let joints: &[Mat4; BONES] = scene
            .model(self.root)
            .unwrap()
            .pose
            .world_matrices
            .as_slice()
            .try_into()?;
        let world = joints.map(|m| Mat4::from_rotation_translation(facing, p) * m);
        for h in 0..2 {
            let wrist = world[9 + h * 6];
            let dir = wrist.transform_vector3(AXIS).normalize();
            let q = Quat::from_rotation_arc(Vec3::NEG_Z, dir);
            place(
                scene,
                app.content.swords[h],
                wrist.w_axis.truncate(),
                q,
                Vec3::ONE,
            );
            if h == 1 {
                self.accents.frame(
                    scene,
                    wrist.w_axis.truncate() + dir * 1.04,
                    match self.run {
                        Some(Run::Gates) => t - 395.,
                        Some(Run::Weave) => -50.,
                        None => time(t, self.arc, self.switch),
                    },
                );
            }
            let player = &app.content.game.player;
            // Rendering and readiness use the same detached world-space tip.
            let tip = player.hooks[h].or(player.returning[h]);
            self.accents.return_tip(scene, h, player.returning[h]);
            if let Some(target) = tip {
                let base = world[15 - h * 6].w_axis.truncate();
                let dir = target - base;
                let len = dir.length();
                let q = Quat::from_rotation_arc(Vec3::Z, dir.try_normalize().unwrap_or(Vec3::Z));
                let width = if player.hooks[h].is_some() { 2.1 } else { 1.7 };
                place(
                    scene,
                    self.ropes[h],
                    base,
                    q,
                    vec3(width, width, len.max(0.01)),
                );
            } else {
                scene.set_object_position(self.ropes[h], vec3(0., -1000., 0.));
            }
        }
        if let Some(line) = self.run {
            return Ok(approach_view(line, t, p, aspect));
        }
        if self.switch {
            // Fixed lateral framing at the switch. Let the hunter traverse
            // the screen, then close up from the left for the final cut.
            let wide = ease(t, -25., 121.);
            let finish = ease(t, 287., 411.);
            let range = 4.4 + 4.4 * wide - 5.8 * finish;
            let eye = vec3(
                -0.88 + 1.1 * wide - 3.2 * finish + p.x * 0.23,
                p.y + 0.64 + 2.85 * wide - 2.35 * finish,
                p.z + range,
            );
            let focus = vec3(
                p.x * 0.32 + 0.12 * wide,
                p.y + 1.46 + 0.52 * wide - 0.79 * finish,
                p.z - 1.55,
            );
            let view = glam::camera::rh::view::look_at_mat4(eye, focus, Vec3::Y);
            let projection = glam::camera::rh::proj::directx::perspective(
                (54. + 4. * wide - 8. * finish).to_radians(),
                aspect,
                0.06,
                840.,
            );
            return Ok(RenderView {
                view_projection: projection * view,
                camera_position: eye,
            });
        }
        let chase = ease(t, -68., 86.);
        let flank = ease(t, 110., 244.);
        let recoil = pulse(t, 241., 249., 272.);
        let orbit = pulse(t, -72., 5., 109.);
        let eye = p + if self.arc {
            let turn = ease(t, 164., 294.);
            vec3(
                2.94 - 6.46 * turn,
                2.3 - 1.82 * chase + 1.18 * turn,
                3.54 - 0.98 * chase - 0.91 * turn + 1.5 * pulse(t, 174., 230., 294.),
            )
        } else {
            vec3(
                -1.5 - 1.85 * orbit + 0.49 * chase - 3.1 * flank,
                0.38 + 1.44 * orbit + 1.76 * chase - 1.04 * flank + 0.13 * recoil,
                3.9 - 1.12 * orbit + 0.29 * chase - 2.85 * flank,
            )
        };
        let focus = p + if self.arc {
            vec3(-0.45 + 1.32 * flank, 1.24 + 0.12 * chase, -1.28)
        } else {
            vec3(
                0.14,
                1.47 - 0.61 * orbit + 0.25 * chase - 0.39 * flank,
                -0.96 - 0.61 * flank,
            )
        };
        let tilt = 0.075 * chase - 0.19 * flank + 0.037 * recoil;
        let up = Quat::from_axis_angle((focus - eye).normalize(), tilt) * Vec3::Y;
        let view = glam::camera::rh::view::look_at_mat4(eye, focus, up);
        let proj = glam::camera::rh::proj::directx::perspective(
            (48. + 7. * chase - 10. * flank).to_radians(),
            aspect,
            0.06,
            840.,
        );
        Ok(RenderView {
            view_projection: proj * view,
            camera_position: eye,
        })
    }
}
