#![cfg(feature = "thalassa-porcelain")]
use glam::{Mat4, Vec3};
use kristek_rim_native::content;
use std::path::PathBuf;
use webgpu_wasm::{
    rim_game::{Game, XrGrappleInput},
    scene::SceneManager,
};

fn asset(name: &str) -> Result<Vec<u8>, String> {
    if let Some(pack) = std::env::var_os("RIM_ASSETS") {
        return std::fs::read(PathBuf::from(pack).join(name)).map_err(|e| e.to_string());
    }
    let source = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    let court = source.join("thalassa-attacks").join(name);
    std::fs::read(if court.exists() {
        court
    } else {
        source.join("thalassa").join(name)
    })
    .map_err(|e| e.to_string())
}

fn arena() -> (content::RimContent, SceneManager) {
    let mut scene = SceneManager::default();
    let content = content::load(&mut scene, &|name| {
        #[cfg(feature = "thalassa-mukade")]
        assert!(
            !name.starts_with("city") && !name.starts_with("cathedral"),
            "startup read {name}"
        );
        #[cfg(all(feature = "thalassa-porcelain-city", not(feature = "thalassa-mukade")))]
        assert!(
            !matches!(name, "stage.glb" | "stage-sky.glb" | "court-sword.glb"),
            "city startup read {name}"
        );
        asset(name)
    })
    .unwrap();
    #[cfg(feature = "thalassa-mukade")]
    let content = {
        let mut content = content;
        content.set_arena_reader(asset);
        content
    };
    (content, scene)
}

#[cfg(feature = "thalassa-mukade")]
fn finish_arena_switch(
    content: &mut content::RimContent,
    scene: &mut SceneManager,
    head: Option<Mat4>,
) -> usize {
    use content::ArenaProgress;
    let previous = active_masonry(scene);
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    let mut uploads = 0;
    assert!(content.arena_switch_pending());
    loop {
        assert!(std::time::Instant::now() < deadline, "arena load timed out");
        match content.advance_arena(scene, head).unwrap() {
            ArenaProgress::Idle => std::thread::sleep(std::time::Duration::from_millis(1)),
            ArenaProgress::Upload(id) => {
                assert!(!scene.objects()[&id].render_options.casts_shadow);
                uploads += 1;
            }
            ArenaProgress::Switched => return uploads,
        }
        assert_eq!(active_masonry(scene), previous);
    }
}

const DT: f32 = 1. / 90.;
fn step(game: &mut Game, scene: &mut SceneManager, hands: [XrGrappleInput; 2], freeze: bool) {
    let head = Mat4::from_translation(Vec3::Y * 1.65);
    game.xr_move_with_grapples(Some(head), hands[1].ray, [0.; 3], DT, hands);
    let origin = game.xr_origin;
    if freeze {
        game.sim_dt = 0.;
    }
    game.tick(
        scene,
        DT,
        Some(origin * head),
        hands.map(|h| h.grip.map(|g| origin * g)),
    );
    game.sync_xr_grapples(scene, hands.map(|h| h.grip));
}

