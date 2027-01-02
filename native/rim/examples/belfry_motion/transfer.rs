//! A single flight with synthetic OpenXR poses sampled at 72 Hz. Each
//! camera is driven by the same controller inputs, never a path spline.
use super::{acrobat, capture, App, Mat4, RenderView, Result, Vec3, START, STEP};
use glam::{vec3, Quat};
use std::path::Path;
use webgpu_wasm::{frame_input::FrameInput, rim_game::XrGrappleInput};
pub const CROSS: i32 = 96;
pub const RETURN: i32 = 208;
pub const LOCK: i32 = 266;
pub const HIT: i32 = 400;
pub const END: i32 = 460;

fn ease(t: i32, a: i32, b: i32) -> f32 {
    let x = ((t - a) as f32 / (b - a) as f32).clamp(0., 1.);
    x * x * (3. - 2. * x)
}

fn inputs(i: i32, feet: Vec3) -> (FrameInput, [XrGrappleInput; 2]) {
    let head = Mat4::from_translation(Vec3::Y * 1.65)
        * Mat4::from_rotation_y(0.52 * ease(i, 204, 290) - 0.25 * ease(i, 337, 410))
        * Mat4::from_rotation_x(0.21 + 0.36 * ease(i, 112, 261) - 0.24 * ease(i, 320, 430));
    let grips = std::array::from_fn(|h| {
        let s = h as f32 * 2. - 1.;
        let cut = if h == 1 {
            ease(i, HIT, HIT + 22) * (1. - ease(i, HIT + 28, END))
        } else {
            0.
        };
        let cast = if h == 0 {
            ease(i, -48, 0) * (1. - ease(i, 0, 66))
        } else {
            ease(i, 55, CROSS) * (1. - ease(i, CROSS, 162))
        };
        let p = vec3(
            s * (0.255 + 0.106 * cast) - 0.52 * cut,
            1.34 + 0.10 * cast + 0.14 * cut,
            -0.36 - 0.09 * cast,
        );
        let at = if i < RETURN {
            vec3(s * 8.25, 15., 14.5)
        } else {
            vec3(s * 0.55, 21.6, -1.52)
        };
        // A light held grip follows the narrow course. Open at the transfer.
        let (first, off, next) = if h == 0 {
            (0, CROSS, RETURN)
        } else {
            (CROSS, RETURN, LOCK)
        };
        let squeeze = if (first..off).contains(&i) || i >= next {
            0.60
        } else {
            0.
        };
        let aim = glam::camera::rh::view::look_at_mat4(p, at - feet, Vec3::Y).inverse();
        let grip = Mat4::from_rotation_translation(
            Quat::from_rotation_y(-s * (0.17 + 0.49 * cast) + cut * 1.12)
                * Quat::from_rotation_x(0.49 + 0.17 * cast - 0.34 * cut),
            p,
        );
        XrGrappleInput {
            grip: Some(grip),
            ray: Some(aim),
            squeeze: Some(squeeze),
        }
    });
    let axes = if (0..CROSS).contains(&i) {
        [-0.55, -0.2, 0.]
    } else if (RETURN..LOCK).contains(&i) {
        [-1., 0.55, 0.]
    } else {
        [0.; 3]
    };
    (
        FrameInput {
            dt: 2. * STEP,
            head: Some(head),
            hands: grips.map(|g| g.grip),
            rays: grips.map(|g| g.ray),
            triggers: [false; 2],
            axes,
            primary: i == 6,
        },
        grips,
    )
}

