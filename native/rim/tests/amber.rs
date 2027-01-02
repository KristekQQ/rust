#![cfg(all(feature = "thalassa-amber", not(feature = "thalassa-porcelain")))]
use glam::{Mat4, Vec3};
use kristek_rim_native::content;
use std::{cell::RefCell, collections::BTreeMap, path::PathBuf, sync::Arc};
use webgpu_wasm::{
    rim_game::{Game, Input, XrGrappleInput},
    scene::SceneManager,
};

fn asset(name: &str) -> Result<Vec<u8>, String> {
    let source = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    let path = if let Some(pack) = std::env::var_os("RIM_ASSETS") {
        PathBuf::from(pack).join(name)
    } else if name.starts_with("cathedral") || name.starts_with("amber-") || name == "duel.json" {
        source.join("thalassa-attacks").join(name)
    } else {
        source.join("thalassa").join(name)
    };
    std::fs::read(path).map_err(|error| error.to_string())
}

#[test]
fn cathedral_brood_package_starts_and_restarts_in_place() {
    let mut scene = SceneManager::default();
    let reads = RefCell::new(BTreeMap::new());
    let mut arena = content::load(&mut scene, &|name| {
        assert!(
            name.starts_with("cathedral")
                || name.starts_with("amber-")
                || matches!(
                    name,
                    "blade-left.glb"
                        | "blade-right.glb"
                        | "pistol.glb"
                        | "pulse.glb"
                        | "seal.glb"
                        | "shield.glb"
                        | "tether.glb"
                        | "loadouts.json"
                        | "duel.json"
                ),
            "unexpected Amber asset {name}"
        );
        *reads.borrow_mut().entry(name.to_string()).or_insert(0) += 1;
        asset(name)
    })
    .unwrap();
    let spawn = Vec3::new(0., 0., 30.);
    assert!(arena.game.player.position.distance(spawn) < 0.02);
    assert_eq!(arena.game.player.forward(), Vec3::NEG_Z);
    assert_eq!(arena.game.court_health(), Some((1000, 1000)));
    assert!(reads.into_inner().values().all(|count| *count == 1));

    let mut groups = BTreeMap::new();
    for (&id, model) in scene.models() {
        let options = scene.objects()[&id].render_options;
        if !options.is_static && !options.casts_shadow && !options.receives_shadow {
            *groups.entry(Arc::as_ptr(&model.asset)).or_insert(0) += 1;
        }
    }
    let mut shared: Vec<_> = groups.into_values().filter(|&count| count > 2).collect();
    shared.sort_unstable();
    assert_eq!(shared, [7, 7, 12]);

    arena
        .game
        .input(
            Input {
                teleport: Some([0., 0., 22.]),
                ..Input::default()
            },
            &mut scene,
        )
        .unwrap();
    let head = Some(Mat4::from_translation(Vec3::Y * 1.65));
    let dt = 1. / 90.;
    for down in [false].into_iter().chain([true; 74]) {
        assert!(!arena
            .belfry_route_input(&mut scene, Some(down), head, dt)
            .unwrap());
    }
    assert!(arena.game.player.position.distance(Vec3::Z * 22.) < 0.02);
    let ids: Vec<_> = scene.models().keys().copied().collect();
    for down in [false].into_iter().chain([true; 185]) {
        arena
            .belfry_primary_input(&mut scene, Some(down), head, dt)
            .unwrap();
    }
    assert!(arena.game.player.position.distance(spawn) < 0.02);
    assert_eq!(arena.game.court_health(), Some((1000, 1000)));
    assert_eq!(ids, scene.models().keys().copied().collect::<Vec<_>>());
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
fn two_grips_follow_the_queen_and_release_independently() {
    let mut scene = SceneManager::default();
    let mut arena = content::load(&mut scene, &asset).unwrap();
    let game = &mut arena.game;
    game.set_xr(true);
    let spawn = game.player.position;
    let mut hands = [-1., 1.].map(|s| {
        let p = Vec3::new(s * 0.25, 1.3, -0.23);
        let target = Vec3::new(s * 1.6, 7.6, 6.6) - spawn;
        XrGrappleInput {
            grip: Some(Mat4::from_translation(p)),
            ray: Some(glam::camera::rh::view::look_at_mat4(p, target, Vec3::Y).inverse()),
            squeeze: Some(0.),
        }
    });
    step(game, &mut scene, hands, false);
    for dot in game.player.xr_hook_target.map(Option::unwrap) {
        assert!(dot.y > 4. && (6.0..12.).contains(&dot.z), "{dot:?}");
    }
    for hand in &mut hands {
        hand.squeeze = Some(0.85);
    }
    step(game, &mut scene, hands, false);
    assert!(game.player.xr_outbound.iter().all(Option::is_some));
    for _ in 0..15 {
        step(game, &mut scene, hands, false);
    }
    let anchors = game.player.hooks.map(Option::unwrap);
    assert!(anchors[0].distance(anchors[1]) > 0.5);
    hands[0].squeeze = Some(0.);
    for _ in 0..6 {
        step(game, &mut scene, hands, false);
    }
    assert!(game.player.hooks[0].is_none());
    assert!(anchors[1].distance(game.player.hooks[1].unwrap()) > 0.0001);
    assert!(game.player.position.distance(spawn) > 0.1);
    assert_eq!(game.court_hp(), Some(1000));
}

#[test]
fn queen_takes_sword_damage_from_a_swing_but_not_a_stationary_hand() {
    let mut scene = SceneManager::default();
    let mut arena = content::load(&mut scene, &asset).unwrap();
    let game = &mut arena.game;
    game.player.position = Vec3::new(0., 6.3, 11.28);
    game.set_xr(true);
    let mut hands = [XrGrappleInput::default(); 2];
    let grip = Mat4::from_translation(Vec3::new(0., 1.3, -0.28));
    hands[1] = XrGrappleInput {
        grip: Some(grip),
        ray: Some(grip),
        squeeze: Some(0.),
    };
    for _ in 0..12 {
        step(game, &mut scene, hands, true);
    }
    assert_eq!(game.court_hp(), Some(1000));
    for i in 1..=10 {
        hands[1].grip = Some(Mat4::from_translation(Vec3::new(
            i as f32 * 0.05,
            1.3,
            -0.28,
        )));
        step(game, &mut scene, hands, true);
    }
    assert!(
        game.court_hp().unwrap() < 1000,
        "feet={:?}, hit={:?}",
        game.player.position,
        game.player.xr_hook_target
    );
}

#[test]
fn queen_shakes_a_vr_rider_off_the_abdomen() {
    let mut scene = SceneManager::default();
    let mut arena = content::load(&mut scene, &asset).unwrap();
    let game = &mut arena.game;
    game.player.position = Vec3::new(0., 14.32, -15.2);
    game.set_xr(true);
    let hands = [XrGrappleInput::default(); 2];
    for _ in 0..28 {
        step(game, &mut scene, hands, false);
    }
    assert!(game.player.grounded(), "{:?}", game.player.position);
    assert_eq!(game.state()["health"].as_f64(), Some(100.));
    let launch = (29..=58)
        .find(|_| {
            step(game, &mut scene, hands, false);
            game.state()["health"].as_f64() == Some(90.)
        })
        .expect("shake must damage and eject a rider");
    assert!(!game.player.grounded());

    // Repeat the same encounter but use X just before the release frame.
    // The old shell contact must not transport or hit a hunter at spawn.
    let mut scene = SceneManager::default();
    let mut arena = content::load(&mut scene, &asset).unwrap();
    let game = &mut arena.game;
    game.player.position = Vec3::new(0., 14.32, -15.2);
    game.set_xr(true);
    for _ in 1..launch {
        step(game, &mut scene, hands, false);
    }
    assert!(game.xr_return_to_safety());
    let safe = game.player.position;
    assert!(safe.y < 0.1);
    step(game, &mut scene, hands, false);
    assert_eq!(game.state()["health"].as_f64(), Some(100.));
    assert!(game.player.position.distance(safe) < 0.1);
}
