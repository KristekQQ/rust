# Generic scene observer — native Quest to Rust/WASM

## Neon Arena scores on the station

Set `OBSERVER_SCORE_FILE="$HOME/Movies/Neon Arena/Skore.csv"` in the receiver environment before starting the native server. Use one receiver per file, outside the served tree. The first live finished state of each Neon round appends the station's local date, time, final points (including zero), an empty initials field and round ID to a semicolon-separated UTF-8 CSV. When Neon offers the Top 10 keyboard, a new confirmed entry (1–3 uppercase letters) fills that same row without changing its timestamp. Confirm with OK, or press A with nonempty initials to save and start another round (Neon 0.13.104+). The receiver must see the pending keyboard and confirmation. Unconfirmed or nonqualifying results stay blank. Older four-column logs are upgraded on open. Browser tabs, video and leaderboard entry are optional. A saved snapshot is never logged. If the receiver misses every finished frame before the next start it cannot recover that score. The current native protocol uses the publisher PID, connection counter and round audio epoch to recognize reconnects.

Run `node tools/scene-observer/scoreboard/server.mjs` to open a separate read-only score service at `http://127.0.0.1:8897/` on the Mac. It reads `~/Movies/Neon Arena/Skore.csv` by default. Override with the receiver's `OBSERVER_SCORE_FILE` or change the listener with `SCOREBOARD_PORT`. The visible scoreboard checks every two seconds for changes, including confirmed initials. The green status refers to CSV access, independent of headset connectivity. Keep this listener on loopback.

## Mixed reality with an iPhone

Start the [HTTPS phone service](iphone-camera/README.md) and a native Quest receiver from this checkout. The receiver needs the matching WASM package, connected game publisher and calibration feed described below. Keep its private HTTP API on loopback. Supply the actual receiver port and the Mac's current IPv4 address. For example, with the receiver on port 8891:

```sh
node tools/scene-observer/lan-viewer.mjs --host "$LAN_IP" --port 8892 \
  --upstream http://127.0.0.1:8891 \
  --iphone-station "$HOME/.local/share/neon/iphone-station" \
  --recording-dir "$HOME/Movies/Neon Arena"
```

Open the printed **/observer** link and pair. Use the same LAN address on the station Mac for **Kalibrace iPhonu**. The iPhone needs its own calibration directory. Reuse an existing one only for the same physical station. Keep the directory, recordings, TLS keys and pairing data outside the served root. The optional **--iphone-port** selects the loopback feed (default 19006). Omit **--iphone-station** for the standard LAN observer. Use the HTTP viewer only on a trusted LAN.

The dashboard opens the mobile view after calibration. A paired spectator can see the game and segmented person. Only a paired browser connecting from the station address can change the camera fit, request unmasked video or controller stills, or write a round. Leave the room layer at zero during play. Capturing the floor or controller stills temporarily requests the full camera image. Use **--scene-offset-ms** for the default mapping from camera time to scene time (−200 to 200). An explicit profile value wins. The iPhone fallback of −80 ms comes from one station's recorded swings. Measure again on other setups.

Recording is optional and requires **--recording-dir**, `ffmpeg` and `ffprobe` on PATH. On the station, select the calibrated view and enable **Osoba**. Click **Nahrát příští kolo** and wait for the test encode to finish before starting the game. Keep this tab visible. The final MP4 contains the composited renderer canvas and game audio. DOM controls, alignment video and microphone audio are excluded. Check the warning after a camera dropout or timeout. The short test encode is discarded.

## Calibrate a physical camera

Start the local receiver with `OBSERVER_CALIBRATION_ADB` set to the absolute adb executable and `ANDROID_SERIAL` set to the headset transport. Set `ANDROID_ADB_SERVER_PORT` when using a nondefault adb server. Open the dashboard’s **Kalibrace** link on the same Mac as the Canon MJPEG input (`http://127.0.0.1:8898/live`). Each game can publish the same revisioned `NEON_CAL` world-space samples. The camera fit and viewer projection operate independently of Neon geometry.

