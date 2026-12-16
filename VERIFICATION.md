# VERIFICATION.md — results and discrepancies

All results below are from commands run in this workspace on
2026-12-13 (Fedora 45 container, rustc/cargo 1.100.1). Re-run them
with the commands shown; do not trust this file without re-running.

## Source-first verification (mandatory, 2026-12-15)

Every reimplemented behaviour requires: (1) cited SDK source
(file:line) for constants/algorithm/order; (2) an independent
oracle (Python float64 from the source formulas, or direct
asset/binary evidence) with a Rust differential; (3) boundary
tests (zero/negative/max, malformed inputs); (4) launched-binary
inspection for presentation-affecting changes. Source-vs-binary
version discrepancies (SDK newer than retail 6156) are recorded
in `SOURCE_MAP.md` with the resolution evidence. Internal tests
alone never count as external fidelity.

## Retail main menu (2026-12-15, latest)

- Geometry/behaviour evidence: FFDec exports of
  `Menus_StartMenu.swf` (354 shape SVGs, AS decompile of sprite
  405 frame 36) — see `docs/retail_menu.md` for the measured
  stage constants and the flag-layout decoding notes.
- Behaviour: hover selects + highlights (retail `menu_highlight`
  / `"over"`), Enter/click activates, exactly one submenu at a
  time, Quit opens the Shutdown confirmation (YES exits,
  NO/Esc returns) — verified headlessly via
  `CRYOXIDE_FRONTEND_SCRIPT="down,down,down,down,down,down,enter"`
  → log `frontend activate Quit (mouse=false)`, screen
  `Main -> Shutdown`, screenshot shows YES/NO rows.
- Video: container header reads 3444 frames @ 30000/1001 fps;
  two in-app screenshots 1 s apart differ by mean abs 1.2
  (video advancing at native rate while the menu is up).
- Full suite: `cargo test --workspace` → **532 passed, 0 failed**
  (69 app incl. new texture-rasterizer + Mods-scan tests, 3 bevy,
  452 core, 8 integration). Frontend oracle regenerated
  (`tools/frontend_oracle.py`, 104 records) and green.
- Screenshot comparison vs the retail reference frame: layout,
  panel/button chamfers, chrome, and island-video backdrop match
  at 720p; remaining deviations listed in `docs/retail_menu.md`.

## SDK client black frame (2026-12-15, reference build only)

Evidence (headless gamescope, DXVK 3.2.1, RX 580; captures via
CE2 `capture_frames` + real BMP/HDR save in the D3DX compat layer,
gated by `DX9C_CAPTURE_SKIP/MAX`):

- Backbuffer BMP at steady state (frame ~12000, HDR on): pure
  black (1152×720, 1 unique colour). Presentation exonerated
  (DXVK HUD ~330 fps presents).
- HDR target capture (`capture_file_format hdr`, BMP-encoded
  diagnostic): uniform saturated cyan (0, ≥1, ≥1) everywhere —
  no scene structure reaches the HDR target.
- `+r_HDRRendering 0` backbuffer: sky dome renders (cyan/yellow
  hemisphere oval) — scene drawing partially works without the
  tonemap pass.
- `mfFallBack` guard logging shows fallback HW-shader objects
  corrupted/freed (`m_Insts` array pointer = ASCII "ShaderS/"),
  i.e. the documented `mfPostLoadFX` UAF in FX loading. The
  guard patch (new `D3DHWShader` compat patch, verified
  byte-identical re-apply) stops the `[null+8]` `mfSet` crash
  and the precache recursion; it does not fix the UAF. Display
  remains black with HDR on — **not** claimed fixed.
- Also verified: `D3DXCompileShader` via upstream vkd3d-shader
  2.2 produces valid SM2/3 bytecode+CTAB (probe PASS); shader
  cache poisoning (profile-255 entries trusted by timestamp)
  reproduced and cleared.
- **Fix verified**: clearing the *entire* `User/Shaders` cache
  tree (`.fxcb` under `Cache/D3D9/**` was the surviving poison;
  clearing only `.cfxb` was insufficient) + the compat-layer
  post-END heap over-read fix (stop-on-match CTAB walk,
  ASAN whole-renderer build) restored compilation: 748 shaders
  compiled on first run, 0 `mfFallBack` warnings, HDR-on
  steady-state BMP (frame 80000) shows the tonemapped Armada
  view (foggy sky/terrain/structures) instead of black.
  Debug-time optimizations landed with it: wall-time capture
  gate (`DX9C_CAPTURE_DELAY_SEC`), watcher-kill on capture
  landing, parallel incremental ASAN builder
  (`scripts/build_asan_all.py`).

## Stored player facing (2026-12-15, latest)

- Gameplay fix: the player remembers the last supplied aim direction
  (`Entity.facing`, snapshot **v17**) and grenade/dash/fire fall back to it
  when no aim is supplied and the player is standing still (previously
  the fallback was horizontal velocity, i.e. zero while standing).
- Regression: `stored_facing_aims_grenade_while_standing_still` (throws
  east from a standstill with zero aim; explicit aim still wins).
- Fixtures regenerated for v17 (the recording wrapper shares the snapshot
  version): `sample.recording.bin` regenerated with the documented
  parameters and `sample-replayed.snapshot.bin` via `replay --snapshot`;
  `diff` vs the fresh scenario snapshot is IDENTICAL. The scenario
  fingerprint changed deliberately from `0x001ab6d334f65c24` to
  `0x5dc9a694c41e14e8` because the fix changes behavior when firing or
  throwing with no aim while stationary (documented, not accidental).
- Full workspace suite green under v17.


## Temporal and numerical dimensions measured (2026-12-15, latest)

`tools/determinism_audit.py` (thresholds in its docstring) →
`analysis/determinism_audit.json`:

```
PASS scenario_fingerprint_stable    ['da8e35b1a541d47f', 'da8e35b1a541d47f']
PASS scenario_snapshots_identical   IDENTICAL: snapshots match
PASS replay_pass                    REPLAY PASS: final fingerprint matches (0x001ab6d334f65c24, 30000 ticks)
PASS replayed_snapshot_identical    IDENTICAL: snapshots match
PASS oracle_differentials           9 passed / 0 failed
temporal_pct=100.0 numerical_pct=100.0
```

Folded into the criteria-v3 table (tools/fidelity.py): temporal applies
engine-wide, numerical is credited only to subsystems with an
INDEPENDENT_RUNTIME item. Accepted project fidelity remains 0.0% because
other applicable dimensions are still unmeasured; the upper bound is
unchanged at 18.2%.

## Gameplay performance fix (2026-12-15, latest)

- **Symptom (audited):** after starting a game, frames took the 250 ms
  `max_delta` clamp (FPS log showed exactly 4.0 fps) while menus ran
  at 60-72 fps.
- **Attribution:** `CRYOXIDE_SIM_PROFILE=1` (per-tick timer around
  `Simulation::step`) reported `38.03 ms/tick avg over 60 ticks`
  steadily. Inspection located `let terrain = self.terrain.clone();`
  in `step_inner` (island heightfield = 4096² f32 = 67 MB per tick).
- **Fix:** `Simulation.terrain` is `Option<Arc<Heightfield>>`, so the
  borrow-checker workaround clone is O(1). `set_terrain` wraps,
  `terrain()` returns `as_deref()`, snapshot capture clones the inner
  heightfield and restore re-wraps in `Arc`.
- **Measured after:** `sim profile 0.02 ms/tick` and `fps 71.9`
  (vsync-capped) for the same scripted session.
- **Regression:** `cargo test --workspace` → **519 passed, 0 failed**.
- **Runtime audit tool:** `tools/runtime_audit.py` with fixed,
  documented thresholds appends to `analysis/runtime_audit.json`;
  this session: performance_pct=100, stability_pct=100, visual
  checks pending calibration.

## Test suite

```text
$ cargo test --workspace
cryoxide_app:    49 passed
cryoxide_bevy:   3 passed
cryoxide_core:  393 passed (unit)
cryoxide_vk:    archived (archive/cryoxide_vk, 14 tests no longer in workspace)
integration:     8 passed (tests/minigoal2.rs)
total:          453 passed, 0 failed   (exit 0)
```

## 25% pass completion (2026-12-15, latest)

- **New independent oracles (3):**
  - `tools/terrain_patch_oracle.py` → 49 records: patch lattice snap,
    bilinear `height_at` clamping, grid-mesh normals/winding, world
    offset, world-XZ UV mapping (`getWorldUV` 0.125). Rust differential
    `terrain_patch_matches_python_oracle` (app) → ok.
  - `tools/presentation_oracle.py` (subagent, reviewed) → 240 records:
    `push_box` cube vertices/normals/uvs/indices (normal, zero, flat,
    negative half extents), `mip_chain` (7 images / 19 levels incl.
    5x3, 6x2, 7x4, 1x5; floor-averaging rule and dropped odd trailing
    texels documented), `compute_tangents` (shared-vertex accumulation,
    degenerate UV tri, out-of-range index, short UV array),
    `sky_dome_mesh` (3 radii: positions/normals/uvs/gradient colors/
    winding). Rust differential `presentation_oracle_fixture_matches`
    → ok; no discrepancy between Rust and the spec.
  - `tools/frontend_oracle.py` → 77 records: settings adjust
    sequences, load-time clamps, file parsing (malformed/unknown/
    non-finite/shadow spellings), canonical settings text, screen-sync
    gating, wrap-around navigation, per-screen item lists, latest-slot
    selection (tie rule now documented: highest slot number), script
    token parsing. Rust differential
    `frontend_matches_python_oracle` → ok.
- **Promotions (all backed by the above):** rendering-presentation
  "FULL island map in app" and "Bevy wgpu world presentation" →
  verified (10.0 → 30.0%); app-executable "settings screen" →
  verified (12.5 → 25.0%). Evidence classes set to INDEPENDENT_RUNTIME.
- **Workspace:** `cargo test --workspace` → **519 passed, 0 failed**.
  Generated matrix: overall fidelity **52.6%**, independent 37.6%;
  **every subsystem ≥ 25%** (the 25% pass is complete).

## Evidence reclassification pass (2026-12-15)

- **10% floor pass:** the independent Python-oracle differentials were
  re-run in this tree and are green:
  `cargo test -p cryoxide_core --lib matches_python_oracle` →
  `9 passed; 0 failed` (raycast, controller, camera, environment,
  vehicle, AI, physics, heightmap, DDS-oracle). Items backed by these
  oracles were promoted from *tested* to *verified*
  (INDEPENDENT_RUNTIME), never the self-oracle-only ones:
  - character-controller 0 → 60.0 (AABB/step-up/ramps, terrain
    collision, slope projection; water/swim and swept capsule stay
    tested)
  - camera 0 → 66.7 (smoothing/FOV/bob, recoil/trauma/dip; recorded
    replay stays tested)
  - combat-interaction 0 → 25.0 (raycasts only; the other three items
    have unit tests, not independent evidence)
  - vehicles 0 → 50.0 (bicycle model, surface snap; enter/exit stays
    tested, 3D orientation missing)
  - environment 0 → 75.0 (destructibles, buoyancy, trampling;
    destruction chains stay tested)
- **25% pass start:** physics oracle scenarios (spin, sleepwake, ccd,
  pair) are covered by the same passing differential; rotation/spin-up,
  sleeping/wake, swept-TOI CCD and body-body CCD promoted to verified →
  physics-rigid-bodies 16.7 → 83.3 (joints stay tested: not in the
  oracle fixture).
- Generated matrix: overall fidelity 30.9% → **50.2%** (independent
  35.2%); every subsystem is now ≥ 10%. Still below the 25% gate:
  rendering-presentation 10.0 and app-executable 12.5 (next).

## Spawn-view resolution (2026-12-15)

- Centre-column pixel samples in-game (`CRYOXIDE_FRONTEND_SCRIPT=enter`,
  capture after start) before the fix: y0–240 uniform (111,111,111) sky.
  After baking the gradient into a 2×64 texture: y0 (33,83,177) →
  y360 (48,97,180), a continuous blue gradient with the horizon at
  mid-screen (pitch 0), which is the expected view.
- Supporting evidence: `spawn-view probe forward: StaticBox at 47.57 m`,
  `right-30: Terrain at 52.34 m`, `left-30: Terrain at 27.81 m` (nothing
  close to the eye); no visual change with vegetation caps 1/1
  (`CRYOXIDE_VEG_CAP=1 CRYOXIDE_COVER_CAP=1`), fog off
  (`CRYOXIDE_NO_FOG=1`), sky off (`CRYOXIDE_NO_SKY=1`), or all
  presentation categories hidden (`CRYOXIDE_HIDE_WORLD=props,veg,
  statics,decals,strips,ocean,dynamic,viewmodel`).

## Asset-loading batch verification (2026-12-15)

- **Full suite:** `cargo test --workspace` → **516 passed, 0 failed**
  (core lib 444).
- **pak index:** `cargo test -p cryoxide_core --lib pak` 11 passed.
  New tests: every entry name (and backslashed form) resolves to the
  same entry with the original unnormalized query preserved on
  NotFound; duplicates (exact + normalization collision) resolve to
  the first central-directory entry in both memory and streaming
  modes; empty-index fallback still resolves; real `GameData.pak`
  differential checks all 5,139 entries against an independent
  first-occurrence map and byte-compares 4,032 extracts.
- **DDS:** `cargo test -p cryoxide_core --lib dds` 23 passed. Synthetic
  uncompressed multi-mip (per-level dims/offsets/pixels, pitch
  independence), DX10 RGBA8/BGRA8/BC1/BC2/BC3 mapped, DX10 BC7 →
  `UnsupportedDxgiFormat(98)`, unknown DXGI → typed error, truncated
  extension/payload/later mip → `Truncated`, garbage fuzz no-panic,
  and real-file multi-mip FNV-1a32 differentials against a Python
  oracle (`cloud_shadow.dds` 512² BGRA32 10 mips, `gradb.dds` 32²
  BGR24 6 mips). No DX10 assets exist in the extracted set (census).
- **Level parent transforms:** `cargo test -p cryoxide_core --lib
  level` 11 passed. The real island mission differential asserts 4,146
  `<Entity>` tags scanned to exact document end, 3,657 emitted (3,653
  authored + 4 inherited), every authored position bit-identical, and
  the 4 inherited positions; synthetic chains cover 3 levels, forward
  refs, missing parents, cycles and property attachment.
- **Spawn-view bisect:** with `CRYOXIDE_VEG_CAP=1
  CRYOXIDE_COVER_CAP=1`, `CRYOXIDE_NO_FOG=1`, `CRYOXIDE_NO_SKY=1`
  (and both), window captures show no change in the grey fill vs the
  full run. Together with the earlier collision-proxy skip this
  exonerates brushes, vegetation, fog and sky; recorded in
  KNOWN_ISSUES.

## Frontend milestone verification (2026-12-14)

- **Full suite:** `cargo test --workspace` → app 61, bevy 3, core 432,
  integration 8 = **504 passed, 0 failed**.
- **Headless scripted walk (no synthetic input):** run with
  `CRYOXIDE_FRONTEND_DEBUG=1 CRYOXIDE_FRONTEND_SCRIPT="enter,tab,down,
  enter,down,enter,enter,tab,down,down,down,down,enter,down,enter,tab,
  down,down,down,down,down,enter"`. Log evidence (exit 0):
  `Loading -> Main`, `activate NewGame`, `Main -> Pause`, `activate
  SaveCheckpoint` → `saved slot 1 (tick 209) [ok]`, `slots: 1 populated
  ... continue=Some(1)`, `activate LoadGame` → `Pause -> Load`, `activate
  Slot(1)` → `loaded slot 1 (tick 209)` → `Load -> Main`, `Main ->
  Pause`, `activate QuitToMenu` → `Pause -> Main`, `activate
  ContinueGame` → `loaded slot 1 (tick 209)`, `Main -> Pause`, `activate
  Quit` → `quit from frontend`. No xdotool/keyboard injection is used;
  the scripted tokens are merged with real input inside the app.
- **Screenshot checks (focus-guarded automation):** Main menu (title
  block, rows), Settings (FOV/sens/volume/shadows/Back rows with
  values), Credits, Load, in-game after New Game, Pause menu; and a
  **mouse click** on the SETTINGS row opened the Settings screen.
- **Settings persistence:** adjusting FOV in the Settings screen wrote
  `config/settings.cfg` (`fov_deg = 80`, `shadows = true`); restored
  after the test.
- **UX gap found and fixed by the walk:** after loading a slot the
  remembered screen stayed `Load`, so the next Tab reopened the slot
  list instead of Pause; successful loads now return the shell to
  Main.

## Batch 1 verification (2026-12-14)

- **Full suite:** `cargo test --workspace` → app 57, bevy 3, core 423,
  integration 8 = **491 passed, 0 failed**. (One app test updated:
  all 103 island solids are collision proxies, so the brush mesh is
  empty by design — see below.)
- **Animation oracle differential (new):** `tools/anim_oracle.py`
  (float64, first-principles) vs `cgf.rs CafTrack::rotation_at/
  translation_at`, `rest_local_matrices`, `evaluate_pose`,
  `OldCafTrack::sample_at`, `evaluate_pose_old_caf`, and `anim.rs`
  stateless/procedural APIs — 401 fixture records, tolerances per
  oracle header (quats 2e-6, FK 5e-6, proc phase 1e-4). Two failures
  during integration were test-parser bugs (tracksample flags,
  otrack grouping), fixed in the Rust test, engine untouched.
- **AI oracle regenerated:** Python oracle now implements LOS
  string-pulling; exact waypoint equality restored (52 queries).
  Smoothing unit tests: straight 9→1, detour 27→3, no wall cutting.
- **Destruction chains:** 6 targeted sim tests (A→B→C→D chain, exact
  splash amount/radius boundary, indestructible immunity/no
  conduction, BFS event order, multi-neighbour stacking,
  simultaneous-impact remapping after chain removals).
- **Audio audit D1/D2/D5:** regression tests in `audio.rs`
  (ProjectileHit → target eye at correct volume; base_volume field).
  Runtime (debug log): `audio cue Land vol 0.58 pan 0.00 tick 21`
  (player) + enemy Land cues pan ±0.96 — spatial cues fire with the
  new single-owner attenuation. Human audibility still unverified.
- **Performance (release, RX 580, spawn):** shadows-on defaults
  (caps 300/type, 2000 cover, NotShadowCaster on veg/clouds/decals/
  strips) → 71.9 fps lines (144 frames/2.00 s exact-repeat = vsync
  cap suspected; `CRYOXIDE_VSYNC=0` available). Earlier baselines:
  ~33 fps full caps shadows-on, ~45 capped, ~181 shadows-off+vsync-off.
  Retail same-scene baseline: 109.7 fps (DEBUG save, 1080p HighSpec).
- **Spawn-view diagnostic:** FPS log now prints eye/yaw/pitch.
  Measured at spawn: eye=(1451.7, 105.0, −2104.6), yaw=−0.04 rad
  (downhill +Y CE verified against the heightfield: +Y CE drops
  102.9→100.7 within 8 m; −Y CE rises to 118.7), pitch=0. The spawn
  screenshot is nevertheless dominated by grey geometry metres
  ahead. Brushes were exonerated by experiment: all 103 solids are
  `collision_proxy_nomaterialset` and are now skipped visually
  (`skipped 103 collision-proxy brushes` logged; colliders kept) —
  the grey fill is unchanged, so the occluder is other spawn-local
  geometry (typed vegetation ~6 m from spawn is the prime suspect).
  Recorded in KNOWN_ISSUES; not a regression (pixel-identical view
  before/after this batch's changes).
- **Enemy skinning:** Helena full-body (4516 verts) skinned per
  patrol agent with idle/walk/run blends; spawned at
  (1459.7, 104.0, −2102.6) / (1443.7, 103.2, −2102.6). Visual
  confirmation blocked by the spawn-occlusion issue above.

## Heightmap vegetation-tail probe + audio/interactive verification (2026-12-14)

**Vegetation tail (measured, decode NOT completed):** after the
21,845-node height walk ends at offset 8043446 (0 resyncs), a
2,946,939-byte tail remains. Structure findings (Python oracle):
16 zero bytes, then f32 triple `(8192, 8192, 8192)` (AABB-like
root), packed words `64565, 341`; dense region from ~64 KB with
zero-run periodicity 115 B (66×), 230/345/460 harmonics; records
contain AABB-like equal triples (2048³, 256³, 128³…) and
instance-like floats (`30.41, 49.19, 79.11, scale 0.8` in one
record) — consistent with a second (vegetation) quadtree stream,
but no validated node walk was achieved this session and no zlib
streams exist in the tail (candidate scan to 512 B + all zero-run
starts: 0 hits). Type table identified: S1 named records = 128
vegetation CGF paths (e.g. `palm_tree_large_a.cgf`,
`frozen_nicegrass_green_m.cgf` = the header vegetation layer).
Verdict: encoding remains unresolved beyond this structural
evidence; demo instances remain the presentation (see
KNOWN_ISSUES). This is a multi-session RE target, not guessed.

**Vegetation blocks (session 5, 2026-12-14):** resegmentation
cracked: sector = `{43B pre-header}{24B header}{count triples}`
where pre-header = `{u32 13, f32 bboxMin3, f32 bboxMax3, u32 0,
f32 Y, u32 packed, 3B}` — A/B "footer triples" are the NEXT
sector's bbox corners (verified vs instance bboxes at 6 sites;
first pre-header at tail+161). Signature scan (tag 13 + bbox +
zero word + count==runlen) finds exactly the 92 block-1 sectors
tail-wide. Block 2 starts at tail+62720 with a different header
shape (tag 14, signed float fields — packed instances of another
type, ~3.4 KB, then marker-prefixed `[1.0, 0.5, -1, -1, 0, 1]`
triple blocks, 23 marker sites). The shipped run-based extractor
already captures instances from every triple block; packed-block
payload encoding and block→type assignment remain open.

**Vegetation octree typed instances (session 7, 2026-12-14,
decoded + spawned):** the packed blocks after the triple sectors
are an **octree stream** (decompiled loader `FUN_301a7f40`:
33-byte node headers `{tag=2, bboxMin[3], bboxMax[3], payloadSize,
childFlags}`, pre-order, payload = typed records; processor
`FUN_301a5330`). Core decoder `vegetation_octree_instances`
self-validates by walking to exact EOF (island start tail+64594:
3,811 nodes, **38,387 type-2 instances**, 111 S1 types incl.
hill/palm trees, bushes, rocks; core start 22336 walks clean
with 0 instances). Type-2 record (62 B): pos@+4 (node-local →
world = nodeMin+local verified vs terrain z), scale f32@+0x37
(median 1.0), type byte@+0x3b → S1 index, flags@+0x24 (10
distinct values; rotation undecoded → deterministic hash yaw).
Runtime spawns typed instances grouped by type (real per-type
models, authored scale) filtered to the terrain patch: test
patch placed 5 (3 types); spawn patch places **0** — measured
nearest typed instance is 1,377 m from spawn (forest vs beach
valley; within ±1030 m patch box: 0, within ±1500 m: 775), so
spawn screenshots correctly show none. Placement is proven by
counts/differentials, not by a spawn-area screenshot.

**Vegetation packed blocks (session 9, 2026-12-14, type-1
static objects + type-12 strips decoded + spawned):** type-1
(132 B): world bbox +4/+16 (1519/1774 inside own node, rest
straddle — absolute, unlike type-2 node-local), position +43
== matrix translation column +83/+99/+115 (1774/1774), 3×4
affine at +71 row-vector convention (normalized rows
orthogonal det +1, equal row lengths = uniform scale
0.27..10.49 on 1774/1774), model idx i32 @127 → section A
(245 recs; rec0: A[1]=kuanti_hull_island), material idx i32
@119 → section B (100 recs; rec0 B[17]=kuanti_lowpoly).
Convention differential (app test): transformed model-geom
bbox vs record bbox — row-vector err {0.67, 2.35, 2.77, 6.73,
6.85, 14.97} m on 6 models, transposed always worse
{2.55..17.75}; residual from LOD/padding on large models.
Duplication: 38/1774 exact (<0.6 m) mission matches, median
nearest 6.1 m (density coincidence) → distinct statics.
Runtime: 640 placed (91 groups) in spawn patch. Type-12
(155 B + count×12): 24 island records (subagent probe +
independent oracle), matrix @+47 (row3=+Z planar, 24/24),
+43 is an id word (0xc377e53b rec0) NOT a position,
material @107 = 19 (B[19] ocean) on 24/24, counts 40×20 +
44×4 = 976 entries (absolute world z≈99.4–101.1 waterline),
tail111 3 tuples only. Spawned as provisional foam quads
(736 in spawn patch). Core: `vegetation_static_objects` +
`vegetation_strip_patches` with synthetic + real tests.

**Vegetation packed blocks (session 8, 2026-12-14, decals
decoded + spawned):** type-9 records (115 B) fully mapped from
the decompiled processor + data: bbox corners at +4/+16, centre
at +47 (the warning-path position), orthonormal basis at
+71/+83/+95 (1101/1101 unit), material byte at +111 (high bytes
are flags), float at +32 is a size-like field (median 83 cm).
Core `vegetation_decals` + runtime merged quads per section-B
material (562 placed in spawn patch, visible as dark ground
streaks in shot36). Type-2 rotation source: flags@+0x24 proved
per-type (10 values, type-correlated), second triple is the
bbox max corner — no per-instance yaw in the record; hash yaw
retained. Type-1 (132 B static objects) and type-12 records
remain stride-only.

**Vegetation packed blocks (session 7, 2026-12-14, clouds
decoded + spawned):** the 284-byte tag-14 chunks are **type-14
records** (decompiled payload processor: 71-byte records, 4 per
chunk) — “distance clouds”, not vegetation. Core decodes them
(`vegetation_clouds`): backward walk from the octree start
reaches exactly 27 records / 1,917 bytes (island), material
indices 12,13,14,15… into the section-B brush list (real
`Materials/clouds/distanceclouds_*` .mtl files); synthetic + real
differentials pinned. Runtime spawns all 27 as soft-blend quads
stretched between decoded endpoint pairs (provisional
presentation vs the engine billboard path; placement log +
test assert are the evidence — spawn-frame sky crop shows no
distinct clouds: altitude 700 m+ and soft alpha). Type-2
rotation: the flags word at +0x24 is per-type (10 distinct
values, type-correlated — e.g. 0x804 ≈ only types 9/10), not
per-instance yaw; rotation source remains unidentified,
deterministic hash yaw used.

**Vegetation packed blocks (session 6, 2026-12-14):**
block 2 (from tail+62677) decomposes into **284-byte chunks**
(7+ with tag word 14, then a format switch): 40-byte header
`{tag14, 6 floats, 0, f32 ~1e5, 0, 0x6464…}` + 244-byte packed
payload. Falsified for the payload: f32-triple strides 12–68
(none >60% plausible), u16-quantized triples at strides 6–24
(cluster spread ≈ uniform-random ~2900 over 8192²), raw deflate.
Remaining hypothesis class: bit-packed/delta-coded instances —
needs a dedicated bitstream-analysis session. Triple blocks
(marker-prefixed) after block 2 are already captured by the
shipped run extractor.

**Vegetation packed sectors (session 3, 2026-12-14, still open):**
post-grass-group structure is consistent across sectors: after a
66-triple grass sector (24 B header `{count=66, 0, f32, 0, f32,
packed}`) comes word `13`, exactly 2 more plausible triples, then
a `(0.0, Y, ~0)` triple (Y = 711.39 / 416.41 / 1227.97 at three
sites) followed by packed bytes (u16 patterns `0xdd30ef40`,
`0x64640000` recurring). Strict header signature
(`count==runlen && word1==0`) occurs at only 6 sites tail-wide
(gaps 2596–32880 B; packed remainders 1780–32064 B). Falsified for
the packed payloads: raw deflate (one degenerate 169 B hit),
f32-triple strides, u16-triple quantization at sector scale.
Packed (tree) instance encoding remains unresolved; the shipped
decoder extracts triple sectors only (documented heuristic).

**Vegetation packed sectors (session 4, 2026-12-14, block format
identified, packed payload still open):** sector walk from the
first header (tail+204) validates **92 sectors / 4,696 instances**
with exact arithmetic `24 + count*12 + 43` (footer first word 13
in 91/92, 14 in the last; pinned as a unit test). The stream then
switches format at tail+62720: a ~3.4 KB packed-only block, then
triple runs prefixed by a repeated float marker
`[1.0, 0.5, -1.0, -1.0, 0.0, 1.0]` (not count headers). So the tail
is multiple concatenated blocks with different encodings; the
run-based extractor already captures instances from all triple
blocks (6,610 island-wide) regardless of block boundaries.

**Vegetation-tail session 2 (2026-12-14, partially cracked):**
dedicated decode session — falsified first: float-record stride
scan from file start (headers interleaved, so <50% plausible),
square-AABB scan (615 hits), height-node header at root (fails
validation). Then cracked via run analysis: ground-cover sectors
store instances as **12-byte f32 position triples** in runs,
preceded by 24-byte headers `{u32 count, u32 0, f32, u32 0, f32,
u32 packed}` (verified at 4+ sites; header floats' semantics
unpinned — possibly density/scale). Core gained
`vegetation_instances()` (run extraction with tightened
plausibility: nonzero-but-<1e-6 components rejected as int-word
reads) + `after_b_stream_end()`. Differentials: island 6,610
instances (2,422 headed), known instance `(1313.874, 3132.146,
101.08)` present; core 4 instances (Voxel-section tail, empty
veg layer — shares the root-AABB format at 2048³). Runtime:
2,246 patch instances spawned as merged frozen-nicegrass cover
(1.5× scale, Mask alpha, two-sided — culling hid cards after
CE→Bevy conversion); nearest instance to spawn is ~105 m, so
spawn-frame screenshots show no obvious tufts (density, not
absence — placement log + counts are the evidence). Packed
sectors (trees etc.), per-instance rotation/scale/type remain
undecoded. Human audio/feel verification remains blocked as
recorded below.

**Audio (measured; audibility to a human still BLOCKED):**
found and fixed a real bug — bundled cue samples never loaded
(AssetPlugin base = exe dir `target/debug/assets/`; assets live
at workspace `assets/`). `file_path` now points at
`CARGO_MANIFEST_DIR/../../assets` (compile-time). After fix:
`Path not found` errors 4 → **0**. Host audio is present
(`/dev/snd` playback PCMs, PipeWire socket) contrary to earlier
"no device" notes; no cpal/ALSA errors in log. Cue telemetry
under scripted input (`CRYOXIDE_AUDIO_DEBUG=1`): spawn Land cues
tick 21 (vol 0.58 pan 0.00 player; 0.40 pan ±0.97 enemies), and in
one run Jump (tick 134) + Land (tick 185) from W+Space input.
What remains unverified: actual audibility/quality to a human
listener (no human in this environment) — recorded as blocked,
not passed. Music decode remains bit-verified vs GStreamer
(lag 0, cos 1.00000) from earlier cycles.

