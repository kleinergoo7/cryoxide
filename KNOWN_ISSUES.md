# KNOWN_ISSUES.md — bugs and limitations

## Engine functional limitations


1. **Collision is AABB-approximated.** Entities collide as
   feet-position AABBs (radius × height), substepped (max 16 substeps,
   ≤ radius/2 per substep) axis-separated against static boxes, with
   step-up ledges and point-sampled ramps. Terrain is point-sampled
   at the entity centre with no steep-face side blocking.
   Grounded slope physics exists (surface-plane velocity
   projection + tangential gravity + provisional static-friction
   stick μ_s=0.4 on ramps/terrain when normal.y ≥ 0.5), and
   per-axis swept-AABB clamping prevents tunnelling vs Boxes
   beyond the substep cap (basic water buoyancy/swim-up exists,
   see `docs/environment.md`).
   Rigid bodies have swept-TOI CCD vs statics, ground, and
   other bodies (wired).
2. **Input ordering latency ≤ 1 tick.** The app queues input from its
   own `FixedUpdate` system without an ordering constraint vs the
   plugin's sim step, so input may apply one tick late.
3. **Coverage measured** (`cargo-llvm-cov` v0.9.4): core 91.57%
   lines; weakest are `telemetry.rs` (58.5%) and snapshot error
   paths (73.5%). App windowed loop / CLI mains are exercised by
   smoke/manual runs, not unit tests. See `TESTING.md`.
4. **Snapshot format is pre-1.0 (v16: scene_id word).** Fields may
   still change; version bumps must regenerate fixtures and update
   `VERIFICATION.md`.
5. **Debug binary is large** (~1.1 GB in `target/debug/cryoxide`
   including debug symbols) — expected for Bevy debug builds; use
   `--release` for distribution.
6. **Level fallback is silent-ish:** if `assets/level1.txt` is missing
   or invalid the app logs to stderr and uses a built-in layout. This
   is deliberate for a prototype but must not masquerade as loading
   the intended level (see `IMPLEMENTATION.md` provisional list).

## Platform/environment issues encountered

7. **Container `/tmp/.X11-unix` ownership** breaks stock Gamescope
   Xwayland creation (observed while testing the separate Crysis
   launch script, not this engine): documented there; CryOxide's own
   windowed app runs directly on the host display and was smoke
   verified (window created, Vulkan adapter selected).

- AI navigation is provisional: the grid is built against the
  ground plane (ramp footprints block; terrain height not baked
  in, no vertical layers), steering is velocity-set per tick, and
  there is no hearing, squad, flee, or ranged behaviour. The app
  spawns two fixed patrolling enemies (no wave/spawn-point system
  yet). A* paths are LOS-smoothed (string pulling, oracle-verified).

- Vehicles are planar kinematic models only: no wheels,
  suspension, slope dynamics, airborne behaviour, or damage;
  chassis height snaps to terrain/ground, static collision is
  per-axis cancellation against boxes, and only the player can
  drive via `InputFrame` (AI drivers do not exist yet).

- Destruction has propagation chains (destroyed destructible
  splashes overkill+10 within 4.0 m, BFS) but no structural
  collapse, debris is 3 fixed chunks, and the AI nav grid is not
  rebuilt automatically after destruction (callers must rebuild).
  Trees have no trunk collision; water has no currents/diving/
  floating bodies beyond entity buoyancy.
- **Spawn view (2026-12-15):** the earlier "grey wall" evidence came from
  window captures taken while other windows were stacked over the
  Cryoxide window (the X window tree shows a second game window and a
  terminal overlapping it), so the captured pixels were a composite,
  not the game's render. The bisect runs that "showed no change" shared
  that flaw. What remains true and fixed: the sky dome's gradient was
  not visible because the unlit material ignored vertex colors; it is
  now baked into a 2x64 texture (in-game pixels (33,83,177) at the
  zenith to (48,97,180) at the horizon when the window is unobscured).
  The spawn-view probe toggles (`CRYOXIDE_NO_FOG`, `CRYOXIDE_NO_SKY`,
  `CRYOXIDE_HIDE_WORLD`, the forward eye raycast) stay as diagnostics.
  BLOCKER for further visual measurement: a capture path that guarantees
  the game window is unobscured (WM stacking is currently not
  controllable reliably from automation; the desktop has several
  overlapping windows).
