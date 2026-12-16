# CHANGELOG.md

## 2026-12-16
- Frontend: display settings (resolution, window mode, aspect ratio)
  added to the Rust OPTIONS screen; resolutions filtered by aspect;
  persisted in `config/settings.cfg` and applied to the window.
- Frontend: LAUNCH SDK CLIENT row spawns the C++ client with the
  selected display settings and `+map <level>` (bypasses its Flash
  start menu).
- SDK client: `r_AspectRatio` / `r_Borderless` cvars, aspect-filtered
  video mode list, F11 fullscreen toggle, and a fix for the resolution
  revert that kept 1920x1080 from sticking (stale present parameters in
  `AdjustWindowForChange`).

All notable changes to CryOxide. Format: brief entries with the
verification evidence that backs them (see `VERIFICATION.md`).

## Unreleased — 25% pass completion (2026-12-15)

- Independent oracles + Rust differentials for the terrain patch
  (`tools/terrain_patch_oracle.py`), world mesh builders
  (`tools/presentation_oracle.py`: box cube, mip chain, tangents, sky
  dome) and frontend logic (`tools/frontend_oracle.py`: settings
  adjust/clamp/parse/canonical text, screen sync, navigation, item
  lists, latest-slot tie rule, script parsing).
- Documented the latest-slot tie rule (highest slot number).
- Fidelity promotions: rendering-presentation 10% → 30%,
  app-executable 12.5% → 25%; every subsystem now ≥ 25%
  (overall fidelity 52.6%).

## Unreleased — spawn-view sky fix (2026-12-15)

- The spawn "grey wall" was the sky dome rendering flat grey (unlit
  StandardMaterial ignores vertex colors). The gradient is now baked
  into a 2x64 texture sampled by the dome's v coordinate; measured
  in-game zenith (33,83,177) to horizon (48,97,180).
- Diagnostic scaffolding (env-gated, default off): `CRYOXIDE_NO_FOG`,
  `CRYOXIDE_NO_SKY`, `CRYOXIDE_HIDE_WORLD=<categories>` and the
  one-shot forward eye raycast logged under `CRYOXIDE_FRONTEND_DEBUG`.

## Unreleased — asset-loading batch (2026-12-15)

- `pak.rs`: entries indexed by normalized name at open time (memory and
  streaming); lookups/extract are O(1). Duplicate semantics pinned to
  the previous first-central-directory-wins behaviour; defensive
  linear fallback if the index is empty. 5,139-entry real-pak
  differential.
- `dds.rs`: uncompressed surfaces decode all mip levels (checked
  arithmetic, pitch deliberately ignored with justification); DX10
  header extension parsed and exposed; DXGI formats 28/29/87/91/71/
  72/74/75/77/78 mapped to existing decoders, everything else a typed
  `UnsupportedDxgiFormat(n)`. Real-file multi-mip differentials.
- `level.rs`: mission entities parented via `ParentId` with no `Pos`
  now get world-composed transforms (4 on the island); all 3,653
  previously emitted positions are bit-identical.
- Spawn-view diagnosis: brushes, vegetation caps, fog and sky are all
  exonerated by bisect toggles (`CRYOXIDE_NO_FOG`, `CRYOXIDE_NO_SKY`).
- 516 workspace tests green.

## Unreleased — frontend milestone (2026-12-14)

- Structured military sci-fi frontend shell in Bevy UI over the live
  3D scene: Main/Pause/Load/Settings/Credits screens, Loading progress
  percentage, mouse+keyboard navigation (arrows/Enter/Esc/Tab, hover,
  click), fade/pulse presentation, and cinematic camera drift.
- Functional actions wired to real systems: New Game (scene restart
  with default carry), Continue (latest slot), Save Checkpoint, slot
  Load with cross-scene deferral, Settings (FOV/sens/volume/shadow
  toggle applied + persisted), Quit to Menu, Quit (AppExit).
- Slot listing uses the new header-only `snapshot::probe_header`
  (never reads whole 67 MB snapshots); `EngineConfig` gained
  window_width/window_height/vsync/shadows.
