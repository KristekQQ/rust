#![cfg(all(
    feature = "thalassa",
    not(feature = "thalassa-training"),
    not(feature = "thalassa-belfry")
))]

use glam::{Mat4, Vec3};
use kristek_rim_native::content;
use std::path::PathBuf;
use webgpu_wasm::{
    rim_game::{Input, XrGrappleInput},
    scene::SceneManager,
};

// Run the tracked strike through the actual packaged guards, without gaze or
// desktop slash events. A fresh grip sample after tracking loss is never a hit.
#[test]
fn hands_kill_the_first_hell_guard_without_gaze() {
    let root = std::env::var_os("RIM_ASSETS")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/thalassa")
        });
    let mut scene = SceneManager::default();
    let mut arena = content::load(&mut scene, &|name| {
        std::fs::read(root.join(name)).map_err(|e| format!("{name}: {e}"))
    })
    .unwrap();
    let g = &mut arena.game;
    g.set_xr(true);
    g.input(
        Input {
            teleport: Some([-1.2, 0., 36.1]),
            ..Default::default()
        },
        &mut scene,
    )
    .unwrap();
    let head = Mat4::from_translation(Vec3::Y * 1.65) * Mat4::from_rotation_y(std::f32::consts::PI);
    let hp = |g: &webgpu_wasm::rim_game::Game| {
        g.state()["duel"]["patrol"]["health"][0]["hp"]
            .as_u64()
            .unwrap()
    };
    let mut step = |g: &mut webgpu_wasm::rim_game::Game, hand: usize, x: Option<f32>| {
        let grip = x.map(|x| Mat4::from_translation(Vec3::new(x, 1.3, -0.34)));
        let mut hands = [XrGrappleInput::default(); 2];
        hands[hand] = XrGrappleInput {
            grip,
            ray: grip,
            squeeze: Some(0.),
        };
        let dt = 1. / 90.;
        g.xr_move_with_grapples(Some(head), grip, [0.; 3], dt, hands);
        let origin = g.xr_origin;
        g.tick(
            &mut scene,
            dt,
            Some(origin * head),
            hands.map(|h| h.grip.map(|m| origin * m)),
        );
    };
    assert_eq!(hp(g), 80);
    for hand in 0..2 {
        let start = if hand == 0 { -0.58 } else { 0.58 };
        for x in [Some(-start), None, Some(start)] {
            step(g, hand, x);
        }
        for _ in 0..4 {
            step(g, hand, Some(start));
        }
        assert_eq!(hp(g), 80 - hand as u64 * 40);
        for n in 1..=16 {
            step(g, hand, Some(start * (1. - n as f32 / 8.)));
        }
        assert_eq!(hp(g), 40 - hand as u64 * 40);
        assert_eq!(g.player.xr_blade_hits[hand], 1);
    }
    assert_eq!(g.state()["duel"]["patrol"]["remaining"], 5);
}