Hold right B for 1.2 seconds until the controller vibrates. The diagnostics panel opens automatically. A short B press toggles the panel. Release B, then aim the right controller at the same physical landmark at each corner (for example, the intersection of the tape centrelines) and press the trigger to save the floor intersection. Corners 1–2 are the forward edge. Continue around the perimeter. The four-corner mean centres the arena and the outward edge normal sets forward. Saved marks stay in the XR floor reference. The optional elevated check uses an 8 cm grip-space −Z tip. Click the same four physical points in the camera image. The points can form an irregular convex quadrilateral. Keep the camera and its zoom fixed.

For mobile/controller registration, use the saved floor and its four marked points in the mobile image. Hold right B in the aligned arena to enter the guided passthrough test. Touch each numbered target with the tracked right grip, pause and press the trigger. Keep the phone fixed and the handle visible. New runs guide you through eight targets, ending with a forward reach. Open the mobile controller calibration panel after confirming all targets and click the same grip centre in each captured still. The last sample is held out to check the fit from the floor and earlier samples. Existing five-target runs use the same flow. The receiver pairs Quest and phone capture timestamps. Retake the controller series if a still is missing. The camera is overwritten only after its independent check passes.

For hand-height registration, keep the same physical phone position. In camera calibration, enter the measured height of a visible mark on a vertical rod. Use the delayed still to click that mark above corners 1, 3 and 2, in that order. The first two elevated positions refine the camera together with the four floor points. The mark above corner 2 is held out to test the result. A failed spatial fit leaves the active calibration untouched. The pose in the current Quest tracking space must also be aligned before comparing the sword grip.

The fit assumes centered square pixels and a planar floor. Measure the horizontal field of view if automatic fitting reports ambiguity. To check height independently, sample and click a fifth point above the floor within 30 seconds. Save, select **Canon** in the dashboard, and use the video overlay to check registration. Repeat the camera fit after moving or zooming the Canon. The headset stores the completed floor in app-private storage. When alignment is required, right B starts four corners (front left, front right, back right, back left). To realign the saved floor instead, hold the left trigger before holding right B, then point to the original corners 1 and 2. Once aligned, right B starts the hand targets and left trigger plus right B starts a new four-corner measurement. Camera clicks and the saved pose are local to this browser and origin. Disconnecting or recentering preserves them.

On the capture Mac, the **Osoba** layer uses a transparent PNG feed on loopback port 8899. The calibrated view starts with the person visible and raw Canon video at zero opacity. With a calibrated camera and a current headset pose, the observer draws the person against the scene depth using an upright plane through the tracked head. Opaque geometry can cross that plane partway along a blade. The RGB camera provides a silhouette; individual arms and hands have no measured depth. On tracking loss the cutout stays in front. The raw Canon slider is an independent alignment aid; set it to zero to see the composited game view. The camera service supplies the newest completed matte via `/frame?after=<sequence>` and keeps `/person` available for compatible viewers.

To rebuild with macOS developer tools from the repository root:

```sh
mkdir -p output/camera-debug
clang -fobjc-arc -dynamiclib tools/scene-observer/person-alpha/vision.m -framework Vision -framework Foundation -framework CoreVideo -install_name @rpath/libcanonvision.dylib -o output/camera-debug/libcanonvision.dylib
CANON_VISION_DIR="$PWD/output/camera-debug" cargo build --release --manifest-path tools/scene-observer/person-alpha/Cargo.toml --target-dir output/camera-debug/alpha-build
cp output/camera-debug/alpha-build/release/observer-person-alpha output/camera-debug/person-alpha
python3 tools/scene-observer/person-feed.py
```


## Short LAN addresses

The viewer gateway provides `/observer` and `/stream`, with a shared landing
page at `/`. Type the four-digit pairing code shown by the gateway once in each
browser. The code is valid for 15 minutes after gateway startup; restarting the
gateway issues a fresh code without revoking remembered viewers. A persistent
HttpOnly cookie remembers viewer access for 30 days; no long token
needs to be typed into the address bar. Clearing cookies, changing the gateway
hostname/IP or expiration requires pairing again. The gateway remains viewer-only.

For an explicitly trusted LAN, `--pair-code-file /absolute/private/pair-code.txt`
selects a permanent four-digit code instead. The file is created mode0600 if absent;
its code survives gateway restarts and has no expiration. Attempt limits remain,
but a permanent four-digit code offers less guessing resistance than temporary
pairing. Keep the high-entropy auth file as well to preserve remembered browsers.

