# Environment interaction: destruction, water, vegetation

All state is authoritative snapshot v15 state in `Simulation`.

## Destructible colliders

- Health lives in a parallel `collider_health` vec aligned with
  `colliders` (`INFINITY` = indestructible, the default for every
  registered collider). `set_collider_health(index, hp)` makes a
  collider destructible; `damage_collider` applies damage.
- Sources: direct API, hitscan (`fire_hitscan_damage` damages the
  struck collider), and damaging projectiles (grenades impact
  destructible colliders after entity impacts, +0.05 m contact
  tolerance for physics positional correction; multiple impacts
  per tick process in descending index order).
- At zero health the collider is removed (indices shift — events
  carry the index at destruction time), `ColliderDestroyed` is
  emitted, and 3 deterministic debris bodies spawn (velocity from
  collider index, no sim RNG consumed).
- The AI nav grid is NOT rebuilt automatically; callers rebuild
  via `NavGrid::build` + `set_nav_grid` if they want new paths.

## Water

- `add_water_region(aabb)` registers a volume; surface is
  `aabb.max.y`. While an entity's feet are inside a region and it
  was not grounded last tick: gravity scales by
  `WATER_SINK_FACTOR` (0.15), velocity drags by `WATER_DRAG`
  (0.92/tick), sink speed clamps at 2.0 m/s, and player jump input
  swims up at `SWIM_UP_SPEED` (2.5 m/s). Grounded entities at a
  shallow bottom use normal gravity and ground normally.
- Provisional: no currents, diving limits, oxygen, floating
  bodies, or water entry splash events.

## Vegetation

- `spawn_vegetation(kind, position, radius, health)` for `Bush`
  and `Tree`. Entities overlapping a plant trample it at
  10 HP/s; vehicles at 50 HP/s. `damage_vegetation` API applies
  direct damage. At zero health the instance is removed with a
  `VegetationDestroyed` event.
- Provisional: no trunk collision for trees, no growth/fruit,
  no wind sway animation (app visuals scale by health fraction).

## App demos

Level boxes past the ground slab are destructible (30 HP) with
meshes hidden on destruction; a translucent pool volume (surface
y=1.2) demonstrates swimming; two bushes and a tree scale by
remaining health as they are trampled/damaged.