**Movement/camera interactive feel (measured partially, human
verification BLOCKED):** scripted xdotool input over real runs:
W forward + Space produced the Jump/Land cue pair above and
visible translation (screenshot pairs); synthetic mouse-look
(click-grab + relative motion) reproducibly corrupts pitch
(camera underground in shot20/23_move) — a capture-method
limitation, additionally typed text input drives gameplay keys
(`e` enters the vehicle). Closed-form controller/camera
trajectories remain unit-verified in core; *feel* (acceleration
curve, bob amplitude, FOV kick) still needs a human session.

## Independent heightmap oracle (2026-12-14, latest)

`tools/heightmap_oracle.py` reimplements from spec: the
40-byte header parse, S1/A/B section walks (standard + fleet
layouts, name-hash fennel), and the afterB quadtree stream
walk (41 B headers, validation set, exact size formula,
≤4096 resync) plus leaf height_at (first containing leaf,
edge-inclusive bilinear). Rust differential
`heightmap_matches_python_oracle` asserts on island/core/
fleet: header fields, section counts + name hashes,
after_b_offset, node counts (21,845 / 1,365 / 5,448),
stream ends, full node-stream FNV hash (offsets, AABBs,
sample counts, u37, all u16 samples), and 4,800 height
samples within 2e-3. afterB+height_at and fleet-walk items
reclassified INDEPENDENT_RUNTIME (header/sections items stay
SELF_ORACLE: the 11-level census exceeds oracle coverage).
Overall independent: 31.8% → 33.5%; terrain-heightmap
0% → 25%.

## Independent environment oracle (2026-12-14)

`tools/environment_oracle.py` reimplements from spec:
vegetation trampling (10/s entity damage, vertical-span +
strict 2D-distance tests, removal at zero health; f32 health
arithmetic matched), water buoyancy (0.15 sink gravity,
0.92 drag, −2 m/s sink clamp, swim-up impulse), and collider
destruction (health subtraction, removal, deterministic
index-derived 3-chunk debris) with debris trajectories stepped
by the physics spec. Rust differential
`environment_matches_python_oracle` replays all three
scenarios through the real Simulation: plant health/alive
exact over 300 ticks (incl. elevated-plant vertical-fail and
edge-distance boundaries), water pos/vel ≤3e-3 over 600
ticks, destruction health/debris states exact over 400
ticks. Three environment items reclassified
INDEPENDENT_RUNTIME (vehicle trample remains unit-tested;
propagation chains still missing). Overall independent:
28.5% → 31.8%; environment 0% → 75%.

## Independent AI-navigation oracle (2026-12-14)

`tools/ai_oracle.py` reimplements from spec: NavGrid::build
blocked-cell rasterisation (radius-expanded footprints +
vertical-span test), 4-neighbour A* with Manhattan heuristic
and (f,h,cell_index) tie-breaking (no closed-set skip, goal
replaced by exact goal point), and perceive() (range, FOV
cone with close-range omnidirectional, LOS slab raycast).
Rust differential `ai_matches_python_oracle` asserts exact
blocked grids (2 scenes incl. above/below-span exclusions),
exact waypoint sequences for 52 queries (incl. unreachable
and out-of-bounds), and identical perception winners for 30
random cases. Perception and NavGrid/A* items reclassified
INDEPENDENT_RUNTIME (memory/investigate and steering remain
sim unit tests). Overall independent: 26.3% → 28.5%;
ai-navigation 0% → 33.3%.

## Independent rigid-body oracle (2026-12-14)

`tools/physics_oracle.py` reimplements the
SimplePhysicsBackend spec in float64 (substepped
semi-implicit Euler with velocity-adaptive CCD substeps,
swept sphere-AABB/sphere-sphere/ground TOI, reflect-with-
friction + rolling spin, discrete contact resolution,
sleep/wake), sharing no code with physics.rs. Five
scenarios (drop+bounce with spin, wall impact, unequal-mass
pair collision with friction, 300 m/s vs 0.15 m wall beyond
the substep cap, rest->sleep->hard-hit wake; 3,320
body-states) replay through `SimplePhysicsBackend` in
`physics_matches_python_oracle`: position/velocity ≤5e-3,
angular velocity ≤1e-2, quaternion ≤5e-3 (sign-aware),
sleeping flags exact. Five physics items reclassified
INDEPENDENT_RUNTIME (joints remain unit-tested; terrain
contacts unit-tested — oracle scene uses statics/ground/
bodies). Overall independent: 19.1% → 26.3%; physics
0% → 83.3%.

## Independent vehicle oracle (2026-12-14)

`tools/vehicle_oracle.py` reimplements the bicycle-model
spec in float64 (steering slew, brake/engine accel, linear
drag, speed clamp, `yaw_rate = speed/wheelbase·tan(steer)`,
kinematic integration, surface snap), sharing no code with
vehicle.rs. A 1,200-tick program (full-lock turns, braking,
reverse, mixed 30/60/120 Hz dt, surface-height steps) replays
through the real `Vehicle` in `vehicle_matches_python_oracle`:
position/yaw/speed/steering match per tick (pos ≤5e-3,
yaw ≤3e-3 angular). Bicycle-model and surface-snap items
reclassified INDEPENDENT_RUNTIME (enter/exit + driver sync
remain unit-test-only). Overall independent: 16.9% → 19.1%;
vehicles 0% → 50%.

## Independent camera oracle (2026-12-14)

`tools/camera_oracle.py` reimplements the CameraRig spec in
float64 (exponential smoothing with shortest-path yaw wrap,
speed-FOV/bob, recoil half-life decay, linear trauma decay
with SplitMix64 shake from the published algorithm, landing
dip), sharing no code with camera.rs. A 600-tick scripted
stream (varied dt 30/60/120 Hz, mouse, speeds, grounded
windows incl. landings, recoil/trauma impulses, negative
trauma) is replayed through the real rig by
`camera_matches_python_oracle`: yaw/pitch/view/FOV/recoil/
shake/trauma/bob/forward/eye all match per tick
(tolerances 1e-6..2e-3 by quantity). Smoothing/FOV/bob and
recoil/shake/dip items reclassified INDEPENDENT_RUNTIME
(recorder round-trip stays SELF_ORACLE). Overall
independent: 14.6% → 16.9%; camera 0% → 66.7%.

## Independent character-controller oracle (2026-12-14)

`tools/controller_oracle.py` reimplements the documented
60 Hz integrator in float64 from the spec (jump impulse,
clamped accel, gravity, 0.98 friction multiplier, substepped
axis-separated swept-AABB, step-up ledges, terrain snap +
steep-face block, slope tangential gravity with static stick,
ground clamp), sharing no code with sim.rs. Four scenarios
(flat accel/jump/friction, wall block, step-up ledge, terrain
slope stick+slide; 1,020 ticks) are replayed through the real
Simulation by `controller_matches_python_oracle`: position +
velocity agree within 3e-3 and grounded exactly on every
tick. AABB/step-up, terrain collision and slope physics items
reclassified INDEPENDENT_RUNTIME (ramps and water remain
unit-test-only, honestly scoped). Overall independent:
10.5% → 14.6%; character-controller 0% → 60%.

## Independent raycast oracle (2026-12-14)

Combat raycasts raised from SELF_ORACLE to
INDEPENDENT_RUNTIME: `tools/raycast_oracle.py` is a
first-principles Python implementation (slab-method AABB,
dense-march + 80-step bisection on the bilinear heightfield,
central-difference normals per spec, analytic ground plane)
sharing no code with the Rust implementation. It emits
`analysis/fixtures/raycast_oracle.txt` (400 rays: aimed at
colliders + seeded random, tie-margin filtered); the Rust
differential test `raycast_matches_python_oracle` asserts
kind/distance/point/normal agreement on all 400
(none 203, ground 108, terrain 61, box 20, ramp 8).
Bodies/entities paths remain unit-test-only (honest scope).
Overall independent verification: 8.8% → 10.5% (combat 25%).

## CWaterWaveRenderNode setters decompiled (2026-12-14)

Type-12's engine class resolved by decompiling the loader's
constructor (FUN_300cd550 → `CWaterWaveRenderNode`, default
material `Materials/Ocean/water_wave`) and its vtable setters
(+0x1a8 FUN_300d1ac0, +0x1b0 FUN_300cc930 = 56-byte memcpy to
obj+0xa0). The +0x1a8 setter stores word43 at obj+0x38 as the
registry map key (unique on 24/24 — now test-pinned), copies
the 3×4 matrix to obj+0xe8, and calls builder FUN_300cd720:
inverts the matrix, transforms entry points to local space
(4 points/iteration over the duplicated-section stream),
accumulates local bounds (obj+0x118..0x12c) later mapped to a
world AABB (FUN_300ccbf0), and an obj+0x40 tessellation
estimate `mean(ceil((x+y+z)·333.33))` per section. Base setter
FUN_300d16e0 stores points + matrix + {field99,field103} pair
(points container +0x60) + tail copy. No geometry beyond the
points is generated CPU-side — subdivided wave displacement
is shader/render-callback work, so our ribbon of the raw
points (differential-verified) is the correct CPU geometry;
UV-from-local-coords vs our across/along UVs remains the one
provisional choice, and tail111's per-field shader roles are
documented as struct floats 3..13 (constructor presets
[5,2,8,2,0.75,0.2,5,-1,-1,0,1] vs file tuples sharing the
[-1,-1,0,1] tail). Artifacts archived in
`analysis/decompilation/Cry3D-stripobj|stripv|stripbuild|stripgen-*`.
Runtime unchanged: 184 ribbon quads in spawn patch.

## Type-2 field32 model diagonal (2026-12-14)

Continuing the field32 decode: implied model diagonal
`field32/(0.3·byte40·scale)` is EXACTLY constant per S1 type
(spread ~1e-7, all 98 types with ≥5 instances). Against CGF
header bbox diagonals the ratio clusters perfectly as
`tail6 × 31/60` where tail6 is the f32 at S1 tail+24
(values 0.2/0.4/0.5/1/2 island-wide) — i.e.
`field32 = 0.155 × byte40 × scale × tail6 × headerBboxDiag`.
Permanent app differential `field32_model_diag` asserts this
per type over ≥70 loadable types. Type-9 probed and closed
as approximate-only: no record-derived diagonal (AABB, quad
diag, width/height, per-material grouping) reproduces its
field32 (best median relerr 0.11) — the editor diagonal came
from the authored decal size before AABB padding; carried raw.

## Type-2 position bug + field32 (2026-12-14)

**Bug found + fixed:** type-2 record positions are
world-absolute, but the decoder added node_min — all 38,387
typed instances were misplaced (0 in spawn patch; computed
nearest-to-spawn 1,376 m). Evidence: 33,321/38,387 triples
inside their node bbox as world coords, 0 local-only; true
in-patch count 19,444, nearest 6 m. Synthetic + real tests
updated (pinned instance now (27.144,45.925,78.863); in-patch
assert >15,000). Runtime: typed vegetation 12,229 placed at
spawn (was 0), trees/bushes visible in shot42. Follow-on:
typed layers now consume the shared 160-textured-material
budget before clouds/decals/strips, whose groups previously
were dropped at the cap — they now keep the group with the
flat fallback material (clouds back to 27 placed).

**field32 solved (types 1/12/14):** `field32 = 0.3 × byte40 ×
bboxDiagonal` exactly (relative error ~1e-7 island-wide;
byte40 ∈ {35,40,60,100,150,250} acts as percent scale on a
30×-diagonal base view distance). New core differential test
over all 1,774 + 24 records. Types 2/9 share the family but
their diagonal comes from model geometry, not record triples
(median relerr 0.54/0.11 with record-diag variants) — carried
raw (`field32`/`byte40` now exposed on `VegOctreeInstance`).

## Type-12 strip ribbons (2026-12-14)

Entry stream structure (all 24 records): alternating strand
pairs are cross-sections; every section after the first is
duplicated once (editor triangle-strip join). Non-degenerate
triangles of the strip over the raw stream exactly equal the
quads between consecutive unique sections, with diagonal
B_k–A_{k+1} (the other diagonal was caught by the differential
test and fixed). `build_strip_mesh` now emits those ribbon
quads (geometric normals up, UV = across×field99, along×field103
— UV scaling is the only provisional part). Differential test
`strip_ribbon_matches_entry_strip`: synthetic set-equality
plus real island — every strip yields uniqueSections−1
non-degenerate quads from its own entry vertices, 244 total
(20×10 + 4×11). Runtime: 184 ribbon quads in spawn patch,
193 after one stream recenter (other layer counts unchanged:
cover 3017, decals 671, statics 645 — cross-session identical).

## Octree-layer streaming (2026-12-14)

Type-9 decals, type-1 static objects and type-12 strips now
follow the terrain patch like cover/typed vegetation: raw
records + per-group geoms retained (`VegStreamData`), groups
formed island-wide at build (entities spawn even when empty
in the initial patch: `StaticDecalMesh(u8)`,
`StaticObjectMesh(i32,i32)`, `StripMesh(i32)` tags), meshes
rebuilt via shared helpers (`build_decal_mesh`,
`build_static_object_mesh`, `build_strip_mesh`) on every patch
recenter. Helper unit test pins patch filtering + recenter
pickup for all three layers. Build-time placed counts
unchanged by the refactor (test patch 62/151/316; runtime
spawn patch 562/640/736). Runtime (40 m trigger override):
`terrain patch streamed to (1451, -2148) in 490ms (vegetation
cover=3017 typed=0 decals=671 statics=645 strips=774)` —
all layer counts changed with the new centre. Walk screenshot
again camera-in-slope (synthetic-input limit).

## Vegetation streaming (2026-12-14)

Cover/typed meshes rebuild with the terrain patch from retained
decoded instances (`VegStreamData`; per-instance yaw/scale
stored, geoms retained). Runtime (40 m trigger override):
`terrain patch streamed to (1451, -2148) in 242ms (vegetation
cover=3017 typed=0)` — cover count changed with the new centre
(2246 at spawn patch), typed legitimately 0 near spawn. Walk
screenshot again camera-in-slope (synthetic-input limit).

## Terrain streaming (2026-12-14)

Patch builder extracted (`build_terrain_patch`, snap-invariant
unit test); `follow_camera_and_player` rebuilds the terrain
entity mesh when the player travels >768 m from the patch
centre (`CRYOXIDE_PATCH_TRIGGER_M` override for automated
runs). Runtime: override 40 m + 15 s W-walk →
`terrain patch streamed to (1451, -2148) in 44.06ms` in log;
screenshot shows continuous terrain (camera clipped into the
hillside by synthetic input — known capture limitation).

## Scene transitions (2026-12-14)

Headless round-trip test (`scene_populate_round_trip_carries_player_state`):
island populate → damage 80 + medkit use (100→20→70, medkits 2→1)
→ `CarryState::from_sim` → demo populate asserts hp 70, medkits 1,
grenades 2, position re-anchored at spawn, 3 vegetation + 1 vehicle
+ level-box collider present. Runtime: `CRYOXIDE_AUTO_SCENE=demo`
screenshot shows the demo scene (flat procedural terrain, level
boxes, vehicle) replacing the island; log lines `scene Demo
prepared in 62ms` / `scene transition -> Demo complete (carried
hp=100 medkits=2 grenades=2)`. Synthetic console typing was NOT
usable for verification (typed letters drive gameplay keys —
`e` enters the vehicle; grave toggle did not register under
xdotool), hence the env automation hook. Demo→island return is
covered by the same populate path in the unit test; its
presentation rebuild reuses the startup spawn path.

## Vegetation presentation (2026-12-14)

Survey (zipfile oracles): mission XML has 3657 entities, zero
vegetation-classed; level.pak has no vegetation files;
leveldata.xml only references VegetationGroup GUIDs per surface
type. Instance placement is in the heightmap vegetation layer
(encoding unresolved — see KNOWN_ISSUES). Runtime evidence:
`vegetation models bush=true tree=true`; start screenshot shows
the banana tree (alpha-cutout fronds) and bush in the spawn
valley; walking into bush 1 for 3 s leaves it crushed flat
(health→0 scale, screenshot-verified). Core differential:
banana-tree group-0 subsets `(0,228,0,76,0)` … largest
`(639,2694,238,702,matID 1=detail)`, whole-file subsets() errs
on later-group sentinels (negative verts) — the reason
`subsets_in_range` exists.

## Screenshot-driven presentation cycle (2026-12-14)

Runtime screenshots (`maim`/`xdotool`, `/tmp/opencode/shot*.png`) drove
five staged fixes; each stage was isolated with a controlled probe
before changing code (see PROGRESS.md summary):

- Purple-pixel count in the app window (R>90, B>70, G≪R): shot3-era
  magenta terrain/brushes → **0** after fixes.
- Terrain probe region mean (shot2→shot4): (56, 87, 53) flat vertex
  color → (50, 60, 46) with per-channel stdev ~16–18 (real texture
  detail after uncompressed decode + REPEAT sampler + mips).
- Viewmodel wedge pixel (1150,750): (2,2,2) pure black at ambient
  0.7 cd/m² → (77,78,81) at 350 cd/m² (Bevy physical-unit ambient;
  default is 80 vs our 4000-lux sun — a units bug, not a material bug).
- New tests: 6 uncompressed-DDS (incl. Python-oracle FNV `0xbed91630`
  on real `plains_grass_green.dds` via our own pak reader), mip-chain
  box averages, sky-dome gradient/shape, yaw-box extents, box
  winding-vs-normal agreement for all 12 triangles.
