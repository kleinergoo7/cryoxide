# Legacy asset loaders

First documented loaders for authorized external formats
(`cryoxide_core::{wav,dds,mtl}`, tracked in `COMPATIBILITY.md`).
Each ships only with synthetic boundary tests **and** a
real-file differential against the extracted game:

## WAV (`wav.rs`)

Full decode: RIFF/WAVE chunks (word-aligned padding), `fmt `
(audio format 1 PCM or extensible-with-PCM-subformat), 8/16/24-bit
samples, multi-channel mono mixdown. Typed errors for bad magic,
truncation, missing chunks, unsupported format/bits.

Differential: `Editor/Sounds/reverb_preview.wav` via Python's
`wave` module — 44100 Hz, mono, 16-bit, 290342 frames; oracle
min/max (−31192/32215 raw), first nonzero sample (index 31683,
−67), and mean-abs (666.102031 raw) are pinned in Rust tests.
The app loads the bundled generated `assets/ui_click.wav`
(22050 Hz, 1103 frames) at startup as an executable-path check.

## DDS (`dds.rs`)

Header metadata only (128-byte header): dimensions, mip count,
depth, flags, fourCC, caps — plus the standard DXT1/DXT3/DXT5
mip-chain data-length formula. No pixel decompression.

Differential: `Game/Levels/Multiplayer/IA/Armada/Armada.dds`
(2048×2048 DXT1, 12 mips, chain 2796216) and
`Game/Levels/core/core.dds` (4×4, 3 mips, chain 24).

Pixel decode (`decode_dxt`/`decode_level`/`decode_block`):
BC1/BC2/BC3 blocks to RGBA8 for any mip level — RGB565 endpoints
expanded by bit replication, truncating integer interpolation
(2:1 / 1:2 thirds, DXT1 midpoint + transparent index when
c0<=c1, DXT3 4-bit alpha nibbles low-first, DXT5 8-entry alpha
table). Levels sit at standard chain offsets (`level_dimensions`
halves by shift, min 1; `level_byte_offset` = 128 + preceding
level sizes; `mip_maps == 0` means level 0 only). Verified
against an independent Python decoder with exact full-image
FNV-1a checksums: level 0 (core `0x35598445`, Armada
`0x3845a8c2`) and deeper levels (core L1 `0x2ea37165`, L2
`0xdc954658`; Armada L1 `0x8efa4c1d`, L5 `0xfdbc6d4c`, L11
`0x220d65ec`).
Discrepancy (recorded, unresolved): the extracted files carry
trailing bytes beyond header+chain (+32/+20) and store
pitch-or-linear-size as 0, so file size is not claimed to equal
128 + chain length.

## MTL (`mtl.rs`)

XML-subset scanner for CryEngine materials: root `<Material>`
attributes (Shader, Diffuse/Specular/Emissive triplets, Opacity,
Shininess, MtlFlags) and `<Texture Map File>` references.
Unknown elements/attributes ignored (matching the permissive
dialect); malformed numbers are typed errors.

Differential: `Editor/Materials/default_rope.mtl` (Illum
shader, unit diffuse, shininess 10, one Diffuse texture).

## `.pak` archives (`pak.rs` + `inflate.rs`)

The game's `.pak` files are standard ZIP containers (verified
with Python `zipfile`): this reader parses the central directory
(sized via the EOCD record), extracts entries through their local
headers, and supports stored (method 0) and raw-deflate
(method 8) entries with CRC-32 verification. DEFLATE is
implemented from RFC 1951 in-tree (stored/fixed/dynamic blocks,
canonical Huffman decoding) — no compression dependencies.

