# PROJECT_AUDIT.md — technical baseline (read-only audit)

Date: 2026-12-14. Method: direct inspection of source, manifests, docs,
tests and runtime behavior; no implementations were modified. Measured
facts are marked **[measured]**; interpretations **[inferred]**;
planned work **[planned]**. Companion generated data:
`fidelity.json` (matrix), `VERIFICATION.md` (per-mini-goal evidence).

Independent read-only cross-check (separate subagent, same day):
**PASS on all six checked items with zero mismatches** — 5-crate
roster, 29,085 LoC with the exact per-crate split, dependency
versions, 370 passing / 0 failing tests matching the `#[test]`
counts, absence of CI config, `fidelity.json` (20 snapshots,
89.5% / 30.4%), and the guide sha256.

## 1. Project structure

Workspace root `cryoxide/` (5 crates, 29,085 lines of Rust **[measured]**):

| crate | role | LoC |
|---|---|---|
| `cryoxide_core` | authoritative simulation + all legacy format parsers; **zero dependencies** | 24,794 (incl. 157-line integration test) |
| `cryoxide_app` | windowed Bevy executable `cryoxide` (presentation, input, HUD, asset spawning) | 2,554 |
| `cryoxide_vk` | direct Vulkan via `ash` (P13) | 1,302 |
| `cryoxide_bevy` | thin Bevy ECS/schedule integration (`FpsEnginePlugin`) | 175 |
| `cryoxide_tools` | headless CLI `cryoxide-headless` (scenario/replay/diff/fuzz) | 260 |

Largest core modules: `sim.rs` 3,969, `cgf.rs` 4,530, `snapshot.rs` 1,534,
`bai.rs` 1,420, `fsb.rs` 1,346, `camera.rs` 1,069, `physics.rs` 1,096,
`level.rs` 942, `heightmap.rs` 855, `swapchain.rs` 687, `pak.rs` 548,
`flow.rs` 549, `cvar.rs` 552, `dds.rs` 586.

Docs: `README.md`, `AGENTS.md`, `GOAL.md`, `ROADMAP.md` (16 phases),
`ARCHITECTURE.md`, `PROGRESS.md`, `ANALYSIS.md`, `IMPLEMENTATION.md`,
`TESTING.md`, `VERIFICATION.md`, `COMPATIBILITY.md`, `QUIRKS.md`,
`KNOWN_ISSUES.md`, `DECISIONS.md`, `CHANGELOG.md`, `HANDOFF.md`,
`FIDELITY.md`, plus `docs/` (16 subsystem notes) and `analysis/`
(records, schemas, fixtures, traces, decompilation exports).

## 2. Technology stack

- Rust, edition 2021, MSRV 1.81 **[measured, workspace.package]**.
- Bevy **0.17** (app: full `bevy`; bevy crate: `bevy_app/ecs/math/transform` 0.17) **[measured]**.
- Direct Vulkan: `ash` **0.38**, `naga` **31.0.1** (wgsl-in, spv-out), `x11-dl` **2** (cryoxide_vk) **[measured]**.
- Platform: Linux x86-64 only (approved divergence, `DECISIONS.md` ADR-0). No external physics library.
- Profiles: `dev` debug=true; `release` lto=thin. No CI configuration files in the repo **[measured]**.

## 3. Architecture

- **Simulation/presentation boundary:** `cryoxide_core` contains no rendering,
  Bevy, audio or UI types (`AGENTS.md` rule). `Simulation` owns entities,
  colliders, rigid bodies, joints, vehicles, AI agents, waters, vegetation,
  pickups, terrain and an event stream; it is stepped by a fixed integer
  clock with a seeded SplitMix64 RNG.
- **Bevy integration:** `cryoxide_bevy::FpsEnginePlugin` inserts `SimWorld`,
  `InputQueue`, `SimPaused`; a FixedUpdate system drains one `InputFrame`
  per tick and steps the sim; PostUpdate projects entity positions to
  `Transform`s.
- **App:** presentation-only systems (camera rig from sim state, HUD text,
  immunity-free mesh followers, menus) plus asset loading (pak/heightmap/
  layers/mission/archetypes/characters/textures).
- **Snapshot/replay:** `snapshot.rs` serializes full state (`FPS1`,
  version 15, CRC-32) and recordings (`FPSR`) with expected fingerprints;
  `cryoxide-headless` exercises scenario/replay/diff/fuzz.