- Upload bug caught by screenshot run: `Image::new` debug-asserts
  level-0 size vs buffer — mipped images are now constructed at
  level 0 and the full chain + `mip_level_count` swapped in (same
  mutation Bevy's DDS loader performs).
- Capture recipe caveat: another fullscreen app stole focus during
  one cycle (Counter-Strike loading screen in frame); captures now
  verify `xdotool getactivewindow` == Cryoxide before sending keys.
- Per-prop materials (same cycle, follow-up): texture census over
  600 Objects.pak .mtl files — 482 diffuse paths missing from
  Textures.pak alone, resolving instead to `.dds` twins inside
  Objects.pak (e.g. `objects/autotest/grass_mix13.tif` →
  `Objects/AutoTest/grass_mix13.dds`); found formats all supported
  (DXT1/3/5, uncompressed). After cross-pak indexing: 80/80
  resolved prop materials textured (was 6/48), screenshot crate
  changed grey→textured brown. 5 new resolver tests (pure
  candidates + real generic_b/grid differentials).
- Subset-texture census (2026-12-14): all-pak diffuse census
  (4231 .mtl): DXT1 5991, DXT5 5103, uncompressed32/24/8 383,
  DXT3 3, ATI2 6, missing 396, **DX10/BC7 0** — no new DDS decode
  path was needed. Runtime counters (resolver, cache-miss basis)
  on the island set before fix: child=103 fallback=11 root=80,
  tex ok=62 no_diffuse=132 not_found=0 unsupported=0
  decode_failed=0. `CRYOXIDE_MAT_DEBUG=1` split of the 132:
  86 unnamed diffuse-less roots + ~37 Nodraw proxy/collision
  children + ~9 other diffuse-less. Fixes: `effective_selected`
  (first diffuse-bearing child for diffuse-less roots) and
  Nodraw span/LOD skipping (789 spans). After: ok=148,
  no_diffuse=46 (nodraw-dominated), textured materials
  62→148, buckets 136→102 (nodraw buckets gone), 0 unresolved.
  Textured budget 96→160 (148 demand measured; 96 had rejected
  46k verts). Screenshot: spawn crate textured again (dark
  root-fallback in shot12 → textured in shot13).
- Per-subset materials + ocean (2026-12-14): 0x17 subset layout
  re-verified by independent Python oracle before implementation
  (brush `(0,36,0,24,0)@7.16`; tubePose MatIDs `[1,0]`, indices
  `[8874,15408]`, effective `[Body, head]`). One correction to
  the working hypothesis: shipped library .mtl ROOTS carry no
  `Name` attr (0/78 census) — the root name exists only in the
  CGF 0x14 chunk; children carry names. Regression caught by
  counts during integration (bare child fallback → 677k
  unresolved verts) and fixed root-first → final measured:
  194 resolved materials, 62 textured, 136 buckets, 0 unresolved
  verts. Ocean: log `ocean plane at y=100.0`, unit-tested quad
  (CCW +Y, y=50 synthetic), sim region over terrain extent;
  synthetic mouse-turn screenshots proved unreliable (camera
  roll), so ocean visual evidence is the start-frame wedge.

## Headless CLI (fixtures in analysis/fixtures/)

```text
$ cargo run -p cryoxide_tools -- scenario --config config/engine.cfg \
    --entities 6 --ticks 300 --out-prefix analysis/fixtures/sample
scenario complete: tick=300 entities=6 events=9 fingerprint=0x3f44345cbafa674d

$ cargo run -p cryoxide_tools -- replay --recording analysis/fixtures/sample.recording.bin
REPLAY PASS: final fingerprint matches (0x3f44345cbafa674d, 300 ticks)

$ cargo run -p cryoxide_tools -- diff sample.snapshot.bin sample-replayed.snapshot.bin
IDENTICAL: snapshots match

$ cargo run -p cryoxide_tools -- fuzz --seed 7 --iterations 2000
fuzz complete: seed=7 iterations=2000 accepted_inputs=3 panics=0
```

## Executable smoke test

```text
$ timeout -k 2 12 ./target/debug/cryoxide
exit=124 (still running at timeout = launched)
cryoxide: loaded level assets/level1.txt (6 boxes)
bevy_render: AdapterInfo { name: "AMD Radeon RX 580 Series (RADV POLARIS10)", backend: Vulkan }
bevy_winit: Creating new window Cryoxide
(no leftover cryoxide process after timeout)
```

## Character-controller hardening (latest mini-goal)

New targeted tests (all passing in the 62-test run above):
`substepping_prevents_tunnelling_through_thin_wall`,
`step_up_onto_low_ledge`, `step_up_refused_above_step_height`,
`ramp_surface_height_and_walk_uphill`,
`ramp_walk_downhill_stays_grounded`, `invalid_ramp_rejected`.
Snapshot format bumped v2 → v3 (config `step_height`, entity
radius/height already present, collider kinds incl. ramps);
fixtures regenerated (fingerprint above). One test-design bug was
found and fixed during development (entity overshot the test ledge
before the assertion) — code behavior was correct.

## Camera polish (latest mini-goal)

New `camera.rs` tests (7, all passing in the 69-test run above):
mouse target/clamp/wrap, monotonic no-overshoot smoothing
convergence, FOV bonus/clamp/decay, bob gating+bounds, forward
cardinal/unit-length over random orientations, exact determinism,
zero/negative-dt no-op. App integration smoke: windowed binary
launches, loads level, stays running until timeout (exit 124).

## Terrain/heightfield (latest mini-goal)

New tests (all passing in the 79-test run above): terrain
bilinear height/bounds, flat+slope normals, parser valid/error
cases (counts, duplicates, non-finite, missing sections),
procedural determinism, sim fall-onto-terrain, uphill walk,
downhill grounded snap, outside-terrain ground-plane fall, bundled
`assets/terrain1.txt` parse (13×13). Snapshot bumped v3 → v4
(terrain section); fixtures regenerated (fingerprint above).
App smoke: `loaded terrain assets/terrain1.txt (13x13 grid, cell 2m)`,
window created, still running at 10s timeout.

## Rigid-body physics (latest mini-goal)

New tests (all passing in the 89-test run above): free-fall
trajectory, ground rest + contact event, restitution bounce,
static-box side collision, terrain rest contact, elastic body-body
velocity exchange, body validation, substep repeatability; sim-level
spawn/impulse/rest and interchangeable-backend swap (frozen backend
leaves bodies unintegrated while ticks advance). Snapshot bumped
v4 → v5 (rigid-body section); fixtures regenerated (fingerprint
above). App smoke: windowed binary launches with demo ball spawned
by the sim (level+terrain loaded, window created, exit 124 timeout).

## Interaction/weapons (latest mini-goal)

New tests (all passing in the 98-test run above): raycast box face
(exact distance/normal), misses/limits, sphere-body nearest-hit,
terrain + ground-plane hits, entity AABB hit, pickup validation;
sim hitscan damage/kill (player excluded as own target), pickup
heal-cap + single-collect, projectile flight + TTL expiry.
Snapshot bumped v5 → v6 (`max_health`, body TTL, pickups);
fixtures regenerated (fingerprint above).

## Decompilation pipeline (evidence)

Ghidra 12.2 (sha256-verified) + JDK 25 installed to
`/mnt/hdd/tools/`; `analyzeHeadless` succeeded on all three
authorized binaries: function inventories 32 / 5,375 / 5,595 and
sampled pseudo-C 16/16, 17/17, 17/17 (`analysis/decompilation/`).
Sampled functions are recorded as `static_analysis` (inferred
only) — no implementation claimed from them yet.

## CPU detection (decompilation-driven, latest mini-goal)

Targeted Ghidra decompilation of `FUN_3650a090`/`FUN_3650a7e0`
(pseudo-C + asm in `analysis/decompilation/`) cross-validated
three ways: (1) assembly constants (`OR [RBP+8],0x1c` AMD /
`0x18` Intel, CPUID vendor compares), (2) synthetic-leaf unit
tests (5 new tests: AMD Zen3-like dump, Intel dump, unknown
fallback, extended-bits-ignored, vendor enums), (3) **runtime
differential**: CryOxide startup log on this Ryzen 7 5800X —
`vendor=Amd family=15 model=1 stepping=0 flags=0x1c mmx=false
sse=true 3dnow=true fpu_on_chip=true` — matches the reference
`Game.log` fields exactly (Family 15, Model 1, Stepping 0,
MMX not present, SSE present, 3DNow! present). One test-expectation
bug was found and fixed during development (base model nibble
arithmetic); implementation unchanged.

## Device creation (decompilation-driven, latest mini-goal)

Targeted Ghidra exports cross-validated pseudo-C ↔ asm:
loader (`FUN_381c99b0`), wrapper (`FUN_381c9cf0`, asm-verified
forwarding with `Software=NULL`, `E_FAIL` on load failure),
main creation path (`FUN_381c4480`: ordinal `EnumAdapters` →
create → `0x80040905` on failure), fallback loop
(`FUN_381c7d80`: hardware → reference), error switch
(`FUN_381c0870`). Implemented as pure planning semantics in
`cryoxide_core::device` with 5 synthetic tests (ordinal
selection/bounds, plan verbatim fields, fallback order, error
messages incl. D3D9/D3D10 and remote-session variants).
Runtime observation: DXVK reports feature level 10_0 for the
reference game on this RX 580 — consistent with the plan.
Not verified: actual `D3D10CreateDevice` invocation (presentation
layer concern), swapchain-desc construction, stack arg7/8
provenance (recorded unresolved).

## CVar semantics (decompilation-driven, latest mini-goal)

Targeted exports cross-validated pseudo-C ↔ asm (`BT` bit tests
in `FUN_36565c50` in append order) and ↔ runtime strings
(error texts incl. original “mutliple” spelling). New tests
(9, all passing in the 117-test run above): flag-name order/
stripping/unknown bits, sscanf-prefix int/float/string parsing,
duplicate registration, group-name parse (default/numeric/
invalid), duplicate-key error text, strict vs logging verify
modes (apply-on-mismatch, cheat-protected at-default error,
unregistered-key error), default-group key coverage check.

## Swapchain desc (decompilation-driven, latest mini-goal)

Targeted exports cross-validated pseudo-C ↔ asm: descriptor
stores in `FUN_381c5b90` (asm offsets vs RSP-frame, incl. the
entry-set +0x2bf quirk), converter `FUN_381c9870`, format jump
table `FUN_381c9680` (asm return constants match pseudo-C),
ChangeResolution clamps in `FUN_380c8710`, backbuffer desc in
`FUN_381c03d0`. Runtime cross-check: reference `Game.log`
`1920x1080x32` is a fixed point of the normalizer. New tests
(15, all passing in the 132-test run above): default words,
depth16/format/mode-flag words, busy → E_FAIL, size/29c
overrides, windowed-force precedence, refresh-flag sequencing,
+0x2c4 mapping, selector-10 conversion, format table bounds,
converter refresh/swap-word arms, clamp/snap boundaries,
unchanged detection, backbuffer MSAA dimension, factory-init
codes, settings sentinels. Not verified: actual CreateSwapChain
call (presentation layer), companion word 2 (unwritten in
reference; zeroed here, documented).

## Inventory/abilities + projectile impacts (latest mini-goal)

New tests (7, all passing in the 139-test run above): medkit
give/use with cap-at-max-health and full-health non-consumption,
stack cap 99 with partial add, grenade entity impact (target
−40, owner excluded, body removed, `ProjectileHit` event),
zero-direction grenade rejected without consuming, dash velocity
+ cooldown block/expire at exactly 30 ticks, surge heal +
100-tick cooldown, dead-entity use/activate errors without
consumption, inventory/cooldown/projectile-damage snapshot
round-trip with identical continuation. Snapshot bumped
v6 → v7 (entity inventory/ability sections, body
damage/owner; `FPS1`/`FPSR` magics preserved); fixtures
regenerated (fingerprint `0x0x92e9091591bb15c2`); headless
scenario/replay PASS, diff IDENTICAL, fuzz clean at v7.

## App input binding + HUD (latest mini-goal)

Equipment actions moved onto `InputFrame` (medkit/grenade/dash/
surge flags; aim derived from accel→velocity fallback in-step;
failures are no-ops, never step errors) so bindings stay
authoritative and replayable; recording inputs grew 4 flag bytes
(snapshot/recording v7 → v8, `FPS1`/`FPSR` preserved, fixtures
regenerated, fingerprint `0x0x8f4f4e92ad27a64b`). New tests (4,
in the 143-test run): input-frame medkit/grenade/dash/surge
application in `step`, failure no-ops (cooldown counts down,
nothing spawns/consumes), recording flag round-trip, app-side
key→frame mapping and HUD line formatting. App bindings:
1 medkit, G grenade, Shift dash, Q surge; player spawns with
2 medkits + 2 grenades; HUD line shows HP/counts/cooldowns from
sim state. Windowed smoke: launches, HUD spawns without panic,
stays running to timeout, no leftover process.

## NPC AI: perception + A* navigation (latest mini-goal)

New tests (11, all passing in the 154-test run above): nav-grid
build (footprint/inflation/vertical-span blocking), A* straight
path exactness, detour through a gap with all waypoints in free
cells, enclosed/blocked-goal/blocked-start failures, perception
(FOV cone, close-range omnidirectional, range cap, LOS wall,
dead-target exclusion), config validation; sim integration —
chase + melee attacks damage the player and stop at attack
range, investigate-then-forget after memory expiry, patrol
cycling, visible-but-unreachable target stays put, agent setup
errors (duplicate/unknown/bad config, despawn cleanup), and a
mid-chase snapshot v9 round-trip with identical continuation.
Snapshot bumped v8 → v9 (nav grid + agent sections; `FPS1`/
`FPSR` preserved); fixtures regenerated (fingerprint
`0x0x86dc73f16b6f7325`); scenario/replay/diff/fuzz PASS at v9.
Two test-design bugs were caught during development (goal cell
outside the grid; overly strict FOV vs diagonal waypoint
steering) — implementation behaviour was correct in both.

## App-spawned AI enemies (latest mini-goal)

The windowed app now builds a nav grid from the registered level
colliders (−14..14 m, 1 m cells), spawns two AI enemies
(terrain-snapped spawns/patrols via pure `enemy_specs`/`surface_y`
helpers, follower capsule meshes driven from sim state), and logs
both spawns. New app test (in the 155-test run): specs snap to a
flat-terrain height, stay inside the nav extent, and fall back to
y=0 outside the terrain footprint. Smoke caught a real bug the
unit tests could not: the enemy follower query conflicted with
the camera/body/ball `Transform` queries (Bevy B0001 panic) —
fixed with disjoint `Without` filters; clean 12 s launch after
(`spawned enemy 2/3`, still running at timeout, no leftover).

## Vehicles (latest mini-goal)

New tests (10, all passing in the 165-test run above): model —
drag-free max-speed clamp, reverse clamp + brake-to-stop,
no turn at standstill, steering slew rate limit, surface snap +
yaw wrap, config validation; integration — enter/drive/brake/
exit cycle with driver sync and events, enter errors (occupied,
already driving, too far), InputFrame enter/exit picking the
nearest driverless vehicle, wall collision stop, mid-drive
snapshot v10 round-trip with identical continuation. Snapshot
bumped v9 → v10 (vehicle section; recording inputs gain
throttle/steer/brake/enter/exit; `FPS1`/`FPSR` preserved);
fixtures regenerated (fingerprint `0x0xf95e41c590e1be72`);
scenario/replay/diff PASS at v10. One test-design bug caught
during development (default drag terminal velocity ≈25.7 m/s
sits below max-speed clamp — clamp now tested drag-free).
App smoke: demo vehicle spawns/drives via E + WASD bindings,
HUD shows enter/exit context, clean 12 s launch.

## Environment interaction (latest mini-goal)

New tests (6, all passing in the 171-test run above):
destructible colliders (indestructible default immune, partial
damage, destruction removal + 3 deterministic debris bodies +
event, bounds errors), hitscan and grenade-impact destruction
paths, water (slowed sink vs air twin, surface query, swim-up
height gain, shallow-bottom grounding), vegetation (entity
trample 10/s to destruction with event, API damage/errors,
vehicle trample 50/s), and a v11 snapshot round-trip covering
collider health/waters/vegetation with identical continuation.
Snapshot bumped v10 → v11 (appended sections; `FPS1`/`FPSR`
preserved); fixtures regenerated (fingerprint
`0x0xe5f70c57484fd2f5`); scenario/replay/diff PASS at v11. One
implementation bug found by test: physics positional correction
left grenades a hair beyond contact distance vs destructibles —
fixed with a documented +0.05 m contact tolerance in the impact
checks. App smoke: pool/bushes/tree spawn, destructible level
boxes wired, clean 12 s launch.

## Presentation: animation/audio hooks/menu (latest mini-goal)

New tests (11, all passing in the 182-test run above): anim —
phase advances by distance/stride, swing/bob bounds, airborne
blend decay with frozen phase, stationary/bad-dt no-ops,
deterministic replay; audio — attenuation boundaries, pan
left/right/center, event→cue mapping with volume math,
unmapped events/unknown entities yield none; plugin — paused
sim drains input without stepping, resumes cleanly; app —
menu text format. Runtime evidence: with
`CRYOXIDE_AUDIO_DEBUG=1` the windowed app logs live positional
cues (`Land vol 0.40 pan 0.97`, player `pan 0.00`) from enemy/
player landings; Tab menu spawns/pauses without panic in
smoke launches. No snapshot change (anim/audio/menu are
presentation state; pause is a plugin resource).

## Legacy asset loaders (latest mini-goal)

Three first loaders with synthetic boundary tests plus
real-file differentials pinned from independent Python oracle
readings (12 new tests, all passing in the 194-test run):
- WAV: mono/stereo mixdown exact values, 8/24-bit decode, odd
  chunk padding, error cases; real `reverb_preview.wav` —
  44100 Hz/mono/290342 frames, oracle min/max/first-nonzero
  (index 31683) and mean-abs all match.
- DDS: synthetic headers + chain lengths; real Armada.dds
  (2048², DXT1, 12 mips, chain 2796216) and core.dds (4×4, 3
  mips, chain 24). Observed discrepancies recorded (not
  papered over): extracted files carry trailing bytes beyond
  the standard chain (+32/+20) and store pitch-or-linear-size
  as 0 — header fields/chain formula are what is claimed.
- MTL: synthetic sample + defaults/errors; real
  `default_rope.mtl` (Illum, triplets, shininess 10, one
  Diffuse texture) matches.
Real-file tests skip-with-log when the extracted game is
absent; synthetic tests always run. App smoke: bundled
`assets/ui_click.wav` loads through the WAV parser at startup
(`22050 Hz, 1103 frames (0.05s)`).

## DXT pixel decompression (latest mini-goal)

New tests (5, all passing in the 199-test run above): synthetic
DXT1 block endpoint/interpolation/transparent-index values,
DXT3 alpha nibble order (one test-expectation bug caught:
low nibble is the first pixel), DXT5 alpha table for both
a0>a1 and a0<=a1 branches, truncated/unsupported decode errors,
non-multiple-of-4 cropping. Real-file differential: level-0
decode of extracted `core.dds` and `Armada.dds` matches an
independent Python decoder exactly — first/last pixels and
full-image FNV-1a checksums (`0x35598445`, `0x3845a8c2`) pinned.
Interpolation uses truncating integer division (documented
choice); the differential pins indexing/expansion/interpolation
consistency against the oracle implementation. No snapshot or
fixture changes (decode is a pure function of file bytes).

## .pak (ZIP) reader + DEFLATE inflater (latest mini-goal)

New tests (8, all passing in the 207-test run above): inflater
— stored block + LEN/NLEN error, fixed-Huffman and two
dynamic-Huffman streams produced by Python zlib as independent
oracles, reserved-type/truncation errors; pak — synthetic
stored+deflate archive (list/find with backslash normalisation,
NotFound), CRC-mismatch and truncation rejection, and a
real-file differential: extracted `GameData.pak` parses to the
same 5139 entries Python `zipfile` reports, `AdvancedDoor.ent`
(85 B, crc `0x20e7186c`) extracts with verified CRC, and the
191751-byte dynamic-Huffman `Kyong.xml` entry (crc
`0xe41abca5`) extracts byte-exact under CRC verification.
ZIP64/encrypted/method-99 entries are typed errors (tested
paths documented; no such entries in the sample archive).

## DXT mip-level decoding (latest mini-goal)

New tests (2, all passing in the 209-test run above): synthetic
three-level file (per-level solid-color decode, offset/dimension
helpers, invalid-level errors, mip_maps=0 semantics,
non-power-of-two halving), and real-file differentials —
`core.dds` levels 1–2 and `Armada.dds` levels 1/5/11 decode at
standard chain offsets with FNV-1a checksums exactly matching
the independent Python decoder (`0x2ea37165`, `0xdc954658`,
`0x8efa4c1d`, `0xfdbc6d4c`, `0x220d65ec`), plus first-pixel
values. `decode_dxt` now delegates to `decode_level(_, 0)`
(level-0 checksums unchanged from the previous mini-goal).

## Rigid-body rotation + CCD (latest mini-goal)

New tests (7, all passing in the 216-test run above): free-spin
persistence with quaternion orientation integrating to the
analytic yaw (sin/cos(ωt/2)), rolling-contact spin-up (coupled
impulse model β/(1+β) — an initial naive blend-to-target
implementation was caught by test: it snapped spin back to zero
once linear slip stopped, and was replaced), frictionless
contact producing no spin, angular impulse via sphere inertia,
per-second angular damping decay, thin-wall CCD (60 m/s ball,
1 configured substep, adaptive substepping stops it at the
wall), and spin snapshot v12 round-trip with identical
continuation. Snapshot bumped v11 → v12 (per-body angular
velocity/orientation/inertia; `FPS1`/`FPSR` preserved); fixtures
regenerated (fingerprint `0x0xd06fd8aa17cb0c14`); app demo ball
mesh now follows body orientation. CCD is velocity-adaptive
substepping (≤ radius/2 per substep, cap 64), not swept TOI —
documented as such.

## Audio playback backend (latest mini-goal)

The app now plays positional cues: `SpatialListener` on the
camera, per-cue spatial `AudioPlayer` spawns (Despawn mode,
cue volume/pitch from core attenuation + `cue_speed` mapping)
using bundled generated samples (`assets/ui_click.wav`,
`thud.wav`, `explosion.wav`, `pickup.wav`). New app test (in
the 217-test run): cue→asset/speed mapping. Smoke with
`CRYOXIDE_AUDIO_DEBUG=1`: live Land cues spawn players without
panic in this headless container (no audible output device —
cpal absence is handled by Bevy with warnings only; actual
audibility is unverified here and recorded as such). Core cue
semantics unchanged (previous mini-goal tests still pin them);
no snapshot change.

## ZIP64 support (latest mini-goal)

New test (in the 218-test run above): Python-`zipfile`
force-ZIP64 fixture (`analysis/fixtures/zip64-sample.zip`)
parses through per-entry ZIP64 extra fields (360-byte deflate
entry crc `0x3b93a614` and stored-range entry extract
byte-exact), and a crafted archive with sentinel classic-EOCD
fields + ZIP64 locator/record resolves entry count/offset from
the 64-bit record and extracts both synthetic entries. Entry
size/offset fields widened u32 → u64 (guard: entry count cap
1,000,000). Malformed ZIP64 structures (missing locator/record
signatures) are typed `UnsupportedZip64` errors, never panics.
Existing GameData.pak differential still passes unchanged.

## Rigid-body sleeping + distance joints (latest mini-goal)

New tests (5, all passing in the 223-test run above): resting
ball sleeps after 0.5 s calm+supported (BodySlept, frozen
position), calm free-fall and rolling bodies never sleep,
angular/linear impulses wake, fast body-body collision wakes a
sleeper (BodyWoke) and knocks it, distance joint converges to
rest length and validates endpoints/parameters, joint+sleep
snapshot v13 round-trip with identical continuation. One model
iteration worth recording: spin-up must come from the friction
impulse itself, not from blending toward the current rolling
target (which snaps back to zero once slip stops). Sleeping
bodies act as infinite mass in slow contacts; joints wake
sleeping endpoints only when they actually correct. Snapshot
bumped v12 → v13 (sleep state + joints section; `FPS1`/`FPSR`
preserved); fixtures regenerated (fingerprint
`0x0x8bafea52c88ad5a1`); scenario/replay/diff PASS at v13.

## CGF container parser (latest mini-goal)

Structure derived empirically from authorized assets and
cross-validated with Python oracle walks before any Rust code:
header (magic `CryTek\0`, chunk count at +20), 16-byte directory
entries {type, flags, offset, id} repeating as chunk headers at
absolute offsets. Validated identically on island brush models,
`Plane.cgf`, and a 45730-byte 22-chunk `Objects.pak` model
(8760 .cgf files in that archive). New tests (3, in the
226-test run): synthetic inventory/payload access, error cases
(bad magic, oversized count, header mismatch, truncation), and
a real differential extracting the brush model through our own
`.pak` reader — 11 chunks, pinned type sequence and payload
lengths [164,408,52,312,312,216,96,408,228,260,204]. Geometry
(vertex/index/material) chunk internals are intentionally not
interpreted yet; chunk-type semantics beyond inventory are
unresolved and recorded as such.

## CGF geometry streams (latest mini-goal)

Stream layout identified via Python oracle walks on
`Plane.cgf` (quad: positions/normals/UVs/(0,1,2, 2,3,0) indices
all recognizable) and the island brush model, then pinned in
Rust: `0xCCCC0016` payload = 24-byte header {reserved,
stream_id, count, stride, 0, 0} + records, with
`payload_len == 24 + count*stride` on every sampled stream.
New tests (in the 227-test run): synthetic quad streams
(positions/UVs/indices exact, missing-stream and layout-mismatch
errors), extended real differential — brush positions are the
24 cuboid corners (±6.88/±1.515/±1.303), first 18 indices match
the oracle sequence, all indices < 24, normals unit length.
Stream 6 (16-byte records, tangent-like) and the `0x17` chunk
mesh declaration (its words track index/vertex counts in
samples: brush 36/24, Plane 6/4) are observed but deliberately
not interpreted yet.

## CGF tangents/materials/mesh-info (latest mini-goal)

Identified via Python oracle walks: stream 6 records are i16
quads (unit xyz at ±32767 scale, w = ±32767 handedness — Plane
all `(1,0,0,-1)`, brush per-face axis tangents), the `0x17`
chunk's words 5/7 equal the stream-5/0 counts in every sample
(brush 36/24, Plane 6/4), and `0x14` payload+8 holds a
NUL-terminated material path (`editor/objects/grid` on the
brush). New tests (in the 228-test run): synthetic tangent/
mesh-info/material extraction + absent-chunk None case, and
extended real differential — 24 unit tangents with ±1
handedness on the brush model. Other chunk semantics (0x13
source path, 0x15 version/material, 0x18, 0x00, 0x0B object
name) remain uninterpreted and documented as such.

## CGF remaining-chunk interpretation (latest mini-goal)

Oracle walks across Plane/brush/concrete models pinned:
stream-6 tangents (unit xyz at ±32767 scale, w handedness
sign), `0x17` words 5/7 = index/vertex counts with word 9 as
f32 bounding radius (brush 7.165 vs corner length 7.166;
Plane 2435.1 vs 2434.4), `0x14` material chunks (leading words
vary 0/1/18 across files — recorded uninterpreted; name string
at +8, concrete model carries 10 named materials), `0x0B`
object name (Plane/`Merged`), `0x13` source strings (path/
date/author on Plane; absent on brush), `0x15` exporter
version at +20 (`RCVer:1.4` on Plane, empty on brush). The
`0x00` face-table-like chunk and `0x18` chunk were examined
but not interpreted (structure unresolved — recorded, not
guessed). New synthetic tests cover all new accessors plus
absent-chunk None cases; brush differential now also pins
bounding radius, object name, and absent source/exporter.

## CGF 0x00 bounding box (latest mini-goal)

Oracle walks on Plane/brush/concrete pinned the `0x00` mesh
chunk header (words 2/3 = vertex/index counts, stream-id
references following) and f32 min/max at words 27–32 — Plane
(±2208.49, ±1025.85, 0), brush (±6.88, ±1.515, ±1.303), concrete
(−270,−220,−28.5 … −150,0,0). Implemented as
`bounding_box()`; new tests (in the 230-test run): synthetic
bbox chunk, absent-chunk None, short-chunk layout error, and
the real differential strengthened — declared brush bbox
matches computed stream-0 extremes within 0.01 per axis. The
`0x18` chunk was examined across all three models: only
word0 = payload_len − 24 correlates (brush 204/228, concrete
15690/15714); its body (repeating 16-word records on the brush,
packed byte-like data on concrete) did not yield a defensible
interpretation and remains raw, recorded as unresolved rather
than guessed.

## Ball-socket/spring/hinge joints (latest mini-goal)

New tests (4, all passing in the 234-test run above):
ball-socket anchors converge to coincidence (with endpoint/
stiffness validation), spring pulls a stretched pair and
pushes a compressed pair, settling near rest length under
damping, hinge removes relative angular velocity perpendicular
to its axis while anchors coincide, and all three joint types
survive a snapshot v14 round-trip with the shared joint-id
counter continuing past restored ids. Snapshot bumped
v13 → v14 (ball-socket/spring/hinge sections; `FPS1`/`FPSR`
preserved); fixtures regenerated (fingerprint
`0x661c800b534bd940`); scenario/replay/diff PASS at v14.
Note: the CGF `0x18` chunk was re-examined this round across
Plane/brush/concrete models — only its size word correlates
with payload length; semantics remain unresolved and it stays
raw (recorded in `docs/legacy-assets.md`), which is why this
mini-goal took the hinge/spring alternative.

## Level XML subset (latest mini-goal)

New tests (4, in the 238-test run): synthetic levelinfo/
leveldata/mission parsing incl. surface-type nesting and error
cases, plus a real differential extracting all three XML files
from the island `level.pak` through our own `.pak` reader —
LevelInfo name/heightmap/mission, LevelData terrain params
(water level 100, sector 64), 15 surface types with 38
vegetation groups (first: `plains_grass_green`, group 51 GUID
pinned), mission `CGFCount=697` and the 9 environment elements
(Fog first, ViewDistance 11000). Binary level payloads
(heightmap.dat, .bai nav, brush placements) remain unparsed,
recorded in docs. The CGF `0x18` chunk was also re-examined
this round across 14 brush models: payloads differ in 19–31 of
57 words with shifting alignment (per-brush world placement
floats at words 8–10 among them), so no defensible record
layout could be pinned — it stays raw, documented in
`docs/legacy-assets.md`.

## Heightmap header parser (latest mini-goal)

Header layout derived from and cross-validated across all 11
shipped level archives (Python oracle table): word0 always
22, word1 always equals file length, subdivisions =
size/32, water/max-height match `leveldata.xml` (island).
New tests (3, in the 241-test run): synthetic header fields,
error cases (truncation, size mismatch, zero dimensions,
unterminated string), real differentials via own `.pak` reader
on island (4096², water 100, frozen_nicegrass layer) and core
(1024², water 16, empty layer, height scale 1/256). The sample
data section was probed (no zlib streams at aligned offsets,
~0.65 bytes/sample at 4096², sector-like records from ~300
with a repeated vegetation string) but its encoding was not
pinned — recorded unresolved, not guessed. Fleet anomaly: its
max-height word is 0 with 1000 in the next word (exposed raw).

## Streaming .pak access (latest mini-goal)

`PakArchive` refactored onto a source abstraction (memory
bytes or file path with seek reads): `open_file` reads only
the tail window + central directory up front and seek-reads
entry data on extraction — the 1.6 GB `Objects.pak` class no
longer requires whole-archive loading (memory mode retained
for small/test archives). New test (in the 242-test run):
synthetic temp-file archive extracts stored+deflate entries,
missing file is a typed `Io` error, and on the real
`GameData.pak` the file-backed archive lists the same 5139
entries and extracts `AdvancedDoor.ent` + the 191751-byte
`Kyong.xml` byte-identical to the memory-backed archive.
All prior pak differentials (CRC, ZIP64 extra/EOCD, synthetic)
pass unchanged through the refactored reader. The heightmap
sector-sample encoding was probed again this round (sector
records near offset 300 with repeated vegetation strings, no
valid zlib streams at aligned offsets) and remains unresolved
— recorded, not guessed.

## .bai areas section (latest mini-goal)

Layout derived by oracle walk on the island
`areasmission0.bai`: header {word0=18, count=1089}, then
records {name_len, name, point_count, f32 points}. The walk
lands exactly on 1089 records ending at offset 316031, where a
different section (navigation modifiers) begins — header word1
is thereby proven to be the record count. New tests (3, in the
245-test run): synthetic records incl. empty points, error
cases (truncation, absurd name length), real differential via
own `.pak` reader (first area ForbiddenArea936, 18 points,
first point pinned; second area 11 points; combined '+' names
present deep in the section). Heightmap sector-sample encoding
was probed again in parallel (core: 1024 records at exact
332-byte spacing with template headers; island records vary) —
layout near-pinned but sample encoding still unresolved; not
claimed.

## .bai roadnav paths (latest mini-goal)

Layout pinned by oracle walk on island `roadnavmission0.bai`:
8-byte header {word0=2, word1=8}, then paths of {u32 name_len,
name, u32 count, count × 20-byte records (f32×3 position +
2 trailing floats)}. The walk consumes the file exactly (2748
bytes, 8 paths AIPath1–8, counts 13/17/26/21/13/7/25/9 = 131
points); every record's trailing pair is (10.0, 2.5) —
semantics unpinned, exposed raw. New tests (2, in the 247-test
run): synthetic two-path file + truncation error, real
differential via own `.pak` reader (names/counts/first point
pinned). Heightmap sector probing continued in parallel: core
has 1024 uniform 332-byte records with template headers
(trailing record carries a vegetation `.cgf` path string), but
the sample encoding inside records remains unpinned and is
still not claimed.

## CGF mesh groups (latest mini-goal)

Oracle walk on the 170-chunk trooper debris model pinned the
multi-mesh layout: repeated groups of [`0x17` declaration
(88-byte payloads there), five `0x16` streams whose counts match
the declaration words, `0x18`, `0x00`, `0x0B` piece name], then
a trailing section of `0x01`+`0x0B` helper pairs (uniform-scale
words observed, not interpreted). Implemented as
`mesh_groups()` (declaration-to-name-chunk ranges) with
group-scoped positions/indices/bounding-box accessors;
`MeshInfo` gains the raw declaration word1 (1 single-mesh, 2 in
the trooper sample). New tests (in the 248-test run): synthetic
two-group file (ranges, names, group-scoped streams stay in
group), brush differential extended (single group range 2..11,
name Merged, group streams/bbox equal whole-file results).
Multi-group real-file coverage is via the Python oracle walk
(the 1.6 GB Objects.pak is not loaded whole in Rust tests);
LOD ordering of groups is not claimed (counts are
non-monotonic across trooper pieces — these are submeshes).

## Motor + breakable joints (latest mini-goal)

New tests (3, in the 251-test run): breakable distance joint
breaks on first tick under overload (correction skipped,
`JointBroken` emitted, bodies stay apart) and holds under a
large limit; hinge motor drives relative angular speed about
the hinge axis to its target (and stops driving when cleared,
spin then persists); motor+breakable state survives snapshot
v15 round-trip with identical continuation. Break force is the
per-tick enforcement impulse estimate
(error × stiffness × reduced mass / dt) vs the limit —
documented semantics in `docs/physics.md`. Snapshot bumped
v14 → v15 (joint option fields; `FPS1`/`FPSR` preserved);
fixtures regenerated (fingerprint `0x3f44345cbafa674d`);
scenario/replay/diff PASS at v15. (The heightmap sector-sample
and CGF `0x18` investigations from this round are recorded in
`docs/legacy-assets.md`: sector records are inventory-like
with vegetation paths, sample encoding still unpinned.)

## CGF material trailing field (latest mini-goal)

Sampling all 1507 `0x14` chunks across 250 Objects.pak models:
payload is invariably 408 bytes; word0 ∈ {18 (1118), 1 (232),
2 (132), 16 (17), 0 (8)}; the f32 at payload+276 is 1.0 (1140)
or 0.0 (367) — exposed as `MaterialInfo.trailing_f32` with
semantics unpinned. Brush differential extended (trailing =
1.0). The `0x18` chunk was probed again across all 14 island
brushes: extent-like triples appear at payload offsets 148/212
on most but are absent/rotated on others (solid100/101), and
record alignment shifts between files (trooper quaternion-like
values at different offsets than brush) — no defensible layout
pins down; it remains raw, with the new invariant noted
(word0 = payload_len − 24, words1–5 zero, word6 = 1 in every
sample). Heightmap sector records remain similarly unpinned
(template headers + vegetation strings; sample encoding not
claimed). No test-count change this round (assertions extended
in existing tests): 251 passing.

## .bai fnav nodes/edges (latest mini-goal)

Layout pinned by oracle walks over all eight shipped
`fnavmission0.bai` files (island, core, mine, ice, harbor,
village, rescue, ascension): a 32-byte header of 8 words
(word0 = 9, word7 = node count in every file), then `word7`
fixed 32-byte node records `{f32 x, f32 y, f32 field2,
f32 field3, f32 field4, u32 word5, i32 link1, i32 link2}`,
then a u32 edge count followed by that many node-index pairs.
The walk (`32 + 32·n + 4 + 8·e`) lands exactly on EOF in all
eight files (island 108 B: n=2, e=1; core 68 B: n=1, e=0;
ascension: n=92,272, e=215,265). Header words 1–4 correlate
with a 16-unit grid origin/extent in the seven non-core files
(word1 = floor(min_x/16), signed −21 on ascension) and are
exposed raw; core's words 5/6 (16/128 vs 2/8 elsewhere) mark an
anomalous regime and its single node carries field4 = 384.0.
Node fields beyond x/y remain unpinned: field2 is 0.0 for most
nodes (occasionally a float just below field3), field3 is
smooth/height-like between neighbours, field4 is 24.0 for most
nodes, word5 ∈ {2,4,8,18,20,24}, links are −1 or a valid index
(planar distance 0 or ~5.7 from the node) and never appear in
the edge list in samples; edge pairs are valid indices at
planar distance ≤ 16·√2. Implemented as `bai::parse_fnav`
with range/overflow/truncation errors; edge indices are
validated against the node count. Rust differentials through
our own `.pak` reader pin island (header, both nodes, the
single edge) and core (header, single node, empty edges);
both ran (no skip logged). 3 new tests: 254 passing
(core 234), 0 failed.

## .bai navigation modifiers (latest mini-goal)

Layout pinned by oracle walks on island `areasmission0.bai`
starting at the areas `section_end` (316031): a u32 section
word (19 on island/core; 55/78/48 on mine/ice/harbor —
semantics unpinned, not the walked count in general), then
consecutive records named `AINavigationModifier*`:
`{u32 name_len, name, [u32;4] header words (0,0,2|3,0), u8,
f32x4 params, u32, u8, u32 point_count, f32x3 points}` — a
42-byte post-name header. In all 16 sampled records (15 island
+ 1 core) the two u8s are 0 and `params[2] − params[3] ==
params[0]` within f32 error; the u32 at post-name+33 runs
0..=14 sequentially on island. The walk consumes exactly 15
island records and stops at the next section's first record
(`AI_Navigation_area` at 319765); core's walk consumes its
single record and stops at 245. Implemented as
`bai::parse_navigation_modifiers` (feed it
`&data[areas.section_end..]`; it stops before the first
non-modifier-named record and reports `section_end`).
Oracle probing of mine's follow-on section stopped early
(55 records walked, then a record that does not fit this
layout), so fleet-wide modifier compatibility is **not**
claimed — only the exact island/core walks. Still unpinned:
the sections after the modifiers (`AI_Navigation_area`,
`Boat_Navigation`, `WaterNavigation`, tail flight/path/AIShape
records, hide/net/verts variants). 3 new tests: 257 passing
(core 237), 0 failed; both real differentials ran (no skip).

## .bai unified navigation section (latest mini-goal)

Supersedes the previous section's "mine diverges" note: the
section after areas is **one unified counted section**, not
just modifiers. Oracle walks (island/core/mine): leading u32
is the record count (19/19/55); every record shares the
42-byte post-name header `{[u32;4], u8, f32×4, u32, u8, u32
count, f32×3 points}` — `header_words[0]` is a type-like word
(0 for `AINavigationModifier*`; 1–6 for the rest: island
`AI_Navigation_area`(6)/`Boat_Navigation`(3)/
`DummyFlightNavigation`(2)/`WaterNavigation`(3); core's 18
`Nav_modifier_*`(1); mine's `..._Flight`(2) and
`AINavigationModifier_Triangulation`(6)), the u32 at
post-name+33 is the sequential record index in all walked
sections, byte37 is a flag (1 on two mine records, 0
elsewhere sampled), and `params[2] − params[3] == params[0]`
holds for every walked record. Exact walks: island 19 records
ending at 320546 (next section word 154), core 19 ending at
2403 (next word 1), mine 55 ending at 105916 (next word 303).
The earlier "mine diverges after 55 records" was the
prefix-based modifier parser stopping at the type-6 record —
a parser limitation, now resolved by `bai::parse_nav_section`
(count-driven, name/type-agnostic), sharing the record walker
with `parse_navigation_modifiers` (unchanged behavior/tests).
The following sections (tail areas-format `ForbiddenArea`
records under their own count word, then path/shape records)
remain unparsed. 3 new tests: 260 passing (core 240), 0
failed; island/core/mine differentials ran (no skip).

## .bai tail chain (latest mini-goal)

Oracle walks from the unified nav section end chain three
more sections on island and mine: (1) areas tail — u32 count
(154 island / 303 mine / 1 core) + areas-format records;
(2) path section — header `(0,0,0,count)` (15 island / 19
mine) + records `{name, points, trailer: i32×2}` (sampled
trailers `(2,802)` island `AIPath*`, `(1,-1)` most others,
`(64,-1)` mine's first path); (3) shape section — u32 count
(9 island / 8 mine) + records `{name, points, trailer:
i32×4}` (island trailers all `(1,342,0,0)`). The chain lands
exactly on EOF for island and mine. Implemented as
`bai::parse_areas_tail` / `parse_path_section` /
`parse_shape_section`, composable via each `section_end`.
Discrepancy recorded: core's section after its 1-record
areas tail is a **different format** (header `{0,38}` then
records whose post-name words are floats like
`(100,1662,400,240,1666,416,255)` + a count — forcefield-like
planes; layout unpinned), so the path/shape parsers are not
claimed for core. 3 new tests: 263 passing (core 243), 0
failed; island/mine full-chain and core partial differentials
ran (no skip).

## .bai core forcefield + scout-path sections (latest mini-goal)

Supersedes the previous section's "core format unpinned"
note. Core's chain after its 1-record areas tail (offset
2477) walks exactly as: (1) forcefield-like section —
8-byte header `(0,38)`, then 38 records `{name, f32×7
bounds_value, u32 count, f32×3 points}` (every record has 4
points; the first six floats read as two corner triples with
component-wise min <= max in all 38 records, seventh varies);
ends at 6844. (2) scout-path section — 8-byte header `(0,3)`,
then 3 `TrailedPath` records (trailers `(16,-1)`); ends at
7052, leaving a lone zero u32 at EOF (7056) which the parser
does not consume. Implemented as `bai::parse_forcefield_section`
and `bai::parse_scout_path_section`. Island/mine tails do not
use these layouts (their path sections have 16-byte headers).
3 new tests: 266 passing (core 246), 0 failed; core
differential ran (no skip).

## CGF 0x0E GlobalRange chunk (latest mini-goal)

A chunk-type census over 797 valid `Objects.pak` models
(9,802 stream / 4,498 material / 1,775 mesh-info / 1,200
`0x18` chunks) surfaced `0x0E` as uninterpreted and
ubiquitous there. Payload survey of all 797 `0x0E` chunks:
invariably 52 bytes; f32 at +0 constant 1/4800
(0.000208333…); u32 at +4 constant 160; 32-byte field at +8
always the literal `GlobalRange`; bytes +20..+40 always
zero; u32 at +40 mostly 0 (also −1/−2/151/930); u32 at +44
37 distinct values in 1..6000 (mode 100); u32 at +48 always
0. Implemented as `cgf::global_range()` (first `0x0E` chunk,
`None` when absent — island brushes have none; trailing
words exposed raw, semantics unpinned). Differentials:
synthetic (fields incl. name, absent, short-payload error)
and real `Plane.cgf` via our `.pak` reader (bits-exact lead
f32, word1 160, tail `(0,110,0)`) plus brush-absent check.
The `0x18` chunk was re-probed in the same round over 518
single-`0x18` files: payload size fits no linear function of
vertex or index counts (best-fit spread ≈ whole range) and
payloads are not multiples of 12/24 — it remains raw with
only its header invariants (word0 = len−24, words1–5 zero,
word6 = 1). 2 new tests: 268 passing (core 248), 0 failed.

## CGF 0x18 physics-chunk decomposition (latest mini-goal)

Per-group oracle walks (trooper's 15 mesh groups + island
brush) plus a fleet census refined the `0x18` picture beyond
"raw": universal header invariants hold everywhere sampled
(word0 = payload_len − 24, words1–5 zero, word6 = 1 — now
checked by `cgf::physics_chunk_infos()` with a minimal-228
class flag). Trooper groups split into minimal 228-byte
payloads (groups 1/3/6, no embedded geometry, like the
brush) and larger payloads embedding a **verbatim copy of the
group's stream-0 positions in order** — on trooper at offset
`162 + 2·verts`, total size `795 + 14·verts`, followed by a
fixed 633-byte trailer (11 of 12 large groups exact; group 9
is 24 bytes shorter — recorded discrepancy). Fleet census
(single-group files with `0x18`, n=432): 12 minimal-228, 61
embedded-positions (only 16 fit the trooper formula), 359
neither — so the layout is subtype-dependent and the trooper
formula is **not** generalized. Pre-region/trailer internals
(quaternion-like float quad, 2-bytes-per-vertex region)
remain uninterpreted. 2 new tests: 270 passing (core 250),
0 failed; brush (1 minimal chunk) and trooper (15 chunks,
3 minimal, invariant over all) differentials ran.

## CGF 0x18 minimal-class constancy (latest mini-goal)

Byte-constancy map over all 509 minimal (228-byte) `0x18`
payloads (Objects.pak + island brushes): bytes 0..28 are
constant (the header invariants), the final u32 at +224 is
always 1, and zero runs at +77..79/+81..83/+92..95/+133..135/
+197..199 separate the varying float regions — consistent
with a fixed-size primitive-description struct. F32 triples
at +148 and +212 equal the `0x00` bounding-box max
(within 0.02/axis) in 147 of 454 samples that have a `0x00`
chunk (correlation only; the other samples' primitives differ
at those offsets). `PhysicsChunkInfo` gains
`minimal_tail_word` (word at +224 for minimal payloads,
`None` otherwise); synthetic and brush/trooper differentials
extended (trooper's 3 minimal chunks all tail = 1). No
test-count change this round (assertions extended in existing
tests): 270 passing.

## CGF 0x18 embedded-class offsets (latest mini-goal)

Fleet fit over 60 embedded-class single-group payloads
(verbatim stream-0 copy in order): offset − 2·verts = 162 for
17 files (the trooper-debris family, trailer 633 for 16) but
takes many other values elsewhere (198/224/296/…), and
trailer sizes range widely (435 on `weak_point_a.cgf`, whose
offset is 490 for 168 verts). The "other" class embeds no
verbatim triples at all (e.g. `Alien_tubePose_01.cgf`: 0 of
5,430 triples found — transformed/quantized encoding,
unresolved). `PhysicsChunkInfo` gains `embedded_offset` /
`embedded_vertex_count`, located by matching the preceding
stream-0 chunk's triples inside the payload (4-byte-aligned,
consecutive-order verified); synthetic (offset 100, count 3)
and trooper (offset 460, count 149; minimal groups `None`)
differentials added. No test-count change: 270 passing.

## CGF 0x18 embedded trailer + other-class falsifications (latest)

Embedded-class trailer (bytes after the verbatim positions
copy) mapped bytewise across trooper's 11 groups with 633-byte
trailers: the first 360 bytes vary per group (float-like data),
bytes 360..633 are mostly constant template with scattered
varying bytes; group 9's trailer is 609 bytes (anomaly retained
in tests). `PhysicsChunkInfo` gains `embedded_trailer_len`
(arithmetic from the locator; synthetic 64, trooper 633/609
differentials). The "other" class was falsified further on
`Alien_tubePose_01.cgf`: no component permutation of any sampled
vertex triple occurs in the payload, and zero of the first 200
vertices' single x-coordinate byte patterns occur either — its
positions are transformed or quantized, encoding unresolved.
No test-count change: 270 passing.

