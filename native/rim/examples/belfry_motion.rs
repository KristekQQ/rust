//! Offline motion study for the Belfry. Renders two cameras from the same
//! fixed-step inputs. No XR camera roll or in-game camera changes.
//!
//! Run from the repository root with ffmpeg, Vulkan and the game assets:
//! node examples/thalassa/courier.mjs
//! export RIM_ASSETS="$PWD/examples/thalassa"
//! for shot in dive switch helmet gates weave panorama march; do
//!   cargo run --locked --manifest-path native/rim/Cargo.toml --features thalassa-belfry --example belfry_motion -- "$shot"
//! done
//! Then serve output/thalassa-web/motion/ through the repository dev server.
#[cfg(feature = "thalassa-belfry")]
#[path = "belfry_motion/replay.rs"]
mod replay;
#[cfg(feature = "thalassa-belfry")]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    replay::run()
}
#[cfg(not(feature = "thalassa-belfry"))]
fn main() {
    eprintln!("Use --features thalassa-belfry with this example.");
}
