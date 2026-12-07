#!/bin/sh
# Usage: display-power.sh ADB_SERIAL off|on. Set ADB_SERVER_PORT for another adb server.
set -eu
serial=${1:?Pass the Motorola adb serial}
action=${2:?Pass off or on}
adb_cmd=${ADB:-adb}
port=${ADB_SERVER_PORT:-5037}
model=$("$adb_cmd" -P "$port" -s "$serial" shell getprop ro.product.model | tr -d '\r')
case "$model" in *moto*g86*) ;; *) echo "Unexpected device: $model" >&2; exit 1 ;; esac
state_dir=${TMPDIR:-/tmp}
state="$state_dir/neon-cam-display-$(printf '%s' "$serial" | tr -cd 'A-Za-z0-9._-').state"
remote(){ "$adb_cmd" -P "$port" -s "$serial" shell "$@"; }
case "$action" in
off)
    if [ ! -f "$state" ]; then
        mode=$(remote settings get system screen_brightness_mode | tr -d '\r')
        level=$(remote settings get system screen_brightness | tr -d '\r')
        case "$mode:$level" in *[!0-9:]*|:*|*:) exit 1;; esac
        printf '%s %s\n' "$mode" "$level" > "$state"
    fi
    remote settings put system screen_brightness_mode 0
    remote settings put system screen_brightness 1
    sleep 1
    remote cmd display power-off 0
    ;;
on)
    remote cmd display power-on 0
    if [ -f "$state" ]; then
        read -r mode level < "$state"
        remote settings put system screen_brightness "$level"
        remote settings put system screen_brightness_mode "$mode"
        rm "$state"
    fi
    ;;
*) exit 2 ;;
esac
