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
