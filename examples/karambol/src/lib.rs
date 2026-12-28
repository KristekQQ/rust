#[cfg(target_arch = "wasm32")]
mod browser;
#[allow(dead_code)]
#[path = "../../../native/karambol/src/cue.rs"]
mod cue;
#[path = "../../../native/karambol/src/game.rs"]
mod game;
mod player;
#[cfg(target_arch = "wasm32")]
#[path = "../../../native/karambol/src/table.rs"]
mod table;

#[cfg(target_arch = "wasm32")]
#[path = "../../../native/karambol/src/anchor.rs"]
mod anchor;
#[cfg(target_arch = "wasm32")]
#[path = "../../../native/karambol/src/live.rs"]
mod live;
#[cfg(target_arch = "wasm32")]
#[path = "../../../native/karambol/src/navigation.rs"]
mod navigation;
#[cfg(target_arch = "wasm32")]
mod play;
#[cfg(target_arch = "wasm32")]
mod spectator;
