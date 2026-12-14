# IMPLEMENTATION.md — implemented and missing systems

## Implemented (with tests)

| Subsystem | Crate/module | Notes |
|---|---|---|
| Deterministic RNG | `cryoxide_core::rng` | SplitMix64, seeded, state snapshot/restore, independently derived vectors |
| Fixed timestep | `cryoxide_core::sim::FixedClock` | Scaled-integer accumulator, exact partitioning |
| Configuration | `cryoxide_core::config` | Strict `key = value`, validation, canonical round-trip |
| Simulation entities | `cryoxide_core::sim` | Spawn/despawn, gravity, friction, jump, ground clamp, health/death events |
| Collision | `cryoxide_core::sim` | Static AABBs + ramps, substepped axis-separated (X,Z,Y) resolution, step-up ledges, landing events *(provisional: capsule-as-AABB, point-sampled ramps, basic water buoyancy/swim-up, no slope velocity projection)* |
| Rigid bodies | `cryoxide_core::physics` + `Simulation::spawn_body/apply_impulse/step_with_physics` | Interchangeable `PhysicsBackend` trait; default substepped sphere integration, impulses, restitution/friction contacts vs statics/terrain/ground/bodies, contact events, snapshot v13 *(provisional: spheres only, scalar inertia, angular velocity from contact friction impulses only, velocity-adaptive substep CCD capped at 64, distance joints only (no hinge/spring joints), no swept TOI, no body↔character collision except damaging-projectile impacts)* |
| Body sleeping + joints | `cryoxide_core::physics` (sleep) + `Simulation::{add,remove}_{distance,ball_socket,spring,hinge}_joint` | Sleep after 0.5 s calm-and-supported (linear/angular thresholds), wake on impulses/fast contacts/joint correction; sleeping bodies frozen and infinite-mass in slow contacts. Distance (incl. breakable max-force variants), ball-socket (anchor coincidence), spring-damper (centre force), and hinge (anchor + perpendicular angular-velocity lock + optional motor target rate) joints solved after the backend, snapshot v15 |
| Terrain | `cryoxide_core::terrain` + app loader/mesh | Strict text heightfield format (`assets/terrain1.txt`), bilinear height + normals, heightfield ground collision (fall/uphill/downhill snap), procedural fallback, generated app mesh *(provisional: steep faces not side-blocked, no streaming/erosion)* |
| Snapshots/recordings | `cryoxide_core::snapshot` | Format v15, CRC-32, diff, replay verification |
| CVar registry/groups | `cryoxide_core::cvar` | Decompilation-recovered semantics: flag-name rendering (reference order), typed values (int/float/string tags 1/2/3) with sscanf-style parsing, cheat protection (bit 1), group verify modes + default-group key coverage. External functions *inferred*; ours *differential_passed* on synthetic cases |
| CPU detection | `cryoxide_core::cpu` | Decompilation-recovered CPUID semantics as a pure function of raw leaves (vendor enum, base family/model/stepping, vendor flags word, FPU bit); app samples native CPUID at startup. External functions tracked *inferred* in `analysis/functions.json`; ours *differential_passed* (AMD runtime-verified, Intel/unknown synthetic only) |
| Swapchain desc planning | `cryoxide_core::swapchain` | Decompilation-recovered 0x78-byte descriptor construction (word defaults, settings overrides, busy→E_FAIL), payload layout conversion + format-code table, ChangeResolution clamp/snap/unchanged test, factory-init codes, backbuffer texture/RTV desc. Pure planning — no graphics calls in core; companion word 2 zeroed where reference leaves it unwritten (documented) |
| Device creation planning | `cryoxide_core::device` | Decompilation-recovered adapter-by-ordinal selection, hardware→reference fallback order, creation plan (feature level 10.0/SDK constants, null software module), `0x800409xx` error-message mapping. Pure planning only — no graphics-API calls in core |
| Interaction/weapons | `cryoxide_core::combat` + `Simulation` | Raycasts (nearest hit vs statics/terrain/ground/bodies/entities), hitscan damage with death transition, health pickups, TTL projectiles, damaging-projectile entity impacts (owner-excluded, body removed on hit) *(provisional: health pickups only)* |
| Inventory/abilities | `cryoxide_core::inventory` + `Simulation::give_item/use_item/activate_ability` | Per-entity ordered stacks (Medkit heal 50, Grenade projectile; cap 99/kind, partial adds), Dash (horizontal impulse, 30-tick cooldown) and Surge (heal 20, 100-tick cooldown) abilities with ready-at ticks, `ItemUsed`/`AbilityUsed`/`ProjectileHit` telemetry, snapshot v8 *(provisional: two items/two abilities; aim derived from accel/velocity, no stored facing yet)* |
| NPC AI | `cryoxide_core::ai` + `Simulation::add_ai_agent/set_nav_grid` | Perception (range/FOV/close-range + LOS raycast), memory/investigate, Idle/Patrol/Chase/Investigate states, collider-built nav grid with deterministic A*, waypoint steering, melee attacks; snapshot v9, `AiStateChanged` telemetry *(provisional: ground-plane grid, ramp footprints block, no hearing/smoothing/group tactics; app spawns two patrolling enemies)* |
| Vehicles | `cryoxide_core::vehicle` + `Simulation::spawn_vehicle/enter_vehicle/exit_vehicle` | Planar bicycle-model driving (steering slew + speed-dependent yaw, throttle/brake/reverse + drag clamps), surface snap to terrain/ground, per-axis static-box collision, driver position sync, InputFrame vehicle controls (recorded), snapshot v10, `VehicleEntered/Exited` events; app demo vehicle (E enter/exit, WASD/Space) *(provisional: no wheels/suspension model, no slope dynamics, no AI drivers or damage)* |
| Environment interaction | `cryoxide_core::sim` (collider health, `WaterRegion`, `Vegetation`) | Destructible colliders (parallel health vec, hitscan/grenade/API damage, deterministic debris, `ColliderDestroyed`), water buoyancy/swim-up in entity integration, vegetation trampling by entities/vehicles (`VegetationDestroyed`), snapshot v11; app pool/bushes/tree/destructible boxes *(provisional: no collapse propagation, diving/currents, tree collision, or automatic nav rebuild)* |
| Procedural animation | `cryoxide_core::anim` + app `AnimStates` | Distance-driven gait phase, grounded blend easing/airborne decay, swing/bob/lean samples; applied to enemy meshes (bob + facing lean/sway). Presentation-only (not snapshot) |
| Positional audio | `cryoxide_core::audio` + app `update_audio_hooks` | Telemetry→cue mapping with distance attenuation and stereo pan; app spawns spatial `AudioPlayer`s per cue (bundled generated samples, cue volume/pitch, listener on camera; debug-logged under `CRYOXIDE_AUDIO_DEBUG=1`). Audibility unverified in headless container (no output device) |
| Pause menu | `cryoxide_app` + `cryoxide_bevy::SimPaused` | Tab toggles overlay (stats + controls) and pauses the fixed-step sim (inputs drained, tick frozen); cursor unlock/lock handled with menu state |
| Legacy loaders (WAV/DDS/MTL/FSB) | `cryoxide_core::{wav,dds,mtl,fsb}` | WAV full PCM decode (8/16/24-bit, mixdown) with Python-`wave` differential on extracted audio; DDS header + DXT1/3/5 pixel decode to RGBA8 for all mip levels (checksum-differentials vs independent Python decoder on extracted textures incl. Armada L1/L5/L11; trailing-byte discrepancy recorded); `.mtl` XML-subset material parser; FSB3 container parser + PCM16-cluster decode (exact) and provisional cluster-A IMA decode (`decode_ima`, not bit-exact); cluster B identified as MPEG-1 Layer II (framing walk only, decode deferred). Bundled `assets/ui_click.wav` exercised at app startup |
| `.pak` ZIP reader + inflater | `cryoxide_core::{pak,inflate}` | Central-directory listing/lookup (backslash-normalised), stored + raw-deflate extraction (own RFC 1951 inflater: stored/fixed/dynamic blocks), CRC-32 verification, ZIP64 EOCD + extra-field resolution, file-backed streaming open (`open_file` seek reads; memory mode retained); differentials vs Python `zipfile` (`GameData.pak` 5139 entries file-vs-memory byte-equal; force-ZIP64 fixture) *(provisional: no encryption)* |
| CGF parser + geometry streams | `cryoxide_core::cgf` | Header/directory/chunk inventory plus `0xCCCC0016` vertex-stream extraction (positions/normals/UVs/u16 indices/tangents), `0x17` mesh-info (counts + bounding radius + raw word1), `0x14` materials, `0x0B` object name, `0x13` source strings, `0x15` exporter version, `0x00` bounding box, `0x0E` GlobalRange info, `0x0D` chunk records, `0x05` bone-name lists, `0x03` bone records, CHR skeleton chunks (`0xACDC0000/0001` via `skeleton_chr()`), `.cal` clip maps, and multi-mesh `mesh_groups()` with group-scoped accessors (oracle-validated on the 170-chunk trooper debris model). `0x18` header invariants via `physics_chunk_infos()` (internals subtype-dependent — minimal-228 / embedded-positions / other classes in a 432-file census; trooper subclass decomposition documented, not generalized), helper-node section, and material parameters remain raw |
| Level XML subset | `cryoxide_core::level` | `levelinfo.xml`/`leveldata.xml`/`mission_*.xml` parsing (terrain params, surface types + vegetation groups, mission environment elements) with real-file differentials via own `.pak` reader. Binary level data not parsed |
| Heightmap header + sections | `cryoxide_core::heightmap` | Header fields (invariants cross-validated on all 11 shipped levels) plus S1/A/B named-record sections (`parse_heightmap_sections`, exact walks on island/core) and the afterB quadtree node stream (`parse_after_b_nodes` + `decoded_heights()`, u16 leaf samples with per-node minH/scale) |
| `.bai` areas + roadnav + fnav + navigation modifiers | `cryoxide_core::bai` | Areas-section parser (header + {name, f32 points} records, section-end offset), road-path parser ({name, 20-byte point records}), fnav parser (32-byte header + fixed 32-byte nodes + edge pairs), navigation-modifier parser (prefix-filtered view of the unified nav section), and unified nav-section parser (count word + type-tagged records sharing the 42-byte header layout) with real-file differentials on island `areasmission0.bai` (1089 areas; nav section 19 records exact walk), `roadnavmission0.bai` (8 paths/131 points, exact-EOF walk), `fnavmission0.bai` (island 2 nodes/1 edge, core 1 node/0 edges; exact-EOF oracle walk on all eight shipped levels), core areas (nav section 19 records), and mine areas (nav section 55 records). tail-chain parsers after the unified nav section (areas tail / path section with i32-pair trailers / shape section with 16-byte trailers, exact-to-EOF on island and mine; core's forcefield + scout-path sections also parsed, chain ending at a lone zero u32) |
| Telemetry | `cryoxide_core::telemetry` | Spawn/Despawn/Jumped/Landed/Damaged/Died/Contact/PickedUp/ProjectileExpired/ItemUsed/AbilityUsed/ProjectileHit events, JSONL |
| Scenarios | `cryoxide_core::scenario` | Deterministic synthetic generation + headless run |
| Analysis records | `cryoxide_core::analysis` | Function/trace records, evidence DB, JSON export |
| Bevy plugin | `cryoxide_bevy` | FixedUpdate stepping, PostUpdate transform projection |
| Headless CLI | `cryoxide_tools` | scenario / replay / diff / fuzz subcommands |
| Level asset loader | `cryoxide_app::level` | Text spawn/boxes format, strict errors, built-in fallback |
| Rendering (basic) | `cryoxide_app` | PBR ground/boxes, capsule player, directional+ambient light, perspective camera |
| Player controls | `cryoxide_app` | WASD + Space movement, 1/G/Shift/Q equipment actions into queued `InputFrame`s (authoritative + replayable), mouse-look via core `CameraRig`, click cursor-lock |
| HUD | `cryoxide_app` | Bottom-left text line refreshed from authoritative sim state: HP, medkit/grenade counts, dash/surge readiness |
| Camera rig | `cryoxide_core::camera` | Target/smoothed yaw-pitch (shortest-path), speed-based FOV, grounded head-bob, eye position — deterministic trajectory tests |

## Missing (prioritized, see ROADMAP.md)

- Terrain/heightfield collision and rendering; slope/step handling
- Rigid-body physics backend (trait, impulses, materials, contacts)
- More item/ability kinds, ammo/equipment slots, weapon feel;
  menus beyond the single HUD line
- Vehicles and their dynamics
- NPC AI: perception, navigation, decision state machines
- Destruction, water, vegetation/environment interaction
- Skeletal animation, richer audio sample set/mixer,
  particles/effects, richer UI/menus beyond HUD + pause overlay
- Legacy proprietary asset-format loaders (each needs fixtures +
  differential tests before any compatibility claim)
- Camera smoothing/FOV effects/head-bob; stance system; swimming
  beyond basic buoyancy (diving, currents)

## Provisional implementations (explicit, documented)

- Level fallback layout when `assets/level1.txt` is absent
  (`level.rs::default`) — logged on stderr at startup.
- App input sampled in `FixedUpdate` without ordering guarantee vs
  the sim step (≤1 tick latency) — see `KNOWN_ISSUES.md`.
- Collision treats entities as AABBs (feet + height), not capsules.