## CGF 0x18 pre-region quaternion (latest mini-goal)

Embedded-class pre-region mapped across trooper groups and
`weak_point_a`: payload words 11..15 are a unit-norm
quaternion in every sampled embedded payload (norm² = 1.0
within float error in 5/5 samples, incl. two trooper groups
whose words 15..18 are small translation-like floats; trooper
word24 = verts+24 in its subclass, weak_point +20). Exposed
as `PhysicsChunkInfo.embedded_quaternion` (synthetic +
trooper differentials; minimal chunks `None`). The "other"
class was falsified further on `Alien_tubePose_01`: f16
triples, bbox-quantized u16/i16 triples, max-abs-normalized
i16 triples, and sign-variant triples all score 0 hits over
the first 20–50 vertices — its encoding (transformed or
delta/quantized with unknown parameters) remains unresolved.
No test-count change: 270 passing.

## CGF 0x18 universal pre-region quaternion (latest mini-goal)

The words 11..15 quaternion is universal across `0x18`
classes, not embedded-only: identity `(0,0,0,1)` on the island
brush, `(±0.5)^4` on a minimal trooper group, unit quaternions
on embedded and "other" payloads (incl. `Alien_tubePose_01`,
norm² = 1.0). `PhysicsChunkInfo.embedded_quaternion` is
therefore renamed/generalized to `quaternion`, populated for
every payload ≥60 bytes. Rigid-transform hypotheses for the
"other" class were falsified on tubePose: quaternion-rotated
(and inverse-rotated) first-10 vertices, with or without the
word8..10 or word15..17 translation candidates, score 0
tolerance hits (2e-4) over the payload f32 stream at all
alignments — the encoding involves more than the header
quaternion (scale/delta/quantization unknown). Trooper's 15
quaternions are all unit-norm within 0.01 (asserted).
No test-count change: 270 passing.

## CGF 0x18 minimal pre-region words (latest mini-goal)

Words 15..17 equal the `0x00` bounding-box center in sampled
minimal payloads (crouch brush center (0.0008, 0.0001, 0)
matches to <0.01/axis; solid100/101 centers are zero and so
are their words 15..17) — but **not** in embedded subtypes
(trooper words 15..17 are small-nonzero vs ~zero centers;
weak_point's are packed non-floats), so the field is exposed
for the minimal class only as `minimal_center`. Words 8..10
carry large placement-like magnitudes on brushes
(crouch (144.5, 1775.4, 1796.9)) and 0 on trooper groups;
semantics unpinned, exposed raw as `minimal_words8_10` for
minimal payloads. Synthetic + brush differentials extended
(center vs `bounding_box()` midpoint asserted). No
test-count change: 270 passing.

## CGF 0x18 minimal word18 = enclosed volume (latest mini-goal)

Word18 (f32 at payload+72) of minimal payloads correlates
with enclosed volume: for box-like brushes it equals the
`0x00` bbox volume almost exactly (crouch 108.6041 vs
13.7614·3.0290·2.6055 = 108.62; solid100/101 likewise). Fleet
survey over 552 minimal payloads with a group bbox: 524 are
within 2% (scaled tolerance) of bbox volume, and the rest
sit strictly below it with ratios down to ~0.03 (spiky
breakable meshes) — consistent with enclosed mesh volume
(bbox volume for cuboids, fill-factor below 1 otherwise),
exposed raw as `minimal_word18` for minimal payloads.
Embedded subtypes diverge at this offset (weak_point reads
0), so the field stays minimal-gated. Synthetic + brush
differentials extended (word18 vs computed bbox volume
asserted <1% relative). No test-count change: 270 passing.

## CGF 0x18 embedded trailer triples (latest mini-goal)

The embedded trailer's leading 360 bytes are 30 f32 triples
with only **9 unique points** (8 box-like corners + the
origin; 4–5 distinct values per axis) on trooper groups —
near but not equal to stream-0 vertices (0/30 exact) or face
centroids (0/30), and nearest in raw local coordinates
(mean nearest-dist 0.019 vs 0.29 after quaternion rotation),
consistent with local-frame hull corners repeated across
entries. Exposed as `embedded_trailer_triples` (first
`min(trailer_len,360)` bytes); synthetic (5 triples from a
64-byte trailer) and trooper (30 entries / 9 unique /
near-origin point) differentials added. No test-count
change: 270 passing.

## CGF 0x0D chunk (latest mini-goal)

Layout pinned over all 39 sampled payloads (character/pose
models): 16-byte header `{word0, count, 0, word3}`
(word0 ∈ {6,9,10}, word2 always 0) + `count` records; stride
40 bytes in 37 samples and 36 in the two 52-byte Barnes
payloads (derived as `(len-16)/count`). Records: id-like u32,
three f32s near ±1.0 (sign/scale-like, range exactly
[-1, 1.0000004] fleet-wide), tail u32s raw. Implemented as
`cgf::chunk_d_infos()` (typed `StreamLayout` errors on
malformed sizes). Discrepancy recorded:
`Alien_tubePose_01.cgf`'s `0x0D` directory entry disagrees
with its repeated chunk header, so the strict container
parser rejects that file outright (pre-existing behavior;
Hunter/Barnes parse cleanly and serve as differentials:
Hunter 96 B / 2 records ids 35200/41600; Barnes 3 chunks
incl. both stride subtypes). 2 new tests: 272 passing
(core 252), 0 failed.

## CGF 0x05 bone-name lists (latest mini-goal)

The `0x05` chunk payload is a NUL-separated bone-name list
filling it exactly (11 sampled payloads: humanoid rigs with
56–90 names — `Pelvis`, `Bip01 Spine`, fingers, `weapon_bone`,
`weaponPos_*` — alien tentacle rigs with 84 names, fish rigs
with `extend01`/`bbox_extend02`). Implemented as
`cgf::bone_names()` (first `0x05` chunk, empty entries
dropped). Companion `0x03` chunks hold per-bone records at a
152-byte stride (`len = 4 + 152·records` in fish/trooper
samples; transforms uninterpreted). Discrepancy recorded:
several skeleton-carrying files (`reef_fish01`,
`trooper_idleVert_01_brush`, `Badowsky`,
`nk_soldier_camp_cover_light_05_*`, `Alien_tubePose_01`) have
chunk directory entries disagreeing with their repeated
headers, so the strict container parser rejects them outright
(pre-existing behavior); `Harry_Cortez.cgf` (Heads) parses
cleanly and serves as the real differential (56 names).
2 new tests: 274 passing (core 254), 0 failed.

## CGF 0x18 trailer template layout (delegate-coordination round)

Primary-agent probe (three read-only subagent probes in flight
concurrently: `0x03` bone records, heightmap sector samples,
audio-bank census — integration pending their reports): the
embedded trailer's template region (bytes 360..633 on the
trooper subclass) maps as thirteen `0x01` bytes at +360, a
constant float block at +396..424 (incl. −1.0 entries and a
`0xFFFFFFFF` word), 12-byte records from +460 of the form
`{u8 1, u8 count, u16×2 zero, i16×3}` with 127-packed vector
components (counts 0/4/6/10/8/8/2/4 observed on trooper
group 0; several records carry per-group vector bytes), a
per-group float block at +557..617, and tail words 2/4 at
+622/+626. Layout only — semantics unpinned, no code change
this round (274 passing stands).

## CGF 0x03 bone records + FSB3 audio banks (latest mini-goals, delegated)

Two subagent research probes (read-only, independently
re-verified by the primary agent) fed this round; integration
code and tests are primary-authored.

