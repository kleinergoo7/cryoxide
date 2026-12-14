# TESTING.md — test infrastructure and coverage

## How to run

```sh
cargo test --workspace                 # full suite (426 tests at last run)
cargo test -p cryoxide_core            # deterministic core only
cargo run -p cryoxide_tools -- fuzz --seed 7 --iterations 2000
```

## Layers (per the testing guide)

| Layer | Where | What it proves |
|---|---|---|
| Unit | module `#[cfg(test)]` in every core file | RNG vectors, CRC check value, config boundaries, clock partitioning, sim transitions, snapshot corruption rejection, analysis-record validation |
| Integration (`minigoal2.rs`) | `crates/cryoxide_core/tests/` | Headless reproducibility, **differential per-tick trajectories**, record/replay through bytes, tamper detection, property invariants over generated scenarios, parser fuzz (4000 cases) |
| Bevy plugin | `cryoxide_bevy` tests | `FixedUpdate` steps sim once/input; `PostUpdate` projects transforms (schedule-level, headless) |
| Level parser | `cryoxide_app::level` tests | Valid asset, bundled asset, malformed-input rejections |
| CLI end-to-end | `cryoxide-headless` | scenario → replay PASS → diff IDENTICAL → fuzz, artifacts in `analysis/fixtures/` |
| Executable smoke | manual timeout run | Window creation + asset load + sustained run (12s, exit 124 = still running) |

## Coverage — honest status

- Measured with `cargo llvm-cov` v0.9.4 (installed this session;
  `/usr/bin/llvm-cov` was already present):
  - `cryoxide_core`: **91.57% lines** (23,043/25,165), 92.93% regions.
  - Workspace total: 87.85% lines — dragged by `cryoxide_app`
    `main.rs` (26.16%: the windowed loop runs only in interactive
    smoke runs) and `cryoxide_tools` `main.rs` (0%: CLI entry,
    exercised manually via scenario/replay/diff/fuzz runs).
  - Weakest core files: `telemetry.rs` 58.51%, `snapshot.rs`
    73.54%, `hash.rs` 74.63%, `pak.rs` 77.20% (mostly error paths).
- Reproduce: `cargo llvm-cov --workspace --summary-only`.

## Mutation testing

Manual, documented experiments (guide §19): mutate one behavior, run
the specific detecting test, confirm failure, revert, confirm pass.
Done so far: gravity sign flip → `gravity_and_ground_clamp` failed
(y=10.5 vs expected 0.0) → reverted → passes. Expand the mutation set
as subsystems grow; record each in `VERIFICATION.md`.

## Determinism rules for tests

- No wall-clock, HashMap iteration, or OS randomness in expectations.
- Float expectations use exact values only where the arithmetic is
  exact by construction (e.g. dt=0.1 steps), otherwise explicit
  tolerances are stated in the test.
- Fixtures are regenerated only via the CLI from a committed config
  (`config/engine.cfg`, seed 424242) so diffs stay reviewable.