- Automation for verification without desktop input:
  `CRYOXIDE_FRONTEND_SCRIPT` (scripted menu tokens) and
  `CRYOXIDE_FRONTEND_DEBUG=1` (state/action logging). Full
  save/load/continue/quit walk verified from the log, exit 0.
- Fixed: after loading a slot the remembered screen stayed on Load.

## Unreleased — batch 1 (2026-12-14)

- Destruction propagation chains in `sim.rs` (BFS splash,
  overkill+10 within 4.0 m, 6 targeted tests).
- A* path smoothing (LOS string pulling) + AI Python oracle
  regenerated with smoothing; exact-equality differential restored.
- Independent animation oracle (`tools/anim_oracle.py`, 401 records)
  with Rust differentials in `cgf.rs`/`anim.rs`; animation-data
  independent, fidelity snapshot #115 (independent 35.2%).
- Audio audit fixes D1/D2/D5: single attenuation owner
  (`SpatialScale` 0.1 + core `base_volume`), target-resolved
  `ProjectileHit`, audio cursor resync on load/transition.
- Performance: `NotShadowCaster` on vegetation/clouds/decals/strips,
  reduced default vegetation caps, `CRYOXIDE_VSYNC` env; spawn FPS
  ~33 → 71.9 (vsync-capped). FPS log adds eye/yaw/pitch.
- Island patrol enemies skinned with the full-body Helena rig
  (idle/walk/run blends); collision-proxy brush solids (103/103)
  no longer rendered (colliders kept). Spawn-view occlusion by
  spawn-local geometry diagnosed (eye/yaw/pitch correct) and
  recorded in KNOWN_ISSUES — fix is batch 2's first item.
- 491 workspace tests green (app 57, bevy 3, core 423, integration 8).

## Unreleased — foundation + playable prototype (2026-12-13)

- Real assets in the app: island heightmap terrain (sampled
  afterB nodes into the sim heightfield), brush CGFs with
  exact bbox colliders, and character diffuse DDS textures
  (stream-2 UVs + core DDS decode into Bevy images).
- Player primary fire wired end to end: `InputFrame.fire` + `aim`
  drive a sim hitscan from the eye (app: left mouse once grabbed,
  camera-forward aim). Recording wrapper bumped to v16 to carry the
  new input fields; `sample.recording.bin` regenerated (fingerprint
  unchanged, replay PASS).
- Vorbis stream-start priming now discarded (the first packet's left
  half-window): the GStreamer differential moved from lag -128 to
  lag 0 with cos/gain 1.0000 and max_diff 1.4e-7.
- Ash terrain pipeline presented in the swapchain (app draws and
  presents one terrain frame from its heightfield) and a start
  menu gating the sim (Enter starts, Tab pauses).
- Ash presents into the app's own window (Bevy RawHandleWrapper X11
  surface) and the terrain material samples a checker texture
  (texture modulation asserted in the render test).
- Vorbis hybrid overlap rule resolved from the reference decoder (raw
  stored half x descending slope, emitted range): PCM now matches GStreamer
  at cos=1.00000 / gain 1.0000 for all block types, at a constant
  128-sample stream-start offset. Vorbis decode verified.
  and no_residue propagation added; alignment gap remains.
- Vorbis vs GStreamer reference differential added (opt-in): short-
  block-after-long OOB panic fixed; music correlation measured 0.368
  (alignment/coupling still unverified); GStreamer granule+1 quirk noted.
- End-to-end Vorbis PCM (`decode_vorbis_pcm`: coupling, dot
  product, hybrid windows, granule trimming; granule-length oracle on
  a real file). Coupling scale inferred.
- Vorbis residue-book convention fixed (stored directly, not +1)
  and per-pass book slots (unused = -1): divergent packets
  26/120 -> 0/120.
- Vorbis residue/VQ decode (Huffman per spec greedy assignment, VQ
  lookup, floor packet decode bit-exact; residue walk diverges on
  ~22% of sampled packets — open, bounded in tests). Suite now 380.