**0x03 bone records** (`cgf::bone_records()`): payload =
u32 count + 152-byte records (`len = 4 + 152·count` in all 14
sampled files, 449 records pooled). Verified invariants:
word0 = record index, word1 = parent (−1 only at record 0),
word2 = child count (matches counted parents), word3 =
CRC-32 of the bone name in the companion `0x05` list
(positional 1:1 in all 14 files — which also proves the
`0x05` logical payload is `u32 count + names` at the
directory offset; files with a repeated `0x05` header have
their first ~16 payload bytes overwritten in-file, e.g.
Harry's surviving list starts at "Pelvis"). No translation
field exists; words 14..19 are ±limit pairs (±1e10 sentinel),
words 23..25 scale-like ≈1, words 29..37 rotation-or-marker
raw. Fish/trooper_idleVert remain unreachable through the
strict container parser (header mismatches, documented).

**FSB3 audio banks** (`cryoxide_core::fsb`): census found all
game audio in `Sounds.pak`/`ZPatch1.pak` (156 `.fsb` files,
9,979 samples; no loose audio under `Game/`), `Music.pak`
(658 `.ogg`), `Localized/*.pak` (`.mp2` speech + `.fsq` XML).
`parse_fsb()` validates the census invariants fleet-wide
(stored lengths sum to `data_size`; 24-byte global header;
u16-stride sample headers) and `decode_pcm16()` decodes only
the PCM cluster (`stored >= frames·ch·2`; 39 samples in 3
banks; mono mixdown like `WavData`) — compressed clusters
(99.6%: 4.5 bit/sample and ~0.454 B/frame arithmetics, codec
identities unproven) decode to `None`, never a guess.
Differentials: synthetic PCM/compressed/error cases; real
`trolly` (compressed → `None`, exact header fields) and
`weapons_pcm` (17 samples, first decodes to its frame count)
via streaming `Sounds.pak` access.

6 new tests (280 passing, core 260), 0 failed. Heightmap
sector-sample probe still in flight (separate subagent).

## Heightmap S1/A/B sections (latest mini-goal, delegated probe)

A read-only subagent probe (independently re-verified by the
primary agent before integration) falsified the long-standing
"332-byte sector records" assumption: the file after the
40-byte header is a chain of named-record metadata arrays —
S1 (1024×332 B at +40; island 128 named + 893 identical empty
templates, core 0 named / 3 distinct — vegetation/material
descriptors with float parameter tails, not heights), a u32
`count_a` at +340004 (doubling as S1's last tail word), zero
word, section A (`count_a`×260 B, all named; last tail = B
count), zero separator, section B (count×260 B, template
tails; last tail = 5), then the unresolved checkpoint/sector
sample region (`after_b_offset`: island 429716, core 460656;
core's region contains a Voxel section with the file's only
two zlib streams — island-wide zlib sector hypothesis
falsified; plain i16/u8/f32 grids at tested offsets
falsified). Fleet's layout differs (260-byte cadence from
+44). Implemented as `heightmap::parse_heightmap_sections`
(exact walks; synthetic + island/core differentials). Primary-agent
scoping of afterB: core records are 66-byte checkpoints
(`{0×12, f32 width, f32 width, f32 water, …, f32 0.2×4, u32 5}`
with the `5` marker at record+61; spacings 66/74) — a
checkpoint-header + variable-payload layout to decode next;
island checkpoints are larger/variable with i16-ish payload
runs (first marker at +2574). Primary-agent census of core
leaf payloads: the 1,021 74-byte records carry an 8-byte
payload of two f32s — sector-origin coordinates in metres
((0,0), (64,0), (0,64), (64,64), (128,0)…; 1,021 distinct ≈
the 1,024 sectors of the 32×32 grid), so core afterB records
contain **no height samples** (heights must live in the later
Voxel section or be derived); the two 84-byte records carry
18-byte payloads of larger f32s. Island payload decode probe
dispatched to a subagent (pending).
Independent verification subagent (separate from implementers)
re-ran the full suite at 280 and spot-checked the FSB/bone
claims: 5/5 PASS. 2 new tests: 282 passing (core 262).

## FSB cluster-A IMA decode — provisional (latest mini-goal)

Codec hunt on `vehicles_trolly.fsb` (211200 frames, 118800
stored bytes = exactly 4.5 bit/sample), scored by smoothness
and by encoder-header agreement (decoded block-final sample
vs next block's header predictor): falsified — GC-ADPCM
16-sample blocks (all scale/predictor-history variants
saturate or spike at boundaries), IMA block-32 with
header-predictor reset (boundary spikes ×2493, all spikes
aligned mod 32), continuous-predictor IMA (boundary-smooth
but header agreement ~18000/32768 = random), f16 and three
i16 quantization schemes (0 verbatim hits), sign/permutation
variants (0 hits), bit-reversed and sign-flipped nibbles
(~20000). Best surviving candidate: **64-sample blocks of
36 bytes** (lag-36 byte-equality 10× random): header
{i16 predictor, u8 step index} + 32 lo-first nibble bytes,
per-block reset — mean |last − next header predictor| ≈ 724
(vs ~13000 random), i.e. close but not bit-exact (detail
unpinned). Stereo layout: sequential per-channel blocks
(boundary ratio ~1.0 vs ~1.2 interleaved on
`cutscenes_core_streamed` sample 0). Shipped as provisional
`fsb::decode_ima()` (mono mixdown; detection by stored-size
arithmetic vs the IMA layout, PCM tried separately) —
explicitly not claimed equivalent; exact semantics remain
open. Differentials: synthetic block (exact first samples),
trolly/dialog/stereo real decodes (lengths exact, RMS
healthy), PCM bank correctly rejected. Independent
verification subagent dispatched (results pending).

## FSB cluster-B = MPEG-1 Layer II framing (latest mini-goal)

Cluster B (2,089 samples, ~0.454 B/frame at 44.1 kHz)
identified by sync structure: payloads open with `FF FD`
syncwords at MPEG-1 Layer II frame lengths (160 kbit/s
bitrate index 9, 44100 Hz — `144·160000/44100 = 522.4`, so
lengths alternate 522/523 via the padding bit; a fixed-522
stride was falsified by the verifier, the padding-aware
computed walk holds), verified on alien/scout/dialog banks.
`FsbSample.mp2_frame_count` walks computed frame lengths
(bitrate/sampling tables + padding bit) and counts whole
frames (alien_scout sample 0: 58 frames — 32×522 + 26×523 =
30302 of 30304 stored bytes — for 66,816 samples = 58×1152
exactly); PCM/IMA samples report `None`. Independent
verification subagent: 4/4 PASS on this round's items
(suite 286, sync walk recomputed in Python). IMA drift
follow-up probes (step-table scaling ×0.8–×2, clamp 62,
alternate index updates, bit-reversed/sign-flipped nibbles)
all fail to close the ~724 header-predictor gap; the
provisional decode stands as shipped.
Decoding is **not** implemented (needs an MP2 MDCT/filterbank
decoder — future mini-goal, shared with `.mp2` speech in
`Localized/*.pak`). Independent verification subagent on the
preceding IMA round: 5/5 PASS (suite, re-decode anchors,
guide hash, stale grep; drift independently measured 723.83).
2 new tests: 286 passing (core 266), 0 failed.

## Heightmap afterB quadtree nodes (latest mini-goal, delegated probe)

A delegated read-only probe (independently re-verified by the
primary agent) superseded the marker-walk framing shipped
last round: afterB is a **quadtree node stream in DFS
preorder**. Node = 41-byte header {AABB min f32×3, AABB max
f32×3, u8 flag, min-height f32 (equals minZ in lowland nodes,
0.0 in mountain leaves), height-scale f32, samples-per-side
u32 (0 = internal; leaves ∈ {2,3,5,9,17,33}), u37 u32} +
u16 samples (column-major, leaves only) + footer (20 B +
u37 bytes + u32 terminator 5); total size
`41 + 2·n² + 24 + u37`. Leaf heights decode as
`minH + raw·scale` over n×n grids **including both edges**
(n=33 at full 2 m resolution per 64 m sector; most sectors
coarser). Decisive validation from the probe: shared sector
edges agree to sub-centimetre (mean 0.0029 m east / 0.0017 m
north, 98.6–98.8% < 0.01 m) under independent per-node
quantization — falsifying i16 signed, row-major, delta, and
global-scale alternatives. The earlier "root anomaly" also
dissolves: relaxed validation (no minH==minZ requirement)
walks 21,845 island nodes with **zero resyncs**, the nodes at
+79/+158 being the 4096 m/2048 m internal levels. Core seed
check: the "74-byte leaf payloads" are n=2 leaves' 2×2 u16
samples (the f32-pair reading was coincidental). Implemented
as `heightmap::parse_after_b_nodes` + `AfterBNode::
decoded_heights()` replacing the marker-walk parser;
synthetic (internal+leaf) and island/core differentials
added (node counts, quadtree descent offsets +79/+158/+234,
leaf height ranges). Independent verification subagent
PASS 5/5 (suite 288; Python re-walk reproduced 21,845 nodes
with zero resyncs and descent offsets +79/+158/+234; all
1,230 n=33 leaves' decoded heights inside their AABBs).
2 tests replaced: 288 passing (core 268). Independent
verification subagent PASS 5/5 (suite 288; Python re-walk
reproduced 21,845 nodes with zero resyncs and descent offsets
+79/+158/+234; all 1,230 n=33 leaves' decoded heights inside
their AABBs).

## CGF skeleton view (0x03 × 0x05 CRC join) (latest mini-goal)

`cgf::skeleton()` joins the first `0x03` bone records to
surviving `0x05` names by CRC-32 match: records whose true
name was overwritten in-file by a repeated `0x05` header
(Harry records 0–1: "Bip01", "Bip01 Pelvis") correctly yield
`name: None` instead of a shifted guess, while record 2+
join cleanly ("Bip01 Spine", …). Synthetic (join + absent)
and Harry (57 bones, first two `None`, ≥50 named)
differentials added. A `.chr`/`.cal` animation-container
census subagent is in flight (pending). 2 new tests: 290
passing (core 270), 0 failed.

## CHR skeletons + CAL clip maps (latest mini-goal, delegated census)

A delegated read-only census (573 `.chr` / 130 `.cal` in
`Objects.pak`) corrected the premise: `.chr` is a full skinned
model in the same CryTek container (mesh/materials identical
to CGF, plus `0xACDC0000/0001` bone chunks and `0xAAFC0004`
skin lists); keyframe tracks live in `.caf` files (separate
workstream), and `.cal` files are plain-text clip→`.caf`
mapping tables (or `$facelib` one-liners). Implemented:
`cgf::chr_bone_names()` (32 B header + N×584 B records, name
at +312, CRC at +0; stride identity holds 573/573),
`chr_bone_records()` (N×152 B, CGF `0x03` field layout,
words ≥14 differ from CGF companions in samples),
`skeleton_chr()` (CRC join; CHR names authoritative — CGF
`0x05` lists drop/overwrite leading names), and
`cryoxide_core::cal::parse_cal()` (directives, includes,
clip maps; comments stripped). Differentials: synthetic
CHR/cal; real Heads Harry `.chr` (57 bones, all named incl.
root "Bip01" that CGF loses) and `.cal` files (facelib exact;
alienBase first clip). Independent verification subagent
dispatched (pending). 4 new tests: 294 passing (core 274).

## CGF skin lists (0xAAFC0004) (latest mini-goal)

`cgf::skin_lists()` parses the CHR per-bone vertex lists:
ﬁxed layout `{u32 sequential_id, f32×3 bounds_a, f32×3
bounds_b, u32 count, u16[count]}` with `len == 32 + 2·count`
in all 8,450 census chunks. Harry differential: list 0 empty
(seqid 0), list 1 seqid 7 with 326 indices starting
600/601/757, list 2 with 3,923 indices starting 0/1/2/3;
bounds components ordered (a < b) in all lists. CAF track
probe (0xCCCC000D in `.caf` files) dispatched to a subagent
(read-only, pending). Independent verification of the
preceding CHR/CAL round: PASS (suite 294, Python spot-checks
exact). 2 new tests: 296 passing (core 276), 0 failed.

## CAF animation tracks (latest mini-goal, delegated probe)

A delegated read-only probe (independently spot-verified by
the primary agent) pinned the Animations.pak-generation
`.caf` track format: `0xCCCC000D` chunks carry a 16-byte
header `{name_crc32, u16 rot_keys, u16 trans_keys, u8 rot_type,
u8 rot_time_code, u8 trans_type, u8 own_times, u32
trans_time_code}` + section-1 keys/times + section-2
keys/times, with the exact length equation holding for all
35,061 census tracks. Rotation type-5 keys are 48-bit
smallest-three quaternions (three 15-bit offset-binary fields
×√2/2, omitted component from bits 46–47) — verified by
inter-key continuity (mean |dot| 0.9992 across index
transitions; falsified i16/float/permutation readings);
type-8 keys pass through raw (unpinned). Translation keys
are f32×3 triples (smooth sequences). Implemented as
`cgf::caf_tracks()` (length-validated, typed errors);
synthetic (identity/x-only quats, type-8 raw, malformed) and
real smallest-`.caf` differentials (63 tracks, Bip01 track
identity key, monotonic times). 2 new tests: 298 passing
(core 278), 0 failed. Older Objects.pak `.caf` generation
(word16 ≠ 20, directory elsewhere) remains unparsed.

## CAF track sampling (latest mini-goal)

`CafTrack::rotation_at()` (shortest-path slerp over
smallest-three keys, clamp outside range, `None` for
type-8/absent rotations) and `translation_at()` (lerp) added
as the animation-playback foundation on top of the verified
track decode. Synthetic: identity→~90° midpoint matches
(sin22.5, 0, 0, cos22.5) to 1e-3 with unit norm; translation
midpoint exact. Real: smallest-`.caf` track 0 endpoints
reproduce the decoded keys exactly. Independent verification
subagent PASS 5/5 (suite 300; Python slerp matches analytic
values to 1e-16; endpoint quaternions reproduced to ≤3.5e-8).
Track→bone joining via shared CRC space added as
`caf_track_bone_indices()` (synthetic + Harry/smallest-CAF:
track 0 "Bip01" → bone 0; unmatched tracks → `None`).
1 new test: 301 passing (core 281), 0 failed. CHR
rest-transform probe dispatched (pending).

## CHR rest transforms (latest mini-goal, delegated probe)

A delegated probe (independently spot-verified by the primary
agent) pinned the CHR rest pose: ACDC0000 records carry at
+264 a global rest affine `M2` (3×[R|t]); its translation is
the bone's world rest position (full 1.72 m body rig even for
the head mesh), rotations orthonormal det+1 (57/57), and
parent–child distances 0.02–0.44 m with local translations
mostly along parent-local +X (canonical FK:
`local = inv(M2_parent)·M2_child`, parents CRC-joined —
ACDC0001 order differs from name order). The duplicate `M1`
at +216 is a derived re-expression (`D·R2ᵀ·D`, root excepted)
carrying no independent pose data; prior "quaternion windows"
were matrix-row fragments. Implemented as
`cgf::chr_rest_bones()` + `rest_local_matrices()` (rigid
inverse, CRC join); synthetic (rotz90 parent → child local
(5,0,0)) and Harry differentials (root t=(−0.03824,·,0.984266),
Spine tz=1.086239, Pelvis local t≈(0.0382,−0.0382,0)).
Independent verification subagent dispatched (pending).
2 new tests: 303 passing (core 283), 0 failed.

## FK pose evaluation (latest mini-goal)

CAF track semantics pinned against Harry rest locals
(primary probe): Pelvis CAF rotation ≈ rest-local rotation
((0,−0.707,0,0.707) family) and translations match local
offsets per-rig (Helena pelvis (0,0,0.8965) = her local rest
offset with ground-placed root) — tracks carry **absolute
local** rotation+translation replacing rest-local components.
Implemented `evaluate_pose()` (rest locals overridden
per-component by joined tracks at a tick, globals by
memoised parent walks; `None` propagates for missing rests).
Synthetic: rotz90 root + child override (0,7,0) → global
(3,0,0) exact; no-track round-trip returns rest globals.
Real: Harry skeleton + Helena idle tracks at tick 26 — all
57 globals finite, root global translation == track
translation (0,0,0). Independent verification subagent
dispatched (pending). 2 new tests: 305 passing (core 285).

## Skin weights (stream 9) + linear blend skinning (latest mini-goal)

Stream-9 layout pinned by delegated probe (independently
spot-verified): records are `{u8 bone[4], u8 weight[4]}`
slot-paired, weights summing to exactly 255 for all 2,359
Harry verts (≤2 influences here; ≤4 in the human file), slots
weight-sorted descending. Bone values are **palette-local**
({0,1} on the head mesh), demonstrably not seq ids nor either
global bone order — the palette→bone permutation remains
unresolved (rigid-bone0 teeth/eye islands in seq9 triangles
contradict the clean mapping). Implemented
`cgf::skin_weights()` (stride-validated) and
`skinned_positions()` (LBS `Σ (w/255)·G·inv(Rest)·p` with
caller-supplied palette mapping; out-of-range/missing bones
contribute nothing, no renormalization). Synthetic exact
math (rigid shift, 128/127 blend, identity invariance) and
real Harry identity-pose invariance (all 2,359 verts within
1e-4) tested. Independent verification subagent PASS
(suite 307; Python re-check: all 2,359 weight sums == 255,
palette values ⊆ {0,1}, 58 distinct records, stream-0 z-range
[1.535, 1.845]). 2 new tests: 307 passing (core 287).

## Skin palette→bone permutation probe (primary)

Palette-assignment by nearest bone-segment purity (rigid
verts only): Human Harry palettes 5/6 are 100% pure to
L/R Calf01 and palette 8 is 100% Head01 (36 verts), palette 2
is 96% R Forearm, palette 4 is 68% L UpperArm — but no
consistent order (name order, ACDC0001 order, AAFC seq id)
fits all palettes, and Heads palettes 0/1 both split ~50/50
between eye bones by segment distance (island verts are
teeth/eyes vs main surface). AAFC crosstab (rigid-palette ×
incident-triangle seq membership) is likewise diffuse:
Human distributions peak at only 0.51–0.68 per palette
(pal5→seq4, pal6→seq6, pal1→seq9, pal2→seq7, pal8→seq1) with
lists duplicated per mesh group, and Heads seq9 covers
93–99% of both palettes' triangles — seq lists are not bone
partitions. The palette→bone permutation is therefore
**not** pinned by any available correlation;
`skinned_positions()` keeps it caller-supplied, and posed
app rendering remains blocked on it. Recorded unresolved.

## Heightfield sampling from leaf nodes (latest mini-goal)

`heightmap::height_at()` bilinearly samples the decoded
leaf grids (edge-inclusive, column-major) at arbitrary
(x, y): first containing leaf in stream order, exact at grid
points/centers. Synthetic two-leaf chain verifies shared-edge
continuity exactly (30.0/40.0 on the seam); real island
n=33 leaf center reproduces its exact center sample and the
right-edge step stays <0.5 m. Independent verification
subagent dispatched (pending). 2 new tests: 309 passing
(core 289), 0 failed.

## Ogg/Vorbis container (latest mini-goal)

`cryoxide_core::ogg::parse_ogg()` walks Ogg pages with
capture/version checks and CRC-32 validation (Ogg
polynomial), parses the Vorbis identification packet
(channels/rate/bitrates/block sizes), and reports per-page
flags/granule/serial/sequence. Vorbis audio decoding remains
unimplemented. Synthetic two-page bank (CRC-corruption and
truncation errors typed) and real differential on
`Music/menu_silence.ogg` (2ch/44100 Hz/192 kbit/s nominal,
CRC-validated pages). An MP2 allocation-table research
subagent is in flight. 3 new tests: 312 passing (core 292).

## MP2 frame parsing — sample accounting unresolved (latest mini-goal)

A delegated allocation-table probe verified the Layer II
bitstream structure on the full corpus (header semantics
incl. no-CRC, frame-length formula on 1.13M frames, tables
A/B/C selection, joint bound `4+4·mode_ext`, scfsi/scf
counts; accounting closes exactly with ancillary bits on
all 35,061+ frames it fully read). Primary implementation
(`fsb::decode_mp2_frames`) parses header + allocations +
scalefactors — stages that match the probe exactly
(alien_scout frame 0: codes [8,7,6,…], position 492 after
scalefactors) — but sample-codeword extraction does **not**
close: spec-formula sample bits total 3972 on frame 0 vs the
probe's 3684 (Δ=288), no table assignment/scale/clamp variant
tried reconciles it (least-squares over 58 frames also fails
to close, residual ~379), and the residual tail bits are
non-zero sample data, not ancillary padding. At that point
codewords were not extracted (`codewords` stayed empty;
`ancillary_bits` covered the unparsed remainder).
Synthetic (all-zero allocation frame, exact ancillary 2378)
and real (58 frames, frame-0 codes [8,7,6]) tests added.
Follow-up brute force over level-table assignments
(256 range/table combos × ungrouped-count variants) found
**no** assignment reproducing the probe's 3684 sample-bit
total on frame 0, and least-squares over 58 frames does not
close either (residual ~379); the discrepancy was later
resolved by porting the probe's libmad tables verbatim
(see "MP2 sample accounting resolved" above) — the earlier
"probe arithmetic at fault" suspicion was wrong, its stage
positions
(492) independently reproduce. Independent verification
subagent PASS (suite 314; Python bit positions 32/126/174/492
exact; guide hash intact). Dequantization then added
(`Mp2Band::dequantized()`: LSB-first grouped unpacking,
`((2q+1)/L − 1)·2^(1−idx/4)`, granule-major order verified
against band-major by smoothness 0.077 vs 0.133 on band 0;
scfsi thirds mapping per spec, 1/3 mappings smoothness-probed).
2 new tests: 316 passing (core 296).

## MP2 sample accounting resolved (latest mini-goal)

The 288-bit discrepancy traced to simplified level tables:
the census probe's own scripts (`/tmp/opencode/account.py`)
use the exact libmad SBQUANT/BITALLOC/OFFSET/QC tables —
e.g. bands 3–10 code 7 maps to 63 levels (6 bits), not 127.
Porting those tables into `decode_mp2_frames()` closes the
accounting **exactly** (alien_scout frame 0: 32 + 94 + 48 +
318 + 3684 + 0 ancillary = 4176 bits), and codeword
extraction is re-enabled (grouped 12 / ungrouped 36
codewords per band; raw values, dequantization/synthesis
still deferred). Brute-forceover simpler table assignments
had falsified every combination — the libmad offset-type
indirection was the missing structure. Independent
verification subagent dispatched (pending). No test-count
change: 314 passing (core 294).

## Swept-TOI helper (latest mini-goal)

`swept_sphere_toi()` added as a pure slab-method solver
(sphere vs Minkowski-expanded AABB, face normal from the
dominant entry axis, `None` when starting overlapped) with
exact analytic tests (head-on t=0.45/normal −x, reverse
t=0.35/+x, diagonal slab-max t=0.45, parallel/slow/inside/
away misses). Not yet wired into `step_simple` (which keeps
velocity-adaptive substepping); wiring is the follow-up.
Independent verification subagent dispatched (pending).
1 new test: 317 passing (core 297), 0 failed.

## Swept TOI wired into step_simple (latest mini-goal)

`step_simple` now clamps each substep's advance to the
earliest static/ground TOI: advance to contact, reflect via
the existing friction/restitution path, emit the Contact
event with the substep's contact flag (sleep/wake semantics
unchanged), then advance the substep remainder — preserving
bounce/sleep/rolling trajectories exactly (all 18 physics
tests pass, incl. the 5 that a naive clamp broke).
Beyond-cap differential: 1000 m/s body vs 0.05 m thin wall
(needs 334 substeps, cap 64) stops at the wall instead of
tunneling. Independent verification subagent dispatched
(pending). 1 new test: 318 passing (core 298), 0 failed.

## Old-generation CAF container (latest mini-goal)

`parse_old_caf()` implements the Objects.pak `.caf`
generation: 20-byte header (constant words 0xffff0001/0x744
in all 71 files), EOF directory at header word+16 with
rotated 16-byte entries, track payloads `{u32 count, u32
bone_crc}` + count×28-byte records `{u32 time_ticks, f32
position[3], f32 rotation[3]}`, bone names from the
0xCCCC0005 chunk (count + NUL strings + 0–3 zero padding
bytes). Fleet identities: all 1,552 track payloads exactly
`8+28·count`; all times ≡ 0 (mod 160); all rotation
components within ±π; 1546/1552 bone CRCs join to the names
list (6 outliers: crab phys bones, mp_flags — recorded in
QUIRKS.md). The rotation component order and the inferred
4800 ticks/sec scale (GlobalRange 1/4800 corroboration)
are documented as inferred, not runtime-verified.
Independent verification subagent PASS (71/71 headers,
1552/1552 exact lengths, 139,601 keys all ≡0 mod 160,
1546 joined with the same 6 outliers; suite 320; guide
hash intact). 2 new tests: 320 passing (core 300), 0 failed.

## MP2 synthesis window located; synthesis parked (bounded)

The 512-coefficient synthesis window was located in the
authorized `fmodex64.dll` `.rdata` at file offset 0xcaaf4:
512 consecutive f32, monotonic 0→1, `d[255]=0.5` exactly,
`d[511]=1.0` (the only ≥400-length smooth float run in the
binary). Synthesis variants (window-first vs modulate-first,
index layouts `t*32+i`/`i*16+t`, sign patterns none/alt/half,
history direction, modulation `(i+16)` vs `i`) were scored
on alien_scout subbands (block-boundary continuity) and on
analytic single-subband impulse/tone oracles. No variant
satisfied all oracles simultaneously (best boundary ratios
came with noise-like interior variation; tone peakiness
never concentrated cleanly at the subband center), so
synthesis remains **unimplemented and explicitly unresolved**
rather than guessed. The extracted table values are recorded
in the session notes (`/tmp/opencode/dwindow.json`); porting
them without a verified layout/sign convention would not be
evidence-backed.

## Coverage measured (latest mini-goal)

`cargo install cargo-llvm-cov --locked` (v0.9.4; network
available, `/usr/bin/llvm-cov` pre-present), then
`cargo llvm-cov --workspace --summary-only`:
`cryoxide_core` **91.57% lines** (23,043/25,165), 92.93%
regions; workspace 87.85% lines (app `main.rs` 26.16% —
windowed loop is smoke-only; tools CLI main 0% — manual runs).
Weakest core files: `telemetry.rs` 58.51%, `snapshot.rs`
73.54%, `hash.rs` 74.63%, `pak.rs` 77.20%. Recorded in
`TESTING.md`; stale "coverage unavailable" notes in
`KNOWN_ISSUES.md`/`HANDOFF.md` corrected (the same sweep fixed
a stale "extreme velocities can tunnel" claim — TOI CCD is wired).

## Heightmap non-node tail segmented (bounded finding)

Island `heightmap.dat`: the exact quadtree walk ends at
offset 8,043,446 (21,845 nodes, zero resyncs) leaving a
2,946,939-byte tail. Segmentation by valid-header resync
scan: the tail contains **no further node runs** (apparent
resumes are single-node false positives with 1-byte gaps).
Tail head: 16 zero bytes, f32 `8192,8192,8192` (world size),
words 64565/341 at +24, then float-triple-like records
(first plausible position triple ≈ (2276.8, 7657.2, −553.2)
near +72). Structure beyond the first sub-section
(~64,598 bytes to the first false-header cluster) is
unresolved; `height_at()` needs only the node stream, so
this is documented, not parsed.

## CHR unified skinning resolved: palette→bone (latest mini-goal)

Two read-only probes closed the long-blocked palette
permutation. First (streams/AAFC/rest geometry): palettes
restart per `0x17` submesh and no global/per-group mapping
is derivable from stream 9 + AAFC + rest data (rest-pose LBS
error is vacuous — every complete mapping gives ~0 at rest).
Second (unparsed chunks census over 573 `.chr`): `0xACDC0006`
is a split→unified vertex map (`2·n_verts`, 568/573) and
`0xACDC0005` is the unified-vertex skinning table
(`32+64·N` in 573/573; P position bit-equal to a stream-0
position for every record; u16 bone[4] in ACDC0000 order,
all < n_bones; f32 weights summing to exactly 1.0).
`0xACDC0004` is per-corner unified ids (`2·n_indices`,
564/573; 4 files are strict supersets of stream-5 tris).
Joining ACDC6→ACDC5 gives per-vertex global bones with
palette purity **1.000 in all 36 submesh×slot-0-palette
combos** on both Harry files (independent verification
reproduced the join exactly — weights Σ=1 within 6e-8,
2033/2033 positions bit-equal, dominant bone 9 at 95.8% —
but flagged that *globally* grouping by dominant palette
mixes submeshes (pal0→bone7 in sub0/1, bone9 in sub2/3) and
is impure (0.745), which is consistent with per-submesh
purity; claim wording corrected accordingly. Human/story
Harry is strict-parser
rejected — Q-CGF-1 — so its identities are Python-oracle
only). `CgfFile::unified_skin()` + `chr_corner_ids()`
implemented with synthetic exact-join test, Heads-Harry
real differential, and a fleet sweep over strictly-parsing
`.chr` files. ACDC0003 (bone-local float point blocks) and
ACDC0002 (morph targets) remain undecoded — not needed for
skinning. Independent verification subagent dispatched
(pending). 2 new tests: 322 passing (core 302), 0 failed.

## Posed CHR character wired in app (latest mini-goal)

Core: `skinned_positions_unified()` (LBS over exact
ACDC0005/0006 bones+weights) + `acdc0_to_skeleton_index()`
(CRC join ACDC0000 order → `skeleton_chr` order). Tests:
synthetic exact translations (rigid/blended), real Heads
Harry rest-pose identity (max err < 1e-4 over 2359 verts)
and exact +1x shift of rigid bone-9 verts.
App: `PosedHarry` loads Heads Harry_Cortez.chr from
Objects.pak (best-effort; world unchanged without assets),
poses it with the Animations.pak fleet idle CAF via
`evaluate_pose`, updates mesh positions per `Update`
(presentation-only; rest normals kept — documented
approximation). Axis orientation is detected from measured
position ranges (Z-up → Y-up rotation baked into output).
App test: 2359 verts / 11772 indices load, mid-clip pose
moves >23 verts, all finite, head height ~0.33 m.
Independent verification subagent PASS (4/4: suite 325,
smoke 124 no leftover, presentation-only confirmed by code
review, measured axis detection, guide hash intact).
3 new tests: 325 passing (core 304, app 10), 0 failed.

## Old-generation CAF pose semantics (latest mini-goal)

Translation semantics **verified**: old-CAF track positions
are absolute-local translations in centimeters; ÷100 they
match CHR rest-local translations (chicken Spine1 to <0.01 m
at key 0; root/Spine2/Neck/Head/jaw/leg_00 likewise within
animation delta). Rotation semantics remain **inferred**:
72 variants (absolute/delta × component→axis × multiply
order) were scored on the chicken idle clip by rest-
displacement and trajectory jerkiness; no variant was a
decisive outlier (jerk 0.0390–0.0555 across finalists).
`evaluate_pose_old_caf()` therefore takes explicit
`OldCafPoseParams` (DEFAULT = absolute, components [2,0,1],
order [1,0,2] — the jerkiness winner, thin margin documented
in code). Tests: synthetic exact ÷100 translation + axis
rotation under DEFAULT; real chicken translation match +
finite poses at 3 ticks. Independent verification subagent
PASS (independent Python chicken parse: Spine1 track/100 vs
rest-local max component delta 0.00044 m; suite 327;
inferred-rotation marking confirmed honest; guide hash intact).
2 new tests: 327 passing (core 306), 0 failed.

## Stereo IMA channel layout fixed (latest mini-goal)

Revisiting the provisional cluster-A IMA decode: mono
samples were already continuous (boundary jump ≈ interior
step), but the stereo cutscene sample showed 13.2× block-
boundary discontinuities under the assumed sequential
per-channel layout in **every** diff-formula variant tried.
Byte inspection revealed pairwise-duplicated 4-byte units
(99.1%): multi-channel IMA data is interleaved in 4-byte
words round-robin across channels. Deinterleaving drops the
cutscene boundary ratio to **1.01**. A python census over
Sounds.pak confirms the layout on **1010/1010** stereo IMA
samples (interleave ratio <2, sequential ≥2 in all cases).
`decode_ima()` now deinterleaves; the existing stereo test
asserts boundary/interior < 2.0. Mono path unchanged (the
~2%-FS per-block predictor drift on mono trolly remains —
step/index detail still unpinned, decode still provisional,
now with correct stereo layout). Independent verification
subagent dispatched (pending). No test-count change:
327 passing (core 306), 0 failed. Independent verification
subagent PASS (own census: interleaved ratio <2 on
1010/1010 finite samples, median 1.027; sequential ≥2 on
1010/1010, median 7.52; 5 extra candidates are all-zero
silence samples with undefined ratio; mono ratio 1.014
unchanged; guide hash intact).

## MP2 joint stereo + loose .mp2 speech (latest mini-goal)

`decode_mp2_frames()` refactored into `decode_mp2_stream()`
(raw MPEG-1 Layer II streams, e.g. Localized `.mp2` speech).
The first speech census exposed a real decoder bug: in
joint-stereo frames (mode 1), bands ≥ bound carry **one
shared sample stream**, but the granule loop read per-channel
codewords and overran the frame (first failure:
`suit_temperature_cloak_on.mp2`, stereo 96 kbit/s table C —
mixed-mode file: 31 joint frames bound 4 + 27 plain-stereo,
per independent verification). Fixed: shared bands are read
once and mirrored
into both channel slots (per-channel scalefactors still
apply at dequantization). Python oracle census: 207/207
sampled English.pak `.mp2` files walk exact-to-EOF
(17,413 frames, ancillary residuals 0–24 bits padding);
Rust census test asserts the same over the sampled set.
Independent verification subagent dispatched (pending).
2 new tests: 329 passing (core 308), 0 failed.

## Posed chicken (old-CAF FK) wired in app (latest mini-goal)

`PosedChicken` mirrors `PosedHarry`: loads chicken.chr +
chicken_idle_01.caf from Objects.pak (best-effort), poses
via core `evaluate_pose_old_caf(OldCafPoseParams::DEFAULT)`
+ unified skinning, updates mesh positions per `Update`
(presentation-only). App test: 1028 verts load, posed
positions finite at ticks 160/mid, height in 0.2–1.0 m,
>10 verts move across the clip. Note the euler convention
remains the documented inference — the chicken's motion is
as correct as that inference. Independent verification
Independent verification subagent PASS (4/4: suite 330,
presentation-only + DEFAULT-params-only confirmed by code
review, smoke 124 no leftover, guide hash intact).
1 new test: 330 passing (app 11), 0 failed.

FMOD-oracle attempt (closed): a mingw C program driving the
game's `fmodex64.dll` under Wine to obtain reference PCM
for MP2 synthesis identification was built and attempted
twice; both attempts hung at `wineboot --init` in this
headless container (no X/Xvfb available) and were killed.
Path abandoned without results — MP2 synthesis remains
unresolved (window table located at fmodex64.dll 0xcaaf4,
no variant passed the analytic oracles). The mingw harness
sources remain at `/tmp/opencode/fmodtest/`.

## CGF 0x18 minimal words 8–10 = inertia diagonal (latest mini-goal)

Words 8..10 of minimal-228 physics payloads are the
principal moments of inertia at density 1 **in the body
frame**: on 103 sampled island-brush payloads (Python
oracle) they equal the box formula
`V/12·(sy²+sz², sx²+sz², sx²+sy²)` with V = word18 = bbox
volume (e.g. (144.47, 1775.35, 1796.95) for the
13.76×3.03×2.61 crouch-solid box, relative errors ~3e-7).
Independent verification refined the claim: 79/103 match
component-wise in file axes; the other 24 are exact axis
permutations tracking their 90° body quaternions
(words11..14, (x,y,z,w)) — body→world rotation.
`PhysicsChunkInfo::inertia_tensor_world()` now returns
`R·diag·Rᵀ`; synthetic tests cover identity and Z-90°.
Independent verification PASS (solid100/solid11 world
diagonals reproduced to ~1e-7 with stored quaternions;
tensor helper code-reviewed; guide hash intact).
Together with words15–17 (bbox center) and word18 (volume)
the minimal payload carries full mass properties. Bounded
claim: no non-box minimal payloads exist in the
island/Objects scan, so box-formula vs true-mesh integration
is indistinguishable on this corpus — documented as such in
code. Existing real differential asserts the formula to
0.1% (identity-quaternion brush). No test-count change:
330 passing, 0 failed.

## Fleet heightmap S1 variant + fidelity matrix (latest mini-goal)

Fleet is the only variant among the 11 shipped levels
(header word9=1000, word8=0): S1 = 1000 records × 260 B at
+44 (name[256] + u32 tail, same shape as A/B), count_a at
S1_end−4 (=391) doubling as last tail word — the island
convention. All other levels (incl. 2048-size ascension/
harbor/ice/rescue/sphere/tank/village, re-verified boundary
words) use the standard 1024×332 layout. `parse_heightmap_
sections` now selects by word9≠0; fleet test asserts S1
len/name, count_a=391, A[0] name, >4096 nodes from its
after-B offset, finite `height_at`. Exact sections walks now
cover **all 11 levels**.

**Fidelity matrix adopted** (per standing instruction):
`tools/fidelity.py` generates `FIDELITY.md` + `fidelity.json`
from per-item evidence levels (missing<inferred<
implemented<tested<verified) across 15 weighted subsystems.
Initial measured scores: **completeness 79.7%, verified
fidelity 33.2%** (strict: only differentially-verified items
count); coverage core 91.57% lines (measured); mutation
score null (unmeasured, never counted); 16 documented quirks.
Approved Linux/x86-64/native-Vulkan divergences tracked
separately, unpenalized. Seed snapshot 2026-12-13 appended;
generator preserves snapshot history on regeneration.
Independent verification subagent PASS on fleet (own oracle:
word9=1000, S1 names at 44+k·260 for all 1000, count_a=391)
but FAIL on 3 fidelity evidence strings lacking explicit
oracle wording. Corrected: CAF sampling downgraded
verified→tested (no external oracle for interpolation
itself); physics-contacts and replay/diff evidence strings
now name their analytic/fingerprint oracles. Fidelity
33.2%→**32.3%** (animation-data 62.5%→50.0%); correction
snapshot appended (history preserved). No test-count change:
330 passing, 0 failed.

## Body–body swept CCD (latest mini-goal)

`swept_sphere_sphere_toi()` (relative-motion quadratic,
`None` when initially overlapping) wired into the integrate
loop alongside static/ground TOI: the earliest hit wins;
body hits advance to contact and apply the contact phase's
exact impulse mirror (restitution = min, friction keep =
min, sleeper wake above WAKE_SPEED with BodyWoke events,
sleeping partner infinite-mass otherwise), then advance the
remainder. All 18 pre-existing physics tests pass unchanged
(bounce/sleep/rolling trajectories preserved). New tests:
analytic TOIs (0.4 s static target, 0.2 s head-on, miss/
overlap/away cases) and a beyond-cap differential (1000 m/s
pebble vs heavy target stops at the 4.4 m contact surface).
Fidelity: physics-rigid-bodies completeness 83.3%→100%
(tested, not verified — no external oracle exists for our
own solver; analytic expectations are the oracle);
overall completeness 79.7%→**81.1%**, fidelity unchanged
32.3%. Snapshot appended. Independent verification
subagent dispatched (pending). 2 new tests: 332 passing
(core 310), 0 failed.

## CGF material structure: submaterial ids (latest mini-goal)

0x14 payload internal structure resolved beyond
name/word0/trailing: word0 classes are 1 = multi-material
root, 18 = leaf, 2 = exporter placeholder ("Material #NNNN"),
0/16 rarer. Roots store at word35 a count n followed by n
leaf-material **chunk ids** (Hunter root: count 5, ids
[5,6,7,8,9]; Heads Harry root: count 4, ids [5,6,7,8];
Human Harry cortez: count 16, ids 6..21 — oracle walks).
`MaterialInfo` now exposes `submaterial_ids` + raw `word34`
(−1 on some leaves, 0 on roots/skeleton leaves; semantics
unpinned). Diffuse/Specular triplets from companion `.mtl`
files were scanned against all 408 B payload words: **not
present** — colors live only in `.mtl`; the chunk is a
structural link (mesh group → material name → leaf ids).
Tests: synthetic root parse (count/ids/word34/trailing),
real Hunter + Heads-Harry differentials cross-checking ids
against directory chunk ids. Fidelity: rendering-
presentation completeness 85.7%→100% (item *tested*);
overall completeness 81.1%→**82.3%**, fidelity unchanged
32.3%. Snapshot appended. Independent verification
Independent verification subagent PASS (own container walk:
counts/ids exact on Hunter + Heads Harry; .mtl triplet scan
0 hits at every offset; fidelity regeneration byte-identical,
5 snapshots preserved; guide hash intact). Terminology
refined per verifier: root id lists include word0=2
placeholders as well as word0=18 leaves (Hunter's children
are all placeholders) — doc wording corrected.
1 new test: 333 passing (core 311), 0 failed.

## Slope physics + camera recoil/shake/replay (latest mini-goals, parallel)

**Slope (primary):** `StaticCollider::surface_normal_at`
(analytic ramp gradient); grounded entities on ramps/terrain
with normal.y ≥ 0.5 get velocity projected onto the surface
plane (into-surface component removed) plus gravity's
tangential component — entities now slide downhill unattended
and uphill climbs are resisted (measured: ramp vs flat launch
differential >1 m over 1 s). Two pre-existing ramp tests and
two terrain tests were recalibrated to the new physics
(launch velocities/tick counts; the terrain point-snap's
per-tick step-height limit is pre-existing and documented).
No static-friction threshold yet (provisional, KNOWN_ISSUES).

**Camera (delegated implementation, primary-integrated):**
`CameraRig` gains recoil (dt-independent exponential decay,
half-life configurable), trauma shake (rig-owned SplitMix64,
trauma²-bounded, linear decay, deterministic per seed),
`view_yaw/view_pitch` (base+recoil+shake; `yaw()/pitch()` and
body-mesh behavior unchanged; `forward()` includes recoil/
shake and is exactly base when undriven), and `CameraRecorder`
(record per-tick `CameraStepInput`, bitwise replay into a
fresh rig). 7 new tests incl. tick-rate independence and
120-tick round-trip. App fire path does not exist yet, so
recoil firing remains a core API (documented).

Fidelity: character-controller completeness 60%→80%, camera
33.3%→100%; overall completeness **86.0%**, fidelity
unchanged 32.3% (both *tested*, not verified — analytic/
self-consistency oracles). Snapshot appended (6 total).
Independent verification subagent for slope PASS (analytic
normal/tangential-gravity recomputation to ~1e-6; gating
review clean, minor provisional notes recorded; suite 342;
fidelity regeneration consistent; guide hash intact).
Camera verification still pending. 9 new tests: 342 passing
(core 320), 0 failed.

**Slope static-friction stick (follow-up):** tangential
gravity is now skipped when |a_t| ≤ μ_s·g·n.y (μ_s = 0.4 —
0.6 initially stuck even the 26.6° test ramp; 0.4 sticks
≤21.8°) and tangential speed is < 0.25 m/s — shallow slopes
hold a resting entity instead of perpetually sliding; moving
entities are unaffected. Tests: shallow-ramp stick (no
displacement over 10 ticks; pushed entity keeps descending)
alongside the existing steep-ramp slide test. Independent
verification subagent PASS (analytic boundary recomputed:
shallow 0.995 ≤ 3.98 sticks; steep 4.472 > 3.578 slides;
projection preserved under stick; suite recount 347 total
caught a tally error in these docs — corrected to 347).

## MP2 synthesis solved bit-exact + 0x18 detector/layout (latest mini-goals, parallel)

**MP2 synthesis (supersedes "parked" note above):** A
disassembly research subagent traced FMOD's Layer II synth
in `fmodex64.dll` (thunks → driver 0x1800782c4 → synth
0x180077310 butterfly 0x180076168 + output matrix
0x180076fa8), executed the DLL's own code natively as an
oracle, and identified the exact net formula:
`out[t][j] = Σ_q Σ_i S_i[t-q]·W[32q+j]·cos((2i+1)π(32q+j+16)/64)`
with signed window W from the int32 table at file offset
0xcca50 (257 values, W[n]=INT[min(n,512−n)]/65536). The
earlier 0xcaaf4 "window" was an FFT Hann table — a red
herring that invalidated all prior variant scoring. Model
vs native FMOD: RMS 0.03 LSB, max 1 LSB on alien_scout.
Implemented as `Mp2Synthesizer` + `synthesize_mp2_frames` +
`decode_mp2_pcm`/`decode_mp2_stream_pcm` with the embedded
table; tests: silence, unity-gain steady tone (0.1 RMS),
real scout PCM stats (66816 samples, RMS in FMOD range,
boundary ratio <1.5, float overshoot peak <2.0 pre-clip).

**0x18 detector + other-class layout:** A census subagent
(12,974 payloads) found the embedded detector's `%4==0`
alignment missed 3,395 phase-2 copies (copy offset
`114+2·w24` is 2 mod 4 for even w24). Detector now searches
any byte offset. Word23 (+92) separates classes: 0 =
minimal, 1 = indexed mesh, 4/5/6 = primitive-only.
w23=1 layout: header + A (w24 u16 dedup remap at +113) +
B (w25 u16 triangle permutation for "other", or verbatim
copy for embedded) + postAB region (16 B header + 12 B-
periodic records, still undecoded). Scattered-subset and
transform hypotheses for stored positions in "other" were
falsified (0 bit-exact hits in 51/53 sampled files) —
full-mesh "other" payloads reference stream-0/5 by index,
by design. `PhysicsChunkInfo` exposes class_word23,
subheader, dedup_remap, tri_permutation, post_ab_offset.
Tests: synthetic other layout, turret differential
(unique dedup 162), pf_hall_ceiling03 phase-2 embedded
(242/42). Note: tubePose/Hunter_debris differentials are
strict-rejected (Q-CGF-1), so strict-parsing files carry
the Rust differentials; fleet identities are oracle-verified.

Fidelity: audio MP2 synthesis missing→**verified** (audio
fidelity 50%→62.5%); legacy-assets 0x18 item
inferred→**tested** (legacy completeness 100%). Overall
completeness **87.8%**, fidelity **33.2%**. Snapshot
appended (7 total). Three independent verification
subagents dispatched (synthesis / 0x18 / slope-stick;
pending — since resolved PASS below). 6 new tests since the
342 tally: 350 passing (core 328), 0 failed.
Independent verifications (all PASS): MP2 synthesis (own
Python synthesis vs native FMOD reference: RMS 0.034 LSB,
max 1 LSB, 99.886% exact; window table 257/257 match;
fidelity regeneration byte-identical); 0x18 detector/layout
(phase-2 copy at 242/42 confirmed by byte search; turret
A/B/outcome numbers reproduced; trooper assertions intact);
camera recoil/shake (analytic spot-checks match; minor
test gaps — default-rate trauma endpoint, add_trauma(0)
equality, invalid-dt-under-trauma — closed by follow-up
tests in the landing-dip change below).

**Camera landing dip (follow-up):** airborne→grounded
transitions in `CameraRig::update` set a dip offset
(default 0.035 rad, `landing_dip_rad` config) subtracted
from rendered pitch, decaying with the recoil half-life;
spawning grounded does not dip; invalid-dt updates don't
trigger. Test covers trigger/decay/no-trigger/disabled.
Independent verification PASS (exact trigger value 0.035 on
landing tick, code-review clean; minor test-strength notes —
half-life midpoint assert added in response). Earlier camera
verification also PASS with its minor gaps (default-rate
trauma endpoint, add_trauma(0) equality, invalid-dt under
trauma) closed by follow-up tests.

## Character swept-AABB capsule clamp (latest mini-goal)

Per-axis swept clamp added before character movement:
travel along each axis is limited to the nearest Box face
(entity AABB vs box, perpendicular-overlap gated), so
tunnelling is impossible even when the 16-substep cap is
exceeded (1000 m/s differentials vs a 0.1 m wall and a
0.1 m floor). Blocked clamps zero the axis velocity (exact
touch positions preserved: wall stop at min.x − radius);
downward clamps ground + emit Landed once. Step-up ledges
(grounded, top ≤ feet + step_height) are exempted so the
existing step-up path keeps working; ramps excluded
(point-sampled snap owns them; their AABB side faces must
not block ramp walking). Already-overlapping pairs are
left to the resolve phase. All 62 sim tests pass incl.
pre-existing wall/step-up/thin-wall trajectories.
Fidelity: character-controller completeness 80%→**100%**
(item *tested*); overall completeness 87.8%→**89.2%**,
fidelity unchanged 33.2%. Snapshot appended (9 total).
Independent verification subagent PASS (5/5: beyond-cap
premises recomputed — uncapped need 500 substeps vs cap 16,
discrete centres skip the 0.9 m window; code review clean
on ramp exclusion/step-up exemption/overlap fallthrough;
fidelity regeneration consistent, 9 snapshots; guide hash
intact).
1 new test: 350 passing (core 328), 0 failed. Parallel
research in flight: IMA exact semantics + 0x18 postAB
record decoding (read-only subagents).

## Cluster-A IMA framing exact (latest mini-goal)

A variant-grid probe (trolly mono + dialog, boundary/index
oracles) found the residual IMA error was framing, not step
semantics: the header predictor **is** sample 0 of each
64-sample block and only nibbles 0..62 are real (nibble 63
is identically 0 in 3,391/3,391 blocks — padding consumed
as a sample by the old decode). Under correct framing the
decoded end-of-block step index equals the next header's
index on **3299/3299 trolly + 90/90 dialog boundaries**
(100%; the 4 clamp-at-88 exceptions resolve with clamping
simulated), signed drift centers to ~0 (−16±46 LSB trolly),
and output boundary step drops 2664→1620 (≈ interior step;
residual is true signal step, block-end tracking error
≤~326 LSB RMS). The long-documented "~2% / 724" drift
figure is not reproducible under any metric on trolly and
is retired. `decode_ima` updated (header-as-sample-0,
63 nibbles); synthetic expectations updated. Remaining
ambiguity: shift-form vs exact8 rounding (≤36 LSB/sample),
indistinguishable by this oracle. Fidelity: IMA item
tested→**verified** (audio fidelity 62.5%→75%); overall
fidelity 33.2%→**34.1%**, completeness unchanged 89.2%.
Snapshot appended (10 total). Independent verification
subagent PASS (index oracle reproduced independently:
new framing 3299/3299 idx match, nibble 63 zero on all
3300 blocks, signed drift −16 LSB; old framing off-by-one
on all boundaries). No test-count change in structure
(expectations updated): 350 passing (core 328) at that point.

## Real assets in app: island terrain + brush CGFs (latest mini-goal)

The app now loads actual game assets as its world:
`load_island_terrain` samples the island `heightmap.dat`
afterB node stream (21,845 nodes) over a 128×128 m window
at the island world center (4096,4096; base height 149.8 m
re-based to y=0 at window center — documented alignment
shift, relative heights exact) into the sim `Heightfield`
used for both collision and the terrain mesh, replacing the
procedural/text terrain when `Levels/island/level.pak` is
present (text terrain remains the fallback). Three real
brush CGFs from the same pak are spawned as meshes with
exact bbox colliders added to the authoritative sim
(unrotated placement; plain material — `.mtl` colors are
the next step). Smoke log confirms: island terrain loaded,
brushes crouch_solid/solid100/solid101 spawned.
App test asserts 65×65 grid, finite heights, re-based
center ≈0, relief >1 m. Independent verification (in-session
after the subagent hit a rate limit): smoke log shows island
terrain (21,845 nodes, base 149.8 m) + 3 brushes spawned;
Python oracle on crouch_solid's 0x00 bbox reproduces the
collider exactly (offset = spot − bbox.min places collider
min at the spot with feet y=0, top 3.029 m); code review
confirms island terrain preferred with text/procedural
fallback and brushes best-effort; guide hash intact.
1 new test: 351 passing (app 12), 0 failed.

**Character textures (follow-up):** posed Harry and chicken
meshes now carry stream-2 UVs and their companion diffuse
DDS decoded via core (`Harry_Cortez.dds`, `chicken.dds`) into
Bevy `Image` textures on the materials (white base tint);
posed tests assert UV count == vertex count and the decoded
RGBA length. UV convention (CryEngine v-flip) is *unverified*
headlessly. Brush placement is unrotated and brushes use a
plain material (their materials live in Objects.pak, not
level.pak). No test-count change: 351 passing.

## FULL map in app + roadmap reorganized (latest mini-goal)

The app now loads the **entire island map** as its world:
- **Terrain:** all 4096² heightmap samples at 2 m (8192 m across)
  rasterized from the 21,845 afterB nodes into the sim
  `Heightfield` (min shifted to 0; measured relief max
  91.9 m) and a decimated render mesh (≤512²). Coordinate
  convention `(x,y,z)CE → (x,z,−y)` with a conjugation law
  test `R(q')·C(v) = C(R(q)·v)` (a half-angle test bug was
  caught and fixed).
- **Geometry:** all **103/103** island brushes spawned with
  real placements from `Layers/*.lyr` Solid objects
  (GUID match; conjugated quaternions; rotated-bbox AABB
  colliders in the sim). Smoke log:
  `FULL island terrain 4096x4096 …`, `spawned 103 brushes
  (103 of 103 GUID-matched …)`, enemies/vehicle at the real
  location, exit 124, no leftover.
- **Player spawn** at the first Solid placement snapped to
  the terrain surface.
- `Heightfield` allocation bound raised from 512 to
  4096 points/side (exactly one full Crysis heightmap,
  67 MB) — documented in `terrain.rs`.

New core function `heightmap::rasterize_grid` (fast whole-grid
fill, first-leaf-wins like `height_at`): exact agreement with
`height_at` on **62,500/62,500** real grid points (250×250 at
4 m). Two rasterizer bugs were caught by that differential and
fixed (out-of-grid leaves clamped onto edge rows; last-leaf
overwrote the first).

`ROADMAP.md` was reorganized into 16 dependency-ordered phases
(bootstrap → assets → environment → frontend → player/camera →
physics → animation → gameplay → scripting/entities → AI/nav →
vehicles → destruction/environment → advanced Vulkan → audio →
persistence → integration/verification/optimization), each with
measurable acceptance criteria, dependencies, mini-goals,
verification requirements and its fidelity subsystem.

Independent verification subagent for this change was not run
(rate limits); verification is in-session: smoke log above,
app tests (full-map terrain 4096², layered placements ≥100
with the known GUID, coordinate law), core rasterize
differential. 2 new tests: 355 passing (app 14, core 329),
0 failed.

## Mission entity list loaded (P9 slice) + terrain mapping fix (latest mini-goal)

**Mission entities:** `level::parse_mission_entities()` parses
all placed `<Entity>` tags from `mission_mission0.xml`
(3,653 with `Pos`; 493 without are skipped) incl. class, id,
guid, layer, Rotate quaternion, Scale and Archetype.
`level::parse_archetype_library()` parses
`GameData.pak Libs/EntityArchetypes/*.xml` prototypes
(`Name`/`Class`/`object_Model`), and `resolve_archetype()`
maps `"Library.name"` → prototype. Oracle-pinned:
first entity forest_leaves28 at (1396.1875, 2677.8438,
118.78519), guid 4AFE9016C2831C00; 1,561 archetype
entities; Props.xml 938 prototypes / 791 models;
Props.domestic/kitchen/crockery.bowl_small →
objects/library/props/household/kitchen/basin_small.cgf.
A parser bug was caught by the synthetic test (prototype
pushed twice: at Properties and at the closing tag) and
fixed to one entry with its model attached. The app spawns
the first 400 resolvable archetype props (113 distinct
models, shared mesh cache, real transforms, heights shifted
onto the terrain space; documented debug budget of 1,561).

**Terrain mapping bug (caught while wiring):** the full-map
rasterization had queried the CE-space node AABBs with our
z = −CE_y directly, leaving most of the grid outside all
leaves (NaN→0). Fixed: rasterize in CE space, then flip rows
for the Y-up mapping. The app test now verifies the mapping
at the world center and at an asymmetric point against
`height_at(nodes, CE x, CE y)` minus the shift (<0.01 m) —
both exact.

Smoke log: FULL terrain, 103 brushes, 400 mission props
(113 models), exit 124, no leftover. 3 new tests: 355
passing (app 14, core 330), 0 failed. Independent
verification not run this turn (rate limits); evidence is
the oracle-pinned tests above.

## FlowGraphs + objectives + HUD (P9 slice, latest mini-goal)

`level::parse_flow_graphs()` parses all mission FlowGraphs
(nodes with id/class/name/CE pos/entity GUID, edges with
in/out node ids and ports, per-graph group/enabled/
MultiPlayer flags) and `level::parse_game_tokens()` parses
`gametokens/*.xml`. Oracle-pinned on the island mission:
**94 graphs, 4,382 nodes, 4,497 edges** (all nodes inside
graphs), first graph Tutorial/enabled/ServerOnly with 6
nodes/5 edges, first node `2042 Time:Delay` at
(−270,10,0), first edge `2437→2042 Show/out`;
Tutorial group = 30 graphs; **23 `entity:MissionObjective`
nodes over 11 distinct entity GUIDs**; level game tokens
**66** (13 Bool / 53 Int), first `AB0.Player_InSide=true`.
Synthetic test covers skipping id-less nodes and id-less
edges, disabled graphs/edges, objective-node filtering and
empty documents.

App: `load_objective()` picks the first objective-named game
token (`AB3.Outpost_Objective_Done=false`) with a FlowGraph
fallback, shown in the HUD line. Smoke log:
`objective HUD text: "Objective: AB3.Outpost_Objective_Done=false"`.
2 new tests: 357 passing (app 15, core 331), 0 failed.

## FlowGraph execution (P9 slice, latest mini-goal)

`cryoxide_core::flow` implements a deterministic executor for
a documented node subset: `Time:Delay` (delayed output,
`<Inputs delay="N"/>`), `Logic:Any` (fires on any input),
`Mission:SetGameToken` (`gametoken_Token := Value`) and
`Mission:CheckGameToken` (emits `True`/`False` by comparing
the token with `CheckValue`). Unsupported classes are
no-op sinks (documented). Execution is an event queue
ordered by `(due_tick, sequence)`, bounded at 10,000 events
per step; `FlowNode` now carries its `<Inputs>` parameters.
Tests: delay→set→check True path with an exact event
sequence after 3 ticks; mismatch False path setting a token;
determinism (identical event stream across runs); self-loop
terminates at the bound; disabled edges don't propagate.
A design bug was caught by the first test (delayed outputs
re-entered dispatch and re-scheduled the delay) and fixed
with an explicit emit-vs-activate event kind.

App: `MissionFlow` seeds tokens from all `gametokens/*.xml`,
selects an objective-named token that a `Mission:SetGameToken`
node can write, triggers it (executing once at load), and
steps the graph per Update; the HUD objective line is derived
from the *executed* token state (`Objective:
Level.Tutorial.Objectives_hint_displayed=1` in the smoke
log), not static XML. App test asserts the executed value
equals the Set node's Value and stays stable.
3 new tests (core flow) + 1 app test: 360 passing
(app 15, core 334), 0 failed.

## Entity properties + AreaTrigger execution (P9 slice, latest mini-goal)

`MissionEntity` now carries the `<Properties>`/`<Physics>`
attributes of its own block (depth-aware association) with
`property()`, `model_override()`, `effective_model()`,
`physicalized()`. Oracle (depth-aware independent Python
walk, after a naive regex oracle was proven wrong by the
Rust parser): 1,672 of 3,653 placed entities carry child
blocks, 154 override `object_Model`, 129 are
`bPhysicalize="1"`. A parser restructure bug (self-closing
entities skipped / nested entities clobbering the open
entity) was caught by the real differential and fixed. The
app's prop spawner now uses `effective_model` (archetype
model overridden by the entity's own) — distinct spawned
models rose 113 → 123.

`flow` gained `entity:AreaTrigger` as a documented behavioral
model (not spatial): entry inputs (`Trigger`/`in`/`in1`/`in2`/
`A`) emit `Enter`, `Disable` emits `Leave` and gates entries
until `Enable`. Real-data test executes mission edges of
supported classes into SetGameToken nodes: ≥5 AreaTrigger
Enter edges, ≥5 Leave edges and ≥1 Time:Delay edge all write
their token exactly. A data fact was established along the
way: **FlowGraph node ids are only unique within a graph** (a
cross-graph aggregate oracle produced false edges; the
per-graph Rust test is correct).

HUD objective remains driven by executed token state
(`Level.Tutorial.Objectives_hint_displayed=1` in the smoke
log). 3 new tests: 362 passing (app 15, core 336), 0 failed.

## FlowGraph value nodes + value propagation (P9 slice, latest mini-goal)

`flow` now executes value-producing nodes: `Math:Less`/
`Math:Greater`/`Math:Equal` (numeric compare of A/B →
lowercase `true`/`false`), `Entity:EntityId` (emits `Id`) and
`Entity:EntityPos` (emits `pos`). `FlowEvent` carries an
optional `value`, and signals propagate values along edges
into a per-port inbox that Math reads before its static
Inputs (documented limitation: ports read values only; the
entity world itself is not wired).

Real-data testing drove the design: the first real Math→Set
edges all had *connected* A/B inputs (static values are
defaults), so per-graph tests now inject deterministic A/B
through the seeded port-value table and assert the Math node's
own emitted branch (other edges from the same node can also
reach the Set node, so token assertions for Math are
branch-scoped; AreaTrigger/Delay cases keep strict token
assertions: ≥5 Enter, ≥5 Leave, ≥1 Delay, ≥2 Math edges).
Synthetic tests cover all six value nodes, false/true edge
firing, seeded override precedence, and the inbox API.
1 new test: 363 passing (app 15, core 337), 0 failed.

## Cursor grab policy + ash Vulkan bootstrap (latest mini-goals)

**Cursor:** the app no longer grabs the mouse on startup or when the
menu closes (the old code locked whenever `cursor_locked_once` was
false and re-locked on menu close). Grab happens **only on a click**;
Escape releases; opening the menu releases and keeps it released.
The decision is a pure `next_cursor_state(clicked, released,
currently_grabbed)` helper with a 5-case unit test (release wins over
a simultaneous click).

**ash (P13 start):** new `cryoxide_vk` crate (workspace member)
boots a direct Vulkan path via `ash`: loader entry, instance
(Vulkan 1.1+), physical-device enumeration with discrete-GPU
preference. The app logs the selected device at startup and the
crate's headless test asserts a real device, Vulkan ≥1.1 and
non-empty queue families. Measured smoke line:
`ash Vulkan device "AMD Radeon RX 580 Series (RADV POLARIS10)" (1.4.354)`.
No swapchain, pipelines or rendering yet (Bevy PBR still presents);
the divergence (ash renderer + retained Bevy ECS) is tracked as
ADR-0.

2 new tests (app cursor helper; vk device): 365 passing
(app 16, bevy 3, core 337, vk 1, integration 8), 0 failed.

## ash swapchain + first presented frames (P13 step, latest mini-goal)

`cryoxide_vk` now renders and presents through the ash path
(no Bevy involvement):
- `offscreen_clear(w,h,color)` — real Vulkan render pass
  (clear load op) into an offscreen image, copied to a
  host-visible buffer: the test asserts exact UNORM8 pixels
  (64/128/191 for 0.25/0.5/0.75) on an 8×4 image. Fully
  headless, no window.
- `present_x11_clear(w,h,color,frames)` — opens an X11 window
  (x11-dl), creates a `VK_KHR_xlib_surface`, picks a
  graphics+present queue family, creates a swapchain (surface
  caps/format/`FIFO` when supported), render pass with
  `PRESENT_SRC_KHR` final layout, per-frame acquire/clear/
  submit/present. The test presents **3 frames** successfully
  on a 200×150 window (image count ≥2, extent exact, format
  non-undefined).
Bugs found and fixed while bringing this up: `queue_submit2`
is Vulkan 1.3 (we request 1.1) → core `queue_submit`;
`VK_KHR_surface` must be enabled alongside the xlib
extension; ash 0.38's `enabled_extension_names` takes raw
`*const c_char` pointers.
Still missing for P13: routing the terrain/brush/mission pass
through ash (Bevy PBR still presents the app window), depth,
pipelines, textures.
2 new tests (offscreen readback, X11 present): 367 passing
(app 16, bevy 3, core 337, vk 3, integration 8), 0 failed.

## Ash terrain presentation + start menu (latest mini-goals)

**Ash terrain presented:** the swapchain present path in
`cryoxide_vk` now includes a depth attachment and can draw the
grid pipeline into each presented frame (`present_x11_grid`,
sharing the pipeline/buffer/descriptor helpers extracted from
`offscreen_render`). The app presents one terrain frame from
its real island heightfield (`ash terrain presented: 1
frame(s)` in the smoke log) in addition to the offscreen probe
with pixel evidence (7,422/9,216 terrain pixels). The vk test
presents 2 grid frames and asserts the count; all 6 vk tests
pass (clear present, grid present, offscreen clear pixels,
offscreen terrain pixels, depth ordering, device).

**Start menu (P4):** `Started` resource gates the frontend: the
start menu shows until Enter (`toggle_menu` starts the sim,
clears the menu and unpauses), `frontend_gate` holds
`SimPaused` while not started, and `player_input` pushes idle
frames before start. Tab pause menu unchanged after start.
Tests cover the start text/pause text split and the gated
default. No settings screen yet (documented).

9 new tests since the audit baseline: 372 passing (app 18,
bevy 3, core 337, vk 6, integration 8), 0 failed. Fidelity:
completeness 89.6%, verified fidelity 30.2% (two new
tested-only items lower the strict verified fraction;
snapshot 21 appended).

## Ash presents in the app's own window + terrain texture (latest mini-goals)

**App-window presentation:** `cryoxide_vk::present_x11_grid_on_window`
accepts external Xlib handles; the app's
`ash_window_terrain_present` system reads Bevy's
`RawHandleWrapperHolder` (a component on the window entity, not
a resource) via `raw-window-handle`, builds a 65×65 terrain grid
from the island heightfield and presents one depth-tested frame
into the app's **own** 1280×720 window
(`B8G8R8A8_SRGB`). Smoke log: `ash presented 1 frame(s) into
the app window (1280x720, B8G8R8A8_SRGB)`; the separate ash
window remains for the diagnostic probe. Best-effort one-shot
(≤5 attempts), never blocks the Bevy presentation; non-X11
handles are logged and skipped.

**Terrain material texture sampling:** the grid shader now
samples a 64×64 checker texture (linear/repeat sampler) in
world XZ, multiplied by the vertex color; the render test
asserts every non-background pixel keeps the 1:4:1 color ratio
and that ≥2 intensity levels appear (texture modulation proven,
not just compiled). Descriptor set extended to 3 bindings
(uniform, sampled image, sampler).

No test-count change (assertions extended in existing tests):
372 passing (app 18, bevy 3, core 337, vk 6, integration 8),
0 failed. Fidelity snapshot 22 appended (completeness 89.6%,
verified fidelity 30.2%).

## Continuous ash presenter (P13, latest mini-goal)

`cryoxide_vk::presenter::Presenter` makes ash the continuous
presenter for a live window: device, swapchain, render pass,
depth image, framebuffers, pipeline (dynamic viewport), checker
texture, descriptor set, uniform buffer and geometry buffers
are created once. `set_geometry` uploads world geometry
(recreating buffers only when larger); `draw(mvp, clear)`
updates the MVP uniform, acquires/records/submits/presents one
frame, and recreates the swapchain on resize (surface extent
change) or `ERROR_OUT_OF_DATE_KHR`/`SUBOPTIMAL_KHR` without
touching the pipeline (dynamic viewport/scissor).

App wiring (`ash_window_frame` + `build_world_geometry`): on
the first Update after the window exists, a `Presenter` is
created on the app's own X11 window (Bevy `RawHandleWrapper`),
world geometry is built once from the authoritative
heightfield (257×257 grid at 8 m) plus **all** GUID-matched
placed brushes (CE→Bevy transform), then one frame is drawn
per Update from the player camera MVP. Measured smoke:
`ash presenter created (1280x720, 68521 vertices, 396924
indices)` and `ash presented frame 1..3 (1280x720)`; the
process still exits cleanly on timeout with no leftover.
vk test: 3 frames drawn on an own window, then X11 resize to
220×90 → swapchain follows (`extent == (220,90)`) and frames
keep presenting. App test: terrain-only geometry is exactly
257² vertices/256²·6 indices, and real assets add brush
vertices with in-range indices.

Bevy PBR still presents the rest of the app scene (documented
transition; ash draws the world view). No test-count change to
fidelity levels (item remains *tested*: no external oracle for
the window path). 2 new tests: 374 passing (app 19, vk 7),
0 failed. Fidelity snapshot 23 appended (completeness 89.6%,
verified fidelity 30.2%).

## Ash lighting + real DDS material + settings screen (latest mini-goals)

**Ash pipeline upgrades:** vertices now carry normals (stride 36;
grid normals from central differences of the height surface; brush
normals from the CGF streams, mapped and rotated), and the fragment
shader applies Lambert lighting from a fixed sun direction
(0.4, 0.8, 0.45 normalized) plus ambient (0.35 + 0.65·N·L) on top
of the sampled material. The material is now a **real DDS** in the
app presenter: `Textures/AutoTest/grass_avg_grey.dds` from
Textures.pak, decoded by the core DDS decoder and uploaded via the
generalized `create_rgba_texture` (the vk presenter test uses the
same real DDS). Render tests still assert exact pixel structure:
checker modulation (≥2 levels, 1:4:1 ratio) and depth ordering by
channel dominance after lighting.

**P4 settings screen:** `Settings { fov_deg, sensitivity, volume }`
with clamped adjustments (FOV 60–110 in 5° steps, sensitivity
0.0005–0.01 ×/÷1.25, volume 0–1 in 0.1 steps) bound to
`[`/`]`, `,`/`.`, `-`/`=` while paused; applied to the camera rig via
`CameraRig::set_config` and to Bevy `GlobalVolume`. The pause text
shows the values. Test covers all clamps and the displayed text.
Settings are not persisted yet (documented).

1 new test: 375 passing (app 20), 0 failed. Fidelity snapshot 24
appended (completeness 89.7%, verified fidelity 30.1%).

## Ash scene content + settings persistence (latest mini-goals)

**Ash world geometry** now includes the mission's static props in
addition to the terrain grid and all placed brushes: archetype
resolution over `GameData.pak` libraries (with entity
`object_Model` overrides), per-model mesh caching, CE→Bevy
transform with scale permutation, capped at `MAX_MISSION_PROPS`.
Measured: the presenter log shows **293,973 vertices /
988,644 indices** (up from 68,521 with terrain+brushes only).
Posed characters and vehicles remain Bevy-presented (dynamic
geometry is the next ash step).

**Settings persistence:** `config/settings.cfg` (`key = value`,
comments allowed) is loaded at startup and written on every
applied change; unknown keys, malformed lines and non-finite
values are ignored, and loaded values clamp to the documented
ranges (FOV 60–110, sensitivity 0.0005–0.01, volume 0–1).
Round-trip, clamped-load and empty-file-default tests added.

1 new test: 376 passing (app 21), 0 failed. Fidelity snapshot
25 appended (completeness 89.7%, verified fidelity 30.1%).

## Vorbis setup header ported (P14, latest mini-goal)

A read-only probe parsed five real `Music.pak` Ogg Vorbis streams
against the Vorbis I spec (page walk/CRC/packet assembly; ID,
comment and setup headers; first audio packets; granule
cross-checks matching cumulative block output exactly on every
non-final page). The setup structure was then ported to Rust:
`ogg.rs` now reassembles the first three packets (bounded),
`parse_vorbis_setup()` parses codebooks (lengths, lookup type 1/2
with `float32_unpack`), floors (type 1, class books, X list),
residues (format words, cascade, per-class books), mappings
(type 0, coupling, mux, submap floor/residue) and modes, and
`OggFile` exposes `setup`.

The real-file oracle (menu_silence.ogg) pins: 44 codebooks (all
Kraft-complete), 2 floors (X lists 19/29 values identical to the
independent parse), 2 residues (0/256/16/class 10/book 27 and
0/2048/32/book 43, cascade [0,4,4,4,4,3,3,3,3,7]), 2 mappings
(one submap, coupling (0,1)) and 2 modes (short/long). The port
initially disagreed with the oracle at four points, each fixed:
floor X values are u16 (rangebits 10 exceeds u8), codeword
lengths are stored +1, VQ multiplicands are `value_bits` wide
with `lookup_values` entries (not 32-bit × dimensions), and
codebook min/delta use the sign-magnitude `float32_unpack`
format (not IEEE bits). MDCT synthesis remains open
(plan recorded in the probe report: floor curve, coupling,
dot product, IMDCT, overlap-add).

No test-count change (assertions added to the existing real
test): 376 passing (core 337), 0 failed. Fidelity snapshot 26
appended (completeness 89.7%, verified fidelity 30.1%).

## Vorbis synthesis primitives (P14 continuation, latest mini-goal)

Implemented in `cryoxide_core::ogg` with the exact spec algorithms:
- `FLOOR1_INVERSE_DB` (256-entry table, recovered exactly from the
  authorized `fmodex64.dll` at 0xd6ee0 after the stored spec text
  proved truncated mid-table; monotonic, ends at 1.0).
- `render_line` (spec 9.2.7 integer line drawing) with hand-computed
  tests (ascending exact line; descending rounding-toward-zero
  [10,8,5,3]).
- `floor1_curve` (final-Y synthesis with multiplier, truncate/extend,
  inverse-dB lookup clamped at 255) tested on unit-slope, flat and
  loud segments.
- `vorbis_window`, `imdct` and `VorbisSynthesis` (overlap-add emitting
  `(prev_n + n)/4` samples per block), verified by a
  **perfect-reconstruction property test**: forward MDCT (the exact
  transpose) → window → IMDCT → overlap-add reproduces a random
  signal with relative residual < 1e-4 in the fully covered region
  (measured residual ~1e-29 before f32 rounding; gain exactly n/4).
Two real kernel/placement bugs were found by the property test and
fixed: the MDCT angle was 2× too large (`π/M (i+½+M/2)(k+½)` with
M = n/2 is correct), and emitted segments are indexed at `hop·j`.
Remaining for full Vorbis PCM: residue vector decode, channel
coupling, floor×residue dot product, hybrid windows, granule
trimming.

3 new tests: 379 passing (core 340), 0 failed. Fidelity snapshot 27
appended (completeness 90.6%, verified fidelity 30.1%).

## Vorbis residue/VQ decode (P14 continuation, latest mini-goal)

Ported from the spec pseudocode (8.6.2–8.6.5) into `ogg.rs`:
`Huffman` (the spec's literal greedy codeword assignment in entry
order — a canonical-by-length assignment gives a different valid
tree and was falsified by bit positions), `codebook_vector`
(base-`lookup_values` digit decomposition for lookup type 1,
sequence accumulation on the final value), `floor1_packet_decode`
(master/subclass Huffman books; bit-exact floor end at 132 bits on
the probe's packet), and `residue_decode` (format 2 as an
interleaved format-1 vector + deinterleave, classification
classwords, VQ partitions, nominal end-of-packet per spec step 21).
`ogg_packets()` exposes the full packet list (bounded, shared page
walk).

Measured against the probe's exact walk (120 sampled packets of
`multiplayer_inc`, all of `menu_silence`):
- floor decode: bit-exact on the sampled packet (132 = probe).
- trailing padding: zero everywhere except the divergent packets.
- **open discrepancy:** our residue walk ends early with nonzero
  trailing bits on 26/120 sampled packets (0 in the silence file);
  the probe walks them exactly. End-of-packet is handled as
  nominal, so the walk does not error, but the divergence is real
  and unresolved (needs per-packet bit traces). The test bounds it
  at ≤25% so a regression beyond the measured state fails.