Differential: extracted `Game/GameData.pak` — same 5139 entries
as `zipfile`, `Entities/AdvancedDoor.ent` (85 bytes, CRC
`0x20e7186c`) and the 191751-byte dynamic-Huffman
`Libs/Readability/Sound/Kyong.xml` (CRC `0xe41abca5`) extract
byte-exact under CRC verification. Path lookup normalises
backslashes. ZIP64 is supported on both paths: per-entry
extra fields (0x0001, resolved in field order for sentinel
values) and the ZIP64 end-of-directory locator/record when the
classic EOCD carries sentinel counts/sizes (entry sizes and
offsets are u64 internally). Differential: generated
`analysis/fixtures/zip64-sample.zip` (Python `zipfile`
force_zip64) and a crafted sentinel-EOCD archive. Encrypted
entries are typed unsupported errors. Two open modes:
in-memory (`open`, whole archive held) and file-backed
streaming (`open_file`: only the tail window and central
directory are read at open; entry data is seek-read and
CRC-verified on extraction), so multi-hundred-MB archives
need not load whole. File-backed extraction is byte-equal
to memory-backed on the GameData.pak differential.

## CGF models (`cgf.rs`)

Container structure derived empirically from the authorized
extracted assets (Python oracle walks, then pinned in Rust):

- 24-byte header: magic `CryTek\0`, opaque words at +8/+12/+16
  (20 in all samples), chunk count at +20.
- Directory at +24: `count` × 16-byte entries
  `{type, flags, offset, id}` with absolute, increasing offsets;
  first chunk starts right after the directory in samples.
- Each chunk repeats its 16-byte header at its offset; payload
  runs to the next chunk (or EOF).

Validated identically on island brush models, `Plane.cgf`, and a
22-chunk 45 KB `Objects.pak` model (8,760 `.cgf` files there).
Rust differential extracts the brush model through our own
`.pak` reader and pins its 11 chunk types and payload lengths.
Observed types include `0xCCCC0000/000B/000E/0013/0014/0015/
0016/0017/0018`.

