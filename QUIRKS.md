# QUIRKS.md — legacy peculiarities and compatibility profiles

Observable quirks, numerical peculiarities, and harmless legacy
bugs discovered in authorized reference assets/binaries, classified
by how CryOxide treats them. Status values:

- **Reproduced** — CryOxide intentionally matches the legacy
  behavior bit-for-bit (compatibility profile), verified by tests.
- **Corrected** — CryOxide deliberately deviates (stricter or
  safer handling); the deviation is documented here and in
  `VERIFICATION.md`/`KNOWN_ISSUES.md`.
- **Documented-only** — observed and recorded; not reproduced and
  not relied upon (parsing claims stay bounded to what is pinned).
- **Unresolved** — observed, cause not yet pinned.

Never reproduced: vulnerabilities, unsafe undefined behavior, or
anything whose reproduction would compromise determinism/safety.
See `AGENTS.md` (methodology) and `COMPATIBILITY.md` (claims).

## CPU detection (CrySystem, decompiled + runtime-verified)

Evidence: `docs/cpu-detection.md`, `VERIFICATION.md` (CPU section),
`crates/cryoxide_core/src/cpu.rs`. Runtime differential on Ryzen 7
5800X matches the reference `Game.log` exactly.

| ID | Quirk | Status |
|---|---|---|
| Q-CPU-1 | Neither vendor path sets flags bit1, so **MMX is never reported** on either AMD (`0x1c`) or Intel (`0x18`) paths, even when CPUID leaf 1 advertises MMX. | Reproduced |
| Q-CPU-2 | AMD path flags `0x1c` always include bit2, so **AMD always reports 3DNow!** regardless of leaf-1 features. | Reproduced |
| Q-CPU-3 | Family/model/stepping decode **base EAX nibbles only** (bits 11:8/7:4/3:0); extended family/model fields ignored. | Reproduced |
| Q-CPU-4 | Serial-number bytes cleared on both vendor paths ("not present") despite leaf-1 ECX emulation bits. | Reproduced |

## Swapchain / device creation (CryRenderD3D10, decompiled)

Evidence: `docs/swapchain.md`, `VERIFICATION.md` (swapchain section),
`crates/cryoxide_core/src/swapchain.rs`. Pseudo-C cross-validated
against assembly; runtime fixed-point check vs `Game.log`
(`1920x1080x32`).

| ID | Quirk | Status |
|---|---|---|
| Q-SWAP-1 | Descriptor-builder entry-set writes at frame offset `+0x2bf` (asm-verified against the pseudo-C store layout). | Reproduced (word-level planning semantics) |
| Q-SWAP-2 | Resolution normalizer clamps to minimum 512×300 and snaps depth16–32 (legacy clamp, not a modern superset). | Reproduced |

## DDS textures (extracted `.dds`)

Evidence: `docs/legacy-assets.md` (DDS section), `KNOWN_ISSUES.md`.

| ID | Quirk | Status |
|---|---|---|
| Q-DDS-1 | Extracted files store **pitch-or-linear-size = 0**. | Corrected (deliberate: the field is advisory and real files store 0 or a level-linear size, never a padded row pitch, so the decoder uses the tightly packed standard chain; real-file FNV differentials vs an independent decoder decode the extracted corpus exactly) |
| Q-DDS-2 | Files carry **trailing bytes beyond header+chain** (Armada +32, core +20); file size ≠ 128 + chain length. | Corrected (deliberate: trailing bytes are outside the surface chain and are ignored deterministically; the same real-file differentials prove every extracted file decodes correctly from the standard chain) |

## Heightmap header (`terrain/heightmap.dat`)

Evidence: `docs/legacy-assets.md` (heightmap section), `KNOWN_ISSUES.md`.

| ID | Quirk | Status |
|---|---|---|
| Q-HM-1 | **Resolved (SDK source, 2026-12-15):** the engine height scale is `fHeightmapZRatio` (header word6; `SetHeightMapMaxHeight`: ratio = maxHeight/65536). Words 8/9 sit past `STerrainChunkHeader` (32 bytes: version, chunk size, `STerrainInfo`×6) and are never read as height parameters by the loader (`terrain_load.cpp`); fleet's 0/1000 word pair is an inert compiler artifact. Our parser already samples with word6 (`height_scale`); `max_height` field retained raw for diagnostics. |

