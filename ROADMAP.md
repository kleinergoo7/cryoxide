# ROADMAP.md — runtime-first playable milestones

Philosophy: **playable, integrated runtime development** (HL2-RS model).
Progress is measured by demonstrably working end-to-end scenarios, not by
isolated function ports, synthetic test counts or nominal completeness.
`reverse-engineering-testing-guide.md` remains the supporting
methodology for analysis and verification; authorized decompilation is
used to recover relevant semantics, then implemented idiomatically in
Rust/Bevy with native Linux x86-64 + Vulkan/ash.

Evidence levels per item: *inferred → implemented → tested → verified*
(`FIDELITY.md`); evidence classes (self-oracle, reconstructed parity,
independent runtime, formal) are tracked by `tools/fidelity.py`
(criteria v2). Independent verification is the only externally
validating class.

## Fidelity model (criteria v3, non-compensatory)

A subsystem's accepted fidelity is its **lowest applicable dimension**; the
project's accepted fidelity is the **lowest required subsystem**. Dimensions:
implementation completeness, decompilation analysis, structural understanding,
behavioral, visual, audio, asset compatibility, numerical, physics, temporal,
animation, runtime integration, gameplay completeness, test coverage, mutation
testing, independent verification, edge cases, quirks, performance, stability.
Unknown/unmeasured behavior earns **zero** credit; averages never qualify a
milestone. A threshold (10/25/50/75/90/95/100%) is reached only when every
applicable dimension of every required subsystem reaches it **and** the runtime
acceptance gate (launch + inspect the executable: screenshots, telemetry,
differential tests) passes. Non-applicable dimensions need a documented
justification. `tools/fidelity.py` computes the authoritative accepted score and
the upper bound; `fidelity.json` keeps historical snapshots untoched.

Status key: ✅ working · 🔄 partial · ⏳ pending · ⛔ blocked.

---

## M1. Startup, main menu, settings, loading screens, developer console
**Goal:** the player can launch, navigate menus, change settings, watch a
staged load, and open a console.
- ✅ Windowed app, start menu gating the sim, Tab pause menu.
- ✅ Settings screen (FOV/sensitivity/volume) persisted to
  `config/settings.cfg`, clamped on load.
- ✅ Staged startup overlay (brushes, mission props/flow, characters) with
  the start menu gated on completion.
