# PROGRESS.md — actual implementation status

Last updated: 2026-12-14 (batch 1: destruction chains, nav smoothing, independent animation oracle, audio D1/D2/D5 fixes, shadow-caster exclusion, Helena enemy skinning, collision-proxy brush skip; 491 tests green; fidelity snapshot #115: independent 35.2%).

**Fidelity model v3 (2026-12-15):** milestones are now non-compensatory
(accepted = lowest applicable dimension per subsystem; project = lowest
subsystem; unknown = zero credit; runtime gate required). All earlier
percentage claims are historical records only. Current authoritative state in
`FIDELITY.md` (accepted 0.0%, upper bound 12.5%).

## Done and verified

- **Main menu 1:1 slice (2026-12-15) 🔄** — retail button "over"
  state implemented from shape 215 (orange #ee8d0b fill + frame,
  `»` marker, dark text); minimized start panel + right-side
  submenu panel (stage 243.5,131.5, 819x505, top-left chamfer)
  for SinglePlayer/Profile/Options/Load; difficulty select
  (Easy/Normal/Hard/Delta, persisted to `config/difficulty.cfg`,
  shown [SET]) between New Game and start. Verified by scripted
  walk (Main -> SinglePlayer -> Difficulty, log lines) and
  screenshots of all three states; 533 tests green; frontend
  oracle regenerated (111 records). Remaining menu deviations in
  `docs/retail_menu.md` (tweens, MP/Mods notices, difficulty has
  no sim effect yet).

## Done and verified

- **SDK-source re-derivation begins (2026-12-15) 🔄** — user-supplied
  `crysis1.7z` extracted to `/mnt/hdd/Games/ce2sdk-work`: the full
  CryENGINE2 engine + Crysis/Warhead GameDll sources (19,265 files).
  Adopted as primary evidence (ADR-13, `ANALYSIS.md`): semantics are
  reimplemented idiomatically in Rust and verified with the existing
  independent-oracle differentials; the working engine is corrected
  incrementally, not rewritten wholesale. First resolutions, all
  previously documented-only blockers: **Q-CGF-3** material word+276
  = `sh_opacity` (`MTL_NAME_CHUNK_DESC_0800`, 408B layout verified);
  **Q-CGF-4** chunk 0x0E = `TIMING_CHUNK_DESC_0918`
  (`SecsPerTick` 1/4800, `TicksPerFrame` 160, RANGE_ENTITY ticks) and
  0x18 = `MESH_PHYSICS_DATA_CHUNK_DESC_0800` header fields exposed;
  **Q-HM-1** height scale = `fHeightmapZRatio` (words 8/9 inert in
  the loader). `MaterialInfo`/`TimingInfo`/`PhysicsChunkInfo`
  updated with SDK semantics; 532 tests green. Next in dependency
  order: FlowGraph node semantics from `GameDll/FlowGraphNodes`,
  controller/physics constants from `CryPhysics` + actor code,
  vehicle model from `GameDll/Vehicle.cpp`.


- **Architecture Phase 2 batch 1 (2026-12-15) 🔄** — modular
  decomposition begun on the verified baseline (`e2b8db7` +
  `4cb936e`): new `crates/cryoxide_app/src/tex.rs` (shared image
  upload/mips) and `src/frontend.rs` (~2,400 lines: frontend
  types, scripted input, credits/slot text builders, menu
  texture rasterizers, bg-video player, slot core, SceneKind
  block, `frontend_input`, `update_frontend_ui`,
  `spawn_frontend_shell`). `main.rs` re-exports `frontend::*`;
  behaviour unchanged — 532 workspace tests green, debug+release
  builds, architecture check green, post-extraction Main-menu
  screenshot identical. Audits (app + core) recorded in
  `HANDOFF.md` seams notes.


- **Retail main menu reimplementation (2026-12-15) 🔄** — native
  Bevy-UI rebuild of `Menus_StartMenu.swf` from measured stage
  geometry (FFDec shape export + placement decoding; see
  `docs/retail_menu.md`): StartMenu sprite at stage (185.6,191.6),
  buttons 201x57 at pitch 60, panel/button polygons rasterized
  verbatim from shapes 203/209 (normal tint = #557238 exactly),
  flat-green CRYSIS logotype from the pak texture's alpha mask,
  CryNet chrome (DODnetSYSTEMS / USER PROFILE [Default] /
  version 1.1.6156), background video `bg.sfd` repacked at native
  29.97 fps (`tools/extract_menu_bg.py`, `assets/menu_bg.crmb`,
  3444 frames) under the measured dark-green multiply. Retail
  behaviour from decompiled AS: hover = "over" highlight + select,
  release = exactly one submenu, Quit opens the Shutdown
  confirmation (never instant exit). Bundled Noto Sans Condensed
  Bold (OFL) as the Agency FB stand-in. 532 workspace tests green;
  in-app screenshots verified Main + Shutdown screens and video
  motion between frames. Deviations documented in
  `docs/retail_menu.md` / KNOWN_ISSUES (submenu panels reuse the
  left panel; Multiplayer/Mods honest notices; no difficulty
  select; no intro tween).


- **Runtime evidence + playability batch (2026-12-15) 🔄**:
  - In-app screenshot hook (`CRYOXIDE_SCREENSHOT`/`_AT`, Bevy screenshot
    API) - captures the renderer's own output, immune to window
    stacking; presentation bisect toggles (`CRYOXIDE_HIDE_WORLD`,
    `CRYOXIDE_NO_FOG`, `CRYOXIDE_NO_SKY`) and a spawn-view raycast probe.
  - Spawn no longer embedded in type-1 static rocks: clearance search
    over decoded static world AABBs (6 m margin, rings to 128 m,
    terrain-snapped, water-rejected, feasible vegetation radius),
    world rebuilt around the final spawn.
  - Scripted input now drives gameplay (`key*frames` holds, fire edge)
    and a recorded session scored 7/7 (moved 11.7 m, jump, land,
    grenade, save, load, no panic).
  - Stored player facing (snapshot **v17**) so grenade/dash/fire work
    while standing still; fixtures regenerated and replay-verified
    (deliberate fingerprint change).
  - Material fallbacks keep `.mtl` tints instead of flat white for
    sentinel/untextured vegetation, statics and decals.
  - Non-compensatory model (criteria v3) in `tools/fidelity.py` plus
    reproducible dimension audits: `runtime_audit.py` (visual/
    performance/stability), `determinism_audit.py` (temporal/numerical/
    animation/physics/asset compatibility), `integration_audit.py`
    (runtime integration/edge cases/gameplay), `mutation_sample.py`.
    520 workspace tests green.


- **25% pass complete (2026-12-15) 🔄** — three new independent
  Python oracles (terrain patch 49 records, world mesh builders 240,
  frontend logic 77) with Rust differentials; promoted FULL island map
  and Bevy world presentation (rendering 10 → 30%) and the settings
  screen (app 12.5 → 25%). Every subsystem is now ≥ 25% (snapshot
  #121, overall fidelity 52.6%, 519 tests green).

- **Evidence reclassification pass (2026-12-15) 🔄** — all independent
  Python-oracle differentials re-run green (9/9) and the oracle-backed
  items promoted from tested to verified (INDEPENDENT_RUNTIME):
  controller 60%, camera 66.7%, combat 25%, vehicles 50%, environment
  75%, physics 83.3%. Overall fidelity 30.9% → 50.2% (snapshot #120).
  The 10% floor now holds for all 15 subsystems; the 25% pass continues
  with rendering-presentation (10.0) and app-executable (12.5).

- **Spawn-view resolved (2026-12-15) 🔄** — the long-standing grey
  wall at spawn was the sky dome rendered flat grey: the unlit
  `StandardMaterial` ignores mesh vertex colors (measured uniform
  (111,111,111)). The gradient is now baked into a 2×64 texture
  sampled through the dome's v coordinate: in-game pixels read
  zenith (33,83,177) → horizon (48,97,180). Evidence chain: FPS log
  eye/yaw/pitch correct; forward eye raycast hit nothing closer than
  27 m; bisect toggles (`CRYOXIDE_NO_FOG`, `CRYOXIDE_NO_SKY`,
  `CRYOXIDE_HIDE_WORLD`, vegetation caps, collision-proxy skip) left
  the view unchanged. Those toggles plus the spawn-view probe stay as
  documented, env-gated diagnostics.

- **Gameplay performance fix (2026-12-15) 🔄** — measured with a new
  runtime audit (`tools/runtime_audit.py`, criteria defined in its
  docstring, results in `analysis/runtime_audit.json`): unpaused
  gameplay ran at ≤4 fps because `Simulation::step_inner` cloned the
  entire 4096² island heightfield (67 MB) every tick to satisfy the
  borrow checker. Root cause proved with a `CRYOXIDE_SIM_PROFILE=1`
  per-tick timer (38 ms/tick), fixed by storing the terrain as
  `Arc<Heightfield>` (the borrow-workaround clone is now O(1);
  snapshot capture/restore adapted). Measured after: **0.02 ms/tick
  and 71.9 fps** (vsync cap) in the same session; full suite green.
  The audit also records performance_pct=100 and stability_pct=100;
  its visual heuristics (sky/horizon) are still being calibrated
  against direct pixel samples.

- **Asset-loading batch (2026-12-15) 🔄** (3 parallel subagents,
  exclusive files, primary review):
  - *`.pak` entry index* (`pak.rs`): normalized-name HashMap built at
    open (memory + streaming); `find`/`extract` O(1). Duplicate names
    keep the previous first-entry-wins semantics (pinned by test,
    incl. backslash-normalization collisions); empty index falls back
    to a linear scan. Real `GameData.pak` differential over all 5,139
    entries + 4,032 byte-compared extracts.
  - *DDS uncompressed mips + DX10* (`dds.rs`): all mip levels decoded
    for uncompressed surfaces with checked arithmetic (pitch word
    deliberately ignored — real files store 0 or a level-linear size,
    documented); DX10 extension parsed into `Dx10Header` (data at 148),
    DXGI 28/29/87/91/71/72/74/75/77/78 mapped to existing decoders,
    everything else typed `UnsupportedDxgiFormat(n)` (BC7=98 never
    guessed); level-count hardening; real-file multi-mip FNV
    differentials (`cloud_shadow.dds`, `gradb.dds`) vs Python oracle.
  - *Mission `ParentId` transforms* (`level.rs`): parented entities
    without `Pos` get composed world transforms (`world = parent ∘
    T·R·S`); island now emits 3,657 entities (was 3,653) with all
    previous positions bit-identical; cycles/missing parents skipped;
    `pos` convention mixing documented (authored parented positions
    stay local).
  - *Spawn-view bisect* (primary, main.rs): collision-proxy brushes,
    vegetation caps, fog (`CRYOXIDE_NO_FOG=1`) and sky dome
    (`CRYOXIDE_NO_SKY=1`) are all exonerated; remaining suspects are
    mission props, the terrain gully, or the ocean plane (see
    KNOWN_ISSUES).

- **Frontend milestone (2026-12-14) 🔄** — replaced the developer-style
  startup text with a structured military sci-fi shell built in Bevy UI
  over the live 3D scene (real wgpu/Vulkan render, not a mockup):
  - Screens: Main (New Game, Continue [only with saves], Load Game,
    Settings, Credits, Quit), Pause (Resume, Save Checkpoint, Load Game,
    Settings, Quit to Menu, Quit), Load (slots 1-9 with tick/scene or
    empty/corrupt, Back), Settings (FOV, sensitivity, volume, shadows
    toggle, Back), Credits, plus the staged Loading screen with a
    progress percentage.
  - Navigation: mouse hover/click and keyboard (arrows, Enter/Space,
    Esc/Backspace, Tab); wrap-around selection; fade-in + highlight
    pulse; selected row and slot markers colored. Clicking a row closes
    the menu without grabbing the cursor (grab stays click-in-window).
  - Live functionality: New Game (scene restart with default carry when
    already in a world), Continue (latest-tick slot), slot save/load via
    the shared `request_slot_load` path (cross-scene deferral kept),
    settings applied to rig/light and persisted, Quit via AppExit.
  - Slot listing now reads only the snapshot header
    (`snapshot::probe_header`, core subagent) instead of parsing ~67 MB
    files; the pause list no longer needs a stale cache.
  - Cinematic backdrop: slow yaw/pitch drift of the camera while the
    pre-start shell is up (sim paused behind it).
  - Automation hooks: `CRYOXIDE_FRONTEND_SCRIPT` (comma-separated
    up/down/left/right/enter/space/escape/tab tokens injected into the
    frontend) + `CRYOXIDE_FRONTEND_DEBUG=1` (screen transitions,
    selections, activations, slot probes, settings values, script
    tokens). Verified headlessly: New Game → Pause → Save slot 1
    (tick 209) → Load screen → Slot(1) load → Main → Continue → Pause
    → Quit, exit 0, with no synthetic X11 input. Screenshots verified
    Main/Settings/Credits/Load/Pause/in-game and a mouse click on a row.
  - EngineConfig gained window_width/window_height/vsync/shadows
    (strict parser, subagent); the app's settings file stores the
    shadow toggle.

- **Batch 1 (parallel subagents + primary integration) 🔄 (2026-12-14)** —
  1. *Destruction propagation chains* (`sim.rs`, subagent): a destroyed
     destructible splashes `overkill + 10` damage to destructible
     neighbours within 4.0 m (centre-to-centre), BFS-chained, computed
     on pre-removal indices; indestructibles immune and non-conducting;
     simultaneous projectile impacts remap through chain removals.
     6 targeted tests. Structural collapse still absent.
  2. *Nav path smoothing* (`ai.rs`, subagent): greedy LOS string
     pulling (0.25·cell sampling, farthest-visible) after A* —
     straight 9→1 and detour 27→3 waypoints; the Python AI oracle was
     regenerated with the same smoothing spec and exact-equality
     differential restored (no weakened subsequence check).
  3. *Independent animation oracle* (`tools/anim_oracle.py` +
     `analysis/fixtures/anim_oracle.txt`, 401 records, float64):
     slerp/lerp/multi-key/None cases, old-CAF sampling, FK
     locals/globals/ee-quats, and the full `anim.rs` procedural
     sequence. Rust differentials in `cgf.rs` + `anim.rs` (2 tests).
     Animation-data fidelity 50% → 62.5%, independent 33.5% → 35.2%.
     (Two test-harness bugs found by the differential and fixed in the
     test parsers, not the engine: `tracksample` hasrot/hastrans
     flags, `otrack` grouped pos/eul layout.)
  4. *Audio audit fixes D1/D2/D5* (`audio.rs` + app, read-only audit
     subagent then primary implementation): single attenuation owner
     — core emits `base_volume`, rodio spatial scale 0.1 owns falloff
     (was core-linear × 1/d², inaudible beyond ~10 m); `ProjectileHit`
     resolves via the target entity (body already removed; ids collide);
     `AudioCursor` resyncs tick+index on snapshot load/scene transition;
     ear gap 4 m → 0.2 m `SpatialListener::new(0.2)`. Regression tests.
  5. *Performance* (primary): vegetation/clouds/decals/strips marked
     `bevy::light::NotShadowCaster` (Bevy 0.17.3 path; `bevy_light`
     crate name does not resolve from the app crate). Release FPS at
     spawn: ~33 (full caps, shadows) → 71.9 measured (reduced default
     caps 300/type + 2000 cover, shadows on; vsync-capped values —
     `CRYOXIDE_VSYNC=0` env added, `CRYOXIDE_SHADOWS=0` retained).
     FPS log now includes eye/yaw/pitch.
  6. *Helena skeletal enemies* (primary): island patrol agents are
     skinned with the full-body Helena rig (idle/walk/run speed blend
     from sim velocity) instead of red capsule boxes; box fallback
     when the rig is absent. (Harry is a head-only model — test-pinned
     0.33 m — so he is not used for enemies.) Tint provisional:
     the dynamic mesh has no texture binding yet.
  7. *Collision-proxy brushes not rendered* (primary): all 103
     GUID-matched island solids carry
     `Material=collision_proxy_nomaterialset` and are collision-only
     in the reference engine; they are now skipped visually (colliders
     unchanged, registered from the same placements). Runtime log:
     `skipped 103 collision-proxy brushes`. Spawn-view consequence
     recorded in KNOWN_ISSUES (grey occlusion at spawn persists —
     brushes exonerated; eye/yaw/pitch objectively correct).

- **Mini-goal 1 — Foundation ✅**
  Cargo workspace (4 crates), `cryoxide_core` (math/RNG/config/sim),
  integer `FixedClock`, SplitMix64 RNG with independently-derived test
  vectors, strict config parser with boundary/malformed tests.
- **Mini-goal 2 — Testing infrastructure ✅**
  Synthetic scenario generation, versioned CRC snapshots (v6),
  telemetry JSONL, record/replay with fingerprint verification,
  field-level snapshot `diff`, differential per-tick trajectory test,
  property/invariant loops, deterministic parser fuzz smoke.
  CLI (`cryoxide-headless scenario|replay|diff|fuzz`) exercised
  end-to-end; fixtures in `analysis/fixtures/`.
- **Mini-goal 3 — Analysis infrastructure ✅ (foundation)**
  `analysis` module: `FunctionRecord`/`TraceEvent`/`EvidenceDb` with
  validation + deterministic JSON export; schemas and seed records in
  `analysis/`; guide §24 record shape adopted.
- **Terrain 🔄** — `Heightfield` in core (strict text parser in
  `assets/terrain1.txt` format, bilinear `height_at`, finite-difference
  normals, deterministic procedural fallback), heightfield collision
  in the sim (falling snap, uphill/downhill ground follow within step
  allowance), snapshot v6 terrain section, and a generated terrain
  mesh in the app replacing sole reliance on the flat ground box.
- **Rigid-body physics 🔄** — `cryoxide_core::physics`:
  `PhysicsBackend` trait with default `SimplePhysicsBackend`
  (substepped semi-implicit Euler, sphere contacts vs AABBs/ramps/
  terrain/ground/each other, restitution + tangential friction,
  contact telemetry), spawn/impulse APIs, snapshot v6 body section,
  demo bouncing ball in the app (now orientation-driven).
  Angular velocity/orientation/inertia, sleeping, and distance
  joints added later (see below).
- **Interaction/weapons 🔄** — `cryoxide_core::combat` raycasts
  (boxes/ramps/terrain/ground/bodies/entities, nearest-hit),
  `Simulation` hitscan damage (player excluded as own target),
  health pickups (heal capped at `max_health`, collected once),
  and projectile bodies with TTL expiry; snapshot v6 stores
  `max_health`, body TTLs, and pickups (fixtures regenerated).
  Decompilation pipeline established: Ghidra 12.2 headless exports
  inventories + sampled pseudo-C for 3 authorized reference
  binaries (50 functions recorded as *inferred* only).
- **CPU detection (decompilation-driven) ✅** — targeted Ghidra
  decompilation of CrySystem per-CPU detection (`FUN_3650a090`),
  cross-validated pseudo-C ↔ assembly ↔ runtime `Game.log`;
  recovered semantics implemented as pure `detect_cpu_features`
  over raw CPUID leaves in `cryoxide_core::cpu` (vendor paths,
  base-nibble family/model/stepping, flags quirks preserved),
  synthetic-leaf tests, and native CPUID sampling logged by the
  app (runtime differential on Ryzen 5800X recorded in
  `VERIFICATION.md`).
- **Device creation planning (decompilation-driven) ✅** — targeted
  CryRenderD3D10 decompilation (loader/wrapper/creator/fallback/
  error-switch), asm cross-checked; recovered adapter-ordinal,
  driver-type fallback, and error-mapping semantics implemented as
  pure `cryoxide_core::device` planning functions with synthetic
  tests. External functions tracked *inferred*; ours
  *differential_passed* (see `ANALYSIS.md`/`VERIFICATION.md`).
- **CVar system (decompilation-driven) ✅** — targeted CrySystem
  decompilation (flag-name dumper, group parse, group verify);
  recovered semantics implemented in `cryoxide_core::cvar`:
  flag-name rendering in reference order, typed registry with
  sscanf-style parsing, cheat-flag protection, group verify
  modes (strict/log/apply), default-group key coverage checks.
- **Swapchain desc construction (decompilation-driven) ✅** —
  targeted CryRenderD3D10 decompilation (desc builder, payload
  converter + format table, ChangeResolution, backbuffer desc),
  pseudo-C ↔ asm cross-validated; recovered word-level defaults,
  settings overrides, conversion, and resolution clamp/snap
  implemented as pure `cryoxide_core::swapchain` planning with
  15 synthetic tests. External functions *inferred*; ours
  *differential_passed* (see `docs/swapchain.md`).
- **Inventory/abilities + projectile impacts 🔄** —
  `cryoxide_core::inventory` (Medkit/Grenade stacks capped at 99,
  Dash/Surge cooldown abilities in ticks) wired into `Simulation`
  (`give_item`/`use_item`/`activate_ability`), damaging
  projectiles (`RigidBody.damage_on_impact` + owner exclusion)
  impact-checked against entities each tick; app bindings
  (1/G/Shift/Q via queued `InputFrame` flags) and a HUD line
  (HP/counts/cooldowns from sim state) added; snapshot v9.
  Remaining in this area: weapon feel, more item/ability kinds,
  menus.
- **Player primary fire 🔄** — `InputFrame` carries `fire` +
  world-space `aim`; the sim fires a hitscan from the player's eye
  (shooter excluded, `WEAPON_RANGE`/`WEAPON_DAMAGE`) and the app binds
  left mouse (only when the cursor is already grabbed) to camera-
  forward aim. Recording wrapper bumped to v16 and the fixture
  regenerated (fingerprint unchanged).
- **.mtl material parameters 🔄** — diffuse tint/opacity/specular/
  shininess/emissive from `.mtl` mapped onto Bevy `StandardMaterial`
  (documented provisional mapping); real `grid.mtl` values verified.
- **AreaTrigger GUID linkage 🔄** — dashed node GUID → GUID_64 transform
  (field3+field2+field1, verified on real nodes); `EntityWorld` resolves
  `entity:AreaTrigger` nodes to mission entities (Save05 test).
  Spatial enter/leave pending area geometry (absent from mission XML).
- **FlowGraph entity world 🔄** — `flow::EntityWorld` (mission
  entities addressable by numeric id or exact name) is installed on
  the runtime from the island mission (3653 entities with an
  `EntityId` and an explicit `Pos`; 4 further id-bearing entities are
  parented with no `Pos` and are skipped, pending parent-transform
  resolution); `Entity:EntityId`/`Entity:EntityPos` resolve through it
  and fall back to the raw value when unknown. Positions stay in
  source CE space. `entity:AreaTrigger` remains behavioral (its
  `EntityGUID_64` area linkage is recorded but not yet spatial).
- **NPC AI 🔄** — `cryoxide_core::ai`: perception (range/FOV/
  close-range, LOS raycast vs statics+terrain, nearest target),
  target memory with investigate-then-forget, Idle/Patrol/Chase/
  Investigate state machine with `AiStateChanged` telemetry,
  uniform nav grid from colliders + deterministic 4-neighbour A*,
  waypoint steering and cooldown melee attacks in `Simulation`
  (snapshot v9); the app spawns two patrolling enemies on a
  collider-built nav grid with follower meshes. Remaining:
  hearing senses, path smoothing, terrain-aware grids.
- **Vehicles 🔄** — `cryoxide_core::vehicle` planar bicycle model
  (steering slew, speed-dependent yaw, brake/reverse/drag,
  surface snap), `Simulation` spawn/enter/exit with driver sync,
  per-axis static collision, `VehicleEntered/Exited` telemetry,
  snapshot v10; app demo vehicle with E enter/exit + WASD/Space
  driving and HUD context. Remaining: wheels/suspension visual
  simulation, terrain slope effects, AI drivers, damage.
- **Environment interaction 🔄** — destructible colliders
  (parallel health, hitscan/grenade/API damage, deterministic
  debris, `ColliderDestroyed`), water regions with buoyancy
  sink/drag + swim-up (snapshot v11), vegetation with entity/
  vehicle trampling and `VegetationDestroyed`; app demo pool,
  bushes/tree, destructible level boxes with visibility sync.
  Remaining: structural collapse, diving/currents, vegetation
  collision for trees, nav-grid rebuild on destruction.
- **Presentation (animation/audio/menu) 🔄** — deterministic
  procedural locomotion sampler (`cryoxide_core::anim`, enemy
  bob/lean/sway in app), positional audio hooks
  (`cryoxide_core::audio`: telemetry→cue with attenuation/pan,
  consumed in app, debug-logged via `CRYOXIDE_AUDIO_DEBUG`),
  Tab pause menu with live stats (plugin `SimPaused`). Remaining:
  actual audio playback backend, skeletal animation, more menus.
- **Legacy asset loaders 🔄** — first three documented loaders
  in core: RIFF/WAVE decode (PCM 8/16/24, Python-`wave`
  differential on real extracted audio), DDS header parser
  (DXT chain lengths; real-file trailing-byte discrepancy
  recorded), CryEngine `.mtl` subset parser (real-file
  differential). App loads bundled `assets/ui_click.wav` at
  startup. Remaining: pixel decompression, `.pak`/model/level
  formats, audio banks.
- **DXT pixel decompression 🔄** — BC1/2/3 block decoders +
  level-0 DDS→RGBA8 in `cryoxide_core::dds`, verified by exact
  full-image checksum differentials vs an independent Python
  decoder on two extracted textures. Remaining: mip levels
  beyond 0, uncompressed/DX10-header variants, `.pak` archives.
- **`.pak` archive reader 🔄** — ZIP central-directory parser +
  dependency-free DEFLATE inflater (stored/fixed/dynamic blocks)
  with per-entry CRC-32 verification; real-file differential vs
  Python `zipfile` on extracted `GameData.pak` (5139 entries,
  incl. a 191 KB dynamic-Huffman entry). Remaining: ZIP64,
  encrypted entries, streaming large archives, model/level formats.
- **DDS mip decoding 🔄** — `decode_level` for all mip levels
  (standard chain offsets, level dimension/offset helpers),
  checksum differentials vs the Python oracle on core L1/L2 and
  Armada L1/L5/L11. Remaining: uncompressed/DX10 variants,
  `.pak` streaming, model/level formats.
- **Audio playback 🔄** — app spawns spatial `AudioPlayer`s per
  positional cue (bundled generated thud/explosion/pickup/click
  samples, cue volume + pitch), listener on the camera; smoke-
  verified no-panic without an output device (audibility
  unverified in this container). Remaining: richer sample set,
  mixer/music beds, HRTF (Bevy spatial is stereo pan only).
- **ZIP64 `.pak` support 🔄** — ZIP64 EOCD locator/record and
  per-entry extra-field resolution (u64 sizes/offsets), verified
  against a Python-`zipfile` force-ZIP64 fixture and a crafted
  sentinel-EOCD archive; encrypted entries remain typed errors.
- **CGF container parser 🔄** — CryEngine `.cgf` header/
  directory/chunk inventory derived empirically from extracted
  assets (validated across brush/Plane/large models), payloads
  exposed raw; differential through our own `.pak` reader.
  Remaining: vertex/index/material chunk interpretation.
- **CGF geometry streams 🔄** — vertex-stream extraction
  (positions/normals/UVs/u16 indices) from `0xCCCC0016` chunks,
  layout derived from Plane/brush oracle walks and pinned by
  differentials. Remaining: tangents, mesh-declaration chunk,
  materials, LODs, skinning.
- **CGF tangents/materials 🔄** — stream-6 tangent extraction
  (i16 quads + handedness), `0x17` mesh-info counts, and `0x14`
  material-name strings interpreted with differentials.
  Remaining: material/source chunk semantics, LODs, skinning.
- **CGF remaining chunks 🔄** — tangents, mesh-info counts +
  bounding radius, material chunks (words + names), object
  name, source-info strings, exporter version interpreted from
  oracle evidence. Remaining: `0x00`/`0x18` chunk semantics,
  material parameters, LODs, skinning.
- **CGF 0x00 bounding box 🔄** — `bounding_box()` from the mesh
  chunk (words 27–32), validated against stream-0 extremes on
  the brush differential. `0x18` chunk examined across three
  models but left raw (only its size word correlates).
- **Ball-socket/spring/hinge joints 🔄** — anchor coincidence,
  spring-damper centre forces, and hinge axis angular lock
  alongside distance joints (snapshot v14). Remaining: motor
  joints, breakable joints, swept TOI.
- **Level XML subset 🔄** — `cryoxide_core::level` parses
  `levelinfo.xml`, `leveldata.xml` (terrain params, surface
  types, vegetation groups), mission environment headers, the
  placed mission entity list (`parse_mission_entities`: 3,653
  entities with real transforms/archetype refs), and archetype
  libraries (`parse_archetype_library` + `resolve_archetype`
  → CGF model paths) + FlowGraphs (`parse_flow_graphs`: 94
  graphs/4,382 nodes/4,497 edges with ports) and game tokens
  (`parse_game_tokens`: 66), with real-file differentials
  through our own pak reader. The app spawns archetype-resolved
  mission props at their real world transforms (400-prop debug
  cap, 113 distinct models) and shows an objective in the HUD
  (from executed token state via `flow::FlowGraphRuntime`).
  FlowGraph execution for a documented subset
  (`Time:Delay`/`Logic:Any`/`Mission:SetGameToken`/
  `Mission:CheckGameToken`/`entity:AreaTrigger` behavioral
  model, `Math:Less/Greater/Equal`, `Entity:EntityId/EntityPos`
  with value propagation along edges) is deterministic and
  bounded, exercised on real mission edges; entity `<Properties>`/`<Physics>` overrides
  parsed (154 model overrides, 129 physicalized). Remaining:
  the other ~100 node classes, spatial AreaTrigger semantics,
  binary level data details, CGF `0x18` postAB semantics.
- **Heightmap header parser 🔄** — `heightmap.dat` header
  (size/unit/sector/water/max-height/vegetation layer)
  cross-validated across all 11 level archives. Remaining:
  sector sample decoding, `.bai` navigation data.
- **Streaming `.pak` access 🔄** — file-backed archive open
  (tail + central directory upfront, seek-read extraction),
  byte-equal differential vs memory mode on the real
  `GameData.pak`. Heightmap sector-sample encoding probed
  again this round and remains unresolved (documented).
- **`.bai` areas parser 🔄** — navigation-area polygons from
  `areasmission0.bai` (1089 areas on island, walk-validated to
  the section end). Remaining: later `.bai` sections
  (modifiers/roads/hide/world nodes), heightmap samples.
- **`.bai` roadnav paths 🔄** — road path polylines from
  `roadnavmission0.bai` (8 paths/131 points, exact-EOF walk).
  Remaining: other `.bai` sections/variants, heightmap samples.
- **CGF mesh groups 🔄** — multi-mesh splitting at `0x17`
  declarations with group-scoped geometry accessors (trooper
  oracle walk: 170 chunks, repeated declaration/stream groups).
  Remaining: `0x18` chunk, helper-node section, skinning, LOD
  ordering semantics.
- **Body↔character collision 🔄** — `physics::resolve_sphere_aabb`
  (sphere vs entity feet-AABB; nearest-face push-out when the centre is
  inside, restitution/friction reflection) is applied by
  `Simulation::step` after the backend and the damaging-projectile
  check. Characters stay kinematic (not moved), the body owner is
  excluded, and contacts emit `Contact { other: entity }` telemetry.
- **Motor/breakable joints 🔄** — hinge motor target rates and
  breakable distance joints (per-tick impulse limits, snapshot
  v15). Remaining physics: swept TOI, inert body↔character
  collision.
- **`.bai` navigation modifiers 🔄** — `parse_navigation_modifiers`
  for the section after areas (42-byte post-name header +
  f32x3 points; 15 records on island, 1 on core, exact walks).
  Remaining `.bai`: sections after the modifiers (flight/path/
  shape records), mine's variant layout, heightmap samples.
- **`.bai` unified nav section 🔄** — `parse_nav_section`
  (count word + type-tagged records sharing the 42-byte
  header layout); exact walks on island (19), core (19), and
  mine (55) — supersedes the earlier mine-divergence note.
  Remaining `.bai`: tail ForbiddenArea/path/shape sections.
- **`.bai` tail chain 🔄** — `parse_areas_tail` /
  `parse_path_section` / `parse_shape_section` after the
  unified nav section; exact-to-EOF chain on island and mine.
  Core's post-tail sections are forcefield/scout-path formats
  (next bullet).
- **`.bai` core forcefield/scout sections 🔄** —
  `parse_forcefield_section` (38 records, f32×7 + points) and
  `parse_scout_path_section` (3 trailed paths) complete core's
  chain to a lone trailing zero u32.
- **`.bai` fnav parser 🔄** — `parse_fnav` (8-word header +
  fixed 32-byte nodes + edge-pair list), exact-EOF oracle walk
  on all eight shipped levels; island + core differentials.
  Remaining: areas follow-on sections, heightmap samples.
- **CGF material trailing field 🔄** — `MaterialInfo` gains the
  payload+276 f32 (1.0/0.0 across 1507 sampled `0x14` chunks,
  all invariably 408-byte payloads). `0x18` probed across all
  island brushes: alignment shifts between files, still raw.
- **CGF GlobalRange chunk 🔄** — `global_range()` interprets
  the `0x0E` chunk (52-byte payloads, name at +8; surveyed
  over 797 chunks). `0x18` re-probed (518 files, no size
  correlation) and still raw.
- **CGF 0x18 decomposition 🔄** — `physics_chunk_infos()`
  (universal header invariants + minimal-228 flag + minimal
  tail word at +224, constant 1 over 509 payloads + embedded
  stream-0 copy offset/count/trailer length + trailer leading
  triples (30 entries / 9 unique on trooper) + universal
  pre-region unit quaternion (words 11..15, all classes) +
  minimal-class words 8..10/15..17 (15..17 = bbox center in
  sampled brushes) and word18 (≈ enclosed volume: exact for
  box-like brushes, ≤ bbox volume fleet-wide);
  "other" payloads embed no verbatim/permuted/coordinate/
  f16/i16-quantized/quaternion-rotated patterns (unresolved)); trooper
  subclass embeds a verbatim stream-0 copy
  (`795+14·verts` @ `162+2·verts`, not fleet-general per a
  432-file census). Subtype internals remain raw.
- **CGF 0x0D chunk 🔄** — `chunk_d_infos()` (16-byte header +
  derived-stride records; surveyed over 39 payloads; Hunter +
  Barnes differentials). Note: tubePose's `0x0D` directory/
  repeat mismatch makes the strict parser reject that file.
- **CGF bone names (0x05) 🔄** — `bone_names()` parses the
  NUL-separated skeleton name lists (56–90 names on humanoid
  rigs; Harry differential). Companion `0x03` bone records
  (152-byte stride) uninterpreted; several skeleton files are
  rejected by the strict header check (documented).
- **QUIRKS.md 🔄** — legacy peculiarities classified
  (reproduced / corrected / documented-only) with evidence
  pointers; `AGENTS.md` gained parallel-delegation rules.
- **CGF bone records (0x03) 🔄** — `bone_records()` (152-byte
  records; index/parent/child-count/name-CRC32 verified over
  449 records; Harry differential). Delegated research probe,
  independently re-verified before integration.
- **FSB3 audio banks 🔄** — `cryoxide_core::fsb` container
  parser + PCM16-cluster decode (compressed samples → `None`);
  census + trolly/weapons_pcm differentials via streaming pak.
- **Heightmap sections 🔄** — `parse_heightmap_sections`
  (S1/A/B named-record chain after the header; samples live in
  the unresolved afterB region). Delegated probe, independently
  re-verified; independent verification subagent PASS 5/5 on
  the bone-record/FSB round.
- **FSB cluster-A IMA (provisional) 🔄** — `fsb::decode_ima()`
  (64-sample blocks, lo-first nibbles, stereo 4-byte-word
  channel interleave verified 1010/1010; ~2% header-pred
  drift, not bit-exact). PCM cluster remains the exact path.
- **FSB cluster-B MP2 framing 🔄** — `mp2_frame_count` walks
  MPEG-1 Layer II frames (160 kbit/s @ 44.1 kHz identified);
  decode deferred pending an MDCT decoder.
- **Heightmap afterB quadtree 🔄** — `parse_after_b_nodes`
  (AABB node stream, u16 leaf samples decoded via per-node
  minH/scale; supersedes the marker-walk framing).
- **CGF skeleton view 🔄** — `skeleton()` joins `0x03` records
  to `0x05` names by CRC-32 (destroyed names stay `None`);
  `.chr`/`.cal` animation census in flight.
- **CHR skeletons + CAL maps 🔄** — `skeleton_chr()` (ACDC
  bone records/names, CRC-joined) and `cal::parse_cal`
  (clip→`.caf` mapping text). CAF track decode is next.
- **CGF skin lists 🔄** — `skin_lists()` parses `0xAAFC0004`
  per-bone vertex lists (exact length identity over 8,450
  census chunks; Harry differential).
- **CAF animation tracks 🔄** — `caf_tracks()` decodes
  `0xCCCC000D` tracks (smallest-three quaternion rotations,
  f32 translations, u8/u16 times; length-validated over the
  35,061-track census). Older `.caf` generation unparsed.
- **CAF track sampling 🔄** — `rotation_at()` slerp +
  `translation_at()` lerp over decoded tracks (playback
  foundation; not yet applied to meshes in the app).
- **CAF↔skeleton join 🔄** — `caf_track_bone_indices()` maps
  tracks to bones by CRC-32; CHR rest-transform probe in flight
  (needed for FK pose evaluation).
- **CHR rest transforms 🔄** — `chr_rest_bones()` (global rest
  affines at ACDC0000+264) + `rest_local_matrices()` (FK-ready
  local rest pose via CRC-joined parents).
- **FK pose evaluation 🔄** — `evaluate_pose()` globals from
  rest locals + sampled CAF tracks (absolute-local semantics
  verified vs rest locals); app playback wired (PosedHarry).
- **Skin weights + LBS 🔄** — `skin_weights()` (stream-9
  {bone[4],weight[4]} records, sums pinned at 255) and
  `skinned_positions()` (exact global bones via
  `unified_skin()` ACDC0005+0006 join — palette blocker resolved;
  app posed-mesh wiring done: PosedHarry in cryoxide_app).
- **Heightfield sampling 🔄** — `height_at()` bilinear query
  over afterB leaf grids (edge continuity synthetic + real) +
  `rasterize_grid()` whole-map fill (exact vs `height_at` on
  62,500 real points).
- **ash Vulkan bootstrap 🔄** — `cryoxide_vk`: instance + device
  (RADV RX 580, Vulkan 1.4.354), offscreen clear pass with exact
  pixel readback, and X11 swapchain presenting real frames
  (3-frame test) + depth-tested textured terrain pipeline presented
  in the swapchain AND in the app's own window via
  RawHandleWrapper (terrain/brushes/props are now ash-ONLY: Bevy
  duplicate meshes removed) as a CONTINUOUS presenter (persistent
  swapchain/pipeline/buffers, terrain + all brushes per frame,
  resize recreation; Bevy PBR still presents the rest of the app;
  ADR-0).
- **ash transparent pass 🔄** — second blended pipeline with depth
  writes disabled (`create_grid_pipeline_dynamic_transparent`); water
  volumes are uploaded through `Presenter::set_transparent_geometry`
  and drawn last at alpha 0.45 (excluded from the shadow pass). The
  depth-write differential is readback-tested
  (`transparent_pass_does_not_write_depth`).
- **ash per-material draws 🔄** — the presenter holds one texture and
  descriptor set per material and draws the static world per index
  range (`set_geometry_ranges`, validated against the index buffer and
  texture count). The app resolves the single brush CGF material
  (`editor/objects/grid`) through its `.mtl` to
  `textures/defaults/defaultnoUVs.dds`, decodes it with the core DDS
  decoder, and uploads terrain+props / brushes as separate ranges. A
  two-texture draw is readback-verified
  (`per_material_ranges_bind_their_own_texture`). Only diffuse maps are
  applied; ranges are not depth-sorted.
- **Alpha-path selection parity 🔄** — `cryoxide_core::render_state`
  ports the alpha-blended draw-path condition from the decompiled
  `CryRenderD3D10 FUN_380a6d20` (gated by `r_UseAlphaBlend` for pass
  6); the C reconstruction in `analysis/reconstruction/alpha_path.c`
  is the oracle for a 32-row truth-table differential. The exact D3D10
  blend/depth descriptor words remain unrecovered (documented).
- **Mode-descriptor adoption parity 🔄** — decompiled the display-mode
  family (`FUN_381c86c0`/`84f0`/`6650`/`8f80`/`91d0`) and ported
  `adopt_mode_desc` into `cryoxide_core::swapchain`; a C
  reconstruction in `analysis/reconstruction/adopt_mode_desc.c` is the
  oracle (3 explicit vectors + a 2000-case digest, matched exactly).
  Best-mode selection (`FUN_381c8f80`) is ported as
  `select_best_mode` (same digest-matched oracle), and the
  post-selection fill (`FUN_381c8890` + closest-mode `FUN_381c6de0`)
  as `fill_mode_desc`; the `FUN_381c91d0` wrapper remains.
- **Impact decals 🔄** — fire raycast drops normal-oriented scorch quads
  (bounded FIFO store, per-frame mesh); placement is read-only.
- **Sorted transparent draws 🔄** — water volumes merged far-to-near
  from the camera (painter's order), test-pinned.
- **Scoped mutation sample 🔄** — tools/mutation_sample.py: anim 8/8,
  physics 7/8 (CCD-cap survivor is an equivalent mutant — swept TOI
  covers it); combined 15/16, not a whole-crate score.
- **Distance LODs 🔄** — props with real `_lodN` siblings (14 entities)
  swap baked meshes by camera distance (80/200 m, ±10% hysteresis);
  brushes/merged props have no LOD data and stay merged.
- **True locomotion blending 🔄** — full-body Helena (164 bones) joins
  idle/walk/run clips; three-clip skin blend driven by the player
  locomotion state. Harry keeps idle<->rest (no clips for his rig).
- **Facial morphs + lip-sync 🔄** — ACDC0002 decoded (89 named targets,
  exact walk); morphs applied pre-skin; jaw/pucker weights driven by
  the music RMS envelope (sine fallback before music loads).
- **Animation state machine 🔄** — Idle/Walk/Run/Airborne with
  hysteresis in core anim; enemy presentation bob driven by sim
  velocity/grounded (deterministic, replay-tested).
- **Equipment attachments 🔄** — muzzle/grip sockets on the viewmodel
  (core, analytic tests), sim-driven grip pouch visibility (grenade
  inventory), helmet box on posed Harry's head bone.
- **Bump/normal maps 🔄** — Sobel height→normal conversion in core
  (analytic tests), per-vertex tangents on Bevy meshes, `Normalmap`/
  `Bumpmap` references from `.mtl` resolved and bound as linear normal
  textures (real grid.mtl references neither — asserted).
- **First-person viewmodel 🔄** — `CameraRig::viewmodel_position`
  (view-space offsets following rendered yaw/pitch incl. recoil/shake)
  drives a Bevy viewmodel entity (receiver+barrel boxes), hidden while
  driving/in menus; cardinal-angle analytic tests.
- **Exact camera/controller oracles 🔄** — closed-form tests for camera
  smoothing/bob/FOV recurrences, an independent SplitMix64 shake-stream
  reproduction, gravity+friction trajectory (terminal velocity),
  jump ballistics (1.0 m apex, tick-9 landing) and the water recurrence.
  These remain analytic-class evidence in the fidelity matrix.
- **Save/load + checkpoints 🔄** — F5/F9 quick slot, console
  `save`/`load [slot]`, `slots` listing and `transition [slot]`
  (checkpoint-and-reload cycle) over `config/saves/` FPS1 files;
  round-trip, tamper rejection and slot listing are tested.
- **Exact physics oracles 🔄** — body–body swept-TOI Gauss-Seidel
  asymmetry fixed (partner now advances to contact); loose bounds in
  elastic/rolling/damping/CCD tests tightened to closed-form values;
  multi-substep ballistic closed form added.
- **Bevy/wgpu primary renderer 🔄** — world, dynamic entities and water
  are Bevy `Mesh3d`/`StandardMaterial` (DDS diffuse textures, vertex
  colors, CGF per-vertex UVs), `Camera3d` + directional shadows; the ash
  backend is archived to `archive/cryoxide_vk` (ADR-5) and removed from
  the workspace/runtime. Smoke: full island presents with no errors.
- **Runtime pivot (HL2-RS philosophy) 🔄** — `ROADMAP.md` reorganized
  around 11 playable milestones; developer console added (`` ` `` toggles,
  typed commands `help/clear/fov/sens/volume/pause/resume/quit`, bounded
  log); Bevy's 3D world presentation retired (UI camera is `Camera2d`,
  ash is the only 3D presenter). Fidelity criteria v2 separates
  self-oracle / reconstructed parity / independent runtime evidence:
  overall independent verification is **8.8%** vs 30.1% verified-level.
- **Start menu (P4) 🔄** — start menu gates the sim until Enter;
  Tab pause menu; no settings screen yet.
- **Cursor grab policy 🔄** — grab only on click, Escape releases,
  menu releases (tested decision helper).
- **Full map in app 🔄** — FULL island terrain (4096² at 2 m)
  in the sim + decimated render mesh, all 103 brushes placed
  from layer files with AABB colliders, player spawn at a real
  Solid, CE→Bevy coordinate mapping with a conjugation-law
  test. `ROADMAP.md` reorganized into 16 dependency-ordered
  phases.
- **Ogg/Vorbis container 🔄** — `ogg::parse_ogg()` (page walk
  + CRC validation + Vorbis ID header).
  Setup header fully parsed (`parse_vorbis_setup`: 44
  codebooks Kraft-complete, 2 floors/residues/mappings/modes,
  oracle-matched); synthesis primitives (floor curve, window,
  IMDCT, overlap-add) implemented and perfect-reconstruction
  tested; residue/VQ walk matches the probe; end-to-end PCM
  driver (coupling, dot product, hybrid windows, granule trim)
  verified by granule length on a real file (coupling scale
  inferred). Stream-start priming (the first block's left
  half-window) is discarded, matching GStreamer at lag 0 with
  cos/gain 1.0000 and max_diff 1.4e-7.
- **MP2 frame parsing 🔄** — `decode_mp2_frames()` now
  extracts codewords with libmad allocation tables
  (accounting closes exactly; synthesis deferred).
- **MP2 joint stereo + speech 🔄** — `decode_mp2_stream()`
  for loose `.mp2`; joint-stereo shared-band sample stream
  fixed (207-file English.pak census exact-to-EOF).
- **MP2 dequantization 🔄** — codeword extraction re-enabled
  with libmad tables (accounting closes exactly, granule-major
  order) + `Mp2Band::dequantized()` subband samples; filterbank
  synthesis remains deferred.
- **Swept TOI CCD 🔄** — `swept_sphere_toi()` slab solver wired
  into `step_simple` (TOI clamp + reflect + remainder advance;
  beyond-cap thin-wall differential passes).
- **Old-generation CAF 🔄** — `parse_old_caf()` for the
  Objects.pak `.caf` generation (EOF directory, 28-byte track
  records, bone-name chunk; exact fleet walk over 71
  files/1,552 tracks, 1546 CRC-joined) +
  `evaluate_pose_old_caf()` FK (translation cm÷100 verified
  vs rest locals; euler convention parameterized, DEFAULT
  jerkiness-inferred).
- **Screenshot-driven presentation fixes 🔄 (2026-12-14)** — traced
  through asset→decode→upload→binding→UV→material→shader with
  controlled probes at each stage (not guesses):
  1. *Magenta terrain* was the AutoTest placeholder texture itself
     (39% magenta texels, measured); switched to the real terrain
     layer — which silently failed to decode because
     `plains_grass_green.dds` is uncompressed BGRA32. Core DDS now
     decodes uncompressed 8/16/24/32-bit via channel masks
     (Python-oracle FNV `0xbed91630` pinned; delegated probe,
     independently re-verified).
  2. *Flat terrain* had two stacked causes: Bevy's default image
     sampler clamps to edge (world-scale UVs sampled only border
     texels) and the loader kept level 0 only. Uploads now
     synthesise a box-filter mip chain and bind a REPEAT/linear
     sampler with anisotropy 8.
  3. *Magenta brushes* were the editor placeholder
     `defaultnoUVs.dds` ("No UV Map" lettering) bound as the brush
     diffuse; it is now skipped (flat .mtl tint + vertex colors).
  4. *Pure-black shade/viewmodel* (pixel 2,2,2) was a units bug:
     AmbientLight brightness 0.7 cd/m² against a 4000-lux sun
     (Bevy default is 80). Now 350.
  5. Boxes shared 8 corners with a single up-normal — now 24
     split-corner verts with per-face normals + CCW-winding test;
     viewmodel vertex colors brightened, scale 0.75→0.55.
  6. Props no longer wear the terrain grass texture. Per-prop
     .mtl resolution then landed (below). Demo vehicle is now a
     yawed body+cabin+wheels
     presentation placed ahead-left of spawn instead of a blue
     slab at the camera. Gradient sky dome (unlit, unfogged,
     camera-following; far plane raised to 20 km) replaces the
     flat clear color. Before/after pixel evidence in
     `VERIFICATION.md` (purple px in window: 60064→0).
- **Per-prop .mtl materials 🔄 (2026-12-14)** — new
  `cryoxide_app::prop_materials` resolver (delegated probe,
  independently re-verified): CGF material name → .mtl in
  GameData/Objects paks or loose Editor files → params + diffuse
  .dds (`.tif`→`.dds` twins searched across Textures/Objects/
  GameData paks — census showed most Objects diffuse paths resolve
  inside Objects.pak itself; placeholder diffuses skipped).
  `build_world_meshes` buckets props per resolved material
  (budget: 96 distinct textured); LOD props carry their material
  too. Binary-XML .mtl unsupported.
- **Per-subset prop materials + ocean 🔄 (2026-12-14)** —
  `0x17` MeshSubsets decoded in core (16-byte header + 36-byte
  records, exact length identity; MatID → effective materials
  via library-root chunk-id lists, tubePose differential pinned);
  `.mtl` parser now structures `<SubMaterials>` (per-child own
  textures; previously last-wins + merged — the bug); resolver
  gained `resolve_sub(root, child)` with root fallback. App
  splits merged props per subset span into material buckets
  (measured: 194 resolved materials, 62 textured, 136 buckets,
  0 unresolved verts; a bare-child-name regression in the
  fallback path was found by count and fixed root-first).
  Island ocean: heightmap water level (100 − terrain shift) as
  a translucent surface quad + sim swimming region over the
  full terrain extent (spawn sits ~0.7 m above it; visible as
  the blue wedge intersecting sub-100 m terrain in screenshots).
- **Subset-texture census + fixes 🔄 (2026-12-14)** — why only
  62/194 subset materials were textured, measured two ways (pak
  census: DXT1 5991 / DXT5 5103 / uncompressed 378 / missing 396 /
  **zero BC7-DX10**; runtime counters in the resolver, logged at
  startup): selection was child=103 fallback=11 root=80 and
  texture outcomes ok=62 **no_diffuse=132** not_found=0
  unsupported=0. Env-gated debug (`CRYOXIDE_MAT_DEBUG=1`) split
  that 132 into ~86 diffuse-less library ROOTS (whole-prop
  fallback picked the empty root; diffuse lives on children) and
  ~37 Nodraw proxy/collision children. Fixes: roots fall back to
  their first diffuse-bearing child (`effective_selected`), and
  Nodraw subsets/LOD props are no longer rendered at all (789
  spans skipped — previously drawn as phantom grey geometry).
  Textured-material budget raised 96→160 (measured demand 148).
  Result: **148/194 textured**, 102 buckets, 0 unresolved verts;
  remaining 46 untextured = nodraw (skipped) + few diffuse-less.
  One resolver test re-pinned to the new root semantics.
- **Vegetation presentation 🔄 (2026-12-14)** — survey first:
  no vegetation instances in mission XML (3657 entities, none
  veg-classed), no vegetation files in level.pak; placement data
  lives in the heightmap vegetation layer (encoding still
  unresolved) behind surface-type → VegetationGroup GUID refs.
  Playable step: the three sim vegetation instances are now
  spawn-relative (were at the world origin, ~2 km from the
  player) and presented as REAL island models — banana tree
  (`Bananatree_med_a.cgf`, group-0 geometry under its largest
  subset's material, trunk tint provisional) and round-leaf
  bushes (`RL_bush_a.cgf`, 1.6× presentation scale) — with
  alpha-cutout materials and health-scaled transforms
  (trampling visibly crushes the bush, screenshot-verified).
  Core gained `subsets_in_range` so multi-group models with
  sentinel subsets in later groups (banana tree) still yield
  their usable first group (differential-pinned).
- **Scene transitions 🔄 (2026-12-14)** — `scene island|demo`
  console command + `CRYOXIDE_AUTO_SCENE` automation hook:
  two-phase (prepare/apply) transition builds a fresh sim for
  the target scene (terrain, colliders, nav, enemies, vehicle,
  water, vegetation via shared `populate_scene_sim`), swaps
  presentation (old `SceneMesh` entities despawned, new static
  world spawned via the factored `spawn_static_scene`), and
  carries player health/inventory across (position re-anchored
  at the target spawn). Island↔demo (level1/procedural)
  round-trip headless-tested; runtime-verified island→demo by
  screenshot + log (`scene Demo prepared in 62ms … complete
  (carried hp=100 medkits=2 grenades=2)`). Mission flow and
  decal raycasts are island-gated in the demo scene.
- **Vegetation-tail probe + audio verification 🔄 (2026-12-14)**
  — heightmap tail measured (2.95 MB second quadtree-like stream;
  8192³ root, ~115 B records, instance-like floats, zero zlib;
  S1 = 128-entry vegetation type table) but not decoded — verdict
  recorded with evidence, demo instances remain. Second dedicated
  decode session falsified float-record strides and plain-AABB
  node headers (615 hits tail-wide); core's 24 KB tail (empty veg
  layer) identified as the Rosetta stone for a future session.
  Third session cracked ground-cover triple sectors (above);
  packed tree sectors probed (consistent `13`+2-triple+packed
  pattern after grass sectors; encoding unresolved).
  Audio: fixed
  cue samples never loading (AssetPlugin pointed at the
  workspace `assets/`; 4 → 0 load errors), measured cue
  telemetry (Land/Jump vol/pan at ticks) on a host that does
  expose ALSA/PipeWire devices; human audibility and feel
  verification remain blocked on a human session (documented).
- **Vegetation tail partially decoded + cover spawned 🔄
  (2026-12-14)** — dedicated decode session cracked the
  ground-cover sectors: 12-byte f32 position triples in runs
  (sector headers 24 B `{count,0,f32,0,f32,packed}` verified at
  multiple sites; known island instance `(1313.87, 3132.15,
  101.08)` differential-pinned). Core gains
  `vegetation_instances()` + `after_b_stream_end()` (island:
  6,610 instances / 45 headed runs; core: 4 — its tail is the
  Voxel section). Runtime spawns 2,246 of them in the spawn
  patch as merged `frozen_nicegrass_green_m` cover (1.5×
  presentation scale, alpha-cutout, two-sided). Packed
  (tree) sectors + per-instance rotation/scale/type remain
  undecoded — documented, not guessed. Also fixed in passing:
  Bevy `wav` feature enabled (cue samples previously panicked
  the audio system once they actually loaded).
- **Typed vegetation octree decoded + spawned 🔄 (2026-12-14)**
  — decompiled the loader (`FUN_301a7f40` octree + payload
  processor `FUN_301a5330` record types) and implemented
  `vegetation_octree_instances`: self-validating pre-order walk
  (33 B node headers, typed payloads) reaching exact EOF —
  island 38,387 type-2 instances across 111 S1 types (trees,
  bushes, rocks) with authored scales; runtime spawns them
  per-type in-patch (spawn valley legitimately has none within
  1.4 km). Packed block-2 payloads (284 B tag-14 chunks) and
  per-instance rotation remain open; hash yaw used.
- **Distance clouds spawned 🔄 (2026-12-14)** — type-14 records
  (71 B) decoded in core (`vegetation_clouds`: 27 island clouds
  ending exactly at the octree start, section-B cloud materials)
  and spawned as soft-blend quads between decoded endpoint
  pairs (provisional vs engine billboarding; placement log +
  test assert, sky crop indistinct at altitude).
- **Save/load UI 🔄 (2026-12-14)** — pause menu gains a
  CHECKPOINTS section (slots 1–9 with tick/corrupt/empty
  states, selection marker, save/load notices): 1–9 select,
  S saves, Enter loads (and closes), F5/F9 quick slot retained.
  Slot listing is frame-cached (67 MB island snapshots made
  per-frame listing stall the refresh — caught by screenshot).
  Screenshot-verified end to end (select slot 3, save, notice +
  tick shown, slot file written). Type-2 rotation source also
  probed this cycle: flags word is per-type (not yaw), second
  triple is the instance bbox max corner — hash yaw retained.
- **Terrain streaming 🔄 (2026-12-14)** — the render patch
  (257×257 @ 8 m, extracted as `build_terrain_patch`) now
  rebuilds around the player when they travel >768 m from the
  patch centre (44 ms measured; `CRYOXIDE_PATCH_TRIGGER_M`
  override for automated runs). Authoritative heightfield was
  always full-island; only presentation streamed. Cover/typed
  vegetation stay static per scene (documented).
- **Vegetation streaming 🔄 (2026-12-14)** — ground-cover and
  typed instances now follow the terrain patch: raw decoded
  instances + model geoms are retained (`VegStreamData`) and
  re-merged for the new centre on every patch rebuild
  (runtime-verified: cover 2246→3017 on recenter, 242 ms
  total hitch). Typed entities spawn even when empty in the
  initial patch so later streams can fill them.
- **Independent heightmap oracle 🔄 (2026-12-14)** — Python
  spec reimplementation of header/sections/afterB walk +
  leaf height_at matches exactly on island/core/fleet
  (node-stream hashes + 4,800 samples). Terrain-heightmap
  0% → 25% independent; overall 31.8% → 33.5%.
- **Independent environment oracle 🔄 (2026-12-14)** — Python
  spec reimplementation of trampling, water buoyancy and
  destruction/debris matches the sim over 300/600/400-tick
  scenarios. Environment 0% → 75% independent; overall
  28.5% → 31.8%.
- **Independent AI-navigation oracle 🔄 (2026-12-14)** —
  Python spec reimplementation of grid build + A* +
  perception matches exactly (2 grids, 52 path queries,
  30 perception cases). AI-navigation 0% → 33.3%
  independent; overall 26.3% → 28.5%.
- **Independent rigid-body oracle 🔄 (2026-12-14)** — float64
  Python reimplementation of the physics backend (substeps,
  swept TOI, contacts, spin, sleep) matches on 3,320
  body-states across drop/wall/pair/CCD/sleep-wake scenarios.
  Physics 0% → 83.3% independent; overall 19.1% → 26.3%.
- **Independent vehicle oracle 🔄 (2026-12-14)** — float64
  Python bicycle-model reimplementation matches the Rust
  vehicle on 1,200/1,200 ticks (turns/brake/reverse/mixed dt/
  surface steps). Vehicles 0% → 50% independent; overall
  16.9% → 19.1%.
- **Independent camera oracle 🔄 (2026-12-14)** — float64
  Python reimplementation of the rig spec (incl. SplitMix64
  shake) matches the Rust rig on 600/600 scripted ticks
  (smoothing/FOV/bob/recoil/trauma/dip/forward/eye). Camera
  0% → 66.7% independent; overall 14.6% → 16.9%.
- **Independent controller oracle 🔄 (2026-12-14)** — Python
  float64 reimplementation of the integrator spec matches the
  Rust sim on 1,020/1,020 ticks across flat/wall/step/slope
  scenarios. Controller subsystem 0% → 60% independent;
  overall independent verification 10.5% → 14.6%.
- **Independent raycast oracle 🔄 (2026-12-14)** — combat
  raycasts now INDEPENDENT_RUNTIME: first-principles Python
  oracle (`tools/raycast_oracle.py`, slab + bilinear bisection)
  agrees with Rust on 400/400 fixture rays. Overall
  independent verification 8.8% → 10.5% (combat 0% → 25%).
- **Water-wave node setters decompiled 🔄 (2026-12-14)** —
  type-12 class = CWaterWaveRenderNode (Ghidra via constructor
  + vtable): word43 = registry id (unique, test-pinned), tail
  = 56 B struct at obj+0xa0 (file floats map to slots 3..13),
  builder works in matrix-local space over the raw points —
  CPU geometry is exactly our verified ribbon; wave
  displacement/UVs are shader-side (documented provisional).
- **Type-2 field32 decoded 🔄 (2026-12-14)** — view distance
  = 0.155×byte40×scale×S1tail6×CGFheaderBboxDiag (implied
  diag constant per type to 1e-7; ratio = tail6×31/60 on 80
  probed types, permanent differential on ≥70). Type-9
  field32 probed approximate-only (editor diag lost in AABB
  padding) — carried raw.
- **Typed-vegetation placement bug fixed 🔄 (2026-12-14)** —
  type-2 positions are world-absolute; the decoder's
  node_min addition misplaced all 38,387 instances (0 in
  spawn patch → now 19,444 island-wide in-patch, 12,229
  spawned after per-type caps; nearest to spawn 6 m).
  Screenshot shows the forest at spawn. Also solved:
  field32 = 0.3×byte40×bboxDiag view distance (exact on
  types 1/12/14); clouds/decals/strips keep their groups
  (flat fallback) when the textured-material cap is hit.
- **Type-12 ribbons verified 🔄 (2026-12-14)** — entry stream
  is a triangle strip over duplicated cross-sections; ribbon
  quads between unique sections reproduce its non-degenerate
  triangles exactly (diagonal B_k–A_{k+1}; differential test
  synthetic + all 24 real strips = 244 quads). Replaces the
  provisional foam quads; only UV scaling remains provisional.
- **Octree layers stream with terrain 🔄 (2026-12-14)** —
  type-9 decals, type-1 statics and type-12 strips rebuild on
  patch recenter from retained records/geoms (island-wide
  groups, tagged entities spawn even when initially empty).
  Runtime: decals 562→671, statics 640→645, strips 736→774 on
  one recenter (490 ms total hitch incl. terrain+vegetation).
- **Static objects + shoreline strips 🔄 (2026-12-14)** —
  type-1 records decoded (132 B: world bbox, position ==
  matrix translation, row-vector 3×4 affine at +71 with
  uniform scale, section-A model idx @127, section-B material
  idx @119; convention differential: transformed-bbox err
  0.67–15 m vs transposed always worse) and spawned merged
  per (model, material) — 640 in spawn patch, 91 groups.
  Duplication check: only 38/1774 within 0.6 m of a mission
  entity — heightmap statics, not mission props. Type-12
  decoded in core (24 shoreline strips, matrix @+47,
  +43 is an id word NOT a position, B[19] ocean material,
  976 absolute entry positions; 19/24 in spawn patch) and
  spawned as ribbon quads (see Type-12 ribbons bullet).
- **Static decals spawned 🔄 (2026-12-14)** — type-9 records
  decoded (bbox corners, centre, orthonormal basis, material
  byte; unit-basis verified 1101/1101) and spawned as merged
  quads per section-B material (562 in spawn patch,
  screenshot-visible). Type-2 rotation source probed to a
  negative: no per-instance yaw in the record (flags are
  per-type; second triple is bbox max) — hash yaw retained.
- **Launchable executable 🔄**
  `cryoxide` Bevy binary: window, PBR ground/boxes from
  `assets/level1.txt`, directional+ambient light, player capsule,
  first-person camera (mouse-look, cursor lock on click), WASD/Space
  queued into the authoritative sim, static-AABB collision in core.
  Smoke-verified: loads level (6 boxes), creates window on Vulkan
  (RADV RX 580), stays running until externally timed out (12s),
  no leftover process.

## Test evidence (latest full run)

```text
cargo test --workspace
  cryoxide_app:    61 passed  (… + collision-proxy detection/placements, frontend nav/screen-sync/labels/script tests)
  cryoxide_bevy:   3 passed  (FixedUpdate step + PostUpdate projection)
  cryoxide_core:  444 passed  (… + destruction chains, nav smoothing, anim oracle ×2, audio D1/D2 regression, snapshot header probe, window config, pak index, DDS DX10/mips, parented mission entities)
  integration:     8 passed  (minigoal2: determinism, differential, replay, properties, fuzz)
  total:          516 passed, 0 failed
```

CLI evidence (in `analysis/fixtures/`):
`scenario tick=300 entities=6 fingerprint=0x3f44345cbafa674d`;
`replay PASS`; `diff IDENTICAL`; `fuzz seed=7 iterations=2000 panics=0`.

Mutation experiment: gravity sign flip → `gravity_and_ground_clamp`
failed as expected (y=10.5 vs 0.0); reverted; test passes.

## Partial / provisional (documented, not exact)

- Collision: substepped axis-separated AABB + point-sampled ramps
  with grounded step-up (snapshot v6, `step_height` config,
  anti-tunnelling tests); no swimming, slope velocity projection,
  or sliding tuning yet.
- Camera: deterministic `CameraRig` (smoothing, speed FOV, grounded
  bob) integrated in the app; no recoil/shake/landing-dip yet, and
  camera state is not part of authoritative snapshots (mouse stream
  recording is future work).
- Input: sampled in `FixedUpdate`; ordering vs the sim step is
  unordered (≤1 tick latency). See `KNOWN_ISSUES.md`.

## Not implemented yet

Rigid-body physics, terrain/heightfields, weapons/interaction,
inventory, vehicles, AI/navigation, destruction, water/vegetation,
animation, audio, UI/menus, and legacy proprietary asset loaders.
See `IMPLEMENTATION.md` and `ROADMAP.md` for the prioritized order.

## SDK reference build: native Linux client runs (2026-12-15)

- **Original-sdk client launched via gamescope**: `tools/sdk_build/`
  now also builds `cryrenderd3d9.so` (DIRECT3D9 variant, DXSDK headers
  + minimal COM shim) linked against DXVK-native `libdxvk_d3d9.so`,
  a native D3DX9 compat layer (CTAB parser validated on retail
  bytecode, 35/35 tests), an SDL2 launcher owning the single window,
  and the SDL2-ported `LinuxInput`. The client boots, creates the
  D3D9 device on RX 580 (RADV), loads `Multiplayer/IA/Armada` from
  retail data, and runs the steady loop under
  `gamescope --backend headless` (in-sandbox) — see
  `tools/sdk_build/DXVK_D3D9.md` for the desktop launch command.
- Dedicated server likewise loads Armada to steady state (NULL
  renderer) after the `fopenwrapper_basedir` absolute-path fix and
  case-insensitive `_findfirst64` directory resolution.
- **Known limitation (documented, not hidden)**: a latent
  use-after-free in the shader-cache recompile path (`mfPostLoadFX`
  reads a freed selector, masked upstream by the pool allocator)
  crashes the plain build at Fallback shader load; the five
  shader-parser TUs are built with ASAN in the client build until
  that engine bug is fixed. `D3DXCompileShader` is stubbed
  (cache-first design; SM2/3 HLSL compiler remains open).
- This is reference-build tooling only: no CryOxide Rust behavior
  changed, no fidelity claim made or altered. Evidence is runtime
  logs under `tools/sdk_build/` (gamescope headless + direct X11).

## Frontend display settings (2026-12-16)

- The Rust frontend OPTIONS screen now has RESOLUTION, WINDOW MODE
  (FULLSCREEN / BORDERLESS / WINDOWED) and ASPECT RATIO rows next to
  FOV/sensitivity/volume/shadows/vsync. Values persist in
  `config/settings.cfg` (`resolution`, `window_mode`, `aspect_ratio`)
  and are applied to the Bevy window (size + mode) when they change.
- The resolution row cycles only through modes matching the selected
  aspect ratio (same filter numbering as the SDK client's
  `r_AspectRatio`: 0 any, 1 5:4, 2 4:3, 3 16:10, 4 16:9, 5 21:9);
  changing the aspect ratio snaps the current resolution into the new
  filter. 21:9 uses a 0.06 tolerance because real 21:9 panels are
  2.37-2.39 (2560x1080, 3440x1440).
- `tools/frontend_oracle.py` and `analysis/fixtures/frontend_oracle.txt`
  were regenerated for the extended settings text/rows.
- Evidence: `cargo test -p cryoxide_app` 73 passed, 0 failed;
  `python3 tools/architecture_check.py` 0 violations.
- Cutover action: the Main screen has a LAUNCH SDK CLIENT row. It
  spawns the C++ client with the selected display settings
  (`+r_Fullscreen/+r_Width/+r_Height/+r_AspectRatio/+r_Borderless`) and
  `+map <level>` so the client's Flash start menu is bypassed. Path and
  level come from `CRYOXIDE_SDK_CLIENT` / `CRYOXIDE_SDK_MAP` (defaults:
  the linux-gcc-release client and `island`). The command line is a pure
  function (`sdk_client_args`) covered by a unit test.
