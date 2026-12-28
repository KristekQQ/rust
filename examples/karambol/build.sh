#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"
out="${KARAMBOL_WEB_OUT:-../../output/karambol-web}"
mkdir -p "$out"
export RUSTFLAGS="--cfg=web_sys_unstable_apis --remap-path-prefix=$HOME=/build"
cargo build --target wasm32-unknown-unknown --release --locked
version=$(awk '/^name = "wasm-bindgen"$/{getline;gsub(/"/,"",$3);print $3;exit}' Cargo.lock)
bindgen="${WASM_BINDGEN:-$HOME/Library/Caches/.wasm-pack/wasm-bindgen-cargo-install-$version/wasm-bindgen}"
if [[ ! -x "$bindgen" ]]; then bindgen=wasm-bindgen; fi
"$bindgen" --target web --out-dir "$out" --no-typescript target/wasm32-unknown-unknown/release/karambol_web.wasm
cp index.html scene.js xr.js main.js club.css mark.svg table.jpg karambol.mp4 "$out/"
python3 bundle-entry.py "$out"
