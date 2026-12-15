# KNOWN_ISSUES.md — bugs and limitations

## Engine functional limitations

- **Retail-menu deviations (documented, not faked):** submenu
  screens reuse the left panel instead of retail's right-side
  panels with the minimized start panel; intro slide-in tweens are
  replaced by a fade; MULTIPLAYER shows an honest unavailable
  notice (no network backend); MODS counts `<game>/Mods` folders
  but cannot load mods; PROFILE exposes only the persisted Default
  profile; Single Player has no difficulty select. See
  `docs/retail_menu.md`.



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
- **Spawn clearance vs vegetation (2026-12-15):** clearance now also
  tests typed vegetation (max(2 m, 3x scale)) and cover (2 m), plus a
  water-level rejection (a candidate below the ocean was chosen once).
  At the chosen spawn the nearest typed instance is 6.4 m. A stricter
  8-16 m typed radius made every candidate within 128 m infeasible in
  this valley (logged "no clear spawn"), so it was reverted as
  documented. The centre pixel of the in-game frame is a nearby
  vegetation surface that reveals terrain when hidden - i.e. normal
  forest proximity, not a wall. Spawn-clearance diagnostics:
  `CRYOXIDE_STATIC_DEBUG=1`.

- **In-game grey view (2026-12-15, resolved as a measurement artifact +
  one minor visual issue):** a conclusive bisect that keeps spawn order and
  material allocation identical (hide via `Visibility::Hidden` after
  spawning, `CRYOXIDE_HIDE_WORLD=<one category>`) shows the current frame is
  NOT grey-dominated (grey share 0.04). The only change at the view centre
  is vegetation: hiding `veg` reveals green terrain (centre (77,89,76)) vs a
  light-grey (206,206,207) vegetation instance with it shown - i.e. a bush/
  rock sits within a couple of metres of the spawn. Earlier full-frame grey
  readings came from runs taken before the spawn-clearance fix and from
  bisects that skipped spawns (shifting material indices), so they are
  superseded. Remaining minor issue: spawn proximity to a vegetation
  instance (clearance currently only considers type-1 statics; extend it to
  typed vegetation). The sky gradient fix, in-app screenshot hook
  (`CRYOXIDE_SCREENSHOT`), the bisect toggles and the static probe remain as
  diagnostics.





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
