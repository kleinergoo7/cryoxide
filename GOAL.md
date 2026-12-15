# GOAL.md — CryOxide objectives and acceptance criteria

## Objective

Autonomously develop **CryOxide**, a Rust/Bevy FPS engine with advanced
sandbox gameplay and authorized legacy asset compatibility, following
`reverse-engineering-testing-guide.md` as the mandatory methodology.

Start from the smallest functional engine — launching, loading
authorized external assets, rendering basic geometry/environments,
basic player movement and collision — and progressively expand asset
formats, terrain, materials, animation, physics, movement, camera,
gameplay, abilities, vehicles, AI, navigation, destruction,
environmental interaction, audio, rendering, and UI through
independently implemented, continuously verified subsystems.

## Acceptance criteria (per mini-goal)

A mini-goal is complete only when:

1. Its interfaces and observable state are defined in docs/code.
2. Synthetic, boundary, and (where applicable) differential/stateful
   tests exist and pass headlessly (`cargo test --workspace` green).
3. Intermediate states (snapshots/telemetry/trajectories) are compared,
   not only final outputs.
4. Discrepancies found are fixed or recorded in `KNOWN_ISSUES.md` /
   `VERIFICATION.md` as unresolved — never silently approximated.
5. `PROGRESS.md`, `VERIFICATION.md`, `HANDOFF.md` are updated with
   measured evidence (test counts, commands, outputs).
6. The executable still launches (no mini-goal may leave the tree
   unbuildable).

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

## Architectural objectives (mandatory, 2026-12-15)

CryOxide is developed as a modular, deterministic, independently
testable engine (see `ARCHITECTURE.md` for the authoritative spec):
authoritative simulation runs without Bevy/window/GPU/audio; Bevy
is presentation + input collection + scheduling glue only. Every
mini-goal additionally requires: subsystem boundaries respected,
explicit fixed-step ordering, typed cross-boundary interfaces
(commands/events/projections), centralized asset management, and
`tools/architecture_check.py` green. Architecture work proceeds in
the 10-phase sequence there, in verified batches combined with
playable-runtime improvements — never as documentation-only passes
and never at the expense of the playability-first priority below.

## Priority order

Major behavioral/visual discrepancies and highest-impact subsystems
first (see `AGENTS.md` prioritization strategy); minor/internal
differences deferred until majors are resolved.

## Non-goals / constraints

- No executing or depending on proprietary game code at runtime;
  legacy-asset compatibility work uses authorized assets and
  behaviorally-derived specifications only.
- No fake/demo behavior presented as verified equivalence.
- `reverse-engineering-testing-guide.md` is preserved unchanged.
