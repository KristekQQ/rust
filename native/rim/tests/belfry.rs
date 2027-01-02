#![cfg(all(
    feature = "thalassa-belfry",
    not(feature = "thalassa-amber"),
    not(feature = "thalassa-porcelain-city")
))]

use glam::{Mat4, Vec3};
use kristek_rim_native::content;
use std::path::PathBuf;
use webgpu_wasm::{
    rim_game::{Game, XrGrappleInput},
    scene::SceneManager,
};

fn packaged_arena() -> (content::RimContent, SceneManager) {
    arena_with_character(None)
}

fn arena_with_character(character: Option<&str>) -> (content::RimContent, SceneManager) {
    let root = std::env::var_os("RIM_ASSETS")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/thalassa")
        });
    let mut scene = SceneManager::default();
    let arena = content::load(&mut scene, &|name| {
        assert!(!name.starts_with("ravine") && !name.starts_with("sentry"));
        let data = std::fs::read(root.join(name)).map_err(|e| format!("{name}: {e}"))?;
        if let ("loadouts.json", Some(id)) = (name, character) {
            let mut catalog: serde_json::Value = serde_json::from_slice(&data).unwrap();
            catalog["activeCharacter"] = id.into();
            return Ok(serde_json::to_vec(&catalog).unwrap());
        }
        Ok(data)
    })
    .unwrap();
    (arena, scene)
}