Run the existing receiver first, then start the gateway with private local files:

```sh
node tools/scene-observer/lan-viewer.mjs --host YOUR_MAC_IPV4 --port 8894 \
  --upstream http://127.0.0.1:8891 \
  --auth-file /absolute/private/viewer-auth.key \
  --stream-config /absolute/private/stream.json
```

The auth file contains the private 64-hex session secret and preserves remembered
browser access across gateway restarts.
The stream configuration is `{"url":"http://127.0.0.1:8088/?token=CURRENT_STREAM_TOKEN"}`.
Keep these files outside tracked source and readable only by the owner. Forward
port 8088 through the current Wi-Fi ADB connection. Update the private stream file
after a new capture session; it is reread for new requests without changing the
short browser addresses or restarting the gateway. Android screen-sharing consent
is still required when starting a new Quest Stream capture session.

Only stream transport runs through the gateway. It does not change Neon rendering,
reinstall the headset applications or request new capture consent for an existing
session. Legacy token links remain supported for compatibility.

The native path now mirrors the engine's supported render publication rather than authoring placeholder swords in JavaScript. A shared model/variant has a stable resource ID; scene objects retain their IDs and exact transforms/model matrices. Cutting removes the source object and introduces the real detached triangle meshes; later removal clears them. The optional game state includes flying object IDs and fragment/cut counts. Rendering does not require a fruit-name switch or duplicate physics/gameplay in the viewer.

## Run

The observer selects `engine.setCameraHandedness('right')` so native/OpenXR world
poses and text have the same left/right orientation on desktop. Other desktop
examples retain the existing left-handed default. The option changes built-in
camera projection and horizontal input in Rust; source objects, wire matrices,
native XR views and imported glTF cameras are unchanged.

```sh
node tools/scene-observer/server.mjs
```

Open `http://127.0.0.1:8791/tools/scene-observer/?source=native`. The native application needs a private `files/neon-observer.json` with `host` (Mac LAN IPv4), `port:8792`, and the receiver's per-session `token`. Optional `scenePort` defaults to `port+1`. Tokens are available only via the loopback `/api/native` endpoint; do not commit tokens/config backups or share the endpoint outside the local machine. The HTTP UI binds loopback, while authenticated UDP8792 and TCP8793 receive from the LAN. HTTP itself is not encrypted.

`connect-quest.py` backs up the installed APK, score/settings/config, installs the selected matching-signature APK, writes the private receiver configuration and starts Neon. Supply `--adb-port`, `--serial`, `--host`, `--apk`, and a new empty `--out`. Read the device's current IP; do not assume a historical endpoint. Installing a build restarts the app; preserve the signing key (`NEON_SIGNING_KEY` when building). The connector checks that diagnostic replay is absent. It does not change Quest Stream or the proximity helper. Existing `tools/quest-stream/keep-awake.py --keep-app cz.kristek.neon.nativevr --follow-app` can keep this development session awake; Guardian/tracking dialogs still need the wearer to complete them.

## Data and ownership

- The existing UDP NPO1 path carries head/grip poses plus clock calibration.
- Generic NSC1 TCP ingress authenticates with `NSC1`+16 token bytes. Each frame is u32LE JSON length, u32LE NWR length, JSON metadata, NWR bytes; one byte `1` ACK follows successful ordered ingest. One authenticated publisher; absolute authentication deadline; receive/cache caps.
- Native opt-in simulation captures an additional complete render publication at most20Hz, sharing immutable geometry. A low-priority worker serializes NWRv4 and owns networking. No observer networking/serialization runs on the XR thread. This extra capture has not been benchmarked as negligible.
- Geometry is sent when new/changed. Current NWR carries full live object state each frame; it is not yet a changed-matrices-only protocol. One native frame is in flight. Newer complete snapshots can replace a pending native snapshot without losing cut geometry; the serializer compares against the last acknowledged publication.
- The relay ingests every native delta in order, retains bounded live assets and emits per-browser coherent snapshots. A slow browser cannot hold up native ingest. Reload/late second viewers receive required current assets before transforms. Native reconnect resets its asset cache and starts a new session.
- The browser uses a matching Rust/WASM decoder. Generic mode creates no local objects in the authoritative ID namespace; this avoids ID collisions. It renders source equipment instead of locally reconstructed swords. The head pose remains metadata; the old pose-only helmet overlay is not injected into the generic scene.

