#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/../.."
export OBSERVER_ENGINE_ROOT="${OBSERVER_ENGINE_ROOT:-$PWD}"
export IPHONE_PROFILE="${IPHONE_PROFILE:?Set IPHONE_PROFILE to the private station mobile.json}"
export ANDROID_SERIAL="${ANDROID_SERIAL:?Select the Quest serial}"
exec node tools/arena-observer/server.mjs "${ARENA_WEB_ROOT:-.}" output/arena-observer-config.json 18865