- Vorbis synthesis primitives (floor1 curve with the exact table from
  fmodex64.dll, Vorbis window, IMDCT, overlap-add) with a
  perfect-reconstruction property test. Suite now 379.
- Vorbis setup header parsed in Rust (codebooks/floors/residues/
  mappings/modes; oracle-matched, 4 porting bugs fixed).
- Ash world geometry extended with mission props (293,973 verts) and
  settings persisted to `config/settings.cfg` (clamped load).
- Vorbis playback integrated (Music.pak Ogg -> verified core decoder ->
  custom Bevy Decodable audio source; bounded decode with cached IMDCT
  tables, prefix-oracle tested).
- Staged-startup loading screen (one load stage per frame with a
  LOADING overlay gating the start menu).
- Enemy/vehicle follower meshes and the water plane moved into the ash
  stream (water opaque placeholder); procedural enemy animation state
  removed from the app.
- Demo level boxes moved into the ash static geometry (Bevy box meshes and
  ground underlay removed; character mesh duplicates removed).
- Ash dynamic geometry now covers pickups, vegetation and rigid bodies
  (Bevy visuals for those removed).
- Bevy 3D duplicates retired for terrain, brushes and mission props
  (ash is now the only presenter of those; simulation unchanged).
- Dynamic 3D content (posed characters, enemies, vehicles) routed
  through the ash Presenter each frame (measured 3,411 vertices).
- The ash Presenter runs its light pass every frame (app presents
  shadowed frames; sun ortho over the island).
- Ash shadow mapping: depth-only light pass into a 512² shadow map +
  comparison sampling, verified by readback (terrain darkened under an
  occluder). Suite now 386.
- Ash lighting (vertex normals + Lambert sun/ambient), real DDS terrain
  material (`grass_avg_grey.dds` via the core DDS decoder) and a P4
  settings screen (FOV/sensitivity/volume, clamped, applied to the rig).
  Suite now 375.
- Continuous ash presenter (`Presenter` in cryoxide_vk): persistent
  swapchain/pipeline/buffers, per-frame terrain+brush draws in the app
  window, swapchain recreation on resize. Suite now 374.
- ash swapchain + first presented frames (`cryoxide_vk`:
  X11 surface, clear pass, 3 frames presented; offscreen
  clear readback with exact pixels). Suite now 367.
- Cursor grab only on click (no startup/menu-close grab; Escape
  releases) and the first ash Vulkan bootstrap (`cryoxide_vk`:
  instance + RADV device selection, logged at startup).
  Suite now 365.
- FlowGraph value nodes + value propagation (Math:Less/Greater/
  Equal, Entity:EntityId/EntityPos; events carry values through
  edges into a per-port inbox), real Math→Set edges exercised.
  Suite now 363.
- Entity Properties/Physics overrides parsed (MissionEntity
  helpers; app uses effective_model) and AreaTrigger executor
  model with real mission-edge execution tests. Suite now 362.
- FlowGraph executor (`cryoxide_core::flow`: deterministic
  event queue; Time:Delay, Logic:Any, Mission:Set/CheckGameToken)
  with HUD objective driven by executed token state. Suite now 360.
- Mission entity list + archetype resolution loaded: 3,653
  placed entities, 1,561 archetype refs, 400 props spawned in
  the app (113 models). Terrain CE mapping fixed (row flip)
  and verified against `height_at`. Suite now 355.
- FULL island map in the app: 4096² terrain at 2 m
  (`rasterize_grid`, exact vs `height_at` on 62,500 points),
  all 103 brushes at their real layer placements, CE→Bevy
  coordinate mapping tested, player spawn on a real Solid.
  `Heightfield` bound raised to one full map.
- `ROADMAP.md` reorganized into 16 dependency-ordered phases
  with acceptance criteria, dependencies, mini-goals,
  verification requirements and fidelity metrics.
- IMA framing exact (`decode_ima`: header predictor is
  sample 0, 63 nibbles/block; index-oracle 100%). Suite 350;
  fidelity 34.1%.
