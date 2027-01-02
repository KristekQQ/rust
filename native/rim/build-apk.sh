#!/usr/bin/env bash
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
repo="$(cd "$here/../.." && pwd)"
sdk="${ANDROID_SDK_ROOT:-$HOME/Library/Android/sdk}"
ndk="${ANDROID_NDK_HOME:-$sdk/ndk/27.2.12479018}"
buildtools="$sdk/build-tools/35.0.0"
export JAVA_HOME="${JAVA_HOME:-/opt/homebrew/opt/openjdk/libexec/openjdk.jdk/Contents/Home}"
export PATH="$JAVA_HOME/bin:$PATH"
export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="$ndk/toolchains/llvm/prebuilt/darwin-x86_64/bin/aarch64-linux-android29-clang"
export CARGO_TARGET_AARCH64_LINUX_ANDROID_RUSTFLAGS="-C link-arg=-Wl,-z,max-page-size=16384"
scene="${1:-rim}"
assets="$scene"
features=()
case "$scene" in
  rim) manifest="$here/android/AndroidManifest.xml" ;;
  thalassa) manifest="$here/ThalassaManifest.xml"; features=(--features thalassa) ;;
  thalassa-training|thalassa-belfry)
    if [[ "$scene" == thalassa-belfry ]]; then manifest="$here/ThalassaBelfryManifest.xml"
    else manifest="$here/ThalassaTrainingManifest.xml"; fi
    features=(--features "$scene")
    assets=thalassa
    ;;
  thalassa-amber)
    manifest="$here/ThalassaAmberManifest.xml"
    features=(--features "$scene")
    assets=thalassa
    ;;
  thalassa-porcelain-city)
    manifest="$here/ThalassaPorcelainCityManifest.xml"
    features=(--features "$scene")
    assets=thalassa
    ;;
  thalassa-porcelain|thalassa-mukade)
    if [[ "$scene" == thalassa-mukade ]]; then manifest="$here/ThalassaMukadeManifest.xml"
    else manifest="$here/ThalassaPorcelainManifest.xml"; fi
    features=(--features "$scene")
    assets=thalassa
    ;;
  *) echo "Usage: $0 [rim|thalassa|thalassa-training|thalassa-belfry|thalassa-porcelain|thalassa-porcelain-city|thalassa-mukade|thalassa-amber]" >&2; exit 2 ;;
esac
out="$repo/output/native-$scene-apk"
mkdir -p "$out/cache"
staging="$out/staging"
if [[ "$scene" == thalassa-* ]]; then
  staging="$(mktemp -d "$out/staging.XXXXXX")"
  trap 'rm -rf -- "$staging"' EXIT
fi
mkdir -p "$staging/lib/arm64-v8a" "$staging/assets/$assets" "$staging/assets/licenses"
loader="$out/cache/openxr_loader_for_android-1.1.40.aar"
if [[ ! -f "$loader" ]]; then
  curl -fL --retry 2 -o "$loader" https://repo.maven.apache.org/maven2/org/khronos/openxr/openxr_loader_for_android/1.1.40/openxr_loader_for_android-1.1.40.aar
fi
printf '%s  %s\n' cccad35e6e6fb4a324f376a8628e24a872ea8a3acf10a446128a0fb7d3ea964d "$loader" | shasum -a 256 -c -
cargo build --manifest-path "$here/Cargo.toml" --locked --target aarch64-linux-android --release --lib ${features[@]+"${features[@]}"}
cp "$here/target/aarch64-linux-android/release/libkristek_rim_native.so" "$staging/lib/arm64-v8a/"
unzip -p "$loader" prefab/modules/openxr_loader/libs/android.arm64-v8a/libopenxr_loader.so > "$staging/lib/arm64-v8a/libopenxr_loader.so"
unzip -p "$loader" META-INF/LICENSE > "$staging/assets/licenses/openxr-loader.txt"
if [[ "$scene" == thalassa-amber ]]; then
  src="$repo/examples/thalassa"
  court="$repo/examples/thalassa-attacks"
  dest="$staging/assets/thalassa"
  cp "$src"/{blade-left,blade-right,pistol,pulse,seal,shield,tether}.glb "$src/loadouts.json" "$dest/"
  cp "$court"/{cathedral,duel}.json "$court"/cathedral-{apse,apse-rose,transept,transept-rose,pier,gallery,vault,ceiling,water}.glb "$dest/"
  cp "$court"/amber-{queen,guard,nurse,silk,pool}.glb "$dest/"