// Two playable southern approaches. Times use the same 144 Hz clock as the first flight.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Run {
    Gates,
    Weave,
}
impl Run {
    pub fn casts(self) -> &'static [(i32, i32, usize, [f32; 3])] {
        match self {
            Self::Gates => &[
                (0, 122, 0, [-8., 19., 74.]),
                (0, 122, 1, [8., 19., 74.]),
                (184, 256, 0, [-10., 24., 57.]),
                (184, 256, 1, [10., 24., 57.]),
                (324, 362, 0, [-13., 22., 41.]),
                (324, 362, 1, [13., 22., 41.]),
                (452, 554, 0, [-8.25, 15., 14.5]),
                (452, 554, 1, [8.25, 15., 14.5]),
            ],
            Self::Weave => &[
                (0, 104, 1, [8., 19., 74.]),
                (104, 264, 0, [-10., 24., 57.]),
                (264, 382, 1, [13., 22., 41.]),
                (382, 456, 0, [-8.25, 15., 14.5]),
                (488, 740, 1, [3., 21.6, -1.52]),
                (570, 740, 0, [0., 21.6, -1.52]),
            ],
        }
    }
    fn inputs(self, i: i32, feet: Vec3) -> (FrameInput, [XrGrappleInput; 2]) {
        let head = Mat4::from_translation(Vec3::Y * 1.65) * Mat4::from_rotation_x(0.19);
        let grips = std::array::from_fn(|h| {
            let side = 2. * h as f32 - 1.;
            let cast = self
                .casts()
                .iter()
                .find(|&&(on, off, hand, _)| h == hand && i >= on - 26 && i < off);
            let (on, off, _, point) =
                cast.copied()
                    .unwrap_or((i + 100, i + 150, h, [0., 0., -50.]));
            let reach = ease(i, on - 26, on) * (1. - ease(i, on + 8, off));
            let cut = if h == 1 && self == Self::Gates {
                ease(i, 634, 658)
            } else {
                0.
            };
            let p = vec3(
                side * (0.25 + 0.19 * reach) - 0.58 * cut,
                1.32 + 0.21 * reach - 0.18 * cut,
                -0.32 - 0.18 * reach,
            );
            let grip = Mat4::from_rotation_translation(
                Quat::from_rotation_y(-side * (0.18 + 0.43 * reach) + 1.15 * cut)
                    * Quat::from_rotation_x(0.42),
                p,
            );
            let aim =
                glam::camera::rh::view::look_at_mat4(p, Vec3::from_array(point) - feet, Vec3::Y)
                    .inverse();
            XrGrappleInput {
                grip: Some(grip),
                ray: Some(aim),
                squeeze: Some(if i >= on && i < off { 0.60 } else { 0. }),
            }
        });
        (
            FrameInput {
                dt: 2. * STEP,
                head: Some(head),
                hands: grips.map(|g| g.grip),
                rays: grips.map(|g| g.ray),
                triggers: [false; 2],
                axes: if i < 0 {
                    [0.; 3]
                } else if self == Self::Weave {
                    [
                        if i < 104 {
                            0.38
                        } else if i < 264 {
                            -0.44
                        } else {
                            0.
                        },
                        -0.20,
                        0.,
                    ]
                } else {
                    [0., -0.26, 0.]
                },
                primary: i == 6,
            },
            grips,
        )
    }
}
pub fn render(mut app: App, out: &Path, shot: &str, check: bool) -> Result<()> {
    let helmet = shot == "helmet";
    let (name, run, end) = match shot {
        "gates" => ("brany", Some(Run::Gates), 668),
        "weave" => ("slalom", Some(Run::Weave), 730),
        "helmet" => ("prehoz-vr", None, END),
        _ => ("prehoz", None, END),
    };
    app.content.game.set_xr(true);
    if app.info.enabled {
        app.info
            .toggle(&mut app.renderer.scene, &mut app.content.player)?;
    }
    let mut actor = if helmet || check {
        None
    } else {
        Some(acrobat::Actor::load(&mut app, out, end, false, true, run)?)
    };
    let aspect = capture::WIDTH as f32 / capture::HEIGHT as f32;
    let mut capture = if check {
        None
    } else {
        Some(capture::Capture::new(
            app.device.clone(),
            app.queue.clone(),
            &out.join(format!("{name}.mp4")),
            72,
        )?)
    };
    let mut track = vec![];
    let mut extremes = [0f32; 3];
    let mut first_hit = None;
    let mut prev = [0; 2];
    let mut misses = 0;
    for i in (START..=end).step_by(2) {
        let before = app.content.game.player.position;
        let (input, hands) = if let Some(line) = run {
            line.inputs(i, before)
        } else {
            inputs(i, before)
        };
        let head = input.head.unwrap();
        app.tick_xr_with_grapples(input, hands)?;
        let game = &app.content.game;
        let p = game.player.position;
        let v = (p - before) / (2. * STEP);
        let hooks = game.player.hooks;
        let tips = game.player.returning;
        let hp = game.state()["duel"]["hp"].as_i64().unwrap();
        let phase = [0, 1].map(|h| {
            if hooks[h].is_some() {
                1
            } else if tips[h].is_some() {
                2
            } else {
                0
            }
        });
        // The right hand cuts across the armour, briefly pauses,
        // then makes a second, slower cut on the way back.
        if run.is_none() && i == HIT + 28 {
            assert_eq!(game.player.xr_blade_hits, [0, 1]);
            assert_eq!(hp, 90);
        }
        if hp < 100 && first_hit.is_none() {
            first_hit = Some(i);
        }
        if let Some(line) = run {
            for &(_, _, h, point) in line.casts().iter().filter(|c| c.0 == i) {
                if !hooks[h].is_some_and(|at| at.distance(Vec3::from_array(point)) < 0.24) {
                    eprintln!("miss {i} hand {h} expected {point:?} got {:?}", hooks[h]);
                    misses += 1;
                }
            }
        } else {
            if i == 0 {
                assert!(hooks[0].is_some_and(|a| a.x < -8.) && hooks[1].is_none());
            }
            if i == CROSS {
                assert!(hooks[1].is_some_and(|a| a.x > 8.) && hooks[0].is_none());
            }
            if i == LOCK && !check {
                assert!(hooks.iter().all(|a| a.is_some_and(|a| a.z < 0.)));
            }
        }
        extremes = [
            extremes[0].min(p.x),
            extremes[1].max(p.x),
            extremes[2].max(v.length()),
        ];
        if i >= 0 && (i % 48 == 0 || phase != prev || [CROSS, RETURN, LOCK, HIT].contains(&i)) {
            eprintln!("{i:3} {p:.1} v {v:.1} {phase:?} hp {hp}");
        }
        prev = phase;
        let cm = |x: f32| (x * 100.).round() as i32;
        let cables = [0, 1].map(|h| hooks[h].or(tips[h]).map(|q| [cm(q.x), cm(q.z), phase[h]]));
        track.push(serde_json::json!([
            cm(p.x),
            cm(p.z),
            cm(v.length()),
            cm(v.x),
            cm(v.z),
            hp,
            cables,
            cm(p.y)
        ]));
        let Some(capture) = capture.as_mut() else {
            continue;
        };
        let view = if let Some(actor) = actor.as_mut() {
            actor.frame(&mut app, i, aspect)?
        } else {
            let eye = game.xr_origin * head;
            let projection = glam::camera::rh::proj::directx::perspective(
                76f32.to_radians(),
                aspect,
                0.06,
                840.,
            );
            RenderView {
                view_projection: projection * eye.inverse(),
                camera_position: eye.w_axis.truncate(),
            }
        };
        app.renderer.finish_scene_updates();
        capture.frame(&mut app, view)?;
    }
    eprintln!("{name} x min/max & max speed {extremes:?} hit {first_hit:?} misses {misses}");
    if let Some(movie) = capture {
        movie.finish()?;
    }
    assert_eq!(misses, 0);
    if run == Some(Run::Gates) {
        assert_eq!(first_hit, Some(636));
        assert_eq!(track.last().unwrap()[5], 76);
    } else if run == Some(Run::Weave) {
        assert!(extremes[0] < -5. && extremes[1] > 5.);
        assert!(app.content.game.player.position.z < 1.);
    } else {
        assert!(extremes[0] < -4. && extremes[1] > 4.5 && extremes[2] > 20.);
        assert!(first_hit.is_some_and(|i| (HIT..HIT + 22).contains(&i)));
        assert_eq!(app.content.game.player.xr_blade_hits, [0, 2]);
        assert_eq!(track.last().unwrap()[5], 80);
    }
    if check {
        return Ok(());
    }
    let data = serde_json::to_vec(&track)?;
    let route = out.join(if helmet {
        "prehoz.json".to_string()
    } else {
        format!("{name}.json")
    });
    if helmet {
        if std::fs::read(route)? != data {
            return Err("The two cameras observed different trajectories".into());
        }
    } else {
        std::fs::write(route, data)?;
    }
    Ok(())
}