- Character swept-AABB clamp (per-axis TOI-style travel
  limit vs Boxes; beyond-cap differentials). Suite now 349;
  fidelity completeness 89.2%.
- Camera landing dip (`landing_dip_rad`: airborne→grounded
  pitch dip decaying with recoil half-life). Suite now 348.
- MP2 synthesis bit-exact vs FMOD (`Mp2Synthesizer` +
  `decode_mp2_pcm`; window from fmodex64.dll 0xcca50) and
  CGF 0x18 any-phase embedded detection + other-class A/B
  layout (`class_word23`/`dedup_remap`/`tri_permutation`).
  Suite now 347; fidelity completeness 87.8%, fidelity 33.2%.
- Slope velocity projection + tangential gravity for grounded
  entities (ramps/terrain; slide + climb-resistance tests).
- Camera recoil/trauma-shake/record-replay in `CameraRig`
  (deterministic, seeded; recorder round-trip bitwise).
  Suite now 342; fidelity completeness 86.0%.
- CGF material structure (`MaterialInfo.submaterial_ids` +
  `word34`: root count/leaf-chunk-id lists, word0 classes;
  colors confirmed .mtl-only). Suite now 333.
- Body–body swept CCD (`swept_sphere_sphere_toi` + pair TOI
  clamp with mirrored impulse; physics completeness 100%).
  Suite now 332.
- Fleet heightmap S1 variant parsed (word9-selected 260-byte
  records; exact section walks now cover all 11 levels) and
  weighted fidelity matrix adopted (`FIDELITY.md`/
  `fidelity.json` via `tools/fidelity.py`: completeness
  79.7%, verified fidelity 33.2% at seed snapshot).
- CGF 0x18 minimal mass properties identified (words 8..10 =
  inertia diagonal at density 1, box formula verified;
  words15..17 center, word18 volume).
- Posed chicken in app (`PosedChicken`: old-CAF FK via
  `evaluate_pose_old_caf`, presentation-only updates).
  Suite now 330.
- MP2 joint-stereo fix + `decode_mp2_stream()` for loose
  `.mp2` speech (shared-band samples read once; 207-file
  census exact). Suite now 329.
- Stereo IMA layout fix (`decode_ima()`: 4-byte-word channel
  interleaving, verified on 1010/1010 stereo samples; boundary
  ratio 13.2→1.01 on the cutscene sample).
- Old-CAF pose evaluation (`evaluate_pose_old_caf()` +
  `OldCafPoseParams`: cm÷100 absolute-local translations
  verified against CHR rest locals; euler convention
  parameterized/inferred). Suite now 327.
- Posed CHR character in app (`PosedHarry`: Heads Harry skinned
  via `skinned_positions_unified()` + CAF `evaluate_pose()`,
  per-frame presentation updates; core rest-identity and
  rigid-shift differentials exact). Suite now 325.
- CHR unified skinning (`unified_skin()`/`chr_corner_ids()`:
  ACDC0005 bone/weight table joined via ACDC0006 — the
  long-blocked palette→bone permutation resolved exactly).
  Suite now 322.
- Old-generation CAF parser (`parse_old_caf()`: Objects.pak
  container, 28-byte key records, bone-name chunk; fleet
  identities exact over 71 files/1,552 tracks). Suite now 320.
- Renamed the workspace and all crates/packages/binaries to
  `cryoxide` / `cryoxide_core` / `cryoxide_bevy` / `cryoxide_tools` /
  `cryoxide_app`; binaries `cryoxide` and `cryoxide-headless`.
  Format identifiers (`FPS1`/`FPSR`) intentionally preserved.
- Deterministic core: integer `FixedClock`, SplitMix64 RNG (independent
  Python-derived vectors), strict config parser, entity simulation
  (gravity/friction/jump/AABB collision/health/death), telemetry.
- Snapshot v3 + recording format with CRC-32, field-level diff,
  replay fingerprint verification; synthetic scenario generator.