Recorded in `KNOWN_ISSUES.md`; the audio fidelity item stays
*tested*, not verified, for the residue part.

**Divergence narrowing (follow-up trace):** for the first musical
packet the floor decode is bit-exact (132 = probe), and the first
decoded classification pair matches the probe exactly
(`[6, 3]` = symbol 63 mod 10). Per-pass bit positions then diverge
inside **pass 0** (probe ends pass 0 at bit 228, our walk at 728),
i.e. the difference is in VQ codeword consumption, not in
classification symbol decode. Per-partition tracing narrowed it
further: after partition 0 the probe's class pair is `[3,2]` at bit
192 while ours is `[7,5]` at bit 249; book 34 decodes 8 codewords
in 52 bits in the probe but ~109 bits in ours. One Huffman
assignment rule was found and fixed (`pfx[L].discard(c)` when a
shorter codeword claims a slot previously registered as a prefix of
a longer code) but the divergence persists, so at least one more
assignment detail differs.

**Codeword-table comparison (follow-up):** the assigned Huffman
tables for book 34 and for the classbook 43 are **byte-identical**
between the Rust decoder and an independent Python re-implementation
of the probe's greedy rule (87 and 100 used entries respectively),
and a replay of the exact bit sequence (floor end 132, classword 63
at 140, book-34 entries [50,35,8,32,4,0,1,1] with lengths
[11,10,8,8,6,1,4,4] ending at 192, next classword 32 at 197) matches
the probe bit-for-bit. The remaining divergence therefore starts
later in pass 0 (partitions beyond the first classword groups), not
in the Huffman tables. This prefix is pinned as a regression test
(`real_vorbis_first_packet_prefix_is_bit_exact`).

**Root cause found and fixed:** per-partition traces showed the
cascade arrays matched the probe but every VQ book number was
exactly one lower (Rust class 6 = [33,34] vs probe [34,35]). Residue
book numbers are stored directly in the bitstream; I had applied the
floor-style stored+1 convention (`read(8) − 1`) to them. Removing
that −1 dropped divergent packets from **26/120 to 2/120** (both
long-block: pk1 leftover 27 bits, pk116 leftover 28). The test now
asserts `overrun <= 2` so a regression beyond the measured state
fails; the last two packets remain open.

**Systematic elimination for the last two:** the assigned Huffman
tables for **all 44 codebooks** were dumped from both
implementations and diffed — **byte-identical** (4,391 codewords
each). Combined with matching cascades, book arrays and the exact
packet prefix, the remaining divergence is not in the static setup
decode; it is in the per-packet walk of two long-block packets
(pk1 under-reads 20 bits, pk116 similar), most likely in how an
end-of-packet condition interacts with the nominal-EOF handling.
Both packets stay bounded (`overrun <= 2`) and documented.