#[test]
#[cfg(any(not(feature = "thalassa-porcelain-city"), feature = "thalassa-mukade"))]
fn courtyard_grips_follow_the_rig_and_release_independently() {
    let (mut content, mut scene) = arena();
    let game = &mut content.game;
    game.set_xr(true);
    assert_eq!(game.court_health(), Some((650, 650)));
    let spawn = game.player.position;
    let mut hands = [-1., 1.].map(|s| {
        let p = Vec3::new(s * 0.25, 1.3, -0.23);
        let target = Vec3::new(-1.6 + s * 0.9, 16., -11.6) - spawn;
        XrGrappleInput {
            grip: Some(Mat4::from_translation(p)),
            ray: Some(glam::camera::rh::view::look_at_mat4(p, target, Vec3::Y).inverse()),
            squeeze: Some(0.),
        }
    });
    step(game, &mut scene, hands, false);
    let dots = game.player.xr_hook_target.map(Option::unwrap);
    for at in dots {
        assert!(at.y > 10. && at.z < 0., "{at:?}");
    }
    for hand in &mut hands {
        hand.squeeze = Some(0.65);
    }
    step(game, &mut scene, hands, false);
    assert!(game.player.xr_outbound.iter().all(Option::is_some));
    for _ in 0..15 {
        step(game, &mut scene, hands, false);
    }
    let both = game.player.hooks.map(Option::unwrap);
    assert!(both[0].distance(both[1]) > 0.5);
    hands[0].squeeze = Some(0.);
    for _ in 0..6 {
        step(game, &mut scene, hands, false);
    }
    assert!(game.player.hooks[0].is_none());
    assert!(both[1].distance(game.player.hooks[1].unwrap()) > 0.0001);
    assert!(game.player.position.distance(spawn) > 0.1);
    assert_eq!(game.court_hp(), Some(650));
    let count = scene.models().len();
    let head = Some(Mat4::from_translation(Vec3::Y * 1.65));
    content
        .belfry_route_input(&mut scene, Some(false), head, DT)
        .unwrap();
    for _ in 0..150 {
        content
            .belfry_route_input(&mut scene, Some(true), head, DT)
            .unwrap();
    }
    #[cfg(feature = "thalassa-mukade")]
    assert!(finish_arena_switch(&mut content, &mut scene, head) > 0);
    assert_eq!(content.game.court_hp(), Some(650));
    #[cfg(not(feature = "thalassa-mukade"))]
    assert_ne!(content.game.player.position, spawn);
    #[cfg(feature = "thalassa-mukade")]
    assert!(content.game.player.position.distance(spawn) < 0.001);
    assert_eq!(content.game.player.hooks, [None; 2]);
    #[cfg(not(feature = "thalassa-mukade"))]
    assert_eq!(scene.models().len(), count);
    #[cfg(feature = "thalassa-mukade")]
    assert!(scene.models().len() > count);
}

#[cfg(feature = "thalassa-mukade")]
fn active_masonry(scene: &SceneManager) -> Vec<u32> {
    scene
        .models()
        .keys()
        .copied()
        .filter(|id| {
            let options = scene.objects()[id].render_options;
            options.is_static && options.casts_shadow
        })
        .collect()
}

#[cfg(feature = "thalassa-mukade")]
fn grapple_masonry(game: &mut Game, scene: &mut SceneManager, file: &str) {
    let map: serde_json::Value = serde_json::from_slice(&asset(file).unwrap()).unwrap();
    let anchors: Vec<[f32; 3]> = serde_json::from_value(map["anchors"].clone()).unwrap();
    let mut hands = [XrGrappleInput::default(); 2];
    let wrist = Vec3::new(0.25, 1.3, -0.23);
    for anchor in anchors.into_iter().take(16) {
        let target = Vec3::from_array(anchor) * 4.;
        let local = game.xr_origin.inverse().transform_point3(target);
        hands[1] = XrGrappleInput {
            grip: Some(Mat4::from_translation(wrist)),
            ray: Some(glam::camera::rh::view::look_at_mat4(wrist, local, Vec3::Y).inverse()),
            squeeze: Some(0.),
        };
        step(game, scene, hands, true);
        if !game.player.xr_hook_target[1].is_some_and(|point| point.distance(target) < 2.) {
            continue;
        }
        hands[1].squeeze = Some(0.65);
        step(game, scene, hands, true);
        assert!(game.player.xr_outbound[1].is_some(), "{file}");
        for _ in 0..180 {
            step(game, scene, hands, true);
            if let Some(hit) = game.player.hooks[1] {
                assert!(hit.distance(target) < 2., "{file}: {hit:?} vs {target:?}");
                return;
            }
        }
        panic!("Tracked hook never reached {file} masonry");
    }
    panic!("No authored {file} swing target is accessible from spawn");
}