- Analysis infrastructure: function/trace records, evidence DB,
  JSON export, schemas, generated fixtures under `analysis/`.
- Headless CLI (`cryoxide-headless`): scenario, replay, diff, fuzz.
- Bevy plugin (`cryoxide_bevy`): FixedUpdate stepping + PostUpdate
  transform projection, headless schedule tests.
- Launchable `cryoxide` executable: loads `assets/level1.txt`,
  renders ground/boxes/player (PBR), first-person mouse-look camera,
  WASD/Space movement through the authoritative simulation.
- Motor + breakable joints: hinge motor target rates and
  breakable distance joints with per-tick impulse limits;
  snapshot v14 → v15. Suite now 251.
- Ogg/Vorbis container (`ogg::parse_ogg()`: page walk + CRC
  validation + Vorbis ID; decode pending). Suite now 312.
- Swept TOI wired into `step_simple` (TOI clamp + reflect +
  remainder advance; beyond-cap thin-wall differential).
  Suite now 318.
- Swept-TOI helper (`swept_sphere_toi()` slab solver, pure;
  wiring into `step_simple` next). Suite now 317.
- MP2 dequantization (`Mp2Band::dequantized()`; libmad tables
  close the 288-bit accounting gap, granule-major order).
  Suite now 316.
- MP2 codeword extraction (`decode_mp2_frames()` with libmad
  allocation tables; 288-bit accounting discrepancy resolved).
- MP2 frame parsing (`decode_mp2_frames()`: header +
  allocation + scalefactors; sample extraction blocked on an
  unresolved 288-bit accounting discrepancy). Suite now 314.
- Heightfield sampling (`height_at()`: bilinear over afterB
  leaf grids). Suite now 309.
- Skin weights + LBS (`skin_weights()`, `skinned_positions()`:
  stream-9 {bone[4],weight[4]} records, weights sum 255).
  Suite now 307.
- FK pose evaluation (`evaluate_pose()`: rest locals +
  absolute-local CAF track overrides → global matrices).
  Suite now 305.
- CHR rest transforms (`chr_rest_bones()` +
  `rest_local_matrices()`: global rest affines from
  ACDC0000+264, FK-ready local pose). Suite now 303.
- CAF↔skeleton CRC join (`caf_track_bone_indices()`). Suite
  now 301.
- CAF track sampling (`rotation_at()` slerp + `translation_at()`
  lerp — animation playback foundation). Suite now 300.
- CAF animation tracks (`caf_tracks()`: smallest-three
  quaternion rotations + f32 translations, length-validated).
  Suite now 298.
- CGF skin lists (`skin_lists()`: `0xAAFC0004` per-bone vertex
  lists). Suite now 296.
- CHR skeletons + CAL clip maps (`skeleton_chr()`,
  `chr_bone_names/records()`, `cal::parse_cal()`). Suite now 294.
- CGF skeleton view (`skeleton()`: `0x03` records joined to
  `0x05` names by CRC-32; destroyed names stay `None`).
  Suite now 290.
- Heightmap afterB quadtree nodes (`parse_after_b_nodes` +
  `decoded_heights()`: AABB headers, u16 leaf samples,
  `minH + raw·scale`; supersedes marker-walk framing).
  Suite now 288.
- Heightmap afterB checkpoint framing (`parse_after_b_records`;
  superseded same-day by the node-stream parser above).
- FSB cluster-B identification: MPEG-1 Layer II framing walk
  (`mp2_frame_count`; decode deferred pending MDCT decoder).
  Suite now 286.
- FSB cluster-A provisional IMA decode (`decode_ima()`;
  64-sample blocks, not bit-exact — header-pred drift ~2% FS).
  Suite now 284.
- Heightmap S1/A/B named-record sections
  (`parse_heightmap_sections`; samples remain in the unresolved
  afterB region). Suite now 282.
- CGF `0x03` bone records + FSB3 audio banks
  (`bone_records()`; `cryoxide_core::fsb` container + PCM16
  decode, compressed → `None`). Suite now 280.