// Run the same held grips, re-aim and free-hand slash against the packaged
// level. No headset, GPU or frame-time claims are made by this test.
#[test]
fn split_launch_to_tracked_strike() {
    let (mut arena, mut scene) = packaged_arena();
    arena.sync_thalassa(&mut scene);
    let dt = 1. / 72.;
    let head = Mat4::from_translation(Vec3::Y * 1.65);
    assert_eq!(arena.game.player.position, Vec3::new(0., 9., 88.));
    arena.game.set_xr(true);
    let roots = scene.models().len();
    // A held X at launch or a tracking interruption cannot change the route.
    for _ in 0..80 {
        assert!(!arena
            .belfry_route_input(&mut scene, Some(true), Some(head), dt)
            .unwrap());
    }
    for _ in 0..3 {
        assert!(!arena
            .belfry_route_input(&mut scene, Some(false), Some(head), dt)
            .unwrap());
        for _ in 0..40 {
            assert!(!arena
                .belfry_route_input(&mut scene, Some(true), Some(head), dt)
                .unwrap());
        }
        assert!(!arena
            .belfry_route_input(&mut scene, None, None, dt)
            .unwrap());
    }
    for z in [28., 88., 28.] {
        let mut switches = 0;
        arena
            .belfry_route_input(&mut scene, Some(false), Some(head), dt)
            .unwrap();
        for _ in 0..110 {
            if arena
                .belfry_route_input(&mut scene, Some(true), Some(head), dt)
                .unwrap()
            {
                switches += 1;
            }
        }
        assert_eq!(switches, 1);
        assert_eq!(arena.game.player.position.z, z);
        assert_eq!(scene.models().len(), roots);
    }
    let spawn = arena.game.player.position;
    assert_eq!(spawn, Vec3::new(0., 5., 28.));
    assert!(arena.game.playing() && arena.game.landing_seal_active());
    arena.game.set_xr(true);
    let mut hands = [-1., 1.].map(|s| {
        let p = Vec3::new(s * 0.25, 1.3, -0.4);
        let target = Vec3::new(s * 8.25, 15., 14.5) - spawn;
        XrGrappleInput {
            grip: Some(Mat4::from_translation(p)),
            ray: Some(glam::camera::rh::view::look_at_mat4(p, target, Vec3::Y).inverse()),
            squeeze: Some(0.),
        }
    });
    arena
        .game
        .xr_move_with_grapples(Some(head), hands[1].ray, [0.; 3], dt, hands);
    let eye = arena.game.xr_origin * head;
    arena.player.update_head(&mut scene, Some(eye)).unwrap();
    arena.sync_thalassa(&mut scene);
    let dots = arena.game.player.xr_hook_target.map(Option::unwrap);
    for at in dots {
        let marker = scene
            .objects()
            .values()
            .find(|o| {
                let toward = eye.w_axis.truncate() - at;
                let radius = o.transform.scale.x;
                (radius / toward.length() - 0.0125).abs() < 0.0001
                    && o.transform
                        .position
                        .distance(at + toward.normalize() * radius * 1.35)
                        < 0.001
            })
            .expect("visible hook dot");
        for side in [-0.032, 0.032] {
            let view = eye.transform_point3(Vec3::X * side) - marker.transform.position;
            let facing = marker.transform.model().z_axis.truncate().normalize();
            assert!(view.normalize().dot(facing) > 0.999);
        }
    }
    let game = &mut arena.game;
    let look_away = std::cell::Cell::new(false);
    let mut step = |game: &mut Game, hands: [XrGrappleInput; 2], focus: bool| {
        game.xr_buttons(focus, false);
        game.xr_move_with_grapples(Some(head), hands[1].ray, [0.; 3], dt, hands);
        let origin = game.xr_origin;
        let rig = game.player.yaw;
        // Look away during a real cut, just as the viewer can on the headset.
        if look_away.get() {
            game.player.yaw = std::f32::consts::PI;
        }
        game.tick(
            &mut scene,
            dt,
            Some(origin * head),
            hands.map(|h| h.grip.map(|g| origin * g)),
        );
        game.player.yaw = rig;
        game.sync_xr_grapples(&mut scene, hands.map(|h| h.grip));
    };
    step(game, hands, false);
    // A light squeeze keeps the controlled gate-to-boss line until release.
    for hand in &mut hands {
        hand.squeeze = Some(0.60);
    }
    for n in 0..72 {
        let mut sample = hands;
        if (12..15).contains(&n) {
            sample[0].ray = None;
        }
        step(game, sample, false);
        assert_eq!(game.player.xr_hook_target, [None; 2]);
        assert_eq!(game.player.hooks, dots.map(Some));
    }
    let [a, b] = game.player.hooks.map(Option::unwrap);
    assert!(a.x < -8. && b.x > 8. && (a.z - 14.5).abs() < 0.01 && (b.z - 14.5).abs() < 0.01);
    let launch = game.player.position;
    assert!(launch.z < 14. && launch.y > 11. && game.player.yaw == 0.);
    for hand in &mut hands {
        hand.squeeze = Some(0.);
    }
    step(game, hands, true);
    assert_eq!(game.player.hooks, [None; 2]);
    assert!(game.player.returning.iter().all(Option::is_some));
    // No second press, and no new shot after the chain comes home.
    step(game, hands, true);
    for _ in 1..17 {
        step(game, hands, true);
    }
    assert_eq!(game.player.returning, [None; 2]);
    assert_eq!(game.player.hooks, [None; 2]);
    hands[0].squeeze = Some(0.);
    step(game, hands, true);
    assert!(game.player.position.z < launch.z && game.player.position.z > 10.);
    assert!(game.player.stamina < 4.);
    for (i, h) in hands.iter_mut().enumerate() {
        let p = h.grip.unwrap().w_axis.truncate();
        let target = Vec3::new(if i == 0 { -1. } else { 1. }, 17., -1.52) - game.player.position;
        h.ray = Some(glam::camera::rh::view::look_at_mat4(p, target, Vec3::Y).inverse());
        h.squeeze = Some(0.60);
    }
    for _ in 0..130 {
        step(game, hands, false);
    }
    assert!(game
        .player
        .hooks
        .iter()
        .all(|h| (h.unwrap().z + 1.52).abs() < 0.01));
    assert!(game.player.position.z > 0. && game.player.position.z < 0.92);
    // Flying alone, losing tracking or a reacquired pose cannot strike.
    let right = hands[1].grip.take().unwrap();
    step(game, hands, false);
    hands[1].squeeze = Some(0.);
    hands[1].grip = Some(right);
    for _ in 0..4 {
        step(game, hands, false);
    }
    assert_eq!(game.state()["duel"]["hp"], 1000);
    // A fast sweep pointing away from the target cannot hit with the eyes.
    let away = right * Mat4::from_rotation_y(std::f32::consts::PI);
    hands[1].grip = Some(away);
    for _ in 0..3 {
        step(game, hands, false);
    }
    for n in 1..=5 {
        hands[1].grip = Some(Mat4::from_translation(Vec3::NEG_X * (n as f32 * 0.06)) * away);
        step(game, hands, false);
    }
    assert_eq!(game.state()["duel"]["hp"], 1000);
    hands[1].grip = Some(right);
    look_away.set(true);
    game.xr_guard(true);
    for _ in 0..24 {
        step(game, hands, false);
    }
    assert_eq!(game.state()["duel"]["guard"], true);
    for n in 1..=5 {
        hands[1].grip = Some(Mat4::from_translation(Vec3::NEG_X * (n as f32 * 0.06)) * right);
        step(game, hands, false);
    }
    assert_eq!(game.state()["duel"]["hp"], 990);
    // Hold the shield on the ground through the telegraphed wave.
    game.input(
        webgpu_wasm::rim_game::Input {
            teleport: Some([0., 0., 6.]),
            ..Default::default()
        },
        &mut scene,
    )
    .unwrap();
    let mut blocked = false;
    for _ in 0..1100 {
        game.xr_move_with_grapples(Some(head), hands[1].ray, [0.; 3], dt, hands);
        let origin = game.xr_origin;
        game.tick(
            &mut scene,
            dt,
            Some(origin * head),
            hands.map(|h| h.grip.map(|g| origin * g)),
        );
        if game.state()["duel"]["feedback"] == "Vykryto" {
            blocked = true;
            break;
        }
    }
    assert!(blocked);
    assert_eq!(game.state()["health"], 100.);
    game.xr_guard(false);
    assert_eq!(game.state()["duel"]["shield"], false);
    assert_eq!(game.state()["duel"]["hp"], 990);

    // Short X escapes even deep inside stone. It must not reset the fight.
    let inside = Vec3::new(0., 2.1, 28.);
    arena.game.player.position = inside;
    arena.game.xr_origin = Mat4::from_translation(inside);
    let hp = arena.game.state()["health"].clone();
    for down in [false, true] {
        assert!(!arena
            .belfry_route_input(&mut scene, Some(down), Some(head), dt)
            .unwrap());
    }
    assert!(arena
        .belfry_route_input(&mut scene, Some(false), Some(head), dt)
        .unwrap());
    assert_eq!(arena.game.state()["duel"]["hp"], 990);
    assert_eq!(arena.game.state()["health"], hp);
    assert!(arena.game.player.position.distance(inside) > 1.5);
    assert!(
        (arena.game.xr_origin.transform_point3(Vec3::ZERO) - arena.game.player.position).length()
            < 0.001
    );
    assert_eq!(arena.game.player.hooks, [None; 2]);
    assert_eq!(arena.game.player.xr_outbound, [None; 2]);
    // Check the physical A-button path separately from replay dash impulses.
    let sample = |arena: &mut content::RimContent, scene: &mut SceneManager, down, head| {
        arena.belfry_primary_input(scene, down, head, dt).unwrap()
    };
    assert!(!sample(&mut arena, &mut scene, Some(false), Some(head)));
    assert!(!sample(&mut arena, &mut scene, Some(true), Some(head)));
    assert!(sample(&mut arena, &mut scene, Some(false), Some(head)));
    assert!(!sample(&mut arena, &mut scene, Some(false), Some(head)));
    // Interrupted holds cannot resume on re-acquisition or cause a dash.
    for _ in 0..80 {
        assert!(!sample(&mut arena, &mut scene, Some(true), Some(head)));
    }
    assert!(!sample(&mut arena, &mut scene, None, None));
    for _ in 0..90 {
        assert!(!sample(&mut arena, &mut scene, Some(true), Some(head)));
    }
    assert!(!sample(&mut arena, &mut scene, Some(false), Some(head)));
    let pose = Mat4::from_translation(Vec3::new(0.47, 1.65, -0.32)) * Mat4::from_rotation_y(0.63);
    for _ in 0..143 {
        assert!(!sample(&mut arena, &mut scene, Some(true), Some(pose)));
    }
    assert_eq!(arena.game.state()["duel"]["hp"], 990);
    assert!(!sample(&mut arena, &mut scene, Some(true), Some(pose)));
    assert_eq!(arena.game.state()["duel"]["hp"], 1000);
    assert_eq!(arena.game.player.position, spawn);
    assert_eq!(arena.game.player.hooks, [None; 2]);
    assert_eq!(arena.game.player.returning, [None; 2]);
    let view = arena.game.xr_origin * pose;
    assert!((view.w_axis.truncate() - spawn - Vec3::Y * 1.65).length() < 0.001);
    assert!((view.z_axis.truncate() - Vec3::Z).length() < 0.001);
    arena.game.player.stamina = 2.;
    for _ in 0..160 {
        assert!(!sample(&mut arena, &mut scene, Some(true), Some(pose)));
    }
    assert!(!sample(&mut arena, &mut scene, Some(false), Some(pose)));
    assert_eq!(arena.game.player.stamina, 2.);
    assert_eq!(scene.models().len(), roots);
}

