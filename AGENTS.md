# Rust/WASM browser engine

Reply in Czech. Rust owns scene state, calculations, simulation and rendering; JS/TS is a thin command SDK holding IDs. Runtime examples live in separate `examples/<name>/main.js` and `scene.js` modules with explicit imports. Optional DOM tools stay outside the SDK. No hardcoded runtime scenes or automatic spawning; `src/test_scenes.rs` is native fixtures only.

Project direction: build a world-leading reusable renderer and engine for different games, including static, dynamic and partially changing scenes. For general renderer architecture, scene preparation and optimization policy use [renderer-strategy](.agents/skills/renderer-strategy/SKILL.md). Comparative superiority must be demonstrated at matched quality and workload; it is not assumed from the language, API or draw count.

Project-owned skills live in versioned `.agents/skills/`, not personal `~/.codex/skills`. Use [rust-webgpu-project](.agents/skills/rust-webgpu-project/SKILL.md) for engine/SDK/example work; keep its links portable. Generic personal/tool skills stay outside the project.

At Honza's request, [honza-intent](.agents/skills/honza-intent/SKILL.md) is also project-owned so other instances share his intent-clarification workflow. Use it for unresolved ambiguity or corrections after misunderstanding, not typos alone.

## Concurrent agents and releases

When multiple chats or agents work on this repository, use [parallel-work](.agents/skills/parallel-work/SKILL.md) before edits, integration or push. Record the task, owned paths, base commit and checkout in the shared local registry described there. One writer owns each file in a checkout. Independent substantial changes use separate worktrees and `codex/` branches; small disjoint docs edits may stay in the current checkout. Preserve existing dirty work rather than moving, stashing or committing it for another agent.

One recorded integrator owns each shared remote release target (such as `origin/main`) and its final verification, push and Quest production package. Workers hand off owned commits and evidence; a worker's push request does not authorize publishing another task. Do not run concurrent builds or regenerate `pkg/`, `all_sources.txt` or `output/production/` in the same checkout. At milestone checks, compare relevant input/build identities, not just dirty-file names; report unexpected changes without guessing their author. Distinguish local changes, commit, push, CI and headset acceptance. These notes coordinate cooperating agents; they are not an automatic lock or authorization to message other chats.

For scene placement, rotations, scale and attached world-space labels, use [scene-object-layout](.agents/skills/scene-object-layout/SKILL.md); verify requested sides in XR coordinates, not only the desktop preview.

For gameplay feel, player skill, wave rhythm and varied VR scenes use [zabavnost](.agents/skills/zabavnost/SKILL.md). Its article notes support design choices; actual enjoyment needs player feedback.

In calibrated Quest arenas, the measured floor square fixes the world origin and forward direction (front edge 1–2). Use STAGE. Controller buttons, round restarts, focus changes and system recenter must preserve the physical mapping. Compensate a valid runtime origin change or require realignment if the transform is unknown. Never reset a calibrated view from head yaw.

For direct Quest WebGPU XR, runtime support, projection textures and headset diagnostics use [quest-webgpu-xr](.agents/skills/quest-webgpu-xr/SKILL.md).

For standalone headset mirroring to a local browser over Wi-Fi, reconnecting viewers and keeping Quest awake during off-face streaming, use [quest-stream](.agents/skills/quest-stream/SKILL.md). Its independent Android companion lives in `tools/quest-stream/`; it does not require an engine build.

For NPC behavior, sprite views, interaction and round lifetime use [npc-characters](.agents/skills/npc-characters/SKILL.md). For replicated spectator bandwidth, interpolation, cuts and camera parity use [scene-observer](.agents/skills/scene-observer/SKILL.md).

For shared game audio, web/native playback, observer sound and their regression checks, use [game-audio](.agents/skills/game-audio/SKILL.md). Quest Stream captures playback separately; its permission and transport workflow remains in quest-stream.