**Resolved:** the real cause was the books array layout: I packed only
set cascade entries in pass order, so `books[class][0]` was misread as
the pass-0 book (e.g. class 3's actual book was for pass 2), while the
probe keeps 8 per-pass slots with unused = −1. Storing `books[i][pass]`
fixed it: the structural packet test now asserts **zero divergent
packets** (`overrun == 0`) across all sampled packets of both files,
with only zero padding left after the last codeword.

1 new test: 380 passing (core 341), 0 failed. Fidelity snapshot 28
appended (completeness 90.6%, verified fidelity 30.1%).

## End-to-end Vorbis PCM (P14, latest mini-goal)

`decode_vorbis_pcm()` now produces PCM from a real Ogg Vorbis
stream: floor packet decode → residue per submap bundle →
inverse coupling → floor×residue dot product → hybrid block
windows (`block_window`) → overlap-add → granule trimming.
Supporting pieces: `inverse_coupling` (square-polar → Cartesian,
in place, in reverse coupling order), `dot_product`,
`VorbisSynthesis::add_block_hybrid`.

Tests:
- `window_hybrid_complements_neighbour`: equal sizes reproduce
  `vorbis_window` exactly; for a long block beside a short one the
  squared windows sum to 1 in the overlap (Princen-Bradley); the
  long window plateaus at 1.
- `coupling_and_dot_product`: magnitude 1 at angle 0/π2 maps to
  (1,0)/(0,1); zero magnitude stays zero; dot product truncates.
- `real_vorbis_decodes_to_pcm_with_granule_length` on
  `menu_silence.ogg`: 2 channels, 44,100 Hz, decoded length equals
  the stream's final granule exactly (granule trimming oracle), all
  samples finite, and RMS < 1e-3 (the file is silence).

Honest limits: the coupling scale (M·cos A, M·sin A) and some
window details are *inferred* from the spec description, not yet
differentially verified against a reference decoder; amplitude
correctness is therefore not claimed. The granule-length oracle
validates the block/overlap/trim pipeline independently.
3 new tests: 384 passing (core 345), 0 failed.

## Vorbis reference differential (GStreamer) (latest mini-goal)

A reference decoder was located in the environment
(`gst-launch-1.0`: `oggdemux ! vorbisdec`), giving a real
differential for the Vorbis PCM path. New external test
(`real_vorbis_matches_gstreamer_reference`, opt-in via
`CRYOXIDE_VORBIS_REF`/`CRYOXIDE_VORBIS_RAW`):
- **Real bug found and fixed:** decoding a musical file panicked
  with an index out of bounds when a short block follows a long one
  (`block[i]` beyond the short block's length in the overlap-add emit
  loop). Now bounds-safe; mixed block-size alignment is documented as
  not yet verified.
- **Measured** on `rescue_boat_fast_2_start.ogg` (n=5833 per
  channel): max abs diff 0.1369, **correlation 0.368, gain 0.797**
  vs GStreamer. Low correlation confirms that mixed block-size
  overlap alignment and/or the inferred coupling scale are still
  wrong for musical content, even though the silence file matches
  exactly (granule length + RMS).
- **Quirk:** GStreamer emits granule+1 samples for `menu_silence`
  (14,465 vs the granule 14,464); we match the granule exactly.
The correlation is reported, not asserted, until the gap is
resolved (documented harness). `KNOWN_ISSUES` and the fidelity
evidence record the measured state.

**Mixed block-size alignment follow-up:** the open-source reference
decoder `lewton` (Apache-2.0, fetched read-only as documentation)
reveals that Vorbis centres the long window's slope on the block
(`left = (n − n0)/4`) and applies overlap-add inside the windowed
product over `[left_win_start, right_win_start)`. Re-implementing
that exactly measured **cos = −0.265** on the same musical file
(worse than the current 0.368) because the per-packet emitted range
changes and the concatenated timeline shifts. Both variants were
kept honest in the record; the code keeps the better-measured one
(0.368) with the gap documented. The remaining question is the exact
per-packet emitted-count/timeline rule, which the granule data can
arbitrate once the emitted counts are instrumented per packet.

**Coupling verified against the reference (real fix):** the reference
decoder's `inverse_couple(m, a)` is a sign-branching pairwise rule
(`m>0 ? (a>0 ? (m, m−a) : (m+a, m)) : (a>0 ? (m, m+a) : (m−a, m))`),
not the `M·cos A / M·sin A` polar form I had inferred. Implementing
it (plus spec 4.3.3 `no_residue` propagation across coupled pairs)
raised the GStreamer correlation from **0.368 to 0.722** with gain
0.797→**1.037**. The coupling unit test was updated to the
reference-identified rule. An overlap-offset variant
(lewton's `left_win_start`) measured 0.668 and was reverted; the
remaining alignment gap is documented (silence still matches
exactly).

**Alignment settled as far as measured:** a lag scan over the mono
mix (±256 samples) finds its best correlation at **lag −2
(cos 0.730)**, barely above lag 0 (0.722) — so the timeline is
essentially aligned and the residual error is **shape**, not
offset. The floor curve was then made spec-exact (step2 flags now
gate segment drawing instead of a `Y != 0` heuristic), a small
measured gain (0.7223; best lag 0.7300). The remaining shape error
is in the long-block window/IMDCT details, which stay documented
as unverified.

**Block-type attribution (decisive):** `VorbisPcm` now records per-packet
emitted ranges (`DecodedBlock`), and the reference differential
attributes correlation by block type:
- long block with long neighbours: **cos = 1.00000** (the IMDCT,
  overlap-add, coupling, floor and residue are exact),
- short blocks: cos ≈ 0.95–0.97,
- **long block with a short neighbour (hybrid window): cos ≈ 0.47**.
The hybrid window slope placement was then corrected (slopes centred at
`(n−n0)/4` and `(3n−n0)/4` per the spec/reference), lifting the hybrid
region from 0.375 to 0.465 and the file overall from 0.722 to 0.782.
Trying to move the overlap-add start to the slope origin measured
worse (0.247) and was reverted.

**Hybrid overlap rule resolved (full reference read):** the reference
emits `[left_win_start, right_win_start)`, stores the **raw**
(unwindowed) `[right_win_start, right_win_end)` half, and during
overlap-add multiplies that raw half by the **descending** slope while
multiplying the current block by the ascending one. Implementing this
exactly made the waveform match the GStreamer reference perfectly:
**lag scan finds a constant 128-sample stream-start offset with
cos = 1.00000**, aligned gain **1.0000**, and per-block-type
attribution at that offset gives **cos = 1.00000 for short, long/long
and hybrid blocks alike**. Vorbis PCM decode is therefore verified
against a reference decoder up to a documented constant start offset
(the reference also emits granule+1 samples). The audio fidelity item
moves tested → verified.

1 new test: 385 passing (core 346), 0 failed.

## Ash shadow mapping (P13, latest mini-goal)

The ash pipeline now has a real shadow-mapping pass:
- a depth-only light render pass into a 512² D32 shadow map
  (`DEPTH_STENCIL_READ_ONLY_OPTIMAL` at the end), drawn with a
  vertex-only pipeline (`vs_light`, dynamic viewport, depth bias) over
  the same geometry;
- comparison-sampled shadows in the terrain fragment shader
  (`texture_depth_2d` + `sampler_comparison`, `LESS_OR_EQUAL`, a
  0.002 depth bias and an explicit frustum-range test);
- a 128-byte uniform block (`mvp` + `light_mvp`) shared by both passes.
The readback test draws the terrain in the main pass and terrain +
occluder quad in the light pass, then asserts that ≥20 terrain pixels
darken to <85% of their unshadowed brightness while >1000 stay
unchanged.

Debug path worth recording: an env-gated shadow-map readback
(`CRYOXIDE_SHADOW_DEBUG`) showed the map was entirely the clear value,
which exposed the root cause: the light descriptor set had been bound
with `offset=64, range=64`, but the shader's uniform block is the full
128-byte struct, so `light_mvp` read out of range (undefined). Binding
the whole block fixed it (map min depth 0.9564, ~40k written texels,
203 shadowed pixels).

1 new test: 386 passing (vk 8), 0 failed. Fidelity snapshot 40
appended (completeness 90.6%, verified fidelity 30.9%).

## Light pass inside the Presenter (P13, latest mini-goal)

The continuous `Presenter` now runs the shadow light pass itself
every frame (previously its shadow map stayed cleared): the shadow
render pass and framebuffer, vertex-only light pipeline, its
pipeline layout/descriptor set, and the per-frame light draw +
depth-write→shader-read barrier are recorded before the main pass.
`draw()` now takes both matrices (`mvp`, `light_mvp`) and the
128-byte uniform block carries both; `create_shadow_render_pass` is
shared between the offscreen renderer and the presenter.

App: `ash_window_frame` builds the sun orthographic light matrix
(sun direction (0.4, 0.8, 0.45), 6 km half-extent over the island,
near 1 / far 20,000) and passes it with the player camera MVP.
Measured smoke log: `ash presented frame 1..3 (1280x720)` with the
light pass executing each frame, clean timeout exit.

Still open (documented): posed characters, vehicles and enemies are
still presented by Bevy PBR, and the loading screen is not built yet.

No test-count change (presenter test extended): 386 passing, 0
failed. Fidelity snapshot 41 appended.

## Dynamic 3D content through the ash Presenter (P13, latest mini-goal)

`Presenter` gained a per-frame dynamic geometry stream
(`set_dynamic_geometry`, its own vertex/index buffers grown on
demand, drawn after the static world in BOTH the light and main
passes). The app's `ash_dynamic_content` system rebuilds it every
Update from authoritative state:
- live AI agents and vehicles from the sim as transformed boxes,
- the posed Harry and chicken meshes (`posed_positions` at the
  current clip tick, offsets matching their Bevy transforms).
Measured smoke log: `ash dynamic content 3411 vertices, 15852
indices` per frame, which decomposes exactly as Harry 2,359 +
chicken 1,028 + 2 enemy boxes (16) + vehicle box (8) = 3,411.
Unit test: empty sim yields empty geometry; one agent + one vehicle
yields exactly 16 vertices / 72 indices with in-range indices and
finite positions.

Bevy PBR still presents its own scene alongside (documented
transition); the ash path now carries the world, shadows and the
dynamic content. The P4 loading screen remains unbuilt.

1 new test: 387 passing (app 22), 0 failed. Fidelity snapshot 42
appended.

## Bevy 3D duplicates retired for terrain/brushes/props (P13, latest mini-goal)

The Bevy-presented duplicates of content the ash Presenter already
draws were removed: the terrain mesh spawn (the sim terrain surface
stays authoritative), the brush visual meshes (their sim colliders
remain), and the mission-prop meshes (archetype resolution and the
objective FlowGraph remain). The now-unused app `terrain_mesh_step`
was deleted; the build is warning-free.

Measured smoke log still shows the full world loading and the ash
path presenting it: FULL island terrain, 103 brushes with colliders,
400 mission props resolved, ash terrain probe 7,422/9,216 pixels,
ash presented frames, clean timeout exit. Characters, enemies, the
vehicle, pool/vegetation/pickups and the HUD/menu UI are still drawn
by Bevy (documented remainder of the PBR retirement).

No test-count change: 387 passing, 0 failed. Fidelity snapshot 43
appended.

## More Bevy 3D content retired into the ash stream (P13, latest mini-goal)

The ash dynamic geometry now also carries live **pickups**
(health = green boxes), **vegetation** (bush box scaled by
remaining health; tree = trunk + canopy boxes) and **rigid
bodies** (demo ball/projectiles as boxes), all rebuilt each frame
from authoritative sim state. The corresponding Bevy visual
spawns were removed (vegetation meshes; demo ball mesh), keeping
their sim objects.

Measured composition in the smoke log: `ash dynamic content 3451
vertices, 16032 indices` = the previous 3,411 (Harry 2,359 +
chicken 1,028 + 2 enemy boxes + vehicle) + pickup 8 + bush 8 +
rigid body 8 + tree trunk/canopy 16 = 3,451 exactly. The unit test
extends the earlier one to assert the exact vertex/index totals
for agent + vehicle + pickup + vegetation + body with in-range
indices and finite positions.

No test-count change: 387 passing, 0 failed. Fidelity snapshot 44
appended.

## Demo boxes, ground underlay and character meshes retired (P13, latest mini-goal)

Further Bevy 3D duplicates removed: the demo level-box meshes (their
cuboids are now part of the ash static world geometry, with the sim
colliders untouched), the ground underlay plane, and the Harry/chicken
mesh entities (the ash dynamic stream draws their posed positions).
`build_world_geometry` now takes the level data and appends one
8-vertex/36-index cuboid per level box with its authored color.

Measured: the ash presenter log reports **294,021 static vertices**
(293,973 before + 8 × 6 demo boxes) and 3,451 dynamic vertices; the
world-geometry test asserts the exact totals
(`257² + 8·nbox` vertices, `256²·6 + 36·nbox` indices). Build is
warning-free.

Remaining Bevy 3D content (documented): enemy follower meshes,
vehicle follower, and the translucent pool water plane (needs alpha
blending in the ash pipeline), plus the HUD/menu UI (2D, stays in
Bevy).

No test-count change: 387 passing, 0 failed.

## Enemy/vehicle followers and water plane retired (P13, latest mini-goal)

The last Bevy-drawn 3D content besides the player's own body is now
presented by ash: enemy and vehicle follower meshes were removed
(along with their marker components and the now-unused procedural
animation state), and the swim-pool water is drawn as an opaque
volume placeholder from `sim.waters()` (alpha blending in the ash
pipeline is the documented next step for real translucency).

Measured: `ash dynamic content 3459 vertices, 16068 indices` =
previous 3,451 + the water box (8 vertices / 36 indices). The
dynamic-geometry unit test now asserts the exact totals with the
water region included. Build is warning-free.

Remaining Bevy 3D content: only the player's own body capsule (a
first-person view never sees it fully) and the 2D HUD/menu UI,
which is intended to stay in Bevy under ADR-0.

No test-count change: 387 passing, 0 failed.

## Staged-startup loading screen (P4, latest mini-goal)

The blocking asset setup is now split into per-frame stages:
`LoadState { stage, total, done }` with `run_load_stage` executing
ONE stage per Update while a **LOADING overlay** is displayed:
stage 0 registers brush colliders (`load_brush_colliders`, extracted
from setup), stage 1 resolves mission props and the objective
FlowGraph, stage 2 loads posed Harry, stage 3 the chicken. The start
menu is gated (`Enter` ignored) until `done`, and the menu text shows
`LOADING world... (k/4)`.

Measured smoke log: the staged lines appear in order
(`spawned 103 brushes ...`, `resolved 400 mission props (129 distinct
models)`, `mission flow: Objective: ...`), the world still loads fully
and the app exits cleanly on timeout. Unit test pins the stage
progression (0/4 → 3/4 → done → empty text, idempotent past the end).

1 new test: 388 passing (app 23), 0 failed. Fidelity snapshot 47
appended.

## Vorbis playback integrated in the app audio (P14, latest mini-goal)

The verified Vorbis decoder now drives real audio playback:
- `decode_vorbis_pcm_limited(data, max_packets)` decodes a bounded
  number of audio packets (the IMDCT cosine tables are cached per
  block size so debug playback is fast); the bounded output is
  oracle-tested as an exact **prefix** of the full decode, with one
  block record per audio packet.
- The app defines `VorbisPcmAudio` (Bevy asset: interleaved f32 PCM,
  channels, rate), `VorbisPcmSource` (rodio `Source`) and a
  `Decodable` impl, registered with `add_audio_source`.
- In setup it extracts `Music/levels/rescue/rescue_boat_fast_2_start
  .ogg` from Music.pak, decodes 12 packets with the core decoder and
  spawns an `AudioPlayer::<VorbisPcmAudio>` with looping at 20%
  volume. Measured smoke log: `Vorbis music playback: 5568 frames,
  2 ch @ 44100 Hz`.

Audibility is unverified in this headless environment (no output
device), same as the existing cue playback.

2 new tests: 390 passing (app 24, core 347), 0 failed. Fidelity
snapshot 48 appended (completeness 90.7%, verified fidelity 30.2%).

## Alpha blending + full-track Vorbis playback (latest run)

- The ash pipeline now enables alpha blending with per-vertex alpha
  (water plane and other translucent geometry go through the same
  draw path). `cryoxide_vk` test
  `render::tests::alpha_blending_mixes_with_background` renders a
  blended quad over a known background offscreen, reads the pixels
  back and checks the mix, so blending is verified by output rather
  than by configuration inspection.
- The app decodes the full music track on a background thread and
  plays it through the custom Bevy `Decodable` source. Measured smoke
  log: `Vorbis full-track decode ready: 5833 frames, 2 ch @
  44100 Hz`, then `music playback started (full track)`.
- Audibility remains unverified (no output device in this
  environment), as documented in `KNOWN_ISSUES.md`. The constant
  128-sample stream-start offset was later resolved (see the Vorbis
  priming section below).

2 new tests: 392 passing (app 25, bevy 3, core 347, vk 9,
integration 8), 0 failed. Fidelity snapshot appended for this work
(49th entry after de-duplicating repeated appends; completeness
90.7%, verified fidelity 30.2%).

## Depth-write-off transparent pass (latest run)

- **Analysis.** The ash presenter previously used one alpha-blended
  pipeline with depth writes enabled for every draw. Translucent
  geometry (water) therefore wrote depth, so a translucent surface
  could reject later geometry behind it instead of blending over it.
  The decompiled CryRenderD3D10 CVar table registers
  `r_UseAlphaBlend` with default 1
  (`analysis/decompilation/CryRender-device-targeted.c`), confirming
  the reference engine treats alpha-blended objects as a separate,
  enabled-by-default path.
- **Interface.** `create_grid_pipeline_dynamic_transparent` builds the
  same vertex/fragment state as the main pipeline with
  `depth_write_enable(false)` (depth test stays `LESS_OR_EQUAL`,
  blending stays SRC_ALPHA/ONE_MINUS_SRC_ALPHA).
  `Presenter::set_transparent_geometry` uploads to its own dynamic
  buffers; the presenter draws them last, after all opaque static and
  dynamic geometry, and excludes them from the shadow pass. Water
  volumes are routed there with alpha 0.45 by
  `build_transparent_geometry` in the app.
- **Tests.** `render::tests::transparent_pass_does_not_write_depth`
  renders two overlapping translucent quads (near first, far second)
  through the depth-writing and depth-write-off pipelines. The far
  quad's green contribution is present only in the latter
  (`transparent=[36, ...]` vs `written=[36, 71, 0]` before the draw
  order was corrected), a genuine output differential rather than a
  configuration assertion. The app test checks the water volume lands
  in the transparent stream with `0 < alpha < 1` and valid indices.
- **Smoke.** The full-island app ran under `timeout 60` (exit 124, still
  running): `loaded FULL island terrain 4096x4096`, `spawned 103
  brushes`, `ash presenter created (1280x720, 294021 vertices,
  988860 indices)`, `ash presented frame 3 (1280x720)`, no errors or
  panics.

1 new test: 393 passing (app 25, bevy 3, core 347, vk 10,
integration 8), 0 failed. Fidelity snapshot appended (50th entry;
completeness 90.7%, verified fidelity 30.2%).

## Decompilation-driven parity: alpha-path selection (latest run)

- **Evidence.** `r_UseAlphaBlend` (`DAT_382e9954`, default 1) was
  cross-referenced in the saved Ghidra project for
  `CryRenderD3D10.dll`; three references exist: its CVar
  registration (`FUN_3810bd00`) and two consumers,
  `FUN_380a6d20` (batch submission, 503 bytes) and `FUN_380aa200`
  (9440 bytes). In `FUN_380a6d20` the alpha-blended helper
  `FUN_380a4dd0` is selected only when the sorted submission flag is
  set, the batch callback is the default `FUN_3802d6d0`, and
  `(pass != 6 || r_UseAlphaBlend != 0)`; otherwise the plain helper
  `FUN_380a4d00` runs.
- **Reconstruction.** `analysis/reconstruction/alpha_path.c`
  reproduces exactly that condition (with the C variable mapping
  documented in the file). It is compiled and run
  (`gcc -O0 -Wall -Wextra`) to emit a 32-row truth table over
  pass ∈ {0,5,6,7} × r_UseAlphaBlend × callback × sorted.
- **Rewrite + parity.** `cryoxide_core::render_state::alpha_path_selected`
  ports the logic to Rust; `matches_reconstructed_c_truth_table` pins
  all 32 C-oracle rows, and `r_use_alpha_blend_only_matters_for_pass_6`
  checks the gating property. Function record
  `func_cryrender_alpha_path_select` was added to
  `analysis/functions.json` as `differential_passed` with
  decompiled/differential/boundary evidence.
- **Unresolved (recorded, not guessed).** The D3D10 blend/depth
  descriptor words themselves were not recovered: blend-state creation
  is a COM vtable call, and the candidate call sites could not be tied
  to a descriptor table within this pass. C↔Rust parity is against the
  reconstruction, not the shipped engine.

2 new tests: 395 passing (app 25, bevy 3, core 349, vk 10,
integration 8), 0 failed.

## Vorbis stream-start priming resolved (latest run)

- **Symptom.** The GStreamer differential (`real_vorbis_matches_gstreamer_reference`,
  opt-in via `CRYOXIDE_VORBIS_REF`/`CRYOXIDE_VORBIS_RAW` on
  `/tmp/opencode/rescue2.ogg` + its F32 reference) measured a best lag
  of **-128** at cos 1.00000: our output led the reference by exactly
  one half-window (the stream's first block is short, bs0 = 256).
- **Cause.** The first audio packet emits its left half-window
  (`[0, n/2)`), which precedes the stream's first output sample (the
  block centre). Reference decoders discard it as priming; our driver
  emitted it, so every sample was shifted and the tail was truncated.
- **Fix.** `decode_vorbis_pcm_limited` skips `n/2` samples of the first
  packet's segment (all channels, block record length adjusted). The
  overlap-add itself is unchanged.
- **Measured after the fix.** Same differential: `lag 0`,
  `cos = 1.00000`, `gain = 1.0000`, `max_diff = 1.4e-7` (was
  `0.16303924` before alignment / 128-sample shift). The test now
  asserts `lag == 0` instead of `|lag| <= 128`.
- **Regression without the external oracle.**
  `real_vorbis_decodes_to_pcm_with_granule_length` additionally asserts
  that the first block starts at 0 and that a first short block emits
  zero samples, so the priming cannot silently return.

No new test functions (one existing differential strengthened):
395 passing, 0 failed.

## Player primary fire + recording v16 (latest run)

- **Interface.** `InputFrame` gained `fire` (edge-triggered) and
  `aim` (world-space direction, zero = fallback). `Simulation::step`
  fires a hitscan from `player.position + EYE_HEIGHT` along `aim`
  (falling back to horizontal velocity) with `WEAPON_RANGE` /
  `WEAPON_DAMAGE`, reusing `fire_hitscan_damage` (shooter excluded,
  `Damaged`/`Died` events). The app binds left mouse only when the
  cursor is already grabbed and aims along the camera target
  yaw/pitch.
- **Persistence.** The per-tick input record in the `FPSR` recording
  now serializes `fire` + `aim`. The recording wrapper version was
  decoupled from the snapshot version and bumped to v16
  (`RECORDING_VERSION`); `FPS1` snapshots stay v15. The committed
  fixture was regenerated with
  `cryoxide_tools scenario --config config/engine.cfg --entities 6
  --ticks 300`: final fingerprint `0x3f44345cbafa674d` is unchanged,
  and `cryoxide_tools replay --recording analysis/fixtures/sample.recording.bin`
  prints `REPLAY PASS`.
- **Tests.** `player_fire_input_damages_entity_in_front` (target loses
  health, shooter untouched) and `player_fire_respects_aim_and_fire_flag`
  (no fire flag = no effect, wrong aim misses, correct aim hits). The
  app test pins `fire`/`aim` mapping through `build_input_frame`.
- **Smoke.** Full-island app under `timeout 60` (exit 124, still
  running): terrain 4096x4096, 103 brushes, ash presenter created, no
  errors or panics.

2 new tests: 397 passing (app 25, bevy 3, core 351, vk 10,
integration 8), 0 failed.

## Decompilation-driven parity: mode-descriptor adoption (latest run)

- **Evidence.** The saved Ghidra project for `CryRenderD3D10.dll` now
  contains the display-mode family: `FUN_381c86c0` (adopt requested
  descriptor fields under a flags word), `FUN_381c84f0` (probe the
  current desktop mode), `FUN_381c6650` (mode match test),
  `FUN_381c8f80` (pick the best matching mode), `FUN_381c1370` /
  `FUN_381c01f0` / `FUN_381c02e0` (device/output readiness gates) and
  `FUN_381c91d0` (the mode-switch wrapper). Decompiled C is in
  `/tmp/opencode/decompiled/modesel-decompiled.c` and
  `modehelpers-decompiled.c`; the addresses are also recorded in
  `analysis/decompilation/`.
- **Reconstruction.** `analysis/reconstruction/adopt_mode_desc.c`
  reproduces `FUN_381c86c0` with explicit `Display`/`Flags` structs.
  `FUN_381c84f0`'s probe is modeled as `DisplayMode` inputs (only
  width, height and interval are read). It prints three explicit
  vectors and a 2000-case xorshift64/FNV-1a digest.
- **Rewrite + parity.** `cryoxide_core::swapchain::adopt_mode_desc`
  ports the logic to Rust. `adopt_mode_desc_matches_reconstructed_c`
  pins the three C vectors and
  `adopt_mode_desc_random_digest_matches_c` replays the same 2000
  cases, matching the C digest `0x23ea7c7480540b42` exactly.
  Function record `func_cryrender_adopt_mode_desc` was added to
  `analysis/functions.json` as `differential_passed`.
- **Unresolved (recorded, not guessed).** Parity is against the
  reconstruction, not the shipped engine; the desktop-mode probe
  itself is not executed. `FUN_381c6650`'s aspect-ratio tolerance and
  the scoring loop in `FUN_381c6860` remain to be ported.

2 new tests: 399 passing (app 25, bevy 3, core 353, vk 10,
integration 8), 0 failed.

## Decompilation-driven parity: mode match + scoring (latest run)

- **Evidence.** `FUN_381c6650` (match test) and `FUN_381c6860`
  (scoring) were decompiled from the saved Ghidra project on
  `CryRenderD3D10.dll` (`/tmp/opencode/decompiled/modehelpers-decompiled.c`).
  Their float constants were read from the DLL's `.rdata` by mapping
  the PE sections: fabs mask `0x7fffffff`, refresh tolerance `0.1`,
  bonuses `1000/100/10/1`, format base `0.9`, per-bit penalty `0.2`.
- **Reconstruction.** `analysis/reconstruction/mode_match_score.c`
  reproduces both helpers over plain entry lists (the DXGI traversal
  is abstracted away) and prints one explicit case plus 2000 random
  cases digested with FNV-1a (`gcc -O0 -Wall -Wextra`, no warnings).
- **Rewrite + parity.** `cryoxide_core::swapchain::mode_matches` and
  `mode_score` port the logic with the original single-precision
  operation order. The Rust tests replay the same xorshift cases and
  match the C digests exactly: match `0x7eb9664a972c5144`, score
  `0xf157ab2ec2b801f3`; the explicit case's score bits
  `0x4039999a` (2.9f) also match. Function records
  `func_cryrender_mode_matches` / `func_cryrender_mode_score` were
  added to `analysis/functions.json`.
- **Unresolved (recorded, not guessed).** Parity is against the
  reconstruction, not the shipped engine; adapter/output traversal is
  not executed. `FUN_381c8f80`'s selection loop over adapters remains.

2 new tests: 401 passing (app 25, bevy 3, core 355, vk 10,
integration 8), 0 failed.

## Decompilation-driven parity: best-mode selection (latest run)

- **Evidence.** `FUN_381c8f80` was decompiled from the saved Ghidra
  project on `CryRenderD3D10.dll`. It walks adapters and their mode
  lists, keeps modes passing `FUN_381c6650`, scores them with
  `FUN_381c6860` against the adopted descriptor, and keeps the strictly
  highest score. The initial best score is the `.rdata` constant
  `0xbf800000` (-1.0f), recovered by PE-section mapping, so ties keep
  the first candidate. A `FUN_381c84f0` display probe is called but its
  result is not read by either helper (modeled away, documented).
- **Reconstruction + parity.** `analysis/reconstruction/mode_match_score.c`
  now includes the selection loop and hashes, per case, every
  candidate's match bit and score bits plus the selected words (or the
  0xffffffff sentinel) and the found flag, over 500 random cases.
  `cryoxide_core::swapchain::select_best_mode` is the Rust port; the
  existing digest test continues the same RNG stream and asserts the
  C digest `0x1e76cacb63ae2a9b` exactly (the earlier match/score digests
  are unchanged). Function record `func_cryrender_select_best_mode`
  added to `analysis/functions.json`.
- **Unresolved (recorded, not guessed).** Parity is against the
  reconstruction. The post-selection `FUN_381c8890` mode-struct fill is
  not ported (only the selected words are returned) and adapter
  enumeration is modeled, not executed.

No new test functions (the oracle test was extended): 401 passing
(app 25, bevy 3, core 355, vk 10, integration 8), 0 failed.

## Decompilation-driven parity: post-selection fill (latest run)

- **Evidence.** `FUN_381c8890` (fill) and `FUN_381c6de0` (closest-mode
  pick) were decompiled from the saved Ghidra project on
  `CryRenderD3D10.dll` (`/tmp/opencode/decompiled/modehelpers-decompiled.c`,
  `modefill-decompiled.c`). The initial best refresh-difference constant
  was read from `.rdata` by PE-section mapping: `DAT_3824e344 =
  100000.0f` (plus the already-recovered fabs mask and 0.1 tolerance).
- **Reconstruction.** `analysis/reconstruction/fill_mode_desc.c`
  models the DXGI/CryEngine objects as plain inputs (mode words, mode
  list, format list, requested descriptor, flags, desktop size, window
  handles) and prints an FNV-1a digest over 500 random cases
  (`gcc -O0 -Wall -Wextra`, no warnings): `fill digest: 9b1851699908d2c7`.
- **Rewrite + parity.** `cryoxide_core::swapchain::fill_mode_desc` (plus
  `ModeObject`, `ModeFillInputs`, `resolve_closest`) ports the logic,
  preserving the reference's wrapping sign-mask arithmetic and float
  order. The Rust test replays the identical RNG stream and matches the
  C digest exactly. Function records `func_cryrender_fill_mode_desc`
  and `func_cryrender_resolve_closest_mode` were added to
  `analysis/functions.json`.
- **Quirk handling (corrected profile).** The reference copies
  uninitialized stack words in `FUN_381c6de0`'s fallback and reads
  `local_88` when the 0x3c flag is neither 1 nor 2. The port never
  reproduces UB: unmodeled words stay 0 and `local_88` is always seeded
  from the requested refresh. This is documented in the oracle file.
- **Unresolved (recorded, not guessed).** Parity is against the
  reconstruction; window handles are supplied as inputs, and the
  `FUN_381c91d0` wrapper is still not ported.

1 new test: 402 passing (app 25, bevy 3, core 356, vk 10,
integration 8), 0 failed.

## Body ↔ character collision (latest run)

- **Interface.** `physics::resolve_sphere_aabb(body, aabb)` resolves a
  sphere body against a static AABB: it clamps the body centre to the
  box, pushes out along the contact normal (nearest face when the
  centre is inside), then reflects velocity with the body's
  restitution and friction (reusing the existing contact routine).
  `Simulation::step` applies it to every remaining body against each
  alive entity's feet-AABB after the backend step and the
  damaging-projectile impact check, excluding the body's owner, and
  emits `EventKind::Contact { other: Some(entity), penetration }`.
- **Rationale.** Characters are kinematic, so bodies bounce off them
  instead of moving them; this replaces the documented "inert bodies
  pass through characters" approximation. No authoritative state was
  added (entity and body state already snapshot), so no version bump.