#[test]
fn alternating_tracked_blades_kill_the_warden() {
    let (mut arena, mut scene) = packaged_arena();
    let game = &mut arena.game;
    game.set_xr(true);
    game.input(
        webgpu_wasm::rim_game::Input {
            // The centre of the old movement box is air between his boots.
            // Strike the lead leg at its actual position.
            teleport: Some([-5., 0., 61.85]),
            ..Default::default()
        },
        &mut scene,
    )
    .unwrap();
    let dt = 1. / 90.;
    let head = Mat4::from_translation(Vec3::Y * 1.65);
    let mut x = [-0.44, 0.44];
    assert_eq!(game.court_health(), Some((1000, 1000)));
    for swing in 0..100 {
        let h = swing % 2;
        let start = x[h];
        for i in 0..20 {
            if i >= 4 {
                x[h] = start * (1. - (i - 3) as f32 / 8.);
            }
            let hands = x.map(|offset| {
                let grip = Mat4::from_translation(Vec3::new(offset, 1.25, -0.28));
                XrGrappleInput {
                    grip: Some(grip),
                    ray: Some(grip),
                    squeeze: Some(0.),
                }
            });
            game.xr_move_with_grapples(Some(head), hands[1].ray, [0.; 3], dt, hands);
            // Keep the initial stance while exercising 100 real-time blade sweeps.
            game.sim_dt = 0.;
            let origin = game.xr_origin;
            game.tick(
                &mut scene,
                dt,
                Some(origin * head),
                hands.map(|h| h.grip.map(|g| origin * g)),
            );
        }
        let hp = game.state()["duel"]["hp"].as_u64().unwrap();
        assert_eq!(
            hp,
            990 - 10 * swing as u64,
            "swing {swing}, hits {:?}, feet {:?}",
            game.player.xr_blade_hits,
            game.player.position
        );
    }
    assert_eq!(game.player.xr_blade_hits, [50, 50]);
    assert!(!game.landing_seal_active());
    assert_eq!(game.player.hooks, [None; 2]);
}

