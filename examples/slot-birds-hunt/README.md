# Slot Birds Hunt

The Quest app is in `native/bird-hunt`. Build it with
`bash native/bird-hunt/build-apk.sh`. The app uses the shared RIM host and
the feather atlas in `native/neon/assets`. A round lasts 60 seconds and
starts with the right A button. Calibration belongs to the physical room.

## Browser preview

Run `sh examples/slot-birds-hunt/flight/build.sh`, then use the repository's
local development server and open `/examples/slot-birds-hunt/`.
Rebuild the preview WASM after changing the shared round or bird catalog.
The live observer reads state from the headset and does not use this WASM.

## Observer

Use the repository root with a built engine in `pkg/`. With the app installed,
pair the Quest before launching it. Repeat pairing after ADB reconnects.

```sh
python3 tools/arena-observer/connect-quest.py "$ANDROID_SERIAL"
node tools/arena-observer/server.mjs . output/arena-observer-config.json 18865
```

For mixed reality, use the [iPhone station](../../tools/scene-observer/README.md)
and launch `bash tools/arena-observer/start-iphone.sh` in place of the Node
command. Export `ANDROID_SERIAL` and `IPHONE_PROFILE` (the private mobile.json
path) in that shell. Keep the profile and pairing token outside the served assets.
Open `http://127.0.0.1:18865/`. Only the local operator can arm recording.
Each click arms one round. The camera must be synchronized during countdown.
Recordings go to `~/Movies/Slot Birds/`.
