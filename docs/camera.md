# Camera subsystem

`cryoxide_core::camera::CameraRig` — deterministic first-person camera
math, deliberately in the core crate (not Bevy) so trajectories are
headlessly testable and replayable from the same input stream.

## Model

- **Targets vs smoothed state:** mouse samples update `target_yaw` /
  `target_pitch` (yaw wrapped to [-π, π), pitch clamped to
  `pitch_limit`). Rendered yaw/pitch exponentially approach the
  targets (`1 - exp(-dt/tau)`, shortest-path across the ±π seam).
- **Movement basis** in the app uses target yaw; the rendered camera
  and player body orientation use smoothed yaw.
- **FOV:** base FOV plus a speed bonus scaled by horizontal speed
  (grounded only, clamped at the reference speed), smoothed with the
  same time constant; decays back to base when stopped/airborne.
- **Head-bob:** phase advances with distance travelled while grounded
  (`speed * bob_frequency`); vertical/side offsets are bounded by
  `bob_amplitude` and scaled by the smoothed speed factor.
- **Eye position:** feet + `eye_height` + bob offset (side along the
  horizontal right vector). Forward convention: yaw=0/pitch=0 faces
  −Z, positive yaw turns right, positive pitch looks up.

## Determinism

All state is plain `f32` fields; `update(dt, speed, grounded)` takes
explicit inputs (no wall clock). Identical input sequences produce
bit-identical rigs (tested). Camera state is *presentation* state:
it is not stored in authoritative snapshots — replaying a camera
trajectory requires recording the mouse/input stream (future work,
see `KNOWN_ISSUES.md`).

## Tests

`camera.rs` unit tests: target/clamp/wrap behaviour, monotonic
no-overshoot smoothing convergence, FOV bonus/clamp/decay, bob
gating/bounds, forward cardinal directions + unit length over random
orientations, exact determinism, zero/negative-dt no-op.
