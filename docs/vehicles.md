# Vehicles

`cryoxide_core::vehicle` + `Simulation` vehicle APIs. Vehicle
state is authoritative snapshot v15 state; driving inputs are
recorded `InputFrame` fields (throttle/steer/brake/enter/exit).

## Model (provisional, planar)

- Heading convention matches the app camera:
  forward = `(sin yaw, 0, -cos yaw)`.
- Steering slews toward clamped input at `steer_rate` full-locks/s;
  steer angle = `steering * max_steer_angle`.
- Yaw rate = `speed / wheelbase * tan(steer_angle)` — no turning
  at standstill (bicycle-model behaviour, pinned by tests).
- Longitudinal: throttle accelerates at `engine_accel`, brake
  decelerates at `brake_decel` toward zero (no reverse-brake
  crossover), drag `speed -= drag*speed*dt`; speed clamps to
  `[-reverse_max_speed, max_speed]`. Note the default drag gives
  a terminal velocity of `engine_accel/drag` below max speed.
- Chassis y snaps to the surface (terrain height if present,
  floored at `ground_y`, else the ground plane).

## Simulation integration

- `spawn_vehicle(pos, yaw, config)` — driverless vehicle ids.
- `enter_vehicle(entity, vehicle)` — requires alive entity,
  driverless vehicle within `ENTER_VEHICLE_RANGE + radius`
  (horizontal), entity not already driving; syncs the driver to
  the vehicle position and zeroes velocity. `exit_vehicle`
  places the entity beside the vehicle (right side +
  radius+0.3). Despawn clears any driver seat.
- `step` order: player enter/exit flags resolve first (nearest
  driverless vehicle in range), then each vehicle steps (player
  driver's `InputFrame` vehicle fields, otherwise coasting with
  zero input so drag stops it), per-axis static-box collision
  (circle-vs-AABB with radius, height span 1.6 m), then driver
  entities are synced and skipped by character integration.
- Events: `VehicleEntered` / `VehicleExited`.

## App demo

One demo vehicle spawns near the player. `E` toggles enter/exit;
while driving WASD maps to throttle/steer and Space brakes
(foot accel/jump suppressed); the HUD shows `[E] enter/exit
vehicle` context. The vehicle mesh follows sim pose/yaw.

## Not yet

Wheels/suspension/traction physics, slope dynamics, airborne
vehicles, damage, AI drivers, passenger seats, and vehicle
weapons.
