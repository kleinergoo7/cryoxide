# ARCHITECTURE.md

## Principles

- **Authoritative simulation ≠ presentation.** `cryoxide_core` owns
  state and fixed-step rules; Bevy/rendering/audio/UI only *project*
  state and *queue inputs*.
- **Deterministic by construction:** integer tick accounting
  (`FixedClock`), seeded SplitMix64 RNG, no wall-clock/HashMap order in
  sim results, `f32` without fast-math.
- **Observable everywhere:** every state transition emits telemetry;
  snapshots (`FPS1`, v15) are byte-stable and diffable; recordings
  (`FPSR`) replay input scripts from an initial snapshot.

## Crate structure

| Crate | Role | Depends on |
|---|---|---|
| `cryoxide_core` | Pure-Rust simulation: math, RNG, config, sim, snapshots/recordings, telemetry, scenarios, analysis records | *(nothing)* |
| `cryoxide_bevy` | Bevy plugin: `FixedUpdate` steps sim (one queued `InputFrame`/tick), `PostUpdate` projects positions to `Transform` | `cryoxide_core`, `bevy_app/ecs/math/transform` 0.17 |
| `cryoxide_tools` | `cryoxide-headless` CLI: scenario/replay/diff/fuzz | `cryoxide_core` |
| `cryoxide_app` | Windowed executable `cryoxide`: level-asset loading, rendering, first-person input/camera | `cryoxide_core`, `cryoxide_bevy`, `bevy` 0.17 (full) |

## Simulation (`cryoxide_core::sim`)

- `Simulation`: config, RNG, tick counter, entities (feet position,
  velocity, health, radius, height, alive, grounded), static AABB
  colliders, telemetry events.
- `step(InputFrame)` contract (deterministic order): tick++ → player
  jump/accel/damage → per-entity gravity+friction, axis-separated
  (X, Z, Y) AABB collision, ground-plane clamp → death transition.
  Player = first entity present.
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

- Snapshot v15 (`FPS1` magic preserved): header, full config, entities
  (incl. radius/height), colliders, CRC-32 trailer. Corruption,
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
`TESTING.md` and `docs/`.