- Scene transitions cover exactly two scenes (island + the
  level1/procedural demo). Transition rebuilds the target scene
  from scratch (fresh sim; only player health/inventory carry
  over — world state such as destroyed colliders, decals, and
  enemy state does not persist across scenes). Mission flow
  and decal raycasts are island-gated (no-ops in demo).
- Island vegetation is PARTIALLY decoded: (a) ground-cover
  triple sectors (6,610 instances, spawned in-patch as
  frozen-nicegrass cover); (b) octree stream of typed records
  (38,387 type-2 instances across 111 S1 types — trees, bushes,
  rocks — spawned per-type in-patch with authored scale;
  nearest typed instance to spawn is 6 m — an earlier
  node_min-add decode misplaced them all; corrected
  2026-12-14, see VERIFICATION). Still unresolved:
  type-14 cloud records decode in core and spawn as soft-blend
  quads (27 island clouds; billboard orientation provisional);
  per-instance rotation source
  unidentified (flags@+0x24 is per-type, not yaw — hash yaw
  used; type-9 decals decoded + spawned (1,101 island-wide,
  562 in spawn patch); type-1 static objects decoded +
  spawned (1,774 island-wide, 640 in spawn patch; row-vector
  affine convention bbox-verified, LOD-level bbox residuals
  up to ~15 m on the largest models); type-12 shoreline
  strips decoded in core (24 records, 976 entries); ribbon
  presentation now differential-verified against the entry
  stream's own triangle-strip topology (244 quads island-wide;
  CWaterWaveRenderNode setters decompiled: +43 is the registry
  id, tail111 = struct floats 3..13 feeding the wave shader —
  CPU-side geometry is the verified ribbon, UV generation
  from local coords remains provisional). Type-1/9/12 layers stream with the terrain patch
  (490 ms combined hitch measured); field32 = view distance
  solved for types 1/12/14 (0.3×byte40×recordBboxDiag) and
  type 2 (0.155×byte40×scale×S1tail6×CGFheaderBboxDiag);
  type-9 field32 approximate-only (editor diagonal lost in
  AABB padding) — raw.
  The runtime additionally presents three
  spawn-relative demo instances (banana tree + 2 bushes, real
  CGF models, trampleable) instead — provisional placement, not
  the authored island vegetation. Multi-group tree models
  render group 0 only under their largest subset's material
  (trunk tint mismatch possible).
- Audio audibility is unverified by a human (no listener in
  this environment): cue samples now LOAD (asset-path bug
  fixed; 0 "Path not found"), devices exist (`/dev/snd`,
  PipeWire), cues spawn with measured vol/pan and no cpal
  errors — but perceived quality/loudness/panning correctness
  needs a human session. The 2026-12-14 audit fixes (single
  attenuation owner via SpatialScale 0.1 + core base_volume,
  target-resolved ProjectileHit, cursor resync on load) remove
  the measured −20 dB-at-5 m double-falloff defect; distant-cue
  loudness still needs human confirmation. Bundled cue samples
  are generated placeholders, not extracted game audio.
- Human movement/camera *feel* verification is blocked (no
  human): scripted synthetic input corroborates integration
  (W+Space → Jump/Land cues, visible translation) but synthetic
  mouse-look is unreliable (pitch corruption under xdotool
  relative motion) and cannot judge feel.

- Audio playback uses Bevy spatial sinks (stereo panning only,
  no HRTF) with four bundled generated samples; audibility is
  unverified in the headless container (no output device — cues
  spawn and are debug-logged under `CRYOXIDE_AUDIO_DEBUG=1`).
  Animation is procedural (bob/lean/sway on capsule meshes), not
  skeletal; the pause menu is a single overlay panel.

