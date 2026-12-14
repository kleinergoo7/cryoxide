# Inventory, abilities, and projectile impacts

Core equipment state for entities (`cryoxide_core::inventory`
types + `Simulation` APIs). All state is authoritative and
snapshot v15 (`FPS1` preserved): per-entity inventory stacks and
ability ready-at ticks on the entity; per-body damage/owner on
rigid bodies.

## Inventory

- One stack per kind, ordered by first insertion; cap
  `MAX_STACK = 99` per kind. `give_item` adds partially up to the
  cap and returns the amount added.
- `ItemKind::Medkit` (heal 50): `use_item` heals capped at
  `max_health`. At full health it returns
  `ItemUseOutcome::NotConsumedFullHealth` and consumes nothing.
- `ItemKind::Grenade`: `use_item` throws a projectile from
  chest height + 0.5 along the normalised direction — speed 12,
  radius 0.15, restitution 0.2, friction 0.8, TTL 300 ticks,
  `damage_on_impact = 40`, owner = thrower. Zero/non-finite
  direction, unknown/dead entity, or empty stack are errors and
  consume nothing.

## Abilities

All alive entities have both abilities; readiness is a per-entity
ready-at tick (`ability_remaining = ready_at.saturating_sub(tick)`).

- `Dash` (30-tick cooldown): sets horizontal velocity to
  `dir * 8.0` using the supplied direction's horizontal component,
  falling back to current horizontal velocity; error if both are
  zero. Vertical velocity untouched.
- `Surge` (100-tick cooldown): heals 20 capped at max health
  (triggers the cooldown even at full health).

Re-activation during cooldown returns
`SimError::OnCooldown { ability, remaining_ticks }`.

## Projectile entity impacts

During `Simulation::step`, after the physics backend step, each
body with `damage_on_impact > 0` is tested against alive non-owner
entities: sphere-vs-AABB (centre clamped to the entity box, within
body radius). First matching entity (entity order) takes the
damage, the body is removed, and `ProjectileHit { target }` +
`Damaged` events are emitted at that tick. Inert bodies
(`damage_on_impact == 0`, e.g. plain `fire_projectile`) never
impact entities.

## Errors and edge cases

- Dead entities: `use_item`/`activate_ability` → `EntityDead`,
  nothing consumed, no cooldown started.
- Unknown entity → `UnknownEntity`; empty stack → `InvalidUse`.
- Giving items to a dead entity is allowed (state only matters if
  revived later; revival does not exist yet).

## Input binding (app)

The app queues equipment actions on `InputFrame`
(`use_medkit`, `throw_grenade`, `dash`, `surge`) so they are
authoritative and replayable (recorded in the `FPSR` wrapper, now v16).
Keys: `1` medkit, `G` grenade, `Shift` dash, `Q` surge. In-step,
aim for grenade/dash prefers the caller-supplied `InputFrame.aim`,
then horizontal accel, then horizontal velocity; failures (empty
stack, cooldown, dead, no aim) are silent no-ops. The player spawns with 2 medkits and
2 grenades. A HUD line (HP, item counts, ability readiness) is
refreshed from sim state each frame — presentation reads sim
state, never writes it outside queued inputs.

## Not yet

Ammo/equipment slots, more kinds, world item pickups, menus,
stored facing for aim, and area/attachment effects for grenades
(impact is single-target direct overlap only).
