# ARCHITECTURE.md — authoritative architectural specification

Status: **mandatory** (adopted 2026-12-15, ADR-11). Every agent and
subagent must read this file plus `AGENTS.md` before modifying code.
Conflicts between this file and older notes in `IMPLEMENTATION.md` /
`docs/` are resolved in favour of this file; unrelated verification
and compatibility requirements elsewhere remain in force.

## Source-first implementation evidence (mandatory)

The CryENGINE2 SDK source tree (provenance, version posture and
license limits in `SOURCE_MAP.md`) is the primary evidence for
subsystem semantics. Implementations cite SDK file:line for
constants, layouts and ordering; where the SDK snapshot (newer
than retail build 6156) disagrees with assets/binaries, the
discrepancy is recorded and resolved with binary/runtime evidence.
No guessed constants where source evidence exists. The mapping
of record is `SOURCE_MAP.md` + `source_map.json`; subsystem
boundaries and dependency rules below are unchanged by the
evidence source.

## Principles

- **Authoritative simulation ≠ presentation.** `cryoxide_core` owns
  state and fixed-step rules; Bevy/rendering/audio/UI only *project*
  state and *queue inputs* (`InputFrame`). Presentation must never
  write authoritative state directly.
- **Deterministic by construction:** integer tick accounting
  (`FixedClock`), seeded SplitMix64 RNG (snapshotted), no wall-clock
  or HashMap-iteration order in sim results, `f32` without fast-math.
  Simulation time, rendering time and wall-clock time are separate
  domains; only sim time drives authoritative state.
- **Observable everywhere:** every state transition emits telemetry;
  snapshots (`FPS1`) are byte-stable and diffable; recordings
  (`FPSR`) replay input scripts from an initial snapshot.
- **Explicit ordering:** sim step order is documented in
  `Simulation::step` and must not change silently (any change is a
  versioned decision with fixtures reviewed).
- **Playability first:** architecture exists to accelerate playable
  runtime work. No speculative frameworks; Bevy-provided behaviour is
  not rewritten without measurable justification.

## Subsystem map (mandatory boundaries)

| Subsystem | Home (current → target) | Owns | Must not |
|---|---|---|---|
| Core | `cryoxide_core` (math/rng/config/ids/telemetry) | time, RNG, shared types | depend on anything |
| Runtime | `cryoxide_bevy` scheduling + `cryoxide_app` composition | fixed-step scheduling, command/event queues, lifecycle | own gameplay rules |
| World | `cryoxide_core::{sim,terrain,level,vegetation}` (sim.rs decomposition, Phase 6) | entities, terrain, spatial queries, streaming data | render |
| Physics | `cryoxide_core::{physics,vehicle}` | collision, bodies, joints, vehicles | render/audio |
| Assets | `cryoxide_core::{pak,dds,cgf,mtl,fsb,ogg,bai,heightmap,…}` + app-side resolver/materials (Phase 3) | formats, archive indexing, decode, cache keys | mutate sim state |
| Animation | `cryoxide_core::{anim,cgf,caf}` + app presentation | skeletons, poses, blending | own gameplay state |
| AI | `cryoxide_core::{ai}` | navigation, perception, behaviour state | render |
| Scripting | `cryoxide_core::{flow}` | deterministic FlowGraph execution, objectives/tokens | use wall-clock |
| Gameplay | `cryoxide_core::{sim,combat,inventory}` (sim.rs decomposition) | movement rules, combat, abilities, equipment | depend on Bevy |
| Rendering | `cryoxide_app` (Bevy/wgpu) | meshes/materials upload, lighting, camera presentation | write sim state |
| Audio | `cryoxide_core::audio` (cues) + app playback | decode (core), spatial playback (app) | advance sim |
| UI | `cryoxide_app::frontend` module (Phase 2) | menus, HUD, console, settings screens | write sim state (queued inputs only) |
| Application | `cryoxide_app::main` + plugin composition | startup, config, subsystem wiring | contain subsystem internals |
| Tools | `cryoxide_tools`, `tools/*.py`, `analysis/` | replay/diff/fuzz, oracles, Ghidra/Unicorn harnesses | ship in the game binary |

Crate creation is **not** required for symmetry: subsystems start as
modules inside the owning crate and are promoted to crates only when
dependency direction or independent testability demands it.

## Dependency rules (enforced)

1. Dependency direction is one-way:
   `cryoxide_core ← cryoxide_bevy ← cryoxide_app`;
   `cryoxide_tools → cryoxide_core` only.
2. `cryoxide_core` has **zero** external dependencies and no
   Bevy/rendering/audio/UI types (ADR-1). Licensed dependencies may be
   added elsewhere (app/bevy layers) when beneficial.
3. Cross-subsystem communication uses typed interfaces: queued
   `InputFrame`s in, telemetry events + immutable state projections
   out. No shared mutable globals; no presentation→sim writes.
4. No circular dependencies. No duplicated state ownership: exactly
   one owner per piece of authoritative state (the `Simulation`).
5. `tools/architecture_check.py` (Phase 10) mechanically verifies
   rules 1–3 textually (Cargo manifests + import scans); CI-style
   invocation is `python3 tools/architecture_check.py`.

## Asset management rules