- DDS files in the extracted game carry trailing bytes beyond
  the standard header+mip-chain size (Armada +32, core +20)
  and store pitch-or-linear-size as 0; the parser claims header
  fields and the standard chain length only. WAV loader rejects
  float/compressed variants with typed errors (no decode).

- `heightmap.dat` sample encoding is unresolved: header +
  S1/A/B named-record sections are parsed, but the
  checkpoint/sector sample region after section B (island
  429716, core 460656) has no pinned decode (plain grids and
  per-sector zlib falsified; core's only zlib streams belong
  to a Voxel section). Fleet's heightmap stores max-height 0
  with 1000 in the following word (exposed raw, unexplained)
  and uses a different section layout.

## Unresolved discrepancies

- None known in the test suite: 453/453 tests pass, and deliberately
  exercised mutations are detected (see `VERIFICATION.md`).
- Behavioral fidelity against any external reference title: **not yet
  measured** — no differential oracle exists yet. Tracked as future
  work, not as a passing claim.
- Camera trajectories are not part of authoritative snapshots:
  replaying a camera path requires recording the mouse stream
  (future work; rig math itself is deterministic and tested).
- Rigid bodies are spheres with scalar inertia: angular velocity
  comes only from contact friction impulses and angular impulse
  APIs (no general torque/force or body-body spin coupling), and
  CCD is velocity-adaptive substepping capped at 64 substeps, not
  swept TOI. Joints are distance/ball-socket/spring/hinge with
  simplified solvers (motor = target-rate drive, breakable =
  per-tick impulse estimate vs limit; no anchor torque
  coupling, hinge axis world-fixed); sleeping bodies
  wake only via impulses, fast contacts, or joint correction.
  Inert bodies now bounce off character feet-AABBs (sphere vs AABB,
  positional push-out + restitution/friction; characters are
  kinematic and are not moved), while damaging projectiles are still
  impact-checked and removed on hit. Ramps are treated as
  their AABB for bodies (provisional, see `docs/physics.md`).
- Material rendering is partial (Bevy path): the terrain carries its
  authored layer texture (uncompressed DDS now decodes via channel
  masks; uploads synthesise mips + REPEAT sampling), and props are
  split per MeshSubset with per-submaterial .mtl resolution
  (194 materials / 148 textured / 102 buckets / 0 unresolved
  verts on the island set; census: zero BC7/DX10 diffuses exist,
  so no decode path is missing — the remaining 46 untextured are
  mostly Nodraw proxy/collision children, now skipped from
  rendering entirely). LOD props use a single whole-prop
  material, and binary-XML .mtl files are unsupported.
  Brushes
  deliberately skip their authored diffuse: `editor/objects/grid`
  references the `defaultnoUVs.dds` "No UV Map" editor placeholder,
  which tiled mauve lettering over every solid. No CryEngine shader
  parameters (specular/env/fresnel layers) yet; the .mtl→
  StandardMaterial mapping remains documented-provisional.
- Only `Health` world pickups exist; inventory items are granted
  at spawn/API only (no world item pickups, ammo, or equipment
  slots yet). Grenade/dash aim prefers the caller-supplied
  `InputFrame.aim`, then input accel, then velocity — there is no stored facing, so aiming while standing
  still uses the last velocity or fails silently. Ramp raycasts
  use the bounding AABB.
- Sampled decompiled pseudo-C (50 functions) is *inferred only*:
  not cross-validated, implemented, or tested. Full-program
  decompilation output is not stored in the repo (bounded samples
  and inventories only, under `analysis/decompilation/`).
- Device-creation planning does not resolve the wrapper's stack
  arg7/8 provenance (SDK-version/out slots forwarded unchanged);
  the two reference creation paths also differ on null-adapter
  handling for the reference driver type (recorded, unresolved).
- Swapchain planning: the reference builder never writes companion
  word 2 on the `FUN_381c5b90` path (stale stack value would be
  passed on); Rust zeroes it (documented divergence). Several
  payload-word meanings are pinned by converter/consumer indices
  only, so field names stay offset-based. No CreateSwapChain
  call exists in core (presentation layer).