## CGF container and chunks

Evidence: `docs/legacy-assets.md` (CGF section), `VERIFICATION.md`
(CGF sections), `crates/cryoxide_core/src/cgf.rs`.

| ID | Quirk | Status |
|---|---|---|
| Q-CGF-1 | Several skeleton-carrying files (`Alien_tubePose_01`, `reef_fish01`, `trooper_idleVert_01_brush`, `Badowsky`, `nk_soldier_camp_cover_light_05_*`) have **chunk directory entries disagreeing with their repeated chunk headers**. | Corrected (strict parser rejects with `HeaderMismatch`; documented discrepancy, not silently tolerated) |
| Q-CGF-2 | `0x18` physics payload word0 is **self-referential**: `word0 = payload_len − 24` in every sampled payload. | Reproduced as reported invariant in `physics_chunk_infos()` (not enforced) |
| Q-CGF-3 | **Resolved (SDK source, 2026-12-15):** material chunk is `MTL_NAME_CHUNK_DESC_0800` (`CryHeaders.h`): word0=`nFlags` (1 multi-root, 2 sub-material, 0x10 SH-ambient), word34=`nPhysicalizeType`, word35=submaterial count, word68=advanced-data chunk id, and the f32 at +276 is **`sh_opacity`** (spherical-harmonics opacity; 1.0 on ambient/sub leaves, 0.0 on roots/placeholders). Implemented as `MaterialInfo::sh_opacity`/`physicalize_type`/`advanced_data_chunk_id` with the 408-byte layout arithmetic (8+128+4+4+32·4+4+4+32·4) verified against samples. |
| Q-CGF-4 | **Resolved (SDK source, 2026-12-15):** chunk `0x0E` is `TIMING_CHUNK_DESC_0918`: `SecsPerTick`=1/4800 (Max 4800 tps), `TicksPerFrame`=160 (4800/30), `RANGE_ENTITY{name[32],start,end}` tick range, `nSubRanges`. Implemented as `TimingInfo` (`global_range()` API kept, `GlobalRangeInfo` alias retained). The neighbouring `0x18` chunk is `MESH_PHYSICS_DATA_CHUNK_DESC_0800` (`nDataSize`==word0, `nFlags`, tetrahedra size/id, reserved[2] — now exposed on `PhysicsChunkInfo`); its payload is serialized physicalized-mesh data consumed by `CLoaderCGF::LoadPhysicsDataChunk`. |

## Navigation data (`.bai`)

Evidence: `docs/legacy-assets.md` (`.bai` sections),
`crates/cryoxide_core/src/bai.rs`.

| ID | Quirk | Status |
|---|---|---|
| Q-BAI-1 | FNav header word1 is **signed** (ascension: −21), unlike surrounding count words. | Reproduced (signed `i32` header words) |
| Q-BAI-2 | Modifier-section sequential index word runs 0..N−1 across mixed record types (index is positional, not per-type). | Reproduced (exposed raw as `word33`) |

| Q-CAF-1 | 6 of 1,552 old-generation CAF track bone CRCs match no name in the file's own `0xCCCC0005` list (crab phys bones ×3, mp_flags ×3); the names list also contains duplicates (`MASTER`, `R_leg04` twice in crab). | Corrected (CRC join populates `bone_name`/`bone_index`: 1,546/1,552 fleet tracks joined, `real_old_caf_fleet_and_chicken`; the 6 unmatched CRCs are absent from the file's own list and stay `None` by design) |

## Profiles summary

- **Compatibility profile** (reproduce): CPU detection
  (Q-CPU-1..4), swapchain planning words/clamps (Q-SWAP-1..2),
  reported invariants (Q-CGF-2), signed/positional raw fields
  (Q-BAI-1..2).
- **Corrected profile** (deviate deliberately): CGF header-mismatch
  rejection (Q-CGF-1).
- **Documented-only**: (DDS pitch/trailing bytes Q-DDS-1..2 are now Corrected - see above),
  (Q-CGF-3..4 and Q-HM-1 resolved from SDK source 2026-12-15 —
  see rows above.) (Q-CAF-1 is resolved: tracks join by CRC where
  the name exists.)

New quirks discovered during differential testing should be added
here with evidence pointers before any reproduction is attempted;
reproduction requires a synthetic + differential test pair (see
`AGENTS.md` methodology).