Supported wire content includes primitive objects, triangle meshes, shared variants, panels, numeric/mesh-font tags, lights, transforms/material state and cut meshes. Static glTF assets/poses still require identical preloading; this work does not claim arbitrary glTF/skinning/texture replication. It is reusable within the engine's publication schema, not a universal protocol for unrelated applications.

## Verification

```sh
cargo run --manifest-path native/neon/Cargo.toml --locked --bin observer-scene-fixture --target-dir output/observer-content-test-target -- tests/fixtures/native-scene
node --test tests/scene-observer-transport.test.mjs tests/scene-observer-native.test.mjs tests/scene-observer-scene.test.mjs
VERIFY_WASM_PROFILE=release node scripts/test-browser.mjs --page scene-observer-scene --backend all --capture
```

The fixture is produced by actual Rust shared-mesh cutting, not fabricated JS geometry. Tests cover initial shared asset, two detached cut halves, removal, browser coalescing, late subscriber bootstrap and an unauthenticated peer not claiming publisher ownership. The browser case applies the actual NWRv4 bytes and checks rendered pixels on WebGPU and WebGL. Rust wire tests also cover borrowed-publication equivalence and skipped snapshots. These are distinct from physical Quest/player acceptance and do not measure streaming latency, FPS impact, thermal cost or endurance.

## Delay handling and binary deltas (2026-11-10)

NDP1 is an exact transport envelope around native NWR bytes and negotiated browser packets (`encoding=ndp1`). Full frames establish a numbered base; later frames patch coalesced changed64-byte blocks only when smaller. Source and browser packet sequences remain ordered, with a full fallback for poorly matching data. This reduces unchanged transport bytes; it is not semantic matrix interpolation or a new scene schema. Bases reset on new connections. Native ACK advances the base; malformed sequence/ranges/caps are rejected.

The viewer retains the last rendered scene during brief delays and pauses. It labels delay after250ms and pause after1500ms instead of covering the whole scene at200ms. Initial loading and actual errors remain explicit. Same-session generic reconnect keeps the GPU engine and rebases per-peer publication numbering; a real new source session reinitializes. An authenticated but idle TCP source is retained with TCPkeepalive rather than forcing a5-second scene reconnect. Unauthenticated peers still have an absolute deadline.

A local receiver may start with `OBSERVER_SNAPSHOT=/absolute/path/to/snapshot.packet` to display a previously received coherent scene while the Quest is offline. Its old timestamp must remain unchanged, so the UI labels it paused. The snapshot is replaced when the real source reconnects; it is never presented as live tracking. The snapshot can contain score/state data; keep it in ignored local output.

Additional checks: `node --test tests/scene-observer-byte-delta.test.mjs tests/scene-observer-scene.test.mjs` and the maintained `scene-observer-delivery` browser case cover exact byte roundtrips, malformed/base rejection, pause/no-cover and same-session recovery on both backends. Native byte-delta unit tests passed5/5. Updated APK is built locally; actual new-APK hardware throughput/latency must be measured after the Quest reconnects.

## Rust mirror interpolation

`engine.setSceneInterpolation({durationMs:60,maxDistance:2})` enables presentation-only smoothing; duration0 disables it. The observer enables it by default and adapts the interval to the median source cadence (30–250ms, with pause rejection and hysteresis). At4Hz it uses250ms; ordinary20Hz delivery retains60ms. The engine keeps source world matrices authoritative and interpolates displayed translation/scale and quaternion rotation toward each new target. It does not extrapolate after the target, run remote gameplay locally, or synthesize missing cuts. Removal, ordinary spawns, geometry replacement, teleports, invalid/sheared transforms snap. Explicit cut-child spawn metadata can instead seed a new child from its removed parent's displayed world pose multiplied by the immutable child birth-relative transform (including recentered physics pivots), so the child immediately moves toward its received pose during its first update interval. NWRv4 carries source-authored cut child/parent lineage through the native relay and recordings. The normal viewer applies it automatically; no proximity guesses or fruit-specific setup are used. Legacy v1–v3 packets remain readable and snap ordinary new IDs. Only active changed IDs are visited each render frame. Source material/fade values remain current, and normals/bounds/revisions follow the displayed pose.