- ✅ Developer console (`` ` `` toggle, typed commands, bounded log).
- 🔄 Key rebinding (`bind`/`binds` console commands, persisted); full
  settings-screen rebinding UI pending.
- ✅ Checkpoint slots (1–9, `config/saves/`), `slots` listing, `transition` save-and-reload cycle; F5/F9 quick slot.
- ✅ Scene transitions between the two loaded scenes (`scene
  island|demo`, player health/inventory carried over, fresh sim
  per scene); ✅ terrain-patch streaming around the player
  (768 m trigger, 44 ms rebuild measured); ⏳ further scenes.
- ✅ Save-slot UI in the pause menu (CHECKPOINTS list, 1-9
  select, S save, Enter load; F5/F9 quick slot retained).

## M2. Authorized asset loading and complete environment presentation
**Goal:** every authorized asset class the engine claims loads and is
presented.
- ✅ `.pak`/ZIP64 + inflate, CGF/CHR/CAF, DDS, `.mtl`, WAV, FSB, Ogg,
  heightmap, `.bai`, level XML, FlowGraphs, game tokens.
- ✅ Full island terrain 4096², 103 brushes, mission props, water plane,
  shadows, transparent pass, per-material texture ranges.
- ✅ Primary renderer is Bevy (wgpu/Vulkan): terrain/brushes/props are
  `Mesh3d` + `StandardMaterial` with decoded DDS diffuse textures and
  per-vertex colors/UVs; dynamic and translucent water meshes refresh
  per frame. The ash backend is archived (`archive/cryoxide_vk`, ADR-5).
- 🔄 Material application: diffuse maps + .mtl parameters (tint/opacity/
  specular/shininess/emissive mapped to StandardMaterial) on terrain,
  brushes (placeholder diffuse deliberately skipped) and props
  (per-subset splitting via MeshSubsets/MatID + submaterial .mtl
  selection, cross-pak .dds twins; 194 resolved / 148 textured /
  102 buckets, Nodraw proxy subsets skipped); no bump/normal
  maps on props or CryEngine shader parameters yet. Island
  ocean plane + swim region included.
- 🔄 Bump/normal maps: Normalmap direct + Bumpmap Sobel conversion,
  tangents generated; grid.mtl itself references neither.
- 🔄 LODs: _lodN sibling props swapped by distance (14 entities);
  brushes/merged props have no LOD data.
- 🔄 Transparent draws sorted far-to-near (per water volume).
- ✅ Decals: impact quads from fire raycasts (bounded store).
**Next:** material parameters on the Bevy material path.

## M3. Player exploration, camera, movement, collision
**Goal:** first-person traversal of the island feels and measures right.
- ✅ Substepped AABB collision, step-up, ramps, slope projection, swept
  clamp, swimming; camera smoothing/FOV/bob/recoil/shake/landing dip with
  recorded replay.
- 🔄 Verified only against self-oracle tests; exact per-tick closed forms
  and an independent camera recurrence oracle are missing.
**Next:** closed-form jump/friction trajectories and camera recurrence
differential (see VERIFICATION audit recommendations).

## M4. Interactive doors, objects, physics entities, environmental systems
- ✅ Rigid bodies with contacts/CCD/sleeping/joints, destructible
  colliders, water regions (incl. island ocean + swim region),
  vegetation trampling with real-model presentation near spawn,
  body↔character contacts.
- ⏳ Interactive doors/buttons/usable objects; structural collapse;
  nav-mesh rebuild after destruction; ramp surface for bodies.
**Next:** a door entity driven by FlowGraph input + player interaction.

## M5. Animated characters, equipment, viewmodels, attachments
- ✅ Skeleton/rest/FK pose evaluation, skinning, posed Harry/chicken,
  procedural enemy locomotion.
- 🔄 First-person viewmodel: box receiver+barrel following the rig
  (recoil/shake included), hidden while driving.
- 🔄 Equipment attachments: muzzle/grip sockets + sim-driven grip pouch;
  helmet on posed Harry head bone. More equipment pending.
- ✅ Animation state machine + true 3-clip blending (Helena idle/
  walk/run by player state); Harry blends idle<->rest.
- ✅ Morph targets decoded (ACDC0002) + audio-driven lip-sync
  (music RMS envelope -> jaw/pucker weights).
- ⏳ Euler-convention verification.
**Next:** equipment attachments on the viewmodel/characters.

## M6. Entity-driven scripting, triggers, objectives, sequences
- ✅ FlowGraph parse (94 graphs) and deterministic execution of a node
  subset; entity world resolving id/name → position; objective HUD;
  game tokens.
- 🔄 ~7 of dozens of node classes; `AreaTrigger` is behavioral only.
- 🔄 Spatial `AreaTrigger`: same-named shape geometry (76/175 triggers)
  drives enter/leave from the player position; remaining triggers have
  no geometry in the mission XML (behavioral only).
- ⏳ Interactive sequences, objectives lifecycle.
**Next:** resolve AreaTrigger area entities and implement enter/leave.

## M7. Functional gameplay, NPC behavior, navigation, vehicles
- ✅ AI perception/A*/patrol/chase/melee, nav grid, inventory/abilities,
  hitscan + projectile combat, primary fire wired end to end, vehicles
  with driving/enter/exit, pickups.
- 🔄 Bounded: two demo enemies, planar vehicles, no squads/hearing.
**Next:** a complete combat encounter scenario (spawn, engage, reward).

## M8. Facial animation, lip sync, character choreography
- 🔄 Morph targets decoded + applied (jaw/lip demo cycle);
  audio-driven lip sync and choreography pending.

## M9. Integrated audio, acoustics, sound events
- ✅ WAV/FSB/MP2/Vorbis decode, spatial cues, full-track music playback.
- ⛔ Audibility unverified (no output device); `.fev` events pending.
**Next:** `.fev` event parsing; audibility needs a device.

## M10. Scene transitions, checkpoints, save/load, persistent state
- ✅ Snapshot v15 (`FPS1`), recording v16 (`FPSR`), replay/diff CLI.
- ✅ Checkpoint slots + same-scene transition cycle; scene
  transitions island↔demo with player carry-over.
- ✅ Save/load UI (pause-menu checkpoint slots).
- ✅ Terrain + all vegetation/octree-layer streaming around
  the player (patch rebuild incl. cover/typed/decals/statics/
  strips, ~490 ms hitch).
- ⏳ Forward-compat policy.

## M11. Progressive graphical, physical, numerical, behavioral fidelity
- ✅ Evidence-based matrix with independent-verification tracking;
  MP2 vs FMOD, Vorbis vs GStreamer (lag 0), DDS/pak/inflate vs Python,
  CPU detection vs `Game.log`.
- 🔄 Largest gaps: character-controller, camera, combat, vehicles,
  environment (0% independent); physics and terrain self-oracle only.
- 🔄 Performance baseline measured (debug: 20×30k ticks ≈143 ms);
  scoped mutation sample 15/16 over anim.rs+physics.rs.
- ⏳ Human feel verification.
**Next:** exact closed-form assertions for physics/camera/controller.

---

## Source-first rewrite (mandatory, 2026-12-15)

All milestone work is now source-derived: each subsystem is
reimplemented from CryENGINE2 SDK semantics (see `SOURCE_MAP.md`)
in dependency order — CGF/heightmap formats (done: Q-CGF-3/4,
Q-HM-1 resolved), FlowGraph node library (328 classes; pure
logic/math batch done), character controller + physics constants
(`CryPhysics` + GameDll actor), vehicles, AI perception/nav,
animation blending, audio bank exactness, material/shader
semantics. Each slice lands with source-backed oracle
differentials and runtime screenshot verification; provisional
implementations are labelled until replaced. Architecture phases
below remain binding for how the code is organised.

## Architectural restructuring (mandatory sequence, 2026-12-15)

Binding phases from `ARCHITECTURE.md` (ADR-11). Each phase lands in
verified batches (build + full tests + launched-binary inspection +
checkpoint), interleaved with milestone work above by impact:

1. Audit module/dependency/state-ownership inventory. *(in flight)*
2. Decompose `cryoxide_app/src/main.rs` → frontend/UI, HUD,
   console, scene/world build, materials, input/camera glue,
   audio hooks, screenshot hooks, settings modules.
3. Centralize asset resolution/caching (single owner; no repeated
   pak opens/decodes; typed diagnostics preserved).
4. Separate world construction from render-resource creation.
5. Explicit runtime scheduling contracts (document/enforce
   ordering; sim/render/wall-clock separation).
6. Decompose `sim.rs` (controller/combat/AI/vehicles/scripting/
   world) behind the `Simulation` facade.
7. Consolidate snapshot/replay/RNG/event-ordering modules.
8. Async loading + streaming/memory-lifecycle optimisation.
9. Verification tooling isolation (Ghidra/Unicorn/oracles/tools).
10. Automated enforcement: `tools/architecture_check.py` + tests,
    green in every batch from first delivery onward.

## Immediate queue (executed in this order)
1. Developer console (M1).
2. Fidelity evidence classes + versioned criteria (M11) — done in
   criteria v2; keep snapshots versioned.
3. Exact-value physics assertions from the independent audit (M11).
4. Camera smoothing/shake independent oracle (M3).
5. Spatial `AreaTrigger` from the recorded area linkage (M6).
6. Material parameters on the Bevy path (M2).
7. First-person viewmodel (M5).

## Mapping from the previous phase roadmap
| old phase | runtime milestone |
|---|---|
| P1 bootstrap/Vulkan/input/config | M1, M2 |
| P2 filesystem/assets | M2 |
| P3 scenes/terrain/entities/lighting/collision | M2, M3 |
| P4 frontend/settings/loading/pause | M1 |
| P5 player/camera | M3 |
| P6 physics | M4, M11 |
| P7 skeletons/animation | M5 |
| P8 gameplay/equipment/inventory/HUD | M7 |
| P9 scripting/entities/objectives | M6 |
| P10 AI/navigation | M7 |
| P11 vehicles | M7 |
| P12 destruction/water/vegetation | M4 |
| P13 advanced Vulkan rendering | M2, M11 |
| P14 audio | M9 |
| P15 saves/persistence | M10 |
| P16 integration/verification | M11 |