#[test]
fn press_against_pillars_stop_then_leave_with_the_stick() {
    let (mut arena, mut scene) = packaged_arena();
    let game = &mut arena.game;
    game.set_xr(true);
    let head = Mat4::from_translation(Vec3::Y * 1.65);
    for side in [-1., 1.] {
        for rate in [72, 90, 120] {
            let dt = 1. / rate as f32;
            game.input(
                webgpu_wasm::rim_game::Input {
                    teleport: Some([side * 1.9, 5.35, 42.6]),
                    ..Default::default()
                },
                &mut scene,
            )
            .unwrap();
            let step = |g: &mut Game, x| g.xr_move(Some(head), None, [x, 0., 0.], false, dt);
            for _ in 0..rate {
                step(game, side);
            }
            let contact = game.player.position;
            assert!((2.3..3.).contains(&(contact.x * side)), "{contact:?}");
            for _ in 0..rate * 2 {
                step(game, 0.);
            }
            assert!(game.player.position.distance(contact) < 0.001);
            for _ in 0..rate / 2 {
                step(game, -side);
            }
            assert!((contact.x - game.player.position.x) * side > 0.8);
            assert!((game.player.position.y - 5.35).abs() < 0.01);
        }
    }
}

fn tracked_frame(game: &mut Game, scene: &mut SceneManager, hands: [XrGrappleInput; 2], dt: f32) {
    let head = Mat4::from_translation(Vec3::Y * 1.65);
    game.xr_move_with_grapples(Some(head), hands[1].ray, [0.; 3], dt, hands);
    let origin = game.xr_origin;
    game.tick(
        scene,
        dt,
        Some(origin * head),
        hands.map(|hand| hand.grip.map(|g| origin * g)),
    );
}

#[test]
fn armoured_flank_and_continuous_return_cuts() {
    let (mut arena, mut scene) = packaged_arena();
    let game = &mut arena.game;
    game.set_xr(true);
    // Stand alongside the draped armour on the right, outside the 6.875 m
    // locomotion proxy. Even the blade tip stays more than 8 m from centre.
    game.input(
        webgpu_wasm::rim_game::Input {
            teleport: Some([9.4, 0., 54.]),
            ..Default::default()
        },
        &mut scene,
    )
    .unwrap();
    let dt = 1. / 90.;
    for i in 0..68 {
        // Moderate 1.6 m/s alternating strokes, no inserted rest at the reversal.
        let step = (i as i32 - 4).max(0);
        let z = -0.24 + (30 - ((step % 60) - 30).abs()) as f32 * dt * 1.6;
        let grip = Mat4::from_translation(Vec3::new(-0.25, 2.50, z))
            * Mat4::from_rotation_y(std::f32::consts::FRAC_PI_2);
        let mut hands = [XrGrappleInput::default(); 2];
        hands[1].grip = Some(grip);
        tracked_frame(game, &mut scene, hands, dt);
        if matches!(i, 3 | 30 | 59 | 67) {
            let expected = match i {
                3 => 1000,
                30 => 990,
                59 => 980,
                _ => 970,
            };
            assert_eq!(
                game.court_hp(),
                Some(expected),
                "frame {i} position {:?}",
                game.player.position
            );
        }
    }
    assert_eq!(game.player.xr_blade_hits, [0, 3]);
}

#[test]
fn each_wrist_can_accelerate_its_own_chain_without_button_repress() {
    let (mut arena, mut scene) = packaged_arena();
    let game = &mut arena.game;
    game.set_xr(true);
    let start = game.player.position;
    for hz in [72, 90, 120] {
        let dt = 1. / hz as f32;
        for hand in 0..2 {
            let sign = if hand == 0 { -1. } else { 1. };
            let grip = Vec3::new(sign * 0.3, 1.46, -0.5);
            let target = Vec3::new(sign * 8., 19., 74.) - start;
            let dir = (target - grip).normalize();
            let mut travel = [0.; 2];
            for (index, movement) in [0., 0.22].into_iter().enumerate() {
                game.input(
                    webgpu_wasm::rim_game::Input {
                        teleport: Some(start.to_array()),
                        ..Default::default()
                    },
                    &mut scene,
                )
                .unwrap();
                let before = game.player.xr_tugs;
                // Compare in flight, before both paths end at the same facade.
                for i in 0..hz / 6 {
                    let t = (i as f32 * dt - 0.06).clamp(0., 0.10) * 10.;
                    let pos = grip - dir * movement * t;
                    let mut hands = [XrGrappleInput::default(); 2];
                    hands[hand] = XrGrappleInput {
                        grip: Some(Mat4::from_translation(pos)),
                        ray: Some(
                            glam::camera::rh::view::look_at_mat4(pos, target, Vec3::Y).inverse(),
                        ),
                        squeeze: Some(if i >= 2 { 1. } else { 0. }),
                    };
                    tracked_frame(game, &mut scene, hands, dt);
                    if i >= 2 {
                        assert!(game.player.hooks[hand].is_some());
                    }
                }
                let after = game.player.xr_tugs;
                assert_eq!(after[hand], before[hand] + index as u32);
                assert_eq!(after[1 - hand], before[1 - hand]);
                travel[index] = (game.player.position - start).dot(dir);
            }
            eprintln!(
                "{hz}Hz hand {hand} normal {:.2}m tug {:.2}m",
                travel[0], travel[1]
            );
            assert!(travel[1] > travel[0] + 0.8);
        }
    }
}

