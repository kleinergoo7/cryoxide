# HANDOFF.md — execution context and next steps

Read with `AGENTS.md`, `GOAL.md`, `ROADMAP.md`, `PROGRESS.md` at
session start (see `AGENTS.md`).

**Fidelity model v3 (2026-12-15):** milestones are now non-compensatory
(accepted = lowest applicable dimension per subsystem; project = lowest
subsystem; unknown = zero credit; runtime gate required). All earlier
percentage claims are historical records only. Current authoritative state in
`FIDELITY.md` (accepted 0.0%, upper bound 12.5%).

## Architectural restructuring (mandatory, started 2026-12-15)

Baseline checkpoint `e2b8db7` (retail menu, 532 tests green).
Authoritative spec: `ARCHITECTURE.md`; rules in `AGENTS.md`;
objectives in `GOAL.md`; phases in `ROADMAP.md`; ADR-11/12 in
`DECISIONS.md`. Enforcement: `python3 tools/architecture_check.py`
(delivered, green).

Progress:
- Phase 1 (audit): complete — core inventory (sim.rs stage
  seams, RNG/replay unification targets) and app inventory
  (main.rs 10,980 lines; setup/frontend_input/transitions are the
  coupling knots; all direct-sim writes catalogued) both recorded
  in this file's seams notes.
- Phase 2 batches 2–8 (done): state.rs, hud.rs, settings.rs,
  console.rs, audio.rs, capture.rs, characters.rs, input.rs,
  materials.rs, world.rs, dynmesh.rs, transitions.rs, camera.rs,
  loading.rs, mission.rs extracted; main.rs 10,980 -> ~2,750
  lines (setup composition + main() + tests + small helpers).
  Batch 12 (done): setup's duplicated sim population replaced by
  shared `populate_scene_sim` (new `load_brushes` flag preserves
  staged brush loading at startup). NOTE: one slice-script mishap
  during batch 12 corrupted main.rs; restored from HEAD and redone
  with verified indices — diff re-checked clean before commit.
- Phase 2 batch 1 (done): `src/tex.rs` (shared image upload) and
  `src/frontend.rs` extracted (screens/items/scripted input,
  menu textures + bg-video player, slot core, SceneKind block,
  frontend_input/update_frontend_ui, shell spawn). main.rs
  re-exports frontend::* so call sites/tests are unchanged.
  Verified: debug+release builds, 532 workspace tests, Main-menu
  screenshot post-extraction, architecture_check green.
  SceneKind/current-scene resources belong in the upcoming
  state.rs hub extraction (next batch).
- Phase 2 batch 2 (done): `src/state.rs` hub resources +
  `src/hud.rs` (FPS meter). Batch 3 (done): `src/settings.rs`
  (keybinds/settings logic + pause hotkeys + apply) and
  `src/console.rs` (dev console types/parse/systems). Both
  verified (532 tests, release screenshot, architecture_check).
  main.rs now ~8,000 lines; remaining big blocks: setup god-fn,
  world building/materials, posed characters, scene transitions,
  player input, camera/streaming, audio hooks, tests.
- Phase 10 (enforcement): `tools/architecture_check.py` delivered
  and passing (core zero-dep + no-bevy, dep direction, guide hash,
  FPS1/FPSR magics). Extend as modules move (e.g. app-module
  import rules) in the same batches that move code.
- Phases 2–9: pending below, in order, each as verified batches
  (debug+release build, full tests, replay/snapshot sanity,
  launched-binary screenshot, checkpoint commit).

Core audit received (2026-12-15): 36 modules, 34,657 lines;
`sim.rs` stages map 1:1 to Phase-6 modules (controller/combat/AI/
vehicles/physics/joints/destruction) with leaf types
(`Entity`/`StaticCollider`/`InputFrame`/joints) extracted first
(ai/combat/physics import them back). Phase-7 targets: unify the
four RNG streams (canonical `Rng`; flow.rs inline SplitMix;
camera-rig RNG; sim RNG never drawn in-tick), unify three replay
loops (`Recording::replay`, `scenario::run_scenario`,
`CameraRecorder`), and decide snapshot coverage for flow/camera
RNG. Known leak to fix in Phase 5/7: `EngineConfig` presentation
fields (window/vsync/shadows) are silently dropped by snapshot
restore — document or version explicitly, never silently.

