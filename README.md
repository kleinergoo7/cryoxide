# CryOxide

A behavior-driven Rust/Bevy FPS engine developed with the methodology in
`reverse-engineering-testing-guide.md`: authoritative deterministic
simulation separated from presentation, evidence-backed implementation,
and continuous headless verification.

## Status

Foundation stage (mini-goals 1–3 complete, playable prototype):

- `cryoxide_core` — dependency-free deterministic simulation: fixed-step
  clock, seeded RNG, config, entities, gravity/jump/friction, static
  AABB collision, health/death events, versioned CRC-checked snapshots,
  recordings/replay, snapshot diffs, telemetry, synthetic scenarios,
  and machine-readable analysis records.
- `cryoxide_bevy` — minimal Bevy plugin: steps the simulation in
  `FixedUpdate`, projects state into `Transform`s in `PostUpdate`.
- `cryoxide_app` — launchable windowed executable (`cryoxide` binary):
  loads `assets/level1.txt`, renders ground/boxes/player with PBR
  materials and lighting, first-person camera (mouse-look), WASD +
  Space movement through the authoritative simulation.
- `cryoxide_tools` — `cryoxide-headless` CLI: deterministic scenario
  generation/execution, replay verification, snapshot diff, fuzz smoke.

## Build and test

```sh
cargo test --workspace
cargo run -p cryoxide_app          # windowed executable (needs a display)
cargo run -p cryoxide_tools -- scenario --config config/engine.cfg --entities 6 --ticks 300 --out-prefix /tmp/sample
cargo run -p cryoxide_tools -- replay --recording /tmp/sample.recording.bin
cargo run -p cryoxide_tools -- diff /tmp/sample.snapshot.bin /tmp/sample-replayed.snapshot.bin
cargo run -p cryoxide_tools -- fuzz --seed 7 --iterations 2000
```

## Layout

```text
crates/cryoxide_core    deterministic simulation (no Bevy/render deps)
crates/cryoxide_tools   headless CLI (cryoxide-headless)
crates/cryoxide_bevy    Bevy plugin (app/ecs/math/transform only)
crates/cryoxide_app     windowed executable (cryoxide), level asset loader
assets/level1.txt       authorized external level asset (plain text)
config/engine.cfg       default engine configuration
analysis/               evidence schemas, fixtures, traces, function records
docs/                   subsystem documentation
```

See `ARCHITECTURE.md`, `ROADMAP.md`, `PROGRESS.md`, and `VERIFICATION.md`
for design, status, and measured results. Development rules for agents
are in `AGENTS.md`; objectives and acceptance criteria in `GOAL.md`.