This is smoothing toward the latest received pose over a configured duration, not a claim of60 source packets/s or zero extra visual latency. The UI reports the age of the received state. Smoothing adds presentation lag; tune duration against update cadence and jitter. It does not improve the headset's own render FPS, and no physical-device latency/FPS claim is made while the Quest is disconnected.

Acceptance: seven focused Rust interpolation tests and twelve wire tests pass. The maintained `scene-observer-interpolation` case uses an actual Rust motion publication: verifies an intermediate rendered pose, further motion without a second packet, settling, and immediate real cut/removal. `scene-observer-delivery` verifies no full-frame cover on delay/pause and same-session reconnect without recreating the GPU engine. All three observer browser cases pass on WebGPU and WebGL. Viewer smoothing runs in WASM. Automatic native cut provenance requires the updated NWRv4 Arena APK; installation and physical-device acceptance are recorded separately.

## Visible4Hz network test

Open `/tools/scene-observer/network-demo.html` on the same local receiver. This is explicitly a simulated source, independent of the physical Quest and native ingress. Both iframe runtimes receive identical coherent NWR packets, default4Hz plus150ms delay. Left disables interpolation; right uses the same Rust interpolation as the real viewer, with duration matching the selected packet interval. Controls allow4/8/12/20Hz, delay, jitter, interpolation toggle and a2-second delivery stall. The last state remains visible; recovery coalesces pending updates while ingesting all required source deltas.

`native/neon/src/bin/observer-network-demo.rs` generates the deterministic36-second60Hz source recording in `tools/scene-observer/fixtures/network-demo/`. Five staggered ballistic fruit throws and two independently swinging swords use reproducible irregular timings, directions and pauses. The source embeds child/parent identity mappings in each NWRv4 snapshot; no geometry or motion is reconstructed in JavaScript. Four fruit streams are sliced by the real Rust CPU cutter near the apex: the source object is removed, two capped flesh-colored meshes are published, separate/spin, then expire before a new throw. The visible sword sweep is scheduled to the authored cut time (not headset tracking). Rust authors model geometry and poses; the browser changes only delivery timing and forwards snapshots. The test does not claim that the real Quest connection has that latency or throughput. Hidden tabs pause this local demonstration timeline.

Checks: `node --test tests/scene-observer-network-demo.test.mjs` validates timing/order/stall/queue caps; the maintained `scene-observer-network-demo` browser case verifies actual foreground pixels, a visible raw-versus-smooth difference at4Hz+150ms, and coherent recovery after a2-second stall on WebGPU and WebGL.

## WebSocket receive/render isolation

The browser ingests each ordered wire delta into a bounded `WireCache` before
acknowledging it. RAF consumes a coalesced latest publication with all still-live
assets; skipping a render must not skip asset ingestion. ACK is no longer coupled
to GPU application, audio, or a background-throttled animation callback. This
retains one message in flight per viewer rather than creating an unbounded queue.

Generic scene reconnects reuse the GPU engine. For Neon, a new PID or a reset
connection counter in a changed session invalidates GPU assets because an APK
restart can assign old mesh IDs to new geometry. Each new transport resets asset
knowledge and rebases consecutive wire sequence plus render/static/shadow counters.
The first replacement snapshot disables interpolation so reused IDs cannot blend
from the old source. Pose-only and replay mode transitions keep their separate
initialization path. A two-second clock heartbeat reconnects after over six seconds
without a response/data; decode/apply errors explicitly recover instead of leaving
an unacknowledged frame stuck. This cannot prevent browser main-thread suspension,
and native-source stalls and actual network latency still need device measurement.

Checks: `node --test tests/scene-observer-inbox.test.mjs` and the maintained
`scene-observer-delivery` browser case, including a20-second presentation pause,
cut/removal coalescing, new-session cache invalidation and silent-socket recovery.