- CGF `0x05` bone-name lists (`bone_names()`; skeleton-carrying
  files with directory/repeat header mismatches documented).
  Suite now 274.
- CGF `0x0D` chunk parser (`chunk_d_infos()`: 16-byte header +
  derived-stride records over 39 surveyed payloads; tubePose
  directory/repeat mismatch documented). Suite now 272.
- CGF `0x18` embedded trailer triples
  (`embedded_trailer_triples`: 30 entries / 9 unique points on
  trooper — box-like corners + origin, local frame). Suite
  unchanged at 270.
- CGF `0x18` minimal word18 (`minimal_word18` ≈ enclosed
  volume: exact for box-like brushes, ≤ bbox volume over 552
  surveyed payloads). Suite unchanged at 270.
- CGF `0x18` minimal pre-region words (`minimal_center` =
  words 15..17, equal to bbox center in sampled brushes;
  `minimal_words8_10` raw). Suite unchanged at 270.
- CGF `0x18` universal pre-region quaternion (`quaternion`,
  words 11..15 unit-norm across all classes; "other"-class
  rigid-transform falsifications recorded). Suite unchanged
  at 270.
- CGF `0x18` embedded pre-region quaternion
  (`embedded_quaternion`, words 11..15 unit-norm in samples;
  "other"-class f16/i16/sign falsifications recorded). Suite
  unchanged at 270.
- CGF `0x18` embedded trailer length (`embedded_trailer_len`;
  trooper trailer mapped: 360 varying bytes over a constant
  template; "other"-class falsifications recorded). Suite
  unchanged at 270.
- CGF `0x18` embedded-class offsets (`embedded_offset` /
  `embedded_vertex_count` in `PhysicsChunkInfo`; fleet fit shows
  the trooper formula is family-specific). Suite unchanged at 270.
- CGF `0x18` minimal-class constancy (`minimal_tail_word` at
  +224, always 1 over 509 payloads; bbox-max triple correlation
  at +148/+212 documented). Suite unchanged at 270.
- CGF `0x18` physics-chunk decomposition (`physics_chunk_infos()`:
  universal header invariants + minimal-228 class; trooper
  subclass embeds a verbatim stream-0 copy — formula documented,
  not fleet-general per a 432-file census). Suite now 270.
- CGF `0x0E` GlobalRange chunk interpretation (`global_range()`;
  surveyed over 797 chunks; `0x18` re-probed, still raw).
  Suite now 268.
- `.bai` core forcefield + scout-path section parsers
  (f32×7 records ×38, then 3 trailed paths; completes core's
  chain). Suite now 266.
