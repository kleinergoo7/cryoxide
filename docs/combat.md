# Interaction / weapons subsystem

`cryoxide_core::combat` — raycast queries and pickup definitions —
plus the authoritative application of their effects in `Simulation`.

## Raycasts (`combat::raycast`)

Nearest-hit query gathering, in deterministic evaluation order:

1. Static colliders — slab-method AABB for boxes; ramps raycast as
   their AABB (provisional, consistent with rigid bodies)
2. Heightfield terrain — deterministic marching (cell/4 steps) +
   24-step bisection against `height_at`, surface normal from
   `Heightfield::normal_at`
3. Ground plane `y = ground_y`
4. Rigid bodies — ray-sphere quadratic
5. Entities — feet-AABB slab test (alive entities only)

Returns `RayHit { kind, distance, point, normal, body_id,
entity_id, collider_index }`. Zero/non-finite directions and
non-positive ranges return `None`; origin-inside reports distance 0.

## Applying effects (`Simulation`)

- `fire_hitscan_damage(origin, dir, max_dist, damage)` — raycasts
  excluding the player (first entity) as its own target, applies
  damage to a hit entity: `Damaged` event, health clamped at 0,
  `Died` emitted once (shared `apply_damage`).
- `spawn_pickup(pos, kind, amount, radius)` — validated; the player
  collects overlapping untaken pickups during `step` (centre
  distance < summed radii): `Health` heals capped at `max_health`,
  emits `PickedUp`, each pickup collects exactly once.
- `fire_projectile(origin, direction, speed, radius, mass,
  restitution, friction, ttl_ticks)` — spawns a rigid body along the
  normalised direction; TTL decrements per tick in the physics
  phase and expiry emits `ProjectileExpired` and removes the body.

## Player primary fire (app → sim)

`InputFrame.fire` is edge-triggered by the caller (one shot per true
frame, so the sim needs no cooldown state) and `InputFrame.aim` is a
world-space direction (not required to be unit length; zero means no
aim supplied). On each step, a living player fires a hitscan from
`position + EYE_HEIGHT` along `aim` (falling back to horizontal
velocity) with `WEAPON_RANGE` / `WEAPON_DAMAGE`, through the same
`fire_hitscan_damage` path (shooter excluded, `Damaged`/`Died` events).
The app binds left mouse to fire only once the cursor is already
grabbed (the grabbing click does not shoot) and aims along the camera's
target yaw/pitch.

## Snapshots

Entity `max_health`, body `ttl_ticks`, and the pickup list are
authoritative state in snapshot v15 (`FPS1` magic preserved);
pickup collection and projectile expiry replay deterministically.

## Known limits

Projectiles are bodies and do not yet damage entities on contact
(bodies don't collide with characters); only `Health` pickups
exist (no inventory/ammo/abilities yet); ramp raycasts use the
bounding AABB. See `KNOWN_ISSUES.md`.
