#!/usr/bin/env bash
# Install an already built local APK on the selected development headset.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
apk="${BIRD_HUNT_APK_OUT:-$here/../../output/bird-hunt-apk}/bird-hunt.apk"
adb_bin="${ADB:-${ANDROID_SDK_ROOT:-$HOME/Library/Android/sdk}/platform-tools/adb}"
serial="${1:-${ANDROID_SERIAL:-}}"
adb_args=()
if [[ -n "${ANDROID_ADB_SERVER_PORT:-}" ]]; then adb_args+=(-P "$ANDROID_ADB_SERVER_PORT"); fi
if [[ -n "$serial" ]]; then adb_args+=(-s "$serial"); fi
quest() { "$adb_bin" ${adb_args[@]+"${adb_args[@]}"} "$@"; }
[[ -s "$apk" ]] || { echo "Missing APK: $apk" >&2; exit 1; }
quest get-state
quest shell 'svc power stayon true && settings put system screen_off_timeout 2147483647 && settings put secure sleep_timeout -1 && am broadcast -a com.oculus.vrpowermanager.prox_close && input keyevent KEYCODE_WAKEUP'
quest install -r "$apk"
quest shell am start -W -n cz.kristek.slotbirdshunt/android.app.NativeActivity