#[test]
#[cfg(feature = "thalassa-mukade")]
fn mukade_cycles_arena_roots_and_hooks_with_one_switch_per_hold() {
    let (mut content, mut scene) = arena();
    content.game.set_xr(true);
    let head = Some(Mat4::from_translation(Vec3::Y * 1.65));
    let mut model_ids = scene.models().keys().copied().collect::<Vec<_>>();
    let mut seen = vec![active_masonry(&scene)];
    for (cycle, file) in [
        "city.json",
        "cathedral.json",
        "",
        "city.json",
        "cathedral.json",
        "",
    ]
    .into_iter()
    .enumerate()
    {
        content
            .belfry_route_input(&mut scene, Some(false), head, DT)
            .unwrap();
        for _ in 0..74 {
            content
                .belfry_route_input(&mut scene, Some(true), head, DT)
                .unwrap();
        }
        if cycle >= 2 {
            use content::ArenaProgress;
            let previous = active_masonry(&scene);
            assert!(matches!(
                content.advance_arena(&mut scene, None).unwrap(),
                ArenaProgress::Idle
            ));
            assert!(content.arena_switch_pending());
            assert_eq!(active_masonry(&scene), previous);
        }
        let uploads = finish_arena_switch(&mut content, &mut scene, head);
        for _ in 0..150 {
            content
                .belfry_route_input(&mut scene, Some(true), head, DT)
                .unwrap();
            assert!(!content.arena_switch_pending(), "{cycle}");
        }
        let ids = scene.models().keys().copied().collect::<Vec<_>>();
        if cycle < 2 {
            assert!(uploads > 0);
            assert_eq!(ids.len(), model_ids.len() + uploads);
            model_ids = ids;
        } else {
            assert_eq!(uploads, 0);
            assert_eq!(ids, model_ids);
        }
        let active = active_masonry(&scene);
        assert!(!active.is_empty());
        if cycle < 2 {
            assert!(seen.iter().flatten().all(|id| !active.contains(id)));
            seen.push(active);
        } else {
            assert_eq!(active, seen[(cycle + 1) % 3]);
        }
        assert_eq!(content.game.court_health(), Some((650, 650)));
        assert_eq!(content.game.player.hooks, [None; 2]);
        assert_eq!(content.game.player.xr_outbound, [None; 2]);
        let spawn = content.game.player.position;
        assert!(spawn.distance(Vec3::new(-1.6, 0., 15.)) < 0.001);
        if cycle < 2 {
            grapple_masonry(&mut content.game, &mut scene, file);
            let masonry = active_masonry(&scene);
            for down in [false, true, false] {
                content
                    .belfry_route_input(&mut scene, Some(down), head, DT)
                    .unwrap();
            }
            assert_eq!(active_masonry(&scene), masonry);
            assert_eq!(content.game.player.hooks, [None; 2]);
            assert!(content.game.player.position.distance(spawn) < 0.001);
        }
    }
}

#[test]
#[cfg(feature = "thalassa-mukade")]
fn mukade_missing_map_keeps_current_arena_playable_and_can_retry() {
    let (mut content, mut scene) = arena();
    let head = Some(Mat4::from_translation(Vec3::Y * 1.65));
    let before = active_masonry(&scene);
    let count = scene.models().len();
    let spawn = content.game.player.position;
    content.set_arena_reader(|name| Err(format!("missing test asset {name}")));
    let hold_x = |content: &mut content::RimContent, scene: &mut SceneManager| {
        for down in [false].into_iter().chain([true; 74]) {
            content
                .belfry_route_input(scene, Some(down), head, DT)
                .unwrap();
        }
    };
    hold_x(&mut content, &mut scene);
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    loop {
        assert!(std::time::Instant::now() < deadline, "arena load timed out");
        match content.advance_arena(&mut scene, head) {
            Ok(content::ArenaProgress::Idle) => {
                std::thread::sleep(std::time::Duration::from_millis(1));
            }
            Err(error) => {
                assert!(error.contains("missing test asset city.json"), "{error}");
                break;
            }
            Ok(_) => panic!("missing arena reached the upload or switch stage"),
        }
    }
    assert!(!content.arena_switch_pending());
    assert_eq!(active_masonry(&scene), before);
    assert_eq!(scene.models().len(), count);
    assert_eq!(content.game.player.position, spawn);
    assert_eq!(content.game.court_health(), Some((650, 650)));
    content.set_arena_reader(asset);
    hold_x(&mut content, &mut scene);
    assert!(finish_arena_switch(&mut content, &mut scene, head) > 0);
}