#[test]
fn wrist_beams_match_the_shot_and_clear_on_tracking_loss() {
    let (mut arena, mut scene) = packaged_arena();
    let head = Mat4::from_translation(Vec3::Y * 1.65);
    arena.game.set_xr(true);
    let mut hands = [-1., 1.].map(|s| {
        let p = Vec3::new(s * 0.3, 1.46, -0.5);
        let target = Vec3::new(s * 8., 19., 74.) - arena.game.player.position;
        XrGrappleInput {
            grip: Some(Mat4::from_translation(p)),
            ray: Some(glam::camera::rh::view::look_at_mat4(p, target, Vec3::Y).inverse()),
            squeeze: Some(0.),
        }
    });
    let count = scene.objects().len();
    for frame in 0..4 {
        match frame {
            1 => {
                hands[0].squeeze = Some(1.);
                let p = hands[1].grip.unwrap().w_axis.truncate();
                hands[1].ray =
                    Some(glam::camera::rh::view::look_at_mat4(p, p + Vec3::Y, Vec3::Z).inverse());
            }
            2 => hands = [XrGrappleInput::default(); 2],
            _ => {}
        }
        let game = &mut arena.game;
        tracked_frame(game, &mut scene, hands, 1. / 90.);
        let eye = game.xr_origin * head;
        arena.player.update_head(&mut scene, Some(eye)).unwrap();
        arena.sync_thalassa(&mut scene);
        let game = &arena.game;
        let beams = scene
            .objects()
            .values()
            .filter(|o| {
                let t = o.transform;
                t.position.y > -100. && t.scale.z > 3. && t.scale.x < 0.18 && t.scale.x == t.scale.y
            })
            .collect::<Vec<_>>();
        assert_eq!(scene.objects().len(), count);
        if frame >= 2 {
            assert!(beams.is_empty());
            assert_eq!(game.player.xr_pointer, [None; 2]);
            continue;
        }
        assert_eq!(beams.len(), 2);
        for (i, pointer) in game.player.xr_pointer.iter().enumerate() {
            let (socket, at, valid) = pointer.unwrap();
            assert_eq!(valid, frame == 0 || i == 0);
            let from = game.xr_origin.transform_point3(socket);
            let beam = beams
                .iter()
                .find(|o| o.transform.position.distance(from) < 0.001)
                .unwrap();
            let end = beam.transform.model().transform_point3(Vec3::Z);
            let to_head = eye.w_axis.truncate() - at;
            assert!(end.distance(at + to_head * 0.0125 * 1.35) < 0.001);
            if frame == 0 {
                assert_eq!(game.player.xr_hook_target[i], Some(at));
            }
        }
        if frame == 1 {
            assert!(game.player.hooks[0].is_some());
        }
    }
}

#[test]
fn gap_between_boots_is_clear_and_walking_flank_can_be_hit() {
    let (mut arena, mut scene) = packaged_arena();
    let game = &mut arena.game;
    game.set_xr(true);
    let stand = |game: &mut Game, scene: &mut SceneManager, at| {
        game.input(
            webgpu_wasm::rim_game::Input {
                teleport: Some(at),
                ..Default::default()
            },
            scene,
        )
        .unwrap();
    };
    stand(game, &mut scene, [0., 0., 61.85]);
    let dt = 1. / 90.;
    for i in 0..15 {
        let grip = Mat4::from_translation(Vec3::new((i as f32 - 4.).max(0.) * 0.04, 1.25, -0.28));
        let mut hands = [XrGrappleInput::default(); 2];
        hands[1].grip = Some(grip);
        tracked_frame(game, &mut scene, hands, dt);
    }
    assert_eq!(game.court_hp(), Some(1000));
    stand(game, &mut scene, [0., 9., 86.]);
    // Synchronize to the first stride, independent of the intro duration.
    for _ in 0..180 {
        tracked_frame(game, &mut scene, [XrGrappleInput::default(); 2], dt);
        if game.warden_audio().unwrap().1 >= 1.25 {
            break;
        }
    }
    let duel = game.state()["duel"].clone();
    let travel = duel["bossTravel"].as_f64().unwrap();
    assert!(travel > 0.1);
    let c = Vec3::from_array(serde_json::from_value(duel["bossPosition"].clone()).unwrap());
    // Approach the walking shin from the street side. The straight approach
    // no longer swings the giant sideways into a blade at the old court edge.
    stand(game, &mut scene, (c + Vec3::new(8.15, 0., 1.)).to_array());
    for i in 0..15 {
        let grip = Mat4::from_translation(Vec3::new(
            -0.25,
            1.62,
            -0.27 + (i as f32 - 4.).max(0.) * 0.04,
        )) * Mat4::from_rotation_y(std::f32::consts::FRAC_PI_2);
        let mut hands = [XrGrappleInput::default(); 2];
        hands[1].grip = Some(grip);
        tracked_frame(game, &mut scene, hands, dt);
    }
    assert!(game.state()["duel"]["bossTravel"].as_f64().unwrap() > travel);
    assert_eq!(game.court_hp(), Some(990));
}

