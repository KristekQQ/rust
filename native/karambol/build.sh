#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"
sdk="${ANDROID_SDK_ROOT:-$HOME/Library/Android/sdk}"
bt="$sdk/build-tools/35.0.0"
ndk="${ANDROID_NDK_HOME:-$sdk/ndk/27.2.12479018}"
export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="$ndk/toolchains/llvm/prebuilt/darwin-x86_64/bin/aarch64-linux-android29-clang"
export CARGO_TARGET_AARCH64_LINUX_ANDROID_RUSTFLAGS="-C link-arg=-Wl,-z,max-page-size=16384"
export JAVA_HOME="${JAVA_HOME:-/opt/homebrew/opt/openjdk/libexec/openjdk.jdk/Contents/Home}"
export PATH="$JAVA_HOME/bin:$PATH"
out=../../output/karambol
mkdir -p "$out"
loader="$out/openxr_loader_for_android-1.1.40.aar"
if [[ ! -f "$loader" ]]; then
    curl -fL --retry 2 -o "$loader" https://repo.maven.apache.org/maven2/org/khronos/openxr/openxr_loader_for_android/1.1.40/openxr_loader_for_android-1.1.40.aar
fi
cargo build --locked --release --target aarch64-linux-android --lib -j 3
stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT
"$bt/aapt2" compile --dir android/res -o "$stage/res.zip"
"$bt/aapt2" link -o "$stage/base.apk" --manifest android/AndroidManifest.xml -I "$sdk/platforms/android-35/android.jar" --min-sdk-version 29 --target-sdk-version 35 "$stage/res.zip"
python3 - "$stage/base.apk" "$loader" <<'PY'
from pathlib import Path
import zipfile,sys,hashlib
loader=Path(sys.argv[2])
assert hashlib.sha256(loader.read_bytes()).hexdigest()=='cccad35e6e6fb4a324f376a8628e24a872ea8a3acf10a446128a0fb7d3ea964d'
with zipfile.ZipFile(sys.argv[1],'a') as apk, zipfile.ZipFile(loader) as aar:
    apk.write('target/aarch64-linux-android/release/libkristek_karambol.so','lib/arm64-v8a/libkristek_karambol.so')
    apk.writestr('lib/arm64-v8a/libopenxr_loader.so',aar.read('prefab/modules/openxr_loader/libs/android.arm64-v8a/libopenxr_loader.so'))
    apk.writestr('assets/licenses/openxr-loader.txt',aar.read('META-INF/LICENSE'))
PY
"$bt/zipalign" -f -P 16 4 "$stage/base.apk" "$stage/aligned.apk"
key="$out/debug.keystore"
if [[ ! -f "$key" ]]; then
    keytool -genkeypair -keystore "$key" -storepass android -keypass android -alias androiddebugkey -keyalg RSA -keysize 2048 -validity 10000 -dname 'CN=Karambol Local Debug,O=Kristek,C=CZ'
fi
apk="$out/Karambol-VR.apk"
"$bt/apksigner" sign --ks "$key" --ks-pass pass:android --out "$apk" "$stage/aligned.apk"
"$bt/apksigner" verify --verbose "$apk"
"$bt/zipalign" -c -P 16 4 "$apk"
shasum -a 256 "$apk"