elif [[ "$scene" == thalassa-porcelain-city ]]; then
  src="$repo/examples/thalassa"
  court="$repo/examples/thalassa-attacks"
  dest="$staging/assets/thalassa"
  cp "$src"/{blade-left,blade-right,pistol,pulse,seal,shield,tether}.glb "$src/loadouts.json" "$dest/"
  cp "$court"/{porcelain,moon-staff,frost,ember,void,gold,jade}.glb "$court"/{duel,attacks,spells,basic,city}.json "$dest/"
  cp "$court"/city-{house-{0,1,2,3,4},streets,skyline}.glb "$court"/city-guilds.png "$dest/"
elif [[ "$scene" == thalassa-porcelain || "$scene" == thalassa-mukade ]]; then
  src="$repo/examples/thalassa"
  court="$repo/examples/thalassa-attacks"
  dest="$staging/assets/thalassa"
  cp "$src"/{blade-left,blade-right,pistol,pulse,seal,shield,tether}.glb "$src/loadouts.json" "$dest/"
  cp "$court"/{stage,stage-sky,frost,ember,void,gold}.glb "$court/duel.json" "$dest/"
  if [[ "$scene" == thalassa-mukade ]]; then
    cp "$court"/{mukade,mukade-tachi,jade}.glb "$court/tachi.json" "$dest/"
    cp "$court"/{city,cathedral}.json "$court"/cathedral*.glb "$dest/"
    cp "$court"/city-{house-{0,1,2,3,4},streets,skyline}.glb "$court"/city-guilds.png "$dest/"
  else
    cp "$court"/{porcelain,court-sword}.glb "$court"/{swords,basic}.json "$dest/"
  fi
elif [[ "$assets" == thalassa ]]; then
  src="$repo/examples/thalassa"
  level=ravine
  if [[ "$scene" == thalassa-belfry ]]; then level=belfry; fi
  dest="$staging/assets/thalassa"
  cp "$src"/{blade-left,blade-right,pistol,pulse,seal,shield,tether,warden}.glb "$dest/"
  cp "$src/$level".{glb,json} "$src"/regalia.png "$dest/"
  if [[ "$level" == ravine ]]; then
    cp "$src"/{embers,fire,sky,skyhand,storm}.glb "$src"/{basalt,damnation,horizon,lava,smoke,charcoal,flare,paving}.png "$dest/"
  else
    cp "$src"/{highlands,arcade}.glb "$src"/{altitude,stratus,limestone}.png "$dest/"
    cp "$src"/city-block-*.glb "$src"/city-masonry.png "$src"/loadouts.json "$dest/"
  fi
  if [[ "$scene" == thalassa ]]; then
    cp "$src"/{hunter,hunter-far,sentry,sentry-far,warden-far,warden-seated}.glb "$dest/"
  fi
else
  cp "$repo/assets/models/rim/"*.glb "$repo/assets/models/rim/layout.json" "$repo/assets/models/rim/collisions.json" "$repo/assets/models/rim/SOURCE.md" "$repo/assets/models/rim/LICENSE-three.txt" "$staging/assets/rim/"
fi
"$buildtools/aapt2" link -o "$out/unsigned.apk" --manifest "$manifest" -I "$sdk/platforms/android-35/android.jar" --min-sdk-version 29 --target-sdk-version 35
python3 - "$out" "$staging" <<'PY'
from pathlib import Path
import sys,zipfile
out, staging = map(Path, sys.argv[1:])
with zipfile.ZipFile(out/'unsigned.apk','a') as apk:
    for path in sorted(staging.rglob('*')):
        if path.is_file(): apk.write(path,path.relative_to(staging),compress_type=zipfile.ZIP_STORED)
PY
"$buildtools/zipalign" -P 16 -f 4 "$out/unsigned.apk" "$out/aligned.apk"
key="$out/debug.keystore"
if [[ ! -f "$key" ]]; then
  keytool -genkeypair -keystore "$key" -storepass android -keypass android -alias androiddebugkey -keyalg RSA -keysize 2048 -validity 10000 -dname 'CN=Rim Local Debug,O=Kristek,C=CZ'
fi
"$buildtools/apksigner" sign --ks "$key" --ks-pass pass:android --ks-key-alias androiddebugkey --out "$out/kristek-${scene}-debug.apk" "$out/aligned.apk"
"$buildtools/apksigner" verify --verbose "$out/kristek-${scene}-debug.apk"
"$buildtools/zipalign" -c -P 16 4 "$out/kristek-${scene}-debug.apk"
shasum -a 256 "$out/kristek-${scene}-debug.apk"
printf 'APK: %s\n' "$out/kristek-${scene}-debug.apk"