- One resolution path: pak index (`PakArchive` O(1) entry index) →
  typed decode (`dds`/`cgf`/`mtl`/…) → decoded cache
  (`WorldMaterials` textures/materials in app) → instantiated Bevy
  resources. No subsystem re-opens archives or re-decodes ad hoc.
- Normalized entry names (case/slash-insensitive index) are the
  canonical keys; duplicate-name policy is first-entry-wins (pinned
  by tests).
- Diagnostics are typed: `NotFound`, `UnsupportedDxgiFormat(n)`,
  `Truncated`, … — never silent fallbacks presented as success.
  Fallback usage (e.g. `.mtl` tint retention, generated menu
  backdrop when `menu_bg.crmb` is absent) is logged/documented.
- Async loading (Phase 8) may fill the decoded cache off-thread but
  applies results to authoritative state only at deterministic
  tick boundaries.

## Restructuring phases (binding sequence; see ROADMAP.md)

1. Audit (module inventory, dependency graph, state ownership).
2. Decompose `cryoxide_app/src/main.rs` into focused modules
   (frontend/UI, hud, console, scene/world build, materials,
   input/camera glue, audio hooks, screenshot hooks, settings).
3. Centralize asset resolution/caching in the app (single
   `WorldMaterials`-style owner; no repeated pak opens).
4. Separate world construction (sim population) from
   render-resource creation (meshes/materials upload).
5. Explicit runtime scheduling contracts (already: `Time<Fixed>`
   timestep = one tick; document every ordering constraint).
6. Decompose `sim.rs` into controller/combat/AI/vehicle/scripting/
   world submodules behind the same `Simulation` facade.
7. Consolidate snapshot/replay/RNG/event ordering (single owning
   modules; version bumps only with regenerated fixtures).
8. Async loading + streaming/memory-lifecycle optimisation.
9. Verification tooling isolation (Ghidra/Unicorn/oracles already
   under `tools/` + `analysis/`; keep out of the binary).
10. Automated boundary enforcement (`tools/architecture_check.py`
    + tests), kept green in every batch.

Each phase lands as verified checkpoints: debug+release build,
full tests, replay/snapshot checks where touched, launched-binary
screenshot inspection, docs updated in the same commit.

## Crate structure (current)

| Crate | Role | Depends on |
|---|---|---|
| `cryoxide_core` | Pure-Rust simulation: math, RNG, config, sim, snapshots/recordings, telemetry, scenarios, analysis records | *(nothing)* |
| `cryoxide_bevy` | Bevy plugin: `FixedUpdate` steps sim (one queued `InputFrame`/tick), `PostUpdate` projects positions to `Transform` | `cryoxide_core`, `bevy_app/ecs/math/transform` 0.17 |
| `cryoxide_tools` | `cryoxide-headless` CLI: scenario/replay/diff/fuzz | `cryoxide_core` |
| `cryoxide_app` | Windowed executable `cryoxide`: level-asset loading, rendering, first-person input/camera, frontend UI | `cryoxide_core`, `cryoxide_bevy`, `bevy` 0.17 |

## Simulation (`cryoxide_core::sim`)

- `Simulation`: config, RNG, tick counter, entities (feet position,
  velocity, health, radius/height, facing, alive, grounded), static
  AABB colliders, telemetry events; terrain is `Arc<Heightfield>`.
- `step(InputFrame)` contract (deterministic order, see
  `Simulation::step_inner`): tick++ → player jump/accel/damage →
  per-entity gravity+friction, axis-separated (X, Z, Y) AABB
  collision, ground/terrain clamp → AI/vehicles/flow → death
  transition. Player = first entity present.
- `FixedClock`: scaled-integer accumulator; any partitioning of a
  whole-microsecond total into frames yields identical tick counts.

## Bevy integration (`cryoxide_bevy`)

- `SimWorld(Simulation)` resource, `InputQueue(VecDeque<InputFrame>)`
  resource, `SimEntity(EntityId)` marker component.
- `FixedUpdate`: `step_sim` pops one queued input (or zero) and steps
  once. `PostUpdate`: `project_transforms` copies sim positions into
  Bevy `Transform`s.
- `cryoxide_app` sets Bevy `Time<Fixed>` timestep = `1/tick_rate_hz`
  so one `FixedUpdate` == one sim tick; its input system also runs in
  `FixedUpdate` (unordered vs `step_sim` — at most one tick latency;
  documented in `KNOWN_ISSUES.md`).

## Serialization

- Snapshot (`FPS1` magic preserved; current version in
  `snapshot.rs`): header, full config, entities (incl.
  radius/height/facing), colliders, CRC-32 trailer. Corruption,
  truncation, bad version, and absurd counts are errors, never panics.
- Recording (`FPSR`): config-bearing initial snapshot + per-tick
  inputs + expected final FNV-1a fingerprint; `verify_replay` re-runs
  and compares.
- Config: strict `key = value` text (`config/engine.cfg`), canonical
  serialization round-trips bit-exactly.

## Testing seams

Headless by design: scenario generation, snapshot diffs, telemetry
JSONL, replay verification, parser/loader fuzzing, and Bevy schedule
tests (`World::run_schedule`) all run without a display. See
`TESTING.md` and `docs/`. Architectural compliance is verified by
`tools/architecture_check.py`.