SDK evidence (2026-12-15, ADR-13): source tree at
`/mnt/hdd/Games/ce2sdk-work/SDK/CryENGINE2/Main/Code` (CryEngine +
Crysis/GameDll + Warhead). Q-CGF-3/4 + Q-HM-1 resolved from it.
Next SDK re-derivation order: (1) FlowGraphNodes sources vs our
subset; (2) character-controller constants/integrator
(CryPhysics pe_player + GameDll actor); (3) vehicle model
(GameDll/Vehicle.cpp); (4) heightmap/vegetation readers
(terrain_load.cpp) vs our octree decoders; (5) AI perception/
navigation (CryAISystem). Keep oracle-differential method.

Continuation (exact next steps):
1. Read the two audit reports (subagent sessions from
   2026-12-15); confirm extraction order.
2. Phase 2 batch 1: DONE (see above). Next: hub state.rs
   extraction (PlayerId/Terrain*/PlayerView/Started/Scene*/LoadState),
   then frontend/UI module follow-ups:
   `crates/cryoxide_app/src/main.rs` (screens/items/input/UI
   update/texture generators/background video/credits) into
   `src/frontend.rs`; keep `main.rs` as composition root. Verify:
   build both profiles, full tests, scripted frontend walk +
   Main/Shutdown screenshots, architecture_check green.
3. Phase 2 batches 2–8: DONE (see above). Remaining Phase 2:
   decompose `setup` into sub-spawns (lights/camera/audio init/
   overlays), delete or justify legacy dead `toggle_menu`/
   `update_menu`, move tests with their modules where practical.
4. Phase 3/4: single-open pak handling in material/prop
   resolution paths (decode closures currently reopen Textures.pak
   per call — measure, then cache the archive handle).
5. Phase 6: decompose `sim.rs` behind the `Simulation` facade.
6. Phases 5/7/8/9 as batches allow; keep playability-first.

## Where things stand

