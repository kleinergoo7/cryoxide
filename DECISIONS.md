# DECISIONS.md — architectural decisions

## ADR-0: Target architecture divergences (approved)
Native Linux, x86-64 only. Rendering targets Vulkan (the original engine used D3D10/D3D9);
Bevy ECS and scheduling are retained. These are intentional
architectural divergences tracked separately (see `FIDELITY.md`
approved divergences) and never counted as fidelity failures against
the original title. **Superseded by ADR-5**: the primary renderer is
now Bevy (wgpu on Vulkan); the direct-ash renderer is archived.

## ADR-5: Bevy/wgpu is the primary renderer; ash archived (2026-12-14)
The app presents the world through Bevy's renderer (wgpu Vulkan
backend): static terrain/brushes/props are `Mesh3d` entities with
`StandardMaterial` (decoded DDS diffuse textures, vertex colors),
dynamic/water meshes are refreshed per frame, and the camera is a
Bevy `Camera3d`. The direct-ash backend (`cryoxide_vk`) moved to
`archive/cryoxide_vk`, excluded from the workspace and from the
runtime path; it remains available for reference. Rationale:
playable integration (HL2-RS philosophy) beats maintaining parallel
low-level GPU infrastructure; custom shaders/passes can still be
added through Bevy where a verified gap requires them.

## ADR-0b: CryEngine Z-up → Y-up coordinate mapping
World data is mapped `(x, y, z)CE → (x, z, −y)` (a proper −90°
rotation about X). Positions map directly; rotation quaternions are
conjugated by `q_R = (−√½,0,0,√½)`. Verified by the law
`R(q')·C(v) = C(R(q)·v)` on app tests. Terrain grid, brush placements
and character spawns all use this one convention.

## ADR-1: Pure-Rust deterministic core (`cryoxide_core`)
Simulation has zero external dependencies (own math, RNG, CRC, config
parser). Rationale: headless reproducibility and testability without
rendering/windowing stacks; snapshot bytes must not depend on library
versions. Trade-off: we maintain small utilities ourselves.

## ADR-2: Fixed timestep via scaled integer accumulator
`FixedClock` carries whole-microsecond remainders scaled by the tick
rate, so frame partitioning never changes tick counts. Float timers
rejected for the authoritative path (guide §16 determinism).

## ADR-3: SplitMix64 RNG
Integer-only, single-`u64` state (trivially snapshot-able), known
test vectors derived independently in Python. Not cryptographic;
modulo reduction in `range_u64` is documented bias-for-determinism.

## ADR-4: Snapshot format v6 with CRC-32 (`FPS1` magic preserved)
Format identifiers are compatibility surface: magic bytes stay `FPS1`
(history), payload version bumps explicitly. Corruption is a typed
error. Recordings embed the initial snapshot plus inputs and an
expected fingerprint, making replay a self-contained regression test.

## ADR-9: Snapshot format v7 (inventory/abilities/projectile combat)
Supersedes ADR-4's version: per-entity inventory stacks and
ability ready-at ticks, plus per-body damage/owner, are
authoritative state and belong in snapshots/recordings.
`FPS1`/`FPSR` magics preserved; fixtures regenerated
(fingerprint `0x92e9091591bb15c2`); v6 recordings are rejected
by version check (pre-1.0 format, no migration path promised).

## ADR-10: Snapshot/recording v8 — equipment input flags
`InputFrame` gained medkit/grenade/dash/surge flags so app key
bindings flow through the queued-input authoritative path
(replayable, recorded). Recording input encoding grew 4 bytes
per input, hence version 8 (payload fields unchanged from v7);
`FPS1`/`FPSR` preserved, fixtures regenerated
(fingerprint `0x8f4f4e92ad27a64b`).

## ADR-11: Snapshot format v9 — AI state is authoritative
Nav grid and per-entity AI agents (config + perception memory +
path + cooldowns) join snapshots/recordings; agents live in
`Simulation` keyed by entity id (not on `Entity`) so despawn
cleanup and one-agent-per-entity enforcement stay in one place.
`FPS1`/`FPSR` preserved; fixtures regenerated
(fingerprint `0x86dc73f16b6f7325`).

## ADR-12: Snapshot format v10 — vehicles are authoritative
Vehicle state (pose/speed/steering/driver/config) joins
snapshots; `InputFrame` gains throttle/steer/brake/enter/exit so
driving is recorded/replayable. Vehicle motion is a planar
bicycle model with per-axis static cancellation and surface
snap — deliberately provisional (no suspension/wheel dynamics),
documented in `docs/vehicles.md`. `FPS1`/`FPSR` preserved;
fixtures regenerated (fingerprint `0xf95e41c590e1be72`).

## ADR-13: Snapshot format v11 — environment state
Collider health (parallel to colliders, INFINITY =
indestructible), water regions, and vegetation join snapshots.
Destruction removes the collider (indices shift; events carry
the index at destruction time) and spawns deterministic debris
without consuming sim RNG. `FPS1`/`FPSR` preserved; fixtures
regenerated (fingerprint `0xe5f70c57484fd2f5`).

## ADR-14: Snapshot format v12 — rigid-body spin state
Per-body angular velocity, orientation quaternion, and scalar
inertia join snapshots. Spin is generated only by contact
friction impulses (coupled β/(1+β) model) and angular impulses;
CCD is velocity-adaptive substepping capped at 64 substeps
(radius/2 per substep), explicitly not swept time-of-impact.
`FPS1`/`FPSR` preserved; fixtures regenerated
(fingerprint `0xd06fd8aa17cb0c14`).