- Data flow: pak files → core parsers → plain Rust structs → app spawns
  Bevy entities / sim state; inputs flow app → `InputFrame` → sim →
  projection; telemetry/events flow sim → app surfaces.

## 4. Rendering

- **Presenting renderer:** Bevy 0.17 PBR via wgpu on Vulkan (RADV RX 580,
  Mesa 26.2.8) **[measured from logs]**. Terrain mesh is decimated from the
  4096² field (≤512² verts); brushes/characters are plain colored Standard
  Materials with DDS textures only on characters.
- **`cryoxide_vk` (ash, parallel path):** instance + physical-device
  selection (discrete-GPU preference); offscreen clear-pass readback with
  exact pixels; X11 window/surface + swapchain + clear-pass present
  (3-frame test); depth-tested indexed triangle pipeline (WGSL compiled to
  SPIR-V by naga) with per-vertex color; `grid_mesh` terrain builder;
  app probe renders 33×33 heightfield grid offscreen (96×96,
  7,422/9,216 terrain pixels on the real island field) **[measured]**.
- **Limitations:** the app's terrain/brush/mission pass is NOT routed
  through ash; no depth in the presented app path beyond Bevy's; no
  textures/lighting/materials in the ash path; separate device per call.

## 5. Asset pipeline

- `pak.rs`: ZIP/ZIP64 central-directory reader, memory + streaming
  `open_file` (multi-GB paks without full load); `inflate.rs` in-tree
  DEFLATE (stored/fixed/dynamic), CRC-checked against real archives.
- `cgf.rs`: CGF/CHR containers, streams 0/1/2/5/6/8/9, mesh groups, bbox,
  materials (submaterial ids), GlobalRange, `0x18` mass properties and
  class/A/B layout, bone names/records, skeleton, CHR rest matrices, skin
  lists/weights, unified skin, LBS, CAF tracks, FK pose, old-gen CAF.
- `dds.rs` (DXT1/3/5 all mips), `mtl.rs` (XML material subset),
  `wav.rs`, `fsb.rs` (PCM16 exact, IMA exact framing, MP2 bit-exact
  synthesis), `ogg.rs` (container + Vorbis ID only), `terrain.rs`,
  `heightmap.rs` (header, sections incl. fleet variant, afterB nodes,
  rasterize), `bai.rs` (areas/nav paths/forcefields), `level.rs` (level
  descriptors, mission entities, archetypes, FlowGraphs, game tokens),
  `cal.rs`.
- **No caching layer** beyond in-process structs; the app re-opens paks
  and re-parses per subsystem at startup **[measured]**.

## 6. Gameplay

- Player: AABB character controller with substepping, swept clamp,
  step-up, ramps + slope projection/gravity/static-friction stick, water
  swim **[tested]**. Camera rig with smoothing/FOV/bob/recoil/shake/
  landing dip/record-replay **[tested]**.
- Physics: sphere rigid bodies, contacts, rotation, sleeping, joints,
  CCD (statics/ground/bodies) **[tested]**. No body↔character contacts.
- Combat/equipment: raycasts, hitscan, projectiles, inventory stacks,
  dash/surge, pickups **[tested]**; no weapon firing in the app.
- Animation: procedural sampler, CAF FK/LBS for posed characters in the
  app, old-CAF posing (euler convention inferred) **[tested]**.
- AI: perception/memory/A*/patrol/chase/melee **[tested]**, two app enemies.
- Vehicles: planar bicycle model, enter/exit, static collision
  **[tested]**; one demo vehicle.
- Environment: destructibles/debris, water, vegetation trample
  **[tested]**.
- Scripting: FlowGraph executor for ~7 node classes with value
  propagation, real-edge tests; HUD objective from executed tokens.
- UI: HUD line, Tab pause menu. No start menu/settings/loading screen.
- Audio: decode paths (MP2 verified); spatial cue playback in app, not
  audibly verified. Persistence: snapshot/recording/replay CLI.

## 7. Analysis infrastructure

- Authorized binaries in the parent `extracted/` tree; pristine
  CrySystem.dll in `backup-originals/`.
- Ghidra 12.2 headless at `/mnt/hdd/tools/ghidra_12.2_PUBLIC` (JDK 25);
  export scripts in `analysis/decompilation/`.