- Workspace lives in `cryoxide/` (4 crates). Everything builds and
  `cargo test --workspace` passes (520 tests). Asset-loading batch
  landed 2026-12-15 (pak O(1) index, DDS uncompressed mips + DX10
  header, mission ParentId transforms; spawn-view bisect exonerated
  brushes/vegetation/fog/sky). Frontend milestone
  landed 2026-12-14: structured military sci-fi shell (Main/Pause/
  Load/Settings/Credits over the live 3D scene, mouse+keyboard nav,
  header-probe slot listing) with headless scripted-input verification
  (`CRYOXIDE_FRONTEND_SCRIPT` + `CRYOXIDE_FRONTEND_DEBUG`, no X11
  injection). Batch 1 landed
  2026-12-14 (destruction chains, nav smoothing + regenerated AI
  oracle, independent animation oracle, audio D1/D2/D5 fixes,
  shadow-caster exclusion, Helena enemy skinning, collision-proxy
  brushes not rendered; fidelity snapshot #115, independent 35.2%).
  Git: baseline `7eff44c` + this batch checkpoint pushed to
  `origin` (github.com/kleinergoo7/cryoxide). The windowed
  `cryoxide` binary launches, loads `assets/level1.txt`, renders the
  level, and accepts WASD/Space + mouse-look through the
  authoritative sim (smoke-verified by timeout run; interactive
  feel checks by a human are still valuable).
- Headless CLI (`cryoxide-headless`) scenario/replay/diff/fuzz all
  exercised; fixtures in `analysis/fixtures/` (seed 424242 config in
  `config/engine.cfg`).
- The separate Crysis (commercial game) launch work outside this
  repo (Gamescope/Wine script in the parent directory) is **not**
  part of CryOxide and must not be treated as engine evidence.

## Next steps (priority order, per AGENTS.md strategy)

**Current pivot (runtime-first, see `ROADMAP.md` M1–M11):**
0a. **Next (batch 2 first item): spawn-view occlusion** — spawn
    eye/yaw/pitch are objectively correct (FPS log: eye
    1451.7/105.0/−2104.6, yaw −0.04 downhill, pitch 0) but grey
    geometry metres ahead fills the view. Brushes exonerated
    (all 103 solids are collision proxies, now not rendered;
    occlusion unchanged). Bisect spawn-local typed vegetation
    (nearest instance ~6 m) or relocate spawn to the retail beach
    viewpoint (CE 1542/2655). See KNOWN_ISSUES + VERIFICATION
    batch-1 section. Then: Batch 2 (5–10 dependency-compatible
    items via subagents: e.g. textured enemy presentation,
    streaming hitch, matched retail viewpoint recapture, human
    feel/audio session when available).
0. Screenshot cycle done (2026-12-14): uncompressed DDS decode,
   repeat+mip texture upload, sky dome, physical-unit ambient,
   per-face box normals, vehicle/viewmodel presentation,
   per-subset prop materials (194 resolved / 148 textured /
   102 buckets / 0 unresolved; census found zero BC7-DX10
   diffuses — the gap was diffuse-less library roots, now
   falling back to first diffuse child, plus 789 skipped
   Nodraw proxy spans), the island ocean plane + swim region,
   and vegetation presentation (spawn-relative trampleable
   banana tree + bushes with real models; full island layers
   await heightmap vegetation decoding), and scene transitions
   (`scene island|demo` + `CRYOXIDE_AUTO_SCENE` hook; player
   health/inventory carried over). Vegetation tail partially
   decoded (ground-cover triple sectors: 6,610 island instances,
   2,246 spawned in-patch; packed tree sectors still open) and
   audio verification measured (cue asset bug + missing `wav`
   feature fixed; cues spawn with vol/pan; host has
   ALSA/PipeWire). Next: packed vegetation sectors, human
   feel/audio session (blocked here), save/load UI screen.
1. Console done this turn; next M1 items: key rebinding, save/load UI.
2. M2: per-prop material resolution from CGF material names;
   sRGB diffuse sampling verified; sorted transparent draws done.
3. M3/M11: exact closed-form jump/friction trajectories and an
   independent camera smoothing/shake oracle (see the verification
   audits in `VERIFICATION.md`).
4. M6: spatial `AreaTrigger` (area entities referenced by
   `EntityGUID_64`).
5. M5: first-person viewmodel.
6. M11: mutation score and performance baselines.

Older phase notes (retained as history):

1. **Interactive verification of the prototype**: run the app,
   confirm movement/collision/camera feel against level boxes;
   record discrepancies as targeted tests first.
2. **Character-controller hardening** (mini-goal 5): substepping,
   step-up and ramps are implemented + tested; remaining are
   swimming, slope velocity projection/friction, and landing/jump
   feel tuning with trajectory tests.
3. **Camera polish** (mini-goal 6): `CameraRig` smoothing/FOV/bob
   implemented in core with trajectory tests and integrated in the
   app; remaining polish is recoil/shake/landing dip and recording
   the mouse stream for camera replay.
4. **Terrain/heightfield asset** (mini-goal 7): text format,
   bilinear collision and app mesh implemented + tested
   (snapshot v6); remaining are streaming patches, steep-face
   blocking, and erosion.
5. **Coverage tooling**: done — `cargo-llvm-cov` v0.9.4 installed;
   core 91.57% lines measured (see `TESTING.md`). Weakest: telemetry
   (58.5%), snapshot error paths (73.5%).
6. **Expansion**: physics backend trait + sphere rigid bodies done
   (mini-goal 8); interaction/weapons raycasts, pickups, hitscan,
   projectiles, inventory/abilities, and projectile entity
   impacts done (mini-goal 9); app input bindings (1/G/Shift/Q)
   + HUD done; NPC AI perception/A*/patrol/chase done headlessly
   (snapshot v9) and two app-spawned patrolling
   enemies (nav grid from level colliders); vehicles
   (bicycle-model driving, enter/exit, demo vehicle in app,
   snapshot v10); environment interaction done (destructibles
   with debris, water swimming, vegetation trampling, snapshot
   v11); presentation done (procedural anim sampler applied to
   enemies, positional audio hooks consuming telemetry,
   Tab pause menu); first legacy loaders done (WAV decode, DDS
   headers, `.mtl` subset with real-file differentials) plus
   DXT1/3/5 level-0 pixel decode (checksum differentials exact);
   `.pak` ZIP reader with in-tree DEFLATE inflater (real-file
   differential); DXT mip-level decode done (oracle checksums
   on core/Armada levels); rigid-body rotation + adaptive CCD
   done (snapshot v12). Next per `ROADMAP.md`: CGF `0x18`
   chunk, LODs/skinning/material definitions, heightmap sample
   decoding, further `.bai` sections, and audio-bank formats
   (container + geometry streams + tangents/materials/mesh-info
   + bounding box + mesh groups + level XML + heightmap header
   + `.bai` areas/roadnav/fnav/navigation-modifiers/unified
   nav section + tail chain (areas tail/paths/shapes) + core
   forcefield/scout sections done); audio playback backend
   done (spatial cue players, audibility unverified headlessly);
   ZIP64 `.pak` support and streaming (file-backed) access done.
   Physics remaining (sleeping +
   distance/ball-socket/spring/hinge/motor/breakable joints
   done, v15): swept CCD, body↔character collision for inert
   bodies.
7. **Decompilation pipeline**: Ghidra 12.2 headless installed
   (`/mnt/hdd/tools/ghidra_12.2_PUBLIC`, JDK 25); scripts in
   `analysis/decompilation/`. Targeted subsystems done: CrySystem
   CPU detection (`FUN_3650a090`, runtime differential exact) and
   CryRenderD3D10 device creation (`FUN_381c99b0`/`381c9cf0`/
   `381c4480`/`381c7d80`/`381c0870`, planning semantics in
   `cryoxide_core::device`), and CrySystem CVar groups
   (`FUN_36565c50`/`36575aa0`/`36578020`, semantics in
   `cryoxide_core::cvar`), and CryRenderD3D10 swapchain-desc
   construction (`FUN_381c5b90`/`381c9870`/`381c9680`/`380c8710`/
   `381c03d0`, word-level planning in `cryoxide_core::swapchain`).
   Next targeted targets: CrySystem config-file/CVar registration
   call sites (runtime `+r_Width` style args), CryRenderD3D10
   `FUN_381c4be0` mode-selection flow; always cross-validate before
   implementing. Sampled generic pseudo-C remains *inferred only*.

## Cautions for the next agent

- Do not claim external-title compatibility/behavioral equivalence
  beyond the measured differentials recorded in `VERIFICATION.md`
  (`COMPATIBILITY.md`).
- Snapshot format is v16 and pre-1.0; bump version + regenerate
  fixtures if fields change. Preserve `FPS1`/`FPSR` magics.
- `CRYOXIDE_FPS_LOG=1` prints eye/yaw/pitch with fps — use it for
  camera/spawn diagnostics before guessing from screenshots.
- `cargo llvm-cov` v0.9.4 is installed; coverage numbers in
  `TESTING.md` are measured — regenerate, don't hand-edit.
- Keep the tree building and the executable launchable at all times.

## SDK reference client (2026-12-15 update)

- `tools/sdk_build/` now builds the full native SDK client:
  `cryrenderd3d9.so` (DIRECT3D9, DXSDK headers + COM shim) +
  `d3dx9_compat.cpp` + SDL2 launcher/input (`CrysisClient`). It boots
  under gamescope (headless in-sandbox; desktop command in
  `tools/sdk_build/DXVK_D3D9.md`), creates the DXVK D3D9 device,
  loads retail `Multiplayer/IA/Armada`, and runs steadily.
- Open issues recorded there: ASAN-masked `mfPostLoadFX` UAF in the
  shader-cache recompile path (plain build crashes at Fallback),
  stubbed Flash (menus black),
  localization pak bind-root mismatch, empty-`CryString` NULL
  conversion (local guards in place; global fix needs a full
  rebuild), retail 1.1.1.6156 data vs newer SDK snapshot skew
  (shader cache 4.4 vs 4.6).
- Update (2026-12-15 later): `D3DXCompileShader` is now **real**
  (upstream vkd3d-shader 2.2, SM1–3 bytecode + CTAB; build recipe
  in DXVK_D3D9.md, `VKD3D_BUILD_DIR` required). The black window
  is root-caused by capture evidence (steady backbuffer pure
  black; HDR target uniform cyan; `+r_HDRRendering 0` shows the
  sky dome) to the `mfPostLoadFX` UAF family corrupting fallback
  HW shaders — `mfFallBack`/`mfBind` now guard against the null/
  uncompiled fallback (patch in `tools/sdk_build/patches/`, no
  more `[null+8]` crash; naive precache recursed to stack
  overflow, recursion-guarded). Also fixed: shader-cache
  poisoning (delete `Game/User/Shaders/Cache/*.cfxb` when the
  compiler changes), repo/build shim sync, and the `/tmp` quota
  (run dir + `TMPDIR` on HDD: `/mnt/hdd/Games/ce2sdk-work/sdkclirun`).
- Next reference-build steps if pursued: fix the `mfPostLoadFX`
  lifetime bug in engine code (then drop ASAN), Scaleform
  decision (Ruffle spike vs accept console-launched client),
  OpenAL adapter. None of these block CryOxide Rust work.
- Update (2026-12-16): **Windows cross-build of the full SDK client
  works** (mingw-w64 x86_64, `tools/sdk_build/build_win_client.sh` +
  `build_tus_win.py`/`build_clibs_win.py`/`build_gsrest_win.py`/
  `relink_win.py`, output in `/mnt/hdd/Games/ce2sdk-work/winbuild`).
  Boots to the StartMenu under Wine 12 TkG staging through gamescope
  at 1080p no-scale (`run_client_windows.sh`, `-DX9` required - the
  D3D10 renderer is not built; retail defaults to DX10 on Win64).
  Key fixes: `-DEXCLUDE_GPU_PARTICLE_PHYSICS` globally (ISystem
  vtable slot shift), `--export-all-symbols` links + generated
  implibs (circular DLL refs), `DllMain`/`gEnv` excluded from
  implibs (CRT binding / split-brain gEnv), malloc-backed
  `crymem_win.o` first in every link (pool allocator unsafe before
  static init), FMOD C++ API stubbed with dummy-OK handles +
  fake EventSystem/EventCategory vtables + `-DSOUNDSYSTEM_USE_FMODEX400`
  (silent audio), Squish-backed `nvDXTdecompress`. Known gaps:
  Water VS rejected by Wine's HLSL compiler (E5001) - shaders still compile
  via cache/fallbacks; menu background video black (CRI player);
  cloak_transition.dds rejected by mfLoad_file (investigate).

## Frontend display settings + SDK cutover (2026-12-16)

- Done: Rust frontend OPTIONS has resolution / window mode / aspect
  ratio rows (persisted, applied to the Bevy window, aspect-filtered
  list). Tests: 73 passed; architecture check green.
- Next: cutover. The Bevy frontend and the C++ SDK client cannot share
  a window (two renderers), so the intended model is: Rust frontend is
  the shell; a PLAY row spawns `CrysisClient` with
  `+r_Width/+r_Height/+r_Fullscreen/+r_Borderless/+r_AspectRatio` and
  `+map <level>` so the C++ Flash start menu never runs. Needs: a spawn
  action in `frontend.rs` (client path via env), and validation that the
  SDK client starts straight into a level (island load still hits the
  known particle-emitter SEGV).
- In-game pause menu stays in the C++ client for now.
- Launch action done (2026-12-16): `MenuItem::LaunchSdk` spawns the SDK
  client with display settings + `+map`. Tests: 74 passed. Still to
  verify at runtime: that `+map` really suppresses the Flash start menu
  (island load still hits the known particle-emitter SEGV, so try a
  different level first). Then the C++ start menu can be removed from
  the startup path.
