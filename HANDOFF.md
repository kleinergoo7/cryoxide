# HANDOFF.md — execution context and next steps

Read with `AGENTS.md`, `GOAL.md`, `ROADMAP.md`, `PROGRESS.md` at
session start (see `AGENTS.md`).

## Where things stand

- Workspace lives in `cryoxide/` (4 crates). Everything builds and
  `cargo test --workspace` passes (477 tests). The windowed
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

- Do not claim external-title compatibility/behavioral equivalence:
  no oracle fixtures exist yet (`COMPATIBILITY.md`).
- Snapshot format is v15 and pre-1.0; bump version + regenerate
  fixtures if fields change. Preserve `FPS1`/`FPSR` magics.
- `cargo llvm-cov` v0.9.4 is installed; coverage numbers in
  `TESTING.md` are measured — regenerate, don't hand-edit.
- Keep the tree building and the executable launchable at all times.