- Evidence: function inventories + sampled pseudo-C for Crysis64.exe (32),
  CrySystem.dll (5,375), CryRenderD3D10.dll (5,595); `functions.json`
  with evidence levels (inferred vs differential_passed); traces,
  schemas, fixtures under `analysis/`.
- Runtime observations: `Game.log` differentials (CPU detection,
  swapchain); FMOD synthesis identified by disassembly + native
  execution of the authorized DLL.

## 8. Testing

- **[measured]** `cargo test --workspace`: **370 passed, 0 failed**
  (core 337 + 8 integration, app 17, bevy 3, vk 5).
- Coverage: core **91.57% lines** (`cargo-llvm-cov` v0.9.4, measured
  earlier; not re-run this audit).
- Fidelity matrix: **89.5% completeness / 30.4% verified fidelity**,
  16 documented quirks, 20 historical snapshots.
- Real-file differentials run against the extracted game when present
  and skip-with-log otherwise; synthetic tests always run.

## 9. Runtime status

- **Working [measured]:** windowed app on Vulkan; full 4096² island
  terrain in sim + mesh; 103/103 brushes at real placements; 400 mission
  props (123 distinct models); posed Harry + chicken; HUD; objective from
  FlowGraph execution; ash device, offscreen clear/grid renders, X11
  swapchain present.
- **Partial:** FlowGraph subset; mission prop cap; vehicle/destruction/
  environment depth; audio playback (inaudible headless).
- **Provisional:** old-CAF euler convention; IMA shift-vs-exact rounding;
  slope μ_s constants; planar vehicle model.
- **Untested:** human interactive feel; audio audibility; app windowed
  loop coverage.
- **Missing:** ash-routed app terrain pass; start menu/settings/loading;
  Vorbis decode; body↔character physics; full AI/vehicles/destruction.

## 10. Technical debt

- Monolithic core files (`sim.rs` 3,969, `cgf.rs` 4,530) mix many concerns.
- Near-duplicated app loaders (`PosedHarry`/`PosedChicken`) and repeated
  pak re-opening (e.g. `load_solid_placements` called twice).
- Hard-coded asset search paths (`../extracted/game/Game`) in the app.
- Per-call Vulkan device creation in `cryoxide_vk` (no shared context).
- Fidelity data is hand-curated inside `tools/fidelity.py` (a code file,
  not data); mutation score still unmeasured.
- Full suite ≈40 s, dominated by real-file fleet sweeps.
- No CI; no cargo.lock review policy; MSRV 1.81 unverified against bevy
  0.17's actual MSRV.

## 11. Development progress

Phases (ROADMAP.md): P1–P3 strong (vertical slice playable); P2 nearly
complete; P5–P8, P10–P12, P14 deep-but-partial; P4/P9/P13/P15 partial;
P16 continuous. Blockers: none hard; subagent rate limits occasionally
interrupt delegated probes; human interaction unavailable headless.
Priorities by fidelity: MP2/Vorbis audio (75%), character/camera verified
levels, `0x18` remaining internals, old-CAF euler, ash terrain routing.

## 12. Reuse opportunities (evaluation only, nothing integrated)

Facts checked via web search (2026-12-14):
- **Avian** (`avianphysics/avian`, Apache-2.0): ECS-driven 2D/3D physics
  for Bevy. Candidate to replace/back the hand-written sphere solver;
  our solver is snapshot-deterministic, so migration would need a
  determinism audit.
- **Pumicite** (`dust-engine/pumicite`, Apache-2.0): "a Vulkan rendering
  framework for Bevy that preserves direct, low-level GPU control" —
  directly relevant to P13 (ash path with Bevy ECS).
- **Dust Engine** (`dust-engine/dust`, MPL-2.0): voxel GI research
  renderer (Rust/Vulkan/Bevy) — reference for Vulkan resource patterns.
- **HL2-RS** (`kvalls/hl2-rs`, MIT): experimental Rust/Bevy HL2
  reconstruction with owned assets — architectural precedent for a
  Source-style game layer over our core.
- **Flo**: not identified in the search results; needs explicit
  evaluation before any reuse claim.
All are external projects with different licenses (Apache-2.0, MIT,
MPL-2.0): any reuse needs a license review; nothing is integrated.
