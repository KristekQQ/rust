#![cfg(feature = "thalassa-training")]

use glam::{Mat4, Vec3};
use kristek_rim_native::content;
use std::path::PathBuf;
use webgpu_wasm::{rim_game::XrGrappleInput, scene::SceneManager};

/// RIM_ASSETS can point to the extracted assets/thalassa directory of the APK.
#[test]
fn training_package_starts_with_two_reachable_anchors() {
    let root = std::env::var_os("RIM_ASSETS")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/thalassa")
        });
    let mut scene = SceneManager::default();
    let mut arena = content::load(&mut scene, &|name| {
        assert!(
            !name.starts_with("sentry")
                && !name.starts_with("hunter")
                && !name.starts_with("warden-")
        );
        std::fs::read(root.join(name)).map_err(|e| format!("{name}: {e}"))
    })
    .unwrap();
    arena.sync_thalassa(&mut scene);
    let game = &mut arena.game;
    assert!(game.playing() && game.landing_seal_active());
    assert!(game.state()["duel"]["patrol"].is_null());
    let spawn = game.player.position;
    assert!(spawn.distance(Vec3::new(0., 0., 11.)) < 0.01);
    game.set_xr(true);
    let mut hands = [-1., 1.].map(|side| {
        let from = Vec3::new(side * 0.25, 1.3, -0.36);
        let target = Vec3::new(side * 3., 16., -5.) - spawn;
        let ray = glam::camera::rh::view::look_at_mat4(from, target, Vec3::Y).inverse();
        XrGrappleInput {
            grip: Some(ray),
            ray: Some(ray),
            squeeze: Some(0.),
        }
    });
    let head = Mat4::from_translation(Vec3::Y * 1.65);
    let dt = 1. / 72.;
    let mut step = |game: &mut webgpu_wasm::rim_game::Game, hands: [XrGrappleInput; 2], axes| {
        game.xr_move_with_grapples(Some(head), hands[1].ray, axes, dt, hands);
        let origin = game.xr_origin;
        game.tick(
            &mut scene,
            dt,
            Some(origin * head),
            hands.map(|h| h.grip.map(|g| origin * g)),
        );
        game.sync_xr_grapples(&mut scene, hands.map(|h| h.grip));
    };
    step(game, hands, [0.; 3]);
    for h in &mut hands {
        h.squeeze = Some(1.);
    }
    for _ in 0..27 {
        step(game, hands, [0.; 3]);
    }
    let [a, b] = game.player.hooks.map(Option::unwrap);
    assert!(a.x < -2. && b.x > 2.);
    assert!([a, b]
        .iter()
        .all(|p| p.y > 12. && (p.z + 1.52).abs() < 0.01));
    assert!(game.player.position.y > 0.1 && game.player.position.z < spawn.z);
    for _ in 0..125 {
        step(game, hands, [0.; 3]);
        assert!(game.player.position.z - a.z > 1.3);
    }
    let center = (a + b) * 0.5;
    let eye = game.player.head(1.65);
    assert!((eye.distance(center) - 2.25).abs() < 0.1);
    // Pull the left stick back with both grips latched, then swing on
    // the right grip. No artificial head rotation during the maneuver.
    for _ in 0..60 {
        step(game, hands, [0., 1., 0.]);
    }
    assert!(game.player.position.z - eye.z > 1.6);
    hands[0].squeeze = Some(0.);
    for _ in 0..70 {
        step(game, hands, [1., 0., 0.]);
    }
    assert_eq!(game.player.hooks, [None, Some(b)]);
    assert!(game.player.position.x > 4.75 && game.player.yaw.abs() < 1e-5);
    game.reset_xr_grapples(&mut scene);
    assert_eq!(game.player.hooks, [None; 2]);
}