#[test]
#[cfg(any(not(feature = "thalassa-porcelain-city"), feature = "thalassa-mukade"))]
fn physical_cut_hurts_porcelain_while_still_blade_does_not() {
    let (mut content, mut scene) = arena();
    let game = &mut content.game;
    game.set_xr(true);
    // Find the forward surface from the actual ray. Put a hand close to it,
    // with the head outside the guard. Use controller-space cuts only.
    let mut inputs = [XrGrappleInput::default(); 2];
    let grip = Mat4::from_translation(Vec3::new(0., 1.3, -0.28));
    inputs[1] = XrGrappleInput {
        grip: Some(grip),
        ray: Some(grip),
        squeeze: Some(0.),
    };
    let mut point = None;
    for x in -12..=12 {
        let ray = Mat4::from_translation(Vec3::new(x as f32 * 0.28, 1.3, -0.28));
        inputs[1].ray = Some(ray);
        step(game, &mut scene, inputs, true);
        if let Some(hit) = game.player.xr_hook_target[1].filter(|p| p.z > -17. && p.z < -2.) {
            point = Some(hit);
            break;
        }
    }
    let at = point.expect("Porcelain leg must intercept the ray");
    game.player.position = Vec3::new(at.x, 0., at.z + 0.9);
    game.set_xr(true);
    inputs[1].ray = Some(grip);
    for _ in 0..15 {
        step(game, &mut scene, inputs, true);
    }
    assert_eq!(game.court_hp(), Some(650));
    for i in 0..13 {
        inputs[1].grip = Some(Mat4::from_translation(Vec3::new(
            i as f32 * 0.05,
            1.3,
            -0.28,
        )));
        step(game, &mut scene, inputs, true);
    }
    assert!(
        game.court_hp().unwrap() < 650,
        "at={at:?}, feet={:?}",
        game.player.position
    );
}

#[test]
#[cfg(all(feature = "thalassa-porcelain-city", not(feature = "thalassa-mukade")))]
fn porcelain_staff_starts_in_city() {
    let (mut content, mut scene) = arena();
    assert_eq!(content.game.player.position, Vec3::new(-1.6, 0., 15.));
    assert_eq!(content.game.court_hp(), Some(435));
    let buildings = scene
        .models()
        .keys()
        .copied()
        .filter(|id| {
            let options = scene.objects()[id].render_options;
            options.is_static && options.casts_shadow
        })
        .count();
    assert_eq!(buildings, 64);
    content.game.set_xr(true);
    step(&mut content.game, &mut scene, Default::default(), false);
    assert_eq!(content.game.court_hp(), Some(435));
}

#[test]
#[cfg(feature = "thalassa-mukade")]
fn city_hooks_land_on_gate_faces_and_sloped_roofs() {
    use webgpu_wasm::rim_movement::World;
    let map: serde_json::Value = serde_json::from_slice(&asset("city.json").unwrap()).unwrap();
    let world = World::new(serde_json::from_value(map["shapes"].clone()).unwrap()).unwrap();
    for dir in [Vec3::NEG_Z, Vec3::X, Vec3::Z, Vec3::NEG_X] {
        let start = dir * 65. + Vec3::Y * 4.;
        let hit = world.cast(start, start + dir * 16.).unwrap();
        assert!((hit.point.dot(dir) - 75.).abs() < 0.01);
        assert!(hit.normal.dot(dir) < -0.99);
    }
    // A hook above the corner of the spire must pass through the empty
    // part of its bounding box and hit the actual inclined roof.
    let top = Vec3::new(10.4 + 1.88, 52., -76.76);
    let hit = world.cast(top, top - Vec3::Y * 24.).unwrap();
    assert!((hit.point.y - 39.7).abs() < 0.02);
    assert!(hit.normal.x > 0.8 && hit.normal.y > 0.25);
}

