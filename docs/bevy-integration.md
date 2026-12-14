# Bevy integration

`cryoxide_bevy` (subcrates only: `bevy_app`, `bevy_ecs`, `bevy_math`,
`bevy_transform` 0.17) — headless-testable by design.

- `SimWorld(Simulation)` + `InputQueue(VecDeque<InputFrame>)` resources
- `SimEntity(EntityId)` marker component on projected entities
- `FixedUpdate`: `step_sim` pops one queued input (or zero) → one tick
- `PostUpdate`: `project_transforms` copies sim positions to
  Bevy `Transform`s (read-only projection; rendering never writes sim)

`cryoxide_app` (full Bevy 0.17):

- Sets `Time<Fixed>` timestep to `1/tick_rate_hz` so one FixedUpdate
  equals one authoritative tick.
- Samples keyboard/mouse in its own `FixedUpdate` system and queues
  one `InputFrame` per tick (ordering vs `step_sim` is unordered;
  ≤1 tick latency — see `KNOWN_ISSUES.md`).
- Camera/player-mesh follow runs in `Update`, reading sim state and
  advancing the deterministic `cryoxide_core::camera::CameraRig`
  (smoothed yaw/pitch, speed FOV, grounded bob; see `docs/camera.md`).
- Cursor lock: `CursorOptions { grab_mode: Locked, visible: false }`
  applied on first frame and re-applied on mouse click.
