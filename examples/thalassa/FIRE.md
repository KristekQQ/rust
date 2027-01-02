# Flames in braziers, cauldrons and vents

The 96 tiles of `flare.png` are adapted from [Fire.ogv by Cary Bass](https://commons.wikimedia.org/wiki/File:Fire.ogv), released into the public domain by its author. The offline import crops the original footage, motion-interpolates at 48 fps with FFmpeg, keys the flames and blends the loop boundary over eight frames. Playback at 36 fps keeps the 2⅔-second cycle at three quarters of real speed. The 96 frame tracks share a skeleton with seven pairs of glow tracks, sixteen spark tracks and one fixed root (127 joints total).

The checked-in texture is sufficient for playback and the normal scene bake. To regenerate from the original recording with FFmpeg on PATH, run from the project root (replace the local source path as appropriate).

```sh
node examples/thalassa/flame-atlas.mjs /path/to/Fire.ogv
node examples/thalassa/bake.mjs
```

The importer verifies the source digest. The game loads neither video nor audio from the recording. The GLB uses stepped translation tracks shared by all fires. Each frame has one track. Inactive sheets collapse to a line at the base, so they still cost vertex work but cover no pixels.