Native WebSocket packets reserve JSON metadata capacity in512-byte buckets,
nonshrinking per viewer/session (max65536bytes). ASCII-space padding remains
valid JSON for legacy decoders. This avoids shifting the following binary wire
on every metadata length change, preserving NDP1 fixed-offset patch compression.
Initial snapshots and bucket growth can still require larger packets. A live
149-frame same-input comparison reduced encoded bytes72.44%; this is bandwidth
evidence, not proof of fixing all network stalls or end-to-end latency.

### Compressed cut bursts

The native scene receiver accepts optional `NZP1` envelopes: four magic bytes, a little-endian u32 decoded NDP1 length, then a standard zlib stream. It validates the decoded bound, checksum, exact length, NDP1 magic and absence of trailing compressed data before ordinary delta/scene validation. Legacy NDP1 remains supported. Deploy this receiver before an APK that sends NZP1; older receivers do not understand the wrapper.

The LAN viewer negotiates WebSocket permessage-deflate, level1 and no context takeover, for messages above4KiB. This preserves exact geometry and the existing ACK/coalescing flow. Browser throughput reports message bytes after WebSocket decompression, not on-air Wi-Fi bytes. Geometry reconstruction from cut recipes remains a separate proposed protocol change.

### Buffered source-timestamp playback

The live generic-scene viewer uses Rust-owned `setScenePlayback({delayMs:50,maxExtrapolationMs:80,maxDistance:2})` and `enqueueScenePublication(bytes,sourceTime)`. It retains ordered decoded snapshots and samples a continuously advancing presentation timeline. Persistent transforms use guarded Hermite position interpolation and quaternion SLERP; packet arrival does not restart motion from the currently displayed pose. Cuts, spawns, removals and material changes commit at the source timestamp. New fragments need their own motion samples; persistent cut lineage is not a repeated topology change.

The 50 ms playback buffer trades display latency for resilience to uneven delivery. Only eligible dynamic fruit/fragments extrapolate, for at most80ms. Swords hold rather than inventing hand motion. A short starvation recovery applies one shared bounded80ms pose-error correction; ordinary arrivals do not restart it. Recovery clock speed is bounded0.9–1.1, with a60ms deadband. Source gaps over1s explicitly rebuffer and increment a diagnostic counter. This cannot hide arbitrary outages or initial GPU asset upload stalls.

`sourceSampledAt` carries the original native source clock for playback; normalized `sampledAt` remains the wall-clock age/uncertainty measurement. Relay clock recalibration must not reorder the presentation timeline. A real source-clock reversal is rejected and causes a fresh session; no fabricated timestamps. Metadata, score and audio follow committed presentation sequence. Audio still requires a browser gesture.

Transport delta caches still ingest before ACK. The viewer inbox and Rust queue each have128-frame/32MiB bounds. Overflow rejects explicitly and reconnects for a full snapshot; no required geometry delta is silently dropped. Reconnection reuses the renderer, resets the playback timeline and rebases sequences from the last actually committed snapshot, not the last enqueued snapshot. Parsed asset deltas are retained until their ordered boundary. This changes browser playback, not native gameplay or transmitted object frequency.

The `Záře` toggle affects only the observer's glow pass. Use it during irregular hand movement to distinguish the halo from the bright physical blade geometry and motion trails. It is diagnostic isolation, not evidence that the reported detached-edge artifact has been fixed.

Legacy `setSceneInterpolation` and `setScenePrediction` remain opt-in engine APIs for existing callers; the live generic observer no longer uses their chase-latest mode. The recorded replay path retains its existing behavior. Browser scenarios: `scene-observer-playback`, `scene-observer-delivery`, `scene-observer-interpolation`, and `observer-sword-glow`. Native timeline tests use filter `playback_`; inbox/relay tests include clock recalibration and ordered topology retention. Evidence for this implementation lives in `output/playback/`; worn Quest acceptance is separate.

Design references: [Gaffer snapshot interpolation](https://gafferongames.com/post/snapshot_interpolation/) and [Mirror's snapshot timeline](https://github.com/MirrorNetworking/Mirror/blob/master/Assets/Mirror/Core/SnapshotInterpolation/SnapshotInterpolation.cs). The implementation is local Rust code, not a dependency on those projects.