- **Tests.** Physics: `sphere_contacts_character_aabb_from_outside`
  (exact 0.1 penetration, pushed to the face + radius, restitution
  reflection), `sphere_inside_character_aabb_exits_nearest_face`, and
  `sphere_far_from_character_aabb_has_no_contact`. Sim:
  `inert_body_bounces_off_character` (body ends outside the character,
  velocity reversed, `Contact` event names the entity). The existing
  `FPSR` fixture replay and fingerprint are unchanged.

4 new tests: 406 passing (app 25, bevy 3, core 360, vk 10,
integration 8), 0 failed.

## FlowGraph entity world (latest run)

- **Interface.** `flow::EntityWorld` holds `FlowEntity { id, name,
  position }` and resolves a reference string by numeric id first, then
  exact name. `FlowGraphRuntime::set_entity_world` installs it;
  `Entity:EntityId` emits the resolved numeric id and
  `Entity:EntityPos` emits the resolved position as `x,y,z` (source
  CryEngine space). Unknown references and an empty world pass the raw
  value through unchanged (previous behavior).
- **App wiring.** `load_mission_flow` parses the same mission XML it
  already opens and installs every entity carrying an `EntityId`
  (measured 3653 installed; 4 of the 3657 id-bearing entities are
  parented with no `Pos` and are skipped until parent transforms are
  resolved); the runtime logs the count at startup.
- **Tests.** Core `entity_world_resolves_references_and_positions`:
  empty world passes raw values; after install, name → id,
  name → position, raw `10,20,30` fallback and numeric id → id. The app
  test `mission_flow_executes_and_drives_objective_text` now also
  asserts the loaded world has >3000 entities from real assets.
- **Discovered, not yet implemented (recorded).** Real
  `entity:AreaTrigger` nodes carry `EntityGUID_64` and
  `Inputs entityId="0"`; the area geometry and enter/leave conditions
  are not wired, so the trigger stays a behavioral model.

1 new test: 407 passing (app 25, bevy 3, core 361, vk 10,
integration 8), 0 failed.

## .mtl materials and per-material ash draws (latest run)

- **Evidence.** The island brushes were censused through the real CGF
  parser: all 103 use one material, `editor/objects/grid`
  (`cryoxide: brush materials: 1 distinct editor/objects/grid`). The
  legacy material resolves to
  `Editor/Objects/grid.mtl` (conventional-case path search; the original
  ran on case-insensitive Windows paths), whose Diffuse map is
  `textures/defaults/defaultnouvs.dds` (present in `Textures.pak` as
  `Textures/Defaults/defaultnoUVs.dds`).
- **Implementation.** `Presenter` now owns one `Texture` (image, memory,
  view, sampler), descriptor pool and descriptor set per material, plus
  a list of `(first index, count, material)` ranges. `set_geometry_ranges`
  validates every range against the uploaded index count and the
  texture count; the draw loop binds the range's descriptor set.
  `new_with_textures` takes any number of RGBA textures (empty = the
  procedural checker). The app loads terrain grass + the brush `.mtl`
  diffuse map, groups the static world into 3 ranges and uploads them.
- **Tests.** `per_material_ranges_bind_their_own_texture` draws two
  overlapping quads as two ranges with different 1x1 material textures
  and reads the pixels back: the centre takes the second material
  (red-dominant vs green-dominant between runs) while the edge keeps
  the checker texture. The X11 presenter test exercises range validation
  (in-bounds accepted; overflow and unknown material rejected). The app
  test asserts the real material resolves to 2 textures and a brush
  range exists.
- **Smoke.** `world materials: 2 textures (terrain 0, brush 1)`,
  `brush materials: 1 distinct editor/objects/grid`,
  `ash presenter created (1280x720, 294021 vertices, 988860 indices,
  3 material ranges)`, exit 124, no errors.
- **Limits (recorded).** Only diffuse maps are applied (no specular,
  bump, opacity or shader parameters), ranges are not depth-sorted, and
  the single real brush material means per-brush variety is untested.

1 new test: 408 passing (app 25, bevy 3, core 361, vk 11,
integration 8), 0 failed.

## Runtime pivot slice: single presenter, console, fidelity v2 (latest run)

- **Static vertex serialization (fixed defect).** The ash static upload
  serialized only `pos+color` (24 B/vertex) while the pipeline consumes a
  40-byte stride (`pos@0, color@12, normal@24, alpha@36`), corrupting
  normals/alpha for every static vertex and the shadow pass. It now uses
  `render::vertex_bytes`. Regressions: `vertex_bytes_serializes_the_40_byte_stride`
  pins the layout, and the X11 presenter test asserts
  `uploaded_vertex_bytes() == vertex_count * 40`.
- **Single presenter.** The leftover Bevy 3D path was retired: player
  capsule, directional/ambient lights, the dead level-box
  `StandardMaterial`, and the never-spawned `BoxMesh`/`BushMesh`/
  `BallMesh`/`PlayerMesh` markers and their systems are gone; the Bevy
  camera is now `Camera2d` for UI (with the spatial listener). Smoke:
  window runs, ash presenter draws the full island.
- **Shadow frustum.** The directional light ortho spanned the whole 8 km
  island (6000 half-extent, ~23 m/texel at 512²). `shadow_light_mvp`
  now centres a 120 m half-extent volume on the camera (~0.47 m/texel);
  `shadow_frustum_is_camera_relative_and_tight` verifies the texel size
  and that the camera maps to the volume centre.
- **Frustum culling (ash).** `render::aabb_visible` extracts the six clip
  planes from the MVP and conservatively rejects AABBs (`aabb_frustum_test_is_conservative`,
  `..._keeps_partially_visible_boxes`). The presenter takes
  `DrawRange { first, count, material, aabb }`, draws per range and
  counts culled ones; the app emits one AABB range per placed brush. The
  presenter differential asserts `(ranges_drawn, ranges_culled) == (1, 1)`.
- **Developer console (M1).** `` ` `` toggles an overlay; text/backspace/
  enter/escape are captured, commands are applied to settings/menu/exit,
  and player input is suppressed while it is open.
  `console_parses_commands_and_edits_buffer` covers parsing, buffer
  editing, history and the bounded log.
- **Fidelity criteria v2.** `tools/fidelity.py` now assigns each item an
  evidence class and reports `independent_pct` separately from the
  verified-level percentage. Measured overall: completeness 90.7%,
  verified-level 30.1%, **independent 8.8%**. Snapshots carry
  `criteria_version` (v1 history is not comparable on the new metric).

5 new tests: 413 passing (app 27, bevy 3, core 361, vk 14,
integration 8), 0 failed.

## Renderer pivot: Bevy/wgpu primary, ash archived (latest run)

- **Change.** The world is now presented by Bevy's renderer (wgpu on
  Vulkan): `setup` spawns terrain+demo boxes, brushes and mission props
  as `Mesh3d` entities with `StandardMaterial` (decoded DDS diffuse
  textures, vertex colors, per-vertex UVs from CGF streams), a dynamic
  mesh refreshed per frame from sim state, a translucent water mesh, a
  Bevy directional light with shadows + ambient, and a `Camera3d` whose
  FOV follows the camera rig. `cryoxide_vk` moved to
  `archive/cryoxide_vk`, removed from the workspace and from the app's
  dependencies; its tests no longer run in the workspace suite.
- **Evidence.** `cargo test --workspace` exit 0: **400 passing, 0
  failed** (app 28, bevy 3, core 361, integration 8), 0 build warnings.
  App builder tests assert terrain/brush/prop/dynamic/water vertex and
  index counts, parallel attribute streams and Bevy mesh conversion
  (`Mesh::ATTRIBUTE_POSITION`/`COLOR`/`UV_0` lengths). Smoke run under
  `timeout 45` (exit 124, still running): `world meshes: terrain 66097
  verts, brushes 2472 verts, props 225452 verts (504 ranges)`, mission
  flow/objective and Vorbis lines present, no errors or panics.
- **Net test count.** 413 → 400 is exactly the archived ash suite (14
  tests) minus the new Bevy-side tests (world_mesh 2 + dynamic conversion
  assertions); no core/sim tests were removed.

## Save/load and exact-value physics fixes (latest run)

- **Save/load (M1/M10).** The pause menu gains F5 save / F9 load and the
  console gains `save`/`load`, both backed by the existing `FPS1`
  snapshot format at `config/save.snapshot.bin`. `save_load_roundtrip_and_tamper_rejection`
  verifies: save at tick T, mutate live state, load restores the exact
  pre-save fingerprint and entity position; a bit-flipped file is
  rejected with state untouched; a missing file is a typed error.
- **Body–body swept-TOI asymmetry (fixed defect).** Tightening the
  beyond-cap pebble test to its analytic stop (`x = 5 − (0.1+0.15) =
  4.75`) exposed a real bug: the pebble stopped at 4.6875. Root cause:
  bodies are integrated Gauss-Seidel style, so the *target* body —
  processed second — detected the TOI hit, applied the impulse, but
  only the processing body advanced to the contact point, freezing the
  approaching body one substep short. The Body-hit branch now advances
  the partner by its velocity × t as well. The exact assertion
  (4.75 ± 0.02, |v| < 0.01) passes; the previously loose bounds in the
  elastic-swap, free-spin (discrete `2·atan(ωdt/2)` law), rolling-spin
  (−20/7), angular-damping, thin-wall CCD and swept-wall tests were
  tightened to their closed-form values, and a multi-substep ballistic
  closed form (`y = 9.5125` at `substeps=4`) was added. These are
  analytic oracles independent of the implementation's own outputs.

2 new/changed batches: 402 passing (app 29, bevy 3, core 362,
integration 8), 0 failed.

## Exact closed-form camera/controller oracles (latest run)

Analytic expectations derived independently of the implementation
(no self-oracle comparisons):

- **Camera smoothing** — `smoothing_matches_exponential_closed_form`:
  yaw/pitch compared tick-by-tick (120 ticks) against
  `T + (y0−T)·e^{−n·dt/τ}` recomputed in the test.
- **Bob/FOV recurrence** — `bob_strength_and_fov_match_recurrence`:
  `s_n` follows `s += (target−s)·(1−e^{−dt/τ})` including the airborne
  decay branch, compared to 1e-6.
- **Shake stream** — `shake_stream_matches_independent_splitmix64`:
  SplitMix64 reimplemented in the test from the published constants
  (top-24-bits unit, `range[-1,1)`) reproduces both the immediate
  `add_trauma` sample and the post-decay resample exactly.
- **Gravity+friction** — `gravity_friction_trajectory_matches_closed_form`:
  30 ticks against `v_n = f(v−g·dt)` and its geometric closed form
  (terminal −49 m/s at f=0.98, dt=0.1), plus a horizontal coast-down
  check — friction previously had no movement test at all.
- **Jump ballistics** — `jump_ballistics_match_closed_form`: apex
  exactly 1.0 m, per-tick `v = 5−k`, landing (grounded, vy clamped)
  exactly at tick 9.
- **Water** — `water_recurrence_matches_closed_form`: 20 submerged
  ticks against `v = 0.92·(v − g·0.15·dt)` (fixed point −1.725 m/s at
  these parameters, clamp unreachable), plus the swim-up tick
  (`v.y = 2.5`) and the following recurrence step.

All six pass on first run except the jump landing tick, whose oracle
was corrected for the ground clamp (vy=0 on touchdown).

6 new tests: 408 passing (app 29, bevy 3, core 368, integration 8),
0 failed.

## .mtl material parameters and AreaTrigger GUID linkage (latest run)

- **Material parameters (M2).** `MaterialParams::from_mtl` maps the
  parsed `.mtl` fields onto Bevy `StandardMaterial`: diffuse RGB →
  base-color tint, opacity → alpha + blend mode, specular luminance →
  metallic, shininess → roughness (`1 − shininess/128`, clamped),
  emissive → emissive color. The brush material now carries the real
  `grid.mtl` values (diffuse 1,1,1; specular 0; shininess 10 →
  roughness 0.921875; opacity 1) instead of hardcoded roughness/metallic.
  The mapping is documented as provisional (CryEngine's Illum shader has
  no direct StandardMaterial equivalent) and unit-tested with a synthetic
  `.mtl` plus the real file through `load_world_materials`.
- **AreaTrigger GUID linkage (M6 first step).** Real island
  `entity:AreaTrigger` nodes carry `EntityGUID` (dashed) and
  `EntityGUID_64`; the transform between them is field3+field2+field1
  (verified on two real nodes). `flow::guid64_from_dashed` implements
  it, `FlowEntity` now carries its mission `guid`, and
  `EntityWorld::resolve_guid`/`resolve_node` resolve a node's GUID to
  the mission entity. The app test resolves
  `{8B4ECFDC-8714-46E7-…}` to the real `Save05` AreaTrigger entity
  (id 2528). Spatial enter/leave still needs area geometry, which the
  mission XML does not carry for these entities (175 AreaTrigger
  entities have no bounds/parent in the XML) — recorded, not faked.

2 new tests: 410 passing (app 30, bevy 3, core 369, integration 8),
0 failed.

## First-person viewmodel (latest run)

- **Core transform.** `CameraRig::viewmodel_position(eye)` places the
  weapon at view-space offset (0.25 right, −0.22 down, 0.45 forward)
  using the rendered view basis (smoothed yaw/pitch + recoil + shake),
  so it kicks with recoil and sways with shake.
  `viewmodel_position_follows_view_angles` verifies cardinal yaw/pitch
  placements against independent trig expectations and the recoil
  response.
- **App wiring.** `setup` spawns a `ViewmodelMesh` entity (receiver +
  barrel boxes, metallic `StandardMaterial`); `update_viewmodel` sets
  its transform from `eye_position` + `viewmodel_position` each frame,
  oriented along the rig forward vector, hidden while driving or in
  menus. `viewmodel_mesh_is_two_boxes_forward_of_origin` pins the
  authored geometry.

2 new tests: 412 passing (app 31, bevy 3, core 370, integration 8),
0 failed. Smoke run still clean (exit 124 under timeout).

## Checkpoint slots and transition flow (latest run)

- **Slots.** `config/saves/slot-{1..=9}.snapshot.bin` checkpoint files
  in the FPS1 format, via console `save <n>` / `load <n>` / `slots`
  (listing reports tick or corrupt per slot) alongside the F5/F9 quick
  slot. Invalid slot numbers are rejected before touching disk.
- **Transition.** `transition [n]` checkpoints the live sim state and
  loads it back — the persistence half of a scene transition (FlowGraph
  tokens are app-side presentation state and are not restored; the
  authoritative sim state round-trips exactly).
  `checkpoint_slots_and_transition_roundtrip` verifies: two slots with
  distinct ticks, listing, corrupt-slot reporting, transition preserving
  the mutated fingerprint through disk, and restoration of the earlier
  slot's fingerprint/position.

1 new test: 413 passing (app 32, bevy 3, core 370, integration 8),
0 failed.

## Spatial AreaTrigger containment (latest run)

- **Evidence gathered.** The mission XML carries no geometry on the 175
  `AreaTrigger` entities themselves, but 175 shape entities
  (171 `AreaShape` + `AreaBox`/`AreaSphere`/`AreaBezierVolume`) carry
  `<Area><Points>` polygons / `BoxMin`/`BoxMax` / `Height`. The `.bai`
  areas file contains none of the trigger names (checked directly), so
  it is not the geometry source. 76 triggers share their entity name
  with a shape — those pairs are spatially wired; the other 99 remain
  behavioral (recorded, not faked).
- **Implementation.** `level::parse_mission_areas` extracts shape
  geometry (with a depth-tracked parser — AreaShape entities nest
  `<Entity Id=…>` references that initially truncated records;
  regression-tested). `flow::area_contains` rotates the query point
  into the area's local CE frame and applies ray-cast polygon + height
  band (or local box) tests. `FlowGraphRuntime::update_spatial_areas`
  emits Trigger/Leave to `entity:AreaTrigger` nodes whose resolved
  entity name matches the area, driven each frame from the player's
  sim position converted back to CE space.
- **Measured.** App smoke logs `mission flow spatial areas: 175 shapes`;
  the app test asserts the `Strength_jump2` polygon and core tests pin
  containment (inside/outside/above-height/rotated) and the
  enter→Leave transition sequence.

2 new tests: 415 passing (app 32, bevy 3, core 372, integration 8),
0 failed.

## Bump/normal maps on the Bevy path (latest run)

- **Census.** Shipped materials reference `Normalmap` 5,243 times and
  `Bumpmap` 642 times across GameData/Objects paks (vs 11,883 Diffuse);
  the island brush material (`grid.mtl`) references neither.
- **Conversion.** `mtl::height_to_normal` (Sobel) + `luminance_rgba` +
  `normals_to_rgba` in core, unit-tested analytically: flat field →
  exact `(0,0,1)`, x/y ramps tilt the expected axis. This is the
  documented tangent-space convention used for Bumpmap references.
- **Tangents.** `MeshData::compute_tangents` accumulates per-triangle
  tangents (handedness +1, +X fallback for degenerate UVs) and
  `to_mesh` now always emits `ATTRIBUTE_TANGENT`; the flat-quad test
  pins tangent = +X for uv=(x,z).
- **Wiring.** `load_world_materials` resolves a `Normalmap` DDS
  directly or converts a `Bumpmap` height DDS, binds it (linear
  `Rgba8Unorm`, not sRGB) as the brush `StandardMaterial`'s
  `normal_map_texture`. The real `grid.mtl` correctly yields no normal
  texture (asserted).

2 new tests: 417 passing (app 33, bevy 3, core 373, integration 8),
0 failed. Smoke run clean.

## Equipment attachments (latest run)

- **Viewmodel sockets (core).** `CameraRig::viewmodel_socket_position`
  resolves Muzzle/Grip sockets in the rendered view basis (recoil/shake
  included). `viewmodel_sockets_follow_view_angles` verifies cardinal
  placements, the rigid offset from the viewmodel anchor (barrel tip
  0.62 m forward), and the recoil response.
- **Grip attachment (app, sim-driven).** A pouch mesh entity follows
  the grip socket each frame and is visible only while the sim
  inventory holds grenades (hidden in menus/while driving).
- **Character attachment (app).** `PosedHarry::bone_world_position`
  resolves the head bone's posed origin from `evaluate_pose`; the
  dynamic mesh adds a helmet box there (same +2.5 placement as the
  posed verts). The Harry test asserts the head anchor lies within the
  posed model's bounds on real assets.

1 new test: 418 passing (app 33, bevy 3, core 374, integration 8),
0 failed.

## Distance-based LOD selection (latest run)

- **Data.** `Objects.pak` ships 1009 `_lodN.cgf` files, 1000 with a base
  sibling. Props whose model has contiguous `_lod1..3` siblings
  (case-insensitive pak lookup) become individual entities with baked
  per-level meshes; the rest stay merged. Brushes have no LOD siblings
  and stay merged (documented).
- **Selection.** `LodSelector` (thresholds 80 m / 200 m, documented
  provisional distances) + `LodTracker` hysteresis (±10% band prevents
  flapping). `lod_selector_thresholds_and_hysteresis` pins boundary
  behavior (`dist == threshold` stays lower), multi-level jumps and
  non-finite handling; `lod_sibling_entries_find_contiguous_levels`
  pins sibling discovery including the gap-stops-chain rule.
- **Runtime.** `update_lod_props` swaps each entity's `Mesh3d` handle
  by camera distance. Smoke: `world lod props: 14 entities` (of the
  400-prop cap), merged prop verts drop accordingly, no errors.

2 new tests: 420 passing (app 35, bevy 3, core 374, integration 8),
0 failed.

## Sorted transparent draws + performance baseline (latest run)

- **Transparent sorting.** `build_transparent_mesh` now sorts water
  volumes far-to-near from the camera eye before merging (painter's
  order for overlapping volumes; per-box sorting, documented). The
  dynamic-geometry test pins the ordering with two regions viewed from
  the origin (far box vertices first).
- **Performance baseline (debug build, this machine).** Headless
  scenario CLI, median of 3 runs after cache warmup:
  - 6 entities × 300 ticks: ~3 ms (≈100k ticks/s, startup-dominated).
  - 20 entities × 30,000 ticks: 142–145 ms (≈210k ticks/s,
    fingerprint `0xd4a249a699211952` stable across runs).
  These are debug-profile numbers for regression tracking, not release
  claims. A formal mutation *score* (tool-measured) remains unmeasured;
  the mutation table below now has two detected entries.

No new test functions (one strengthened): 420 passing (app 35,
bevy 3, core 374, integration 8), 0 failed.

## Impact decals (latest run)

- **Placement.** On the same click that queues a shot (grabbed cursor,
  started, no menu, not driving), the app raycasts read-only from the
  eye along the camera aim and stores a decal at the hit surface.
  Presentation reads the sim; it never writes it.
- **Geometry.** `world_mesh::decal_quad` orients a quad to the hit
  normal (tangent basis from a non-degenerate reference axis), offset
  0.02 m along the normal; degenerate normals fall back to +Y.
  `DecalStore` caps at 32 with FIFO eviction. The decal mesh rebuilds
  each frame from the store (dark scorch, alpha 0.65, blend material).
- **Tests.** `decal_quad_orients_to_surface_normal` pins floor/wall
  plane placement at the epsilon offset, the degenerate-normal
  fallback, and store eviction. Placement is presentation-only, so no
  authoritative state changed (snapshot formats untouched).

1 new test: 421 passing (app 36, bevy 3, core 374, integration 8),
0 failed.

## Animation state machine (latest run)

- **Core.** `anim::AnimStateMachine` (Idle/Walk/Run/Airborne) with
  stateless `anim_state_for` mapping and 20% downshift hysteresis;
  airborne overrides immediately, landing re-derives from speed.
  `anim_state_machine_transitions_and_hysteresis` pins the boundary
  table (0.25/4.0 m/s), the hysteresis bands (no flap at 3.5 m/s in Run,
  release at 3.19), airborne priority, and non-finite handling.
- **App wiring.** Enemy presentation boxes bob by anim state derived
  from each agent entity's sim velocity/grounded (Walk/Run amplitudes,
  phase from sim tick — deterministic and replay-safe). The dynamic
  geometry test now also asserts rebuild determinism
  (`build_dynamic_mesh` twice on the same state is identical).

1 new test: 422 passing (app 36, bevy 3, core 375, integration 8),
0 failed.

## Clip blending for posed characters (latest run)

- **Census first.** `Animations.pak` contains no Harry/Cortez cafs (0
  hits) and its combat walk/run clips target a different (full-body
  female) skeleton than Harry's head-only rig — so true idle/walk/run
  clip blending for this character has no source data. Documented
  instead of faked: the second pose is the rest pose.
- **Core infrastructure.** `anim::clip_blend_weights(state, speed)`
  (piecewise-linear idle/walk/run weights, sums to 1, boundary-exact)
  and `anim::blend_pose_positions` (endpoint-exact via short-circuits)
  are unit-tested analytically.
- **Wiring.** `PosedHarry::blended_positions(tick, rest_weight)` blends
  the idle clip toward rest; the dynamic mesh drives the weight from
  the player's locomotion state (Idle 0 → Run 0.7). Endpoints verified
  against the pure clip/rest outputs on real assets.

1 new test: 423 passing (app 36, bevy 3, core 376, integration 8),
0 failed.

## True three-clip locomotion blending (Helena, latest run)

- **Skeleton search.** Full-body Helena Rosenthal (164 bones, 4516
  verts, unified skin) joins the extracted clips by bone-name CRC:
  idle 164/164 tracks, combat walk 72/87, combat run 72/75
  (`helena_locomotion_clips_join_skeleton`, converted from the probe).
- **Blending.** `PosedHarry::blended_locomotion_positions` skins all
  three clips and combines them by `clip_blend_weights` (state machine
  driven by the player's speed/grounded state). The app test verifies
  walk and run poses differ from idle on >100 vertices and that the
  pure-idle weight reproduces the unblended pose exactly.
- **Runtime.** Helena loads in the characters stage (`posed Helena
  loaded (4516 verts, idle/walk/run clips)`) and renders in the dynamic
  mesh at the mirrored showcase offset with her tick advancing per
  frame. Harry's idle↔rest blending is unchanged.

2 new tests: 425 passing (app 37, bevy 3, core 377, integration 8),
0 failed.

## Facial morph targets (ACDC0002) decoded (latest run)

- **Layout recovered by exact walk.** Global u32 target count, then per
  target: `[u32][u32 name_len][u32 pos_count][u32 normal_count]
  [name bytes][(pos_count+normal_count) × (u32 vertex_index, f32x3
  delta)]`. The walk consumes Harry_Cortez.chr's 799,011-byte chunk
  **exactly** (89 targets, all indices < 2359 verts): `#Blowing_cheeks`
  (643+715), `#Brow_inner_raiser_left`, `#Jaw_dropper_01`,
  `#Tongue_up`, … The second record group is treated as normal deltas
  (inferred from counts/semantics, marked as such).
- **Parser.** `cgf::morph_targets` bounds-checks the whole walk and
  errors on any inconsistency; `morph_targets_parse_head_assets_exactly`
  pins Harry (89, first target 643 deltas) and Helena head (89), plus
  the empty 4-byte chunk on full-body Helena.
- **Application.** Morph deltas deform rest positions before skinning
  (`morphed_rest_positions` → `skin_pose`), driven in the dynamic mesh
  by a documented demo cycle (jaw/lip weights from tick). The Harry test
  asserts the jaw morph moves >100 verts and w=0 reproduces the
  unmorphed pose exactly. This is the first facial-animation capability;
  lip-sync drivers (audio-driven weights) remain future work.

1 new test: 426 passing (app 37, bevy 3, core 378, integration 8),
0 failed.

## Audio-driven lip-sync + scoped mutation sample (latest run)

- **Lip-sync (M8).** `anim::LipSync` converts a PCM RMS envelope
  (silence-gated, smoothed) into jaw/pucker morph weights;
  `lip_sync_envelope_weights` pins silence→closed, convergence to
  jaw=1.0/lip=0.35 at full amplitude, decay on silence/non-finite, and
  exact RMS values. The app taps the decoded music asset (512-sample
  chunks advancing per frame) and feeds the weights to Harry's jaw/lip
  morphs, falling back to the demo sine cycle until music arrives.
- **Mutation sample.** `cargo-mutants` is not installed; instead
  `tools/mutation_sample.py` applies 8 textual mutations to
  `anim.rs`, runs the targeted tests, and restores the file (hash-
  verified). First run: **7/8 detected** — the survivor (dropped
  `abs()` in bob) exposed a real test gap, now closed by asserting
  bob ≥ 0 and peak amplitude over a full cycle. Re-run: **8/8 (100%)
  on this scoped sample**. This is not a whole-crate mutation score.

No new test functions (one strengthened, one added last run):
427 passing (app 37, bevy 3, core 379, integration 8), 0 failed.

## Scoped mutation sample extended to physics (latest run)

`tools/mutation_sample.py` now takes a scope argument (`anim`,
`physics`, `all`) with per-file restore-by-hash. Physics scope (8
mutations: gravity sign, TOI root, restitution sign, friction
retention, CCD cap, sleep time, rolling coupling, swept impulse):
**7/8 detected**. The survivor — removing the adaptive-substep cap —
is an *equivalent* mutant: the swept-TOI path independently stops the
test body at the wall, so the adaptive cap is redundant for that
scenario (a genuine redundancy finding, recorded rather than chased).
Combined sample: **15/16 (93.8%)** across anim (8/8) + physics (7/8).
Still a scoped sample, not a whole-crate cargo-mutants score.

## Mutation experiment (guide §19)

| Mutation | Detecting test | Result |
|---|---|---|
| `velocity.y -= gravity*dt` → `+=` | `sim::tests::gravity_and_ground_clamp` | **Detected**: entity ended at y=10.5, expected 0.0 (grounded). Reverted; test passes again. |
| `velocity *= friction` → `*= (1.0 + friction)` | `sim::tests::gravity_friction_trajectory_matches_closed_form` | **Detected** at n=1: vy −1.98 vs −0.98 expected. Reverted; test passes again. |

## Independent vectors

- SplitMix64 seed 0/42 outputs and CRC-32 check value (`0xCBF43926`)
  were derived with a separate Python implementation before being
  pinned as Rust test constants. One initial constant typo (extra
  hex digit) was caught by the test and fixed — recorded here as an
  example of the process working.

## Discrepancies / unresolved

- See `KNOWN_ISSUES.md`. Headline items: no coverage measurement
  tool available; input-system ordering latency ≤1 tick; collision is
  AABB-approximated (no slopes/swimming); no external-title behavioral
  comparison has been performed, so no equivalence is claimed.

## SDK reference client runtime verification (2026-12-15)

Reference-build evidence (not a CryOxide differential claim):

- **Phase A (DXVK standalone)**: SDL2 window + DXVK-native D3D9 —
  device creation, 600 presents, resize+Reset, fullscreen toggle all
  PASS on RX 580/RADV (`tools/sdk_build/tests/dxvk_standalone.cpp`).
  ABI sizes Wine-vs-SDK identical except documented internal
  `HANDLE` representation (`tests/abi_sizes.cpp`).
- **D3DX compat**: CTAB parser validated on retail
  `Shaders/Cache/D3D9` bytecode extracted from `ShaderCache.pak`
  (constants/samples printed correctly); 35/35 standalone checks
  (surface conversion, DXT round-trip, mip filter, fill callbacks,
  half-float, ortho matrix).
- **Client launch**: `CrysisClient +map Multiplayer/IA/Armada` under
  `gamescope --backend headless` (user-namespace bind-mount for the
  sandbox `/tmp/.X11-unix` ownership quirk) reaches the steady game
  loop (level loaded, AI ticking, >90 s without crash at timeout
  kill). Direct X11 launch also reaches device creation + shader
  init. The plain (non-ASAN) build crashes at Fallback shader load
  (latent `mfPostLoadFX` use-after-free, see `KNOWN_ISSUES.md`
  addition via `tools/sdk_build/DXVK_D3D9.md`); ASAN build is the
  verified configuration.
- **Dedicated server**: same map loads to steady state with the NULL
  renderer after the `fopenwrapper_basedir` absolute-cwd fix and
  case-insensitive `_findfirst64` directory resolution; pre-level
  render crash is the upstream unguarded `m_pObjManager` deref
  (masked in retail by init-time map load).
- No CryOxide workspace tests were affected (no crate changes);
  `cargo test` state unchanged from the previous checkpoint.

## Frontend display settings (2026-12-16)

- `cargo test -p cryoxide_app`: 73 passed, 0 failed (69 before; four
  new tests in `settings.rs`: aspect filtering, aspect-change snapping,
  resolution cycling within the filter, persistence round-trip/clamp).
- `python3 tools/architecture_check.py`: 0 violations.
- Oracle: `tools/frontend_oracle.py` regenerated
  `analysis/fixtures/frontend_oracle.txt` (111 records); the
  `frontend_matches_python_oracle` differential test passes.
- Not measured here: visual confirmation of the new rows in a launched
  window (no X11 inspection of the Rust frontend this round).
