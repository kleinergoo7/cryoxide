# Simulation subsystem

`cryoxide_core::sim` — the authoritative fixed-step world.

- **Clock:** `FixedClock` scaled-integer accumulator; frame times are
  whole microseconds, tick counts are partition-invariant.
- **Step order (contract):** tick++ → player jump/accel/damage →
  gravity+friction, axis-separated (X, Z, Y) AABB resolution, ground
  clamp → death transition. Events emitted per transition with ticks.
- **Entities:** feet position, velocity, health, radius/height
  capsule-as-AABB, alive/grounded flags. Player = first entity.
- **Colliders:** static AABBs registered via `add_collider`
  (validated finite, min ≤ max).
- **Determinism:** integer RNG state is part of snapshots; no
  wall-clock, no hash-iteration order in step logic.

Movement is substepped (≤ radius/2 per substep, cap 16) against
static boxes and ramps: grounded entities step up ledges up to
`config.step_height`, and ramps are point-sampled at the entity
centre (uphill snap within step height, downhill snap-down).
Known limits: no swimming or slope velocity projection yet (see
`KNOWN_ISSUES.md`). Tests: unit tests in `sim.rs` (gravity, landing,
wall blocking, anti-tunnelling substeps, step-up success/refusal,
ramp climb/descent, jump gating, death-once, input validation) plus
property invariants in `tests/minigoal2.rs`.
