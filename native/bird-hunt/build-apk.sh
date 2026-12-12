#!/usr/bin/env bash
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
repo="$(cd "$here/../.." && pwd)"
sdk="${ANDROID_SDK_ROOT:-$HOME/Library/Android/sdk}"
ndk="${ANDROID_NDK_HOME:-$sdk/ndk/27.2.12479018}"
tools="$sdk/build-tools/35.0.0"
export JAVA_HOME="${JAVA_HOME:-/opt/homebrew/opt/openjdk/libexec/openjdk.jdk/Contents/Home}"
export PATH="$JAVA_HOME/bin:$PATH"
export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="$ndk/toolchains/llvm/prebuilt/darwin-x86_64/bin/aarch64-linux-android29-clang"
export CARGO_TARGET_AARCH64_LINUX_ANDROID_RUSTFLAGS="-C link-arg=-Wl,-z,max-page-size=16384"
target="${CARGO_TARGET_DIR:-$repo/output/bird-hunt-target}"
out="${BIRD_HUNT_APK_OUT:-$repo/output/bird-hunt-apk}"
mkdir -p "$out/cache"
loader="$out/cache/openxr_loader_for_android-1.1.40.aar"
if [[ ! -f "$loader" ]]; then
    curl -fL --retry 2 -o "$loader" https://repo.maven.apache.org/maven2/org/khronos/openxr/openxr_loader_for_android/1.1.40/openxr_loader_for_android-1.1.40.aar
fi
printf '%s  %s\n' cccad35e6e6fb4a324f376a8628e24a872ea8a3acf10a446128a0fb7d3ea964d "$loader" | shasum -a 256 -c -
cargo build --manifest-path "$here/Cargo.toml" --locked --target-dir "$target" --target aarch64-linux-android --release --lib -j 3
stage="$(mktemp -d "${TMPDIR:-/tmp}/bird-hunt-apk.XXXXXX")"
trap 'rm -r "$stage"' EXIT
"$tools/aapt2" compile --dir "$here/android/res" -o "$stage/res.zip"
"$tools/aapt2" link -o "$stage/unsigned.apk" --manifest "$here/android/AndroidManifest.xml" -I "$sdk/platforms/android-35/android.jar" --min-sdk-version 29 --target-sdk-version 35 "$stage/res.zip"
python3 "$here/package_assets.py" "$here/assets" "$target" "$loader" "$stage/unsigned.apk"
"$tools/zipalign" -P 16 -f 4 "$stage/unsigned.apk" "$stage/aligned.apk"
key="$out/debug.keystore"
if [[ ! -f "$key" ]]; then
    keytool -genkeypair -keystore "$key" -storepass android -keypass android -alias androiddebugkey -keyalg RSA -keysize 2048 -validity 10000 -dname 'CN=Slot Birds: Na lovu Local Debug'
fi
"$tools/apksigner" sign --ks "$key" --ks-pass pass:android --ks-key-alias androiddebugkey --out "$stage/bird-hunt.apk" "$stage/aligned.apk"
"$tools/apksigner" verify "$stage/bird-hunt.apk"
"$tools/zipalign" -c -P 16 4 "$stage/bird-hunt.apk"
mv "$stage/bird-hunt.apk" "$out/bird-hunt.apk"
shasum -a 256 "$out/bird-hunt.apk"