#[test]
#[cfg(feature = "thalassa-mukade")]
fn mukade_breaks_city_masonry_in_pursuit_and_restores_it_on_restart() {
    let (mut content, mut scene) = arena();
    content.game.set_xr(true);
    let head = Some(Mat4::from_translation(Vec3::Y * 1.65));
    for down in [false].into_iter().chain([true; 74]).chain([false]) {
        content
            .belfry_route_input(&mut scene, Some(down), head, DT)
            .unwrap();
    }
    assert!(finish_arena_switch(&mut content, &mut scene, head) > 0);
    let intact = active_masonry(&scene);
    let count = scene.objects().len();
    let game = &mut content.game;
    let state = |game: &Game| game.state()["duel"]["destroyedBlocks"].as_u64().unwrap() as usize;
    for _ in 0..90 {
        step(game, &mut scene, Default::default(), false);
    }
    assert_eq!(state(game), 0);
    game.input(
        webgpu_wasm::rim_game::Input {
            teleport: Some([78., 0., 78.]),
            ..Default::default()
        },
        &mut scene,
    )
    .unwrap();
    for _ in 0..(90 * 10) {
        step(game, &mut scene, Default::default(), false);
    }
    let destroyed = state(game);
    assert!(destroyed > 0, "{}", game.state()["duel"]);
    let ruined = || {
        intact
            .iter()
            .map(|id| {
                let model = &scene.models()[id];
                model
                    .pose
                    .active_nodes
                    .iter()
                    .filter(|&&node| {
                        model.asset.nodes[node].name.as_deref().is_some_and(|name| {
                            ["ruins-", "severed-", "standing-", "foundation-"]
                                .iter()
                                .any(|prefix| name.starts_with(prefix))
                        })
                    })
                    .count()
            })
            .sum::<usize>()
    };
    assert_eq!(ruined(), destroyed);
    assert_eq!(active_masonry(&scene), intact);
    assert_eq!(scene.objects().len(), count);
    for down in [false, true, false] {
        content
            .belfry_route_input(&mut scene, Some(down), head, DT)
            .unwrap();
    }
    // A quick X is an escape, preserving the current fight and rubble.
    assert_eq!(state(&content.game), destroyed);
    for down in [false].into_iter().chain([true; 185]).chain([false]) {
        content
            .belfry_primary_input(&mut scene, Some(down), head, DT)
            .unwrap();
    }
    assert_eq!(state(&content.game), 0);
    assert!(intact.iter().all(|id| scene.models()[id].scene == 0));
    assert_eq!(active_masonry(&scene), intact);
    assert_eq!(scene.objects().len(), count);
}

#[test]
#[cfg(feature = "thalassa-mukade")]
fn mukade_blade_city() {
    let (mut content, mut scene) = arena();
    content.game.set_xr(true);
    let head = Some(Mat4::from_translation(Vec3::Y * 1.7));
    for down in [false].into_iter().chain([true; 74]).chain([false]) {
        content
            .belfry_route_input(&mut scene, Some(down), head, DT)
            .unwrap();
    }
    assert!(finish_arena_switch(&mut content, &mut scene, head) > 0);
    let game = &mut content.game;
    game.input(
        webgpu_wasm::rim_game::Input {
            teleport: Some([18., 0., -23.]),
            ..Default::default()
        },
        &mut scene,
    )
    .unwrap();
    for frame in 0..600 {
        step(game, &mut scene, Default::default(), false);
        if frame % 5 == 0 {
            let state = &game.state()["duel"];
            if !state["cityCut"].is_null() {
                let p: [f32; 3] = serde_json::from_value(state["cityCut"].clone()).unwrap();
                println!("BLADE frame {frame} {} point {p:?}", state["bossPosition"]);
                assert_eq!(state["destroyedBlocks"], 1);
                assert!(active_masonry(&scene).iter().any(|id| scene.models()[id]
                    .pose
                    .active_nodes
                    .iter()
                    .any(|&node| (37..41).contains(&node))));
                return;
            }
        }
    }
    panic!("No blade hit");
}
