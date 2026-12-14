# Presentation: procedural animation, audio hooks, pause menu

Presentation-layer systems driven by deterministic core math.
None of this state is authoritative snapshot state (animation
phase, audio cursors, menu visibility live in the app/plugin);
the underlying sim inputs (speed/grounded, telemetry events,
tick) are.

## Procedural animation (`cryoxide_core::anim`)

`ProceduralAnim::step(dt, horizontal_speed, grounded)`:

- Gait phase advances by distance: `phase += speed*dt/stride * 2π`
  (grounded only), so stride length is distance-invariant.
- Blend eases toward `speed/reference_speed` clamped [0,1] while
  grounded (rate `blend_rate`) and decays to 0 airborne.
- Sample: `swing = sin(phase)*blend`, `bob = |sin(phase)| *
  bob_amplitude * blend`, `lean = blend * lean_max`.

The app keeps one state per enemy (`AnimStates` map), steps it at
the sim tick rate from authoritative velocity/grounded, and
applies bob (translation) plus facing-yaw/lean/sway rotation to
the capsule follower meshes.

## Positional audio hooks (`cryoxide_core::audio`)

`cue_for_event(event, entities, bodies, listener_pos,
listener_forward, max_dist)` maps telemetry to `AudioCue { kind,
position, volume, pan }`:

- Damaged→Thud, Died→Died, PickedUp→Pickup, Jumped/Landed→
  Jump/Land, ItemUsed/AbilityUsed→ItemUse/Ability,
  VehicleEntered/Exited, ProjectileHit→Explosion. Contact,
  expiry, spawns, AI/collider/vegetation events yield no cue
  (spam or unresolvable position).
- Volume = base × linear attenuation (1 at 0 m, 0 at max_dist).
- Pan = dot(normalised horizontal direction, listener right)
  where right rotates facing −90° (facing −Z ⇒ right is +X).

The app consumes new sim events every frame from a cursor
(`AudioCursor`), resolving cues against the player eye/camera
forward. With `CRYOXIDE_AUDIO_DEBUG=1` cues above 0.01 volume are
logged (`audio cue Land vol 0.40 pan 0.97 …` observed live for
enemy landings). Each audible cue also spawns a spatial
`AudioPlayer` (Despawn mode) at the cue position with its volume
applied and pitch from the app's `cue_speed` mapping, using
bundled generated samples (`ui_click.wav`, `thud.wav`,
`explosion.wav`, `pickup.wav` — all parseable by the core WAV
loader); the camera carries a `SpatialListener`. Bevy spatial
audio is stereo panning only (no HRTF); audibility could not be
verified in the headless container (no output device).

## Pause menu

Tab toggles `MenuOpen` (app) + `SimPaused` (plugin resource):
the plugin's FixedUpdate drains inputs and does not step (tick
frozen, queue cannot grow), the app queues zero input and drops
mouse motion while open, and the cursor unlocks. The overlay
shows tick/HP/enemy count/vehicle speed plus the control
cheatsheet, refreshed from sim state each frame. Closing the
menu relocks the cursor and resumes stepping.