#[test]
fn head_lean_held_reacquisition_and_tracking_jump_cannot_pull() {
    let (mut arena, mut scene) = packaged_arena();
    let game = &mut arena.game;
    game.set_xr(true);
    let start = game.player.position;
    let grip = Vec3::new(0.3, 1.46, -0.5);
    let target = Vec3::new(8., 19., 74.) - start;
    let dir = (target - grip).normalize();
    let ray = glam::camera::rh::view::look_at_mat4(grip, target, Vec3::Y).inverse();
    let mut hands = [XrGrappleInput::default(); 2];
    let dt = 1. / 90.;
    for i in 0..28 {
        let t = ((i as f32 - 6.) / 10.).clamp(0., 1.);
        let head = Mat4::from_translation(Vec3::Y * 1.65 + dir * 0.25 * t);
        hands[1] = XrGrappleInput {
            grip: (i != 17)
                .then(|| Mat4::from_translation(grip - dir * if i > 17 { 0.25 } else { 0. })),
            ray: Some(ray),
            squeeze: Some(if i < 3 || i >= 5 { 1. } else { 0. }),
        };
        game.xr_move_with_grapples(Some(head), Some(ray), [0.; 3], dt, hands);
        if i < 3 {
            assert!(game.player.xr_pointer[1].unwrap().2);
            assert!(!game.player.xr_hook_ready(1));
            assert_eq!(game.player.hooks[1], None);
        }
        if i == 4 {
            assert!(game.player.xr_hook_ready(1));
        }
        if i >= 5 {
            assert!(game.player.hooks[1].is_some());
        }
        assert_eq!(game.player.xr_tugs, [0, 0]);
    }
    hands[1].grip = Some(Mat4::from_translation(grip - dir * 0.50));
    tracked_frame(game, &mut scene, hands, 0.2);
    assert_eq!(game.player.xr_tugs, [0, 0]);
}

fn strike_lead_leg(game: &mut Game, scene: &mut SceneManager, h: usize) {
    let head = Mat4::from_translation(Vec3::Y * 1.65);
    let dt = 1. / 90.;
    for i in 0..28 {
        let x = -0.3 + (i as f32 - 5.).clamp(0., 14.) * 0.04;
        let grip = Mat4::from_translation(Vec3::new(x, 1.25, -0.28));
        let mut hands = [XrGrappleInput::default(); 2];
        hands[h].grip = Some(grip);
        game.xr_move_with_grapples(Some(head), None, [0.; 3], dt, hands);
        // Isolate repeatable blade impacts from the moving boss and his attacks.
        game.sim_dt = 0.;
        let origin = game.xr_origin;
        game.tick(
            scene,
            dt,
            Some(origin * head),
            hands.map(|hand| hand.grip.map(|g| origin * g)),
        );
        if game.court_hp() == Some(0) {
            break;
        }
    }
}

#[test]
fn switched_profile_changes_hooks_weapon_and_both_buttons() {
    let (mut arena, mut scene) = arena_with_character(Some("vanguard"));
    arena.game.set_xr(true);
    let state = arena.game.state();
    let duel = &state["duel"];
    assert_eq!(duel["character"], "vanguard");
    assert_eq!(duel["weapon"], "cleaver");
    assert_eq!(duel["shotMps"], 210.);
    assert_eq!(duel["returnMps"], 145.);
    assert!(!arena.belfry_power_input(Some(false)));
    assert!(arena.belfry_power_input(Some(true)));
    assert!(arena.game.blade_skills().charged);
    assert!(!arena.game.blade_skills().empowered);
    let head = Mat4::from_translation(Vec3::Y * 1.65);
    let dt = 1. / 90.;
    for down in [false, true] {
        assert!(!arena
            .belfry_primary_input(&mut scene, Some(down), Some(head), dt)
            .unwrap());
    }
    assert!(arena
        .belfry_primary_input(&mut scene, Some(false), Some(head), dt)
        .unwrap());
    assert!(arena.game.blade_skills().empowered);
    arena
        .game
        .input(
            webgpu_wasm::rim_game::Input {
                teleport: Some([-5., 0., 61.85]),
                ..Default::default()
            },
            &mut scene,
        )
        .unwrap();
    strike_lead_leg(&mut arena.game, &mut scene, 0);
    // Cleaver body damage, one charged hit, then the active 2x multiplier.
    assert_eq!(arena.game.court_hp(), Some(1000 - (14 + 20) * 2));
    assert!(!arena.game.blade_skills().charged);
    let pose = Some(arena.game.xr_origin * head);
    arena.game.tick(&mut scene, 5.6, pose, [None; 2]);
    assert!(arena.game.blade_skills().empowered);
    arena.game.tick(&mut scene, 0.1, pose, [None; 2]);
    assert!(!arena.game.blade_skills().empowered);
}

