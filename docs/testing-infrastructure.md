# Testing infrastructure

Layers (see `TESTING.md` for the full description):

1. **Unit tests** in each core module — known vectors (RNG/CRC),
   boundary values (config/clock), state machines (spawn/death/jump),
   corruption rejection (snapshots/recordings).
2. **Integration tests** (`crates/cryoxide_core/tests/minigoal2.rs`) —
   reproducibility, differential per-tick trajectories re-executed two
   ways, record/replay through bytes, tamper detection, property
   invariants over generated seeds, parser fuzz (4000 rounds).
3. **Bevy schedule tests** — run `FixedUpdate`/`PostUpdate` schedules
   directly; assert sim tick and projected transforms.
4. **CLI end-to-end** — `cryoxide-headless` scenario → replay → diff →
   fuzz, with artifacts checked into `analysis/fixtures/`.
5. **Executable smoke** — timed run of the `cryoxide` binary.

Fixtures are generated, never hand-edited binary blobs: regenerate
with the CLI commands in `VERIFICATION.md` from `config/engine.cfg`.