Geometry streams (`0xCCCC0016` chunks) are interpreted: payload
= 24-byte header `{0, stream_id, count, stride, 0, 0}` followed
by `count` records of `stride` bytes (`payload_len ==
24 + count*stride` on every sampled stream). Stream ids:
0 positions (f32×3), 1 normals (f32×3), 2 UVs (f32×2),
5 indices (u16), 6 tangents (i16 quads + handedness), and in
CHR files 8 (28-byte records: two position-like f32 triples
in a transformed frame + constant `0x07FFFFFF` word; layout
only, not decoded) and 9 (8-byte skin records
`{u8 bone[4], u8 weight[4]}`, weights summing to 255,
palette-local bone indices — parsed by `skin_weights()` and
applied by `skinned_positions()`; palettes restart per
`0x17` submesh and no ordering derivable from streams/AAFC/
rest geometry is consistent (rest-pose LBS error is vacuous:
every complete mapping is exact at rest). The exact global
bones live in `0xACDC0005` (unified-vertex records: P at +12,
u16 bone[4] in ACDC0000 order at +36, f32 weights at +44
summing to 1) joined via `0xACDC0006` (split→unified u16
map) — `unified_skin()`; palette purity 1.000 on both Harry
files. Stream 8 is the same ±pair record type per split
vertex (its A/B differ from ACDC0005's; semantics unpinned).
Relatedly, `0xAAFC0004` skin lists partition **triangles**,
not vertices (Harry: seq7 = 326 triangle ids, seq9 = 3,923,
union = all 3,924 triangles, 325 shared), and stream 9's
first field correlates with list membership (seq9-only verts
read `(1,0,…255)`, seq7-only verts `(0,0,…255)`); the layout
is pinned (`{u8 bone[4], u8 weight[4]}`, weights sum to 255).
(`0xACDC0004` = per-corner unified ids, `chr_corner_ids()`.) (The
older Objects.pak `.caf` generation is now parsed
(`parse_old_caf()`: 20-byte header, directory at header word
+16, rotated `{id, type, flags, offset}` entries; track
payloads `{count, bone_crc}` + 28-byte records
`{time_ticks, position[3], rotation[3]}`; bone names in the
`0xCCCC0005` chunk; exact over all 71 files / 1,552 tracks,
1546 CRC-joined — euler order and the 4800 ticks/sec scale
inferred, not runtime-verified.)
Identified from `Plane.cgf` (quad: corners, +Z normals, unit
UVs, indices 0,1,2/2,3,0) and pinned by differential on the
island brush model (24 cuboid positions, 36 indices, unit
normals).

Stream 6 tangents are i16 quads: xyz is the unit tangent scaled
by 32767 (Plane: all `(1,0,0,-1)`; brush: per-face axis tangents
with ±32766/32767 values) and w is ±32767 handedness sign.
`mesh_info()` reads the first `0x17` chunk's words 5/7, which
equal the stream-5/0 counts in every sample (brush 36/24,
Plane 6/4); word 9 as f32 correlates with bounding radius
(brush 7.165 vs corner length 7.166; Plane 2435.1 vs 2434.4)
and is exposed as such with that caveat. `materials()` reads
`0x14` chunks: two leading words (word0 ∈ {0,1,2,16,18} across
1507 sampled chunks, uninterpreted) plus the NUL-terminated
name at payload+8 (brush `editor/objects/grid`; the concrete
model carries ten `concrete_base_rebuilt_*` materials) and a
trailing f32 at payload+276 (`trailing_f32`: 1.0 in 1140
samples, 0.0 in 367 — flag-like, semantics unpinned). Payloads
are invariably 408 bytes in samples. `object_name()` reads the
`0x0B` string at payload+0 (Plane/`Merged` on the brush),
`source_info()` splits the `0x13` payload strings (Plane:
source path, export date, author), and `exporter_version()`
reads the trimmed string at `0x15`+20 (Plane `RCVer:1.4`;
empty on the brush). The `0x00` mesh chunk additionally yields
`bounding_box()`: f32 min/max at payload words 27–32 (bytes
108–132), with header words 2/3 repeating vertex/index counts
and following words referencing stream chunk ids; the rest of
its table is not interpreted. Validated: brush bbox matches
computed stream-0 extremes within 0.01/axis; Plane bbox
(±2208.49, ±1025.85, 0) matches its quad corners. The `0x0E`
"GlobalRange" chunk (present once per file in all 797 sampled
`Objects.pak` models, absent from island brushes) has a fixed
52-byte payload: f32 1/4800 and u32 160 at +0/+4 (constant
across samples), a NUL-terminated name in a 32-byte field at
+8 (always the literal `GlobalRange`), and u32s at +40/+44/+48
(semantics unpinned: +44 ranges 1..6000 with mode 100, +48 is
0) — exposed via `global_range()`. The rare `0x0D` chunk
(39 sampled payloads in character/pose models) parses as a
16-byte header `{word0, count, 0, word3}` (word0 ∈ {6,9,10})
plus `count` records at a derived stride (40 bytes in 37
samples, 36 in the two 52-byte Barnes payloads): an id-like
u32, three f32s near ±1.0, and raw tail words
(`chunk_d_infos()`). Note `Alien_tubePose_01.cgf`'s `0x0D`
directory entry disagrees with its repeated chunk header, so
the strict container parser rejects that file outright. The
`0x05` chunk payload is a NUL-separated bone-name list filling
it exactly (humanoid rigs: 56–90 names — `Pelvis`,
`Bip01 Spine`, fingers, `weapon_bone`, `weaponPos_*`; alien
rig: 84 tentacle/hand bones; fish: `extend01`,
`bbox_extend02`) — exposed via `bone_names()`. Note the
logical `0x05` payload is actually `u32 count` + names at the
directory offset (proven by the `0x03` CRCs below); files
whose `0x05` chunk carries a repeated header have their first
~16 logical bytes overwritten in-file, so `bone_names()`
returns the surviving names there (Harry: 56 starting at
"Pelvis"). Companion `0x03` chunks hold per-bone records at a
152-byte stride (`len = 4 + 152·count` in all 14 sampled
files) — exposed via `bone_records()`: index (= position),
parent (−1 only at record 0), child count, CRC-32 of the bone
name (positional 1:1 match over 449 pooled records), joint
limit pairs (±1e10 = unconstrained), scale-like triplet, and
a rotation-or-marker float block; **no translation field
exists**. Several skeleton-carrying files (reef fish,
trooper_idleVert, Badowsky, nk_soldier, alien tubePose) have
directory/repeated-header mismatches that make the strict
parser reject them; `Harry_Cortez.cgf` (Heads) parses cleanly.
The `0x18` physics chunk
was decomposed further by per-group oracle walks (trooper's
15 groups) plus a fleet census: universal header invariants
(word0 = payload_len − 24, words1–5 zero, word6 = 1) exposed
via `physics_chunk_infos()` (payload length, size word,
minimal-228 flag, and the minimal class's tail word at +224).
A byte-constancy map over all 509 minimal payloads shows
bytes 0..28 and the final word at +224 (always 1) constant,
with zero runs separating varying float regions; f32 triples
at +148/+212 match the `0x00` bbox max in 147/454 samples
(correlation only). Minimal 228-byte payloads (trooper groups
1/3/6, the island brush) embed no positions; most other
trooper groups embed a verbatim copy of the group's stream-0
positions in order — on trooper at offset `162 + 2·verts` with
total `795 + 14·verts` and a fixed 633-byte trailer (one group
is 24 bytes shorter). A 12,974-payload fleet census with an
any-phase copy search superseded the earlier alignment-
limited detector: 3,730 minimal-228, 5,529 embedded
(phase-2 copies at `114 + 2·w24` were previously missed),
3,715 other. Word23 (+92) separates classes (0 minimal,
1 indexed mesh, 4/5/6 primitive-only). The w23=1 layout is
header + A (w24 u16 dedup remap at +113) + B (w25 u16
triangle permutation, or the verbatim copy for embedded)
+ postAB region (16 B header + 12-byte-periodic records,
still undecoded). "Other"-class payloads embed no positions
by design for full-mesh files — the physics mesh is defined
by reference via A/B (scattered-subset and transform
hypotheses falsified: 0 bit-exact hits in 51/53 sampled
files). Exposed via `class_word23`, `subheader`,
`dedup_remap`, `tri_permutation`, `post_ab_offset`. Pre-region words 11..15 are a unit quaternion
in every sampled payload across classes (identity on the
brush, (±0.5)⁴ on a minimal trooper group; exposed as
`quaternion`). For minimal payloads, words 15..17 equal the
`0x00` bbox center in sampled brushes (`minimal_center`;
embedded subtypes diverge there), words 8..10 are the
principal inertia diagonal at density 1 in the body frame
(`minimal_words8_10`: exact box-formula values
`V/12·(y²+z², x²+z², x²+y²)` as a set on 103 sampled
island-brush minimal payloads, permuted by the words11..14
quaternion on 90°-rotated brushes — see
`inertia_tensor_world()`; box-vs-true-mesh integration
indistinguishable on the minimal corpus), and
word18 (`minimal_word18`) equals the bbox
volume for box-like brushes while sitting at or below it
fleet-wide (524/552 within tolerance, ratios to ~0.03) —
consistent with enclosed mesh volume. The embedded trailer (633 bytes on the trooper
subclass, 609 for one group) is reported as
`embedded_trailer_len` with its leading triples exposed
(`embedded_trailer_triples`): the first 360 bytes are 30 f32
triples with only 9 unique points (8 box-like corners + the
origin, local coordinates — near stream-0 points but neither
vertices nor face centroids; quaternion rotation moves them
farther), over a mostly-constant template remainder whose
layout was mapped this round: thirteen `0x01` bytes at +360,
a constant float block around +396..424 (incl. −1.0 entries),
then 12-byte records from +460 (`{u8 1, u8 count, u32 0,
i16×3 quantized vector}` with 127-packed components, counts
0/4/6/10/8/8/2/4 on trooper group 0 — semantics unpinned),
a per-group float block at +557..617, and tail words 2/4 near
+622. Semantics beyond this layout remain unpinned.

Multi-mesh files repeat a group pattern per piece:
`0x17` declaration (58–88-byte payloads; word1 is 2 in the
trooper sample vs 1 in single-mesh files), five `0x16`
streams whose counts match the declaration, `0x18`, `0x00`,
and a trailing `0x0B` piece name (`trooper_debris_pieces_NN`),
followed by a helper section of alternating `0x01` chunks
(uniform-scale words 5.666 observed, uninterpreted) and `0x0B`
names. `mesh_groups()` splits at each declaration (group ends
at its `0x0B` name chunk inclusive) and group-scoped
positions/indices/bounding-box accessors stay within the
group range; group order is file order (counts are
non-monotonic on the trooper model — submeshes, not claimed
as LOD levels).

## Level XML (`level.rs`)

Text descriptors inside level `.pak` archives, parsed with the
same bounded tag/attribute scanner style as `.mtl`:

- `parse_level_info`: `<LevelInfo SandboxVersion Name
  HeightmapSize>` + `<Missions><Mission Name Description>`.
- `parse_level_data`: `<LevelInfo>` terrain parameters
  (creation date, heightmap size/unit/max-height, water level,
  terrain sector size) and `<SurfaceTypes>` — each
  `<SurfaceType>` (detail texture/scales/material, project
  axis) with nested `<VegetationGroup Id GUID>` children.
- `parse_mission`: `<Mission Name Description CGFCount>` plus
  generic `<Environment>` child elements with attributes
  (Fog/Terrain/EnvState/SkyBox/Ocean/… preserved verbatim).

Differential (through our own `.pak` reader on
`Levels/island/level.pak`): levelinfo parses to island/4096/
Mission0; leveldata yields water level 100, sector 64, 15
surface types and 38 vegetation groups (first
`plains_grass_green`, group 51 GUID pinned); mission0 yields
CGFCount 697 and the 9 environment elements with Fog
ViewDistance 11000. Binary level payloads (`heightmap.dat` samples,
`.bai` navigation meshes, brush placements, `brush.lst`)
are not parsed — except the heightmap header below.

`terrain/heightmap.dat` header (`heightmap.rs`): u32 version
word (22 in all samples), u32 total file size (always equals
the actual length), heightmap size, unit size, sector size,
size/32 subdivisions, f32 height scale (1/64, core 1/256),
f32 water level, u32 max height, reserved word, and the
NUL-terminated vegetation-layer path at +40. Cross-validated
on all 11 shipped levels (sizes 1024–4096; fleet anomaly:
max-height word 0 with 1000 in the reserved word, exposed
raw). After the header come three named-record arrays (parsed
by `parse_heightmap_sections()`, exact walks on island/core):
S1 — 1024 records × 332 B at +40 (name[256] + 76 B tail;
island: 128 named + 893 identical empty templates; core: 0
named, 3 distinct records — vegetation/material descriptors,
**not** height sectors, falsifying the earlier sector-record
interpretation); a `count_a` u32 at +340004 (doubling as S1's
last tail word) + zero word; section A — `count_a` × 260 B
named records (last tail = B count); zero separator; section
B — count × 260 B named records (template tails). The sample
region after section B (`after_b_offset`: island 429716,
core 460656) is a quadtree node stream in DFS preorder
(`parse_after_b_nodes()`): 41-byte AABB headers (min/max,
flag, min-height, height-scale, samples-per-side, footer
word), u16 column-major leaf samples decoding as
`minH + raw·scale` over edge-inclusive n×n grids (n=33 at
full 2 m resolution per 64 m sector, coarser LODs elsewhere;
inter-sector edge continuity verified sub-centimetre), and
footers ending in u32 5. Node size is exactly
`41 + 2·n² + 24 + u37` (island: 21,845 nodes, zero resyncs;
core's 66/74-byte records are internal/n=2-leaf instances).
Plain-grid and per-sector-zlib decodes were falsified
(core's only zlib streams sit in a later Voxel section);
fleet's layout differs (260-byte cadence from +44). Footer
float semantics and world-axis handedness remain unpinned.

`.bai` navigation files (`bai.rs`) contain multiple sections
with different record layouts. The first section of
`areasmission0.bai` is pinned: an 8-byte header `{u32 word0
(18 on island, semantics unpinned), u32 count (1089)}`, then
`count` records of `{u32 name_len, name, u32 point_count,
point_count × f32x3}`. Walking all 1089 records lands exactly
at offset 316031 of 366142, where the next section (navigation
modifiers, `AINavigationModifier14` names) begins — proving
word1 is the record count. Deep records carry long combined
names (`ForbiddenArea873+CFA1989+…`). The modifier section
that follows parses as a u32 section word (19 on island/core;
55/78/48 on mine/ice/harbor, semantics unpinned) plus
consecutive `AINavigationModifier*` records with a 42-byte
post-name header `{[u32;4] (0,0,2|3,0), u8, f32×4 params, u32,
u8, u32 count}` then f32×3 points. Both u8s are 0 and
`params[2] − params[3] == params[0]` in all 16 island+core
samples; the u32 at post-name+33 runs 0..=14 on island. The
walk consumes 15 island records and stops at the next section
(`AI_Navigation_area`); core has 1 record. The section is in
fact unified: its leading u32 is a record count (19 on
island/core, 55 on mine) and every record shares the header
layout above, with `header_words[0]` a type word (0 for the
modifiers; 1–6 for `AI_Nav_Modifier_*`, `Boat_Navigation`,
`WaterNavigation`, mine's `..._Flight`/`..._Triangulation`,
etc.), the post-name+33 u32 the sequential record index, and
byte37 a flag (1 on two mine records). `parse_nav_section`
walks all of them exactly (island ends at 320546 where the
next section word 154 begins; core 2403/1; mine 105916/303) —
the earlier mine divergence was the prefix-filtered parser
stopping at a type-6 record. After this section comes a tail
chain (island/mine): an areas tail (u32 count + areas-format
records; 154 island / 303 mine / 1 core), a path section
(header `(0,0,0,count)`, records with 8-byte i32-pair trailers
— `(2,802)` on island `AIPath*`, mostly `(1,-1)`; 15/19), and
a shape section (u32 count, records with 16-byte trailers,
all `(1,342,0,0)` on island; 9/8) ending exactly at EOF.
Core's sections after its 1-record areas tail are a
forcefield-like section (header `(0,38)`, records
`{name, f32×7, u32 count, points}` — the first six floats read
as min/max corner triples in all 38 records, the seventh
varies) and a scout-path section (header `(0,3)`, trailed path
records with `(16,-1)` trailers), ending at a lone zero u32
at EOF.
Sections after this one are not parsed;
`section_end` reports where they begin. Parallel
heightmap probing found uniform 332-byte sector records on
core (1024 records, template headers) but the sample encoding
inside them (and island's variable records) remains unpinned.

Road paths (`roadnavmission0.bai`) parse as: 8-byte header
`{u32 word0 (2), u32 word1 (8)}` (semantics unpinned), then
paths of `{u32 name_len, name, u32 count, count × 20-byte
records}` where each record is f32×3 position + 2 trailing
floats (10.0 and 2.5 on every one of the 131 sampled records —
semantics unpinned, exposed raw). The walk consumes the island
file exactly (8 paths, AIPath1–8).

`fnavmission0.bai` parses as: a 32-byte header of 8 words
(word0 = 9 and word7 = node count in all samples; words 1–4
correlate with a 16-unit grid origin/extent in the seven
non-core samples, signed — ascension's word1 is −21 — and are
exposed raw; core's words 5/6 are 16/128 vs 2/8 elsewhere),
then that many fixed 32-byte node records
`{f32 x, f32 y, f32 field2, f32 field3, f32 field4, u32 word5,
i32 link1, i32 link2}`, then a u32 edge count and that many
node-index pairs. The walk lands exactly on EOF in all eight
shipped files (island 2 nodes/1 edge; core 1 node/0 edges;
ascension 92,272 nodes/215,265 edges). Node fields beyond x/y
are unpinned: word2 is usually 0.0 (occasionally a float just
below word3), word3 is height-like (smooth between neighbours),
word4 is 24.0 for most nodes (384.0 on core's single node),
word5 ∈ {2,4,8,18,20,24}, links are −1 or a valid index at
planar distance 0 or ~5.7 and never appear in the edge list;
edge pairs are valid indices at planar distance ≤ 16·√2.

Real-file tests skip-with-log when the extracted game is absent
(`../../../extracted/...` relative to the core crate); synthetic
tests always run.
