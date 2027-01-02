---
name: frame-pipeline
description: Extend or diagnose this engine's frame graph, transient texture/buffer allocation, postprocessing scheduling and CPU/GPU profiling. Use for resource lifetimes, pass dependencies and submission boundaries; use quest-webgpu-xr for XR API or attachment import support.
---

# Frame pipeline

Read [FRAME_PIPELINE.md](../../../docs/FRAME_PIPELINE.md) for the current source map,
buffer example and verification choices. Keep planning in Rust; the JS SDK queries
diagnostics and selects established effects. This is not an arbitrary WGSL editor.

- One logical handle has one writer. Use separate handles for versions, eyes and
  independently scheduled subresources; no in-place read/write pass is supported.
- Declare every read and write, including uniforms, depth and imported inputs.
  The encoder must follow `compiled.ordered_passes`; the graph does not encode it.
- Only identical transient descriptors with strictly disjoint inclusive lifetimes
  may alias. Persistent/external resources remain caller-owned. Keep allocations
  cached across stable frames; invalidate on descriptor or active-plan changes.
- Preserve the Quest owned per-eye stage and one final stereo presentation submit.
  Shared uniforms cannot be overwritten across batched eyes without separate ranges.
- Profiler is opt-in via `initEngine({profiling:true})`; neon arena uses `?profile=1`.
  Compare FPS with profiling disabled too; never treat sampled timings as free.
- Batch only main → postprocess → overlays within one view; flush before depth
  resolve, HUD, presentation or another eye. Keep shadow/reflection/environment
  submissions immediate because they overwrite shared uniforms. Postprocess
  submission counters advance only after the owning batch is submitted.
- `PostProcessor::render` defers its last draw through frame-local
  `FinalPostprocessDraw`; the renderer encodes it before overlays in the same pass.
  Preserve the no-overlay/no-depth variant and cache pipelines by color + optional
  depth format. WebGPU samples read-only scene depth; GL samples its separate
  packed-depth color target, never the attached depth texture.
- Graph effect names/counts are logical; the final physical GPU timing scope is
  `final.postprocess.overlays` when overlays exist. Keep composition first and
  transparency/rings/glow/helpers in order; do not double-count the final draw.
  Validate same-backend before/after pixels with `postprocess-fusion --capture`
  and actual stereo pass/submission checks with `webxr-webgpu`.
- The final overlay attachment is read-only depth (`depth_ops: None`): every
  overlay pipeline must disable depth writes. Preserve depth for occlusion and
  later XR resolve; adding a depth-writing effect requires revisiting this contract.
- `State::render_to` is shared by wgpu WebGPU and WebGL: its batching changes
  affect both. The 7 → 3 submit observation belongs to the tested WebGPU XR SSR
  path, including its final stereo presentation; do not claim that count for
  WebGL or that shared batching explains the backend FPS gap without measurements.
- Static scenes may cache immutable geometry, bindings, plans and eligible shadow
  or environment results using dependency invalidation. Static objects do not make
  the camera, XR eyes, SSR or final presentation static. Recompute view-dependent
  results as views change; choose render bundles or other reuse only where the
  backend supports it and measurements justify it. Keep current batch boundaries
  until shared uniform writes have been audited or given independent ranges.
- Identical transform commands must preserve render/static revisions and cached
  geometry, while retaining their documented cancellation of physical motion.
  `shadow-cache` checks repeated hidden XR-marker commands and real caster movement
  on both backends; never skip a whole setter before its motion-cancellation logic.
- glTF shader variants use actual map presence and an explicit clip-plane key.
  OPAQUE main views may omit discard; MASK/BLEND, clipped views and shadow coverage
  must retain it. Missing `normalTexture` preserves the authored shading normal;
  do not synthesize a non-neutral 128/255 fallback normal. That variant may omit
  normal-map sampling, UV2 and TBN only; preserve world derivatives for flat
  shading/specular AA and the complete real-normal-map path. Compare against an
  independent normal texture with scale 0 on both backends, including absent UV,
  supplied/missing NORMAL and TANGENT, back faces and negative scale. Keep other
  fallback texels and actual map decoding unchanged.
  `gltf-material-cache` also guards zero shader/pipeline creation during stable animation;
  use `gltf-full` and `gltf-sdk` for textured PBR, alpha, skinning and auxiliary passes.
