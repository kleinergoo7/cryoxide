# Physics subsystem

`cryoxide_core::physics` — rigid bodies behind an interchangeable
backend trait, stepped authoritatively inside `Simulation`.

## Backend trait

```rust
pub trait PhysicsBackend {
    fn step_world(&self, bodies: &mut [RigidBody], statics: &[StaticCollider],
                  terrain: Option<&Heightfield>, cfg: &PhysicsConfig,
                  dt: f32, tick: u64, events: &mut Vec<Event>);
}
```

`Simulation::step` uses `SimplePhysicsBackend`;
`Simulation::step_with_physics(input, &mut backend)` swaps the
backend — tests demonstrate a frozen no-op backend leaving bodies
unintegrated while ticks advance (interchangeability contract).

## Default backend (`SimplePhysicsBackend`)

- Substepped semi-implicit Euler (`PhysicsConfig.substeps`, from the
  sim's gravity/ground config at tick rate dt).
- Sphere bodies: `position`, `velocity`, `radius`, `mass`,
  `restitution`, tangential `friction` (retained fraction).
- Contacts: static AABBs (ramps treated as their AABB — provisional),
  heightfield terrain (point-sampled at centre, terrain normal),
  ground plane, and body-body pairs (positional correction split by
  inverse mass + normal impulse with averaged restitution and
  tangential friction impulse). Centre-inside-box pushes out along
  the minimum-penetration axis.
- Every contact emits `EventKind::Contact { other, penetration }`
  telemetry for trajectory comparison.

## API on `Simulation`

- `spawn_body(pos, vel, radius, mass, restitution, friction) -> u64`
  (validated; combined entity+body count respects `max_entities`)
- `apply_impulse(id, impulse)` — `Δv = impulse / mass`
- `bodies()` / `rigid_body(id)` read access
- Bodies do **not** yet collide with character entities.

## Snapshots

Bodies are authoritative state: snapshot v5 stores them after the
terrain section; restore resumes ids and trajectories exactly
(round-trip + recording replay tests cover this with a spawned body).

## Known limits

Spheres only (scalar inertia; spin from contact friction
impulses + angular impulses, orientation tracked). Sleeping
bodies (0.5 s calm + supported) freeze and act as infinite mass
until woken by impulses, fast contacts, or joint correction.
Joint families: distance (positional + radial velocity),
ball-socket (local anchors must coincide), spring-damper
(centre force impulse), and hinge (ball-socket + removal of
relative angular velocity perpendicular to a world-fixed axis;
anchor torque coupling is not modelled). Distance joints may
be breakable (per-tick enforcement impulse vs max force —
exceeding it removes the joint with a `JointBroken` event and
skips correction that tick) and hinges may carry a motor
target rate driving relative axial angular speed. No swept-TOI
CCD (velocity-adaptive substepping capped at 64 instead), or
materials beyond per-body restitution/friction scalars. See
`KNOWN_ISSUES.md`.
