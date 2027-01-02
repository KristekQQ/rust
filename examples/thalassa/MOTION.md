# Thalassa infantry motion

The data used in this project was obtained from mocap.cs.cmu.edu. The database was created with funding from NSF EIA-0196217.

The two in-place cycles are derived from [Carnegie Mellon Motion Capture Database](https://mocap.cs.cmu.edu/) subject 02, sampled at 120 Hz. Walk uses 02_01 frames 70–201 and Run uses 02_03 frames 8–102 (zero-based, including the next contact). The extraction blends the boundary across six source frames on each side. The original skeleton and recordings are not part of this example.

Run `node examples/thalassa/gear.mjs` from the repository root to rebuild the GLBs using the processed directions and offsets in `motion.json`. Both detail levels use the same clips. Playback is driven by actual travelled metres in `src/rim_pose.rs`. Retargeting adapts the knees and feet to the armour, places the blade on the shoulder in the default pose and keeps the two-handed axe in its grip. The source recordings cover locomotion only. Pivots, guarding and strikes are procedural.

To regenerate the intermediate tracks from the original CMU files, run the following from the repository root.

```sh
mkdir -p output/mocap
for file in 02.asf 02_01.amc 02_03.amc
do
    curl -fL "https://mocap.cs.cmu.edu/subjects/02/$file" -o "output/mocap/$file"
done
shasum -a 256 output/mocap/*
node examples/thalassa/mocap.mjs output/mocap
node examples/thalassa/gear.mjs
```

Source SHA-256 digests

```
c9f5ff45b4437b279f58b95dacf017afd3135373096274df69436a9354d796cf  output/mocap/02.asf
1503c481f4726e640c77888f0c841dd3be0694684bcd32296cf53685c6fc1492  output/mocap/02_01.amc
07df256876f0941ea464083162503790a05ffa021fd6d6d5b2c22ac98127762a  output/mocap/02_03.amc
```