## ADR-15: Snapshot format v13 — sleep state and joints
Per-body sleeping flag/timer and the distance-joint list join
snapshots. Sleep requires calm velocities *and* support contact
(recent substep contact flag), so slow free-fall never sleeps.
Sleeping bodies are frozen and infinite-mass in slow contacts,
woken by impulses, fast impacts, or joint correction. `FPS1`/
`FPSR` preserved; fixtures regenerated
(fingerprint `0x8bafea52c88ad5a1`).

## ADR-16: Snapshot format v14 — ball-socket/spring/hinge joints
Three more joint families join snapshots (shared id counter
across joint types, restored past the max id). Ball-socket and
hinge anchors are body-local points rotated by body
orientation; hinge axis is world-fixed (documented
simplification). `FPS1`/`FPSR` preserved; fixtures regenerated
(fingerprint `0x661c800b534bd940`).

## ADR-17: Snapshot format v15 — motor/breakable joint options
Distance joints gain an optional break force; hinges gain an
optional motor target rate. Break semantics: per-tick
enforcement impulse estimate vs the limit, checked before
correction (joint removed + `JointBroken` event, no correction
that tick). `FPS1`/`FPSR` preserved; fixtures regenerated
(fingerprint `0x3f44345cbafa674d`).

## ADR-5: Axis-separated AABB collision (provisional)
X→Z→Y resolution against static AABBs with capsule-as-AABB entities.
Deliberately simple and deterministic for the playable prototype;
recorded as provisional in `IMPLEMENTATION.md`/`KNOWN_ISSUES.md` and
scheduled for replacement (slopes, sweeping, substeps) by test-driven
mini-goals — not presented as final physics.

## ADR-6: Bevy subcrates for the plugin, full Bevy for the app
`cryoxide_bevy` depends only on `bevy_app/ecs/math/transform` 0.17 so
its schedule tests run headlessly in seconds. `cryoxide_app` uses the
full default `bevy` for window/render/PBR. The plugin contract is
schedules, not frames: inputs are queued `InputFrame`s, state is
projected read-only.

## ADR-7: Strict config + level formats, loud failures, logged fallback
Unknown/duplicate/malformed config and level entries are errors.
The one deliberate fallback (missing level file → built-in layout) is
logged on stderr and documented as provisional.

## ADR-8: No external-title equivalence claims without an oracle
Differential testing currently proves self-consistency (replay,
trajectories). Fidelity claims require authorized reference evidence
and fixtures per the guide; none are made yet (see `COMPATIBILITY.md`).

## ADR-11: Modular restructuring mandate (2026-12-15)

Adopted by direct instruction: CryOxide is restructured into the
subsystems defined in `ARCHITECTURE.md` (Core, Runtime, World,
Physics, Assets, Animation, AI, Scripting, Gameplay, Rendering,
Audio, UI, Application, Tools) following the 10-phase sequence
there, without restarting the project or discarding verified
behaviour. Rules: one-way dependencies (core zero-dep), sim runs
headless without Bevy/GPU/audio, presentation writes only via
queued `InputFrame`s, explicit deterministic ordering, centralized
asset management, automated enforcement via
`tools/architecture_check.py`. Alternatives considered: big-bang
crate-per-subsystem rewrite (rejected: risks verified behaviour,
violates incremental/playability-first constraint) and
documentation-only compliance (rejected by instruction).
Exceptions require a new ADR with evidence; none approved.

## ADR-12: Retail menus reimplemented natively from measured SWF geometry (2026-12-15)

Decision: the start/frontend menus are reimplemented in Bevy UI
from decompiled `Menus_StartMenu.swf` evidence (shape polygons,
placement matrices, AS state machine) rather than by embedding a
Flash runtime or tracing screenshots — see `docs/retail_menu.md`
for measured constants and documented deviations. The background
video is the genuine `bg.sfd` frame sequence (native 29.97 fps)
repacked by `tools/extract_menu_bg.py`, not a generated stand-in
(the generated backdrop remains only as a missing-asset fallback).

## ADR-13: CryENGINE2 SDK source adopted as primary evidence (2026-12-15)

Decision: the user-provided CryENGINE2 SDK source tree
(`crysis1.7z`, extracted outside the repo) becomes the primary
evidence base for 1:1 reimplementation, superseding decompilation-
only inference where the two conflict. Method unchanged in spirit:
read the source semantics, reimplement idiomatically in Rust from
understood behaviour (no verbatim source copying, no proprietary
code at runtime), and verify with independent Python oracles +
Rust differentials against the authorized assets. First results:
Q-CGF-3 (`sh_opacity`), Q-CGF-4 (Timing chunk + MeshPhysicsData
header) and Q-HM-1 (height scale = `fHeightmapZRatio`, words 8/9
inert) resolved directly from `CryHeaders.h`/`terrain_load.cpp`.
The existing verified engine is retained and corrected
incrementally — a wholesale rewrite was rejected (ADR-11
playability-first constraint): every subsystem is now re-derived
against SDK semantics in dependency order (CGF/heightmap first,
then FlowGraph nodes, controller/physics constants, vehicles, AI).