// A separate establishing camera, explicitly labelled as a map tour.
pub fn panorama(mut app: App, out: &Path, march: bool) -> Result<()> {
    // Let the same live encounter reach the start of the walk.
    if march {
        for _ in 0..111 {
            app.content
                .game
                .tick(&mut app.renderer.scene, 0.05, None, [None; 2]);
        }
    }
    let mut capture = capture::Capture::new(
        app.device.clone(),
        app.queue.clone(),
        &out.join(if march { "strazce.mp4" } else { "koruna.mp4" }),
        48,
    )?;
    let aspect = capture::WIDTH as f32 / capture::HEIGHT as f32;
    let frames = if march { 378 } else { 312 };
    for i in 0..frames {
        let t = i as f32 / (frames - 1) as f32;
        let u = t * t * (3. - 2. * t);
        let a = -0.60 + 0.94 * u;
        let distance = 226. - 196. * u;
        let (eye, focus, angle) = if march {
            let at: [f32; 3] =
                serde_json::from_value(app.content.game.state()["duel"]["bossPosition"].clone())?;
            let boss = Vec3::from_array(at);
            let stop = ease(i, 190, 340);
            (
                vec3(-5.3 + 9.6 * u, 5.5 + 3.1 * stop, 16.9 + 6.6 * stop),
                vec3(boss.x * 0.75, 11.9 - 2.6 * stop, boss.z),
                68. + 4. * stop,
            )
        } else {
            (
                vec3(a.sin() * distance, 181. - 156. * u, a.cos() * distance),
                vec3(0., 8. + 8. * u, 13. - 17. * u),
                66. - 14. * u,
            )
        };
        let perspective =
            glam::camera::rh::proj::directx::perspective(angle.to_radians(), aspect, 0.07, 840.);
        let view = glam::camera::rh::view::look_at_mat4(eye, focus, Vec3::Y);
        let dt = 1. / 48.;
        let sim = app
            .content
            .game
            .tick(&mut app.renderer.scene, dt, None, [None; 2]);
        app.content.sync_thalassa(&mut app.renderer.scene);
        for id in app.content.swords {
            app.renderer
                .scene
                .set_object_position(id, vec3(0., -1000., 0.));
        }
        app.renderer.advance_scene_with_elapsed(dt, sim);
        capture.frame(
            &mut app,
            RenderView {
                view_projection: perspective * view,
                camera_position: eye,
            },
        )?;
    }
    capture.finish()
}