- Keep scene finalization after controller mutations and before either eye. Adding
  a profiler scope must not change simulation stepping or force GPU readback waits.
- Main view cache identity is desktop 0 / XR left 1 / right 2. Keep auxiliary
  pass slots independent. Per-eye caches must not double-upload identical animated
  instance data; a right-to-left draw-buffer alias must be revalidated on cache hits
  without lying about the right private buffer contents. Overlays/HUD use the last
  main slot. Test asymmetric eye visibility, identical animated payloads, left-only
  projection changes, scene/camera/culling invalidation and clear/dispose cleanup.
- Vertex-color `setOpacity` defers translucent facets to the existing final overlay
  (before glow), while bright opaque facets remain in main/depth/SSR. Preserve
  `Instance.emission.zw` opacity/opaque-threshold, `surface_params.x` stable facet
  variation (default 0), `.y` optional sparse/dense coverage (default -1), and
  inheritance through both cut paths. Instance stride is
  176 bytes; attribute 13 at offset 160 must match all shared vertex layouts. See [POSTPROCESSING.md](../../../docs/POSTPROCESSING.md) for sorting limits;
  do not treat transparent fill as SSR input or add separate queue submissions.
- CPU triangle alpha draws use cached index subsets sharing the original vertex
  buffer. Preserve conservative common-channel filtering for gradient colors,
  threshold/source-identity invalidation and cleanup; resident/no-CPU paths fall
  back to the full index buffer. Compare translucency submitted/full index stats
  separately from GPU time or headset FPS.

Use the smallest affected native test while iterating; native success excludes
wasm renderer execution. For GPU changes follow [DEVELOPMENT.md](../../../docs/DEVELOPMENT.md)
and the affected browser scenarios. Timestamp absence is valid fallback; distinguish
sampled GPU duration, CPU encoding duration and XR callback cadence. Do not infer
Quest performance from desktop pixels or historical headset acceptance.

## Sparse glow in final composition

In [the half-resolution glow composite](../../../src/render/half_glow.wgsl), load the four halo taps first. When all four RGB values are exactly zero, their weighted sum is zero for every foreground depth; return before reading full-resolution or reduced depth. For any nonzero tap retain the original depth-aware weights and silhouette behavior. Testing the main scene color or introducing a brightness threshold would change the result. This optimization acts inside the composite shader, independently of object culling and SSR.

Evaluate this reorder with sparse and dense glow. Use both-eye pixel comparisons and total GPU time: reading halo first can do extra work where foreground depth would reject the taps. In the archived Quest 3 stereo cut fixture, total GPU time went from 12.45 to 11.10 ms with identical images. Player and floor fixtures also matched in both eyes. The numbers describe those workloads.

## A stutter when fruit is cut

Follow the handoff through [simulation](../../../native/neon/src/simulation.rs), [render publication](../../../src/scene_publication.rs) and the [native app](../../../native/neon/src/app.rs). On Quest the worker can prepare cut meshes and GPU buffers before publishing. The XR thread still applies publications and draws the result. Measure the first cut and repeated cuts separately; look at the slow-frame percentile alongside worker preparation, queue wait, render-thread installation and GPU passes. Return retired resources only after their consumer releases them.

The native pool (`with_cut_pool`) is selected by a replay option in this checkout; the ordinary game uses `with_cut_device`. Confirm the actual selection before attributing a result to pooling. Trace the browser worker and renderer separately when testing the web implementation. Keep cut direction, cap appearance and burst workload fixed across comparisons.

## XR gameplay physics runs off the main thread

- Use a persistent Rust simulation worker for tracked gameplay physics on native OpenXR and a Web Worker running the same Rust/WASM solver on WebXR. Keep live head and controller sampling, input edges, safety corrections, scene publication and rendering on the XR thread. A cutting or asset worker alone does not offload locomotion.
- Bound work in flight. Send compact state and a bounded simulation delta, cache the static collision world and update changed leaves. Consume a result once, before applying the next input. Fence stale replies across tracking loss, teleport, grab, restart, scene and session changes. Never block an XR callback on a worker, GPU readback or thread join.
- Document any buffered tick and fallback. Test motion parity, late results, restarts and worker failure. Count results actually applied, missed deadlines and invalidations separately from messages sent. Compare delivered FPS and stale frames on a physical Quest with matched scene, refresh, eye size and foveation. Report unmatched settings and any physics still on the XR thread.