For creating or tuning graphical effects, use [effect-optimization](.agents/skills/effect-optimization/SKILL.md): preserve appearance, prefer cheaper approximations and measure total cost.

For physical Quest GPU/performance evidence use [quest-hardware-profiling](.agents/skills/quest-hardware-profiling/SKILL.md); GPU probes do not establish live OpenXR FPS.

For frame scheduling, transient textures/buffers, pass dependencies and CPU/GPU profiling use [frame-pipeline](.agents/skills/frame-pipeline/SKILL.md); the extension guide is [FRAME_PIPELINE.md](docs/FRAME_PIPELINE.md). For quality-preserving render optimization, keep resolution/effects fixed and compare deterministic before/after pixels on each affected backend. Pass/submit reductions and desktop timings are evidence of changed work, not proof of Quest FPS gains.

For in-headset FPS panels, controller aiming and in-world score entry, use [xr-spatial-ui](.agents/skills/xr-spatial-ui/SKILL.md).

For shared XR player/inventory work use [xr-player-equipment](.agents/skills/xr-player-equipment/SKILL.md). For cut-impact visuals and speed tuning use [cut-feedback-tuning](.agents/skills/cut-feedback-tuning/SKILL.md); prefer existing configuration knobs for numeric iteration.

For reusable 3D fonts, glyph imports, text layout and neon lettering use [mesh-fonts](.agents/skills/mesh-fonts/SKILL.md); existing bitmap panels and numeric tubes stay supported.

Keep Rust/WGSL layouts and `src/web.rs` exports consistent with `js/engine.js`, types and callers. Rebuild ignored `pkg/` when WASM/export changes need browser verification. Test the affected Rust page; `cube.html` and JS graphics demos do not verify this renderer.

Use `MEMORY.md` only for orientation/current decisions; consult linked docs only for the affected area. Choose required checks from [docs/DEVELOPMENT.md](docs/DEVELOPMENT.md). Native tests omit wasm32 renderer/web code. Preserve independent pass visibility, static revisions and resource cleanup. Respect `rust-toolchain.toml`; inspect Cargo configuration before source/offline changes.

For user-facing Quest delivery use `npm run serve:quest`: it prepares the verified release/minified `output/production/` package before HTTPS serving. `run-local.sh` is explicitly dev; do not use it for headset FPS comparisons. Verify the packaged files with the browser runner's `--production-root` option; build/minification success is not headset performance evidence.

During iteration run only the smallest affected check; do not automatically run the full suite after each edit or milestone. Docs-only changes need no GPU tests. Reuse existing matching evidence; repeat only failed/invalidated checks. Keep output to concise summaries, expand failures only.

Before a requested commit/push run `npm run verify:push` once: full native/WASM/SDK/browser checks and source dump. Commit the dump with the change. The installed pre-push hook reuses the content-bound PASS receipt, not the tests; changed inputs/options/toolchain or WASM invalidate it. Never run `cargo test`, full verify and the hook separately on the same inputs. `VERIFY_FORCE=1 npm run verify` explicitly refreshes evidence. Preserve unrelated staging.

Use targeted `cargo test <filter>`, `test:sdk`, `test:harness` or `verify:browser -- --backend <affected> --page <affected>` during development only when useful. Full both-backend coverage belongs to the final push gate. Browser verification rejects stale `pkg/`, backend fallback and console errors. Install hook: `git config --local core.hooksPath scripts`. CI software WebGL remains independent of local WebGPU; disabling Chromium sandbox is opt-in only on disposable Linux GitHub runners, never automatic on ordinary user sessions.

For renderer performance, WASM/WebGPU/WebGL bottlenecks, Three.js comparisons and refresh-capped load tests, use [wasm-render-performance](.agents/skills/wasm-render-performance/SKILL.md). Freeze release inputs, calibrate on the baseline and compare identical workloads; keep current evidence in [performance state](docs/performance/STATE.md).