#[test]
fn charge_bursts_on_contact_and_permanent_power_survives_victory() {
    let (mut arena, mut scene) = packaged_arena();
    let roots = scene.models().len();
    let start = arena.game.player.position;
    arena.game.set_xr(true);
    let head = Mat4::from_translation(Vec3::Y * 1.65);
    let dt = 1. / 90.;
    let charge = |a: &mut content::RimContent, s: &mut SceneManager| {
        for down in [false, true] {
            assert!(!a
                .belfry_primary_input(s, Some(down), Some(head), dt)
                .unwrap());
        }
        a.belfry_primary_input(s, Some(false), Some(head), dt)
            .unwrap()
    };
    assert!(charge(&mut arena, &mut scene));
    assert!(!charge(&mut arena, &mut scene));
    strike_lead_leg(&mut arena.game, &mut scene, 0);
    assert!(arena.game.blade_skills().charged);
    assert!(arena.game.blade_skills().impact.is_none());
    assert_eq!(arena.game.court_hp(), Some(1000));
    arena
        .game
        .input(
            webgpu_wasm::rim_game::Input {
                teleport: Some([-5., 0., 61.85]),
                ..Default::default()
            },
            &mut scene,
        )
        .unwrap();
    strike_lead_leg(&mut arena.game, &mut scene, 0);
    assert_eq!(arena.game.court_hp(), Some(970));
    assert!(!arena.game.blade_skills().charged);
    let (impact, age) = arena.game.blade_skills().impact.unwrap();
    assert!(impact.is_finite() && impact.distance(arena.game.player.position) < 3.);
    assert!(age >= 0. && age < webgpu_wasm::rim_game::duel::BLADE_IMPACT_SECONDS);
    assert!(!arena.belfry_power_input(Some(true)));
    assert!(!arena.belfry_power_input(Some(false)));
    assert!(arena.belfry_power_input(Some(true)));
    assert!(arena.game.blade_skills().empowered);
    assert!(charge(&mut arena, &mut scene));
    strike_lead_leg(&mut arena.game, &mut scene, 1);
    assert_eq!(arena.game.court_hp(), Some(925));
    assert!(!arena.belfry_power_input(Some(true)));
    strike_lead_leg(&mut arena.game, &mut scene, 0);
    assert_eq!(arena.game.court_hp(), Some(910));
    for hit in 0..20 {
        assert!(charge(&mut arena, &mut scene));
        strike_lead_leg(&mut arena.game, &mut scene, 1 - hit % 2);
        assert_eq!(arena.game.court_hp(), Some(865 - hit as u32 * 45));
    }
    assert!(charge(&mut arena, &mut scene));
    strike_lead_leg(&mut arena.game, &mut scene, 1);
    assert_eq!(arena.game.court_hp(), Some(0));
    assert_eq!(arena.game.blade_skills().restart_left, 3.);
    assert!(arena.game.blade_skills().empowered);
    let (lethal_impact, age) = arena.game.blade_skills().impact.unwrap();
    assert!(lethal_impact.is_finite());
    assert_eq!(age, 0.);
    assert!(!charge(&mut arena, &mut scene));
    let pose = Mat4::from_translation(Vec3::new(0.25, 1.65, 0.27)) * Mat4::from_rotation_y(0.5);
    for i in 1..=270 {
        tracked_frame(
            &mut arena.game,
            &mut scene,
            [XrGrappleInput::default(); 2],
            dt,
        );
        if i == 40 {
            assert_eq!(arena.game.blade_skills().impact.unwrap().0, lethal_impact);
        }
        if i == 41 {
            assert!(arena.game.blade_skills().impact.is_none());
        }
        if i == 270 {
            // A temporary tracking dropout must not anchor to an inferred pose.
            assert!(!arena.restart_if_dead(&mut scene, None).unwrap());
            assert_eq!(arena.game.court_hp(), Some(0));
        }
        assert_eq!(
            arena.restart_if_dead(&mut scene, Some(pose)).unwrap(),
            i == 270,
            "frame {i}"
        );
    }
    assert_eq!(arena.game.court_hp(), Some(1000));
    assert_eq!(arena.game.state()["health"], 100.);
    assert_eq!(arena.game.player.position, start);
    assert_eq!(arena.game.player.stamina, 4.);
    assert_eq!(arena.game.player.hooks, [None; 2]);
    assert_eq!(arena.game.player.returning, [None; 2]);
    assert!(!arena.game.blade_skills().charged);
    assert!(arena.game.blade_skills().empowered);
    assert!(arena.game.blade_skills().impact.is_none());
    assert_eq!(scene.models().len(), roots);
    let eye = arena.game.xr_origin * pose;
    assert!((eye.w_axis.truncate() - start - Vec3::Y * 1.65).length() < 0.001);
    assert!((eye.z_axis.truncate() - Vec3::Z).length() < 0.001);
    assert!(!arena.restart_if_dead(&mut scene, Some(pose)).unwrap());
}

#[test]
fn power_persists_past_thirty_real_seconds_without_reactivation() {
    let (mut arena, mut scene) = packaged_arena();
    arena.game.set_xr(true);
    assert!(!arena.belfry_power_input(Some(false)));
    assert!(arena.belfry_power_input(Some(true)));
    for i in 0..620 {
        assert!(!arena.belfry_power_input(Some(true)));
        arena.game.xr_buttons(true, false);
        let mut hands = [XrGrappleInput::default(); 2];
        hands[1].ray = Some(Mat4::from_translation(Vec3::new(0.25, 1.3, -0.4)));
        tracked_frame(&mut arena.game, &mut scene, hands, 0.05);
        if i == 0 {
            assert!(arena.game.state()["timeScale"].as_f64().unwrap() < 1.);
        }
        assert!(arena.game.blade_skills().empowered);
    }
    assert!(!arena.belfry_power_input(Some(true)));
    assert!(!arena.belfry_power_input(None));
    assert!(!arena.belfry_power_input(Some(true)));
    assert!(!arena.belfry_power_input(Some(false)));
    assert!(!arena.belfry_power_input(Some(true)));
}

