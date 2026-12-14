# NPC AI: perception and navigation

`cryoxide_core::ai` + `Simulation` agents. All agent state
(config, memory, path, cooldowns) and the nav grid are
authoritative snapshot v15 state; `AiStateChanged` events make
transitions observable in telemetry.

## Perception (`perceive`)

Nearest alive other entity within `perception_range` whose eye is
reachable by an unblocked ray from the observer's eye (statics +
terrain raycast; a hit strictly before the target blocks). FOV:
the horizontal direction to the target must have dot >= `fov_cos`
with facing, unless within `close_range` (omnidirectional).
Dead entities are never perceived.

## Agent states

- `Chase`: target perceived this tick (memory refreshed:
  `last_seen` position + tick). Paths to the target; within
  `attack_range` (horizontal feet distance) it stops, faces the
  target, and attacks every `attack_cooldown_ticks` for
  `attack_damage`.
- `Investigate`: target lost but memory younger than
  `memory_ticks` — paths to `last_seen` and waits there.
- `Patrol`/`Idle`: memory expired (target/last-seen cleared);
  patrols `patrol_points` cyclically, or idles with horizontal
  velocity zeroed when no patrol points are configured.

Facing updates from movement/attack directions. Repathing occurs
when the path is exhausted or every `repath_interval_ticks`.
Unreachable goals (no grid / no path) leave the agent stationary
in its current state — it keeps its state even when stuck.

## Navigation grid + A*

`NavGrid::build(origin, cell, w, d, colliders, radius, ground_y,
agent_height)`: a cell is blocked when a collider footprint
expanded by the agent radius overlaps the cell and its vertical
span overlaps `[ground_y, ground_y + agent_height]`.
`find_path` is 4-neighbour A* (Manhattan heuristic, deterministic
`(f, h, cell_index)` tie-breaking), returning cell-centre
waypoints with the last replaced by the exact goal. Blocked or
out-of-bounds start/goal cells yield `None`.

Steering: each tick the agent sets horizontal velocity toward the
current waypoint at `move_speed` (arrival radius 0.35 m), which
the normal entity integration then moves/collides. Provisional:
ground-plane grid (ramp footprints block, terrain height not
baked in), unsmoothed paths, no hearing/flee/ranged behaviour.
The app spawns two patrolling enemies on a grid built from the
level colliders (`NAV_ORIGIN`/`NAV_CELLS` in `cryoxide_app`).
