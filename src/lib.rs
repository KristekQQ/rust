pub mod attack;
pub mod audio;
pub mod audio_mixer;
pub mod blade_physics;
pub mod collision;
pub mod combo_display;
mod contact_shape;
pub mod cutting;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod cutting_bench;
pub mod cutting_mesh;
pub mod cutting_tool;
pub mod debug_overlay;
#[cfg(all(
    debug_assertions,
    any(test, target_arch = "wasm32", feature = "native-render")
))]
mod debug_scene_bounds;
pub mod frame_graph;
pub mod frame_input;
pub mod frame_metrics;
pub mod gltf_animation;
mod gltf_bounds;
#[cfg(any(test, target_arch = "wasm32", feature = "native-render"))]
mod gltf_indices;
pub mod gltf_loader;
pub mod gltf_model;
pub mod info_panel;
pub mod input;
#[cfg(any(test, target_arch = "wasm32", feature = "native-render"))]
mod instance_upload;
pub mod melee_encounter;
#[cfg(any(test, target_arch = "wasm32", feature = "native-render"))]
mod ordinal_merge;
pub mod postprocess_plan;
mod projectile;
#[cfg(any(target_arch = "wasm32", feature = "native-render"))]
pub mod render;
pub mod render_appearance;
#[cfg(any(test, target_arch = "wasm32", feature = "native-render"))]
mod render_batch;
#[cfg(any(test, target_arch = "wasm32", feature = "native-render"))]
mod render_lights;
pub mod render_math;
#[cfg(any(test, target_arch = "wasm32", feature = "native-render"))]
mod render_overlap;
pub mod rim_cut;
mod rim_cut_work;
pub mod rim_game;
pub mod rim_movement;
pub mod scene;
mod two_bone;

mod spatial;
pub mod table_tennis;
pub mod table_tennis_contact;
#[cfg(any(test, target_arch = "wasm32", feature = "native-render"))]
mod translucency;
pub mod visibility;
#[cfg(target_arch = "wasm32")]
pub mod web;
pub mod xp_drink;
pub mod xr_buttons;
pub mod xr_input;
pub mod xr_locomotion;
pub mod xr_player;
pub mod xr_round;

// Exercise the actual GPU mesh data and uniform layout on the native test host.
#[cfg(all(test, not(any(target_arch = "wasm32", feature = "native-render"))))]
#[allow(dead_code)]
#[path = "render/data.rs"]
mod render_data_tests;

#[cfg(all(test, not(any(target_arch = "wasm32", feature = "native-render"))))]
#[allow(dead_code)]
#[path = "render/target.rs"]
mod render_target_tests;

#[cfg(test)]
mod test_scenes;

#[cfg(all(test, not(target_arch = "wasm32")))]
mod animation_workspace_probe;

#[cfg(test)]
mod animation_reference;