#[test]
fn grapple_from_open_court_to_both_upper_steps() {
    let (mut arena, mut scene) = packaged_arena();
    let game = &mut arena.game;
    game.set_xr(true);
    let dt = 1. / 90.;
    let start = Vec3::new(0., 0., 6.);
    game.input(
        webgpu_wasm::rim_game::Input {
            teleport: Some(start.to_array()),
            ..Default::default()
        },
        &mut scene,
    )
    .unwrap();
    let mut hands = [-1., 1.].map(|s| {
        let grip = Vec3::new(s * 0.25, 1.35, -0.41);
        let point = Vec3::new(s * 13., 33., 5.) - start;
        XrGrappleInput {
            grip: Some(Mat4::from_translation(grip)),
            ray: Some(glam::camera::rh::view::look_at_mat4(grip, point, Vec3::Y).inverse()),
            squeeze: Some(0.),
        }
    });
    tracked_frame(game, &mut scene, hands, dt);
    for hand in &mut hands {
        hand.squeeze = Some(1.);
    }
    tracked_frame(game, &mut scene, hands, dt);
    assert!(game.player.xr_outbound.iter().all(Option::is_some));
    for _ in 0..90 {
        tracked_frame(game, &mut scene, hands, dt);
    }
    let [a, b] = game.player.hooks.map(Option::unwrap);
    assert!(a.x < -10. && b.x > 10. && a.y >= 31. && b.y >= 31.);
    assert!(game.player.position.y > 10., "{:?}", game.player.position);
}

#[test]
fn city_chase_breaks_through_and_both_chains_catch_remote_houses() {
    let (mut arena, mut scene) = packaged_arena();
    let game = &mut arena.game;
    game.set_xr(true);
    let at = Vec3::new(97.5, 0., 92.);
    game.input(
        webgpu_wasm::rim_game::Input {
            teleport: Some(at.to_array()),
            ..Default::default()
        },
        &mut scene,
    )
    .unwrap();
    // The destination is inside the first house on the giant's path.
    let enter_house = |game: &mut Game, scene: &mut SceneManager| {
        game.input(
            webgpu_wasm::rim_game::Input {
                teleport: Some([51., 0., 80.]),
                ..Default::default()
            },
            scene,
        )
    };
    assert!(enter_house(game, &mut scene).is_err());
    let district = scene
        .objects()
        .iter()
        .find(|(_, o)| {
            let p = o.transform.position;
            p.x == 65. && p.y == 0. && p.z == 91.5
        })
        .map(|(&id, _)| id)
        .unwrap();
    // A diagonal chase crosses a district instead of walking two detours.
    let (start, _, count) = game.warden_audio().unwrap();
    assert_eq!((start, count), (Vec3::new(0., 0., 54.), 0));
    assert_eq!(game.state()["duel"]["bossScale"], 6.25);
    let mut boss = start;
    let mut crossed = false;
    for _ in 0..800 {
        tracked_frame(game, &mut scene, [XrGrappleInput::default(); 2], 1. / 30.);
        let (position, _, broken) = game.warden_audio().unwrap();
        boss = position;
        if boss.x > 50. && boss.x < 79. && boss.z > 74. {
            assert!(broken > 0);
            crossed = true;
        }
        if boss.distance(at) < 10. {
            break;
        }
    }
    assert!(
        crossed && boss.distance(at) < 10.,
        "warden stalled at {boss:?}"
    );
    assert!(scene.objects()[&district].transform.position.y < -100.);
    enter_house(game, &mut scene).unwrap();
    let far = Vec3::new(-487.5, 0., -408.);
    game.input(
        webgpu_wasm::rim_game::Input {
            teleport: Some(far.to_array()),
            ..Default::default()
        },
        &mut scene,
    )
    .unwrap();
    assert!(game.player.position.distance(far) < 0.02);
    let mut hands = [-1., 1.].map(|s| {
        let p = Vec3::new(s * 0.28, 1.42, -0.36);
        let point = Vec3::new(s * 12.3, 8., -4.);
        XrGrappleInput {
            grip: Some(Mat4::from_translation(p)),
            ray: Some(glam::camera::rh::view::look_at_mat4(p, point, Vec3::Y).inverse()),
            squeeze: Some(0.),
        }
    });
    let dt = 1. / 90.;
    tracked_frame(game, &mut scene, hands, dt);
    for hand in &mut hands {
        hand.squeeze = Some(1.);
    }
    for _ in 0..8 {
        tracked_frame(game, &mut scene, hands, dt);
    }
    let [a, b] = game.player.hooks.map(Option::unwrap);
    assert!(
        (a.x - far.x + 12.3).abs() < 0.1 && (b.x - far.x - 12.3).abs() < 0.1,
        "{a:?} {b:?}"
    );
    assert!(a.y > 7.5 && b.y > 7.5);
    // Holding A resets the same scene, including collision and static roots.
    let head = Some(Mat4::from_translation(Vec3::Y * 1.65));
    arena
        .belfry_primary_input(&mut scene, Some(false), head, dt)
        .unwrap();
    for _ in 0..185 {
        arena
            .belfry_primary_input(&mut scene, Some(true), head, dt)
            .unwrap();
    }
    assert_eq!(
        scene.objects()[&district].transform.position,
        Vec3::new(65., 0., 91.5)
    );
    assert!(scene.objects()[&district].render_options.is_static);
    assert!(enter_house(&mut arena.game, &mut scene).is_err());
    assert_eq!(arena.game.warden_audio().unwrap().2, 0);
}