- `.bai` tail-chain parsers after the unified nav section
  (areas tail, path section with 8-byte trailers, shape
  section with 16-byte trailers; exact-to-EOF on island/mine;
  core's post-tail section is a different format, documented).
  Suite now 263.
- `.bai` unified nav-section parser: the section after areas
  is one counted section (island/core 19 records, mine 55) of
  type-tagged records sharing the modifier header layout;
  supersedes the earlier mine-divergence note. Suite now 260.
- `.bai` navigation-modifier parser (section after areas:
  u32 word + `AINavigationModifier*` records with 42-byte
  post-name headers; exact walks on island (15) and core (1)).
  Suite now 257.
- `.bai` fnav parser (`fnavmission0.bai`: 32-byte header,
  fixed 32-byte node records, node-index edge pairs; exact-EOF
  walk on all eight shipped levels, island + core differentials
  through our own `.pak` reader). Suite now 254.
- CGF material trailing field (`0x14` word69 f32, sampled over
  1507 chunks) exposed on `MaterialInfo`.
- CGF mesh groups: multi-mesh splitting at `0x17` declarations
  with group-scoped geometry/bbox accessors. Suite now 248.
- `.bai` roadnav parser (road path polylines, exact-EOF walk
  on island `roadnavmission0.bai`). Suite now 247.
- `.bai` areas-section parser (navigation area polygons from
  level archives, walk-validated to the section end). Suite 245.
- Streaming `.pak` access: file-backed `PakArchive::open_file`
  (seek-read extraction, no whole-archive load), byte-equal
  differential vs memory mode. Suite now 242.
- Heightmap header parser for `terrain/heightmap.dat`
  (cross-validated on all 11 shipped levels). Suite now 241.
- Level XML subset loader (`levelinfo`/`leveldata`/mission XML
  from level `.pak` files) with real-file differentials. Suite 238.
- Ball-socket, spring, and hinge joints in the simulation
  (anchor coincidence / spring-damper impulses / axis lock);
  snapshot v13 → v14. Suite now 234.
- CGF `0x00` bounding box extraction (validated vs stream-0
  extremes); `0x18` chunk examined and left raw. Suite 230.
- CGF remaining-chunk interpretation: tangents, mesh-info
  counts + bounding radius, material chunks, object name,
  source strings, exporter version. Suite now 229.
- CGF tangents/materials/mesh-info: stream-6 tangent quads,
  `0x17` count words, `0x14` material-name strings. Suite 228.
- CGF geometry streams: vertex-stream extraction (positions/
  normals/UVs/u16 indices) from `0xCCCC0016` chunks, oracle-
  derived layout pinned by differentials. Suite now 227.
- CGF container parser: CryEngine `.cgf` header/directory/chunk
  inventory derived empirically from extracted models
  (differential through our `.pak` reader). Suite now 226.
- Rigid-body sleeping + distance joints: calm/support sleep
  timers with wake rules, positional distance constraints,
  snapshot v12 → v13. Suite now 223.
- ZIP64 support in the `.pak` reader: EOCD locator/record and
  per-entry extra-field resolution (u64 entry fields), verified
  vs Python-`zipfile` force-ZIP64 fixture. Suite now 218.
- Audio playback backend: spatial AudioPlayers per positional
  cue (bundled generated samples, cue volume/pitch, camera
  listener); smoke-verified without an output device. Suite 217.
- Rigid-body rotation + CCD: angular velocity/orientation/scalar
  inertia, contact-friction spin-up (coupled impulse model),
  angular impulses, velocity-adaptive substepping; snapshot
  v11 → v12. Suite now 216.
- DXT mip-level decoding (`decode_level`): all mip levels at
  standard chain offsets, Python-oracle checksum differentials
  on core/Armada levels 1–11. Suite now 209.
- `.pak` ZIP reader + dependency-free DEFLATE inflater
  (stored/deflate extraction, CRC-verified; differential vs
  Python `zipfile` on extracted `GameData.pak`). Suite 207.
- DXT1/3/5 pixel decompression in `cryoxide_core::dds`
  (level-0 RGBA8; exact checksum differentials vs independent
  Python decoder on extracted core/Armada textures). Suite 199.
- Legacy loaders (mini-goal 14, first batch): WAV PCM decode,
  DDS header parser, CryEngine `.mtl` subset parser — each with
  synthetic boundary tests and real-file differentials vs the
  extracted game (Python `wave` oracle for audio). Bundled
  `assets/ui_click.wav` loads at app startup. Suite now 194.
- Presentation: procedural locomotion animation sampler (core,
  applied to app enemies), positional audio hooks (telemetry→cue
  with attenuation/pan; app consumption, debug-logged), Tab pause
  menu with `SimPaused` plugin freeze. Suite now 182.
- Environment interaction: destructible colliders (hitscan/
  grenade/API damage, deterministic debris), water buoyancy +
  swim-up, vegetation trampling (entity/vehicle); snapshot
  v10 → v11; app pool/bushes/tree/destructible-box demos.
  Suite now 171.
- Vehicles: planar bicycle-model driving in core
  (steering/throttle/brake/drag, surface snap), enter/exit with
  driver sync, static collision, recorded InputFrame vehicle
  controls, snapshot v9 → v10; app demo vehicle (E + WASD/Space).
  Suite now 165.
- App AI enemies: nav grid built from level colliders, two
  terrain-snapped patrolling enemies with follower meshes
  (smoke-caught Bevy query-conflict fixed). Suite now 155.
- NPC AI: perception (range/FOV/close-range/LOS), memory +
  investigate, Idle/Patrol/Chase/Investigate states, collider nav
  grid with deterministic A*, waypoint steering, melee attacks;
  snapshot v8 → v9, fixtures regenerated
  (`0x86dc73f16b6f7325`). Suite now 154.
- App equipment bindings + HUD: 1/G/Shift/Q keys queue
  `InputFrame` equipment flags (authoritative, replayable);
  starting kit (2 medkits/2 grenades) and a sim-driven HUD line
  (HP/counts/cooldowns). Recordings grew flag bytes → v8,
  fixtures regenerated (`0x8f4f4e92ad27a64b`). Suite now 143.
- Inventory/abilities + projectile entity impacts: per-entity
  stacks (Medkit/Grenade, cap 99), Dash/Surge cooldown abilities,
  damaging projectiles with owner exclusion and impact events;
  snapshot format v6 → v7 (`FPS1`/`FPSR` preserved), fixtures
  regenerated (fingerprint `0x92e9091591bb15c2`). Suite now 139.
- Swapchain desc construction (decompilation-driven): targeted
  CryRenderD3D10 builder/converter/ChangeResolution/backbuffer
  decompilation, asm-cross-validated; recovered descriptor words,
  format conversion, and resolution normalization implemented in
  `cryoxide_core::swapchain` with 15 tests (suite now 132).
- CVar system (decompilation-driven): targeted CrySystem
  flag-name/group decompilation, asm-cross-validated; recovered
  flag rendering, typed registry, cheat protection, and group
  verify semantics implemented in `cryoxide_core::cvar` with tests.
- Device creation planning (decompilation-driven): targeted
  CryRenderD3D10 loader/wrapper/creator decompilation,
  asm-cross-validated; recovered adapter-ordinal selection,
  hardware→reference fallback, and error-code mapping implemented
  as pure `cryoxide_core::device` planning functions with tests.
- CPU detection (decompilation-driven): targeted Ghidra
  decompilation of CrySystem's per-CPU detection, cross-validated
  against assembly and runtime logs; recovered semantics
  implemented as pure `detect_cpu_features` over raw CPUID leaves
  with synthetic tests and a native-sampling startup log.
- Interaction/weapons: raycast queries vs statics/terrain/ground/
  bodies/entities, hitscan damage, health pickups, and TTL
  projectiles in `cryoxide_core::combat`/`Simulation`; snapshot
  format v6 with regenerated fixtures. Decompilation pipeline:
  Ghidra 12.2 headless inventories + sampled pseudo-C for three
  authorized reference binaries under `analysis/decompilation/`
  (recorded as inferred only).
- Rigid-body physics: interchangeable `PhysicsBackend` trait with
  default substepped sphere backend (gravity, impulses,
  restitution/friction contacts vs statics/terrain/ground/bodies,
  contact telemetry), snapshot format v5 (rigid-body section),
  regenerated fixtures, and a demo dynamic ball in the app.
- Terrain: heightfield text asset format + bilinear/normal queries
  in `cryoxide_core::terrain`, heightfield collision in the sim,
  generated terrain mesh in the app (procedural fallback), and
  snapshot format v4 (terrain section) with regenerated fixtures.
- Camera polish: deterministic `CameraRig` in `cryoxide_core`
  (exponential yaw/pitch smoothing, speed-based FOV, grounded
  head-bob) with trajectory tests; integrated in `cryoxide_app`
  (movement uses target yaw, rendering uses smoothed rig).
- Character-controller hardening: substepped AABB collision
  (anti-tunnelling), grounded step-up ledges (`step_height` config),
  and ramp colliders (uphill/downhill snap); snapshot format v3 with
  regenerated fixtures.
- Verification: 62 workspace tests passing; CLI replay/diff/fuzz
  exercised; gravity-sign mutation detected and reverted; windowed
  smoke run (12s, still running at timeout, level loaded, Vulkan).
