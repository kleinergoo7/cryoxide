//! CryEngine `.cgf` model container parser (legacy compatibility).
//!
//! Structure derived empirically from the authorized extracted
//! game assets and cross-validated across brush models
//! (`Game/Levels/island/level.pak`), `Plane.cgf`, and larger
//! models in `Objects.pak` (Python oracle walks in analysis):
//!
//! - 24-byte header: magic `CryTek\0` (7 bytes) + opaque words,
//!   with the version-like word at +16 (20 in all samples) and
//!   the chunk count at +20.
//! - Chunk directory: `count` entries of 16 bytes at +24:
//!   `{type: u32, flags: u32, offset: u32, id: u32}` with
//!   absolute file offsets in increasing order.
//! - Each chunk repeats its 16-byte header at its offset,
//!   followed by payload extending to the next chunk (or EOF).
//!
//! Geometry streams live in `0xCCCC0016` chunks: a 24-byte
//! stream header `{0, stream_id, count, stride, 0, 0}` followed
//! by `count` records of `stride` bytes (validated:
//! `payload_len == 24 + count*stride` on all sampled files).
//! Stream ids observed: 0 = positions (f32x3), 1 = normals
//! (f32x3), 2 = UVs (f32x2), 5 = indices (u16), 6 = tangents
//! (16-byte records, not interpreted here). `0xCCCC0017`
//! chunks are MeshSubsets: a 16-byte header `{flags, count,
//! 0, 0}` (word1 = subset count) followed by `count` 36-byte
//! records (see `MeshSubset`); `payload_len == 16 + 36*count`
//! in all sampled files. Other chunk payloads (materials/
//! source info) are exposed raw, not interpreted.

use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CgfChunk {
    pub chunk_type: u32,
    pub flags: u32,
    pub offset: u32,
    pub id: u32,
    /// Payload length after the repeated 16-byte chunk header.
    pub payload_len: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CgfFile {
    /// Header words at +8, +12, +16 (opaque; +16 is 20 in samples).
    pub header_words: [u32; 3],
    pub chunks: Vec<CgfChunk>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CgfError {
    Truncated,
    BadMagic,
    ChunkCountTooLarge(u32),
    BadChunkOffset(u32),
    HeaderMismatch(u32),
    StreamLayout(usize),
    UnsupportedStream(u32),
}

/// One `0xCCCC0016` vertex-stream chunk header.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VertexStream {
    pub stream_id: u32,
    pub count: u32,
    pub stride: u32,
    pub chunk_index: usize,
}

/// Chunk type carrying vertex streams.
pub const CHUNK_STREAM: u32 = 0xCCCC_0016;
/// MeshSubsets chunk: 16-byte header `{flags, count, 0, 0}`
/// + `count` 36-byte subset records (see `MeshSubset`).
/// Words 5/7 of the payload track the first subset's
/// num_indices/num_vertices (see `MeshInfo`).
pub const CHUNK_MESH_INFO: u32 = 0xCCCC_0017;
/// Chunk type carrying a material name string at payload+8.
pub const CHUNK_MATERIAL_NAME: u32 = 0xCCCC_0014;
/// Chunk type carrying the exporter version string at payload+20.
pub const CHUNK_EXPORTER_INFO: u32 = 0xCCCC_0015;
/// Mesh chunk whose words 27..33 are the f32 bounding-box
/// min/max (validated against stream-0 vertex extremes).
pub const CHUNK_MESH: u32 = 0xCCCC_0000;
/// Chunk type carrying the object name string at payload+0.
pub const CHUNK_OBJECT_NAME: u32 = 0xCCCC_000B;
/// Chunk type carrying source file/date/author strings.
pub const CHUNK_SOURCE_INFO: u32 = 0xCCCC_0013;
/// "GlobalRange" chunk: fixed 52-byte payload in all 797
/// sampled `Objects.pak` models (absent from island brushes).
pub const CHUNK_GLOBAL_RANGE: u32 = 0xCCCC_000E;
/// Physics/collision chunk (internals largely unresolved; see
/// `PhysicsChunkInfo` for the verified header invariants).
pub const CHUNK_PHYSICS: u32 = 0xCCCC_0018;
/// Rare chunk (39 sampled payloads, character/pose models):
/// 16-byte header `{word0, count, 0, word3}` + `count` fixed
/// records (40-byte stride in 37 samples, 36 in two 52-byte
/// samples); record semantics unpinned beyond observation.
pub const CHUNK_D: u32 = 0xCCCC_000D;
/// Bone-name list chunk: the payload is a sequence of
/// NUL-terminated bone names filling it exactly (sampled:
/// humanoid rigs — `Pelvis`, `Bip01 Spine`, …; fish rigs —
/// `extend01`, `bbox_extend02`). Companion `0x03` chunks hold
/// per-bone records at a 152-byte stride (see `bone_records`).
pub const CHUNK_BONE_RECORDS: u32 = 0xCCCC_0003;
/// CHR bone-name records: 32-byte header + N×584-byte records,
/// name at record+312, its CRC-32 at record+0 (573/573 files
/// satisfy `(len−32) % 584 == 0` in the census).
pub const CHUNK_CHR_BONE_NAMES: u32 = 0xACDC_0000;
/// CHR bone records: 32-byte header + N×152-byte records in
/// the CGF `0x03` field layout (same N as `0xACDC0000`).
pub const CHUNK_CHR_BONE_RECORDS: u32 = 0xACDC_0001;
/// CHR unified-vertex skinning table: 32-byte zero header +
/// N×64-byte records `{f32 A[3], f32 P[3], f32 B[3] (B = 2P−A),
/// u16 bone[4] (ACDC0000 order), f32 weight[4] (sum 1), u32
/// sentinel}` over unified (deduplicated) vertices; payload
/// `32 + 64·N` in all 573 census files. Semantics of the A/B
/// pair are unresolved; P/bones/weights are exact.
pub const CHUNK_CHR_UNIFIED_SKIN: u32 = 0xACDC_0005;
/// CHR split→unified vertex map: one u16 unified-vertex id per
/// stream-0 vertex (`2·n_verts` bytes in 568/573 files).
/// Joining `ACDC0006` → `ACDC0005` yields exact per-vertex
/// bone indices (per-submesh×slot-0-palette purity 1.000 on
/// both Harry pivots in the oracle probe; globally-grouped
/// dominant palettes mix submeshes and are not pure).
pub const CHUNK_CHR_SPLIT_MAP: u32 = 0xACDC_0006;
/// CHR original triangle corners: one u16 unified-vertex id
/// per stream-5 corner (`2·n_indices` in 564/573 files;
/// triangles shuffled within submeshes vs stream 5).
pub const CHUNK_CHR_CORNER_IDS: u32 = 0xACDC_0004;
/// Facial morph targets (`ACDC0002`): global u32 target count, then per
/// target `[u32=9][u32 name_len][u32 pos_count][u32 normal_count]
/// [name bytes][pos_count + normal_count records]`, each record
/// `[u32 vertex_index][f32 dx, dy, dz]`. Verified by exact walk to EOF
/// on Harry_Cortez.chr (89 targets, e.g. `#Blowing_cheeks`,
/// `#Jaw_dropper_01`, `#Tongue_up`). The second record group is treated
/// as normal deltas (consistent counts, semantics inferred).
pub const CHUNK_CHR_MORPH_TARGETS: u32 = 0xACDC_0002;

/// One facial morph target: sparse vertex position deltas plus a second
/// record group interpreted as normal deltas.
#[derive(Debug, Clone, PartialEq)]
pub struct MorphTarget {
    pub name: String,
    pub deltas: Vec<(u32, [f32; 3])>,
    pub normal_deltas: Vec<(u32, [f32; 3])>,
}
/// CAF animation track chunk (same type id as `CHUNK_D`):
/// 16-byte header `{name_crc32, u16 rot_count, u16 trans_count,
/// u8 rot_type, u8 rot_time_code, u8 trans_type, u8 own_times,
/// u32 trans_time_code}` + key sections. Rotation type 5 keys
/// are 48-bit smallest-three quaternions; type 8 keys are raw
/// 8-byte records (semantics unpinned, passed through).
pub const CHUNK_CAF_TRACK: u32 = CHUNK_D;
/// Per-bone skin vertex lists (CHR): payload is
/// `{u32 sequential_id, f32x3, f32x3, u32 count, u16[count]}`
/// with `len == 32 + 2·count` in all 8,450 census chunks; the
/// two vector triples read as per-bone bounds (semantics
/// beyond layout unpinned).
pub const CHUNK_SKIN_LIST: u32 = 0xAAFC_0004;
pub const CHUNK_BONE_NAMES: u32 = 0xCCCC_0005;
pub const STREAM_POSITIONS: u32 = 0;
pub const STREAM_NORMALS: u32 = 1;
pub const STREAM_UVS: u32 = 2;
pub const STREAM_INDICES: u32 = 5;
pub const STREAM_TANGENTS: u32 = 6;

/// Mesh declaration counts from the first `0x17` chunk.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MeshInfo {
    pub index_count: u32,
    pub vertex_count: u32,
    /// Word 1 of the declaration chunk, exposed raw. In
    /// sampled files this is the `0x17` MeshSubsets count
    /// (word1 of the subset header; 1 in single-subset
    /// samples, 2 in the multi-subset `Alien_tubePose_01`
    /// sample — see `CgfFile::subsets`).
    pub declaration_word1: u32,
    /// Word 9 as f32. In all sampled files this equals the
    /// maximum vertex distance from the origin (bounding radius
    /// correlation: brush 7.165 vs corner length 7.166, Plane
    /// 2435.1 vs corner 2434.4) — interpreted as bounding radius.
    pub bounding_radius: f32,
}

/// One mesh subset from a `0xCCCC0017` (MeshSubsets) chunk:
/// a 36-byte record following the 16-byte chunk header
/// `{flags, count, 0, 0}`. The integer fields are `i32` in
/// the file; `CgfFile::subsets` rejects negative values with
/// `StreamLayout` rather than wrapping them into `u32`.
/// `material_id` indexes `effective_material_names`.
/// Word5 of the chunk payload equals the first subset's
/// `num_indices` when count >= 1 (likewise word7 =
/// `num_vertices`, word9 as f32 = `radius`; see `MeshInfo`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MeshSubset {
    pub first_index: u32,
    pub num_indices: u32,
    pub first_vertex: u32,
    pub num_vertices: u32,
    pub material_id: u32,
    pub radius: f32,
    pub center: [f32; 3],
}

/// One mesh group: a `0x17` declaration plus its following
/// stream/`0x18`/`0x00`/`0x0B` chunks (multi-mesh files repeat
/// this pattern per piece; LOD ordering is not claimed).
#[derive(Debug, Clone, PartialEq)]
pub struct MeshGroup {
    pub info: MeshInfo,
    /// Chunk index range `[start, end)` covering the group.
    pub chunk_range: std::ops::Range<usize>,
    /// Trailing `0x0B` name inside the group, if present.
    pub object_name: Option<String>,
}

/// One `0x14` material chunk (`MTL_NAME_CHUNK_DESC_0800` in the
/// CryENGINE2 SDK, CryHeaders.h): `nFlags` (word0: 1=multi-material
/// root, 2=sub-material, 0x10=SH ambient, 0x12=sub+ambient),
/// `nFlags2` (word1), name in a 128-byte field at +8,
/// `nPhysicalizeType` (physicalize_type, +136), submaterial count (word35)
/// + chunk ids (words 36.., capacity 32), advanced-data chunk id
/// (word68, +272) and `sh_opacity` (f32 at +276, word69: the
/// spherical-harmonics opacity — 1.0 on ambient/sub leaves, 0.0 on
/// roots/placeholders; measured 8,494 chunks). Payloads are a
/// fixed 408 bytes (16B chunk header excluded here: 8+128+4+4+
/// 128+4+4+128 = 408).
#[derive(Debug, Clone, PartialEq)]
pub struct MaterialInfo {
    pub word0: u32,
    pub word1: u32,
    /// Directory id (`CgfChunk::id`) of this `0x14` chunk;
    /// library roots reference children by this id (see
    /// `submaterial_ids` / `effective_material_names`).
    pub chunk_id: u32,
    pub name: String,
    /// Spherical-harmonics opacity (`sh_opacity`, f32 at +276).
    pub sh_opacity: f32,
    /// `nPhysicalizeType` (physicalize_type at +136): how the material's
    /// geometry is physicalized (0 on roots; −1 on some leaves).
    pub physicalize_type: u32,
    /// Advanced-data chunk id (word68 at +272; 0 when absent).
    pub advanced_data_chunk_id: u32,
    /// Submaterial chunk ids for multi-material roots
    /// (word0 == 1): word35 holds the count n, words 36..36+n
    /// the non-root material chunk ids in order (word0=18
    /// leaves and word0=2 placeholders alike; verified on
    /// Hunter: [5,6,7,8,9] after count 5 — all placeholders;
    /// Human Harry cortez: 16 ids 6..21). Empty for other
    /// word0 classes.
    pub submaterial_ids: Vec<u32>,
}

/// The `0x0E` "GlobalRange" chunk (52-byte payload in all 797
/// sampled `Objects.pak` models): leading f32 (constant
/// 1/4800 across samples), word at +4 (160 across samples),
/// name string in a 32-byte field at +8 (the literal
/// `"GlobalRange"` across samples), and three trailing words
/// at +40/+44/+48 whose semantics are unpinned (+44 ranges
/// 1..6000 with mode 100; +48 is 0 in samples).
#[derive(Debug, Clone, PartialEq)]
pub struct TimingInfo {
    /// Seconds per tick (`SecsPerTick`).
    pub secs_per_tick: f32,
    /// Ticks per frame (`TicksPerFrame`).
    pub ticks_per_frame: i32,
    /// Global range name (32-byte field; `"GlobalRange"` in samples).
    pub name: String,
    /// Range start tick.
    pub range_start: i32,
    /// Range end tick.
    pub range_end: i32,
    /// Number of sub-range records following the header chunk.
    pub sub_ranges: i32,
}

/// Backwards-compatible alias for the timing chunk info.
pub type GlobalRangeInfo = TimingInfo;

/// Verified header facts about one `0x18` physics chunk.
/// Universal across all sampled payloads: word0 =
/// payload_len − 24, words 1..5 are zero, word6 is 1. Beyond
/// that the payload has subtype-dependent structure (fleet
/// census over 12,974 payloads, any-phase embedded search:
/// 3,730 minimal-228, 5,529 embedding a verbatim copy of the
/// group's stream-0 positions at `114 + 2·w24`, 3,715 other
/// (indexed mesh by reference + postAB records) — the trooper
/// subclass fits `len = 795 + 14·verts` with positions at
/// `162 + 2·verts`, trailer 633 B). For the
/// minimal class (509 sampled payloads), bytes 0..28 and the
/// final u32 at +224 are constant (the latter always 1);
/// f32 triples at +148/+212 equal the `0x00` bounding-box max
/// in 147 of 454 sampled minimal payloads (correlation only).
#[derive(Debug, Clone, PartialEq)]
pub struct PhysicsChunkInfo {
    pub payload_len: usize,
    /// Payload word0 (equals `payload_len - 24` in samples).
    pub size_word: u32,
    /// `MESH_PHYSICS_DATA_CHUNK_DESC_0800` fields (SDK
    /// CryHeaders.h): physics payload size in bytes following
    /// the 24-byte post-header struct (`nDataSize` == word0).
    pub n_data_size: u32,
    /// Header `nFlags` (word1; 0 in samples).
    pub n_flags: u32,
    /// Header `nTetrahedraDataSize` (word2; 0 in samples).
    pub n_tetrahedra_data_size: u32,
    /// Header `nTetrahedraChunkId` (word3; 0 in samples).
    pub n_tetrahedra_chunk_id: u32,
    /// Header `reserved[2]` (words4..5; 0 in samples).
    pub reserved: [u32; 2],
    /// The minimal payload class: exactly 228 bytes.
    pub is_minimal_228: bool,
    /// Word at payload+224 for minimal payloads (always 1 in
    /// the 509 sampled minimal payloads); `None` otherwise.
    pub minimal_tail_word: Option<u32>,
    /// Offset of the embedded verbatim stream-0 position copy
    /// for payloads of the embedded class (the group's first
    /// vertex triple found at any byte offset with following
    /// triples matching in order — copies start at
    /// `114 + 2·subheader[0]` in 98.4% of the single-group
    /// census, which is 2 mod 4 for even word24); `None` for
    /// minimal and other payloads.
    pub embedded_offset: Option<usize>,
    /// Class word at payload+92 (word23): 0 = minimal-228,
    /// 1 = indexed mesh (embedded copy or other: dedup remap +
    /// triangle permutation + postAB region), 4/5/6 =
    /// primitive-only payloads (180/200 B, no mesh section).
    /// `None` for payloads shorter than 96 bytes.
    pub class_word23: Option<u32>,
    /// Subheader words 24..28 at payload+96 when present
    /// (w24 = dedup-remap entry count, w25 = triangle
    /// permutation entry count, w26/w27 uninterpreted
    /// (w26 ∈ 2..12, w27 ∈ {32,64,128} in the census)).
    pub subheader: Option<[u32; 4]>,
    /// Dedup remap ("A" section for class_word23 == 1):
    /// w24 u16s at payload+113 mapping each split vertex to a
    /// canonical stream-0 index (unique count equals the
    /// deduplicated position count in full-mesh files).
    /// Empty when the layout does not fit.
    pub dedup_remap: Vec<u16>,
    /// Triangle permutation ("B" section, class_word23 == 1
    /// without an embedded copy): w25 u16s at
    /// `114 + 2·w24` permuting triangle ids. Empty for
    /// embedded/minimal payloads.
    pub tri_permutation: Vec<u16>,
    /// Offset where the postAB region begins (other class:
    /// `114 + 2·w24 + 2·w25`; embedded: end of the copy).
    /// `None` for minimal/primitive payloads.
    pub post_ab_offset: Option<usize>,
    /// Number of consecutive stream-0 triples matched at
    /// `embedded_offset` (0 when `embedded_offset` is `None`).
    pub embedded_vertex_count: usize,
    /// Bytes after the embedded positions copy
    /// (`payload_len - embedded_offset - 12*embedded_vertex_count`
    /// when present; 633 for most trooper-subclass payloads,
    /// 609 for one). `None` when no embedded copy was found.
    pub embedded_trailer_len: Option<usize>,
    /// Quaternion-like f32 quad at payload words 11..15
    /// (unit norm in every sampled payload across classes:
    /// identity on the island brush, (±0.5)⁴ on a minimal
    /// trooper group, general unit quaternions elsewhere);
    /// `None` only for payloads shorter than 60 bytes.
    pub quaternion: Option<[f32; 4]>,
    /// F32 triple at payload words 8..11 for minimal payloads:
    /// principal moments of inertia (density 1) **in the body
    /// frame** — verified exact against the box formula
    /// `V/12·(y²+z², x²+z², x²+y²)` as an unordered set on
    /// 103 sampled island-brush minimal payloads (e.g.
    /// (144.5, 1775.4, 1796.9) for a 13.76×3.03×2.61 box of
    /// volume 108.6); the `quaternion` field (words 11..15,
    /// (x,y,z,w)) rotates body→world, so 90°-rotated brushes
    /// store permuted components. Whether the exporter
    /// integrates the true mesh or the bbox box is
    /// indistinguishable on the minimal-class corpus (no
    /// non-box minimal payloads in the island/Objects scan).
    /// `None` for non-minimal.
    pub minimal_words8_10: Option<[f32; 3]>,
    /// F32 triple at payload words 15..18 for minimal payloads
    /// (equals the `0x00` bounding-box center in sampled
    /// brushes). `None` for non-minimal payloads.
    pub minimal_center: Option<[f32; 3]>,
    /// Leading f32 triples of the embedded trailer (first
    /// `min(trailer_len, 360)` bytes as f32x3). On the trooper
    /// subclass these are 30 entries with 9 unique points
    /// (8 box-like corners + the origin) in mesh-local
    /// coordinates — near but not equal to stream-0 vertices.
    /// Empty when no embedded copy was found.
    pub embedded_trailer_triples: Vec<[f32; 3]>,
    /// F32 at payload word 18 for minimal payloads. Equals the
    /// `0x00` bounding-box volume for box-like brushes and is
    /// at most the bbox volume in the fleet survey (524/552
    /// within tolerance; ratios down to ~0.03 on spiky meshes)
    /// — consistent with enclosed mesh volume, exposed raw.
    /// `None` for non-minimal payloads.
    pub minimal_word18: Option<f32>,
}

impl PhysicsChunkInfo {
    /// World/file-frame inertia tensor (row-major 3×3) for
    /// minimal payloads: `R · diag(words8..10) · Rᵀ` with `R`
    /// from `quaternion` ((x,y,z,w), body→world). Verified
    /// against the 103-brush census (permutations at 90°
    /// quaternions match exactly). `None` when either the
    /// diagonal or quaternion is absent.
    pub fn inertia_tensor_world(&self) -> Option<[f32; 9]> {
        let d = self.minimal_words8_10?;
        let [x, y, z, w] = self.quaternion?;
        let n2 = x * x + y * y + z * z + w * w;
        if !(n2 > 0.0) || !n2.is_finite() {
            return None;
        }
        let (x, y, z, w) = (x / n2.sqrt(), y / n2.sqrt(), z / n2.sqrt(), w / n2.sqrt());
        // Rotation matrix body->world from unit quaternion.
        let r = [
            1.0 - 2.0 * (y * y + z * z), 2.0 * (x * y - z * w), 2.0 * (x * z + y * w),
            2.0 * (x * y + z * w), 1.0 - 2.0 * (x * x + z * z), 2.0 * (y * z - x * w),
            2.0 * (x * z - y * w), 2.0 * (y * z + x * w), 1.0 - 2.0 * (x * x + y * y),
        ];
        let mut out = [0.0f32; 9];
        for i in 0..3 {
            for j in 0..3 {
                let mut s = 0.0f32;
                for k in 0..3 {
                    s += r[i * 3 + k] * d[k] * r[j * 3 + k];
                }
                out[i * 3 + j] = s;
            }
        }
        Some(out)
    }
}

/// One `0x0D` record: an id-like leading word, three f32s
/// (near ±1.0 in most samples — sign/scale-like, unpinned),
/// and the remaining record words raw. Record stride is 40
/// bytes in 37 of 39 sampled payloads and 36 in two 52-byte
/// samples; semantics beyond the layout are unpinned.
#[derive(Debug, Clone, PartialEq)]
pub struct ChunkDRecord {
    pub id_word: u32,
    pub floats: [f32; 3],
    pub tail_words: Vec<u32>,
}

/// One `0x0D` chunk: header words `(word0, count, 0, word3)`
/// in samples (word0 ∈ {6, 9, 10}, word2 always 0) plus its
/// records at the derived stride.
#[derive(Debug, Clone, PartialEq)]
pub struct ChunkDInfo {
    pub header_words: [u32; 4],
    pub record_stride: usize,
    pub records: Vec<ChunkDRecord>,
}

/// One `0x03` per-bone record (152 bytes = 38 words). Verified
/// across 449 pooled records in 14 files: `index` equals the
/// record position, `parent` is −1 only for record 0 and
/// otherwise `< index`, `child_count` equals the number of
/// records naming it as parent, and `name_crc32` is the IEEE
/// CRC-32 of the bone's name in the companion `0x05` list
/// (positional 1:1 match in all 14 files). `limits` are three
/// low/high f32 pairs (±1e10 = unconstrained sentinel in
/// samples); `matrix_or_marker` is a rotation matrix in a
/// minority of records and a `w29 = 100.0` marker group in
/// others — exposed raw. No translation field exists.
#[derive(Debug, Clone, PartialEq)]
pub struct BoneRecord {
    pub index: u32,
    pub parent: i32,
    pub child_count: u32,
    pub name_crc32: u32,
    /// 32-byte field at record+16 (zero except one sampled
    /// record holding an ASCII parameter string).
    pub name_field: [u8; 32],
    /// Word 12: strictly increasing sequence where present,
    /// else −1 (semantics unpinned).
    pub sequential_id: i32,
    /// Word 13: small int 0..7 or −1 (semantics unpinned).
    pub tag: i32,
    /// Words 14..19: three low/high limit pairs.
    pub limits: [f32; 6],
    /// Words 20..22: zero in 448/449 sampled records.
    pub reserved_words: [u32; 3],
    /// Words 23..25: near (1,1,1) in active records.
    pub scale: [f32; 3],
    /// Words 26..28: fractions in [0,1] (semantics unpinned).
    pub fractions: [f32; 3],
    /// Words 29..37: 3×3 rotation or marker group, raw.
    pub matrix_or_marker: [f32; 9],
}

/// One `0xAAFC0004` skin list (CHR): sequential id, two
/// bound-like f32 triples, and the bone's vertex indices.
#[derive(Debug, Clone, PartialEq)]
pub struct SkinList {
    pub sequential_id: u32,
    pub bounds_a: [f32; 3],
    pub bounds_b: [f32; 3],
    pub vertex_indices: Vec<u16>,
}

/// One CAF rotation key: a decoded smallest-three quaternion
/// `(x, y, z, w)` (type 5) or a raw 8-byte record (type 8,
/// semantics unpinned).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum CafRotationKey {
    SmallestThree([f32; 4]),
    Raw8([u8; 8]),
}

/// One CAF animation track (`0xCCCC000D` chunk): rotation keys
/// + times and translation keys + times (shared with rotation
/// times when the track's own-times flag is 0 — census-verified
/// `a == b` in that case). Times are absolute ticks matching
/// the file's `0x0E` start/end words.
#[derive(Debug, Clone, PartialEq)]
pub struct CafTrack {
    pub name_crc32: u32,
    pub rotations: Vec<CafRotationKey>,
    pub rotation_times: Vec<u32>,
    pub translations: Vec<[f32; 3]>,
    pub translation_times: Vec<u32>,
}

/// Exact CHR skinning joined from `0xACDC0005`/`0xACDC0006`
/// (see `CgfFile::unified_skin`): per-stream-0-vertex bone
/// indices (ACDC0000 order) + weights, plus the deduplicated
/// unified-vertex positions.
#[derive(Debug, Clone, PartialEq)]
pub struct UnifiedSkin {
    pub unified_positions: Vec<[f32; 3]>,
    pub bones: Vec<[u16; 4]>,
    pub weights: Vec<[f32; 4]>,
}

impl CafTrack {
    /// Interpolated rotation (quaternion slerp) at `tick` over
    /// smallest-three keys; clamps outside the keyed range.
    /// `None` when the track has no type-5 rotation keys
    /// (absent section or raw type-8 keys).
    pub fn rotation_at(&self, tick: u32) -> Option<[f32; 4]> {
        let quats: Vec<[f32; 4]> = self
            .rotations
            .iter()
            .map(|r| match r {
                CafRotationKey::SmallestThree(q) => Some(*q),
                CafRotationKey::Raw8(_) => None,
            })
            .collect::<Option<Vec<_>>>()?;
        if quats.is_empty() || quats.len() != self.rotation_times.len() {
            return None;
        }
        let times = &self.rotation_times;
        if tick <= times[0] {
            return Some(quats[0]);
        }
        let last = quats.len() - 1;
        if tick >= times[last] {
            return Some(quats[last]);
        }
        let seg = times.partition_point(|&t| t <= tick) - 1;
        let (t0, t1) = (times[seg], times[seg + 1]);
        let alpha = (tick - t0) as f32 / (t1 - t0) as f32;
        Some(slerp(quats[seg], quats[seg + 1], alpha))
    }

    /// Interpolated translation (lerp) at `tick`; clamps
    /// outside the keyed range. `None` when no translation keys.
    pub fn translation_at(&self, tick: u32) -> Option<[f32; 3]> {
        if self.translations.is_empty() || self.translations.len() != self.translation_times.len() {
            return None;
        }
        let times = &self.translation_times;
        if tick <= times[0] {
            return Some(self.translations[0]);
        }
        let last = self.translations.len() - 1;
        if tick >= times[last] {
            return Some(self.translations[last]);
        }
        let seg = times.partition_point(|&t| t <= tick) - 1;
        let (t0, t1) = (times[seg], times[seg + 1]);
        let alpha = (tick - t0) as f32 / (t1 - t0) as f32;
        let (a, b) = (self.translations[seg], self.translations[seg + 1]);
        Some([
            a[0] + (b[0] - a[0]) * alpha,
            a[1] + (b[1] - a[1]) * alpha,
            a[2] + (b[2] - a[2]) * alpha,
        ])
    }
}

/// Spherical linear interpolation between unit quaternions
/// (shortest-path sign correction; nlerp fallback for nearly
/// parallel inputs).
fn slerp(a: [f32; 4], b: [f32; 4], t: f32) -> [f32; 4] {
    let mut dot: f32 = a.iter().zip(b.iter()).map(|(x, y)| x * y).sum();
    let mut b = b;
    if dot < 0.0 {
        dot = -dot;
        for v in &mut b {
            *v = -*v;
        }
    }
    if dot > 0.9995 {
        let mut q = [
            a[0] + (b[0] - a[0]) * t,
            a[1] + (b[1] - a[1]) * t,
            a[2] + (b[2] - a[2]) * t,
            a[3] + (b[3] - a[3]) * t,
        ];
        let n = (q.iter().map(|v| v * v).sum::<f32>()).sqrt().max(1e-12);
        for v in &mut q {
            *v /= n;
        }
        return q;
    }
    let theta = dot.clamp(-1.0, 1.0).acos();
    let sin_theta = theta.sin();
    let wa = ((1.0 - t) * theta).sin() / sin_theta;
    let wb = (t * theta).sin() / sin_theta;
    [
        wa * a[0] + wb * b[0],
        wa * a[1] + wb * b[1],
        wa * a[2] + wb * b[2],
        wa * a[3] + wb * b[3],
    ]
}

/// Map each CAF track to its skeleton bone index via the
/// shared CRC-32 name space (`CafTrack::name_crc32` vs
/// `BoneRecord::name_crc32`); `None` for tracks with no
/// matching bone. Result aligns with `tracks` order.
pub fn caf_track_bone_indices(
    skeleton: &[SkeletonBone],
    tracks: &[CafTrack],
) -> Vec<Option<usize>> {
    tracks
        .iter()
        .map(|t| {
            skeleton
                .iter()
                .position(|b| b.record.name_crc32 == t.name_crc32)
        })
        .collect()
}

/// One bone's global rest affine from `0xACDC0000` (words
/// 66..78: rows `[R00 R01 R02 tx | R10 R11 R12 ty | R20 R21 R22
/// tz]`), keyed by name CRC-32.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ChrRestBone {
    pub name_crc32: u32,
    pub matrix: [f32; 12],
}

/// Multiply two row-major 3×4 affines `[R | t]`: `a ∘ b`.
fn affine_mul(a: [f32; 12], b: [f32; 12]) -> [f32; 12] {
    let mut c = [0.0f32; 12];
    for r in 0..3 {
        for col in 0..3 {
            c[r * 4 + col] = a[r * 4] * b[col]
                + a[r * 4 + 1] * b[4 + col]
                + a[r * 4 + 2] * b[8 + col];
        }
        c[r * 4 + 3] = a[r * 4] * b[3] + a[r * 4 + 1] * b[7] + a[r * 4 + 2] * b[11] + a[r * 4 + 3];
    }
    c
}

/// Inverse of a rigid affine `[R | t]` (R orthonormal):
/// `[Rᵀ | −Rᵀt]`.
fn affine_inverse_rigid(m: [f32; 12]) -> [f32; 12] {
    [
        m[0], m[4], m[8], -(m[0] * m[3] + m[4] * m[7] + m[8] * m[11]),
        m[1], m[5], m[9], -(m[1] * m[3] + m[5] * m[7] + m[9] * m[11]),
        m[2], m[6], m[10], -(m[2] * m[3] + m[6] * m[7] + m[10] * m[11]),
    ]
}

/// Local rest matrices per skeleton bone: `inv(M2(parent)) ·
/// M2(bone)` joined by CRC (parents are indices into the
/// skeleton's own record order). Root bones keep their global
/// matrix; bones without a rest entry yield `None`.
pub fn rest_local_matrices(
    skeleton: &[SkeletonBone],
    rest: &[ChrRestBone],
) -> Vec<Option<[f32; 12]>> {
    let rest_of = |crc: u32| rest.iter().find(|r| r.name_crc32 == crc).map(|r| r.matrix);
    skeleton
        .iter()
        .map(|bone| {
            let own = rest_of(bone.record.name_crc32)?;
            if bone.record.parent < 0 {
                return Some(own);
            }
            let parent = skeleton.get(bone.record.parent as usize)?;
            let parent_rest = rest_of(parent.record.name_crc32)?;
            Some(affine_mul(affine_inverse_rigid(parent_rest), own))
        })
        .collect()
}

/// Quaternion `(x, y, z, w)` to row-major 3×3 rotation
/// (rows of the `[R | t]` affine layout used by rest matrices).
fn quat_to_matrix(q: [f32; 4]) -> [f32; 9] {
    let (x, y, z, w) = (q[0], q[1], q[2], q[3]);
    [
        1.0 - 2.0 * (y * y + z * z),
        2.0 * (x * y - z * w),
        2.0 * (x * z + y * w),
        2.0 * (x * y + z * w),
        1.0 - 2.0 * (x * x + z * z),
        2.0 * (y * z - x * w),
        2.0 * (x * z - y * w),
        2.0 * (y * z + x * w),
        1.0 - 2.0 * (x * x + y * y),
    ]
}

/// Evaluate forward-kinematics global bone matrices at `tick`:
/// each bone's local matrix starts from its rest local (see
/// `rest_local_matrices`); a joined CAF track replaces the
/// rotation and/or translation with its sampled values
/// (absolute local semantics, verified against rest locals:
/// pelvis rotation/translation keys match rest-local pose).
/// Bones without a rest local or with an unresolvable parent
/// chain yield `None`. Parents are resolved iteratively, so
/// skeleton order need not be topological.
pub fn evaluate_pose(
    skeleton: &[SkeletonBone],
    rest_locals: &[Option<[f32; 12]>],
    tracks: &[CafTrack],
    tick: u32,
) -> Vec<Option<[f32; 12]>> {
    let joined = caf_track_bone_indices(skeleton, tracks);
    let track_for_bone: Vec<Option<usize>> = skeleton
        .iter()
        .enumerate()
        .map(|(i, _)| joined.iter().position(|&b| b == Some(i)))
        .collect();
    let mut globals: Vec<Option<[f32; 12]>> = vec![None; skeleton.len()];
    let mut locals: Vec<Option<[f32; 12]>> = Vec::with_capacity(skeleton.len());
    for (i, bone) in skeleton.iter().enumerate() {
        let mut local = rest_locals.get(i).copied().flatten();
        if let Some(ti) = track_for_bone[i] {
            let track = &tracks[ti];
            if let (Some(m), Some(q)) = (local, track.rotation_at(tick)) {
                let r = quat_to_matrix(q);
                local = Some([
                    r[0], r[1], r[2], m[3], r[3], r[4], r[5], m[7], r[6], r[7], r[8], m[11],
                ]);
            }
            if let (Some(m), Some(t)) = (local, track.translation_at(tick)) {
                local = Some([m[0], m[1], m[2], t[0], m[4], m[5], m[6], t[1], m[8], m[9], m[10], t[2]]);
            }
        }
        let _ = bone;
        locals.push(local);
    }
    // Resolve globals with memoised parent walks (cycle-safe).
    fn resolve(
        i: usize,
        skeleton: &[SkeletonBone],
        locals: &[Option<[f32; 12]>],
        globals: &mut [Option<[f32; 12]>],
        visiting: &mut Vec<bool>,
    ) -> Option<[f32; 12]> {
        if let Some(g) = globals[i] {
            return Some(g);
        }
        if visiting[i] {
            return None;
        }
        visiting[i] = true;
        let local = locals[i]?;
        let parent = skeleton[i].record.parent;
        let global = if parent < 0 {
            local
        } else {
            let pg = resolve(parent as usize, skeleton, locals, globals, visiting)?;
            affine_mul(pg, local)
        };
        visiting[i] = false;
        globals[i] = Some(global);
        Some(global)
    }
    let mut visiting = vec![false; skeleton.len()];
    for i in 0..skeleton.len() {
        resolve(i, skeleton, &locals, &mut globals, &mut visiting);
    }
    globals
}

/// Euler-convention parameters for older-generation CAF
/// rotations. Translation semantics are verified (absolute-
/// local, centimeters ÷100 against meter-space CHR rest
/// locals — e.g. chicken Spine1 track pos/100 equals its
/// rest-local translation to 3 decimals); the rotation
/// convention is *inferred*: among 72 probed variants
/// (absolute/delta × component→axis permutations × multiply
/// orders), `DEFAULT` scored best on trajectory jerkiness
/// over the chicken idle clip (0.0390 vs 0.0397–0.0555 for
/// runners-up — a thin margin, documented as inferred).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OldCafPoseParams {
    /// true: local rotation = rest_rotation × euler;
    /// false: local rotation = euler (absolute-local).
    pub delta: bool,
    /// `component_for_axis[axis]` = stored component index.
    pub component_for_axis: [usize; 3],
    /// Multiplication order of the three axis rotations.
    pub order: [usize; 3],
}

impl OldCafPoseParams {
    pub const DEFAULT: Self = Self {
        delta: false,
        component_for_axis: [2, 0, 1],
        order: [1, 0, 2],
    };
}

fn axis_rotation(axis: usize, angle: f32) -> [f32; 12] {
    let (s, c) = angle.sin_cos();
    match axis {
        0 => [1.0, 0.0, 0.0, 0.0, 0.0, c, -s, 0.0, 0.0, s, c, 0.0],
        1 => [c, 0.0, s, 0.0, 0.0, 1.0, 0.0, 0.0, -s, 0.0, c, 0.0],
        _ => [c, -s, 0.0, 0.0, s, c, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0],
    }
}

/// FK globals for an older-generation CAF clip: per-bone
/// locals from rest overridden by the bone's track sample
/// (translation absolute-local in cm ÷100; rotation per
/// `params`). Bones without tracks keep rest locals.
pub fn evaluate_pose_old_caf(
    skeleton: &[SkeletonBone],
    rest_locals: &[Option<[f32; 12]>],
    tracks: &[OldCafTrack],
    tick: u32,
    params: &OldCafPoseParams,
) -> Vec<Option<[f32; 12]>> {
    let mut locals: Vec<Option<[f32; 12]>> = rest_locals.to_vec();
    for (i, bone) in skeleton.iter().enumerate() {
        let Some(name) = &bone.name else { continue };
        let Some(tr) = tracks.iter().find(|t| t.bone_name.as_deref() == Some(name.as_str())) else {
            continue;
        };
        let Some((pos, eul)) = tr.sample_at(tick) else { continue };
        let Some(rest_local) = locals.get(i).copied().flatten() else { continue };
        let ce = [
            eul[params.component_for_axis[0]],
            eul[params.component_for_axis[1]],
            eul[params.component_for_axis[2]],
        ];
        let mut r = axis_rotation(params.order[0], ce[params.order[0]]);
        r = affine_mul(r, axis_rotation(params.order[1], ce[params.order[1]]));
        r = affine_mul(r, axis_rotation(params.order[2], ce[params.order[2]]));
        let rot = if params.delta {
            let rest_rot = [
                rest_local[0], rest_local[1], rest_local[2], 0.0,
                rest_local[4], rest_local[5], rest_local[6], 0.0,
                rest_local[8], rest_local[9], rest_local[10], 0.0,
            ];
            affine_mul(rest_rot, r)
        } else {
            r
        };
        locals[i] = Some([
            rot[0], rot[1], rot[2], pos[0] / 100.0,
            rot[4], rot[5], rot[6], pos[1] / 100.0,
            rot[8], rot[9], rot[10], pos[2] / 100.0,
        ]);
    }
    // FK over parents (skeleton records are parent-before-child
    // in sampled files; fall back to rest globals on cycles).
    let mut globals: Vec<Option<[f32; 12]>> = vec![None; skeleton.len()];
    fn resolve_old(
        i: usize,
        skeleton: &[SkeletonBone],
        locals: &[Option<[f32; 12]>],
        globals: &mut [Option<[f32; 12]>],
        visiting: &mut Vec<bool>,
    ) -> Option<[f32; 12]> {
        if let Some(g) = globals[i] {
            return Some(g);
        }
        if visiting[i] {
            return None;
        }
        visiting[i] = true;
        let local = locals[i]?;
        let parent = skeleton[i].record.parent;
        let global = if parent < 0 {
            local
        } else {
            let pg = resolve_old(parent as usize, skeleton, locals, globals, visiting)?;
            affine_mul(pg, local)
        };
        visiting[i] = false;
        globals[i] = Some(global);
        Some(global)
    }
    let mut visiting = vec![false; skeleton.len()];
    for i in 0..skeleton.len() {
        resolve_old(i, skeleton, &locals, &mut globals, &mut visiting);
    }
    globals
}

/// One vertex's skin influences from stream 9: four
/// palette-local bone indices slot-paired with weights
/// (sum 255 in sampled files, slots weight-sorted descending).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SkinWeights {
    pub palette: [u8; 4],
    pub weights: [u8; 4],
}

/// Skin vertices by linear blend skinning:
/// `p' = Σ_slots (w/255) · (G_bone · inv(Rest_bone)) · p`.
/// `palette_to_bone` maps stream-9 palette indices to skeleton
/// bone indices (the palette permutation is unresolved in the
/// reference data — callers supply their best mapping;
/// identity-pose invariance holds for any mapping).
/// Slots whose bone has no global/rest matrix, or whose
/// palette index is out of range, contribute nothing (weights
/// are not renormalized).
pub fn skinned_positions(
    positions: &[[f32; 3]],
    weights: &[SkinWeights],
    palette_to_bone: &[usize],
    globals: &[Option<[f32; 12]>],
    rests: &[Option<[f32; 12]>],
) -> Vec<[f32; 3]> {
    positions
        .iter()
        .enumerate()
        .map(|(vi, p)| {
            let mut out = [0.0f32; 3];
            let Some(sw) = weights.get(vi) else {
                return *p;
            };
            for slot in 0..4 {
                let w = sw.weights[slot] as f32 / 255.0;
                if w == 0.0 {
                    continue;
                }
                let Some(&bone) = palette_to_bone.get(sw.palette[slot] as usize) else {
                    continue;
                };
                let (Some(g), Some(r)) = (globals.get(bone), rests.get(bone)) else {
                    continue;
                };
                let (Some(g), Some(r)) = (*g, *r) else {
                    continue;
                };
                let skin = affine_mul(g, affine_inverse_rigid(r));
                out[0] += w * (skin[0] * p[0] + skin[1] * p[1] + skin[2] * p[2] + skin[3]);
                out[1] += w * (skin[4] * p[0] + skin[5] * p[1] + skin[6] * p[2] + skin[7]);
                out[2] += w * (skin[8] * p[0] + skin[9] * p[1] + skin[10] * p[2] + skin[11]);
            }
            out
        })
        .collect()
}

/// LBS with exact global bones from `UnifiedSkin`
/// (ACDC0000-order indices): `globals`/`rests` are indexed by
/// ACDC0000 bone order (see `acdc0_to_skeleton_index` for
/// converting `evaluate_pose` skeleton-order globals).
/// Vertices with no usable influence pass through unchanged.
pub fn skinned_positions_unified(
    positions: &[[f32; 3]],
    skin: &UnifiedSkin,
    globals: &[Option<[f32; 12]>],
    rests: &[Option<[f32; 12]>],
) -> Vec<[f32; 3]> {
    positions
        .iter()
        .enumerate()
        .map(|(vi, p)| {
            let (Some(bones), Some(ws)) = (skin.bones.get(vi), skin.weights.get(vi)) else {
                return *p;
            };
            let mut out = [0.0f32; 3];
            let mut total = 0.0f32;
            for slot in 0..4 {
                let w = ws[slot];
                if w == 0.0 {
                    continue;
                }
                let bi = bones[slot] as usize;
                let (Some(g), Some(r)) = (globals.get(bi), rests.get(bi)) else {
                    continue;
                };
                let (Some(g), Some(r)) = (*g, *r) else {
                    continue;
                };
                let m = affine_mul(g, affine_inverse_rigid(r));
                out[0] += w * (m[0] * p[0] + m[1] * p[1] + m[2] * p[2] + m[3]);
                out[1] += w * (m[4] * p[0] + m[5] * p[1] + m[6] * p[2] + m[7]);
                out[2] += w * (m[8] * p[0] + m[9] * p[1] + m[10] * p[2] + m[11]);
                total += w;
            }
            if total == 0.0 {
                return *p;
            }
            out
        })
        .collect()
}

/// Map each ACDC0000-order bone index to its `skeleton_chr`
/// (ACDC0001) index via name CRC-32 (`None` when unmatched).
pub fn acdc0_to_skeleton_index(
    skeleton: &[SkeletonBone],
    acdc0_names: &[String],
) -> Vec<Option<usize>> {
    acdc0_names
        .iter()
        .map(|name| {
            let crc = crate::hash::crc32(name.as_bytes());
            skeleton.iter().position(|b| b.record.name_crc32 == crc)
        })
        .collect()
}

/// One bone of the joined skeleton view (see `skeleton()`):
/// the `0x03` record plus its CRC-matched `0x05` name when
/// the name survives in-file.
#[derive(Debug, Clone, PartialEq)]
pub struct SkeletonBone {
    pub name: Option<String>,
    pub record: BoneRecord,
}

/// One `0x03` chunk: header word0 = record count, payload =
/// `4 + 152·count` bytes in all 14 sampled files.
#[derive(Debug, Clone, PartialEq)]
pub struct BoneRecordsInfo {
    pub header_word0: u32,
    pub records: Vec<BoneRecord>,
}

/// Strings from the `0x13` source-info chunk, in payload order
/// (sampled layout: source path, export date, author).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceInfo {
    pub strings: Vec<String>,
}

/// Parse one 152-byte bone record at payload offset `b`
/// (shared by CGF `0x03` and CHR `0xACDC0001` chunks; field
/// offsets verified on the CGF layout, CHR words 0..13 match
/// samples, tail words differ per subagent census).
fn parse_bone_record(payload: &[u8], b: usize) -> BoneRecord {
    let word = |o: usize| -> u32 {
        u32::from_le_bytes([payload[o], payload[o + 1], payload[o + 2], payload[o + 3]])
    };
    let f32at = |o: usize| f32::from_bits(word(o));
    let mut name_field = [0u8; 32];
    name_field.copy_from_slice(&payload[b + 16..b + 48]);
    BoneRecord {
        index: word(b),
        parent: word(b + 4) as i32,
        child_count: word(b + 8),
        name_crc32: word(b + 12),
        name_field,
        sequential_id: word(b + 48) as i32,
        tag: word(b + 52) as i32,
        limits: [f32at(b + 56), f32at(b + 60), f32at(b + 64), f32at(b + 68), f32at(b + 72), f32at(b + 76)],
        reserved_words: [word(b + 80), word(b + 84), word(b + 88)],
        scale: [f32at(b + 92), f32at(b + 96), f32at(b + 100)],
        fractions: [f32at(b + 104), f32at(b + 108), f32at(b + 112)],
        matrix_or_marker: [
            f32at(b + 116), f32at(b + 120), f32at(b + 124),
            f32at(b + 128), f32at(b + 132), f32at(b + 136),
            f32at(b + 140), f32at(b + 144), f32at(b + 148),
        ],
    }
}

/// Join bone records to names by CRC-32 (shared by the CGF
/// `skeleton()` and CHR `skeleton_chr()` views).
fn join_bones(records: Vec<BoneRecord>, names: &[String]) -> Vec<SkeletonBone> {
    records
        .into_iter()
        .map(|record| {
            let name = names
                .iter()
                .find(|n| crate::hash::crc32(n.as_bytes()) == record.name_crc32)
                .cloned();
            SkeletonBone { name, record }
        })
        .collect()
}

/// Decode a 48-bit smallest-three quaternion key: three
/// unsigned 15-bit offset-binary fields (bias 16384) scaled by
/// √2/2, plus the omitted component (bits 46–47 index,
/// `+sqrt(1 − Σ²)`). Census-verified by inter-key continuity
/// (identity index→slot mapping; bit 45 always 0 in samples,
/// ignored here).
fn decode_smallest_three(v: u64) -> [f32; 4] {
    let scale = std::f32::consts::FRAC_1_SQRT_2;
    let mut stored = [0.0f32; 3];
    for k in 0..3 {
        let field = ((v >> (15 * k)) & 0x7FFF) as f32;
        stored[k] = (field - 16384.0) / 16384.0 * scale;
    }
    let omitted = ((v >> 46) & 3) as usize;
    let sum_sq: f32 = stored.iter().map(|x| x * x).sum();
    let deriv = (1.0 - sum_sq).max(0.0).sqrt();
    let mut q = [0.0f32; 4];
    let mut slot = 0usize;
    for &s in &stored {
        if slot == omitted {
            slot += 1;
        }
        q[slot] = s;
        slot += 1;
    }
    q[omitted] = deriv;
    q
}

/// Locate a verbatim copy of stream-0 position triples inside
/// a physics payload: returns `(offset, consecutive_count)`
/// for the first occurrence (any byte phase) of the first
/// triple whose following triples also match in order.
fn find_embedded_positions(payload: &[u8], stream0: &[u8]) -> Option<(usize, usize)> {
    let first = &stream0[..12];
    let mut pos = 0usize;
    while pos + 12 <= payload.len() {
        // Any byte phase: embedded copies start at 114+2·w24, which
        // is 2 mod 4 whenever w24 is even (fleet census: 946 of
        // 1548 single-group embedded payloads are phase-2).
        if &payload[pos..pos + 12] == first {
            let mut count = 1usize;
            while pos + count * 12 + 12 <= payload.len()
                && count * 12 + 12 <= stream0.len()
                && &payload[pos + count * 12..pos + count * 12 + 12]
                    == &stream0[count * 12..count * 12 + 12]
            {
                count += 1;
            }
            return Some((pos, count));
        }
        pos += 1;
    }
    None
}

impl fmt::Display for CgfError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Truncated => write!(f, "truncated CGF data"),
            Self::BadMagic => write!(f, "missing CryTek magic"),
            Self::ChunkCountTooLarge(n) => write!(f, "chunk count {n} too large"),
            Self::BadChunkOffset(off) => write!(f, "bad chunk offset {off}"),
            Self::HeaderMismatch(idx) => write!(f, "chunk {idx} header does not match directory"),
            Self::StreamLayout(idx) => write!(f, "chunk {idx} stream layout mismatch"),
            Self::UnsupportedStream(id) => write!(f, "unsupported vertex stream layout for stream {id}"),
        }
    }
}

impl std::error::Error for CgfError {}

fn u32le(b: &[u8], off: usize) -> Result<u32, CgfError> {
    let s = b.get(off..off + 4).ok_or(CgfError::Truncated)?;
    Ok(u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

const MAX_CHUNKS: u32 = 4096;
const HEADER_LEN: usize = 24;
const ENTRY_LEN: usize = 16;

pub fn parse_cgf(bytes: &[u8]) -> Result<CgfFile, CgfError> {
    if bytes.len() < HEADER_LEN {
        return Err(CgfError::Truncated);
    }
    if &bytes[0..7] != b"CryTek\0" {
        return Err(CgfError::BadMagic);
    }
    let header_words = [u32le(bytes, 8)?, u32le(bytes, 12)?, u32le(bytes, 16)?];
    let count = u32le(bytes, 20)?;
    if count > MAX_CHUNKS {
        return Err(CgfError::ChunkCountTooLarge(count));
    }
    let dir_end = HEADER_LEN + ENTRY_LEN * count as usize;
    if dir_end > bytes.len() {
        return Err(CgfError::Truncated);
    }
    let mut chunks = Vec::with_capacity(count as usize);
    let mut prev_offset: Option<u32> = None;
    for i in 0..count as usize {
        let base = HEADER_LEN + ENTRY_LEN * i;
        let chunk_type = u32le(bytes, base)?;
        let flags = u32le(bytes, base + 4)?;
        let offset = u32le(bytes, base + 8)?;
        let id = u32le(bytes, base + 12)?;
        if (offset as usize) < dir_end || offset as usize + ENTRY_LEN > bytes.len() {
            return Err(CgfError::BadChunkOffset(offset));
        }
        if prev_offset.is_some_and(|p| offset <= p) {
            return Err(CgfError::BadChunkOffset(offset));
        }
        prev_offset = Some(offset);
        // The chunk repeats its header at its own offset.
        let at = offset as usize;
        let (t2, f2, o2, id2) = (
            u32le(bytes, at)?,
            u32le(bytes, at + 4)?,
            u32le(bytes, at + 8)?,
            u32le(bytes, at + 12)?,
        );
        if (t2, f2, o2, id2) != (chunk_type, flags, offset, id) {
            return Err(CgfError::HeaderMismatch(i as u32));
        }
        chunks.push(CgfChunk { chunk_type, flags, offset, id, payload_len: 0 });
    }
    for i in 0..chunks.len() {
        let end = if i + 1 < chunks.len() {
            chunks[i + 1].offset as usize
        } else {
            bytes.len()
        };
        chunks[i].payload_len = end - chunks[i].offset as usize - ENTRY_LEN;
    }
    Ok(CgfFile { header_words, chunks })
}

impl CgfFile {
    pub fn chunk_payload<'a>(&self, bytes: &'a [u8], index: usize) -> Result<&'a [u8], CgfError> {
        let chunk = self.chunks.get(index).ok_or(CgfError::Truncated)?;
        let start = chunk.offset as usize + ENTRY_LEN;
        bytes
            .get(start..start + chunk.payload_len)
            .ok_or(CgfError::Truncated)
    }

    /// Facial morph targets from the first `ACDC0002` chunk (empty when
    /// absent). Strict bounds-checked walk; any inconsistency is a
    /// `StreamLayout` error rather than a partial parse.
    pub fn morph_targets(&self, bytes: &[u8]) -> Result<Vec<MorphTarget>, CgfError> {
        let Some(idx) = self.chunks.iter().position(|c| c.chunk_type == CHUNK_CHR_MORPH_TARGETS) else {
            return Ok(Vec::new());
        };
        let payload = self.chunk_payload(bytes, idx)?;
        let word = |off: usize| -> Result<u32, CgfError> {
            payload
                .get(off..off + 4)
                .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
                .ok_or(CgfError::StreamLayout(idx))
        };
        let total = word(0)? as usize;
        if total > 4096 {
            return Err(CgfError::StreamLayout(idx));
        }
        let mut out = Vec::with_capacity(total);
        let mut off = 4usize;
        for _ in 0..total {
            let _header_tag = word(off)?;
            let name_len = word(off + 4)? as usize;
            let pos_count = word(off + 8)? as usize;
            let normal_count = word(off + 12)? as usize;
            let name_start = off + 16;
            let name_end = name_start.checked_add(name_len).ok_or(CgfError::StreamLayout(idx))?;
            let name_bytes = payload.get(name_start..name_end).ok_or(CgfError::StreamLayout(idx))?;
            let name = String::from_utf8_lossy(name_bytes).trim_end_matches('\0').to_string();
            let mut rec = name_end;
            let read_group = |rec: &mut usize, count: usize, payload: &[u8]| -> Result<Vec<(u32, [f32; 3])>, CgfError> {
                let mut v = Vec::with_capacity(count);
                for _ in 0..count {
                    let b = payload.get(*rec..*rec + 16).ok_or(CgfError::StreamLayout(idx))?;
                    let vi = u32::from_le_bytes([b[0], b[1], b[2], b[3]]);
                    let d = [
                        f32::from_le_bytes([b[4], b[5], b[6], b[7]]),
                        f32::from_le_bytes([b[8], b[9], b[10], b[11]]),
                        f32::from_le_bytes([b[12], b[13], b[14], b[15]]),
                    ];
                    v.push((vi, d));
                    *rec += 16;
                }
                Ok(v)
            };
            let deltas = read_group(&mut rec, pos_count, payload)?;
            let normal_deltas = read_group(&mut rec, normal_count, payload)?;
            out.push(MorphTarget { name, deltas, normal_deltas });
            off = rec;
        }
        if off != payload.len() {
            return Err(CgfError::StreamLayout(idx));
        }
        Ok(out)
    }

    pub fn chunks_of_type(&self, chunk_type: u32) -> Vec<&CgfChunk> {
        self.chunks.iter().filter(|c| c.chunk_type == chunk_type).collect()
    }

    /// Parse all vertex-stream headers (`0xCCCC0016` chunks),
    /// validating `payload_len == 24 + count*stride`.
    pub fn vertex_streams(&self, bytes: &[u8]) -> Result<Vec<VertexStream>, CgfError> {
        let mut out = Vec::new();
        for (idx, chunk) in self.chunks.iter().enumerate() {
            if chunk.chunk_type != CHUNK_STREAM {
                continue;
            }
            let payload = self.chunk_payload(bytes, idx)?;
            if payload.len() < 24 {
                return Err(CgfError::StreamLayout(idx));
            }
            let word = |i: usize| -> u32 {
                u32::from_le_bytes([payload[4 * i], payload[4 * i + 1], payload[4 * i + 2], payload[4 * i + 3]])
            };
            let stream_id = word(1);
            let count = word(2);
            let stride = word(3);
            let expected = 24usize
                .checked_add(count as usize * stride as usize)
                .ok_or(CgfError::StreamLayout(idx))?;
            if expected != payload.len() {
                return Err(CgfError::StreamLayout(idx));
            }
            out.push(VertexStream { stream_id, count, stride, chunk_index: idx });
        }
        Ok(out)
    }

    fn stream_data<'a>(
        &self,
        bytes: &'a [u8],
        stream_id: u32,
        expected_stride: u32,
    ) -> Result<(&'a [u8], VertexStream), CgfError> {
        let streams = self.vertex_streams(bytes)?;
        let stream = streams
            .iter()
            .find(|s| s.stream_id == stream_id)
            .copied()
            .ok_or(CgfError::UnsupportedStream(stream_id))?;
        if stream.stride != expected_stride {
            return Err(CgfError::UnsupportedStream(stream_id));
        }
        let payload = self.chunk_payload(bytes, stream.chunk_index)?;
        Ok((&payload[24..], stream))
    }

    /// Stream 0 records as f32 triples.
    pub fn positions(&self, bytes: &[u8]) -> Result<Vec<[f32; 3]>, CgfError> {
        let (data, stream) = self.stream_data(bytes, STREAM_POSITIONS, 12)?;
        Ok(data
            .chunks_exact(12)
            .take(stream.count as usize)
            .map(|r| {
                [
                    f32::from_le_bytes([r[0], r[1], r[2], r[3]]),
                    f32::from_le_bytes([r[4], r[5], r[6], r[7]]),
                    f32::from_le_bytes([r[8], r[9], r[10], r[11]]),
                ]
            })
            .collect())
    }

    /// Stream 1 records as f32 triples.
    pub fn normals(&self, bytes: &[u8]) -> Result<Vec<[f32; 3]>, CgfError> {
        let (data, stream) = self.stream_data(bytes, STREAM_NORMALS, 12)?;
        Ok(data
            .chunks_exact(12)
            .take(stream.count as usize)
            .map(|r| {
                [
                    f32::from_le_bytes([r[0], r[1], r[2], r[3]]),
                    f32::from_le_bytes([r[4], r[5], r[6], r[7]]),
                    f32::from_le_bytes([r[8], r[9], r[10], r[11]]),
                ]
            })
            .collect())
    }

    /// Stream 2 records as f32 pairs.
    pub fn uvs(&self, bytes: &[u8]) -> Result<Vec<[f32; 2]>, CgfError> {
        let (data, stream) = self.stream_data(bytes, STREAM_UVS, 8)?;
        Ok(data
            .chunks_exact(8)
            .take(stream.count as usize)
            .map(|r| [
                f32::from_le_bytes([r[0], r[1], r[2], r[3]]),
                f32::from_le_bytes([r[4], r[5], r[6], r[7]]),
            ])
            .collect())
    }

    /// Stream 6 tangent records as raw i16 quads
    /// (xyz normalised direction scaled by 32767, w = ±32767
    /// handedness sign in sampled files).
    pub fn tangents_i16(&self, bytes: &[u8]) -> Result<Vec<[i16; 4]>, CgfError> {
        let (data, stream) = self.stream_data(bytes, STREAM_TANGENTS, 16)?;
        Ok(data
            .chunks_exact(16)
            .take(stream.count as usize)
            .map(|r| {
                [
                    i16::from_le_bytes([r[0], r[1]]),
                    i16::from_le_bytes([r[2], r[3]]),
                    i16::from_le_bytes([r[4], r[5]]),
                    i16::from_le_bytes([r[6], r[7]]),
                ]
            })
            .collect())
    }

    /// Stream 6 tangents normalised to f32 quads (components
    /// divided by 32767, clamped to [-1, 1]).
    pub fn tangents(&self, bytes: &[u8]) -> Result<Vec<[f32; 4]>, CgfError> {
        Ok(self
            .tangents_i16(bytes)?
            .into_iter()
            .map(|q| {
                [
                    (q[0] as f32 / 32767.0).clamp(-1.0, 1.0),
                    (q[1] as f32 / 32767.0).clamp(-1.0, 1.0),
                    (q[2] as f32 / 32767.0).clamp(-1.0, 1.0),
                    (q[3] as f32 / 32767.0).clamp(-1.0, 1.0),
                ]
            })
            .collect())
    }

    /// Index/vertex counts from the first `0x17` mesh-declaration
    /// chunk (words 5 and 7), if such a chunk exists.
    pub fn mesh_info(&self, bytes: &[u8]) -> Result<Option<MeshInfo>, CgfError> {
        for (idx, chunk) in self.chunks.iter().enumerate() {
            if chunk.chunk_type != CHUNK_MESH_INFO {
                continue;
            }
            let payload = self.chunk_payload(bytes, idx)?;
            if payload.len() < 32 {
                return Err(CgfError::StreamLayout(idx));
            }
            let word = |i: usize| -> u32 {
                u32::from_le_bytes([
                    payload[4 * i],
                    payload[4 * i + 1],
                    payload[4 * i + 2],
                    payload[4 * i + 3],
                ])
            };
            let bounding_radius = f32::from_le_bytes([
                payload[36],
                payload[37],
                payload[38],
                payload[39],
            ]);
            return Ok(Some(MeshInfo {
                index_count: word(5),
                vertex_count: word(7),
                declaration_word1: word(1),
                bounding_radius,
            }));
        }
        Ok(None)
    }

    /// All mesh subsets from `0x17` (MeshSubsets) chunks, in
    /// chunk order, concatenated across chunks. Each payload
    /// is a 16-byte header `{flags, count, _, _}` (count =
    /// word1) followed by `count` 36-byte records; the exact
    /// length `payload_len == 16 + 36*count` is validated
    /// with checked arithmetic. The five integer record
    /// fields are `i32` in the file: a negative value is a
    /// `StreamLayout` error at that chunk rather than a
    /// wrapped `u32`. No `0x17` chunk yields an empty vec.
    pub fn subsets(&self, bytes: &[u8]) -> Result<Vec<MeshSubset>, CgfError> {
        self.subsets_in_range(bytes, 0..self.chunks.len())
    }

    /// Subsets from `0x17` chunks whose chunk index lies in
    /// `range` (e.g. one `mesh_groups()` group). Multi-group
    /// files (banana tree) carry sentinel records with negative
    /// fields in later groups, which make the whole-file
    /// `subsets()` fail; group-scoped reads isolate the usable
    /// first group. Same validation as `subsets`.
    pub fn subsets_in_range(
        &self,
        bytes: &[u8],
        range: std::ops::Range<usize>,
    ) -> Result<Vec<MeshSubset>, CgfError> {
        let mut out = Vec::new();
        for (idx, chunk) in self.chunks.iter().enumerate() {
            if !range.contains(&idx) || chunk.chunk_type != CHUNK_MESH_INFO {
                continue;
            }
            let payload = self.chunk_payload(bytes, idx)?;
            if payload.len() < 16 {
                return Err(CgfError::StreamLayout(idx));
            }
            let word = |i: usize| -> u32 {
                let o = 4 * i;
                u32::from_le_bytes([payload[o], payload[o + 1], payload[o + 2], payload[o + 3]])
            };
            let count = word(1) as usize;
            let expected = 16usize
                .checked_add(count.checked_mul(36).ok_or(CgfError::StreamLayout(idx))?)
                .ok_or(CgfError::StreamLayout(idx))?;
            if expected != payload.len() {
                return Err(CgfError::StreamLayout(idx));
            }
            for r in 0..count {
                let base = 16 + r * 36;
                let i32word = |k: usize| -> i32 {
                    let o = base + 4 * k;
                    i32::from_le_bytes([payload[o], payload[o + 1], payload[o + 2], payload[o + 3]])
                };
                let first_index = i32word(0);
                let num_indices = i32word(1);
                let first_vertex = i32word(2);
                let num_vertices = i32word(3);
                let material_id = i32word(4);
                if first_index < 0
                    || num_indices < 0
                    || first_vertex < 0
                    || num_vertices < 0
                    || material_id < 0
                {
                    return Err(CgfError::StreamLayout(idx));
                }
                let f32word = |k: usize| -> f32 {
                    let o = base + 4 * k;
                    f32::from_bits(u32::from_le_bytes([
                        payload[o],
                        payload[o + 1],
                        payload[o + 2],
                        payload[o + 3],
                    ]))
                };
                out.push(MeshSubset {
                    first_index: first_index as u32,
                    num_indices: num_indices as u32,
                    first_vertex: first_vertex as u32,
                    num_vertices: num_vertices as u32,
                    material_id: material_id as u32,
                    radius: f32word(5),
                    center: [f32word(6), f32word(7), f32word(8)],
                });
            }
        }
        Ok(out)
    }

    /// Material chunks (`0x14`): leading words + name string at
    /// payload offset 8, in chunk order.
    pub fn materials(&self, bytes: &[u8]) -> Result<Vec<MaterialInfo>, CgfError> {
        let mut out = Vec::new();
        for (idx, chunk) in self.chunks.iter().enumerate() {
            if chunk.chunk_type != CHUNK_MATERIAL_NAME {
                continue;
            }
            let payload = self.chunk_payload(bytes, idx)?;
            if payload.len() < 8 {
                return Err(CgfError::StreamLayout(idx));
            }
            let word = |i: usize| -> u32 {
                u32::from_le_bytes([
                    payload[4 * i],
                    payload[4 * i + 1],
                    payload[4 * i + 2],
                    payload[4 * i + 3],
                ])
            };
            let rest = &payload[8..];
            let end = rest.iter().position(|b| *b == 0).unwrap_or(rest.len());
            let sh_opacity = if payload.len() >= 280 {
                f32::from_le_bytes([payload[276], payload[277], payload[278], payload[279]])
            } else {
                0.0
            };
            let word0 = word(0);
            let physicalize_type = if payload.len() >= 140 { word(34) } else { 0 };
            let advanced_data_chunk_id = if payload.len() >= 276 { word(68) } else { 0 };
            let submaterial_ids = if word0 == 1 && payload.len() >= 144 {
                let count = word(35) as usize;
                if (36 + count) * 4 > payload.len() {
                    return Err(CgfError::StreamLayout(idx));
                }
                (0..count).map(|k| word(36 + k)).collect()
            } else {
                Vec::new()
            };
            out.push(MaterialInfo {
                word0,
                word1: word(1),
                chunk_id: chunk.id,
                name: String::from_utf8_lossy(&rest[..end]).into_owned(),
                sh_opacity,
                physicalize_type,
                advanced_data_chunk_id,
                submaterial_ids,
            });
        }
        Ok(out)
    }

    /// Material name strings from `0x14` chunks, in chunk order.
    pub fn material_names(&self, bytes: &[u8]) -> Result<Vec<String>, CgfError> {
        Ok(self.materials(bytes)?.into_iter().map(|m| m.name).collect())
    }

    /// Effective material names indexed by `MeshSubset::material_id`.
    /// If any `materials()` entry is a library root (`word0 == 1`),
    /// the first such root wins: its `submaterial_ids` (chunk ids)
    /// are mapped to names via `MaterialInfo::chunk_id`, in id-list
    /// order. A listed id with no matching material chunk yields an
    /// empty-string placeholder at that position, preserving
    /// material-id alignment for the remaining entries. Otherwise
    /// all material names are returned in chunk order. No materials
    /// yields an empty vec.
    pub fn effective_material_names(
        &self,
        bytes: &[u8],
    ) -> Result<Vec<String>, CgfError> {
        let mats = self.materials(bytes)?;
        if let Some(root) = mats.iter().find(|m| m.word0 == 1) {
            return Ok(root
                .submaterial_ids
                .iter()
                .map(|id| {
                    mats.iter()
                        .find(|m| m.chunk_id == *id)
                        .map(|m| m.name.clone())
                        .unwrap_or_default()
                })
                .collect());
        }
        Ok(mats.into_iter().map(|m| m.name).collect())
    }

    /// Object name from the first `0x0B` chunk (NUL-terminated
    /// string at payload+0; e.g. "Plane", brush "Merged").
    pub fn object_name(&self, bytes: &[u8]) -> Result<Option<String>, CgfError> {
        for (idx, chunk) in self.chunks.iter().enumerate() {
            if chunk.chunk_type != CHUNK_OBJECT_NAME {
                continue;
            }
            let payload = self.chunk_payload(bytes, idx)?;
            let end = payload.iter().position(|b| *b == 0).unwrap_or(payload.len());
            return Ok(Some(String::from_utf8_lossy(&payload[..end]).into_owned()));
        }
        Ok(None)
    }

    /// Source-info strings from the first `0x13` chunk: the
    /// payload's NUL-separated strings in order (sampled layout:
    /// source path, export date string, author).
    pub fn source_info(&self, bytes: &[u8]) -> Result<Option<SourceInfo>, CgfError> {
        for (idx, chunk) in self.chunks.iter().enumerate() {
            if chunk.chunk_type != CHUNK_SOURCE_INFO {
                continue;
            }
            let payload = self.chunk_payload(bytes, idx)?;
            let strings = payload
                .split(|b| *b == 0)
                .filter(|s| !s.is_empty())
                .map(|s| String::from_utf8_lossy(s).into_owned())
                .collect();
            return Ok(Some(SourceInfo { strings }));
        }
        Ok(None)
    }

    /// Exporter version string from the first `0x15` chunk:
    /// trimmed NUL-terminated string at payload+20 (samples:
    /// Plane `RCVer:1.4`, brush chunk carries no string there).
    pub fn exporter_version(&self, bytes: &[u8]) -> Result<Option<String>, CgfError> {
        for (idx, chunk) in self.chunks.iter().enumerate() {
            if chunk.chunk_type != CHUNK_EXPORTER_INFO {
                continue;
            }
            let payload = self.chunk_payload(bytes, idx)?;
            if payload.len() < 20 {
                return Err(CgfError::StreamLayout(idx));
            }
            let rest = &payload[20..];
            let end = rest.iter().position(|b| *b == 0).unwrap_or(rest.len());
            let text = String::from_utf8_lossy(&rest[..end]).trim().to_string();
            return Ok(if text.is_empty() { None } else { Some(text) });
        }
        Ok(None)
    }

    /// Timing info from the first `0x0E` chunk
    /// (`TIMING_CHUNK_DESC_0918`); see `TimingInfo`.
    /// `None` when the file has no such chunk (e.g. brushes).
    pub fn global_range(&self, bytes: &[u8]) -> Result<Option<TimingInfo>, CgfError> {
        for (idx, chunk) in self.chunks.iter().enumerate() {
            if chunk.chunk_type != CHUNK_GLOBAL_RANGE {
                continue;
            }
            let payload = self.chunk_payload(bytes, idx)?;
            if payload.len() < 52 {
                return Err(CgfError::StreamLayout(idx));
            }
            let word = |off: usize| -> u32 {
                u32::from_le_bytes([payload[off], payload[off + 1], payload[off + 2], payload[off + 3]])
            };
            let name_field = &payload[8..40];
            let end = name_field.iter().position(|b| *b == 0).unwrap_or(name_field.len());
            let name = String::from_utf8_lossy(&name_field[..end]).into_owned();
            return Ok(Some(TimingInfo {
                secs_per_tick: f32::from_bits(word(0)),
                ticks_per_frame: word(4) as i32,
                name,
                range_start: word(40) as i32,
                range_end: word(44) as i32,
                sub_ranges: word(48) as i32,
            }));
        }
        Ok(None)
    }

    /// Header facts for every `0x18` physics chunk, in file
    /// order. Internals beyond the header invariants are
    /// subtype-dependent and not interpreted here (see
    /// `PhysicsChunkInfo`). Payloads shorter than 4 bytes
    /// cannot occur from a valid container walk but are
    /// reported with `size_word` 0 rather than panicking.
    pub fn physics_chunk_infos(
        &self,
        bytes: &[u8],
    ) -> Result<Vec<PhysicsChunkInfo>, CgfError> {
        let mut out = Vec::new();
        // Most recent stream-0 data since the last 0x17
        // declaration (embedded-class payloads copy it).
        let mut last_stream0: Option<&[u8]> = None;
        for (idx, chunk) in self.chunks.iter().enumerate() {
            if chunk.chunk_type == CHUNK_MESH_INFO {
                last_stream0 = None;
                continue;
            }
            if chunk.chunk_type == CHUNK_STREAM {
                let payload = self.chunk_payload(bytes, idx)?;
                if payload.len() >= 24 {
                    let sid = u32::from_le_bytes([payload[4], payload[5], payload[6], payload[7]]);
                    if sid == STREAM_POSITIONS {
                        last_stream0 = Some(&payload[24..]);
                    }
                }
                continue;
            }
            if chunk.chunk_type != CHUNK_PHYSICS {
                continue;
            }
            let payload = self.chunk_payload(bytes, idx)?;
            let size_word = if payload.len() >= 4 {
                u32::from_le_bytes([payload[0], payload[1], payload[2], payload[3]])
            } else {
                0
            };
            let minimal_tail_word = if payload.len() == 228 {
                Some(u32::from_le_bytes([
                    payload[224],
                    payload[225],
                    payload[226],
                    payload[227],
                ]))
            } else {
                None
            };
            let (embedded_offset, embedded_vertex_count) = match last_stream0 {
                Some(s0) if s0.len() >= 12 && payload.len() >= 12 => {
                    match find_embedded_positions(payload, s0) {
                        Some((off, count)) => (Some(off), count),
                        None => (None, 0),
                    }
                }
                _ => (None, 0),
            };
            let embedded_trailer_len = embedded_offset.map(|off| {
                payload.len() - off - embedded_vertex_count * 12
            });
            let embedded_trailer_triples = match (embedded_offset, embedded_trailer_len) {
                (Some(off), Some(tlen)) => {
                    let start = off + embedded_vertex_count * 12;
                    let n = tlen.min(360) / 12;
                    (0..n)
                        .map(|i| {
                            let o = start + i * 12;
                            [
                                f32::from_le_bytes([payload[o], payload[o + 1], payload[o + 2], payload[o + 3]]),
                                f32::from_le_bytes([payload[o + 4], payload[o + 5], payload[o + 6], payload[o + 7]]),
                                f32::from_le_bytes([payload[o + 8], payload[o + 9], payload[o + 10], payload[o + 11]]),
                            ]
                        })
                        .collect()
                }
                _ => Vec::new(),
            };
            let quaternion = if payload.len() >= 60 {
                let q = |i: usize| {
                    let o = 44 + i * 4;
                    f32::from_le_bytes([payload[o], payload[o + 1], payload[o + 2], payload[o + 3]])
                };
                Some([q(0), q(1), q(2), q(3)])
            } else {
                None
            };
            let (minimal_words8_10, minimal_center, minimal_word18) = if payload.len() == 228 {
                let f3 = |word: usize| -> [f32; 3] {
                    let q = |i: usize| {
                        let o = word * 4 + i * 4;
                        f32::from_le_bytes([payload[o], payload[o + 1], payload[o + 2], payload[o + 3]])
                    };
                    [q(0), q(1), q(2)]
                };
                let w18 = f32::from_le_bytes([payload[72], payload[73], payload[74], payload[75]]);
                (Some(f3(8)), Some(f3(15)), Some(w18))
            } else {
                (None, None, None)
            };
            // Class word + w23=1 indexed-mesh layout (see fields).
            let word_at = |wi: usize| -> Option<u32> {
                payload
                    .get(4 * wi..4 * wi + 4)
                    .map(|s| u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
            };
            let class_word23 = word_at(23);
            let subheader = match (word_at(24), word_at(25), word_at(26), word_at(27)) {
                (Some(a), Some(b), Some(c), Some(d)) if class_word23 == Some(1) => {
                    Some([a, b, c, d])
                }
                _ => None,
            };
            let mut dedup_remap: Vec<u16> = Vec::new();
            let mut tri_permutation: Vec<u16> = Vec::new();
            let mut post_ab_offset: Option<usize> = None;
            if let Some([w24, w25, _, _]) = subheader {
                let rd_u16 = |o: usize| -> Option<u16> {
                    payload.get(o..o + 2).map(|s| u16::from_le_bytes([s[0], s[1]]))
                };
                let a_start = 113usize;
                let a_end = a_start.checked_add(2 * w24 as usize).unwrap_or(usize::MAX);
                if a_end <= payload.len() {
                    dedup_remap = (0..w24 as usize)
                        .map(|i| rd_u16(a_start + 2 * i).unwrap_or(0))
                        .collect();
                    match embedded_offset {
                        Some(off) => {
                            post_ab_offset =
                                Some(off + embedded_vertex_count * 12);
                        }
                        None => {
                            let b_start = 114 + 2 * w24 as usize;
                            let b_end = b_start + 2 * w25 as usize;
                            if b_end <= payload.len() {
                                tri_permutation = (0..w25 as usize)
                                    .map(|i| rd_u16(b_start + 2 * i).unwrap_or(0))
                                    .collect();
                                post_ab_offset = Some(b_end);
                            }
                        }
                    }
                }
            }
            let hdr_word = |i: usize| -> u32 {
                if payload.len() >= 4 * (i + 1) {
                    u32::from_le_bytes([
                        payload[4 * i],
                        payload[4 * i + 1],
                        payload[4 * i + 2],
                        payload[4 * i + 3],
                    ])
                } else {
                    0
                }
            };
            out.push(PhysicsChunkInfo {
                payload_len: payload.len(),
                size_word,
                n_data_size: size_word,
                n_flags: hdr_word(1),
                n_tetrahedra_data_size: hdr_word(2),
                n_tetrahedra_chunk_id: hdr_word(3),
                reserved: [hdr_word(4), hdr_word(5)],
                is_minimal_228: payload.len() == 228,
                minimal_tail_word,
                embedded_offset,
                embedded_vertex_count,
                embedded_trailer_len,
                embedded_trailer_triples,
                quaternion,
                minimal_words8_10,
                minimal_center,
                minimal_word18,
                class_word23,
                subheader,
                dedup_remap,
                tri_permutation,
                post_ab_offset,
            });
        }
        Ok(out)
    }

    /// All `0x0D` chunks in file order. Header is 16 bytes
    /// `{word0, count, word2, word3}`; the record stride is
    /// derived as `(payload_len - 16) / count` (40 in most
    /// samples, 36 in the two 52-byte samples) and must divide
    /// evenly. Errors with `StreamLayout` on malformed sizes.
    pub fn chunk_d_infos(&self, bytes: &[u8]) -> Result<Vec<ChunkDInfo>, CgfError> {
        let mut out = Vec::new();
        for (idx, chunk) in self.chunks.iter().enumerate() {
            if chunk.chunk_type != CHUNK_D {
                continue;
            }
            let payload = self.chunk_payload(bytes, idx)?;
            if payload.len() < 16 {
                return Err(CgfError::StreamLayout(idx));
            }
            let word = |i: usize| -> u32 {
                let o = i * 4;
                u32::from_le_bytes([payload[o], payload[o + 1], payload[o + 2], payload[o + 3]])
            };
            let header_words = [word(0), word(1), word(2), word(3)];
            let count = header_words[1] as usize;
            if count == 0 || (payload.len() - 16) % count != 0 {
                return Err(CgfError::StreamLayout(idx));
            }
            let stride = (payload.len() - 16) / count;
            if stride < 16 || stride % 4 != 0 {
                return Err(CgfError::StreamLayout(idx));
            }
            let mut records = Vec::with_capacity(count);
            for r in 0..count {
                let base = 16 + r * stride;
                let rw = |k: usize| -> u32 {
                    let o = base + k * 4;
                    u32::from_le_bytes([payload[o], payload[o + 1], payload[o + 2], payload[o + 3]])
                };
                let f = |k: usize| f32::from_bits(rw(k));
                records.push(ChunkDRecord {
                    id_word: rw(0),
                    floats: [f(1), f(2), f(3)],
                    tail_words: (4..stride / 4).map(|k| rw(k)).collect(),
                });
            }
            out.push(ChunkDInfo { header_words, record_stride: stride, records });
        }
        Ok(out)
    }

    /// Bone names from the first `0x05` chunk: the payload
    /// split on NUL bytes with empty entries dropped, in
    /// file order (e.g. `["Pelvis", "Bip01 Spine", …]`).
    /// `None` when the file has no such chunk.
    pub fn bone_names(&self, bytes: &[u8]) -> Result<Option<Vec<String>>, CgfError> {
        for (idx, chunk) in self.chunks.iter().enumerate() {
            if chunk.chunk_type != CHUNK_BONE_NAMES {
                continue;
            }
            let payload = self.chunk_payload(bytes, idx)?;
            let names = payload
                .split(|b| *b == 0)
                .filter(|s| !s.is_empty())
                .map(|s| String::from_utf8_lossy(s).into_owned())
                .collect();
            return Ok(Some(names));
        }
        Ok(None)
    }

    /// All `0x03` bone-record chunks in file order. Payload
    /// layout: u32 count word, then `count` 152-byte records
    /// (see `BoneRecord`). Malformed sizes are typed errors.
    pub fn bone_records(&self, bytes: &[u8]) -> Result<Vec<BoneRecordsInfo>, CgfError> {
        let mut out = Vec::new();
        for (idx, chunk) in self.chunks.iter().enumerate() {
            if chunk.chunk_type != CHUNK_BONE_RECORDS {
                continue;
            }
            let payload = self.chunk_payload(bytes, idx)?;
            if payload.len() < 4 {
                return Err(CgfError::StreamLayout(idx));
            }
            let word = |o: usize| -> u32 {
                u32::from_le_bytes([payload[o], payload[o + 1], payload[o + 2], payload[o + 3]])
            };
            let header_word0 = word(0);
            let count = header_word0 as usize;
            if payload.len() != 4 + 152 * count {
                return Err(CgfError::StreamLayout(idx));
            }
            let mut records = Vec::with_capacity(count);
            for r in 0..count {
                records.push(parse_bone_record(payload, 4 + r * 152));
            }
            out.push(BoneRecordsInfo { header_word0, records });
        }
        Ok(out)
    }

    /// Skeleton hierarchy: the first `0x03` bone records joined
    /// to `0x05` bone names by CRC-32 match. Records whose
    /// true name was overwritten in-file by a repeated `0x05`
    /// header (e.g. Harry's first two bones) get `name: None`
    /// rather than a guessed string. `None` when the file has
    /// no `0x03` chunk.
    pub fn skeleton(&self, bytes: &[u8]) -> Result<Option<Vec<SkeletonBone>>, CgfError> {
        let infos = self.bone_records(bytes)?;
        let Some(info) = infos.into_iter().next() else {
            return Ok(None);
        };
        let names = self.bone_names(bytes)?.unwrap_or_default();
        Ok(Some(join_bones(info.records, &names)))
    }

    /// Bone names from the first `0xACDC0000` chunk (CHR files):
    /// 32-byte header + N×584-byte records, name NUL-terminated
    /// at record+312 (CRC-32 of the name at record+0). Validated
    /// `(len − 32) % 584 == 0` on all 573 census files.
    pub fn chr_bone_names(&self, bytes: &[u8]) -> Result<Option<Vec<String>>, CgfError> {
        for (idx, chunk) in self.chunks.iter().enumerate() {
            if chunk.chunk_type != CHUNK_CHR_BONE_NAMES {
                continue;
            }
            let payload = self.chunk_payload(bytes, idx)?;
            if payload.len() < 32 || (payload.len() - 32) % 584 != 0 {
                return Err(CgfError::StreamLayout(idx));
            }
            let mut names = Vec::with_capacity((payload.len() - 32) / 584);
            for r in 0..(payload.len() - 32) / 584 {
                let base = 32 + r * 584;
                let field = &payload[base + 312..base + 584];
                let end = field.iter().position(|b| *b == 0).unwrap_or(field.len());
                names.push(String::from_utf8_lossy(&field[..end]).into_owned());
            }
            return Ok(Some(names));
        }
        Ok(None)
    }

    /// Exact per-vertex skinning from `0xACDC0005` joined via
    /// `0xACDC0006`: bone indices are in `0xACDC0000` (bone-name)
    /// order — convert to `skeleton_chr` order by name CRC.
    /// `bones`/`weights` are per stream-0 vertex (length ==
    /// `ACDC0006` entries == stream-0 count in 568/573 census
    /// files); `unified_positions` are the deduplicated
    /// `ACDC0005` P positions. Returns `Ok(None)` when either
    /// chunk is absent.
    pub fn unified_skin(&self, bytes: &[u8]) -> Result<Option<UnifiedSkin>, CgfError> {
        let mut skin_idx = None;
        let mut map_idx = None;
        for (idx, chunk) in self.chunks.iter().enumerate() {
            match chunk.chunk_type {
                CHUNK_CHR_UNIFIED_SKIN if skin_idx.is_none() => skin_idx = Some(idx),
                CHUNK_CHR_SPLIT_MAP if map_idx.is_none() => map_idx = Some(idx),
                _ => {}
            }
        }
        let (Some(si), Some(mi)) = (skin_idx, map_idx) else {
            return Ok(None);
        };
        let payload = self.chunk_payload(bytes, si)?;
        if payload.len() < 32 || (payload.len() - 32) % 64 != 0 {
            return Err(CgfError::StreamLayout(si));
        }
        let n = (payload.len() - 32) / 64;
        let rf = |o: usize| f32::from_le_bytes([payload[o], payload[o + 1], payload[o + 2], payload[o + 3]]);
        let ru = |o: usize| u16::from_le_bytes([payload[o], payload[o + 1]]);
        let mut unified_positions = Vec::with_capacity(n);
        let mut uni_bones: Vec<[u16; 4]> = Vec::with_capacity(n);
        let mut uni_weights: Vec<[f32; 4]> = Vec::with_capacity(n);
        for r in 0..n {
            let b = 32 + r * 64;
            unified_positions.push([rf(b + 12), rf(b + 16), rf(b + 20)]);
            uni_bones.push([ru(b + 36), ru(b + 38), ru(b + 40), ru(b + 42)]);
            uni_weights.push([rf(b + 44), rf(b + 48), rf(b + 52), rf(b + 56)]);
        }
        let map = self.chunk_payload(bytes, mi)?;
        if map.len() % 2 != 0 {
            return Err(CgfError::StreamLayout(mi));
        }
        let mut bones = Vec::with_capacity(map.len() / 2);
        let mut weights = Vec::with_capacity(map.len() / 2);
        for i in 0..map.len() / 2 {
            let id = u16::from_le_bytes([map[2 * i], map[2 * i + 1]]) as usize;
            if id >= n {
                return Err(CgfError::StreamLayout(mi));
            }
            bones.push(uni_bones[id]);
            weights.push(uni_weights[id]);
        }
        Ok(Some(UnifiedSkin { unified_positions, bones, weights }))
    }

    /// Original triangle-corner unified-vertex ids from the
    /// first `0xACDC0004` chunk (one u16 per stream-5 corner).
    pub fn chr_corner_ids(&self, bytes: &[u8]) -> Result<Option<Vec<u16>>, CgfError> {
        for (idx, chunk) in self.chunks.iter().enumerate() {
            if chunk.chunk_type != CHUNK_CHR_CORNER_IDS {
                continue;
            }
            let payload = self.chunk_payload(bytes, idx)?;
            if payload.len() % 2 != 0 {
                return Err(CgfError::StreamLayout(idx));
            }
            return Ok(Some(
                payload
                    .chunks_exact(2)
                    .map(|c| u16::from_le_bytes([c[0], c[1]]))
                    .collect(),
            ));
        }
        Ok(None)
    }

    /// Bone records from the first `0xACDC0001` chunk (CHR
    /// files): 32-byte header + N×152-byte records in the CGF
    /// `0x03` field layout (words 0..13 verified identical
    /// semantics; tail words differ from the CGF companion in
    /// samples — exposed raw via the shared `BoneRecord`).
    pub fn chr_bone_records(&self, bytes: &[u8]) -> Result<Option<Vec<BoneRecord>>, CgfError> {
        for (idx, chunk) in self.chunks.iter().enumerate() {
            if chunk.chunk_type != CHUNK_CHR_BONE_RECORDS {
                continue;
            }
            let payload = self.chunk_payload(bytes, idx)?;
            if payload.len() < 32 || (payload.len() - 32) % 152 != 0 {
                return Err(CgfError::StreamLayout(idx));
            }
            let count = (payload.len() - 32) / 152;
            let records = (0..count)
                .map(|r| parse_bone_record(payload, 32 + r * 152))
                .collect();
            return Ok(Some(records));
        }
        Ok(None)
    }

    /// CHR skeleton: `0xACDC0001` records joined to
    /// `0xACDC0000` names by CRC-32 (same join as `skeleton()`).
    /// CHR bone-name records are authoritative over CGF `0x05`
    /// lists (which drop/overwrite leading names in samples).
    pub fn skeleton_chr(&self, bytes: &[u8]) -> Result<Option<Vec<SkeletonBone>>, CgfError> {
        let Some(records) = self.chr_bone_records(bytes)? else {
            return Ok(None);
        };
        let names = self.chr_bone_names(bytes)?.unwrap_or_default();
        Ok(Some(join_bones(records, &names)))
    }

    /// All `0xAAFC0004` skin lists in file order (CHR files):
    /// `{sequential_id, bounds_a, bounds_b, count, indices}`,
    /// validated `len == 32 + 2·count` per chunk.
    pub fn skin_lists(&self, bytes: &[u8]) -> Result<Vec<SkinList>, CgfError> {
        let mut out = Vec::new();
        for (idx, chunk) in self.chunks.iter().enumerate() {
            if chunk.chunk_type != CHUNK_SKIN_LIST {
                continue;
            }
            let payload = self.chunk_payload(bytes, idx)?;
            if payload.len() < 32 {
                return Err(CgfError::StreamLayout(idx));
            }
            let word = |o: usize| -> u32 {
                u32::from_le_bytes([payload[o], payload[o + 1], payload[o + 2], payload[o + 3]])
            };
            let count = word(28) as usize;
            if payload.len() != 32 + 2 * count {
                return Err(CgfError::StreamLayout(idx));
            }
            let f3 = |o: usize| -> [f32; 3] {
                [
                    f32::from_bits(word(o)),
                    f32::from_bits(word(o + 4)),
                    f32::from_bits(word(o + 8)),
                ]
            };
            let vertex_indices = (0..count)
                .map(|i| u16::from_le_bytes([payload[32 + i * 2], payload[33 + i * 2]]))
                .collect();
            out.push(SkinList {
                sequential_id: word(0),
                bounds_a: f3(4),
                bounds_b: f3(16),
                vertex_indices,
            });
        }
        Ok(out)
    }

    /// All CAF animation tracks (`0xCCCC000D` chunks) in file
    /// order. Validates the exact length equation
    /// `16 + a·S1 + a·T1 + (b·12 + b·T2 if own-times)` per track
    /// (held for all 35,061 census tracks); malformed tracks
    /// are typed errors. Type-8 rotation keys pass through raw.
    pub fn caf_tracks(&self, bytes: &[u8]) -> Result<Vec<CafTrack>, CgfError> {
        let mut out = Vec::new();
        for (idx, chunk) in self.chunks.iter().enumerate() {
            if chunk.chunk_type != CHUNK_CAF_TRACK {
                continue;
            }
            let payload = self.chunk_payload(bytes, idx)?;
            let err = || CgfError::StreamLayout(idx);
            if payload.len() < 16 {
                return Err(err());
            }
            let w16 = |o: usize| u16::from_le_bytes([payload[o], payload[o + 1]]) as usize;
            let w32 = |o: usize| {
                u32::from_le_bytes([payload[o], payload[o + 1], payload[o + 2], payload[o + 3]])
            };
            let name_crc32 = w32(0);
            let a = w16(4);
            let b = w16(6);
            let (type1, tcode1, type2, own_times) = (payload[8], payload[9], payload[10], payload[11]);
            let time_size = |code: u8| -> Result<usize, CgfError> {
                match code {
                    0 => Ok(0),
                    1 => Ok(2),
                    2 => Ok(1),
                    _ => Err(err()),
                }
            };
            let s1 = match type1 {
                0 => 0,
                5 => 6,
                8 => 8,
                _ => return Err(err()),
            };
            let t1 = time_size(tcode1)?;
            if type2 != 0 && type2 != 2 {
                return Err(err());
            }
            let t2 = if own_times != 0 {
                if type2 == 2 {
                    time_size((w32(12) & 0xFF) as u8)?
                } else {
                    0
                }
            } else {
                0
            };
            let sec2 = if type2 == 2 { b * 12 + b * t2 } else { 0 };
            if payload.len() != 16 + a * s1 + a * t1 + sec2 {
                return Err(err());
            }
            if type2 == 2 && own_times == 0 && a != b {
                return Err(err());
            }
            let mut pos = 16usize;
            let mut rotations = Vec::with_capacity(a);
            for _ in 0..a {
                match type1 {
                    5 => {
                        let v = u64::from_le_bytes([
                            payload[pos],
                            payload[pos + 1],
                            payload[pos + 2],
                            payload[pos + 3],
                            payload[pos + 4],
                            payload[pos + 5],
                            0,
                            0,
                        ]);
                        rotations.push(CafRotationKey::SmallestThree(decode_smallest_three(v)));
                    }
                    8 => {
                        let mut raw = [0u8; 8];
                        raw.copy_from_slice(&payload[pos..pos + 8]);
                        rotations.push(CafRotationKey::Raw8(raw));
                    }
                    _ => {}
                }
                pos += s1;
            }
            let read_times = |pos: &mut usize, count: usize, tsize: usize| -> Vec<u32> {
                let mut times = Vec::with_capacity(count);
                for _ in 0..count {
                    let v = match tsize {
                        2 => u16::from_le_bytes([payload[*pos], payload[*pos + 1]]) as u32,
                        1 => payload[*pos] as u32,
                        _ => 0,
                    };
                    times.push(v);
                    *pos += tsize;
                }
                times
            };
            let rotation_times = read_times(&mut pos, a, t1);
            let mut translations = Vec::with_capacity(if type2 == 2 { b } else { 0 });
            for _ in 0..translations.capacity() {
                let f = |o: usize| f32::from_le_bytes([payload[o], payload[o + 1], payload[o + 2], payload[o + 3]]);
                translations.push([f(pos), f(pos + 4), f(pos + 8)]);
                pos += 12;
            }
            let translation_times = if type2 == 2 && own_times != 0 {
                read_times(&mut pos, b, t2)
            } else if type2 == 2 {
                rotation_times.clone()
            } else {
                Vec::new()
            };
            out.push(CafTrack {
                name_crc32,
                rotations,
                rotation_times,
                translations,
                translation_times,
            });
        }
        Ok(out)
    }

    /// Rest transforms from the first `0xACDC0000` chunk (CHR):
    /// per record, the global rest affine `M2` (3 rows
    /// `[R | t]`, words 66..78 at record+264) keyed by name
    /// CRC-32. Verified: orthonormal det+1 rotations, parent–
    /// child distances 0.02–0.44 m on the CRC-joined hierarchy,
    /// mesh vertices co-located in the same frame. The duplicate
    /// `M1` at +216 is a derived re-expression (skip it).
    pub fn chr_rest_bones(&self, bytes: &[u8]) -> Result<Option<Vec<ChrRestBone>>, CgfError> {
        for (idx, chunk) in self.chunks.iter().enumerate() {
            if chunk.chunk_type != CHUNK_CHR_BONE_NAMES {
                continue;
            }
            let payload = self.chunk_payload(bytes, idx)?;
            if payload.len() < 32 || (payload.len() - 32) % 584 != 0 {
                return Err(CgfError::StreamLayout(idx));
            }
            let mut out = Vec::with_capacity((payload.len() - 32) / 584);
            for r in 0..(payload.len() - 32) / 584 {
                let base = 32 + r * 584;
                let word = |o: usize| {
                    u32::from_le_bytes([payload[o], payload[o + 1], payload[o + 2], payload[o + 3]])
                };
                let mut matrix = [0.0f32; 12];
                for k in 0..12 {
                    matrix[k] = f32::from_bits(word(base + 264 + k * 4));
                }
                out.push(ChrRestBone { name_crc32: word(base), matrix });
            }
            return Ok(Some(out));
        }
        Ok(None)
    }

    /// Per-vertex skin weights from stream 9 (CHR files):
    /// 8-byte records `{u8 bone[4], u8 weight[4]}` slot-paired,
    /// weights summing to 255 per vertex in all sampled files
    /// (heads: ≤2 influences; human file: ≤4). Bone values are
    /// **palette-local indices**, not global skeleton indices —
    /// the palette→bone permutation is unresolved (see
    /// `skinned_positions`). `None` when no stream 9 exists;
    /// stride ≠ 8 is a typed error.
    pub fn skin_weights(&self, bytes: &[u8]) -> Result<Option<Vec<SkinWeights>>, CgfError> {
        for (idx, chunk) in self.chunks.iter().enumerate() {
            if chunk.chunk_type != CHUNK_STREAM {
                continue;
            }
            let payload = self.chunk_payload(bytes, idx)?;
            if payload.len() < 24 {
                continue;
            }
            let word = |o: usize| -> u32 {
                u32::from_le_bytes([payload[o], payload[o + 1], payload[o + 2], payload[o + 3]])
            };
            if word(4) != 9 {
                continue;
            }
            let count = word(8) as usize;
            let stride = word(12) as usize;
            if stride != 8 {
                return Err(CgfError::StreamLayout(idx));
            }
            let data = payload.get(24..24 + count * 8).ok_or(CgfError::StreamLayout(idx))?;
            let weights = (0..count)
                .map(|v| {
                    let r = &data[v * 8..v * 8 + 8];
                    SkinWeights {
                        palette: [r[0], r[1], r[2], r[3]],
                        weights: [r[4], r[5], r[6], r[7]],
                    }
                })
                .collect();
            return Ok(Some(weights));
        }
        Ok(None)
    }

    /// Axis-aligned bounding box `(min, max)` from the first
    /// `0x00` mesh chunk: f32 min/max at payload words 27..33
    /// (byte offsets 108..132), matching stream-0 extremes in
    /// all sampled files. `None` when no such chunk exists.
    pub fn bounding_box(
        &self,
        bytes: &[u8],
    ) -> Result<Option<([f32; 3], [f32; 3])>, CgfError> {
        for (idx, chunk) in self.chunks.iter().enumerate() {
            if chunk.chunk_type != CHUNK_MESH {
                continue;
            }
            let payload = self.chunk_payload(bytes, idx)?;
            if payload.len() < 132 {
                return Err(CgfError::StreamLayout(idx));
            }
            let f = |word: usize| -> f32 {
                let o = word * 4;
                f32::from_le_bytes([payload[o], payload[o + 1], payload[o + 2], payload[o + 3]])
            };
            let min = [f(27), f(28), f(29)];
            let max = [f(30), f(31), f(32)];
            return Ok(Some((min, max)));
        }
        Ok(None)
    }

    /// Split the chunk list into mesh groups at each `0x17`
    /// declaration chunk. A group runs from its declaration to
    /// its trailing `0x0B` name chunk (inclusive) or the next
    /// declaration, whichever comes first. Single-mesh files
    /// yield one group; multi-mesh files yield one per piece.
    pub fn mesh_groups(&self, bytes: &[u8]) -> Result<Vec<MeshGroup>, CgfError> {
        let starts: Vec<usize> = self
            .chunks
            .iter()
            .enumerate()
            .filter(|(_, c)| c.chunk_type == CHUNK_MESH_INFO)
            .map(|(i, _)| i)
            .collect();
        let mut groups = Vec::new();
        for (gi, &start) in starts.iter().enumerate() {
            let limit = starts.get(gi + 1).copied().unwrap_or(self.chunks.len());
            // Group end: first 0x0B at/after start (inclusive), else limit.
            let mut end = limit;
            let mut object_name = None;
            for idx in start..limit {
                if self.chunks[idx].chunk_type == CHUNK_OBJECT_NAME {
                    end = idx + 1;
                    let payload = self.chunk_payload(bytes, idx)?;
                    let name_end = payload.iter().position(|b| *b == 0).unwrap_or(payload.len());
                    object_name = Some(String::from_utf8_lossy(&payload[..name_end]).into_owned());
                    break;
                }
            }
            let payload = self.chunk_payload(bytes, start)?;
            if payload.len() < 32 {
                return Err(CgfError::StreamLayout(start));
            }
            let word = |i: usize| -> u32 {
                u32::from_le_bytes([
                    payload[4 * i],
                    payload[4 * i + 1],
                    payload[4 * i + 2],
                    payload[4 * i + 3],
                ])
            };
            let bounding_radius = f32::from_le_bytes([
                payload[36],
                payload[37],
                payload[38],
                payload[39],
            ]);
            groups.push(MeshGroup {
                info: MeshInfo {
                    index_count: word(5),
                    vertex_count: word(7),
                    declaration_word1: word(1),
                    bounding_radius,
                },
                chunk_range: start..end,
                object_name,
            });
        }
        Ok(groups)
    }

    fn stream_data_in_group<'a>(
        &self,
        bytes: &'a [u8],
        stream_id: u32,
        expected_stride: u32,
        range: &std::ops::Range<usize>,
    ) -> Result<(&'a [u8], VertexStream), CgfError> {
        let streams = self.vertex_streams(bytes)?;
        let stream = streams
            .iter()
            .find(|s| s.stream_id == stream_id && range.contains(&s.chunk_index))
            .copied()
            .ok_or(CgfError::UnsupportedStream(stream_id))?;
        if stream.stride != expected_stride {
            return Err(CgfError::UnsupportedStream(stream_id));
        }
        let payload = self.chunk_payload(bytes, stream.chunk_index)?;
        Ok((&payload[24..], stream))
    }

    pub fn group_positions(
        &self,
        bytes: &[u8],
        group: &MeshGroup,
    ) -> Result<Vec<[f32; 3]>, CgfError> {
        let (data, stream) =
            self.stream_data_in_group(bytes, STREAM_POSITIONS, 12, &group.chunk_range)?;
        Ok(data
            .chunks_exact(12)
            .take(stream.count as usize)
            .map(|r| [
                f32::from_le_bytes([r[0], r[1], r[2], r[3]]),
                f32::from_le_bytes([r[4], r[5], r[6], r[7]]),
                f32::from_le_bytes([r[8], r[9], r[10], r[11]]),
            ])
            .collect())
    }

    pub fn group_indices(
        &self,
        bytes: &[u8],
        group: &MeshGroup,
    ) -> Result<Vec<u16>, CgfError> {
        let (data, stream) =
            self.stream_data_in_group(bytes, STREAM_INDICES, 2, &group.chunk_range)?;
        Ok(data
            .chunks_exact(2)
            .take(stream.count as usize)
            .map(|r| u16::from_le_bytes([r[0], r[1]]))
            .collect())
    }

    pub fn group_bounding_box(
        &self,
        bytes: &[u8],
        group: &MeshGroup,
    ) -> Result<Option<([f32; 3], [f32; 3])>, CgfError> {
        for idx in group.chunk_range.clone() {
            if self.chunks[idx].chunk_type != CHUNK_MESH {
                continue;
            }
            let payload = self.chunk_payload(bytes, idx)?;
            if payload.len() < 132 {
                return Err(CgfError::StreamLayout(idx));
            }
            let f = |word: usize| -> f32 {
                let o = word * 4;
                f32::from_le_bytes([payload[o], payload[o + 1], payload[o + 2], payload[o + 3]])
            };
            return Ok(Some(([f(27), f(28), f(29)], [f(30), f(31), f(32)])));
        }
        Ok(None)
    }

    /// Stream 5 records as little-endian u16 indices.
    pub fn indices(&self, bytes: &[u8]) -> Result<Vec<u16>, CgfError> {
        let (data, stream) = self.stream_data(bytes, STREAM_INDICES, 2)?;
        Ok(data
            .chunks_exact(2)
            .take(stream.count as usize)
            .map(|r| u16::from_le_bytes([r[0], r[1]]))
            .collect())
    }
}

/// Older-generation CAF container (Objects.pak `.caf` files,
/// e.g. animals/props): 20-byte header `{magic "CryTek", u32
/// 0xffff0001, u32 0x744, u32 directory_offset}`, then chunk
/// payloads, then a directory of rotated 16-byte entries
/// `{id, chunk_type, flags, payload_offset}` at the header offset
/// (trailing <16 bytes ignored). Track chunks (`0xCCCC000D`):
/// `{u32 key_count, u32 bone_name_crc32}` + `key_count` fixed
/// 28-byte records `{u32 time_ticks, f32 position[3], f32
/// rotation_euler[3]}`. The `0xCCCC0005` chunk lists bone names
/// (`u32 count` + NUL-terminated strings) in track order.
/// Layout verified exactly over all 71 Objects.pak files
/// (1,552 tracks, zero length mismatches); the euler component
/// order/units and the 4800 ticks/sec scale (GlobalRange
/// 1/4800 corroboration; uniform 160-tick steps = 30 fps) are
/// inferred, not runtime-verified.
pub const OLD_CAF_TICKS_PER_SECOND: u32 = 4800;
pub const OLD_CAF_TRACK: u32 = 0xCCCC_000D;
pub const OLD_CAF_BONE_NAMES: u32 = 0xCCCC_0005;

/// One key of an older-generation CAF track.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OldCafKey {
    pub time_ticks: u32,
    pub position: [f32; 3],
    /// Rotation components as stored (inferred euler radians;
    /// component order not runtime-verified).
    pub rotation_euler: [f32; 3],
}

impl OldCafKey {
    /// Tick time in seconds at the inferred 4800 ticks/sec.
    pub fn seconds(&self) -> f32 {
        self.time_ticks as f32 / OLD_CAF_TICKS_PER_SECOND as f32
    }
}

/// One bone track of an older-generation CAF file.
#[derive(Debug, Clone, PartialEq)]
pub struct OldCafTrack {
    pub bone_name_crc32: u32,
    /// Index into `OldCaf::bone_names` joined by CRC-32.
    pub bone_index: Option<usize>,
    pub bone_name: Option<String>,
    pub keys: Vec<OldCafKey>,
}

impl OldCafTrack {
    /// Linearly interpolated `(position, rotation_euler)` at
    /// `tick`, clamped to the keyed range; `None` when empty.
    pub fn sample_at(&self, tick: u32) -> Option<([f32; 3], [f32; 3])> {
        let keys = &self.keys;
        if keys.is_empty() {
            return None;
        }
        let lerp3 = |a: [f32; 3], b: [f32; 3], t: f32| {
            [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
        };
        if tick <= keys[0].time_ticks {
            return Some((keys[0].position, keys[0].rotation_euler));
        }
        for w in keys.windows(2) {
            let (a, b) = (&w[0], &w[1]);
            if tick <= b.time_ticks {
                let span = (b.time_ticks - a.time_ticks) as f32;
                let t = if span > 0.0 {
                    (tick - a.time_ticks) as f32 / span
                } else {
                    0.0
                };
                return Some((
                    lerp3(a.position, b.position, t),
                    lerp3(a.rotation_euler, b.rotation_euler, t),
                ));
            }
        }
        let last = keys.last().unwrap();
        Some((last.position, last.rotation_euler))
    }
}

/// Parsed older-generation CAF container.
#[derive(Debug, Clone, PartialEq)]
pub struct OldCaf {
    pub bone_names: Vec<String>,
    pub tracks: Vec<OldCafTrack>,
}

/// Parse an older-generation (Objects.pak) CAF file. See
/// `OLD_CAF_TICKS_PER_SECOND` docs for the evidence level.
pub fn parse_old_caf(bytes: &[u8]) -> Result<OldCaf, CgfError> {
    let w32 = |o: usize| -> Result<u32, CgfError> {
        bytes
            .get(o..o + 4)
            .map(|s| u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
            .ok_or(CgfError::Truncated)
    };
    if bytes.len() < 20 || w32(0)? != 0x5479_7243 || w32(4)? != 0x6b65 {
        return Err(CgfError::BadMagic);
    }
    if w32(8)? != 0xffff_0001 || w32(12)? != 0x744 {
        return Err(CgfError::BadMagic);
    }
    let dir_off = w32(16)? as usize;
    if dir_off < 20 || dir_off >= bytes.len() {
        return Err(CgfError::StreamLayout(0));
    }
    let n_entries = (bytes.len() - dir_off) / 16;
    let mut entries: Vec<(u32, u32, u32)> = Vec::with_capacity(n_entries); // (type, flags, offset)
    for i in 0..n_entries {
        let base = dir_off + i * 16;
        let ty = w32(base + 4)?;
        if ty & 0xffff_0000 != 0xcccc_0000 {
            return Err(CgfError::StreamLayout(i));
        }
        entries.push((ty, w32(base + 8)?, w32(base + 12)?));
    }
    let mut offsets: Vec<usize> = entries.iter().map(|e| e.2 as usize).collect();
    offsets.sort_unstable();
    let payload_end = |off: usize| -> usize {
        offsets
            .iter()
            .copied()
            .filter(|&o| o > off)
            .chain(std::iter::once(dir_off))
            .min()
            .unwrap_or(dir_off)
    };
    let mut bone_names: Vec<String> = Vec::new();
    for &(ty, _, off) in &entries {
        if ty == OLD_CAF_BONE_NAMES {
            let (off, end) = (off as usize, payload_end(off as usize));
            let payload = bytes.get(off..end).ok_or(CgfError::Truncated)?;
            if payload.len() < 4 {
                return Err(CgfError::StreamLayout(0));
            }
            let count =
                u32::from_le_bytes([payload[0], payload[1], payload[2], payload[3]]) as usize;
            let mut pos = 4usize;
            for _ in 0..count {
                let nul = payload[pos..]
                    .iter()
                    .position(|&b| b == 0)
                    .ok_or(CgfError::StreamLayout(0))?;
                let name = std::str::from_utf8(&payload[pos..pos + nul])
                    .map_err(|_| CgfError::StreamLayout(0))?;
                bone_names.push(name.to_string());
                pos += nul + 1;
            }
            // Payload ends with 0..4 zero padding bytes (4-byte alignment).
            if pos > payload.len() || payload[pos..].iter().any(|&b| b != 0) {
                return Err(CgfError::StreamLayout(0));
            }
        }
    }
    let mut tracks = Vec::new();
    for (idx, &(ty, _, off)) in entries.iter().enumerate() {
        if ty != OLD_CAF_TRACK {
            continue;
        }
        let (off, end) = (off as usize, payload_end(off as usize));
        let payload = bytes.get(off..end).ok_or(CgfError::Truncated)?;
        if payload.len() < 8 {
            return Err(CgfError::StreamLayout(idx));
        }
        let rd = |o: usize| u32::from_le_bytes([payload[o], payload[o + 1], payload[o + 2], payload[o + 3]]);
        let rf = |o: usize| f32::from_le_bytes([payload[o], payload[o + 1], payload[o + 2], payload[o + 3]]);
        let count = rd(0) as usize;
        let bone_crc = rd(4);
        if payload.len() != 8 + count * 28 {
            return Err(CgfError::StreamLayout(idx));
        }
        let mut keys = Vec::with_capacity(count);
        for k in 0..count {
            let b = 8 + k * 28;
            keys.push(OldCafKey {
                time_ticks: rd(b),
                position: [rf(b + 4), rf(b + 8), rf(b + 12)],
                rotation_euler: [rf(b + 16), rf(b + 20), rf(b + 24)],
            });
        }
        let bone_index = bone_names
            .iter()
            .position(|n| crate::hash::crc32(n.as_bytes()) == bone_crc);
        tracks.push(OldCafTrack {
            bone_name: bone_index.map(|i| bone_names[i].clone()),
            bone_index,
            bone_name_crc32: bone_crc,
            keys,
        });
    }
    Ok(OldCaf { bone_names, tracks })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Build a synthetic CGF: header words (0xFFFF0000, 1860, 20),
    /// directory, then chunk headers+payloads at directory offsets.
    fn synthetic(types: &[u32], payloads: &[&[u8]]) -> Vec<u8> {
        let n = types.len();
        let dir_end = 24 + 16 * n;
        let mut offsets = Vec::new();
        let mut off = dir_end as u32;
        for p in payloads {
            offsets.push(off);
            off += 16 + p.len() as u32;
        }
        let mut out = Vec::new();
        out.extend_from_slice(b"CryTek\0\x75");
        out.extend_from_slice(&0xFFFF_0000u32.to_le_bytes());
        out.extend_from_slice(&1860u32.to_le_bytes());
        out.extend_from_slice(&20u32.to_le_bytes());
        out.extend_from_slice(&(n as u32).to_le_bytes());
        for (i, t) in types.iter().enumerate() {
            out.extend_from_slice(&t.to_le_bytes());
            out.extend_from_slice(&2048u32.to_le_bytes());
            out.extend_from_slice(&offsets[i].to_le_bytes());
            out.extend_from_slice(&((i + 1) as u32).to_le_bytes());
        }
        for (i, p) in payloads.iter().enumerate() {
            out.extend_from_slice(&types[i].to_le_bytes());
            out.extend_from_slice(&2048u32.to_le_bytes());
            out.extend_from_slice(&offsets[i].to_le_bytes());
            out.extend_from_slice(&((i + 1) as u32).to_le_bytes());
            out.extend_from_slice(p);
        }
        out
    }

    #[test]
    fn synthetic_container_inventory_and_payloads() {
        let types = [0xCCCC_0015, 0xCCCC_0014, 0xCCCC_000B];
        let payloads: [&[u8]; 3] = [b"abcd", b"hello world", b""];
        let bytes = synthetic(&types, &payloads);
        let cgf = parse_cgf(&bytes).unwrap();
        assert_eq!(cgf.header_words, [0xFFFF_0000, 1860, 20]);
        assert_eq!(cgf.chunks.len(), 3);
        assert_eq!(cgf.chunks[0].chunk_type, 0xCCCC_0015);
        assert_eq!(cgf.chunks[0].id, 1);
        assert_eq!(cgf.chunks[1].payload_len, 11);
        assert_eq!(cgf.chunk_payload(&bytes, 0).unwrap(), b"abcd");
        assert_eq!(cgf.chunk_payload(&bytes, 1).unwrap(), b"hello world");
        assert_eq!(cgf.chunk_payload(&bytes, 2).unwrap(), b"");
        assert_eq!(cgf.chunks_of_type(0xCCCC_0014).len(), 1);
        assert_eq!(cgf.chunks_of_type(0xDEAD_BEEF).len(), 0);
        assert!(cgf.chunk_payload(&bytes, 9).is_err());
    }

    #[test]
    fn error_cases_do_not_panic() {
        assert_eq!(parse_cgf(&[]), Err(CgfError::Truncated));
        assert_eq!(parse_cgf(b"CryTek\0"), Err(CgfError::Truncated));
        let mut bad = synthetic(&[0xCCCC_0001], &[b"x"]);
        bad[0] = b'X';
        assert_eq!(parse_cgf(&bad), Err(CgfError::BadMagic));
        // Chunk count beyond cap.
        let mut bad = synthetic(&[0xCCCC_0001], &[b"x"]);
        bad[20..24].copy_from_slice(&99999u32.to_le_bytes());
        assert_eq!(parse_cgf(&bad), Err(CgfError::ChunkCountTooLarge(99999)));
        // Directory header mismatch: corrupt repeated chunk header.
        let mut bad = synthetic(&[0xCCCC_0001, 0xCCCC_0002], &[b"aa", b"bbb"]);
        let second = 24 + 32 + 16 + 2; // dir + first chunk total
        bad[second] ^= 0xFF;
        assert_eq!(parse_cgf(&bad), Err(CgfError::HeaderMismatch(1)));
        // Truncated directory.
        let mut bad = synthetic(&[0xCCCC_0001], &[b"hello"]);
        bad.truncate(30);
        assert_eq!(parse_cgf(&bad), Err(CgfError::Truncated));
    }

    fn stream_payload(stream_id: u32, stride_records: &[u8], count: u32, stride: u32) -> Vec<u8> {
        let mut v = Vec::new();
        for w in [0u32, stream_id, count, stride, 0, 0] {
            v.extend_from_slice(&w.to_le_bytes());
        }
        v.extend_from_slice(stride_records);
        v
    }

    #[test]
    fn synthetic_vertex_streams_decode() {
        // One quad: positions (stream0), uvs (stream2), indices (stream5).
        let mut pos_recs = Vec::new();
        for p in [[0.0f32, 0.0, 0.0], [1.0, 0.0, 0.0], [1.0, 1.0, 0.0], [0.0, 1.0, 0.0]] {
            for v in p {
                pos_recs.extend_from_slice(&v.to_le_bytes());
            }
        }
        let mut uv_recs = Vec::new();
        for p in [[0.0f32, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]] {
            for v in p {
                uv_recs.extend_from_slice(&v.to_le_bytes());
            }
        }
        let mut idx_recs = Vec::new();
        for i in [0u16, 1, 2, 0, 2, 3] {
            idx_recs.extend_from_slice(&i.to_le_bytes());
        }
        let p0 = stream_payload(0, &pos_recs, 4, 12);
        let p2 = stream_payload(2, &uv_recs, 4, 8);
        let p5 = stream_payload(5, &idx_recs, 6, 2);
        let bytes = synthetic(
            &[0xCCCC_0016, 0xCCCC_0016, 0xCCCC_0016],
            &[&p0, &p2, &p5],
        );
        let cgf = parse_cgf(&bytes).unwrap();
        let streams = cgf.vertex_streams(&bytes).unwrap();
        assert_eq!(streams.len(), 3);
        assert_eq!(streams[0].stream_id, 0);
        assert_eq!(streams[2].count, 6);
        assert_eq!(
            cgf.positions(&bytes).unwrap(),
            vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [1.0, 1.0, 0.0], [0.0, 1.0, 0.0]]
        );
        assert_eq!(cgf.uvs(&bytes).unwrap()[2], [1.0, 1.0]);
        assert_eq!(cgf.indices(&bytes).unwrap(), vec![0, 1, 2, 0, 2, 3]);
        // Normals stream absent.
        assert_eq!(cgf.normals(&bytes), Err(CgfError::UnsupportedStream(1)));
        // Layout mismatch: count*stride != payload-24.
        let bad_payload = stream_payload(0, &pos_recs, 99, 12);
        let bad = synthetic(&[0xCCCC_0016], &[&bad_payload]);
        let cgf_bad = parse_cgf(&bad).unwrap();
        assert_eq!(cgf_bad.vertex_streams(&bad), Err(CgfError::StreamLayout(0)));
    }

    #[test]
    fn synthetic_tangents_mesh_info_and_material() {
        // Tangent stream: two records (1,0,0,-1) and (0,1,0,1) scaled.
        let mut tan_recs = Vec::new();
        for q in [[32767i16, 0, 0, -32767], [0, 32767, 0, 32767]] {
            for v in q {
                tan_recs.extend_from_slice(&v.to_le_bytes());
            }
            tan_recs.extend_from_slice(&[0u8; 8]); // stride 16: 8 used + 8 pad
        }
        let tan_payload = stream_payload(6, &tan_recs, 2, 16);
        // Mesh-info chunk: word5=index count 6, word7=vertex count 4.
        let mut info_payload = vec![0u8; 52];
        info_payload[20..24].copy_from_slice(&6u32.to_le_bytes());
        info_payload[28..32].copy_from_slice(&4u32.to_le_bytes());
        // Material chunk (root class word0=1): name@+8, physicalize_type raw,
        // count@140 + submaterial ids@144.., trailing f32@276.
        let mut mat_payload = vec![0u8; 408];
        mat_payload[0..4].copy_from_slice(&1u32.to_le_bytes());
        mat_payload[8..16].copy_from_slice(b"mat/test");
        mat_payload[136..140].copy_from_slice(&77u32.to_le_bytes());
        mat_payload[140..144].copy_from_slice(&2u32.to_le_bytes());
        mat_payload[144..148].copy_from_slice(&7u32.to_le_bytes());
        mat_payload[148..152].copy_from_slice(&9u32.to_le_bytes());
        mat_payload[276..280].copy_from_slice(&1.0f32.to_le_bytes());
        let bytes = synthetic(
            &[0xCCCC_0016, 0xCCCC_0017, 0xCCCC_0014],
            &[&tan_payload, &info_payload, &mat_payload],
        );
        let cgf = parse_cgf(&bytes).unwrap();
        assert_eq!(
            cgf.tangents_i16(&bytes).unwrap(),
            vec![[32767, 0, 0, -32767], [0, 32767, 0, 32767]]
        );
        assert_eq!(cgf.tangents(&bytes).unwrap()[0], [1.0, 0.0, 0.0, -1.0]);
        assert_eq!(
            cgf.mesh_info(&bytes).unwrap(),
            Some(MeshInfo { index_count: 6, vertex_count: 4, declaration_word1: 0, bounding_radius: 0.0 })
        );
        assert_eq!(cgf.material_names(&bytes).unwrap(), vec!["mat/test".to_string()]);
        let mats = cgf.materials(&bytes).unwrap();
        assert_eq!(mats[0].word0, 1);
        assert_eq!(mats[0].physicalize_type, 77);
        assert_eq!(mats[0].submaterial_ids, vec![7, 9]);
        assert_eq!(mats[0].sh_opacity, 1.0);
        // No 0x17 chunk -> None.
        let plain = synthetic(&[0xCCCC_0016], &[&tan_payload]);
        let plain_cgf = parse_cgf(&plain).unwrap();
        assert_eq!(plain_cgf.mesh_info(&plain).unwrap(), None);
    }

    #[test]
    fn real_material_submaterial_ids_match_chunk_ids() {
        use crate::pak::PakArchive;
        let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../extracted/game/Game");
        let Ok(pak) = PakArchive::open_file(&base.join("Objects.pak")) else {
            eprintln!("skipping real-file differential: Objects.pak absent");
            return;
        };
        // (path, root name, expected leaf chunk ids in order)
        for (path, root_name, expect) in [
            ("Objects/Characters/Alien/Hunter/Hunter.cgf", "Hunter", vec![5, 6, 7, 8, 9]),
            (
                "Objects/Characters/Heads/Story/Harry_Cortez/Harry_Cortez.chr",
                "Harry_Cortez",
                vec![5, 6, 7, 8],
            ),
        ] {
            let data = pak.extract(path).unwrap();
            let cgf = parse_cgf(&data).unwrap();
            let mats = cgf.materials(&data).unwrap();
            let root = mats.iter().find(|m| m.name == root_name).expect("root material");
            assert_eq!(root.word0, 1, "{path}");
            assert_eq!(root.submaterial_ids, expect, "{path}");
            // Every listed id is the directory id of a leaf (word0=18 or 2) chunk.
            // materials() walks chunks in order, so the k-th 0x14 chunk
            // corresponds to mats[k].
            let leaf_ids: Vec<u32> = cgf
                .chunks
                .iter()
                .filter(|c| c.chunk_type == CHUNK_MATERIAL_NAME)
                .zip(mats.iter())
                .filter(|(_, m)| m.word0 != 1)
                .map(|(c, _)| c.id)
                .collect();
            for id in &expect {
                assert!(leaf_ids.contains(id), "{path} id {id} not a leaf chunk id");
            }
            // Leaves carry no submaterial list.
            assert!(mats.iter().filter(|m| m.word0 != 1).all(|m| m.submaterial_ids.is_empty()), "{path}");
        }
    }

    #[test]
    fn synthetic_object_source_exporter_and_material_words() {
        // Object name chunk: string at payload+0.
        let mut name_payload = b"Widget".to_vec();
        name_payload.extend_from_slice(&[0u8; 10]);
        // Source info: three NUL-separated strings.
        let mut src_payload = Vec::new();
        for s in ["objects\\widget.max", "Thu Jan 01 01:00:00 1970", "dev@PC1"] {
            src_payload.extend_from_slice(s.as_bytes());
            src_payload.push(0);
        }
        // Exporter info: string at +20.
        let mut exp_payload = vec![0u8; 20];
        exp_payload.extend_from_slice(b" RCVer:1.4 \0\0");
        // Material with non-zero leading words.
        let mut mat_payload = Vec::new();
        mat_payload.extend_from_slice(&18u32.to_le_bytes());
        mat_payload.extend_from_slice(&0u32.to_le_bytes());
        mat_payload.extend_from_slice(b"mat/widget\0");
        let bytes = synthetic(
            &[0xCCCC_000B, 0xCCCC_0013, 0xCCCC_0015, 0xCCCC_0014],
            &[&name_payload, &src_payload, &exp_payload, &mat_payload],
        );
        let cgf = parse_cgf(&bytes).unwrap();
        assert_eq!(cgf.object_name(&bytes).unwrap().as_deref(), Some("Widget"));
        let src = cgf.source_info(&bytes).unwrap().unwrap();
        assert_eq!(src.strings.len(), 3);
        assert_eq!(src.strings[0], "objects\\widget.max");
        assert_eq!(cgf.exporter_version(&bytes).unwrap().as_deref(), Some("RCVer:1.4"));
        let mats = cgf.materials(&bytes).unwrap();
        assert_eq!(mats.len(), 1);
        assert_eq!(mats[0].word0, 18);
        assert_eq!(mats[0].name, "mat/widget");
        assert_eq!(mats[0].sh_opacity, 0.0); // short payload: no word69 field
        // Absent chunks yield None / empty.
        let plain = synthetic(&[0xCCCC_0016], &[b"aaaaaaaaaaaaaaaaaaaaaaaa"]);
        let plain_cgf = parse_cgf(&plain).unwrap();
        assert_eq!(plain_cgf.object_name(&plain).unwrap(), None);
        assert_eq!(plain_cgf.source_info(&plain).unwrap(), None);
        assert_eq!(plain_cgf.exporter_version(&plain).unwrap(), None);
        assert!(plain_cgf.material_names(&plain).unwrap().is_empty());
    }

    #[test]
    fn synthetic_bounding_box_from_mesh_chunk() {
        let mut payload = vec![0u8; 260];
        // Header counts (words 2/3) + bbox min/max at words 27..33.
        payload[8..12].copy_from_slice(&4u32.to_le_bytes());
        payload[12..16].copy_from_slice(&6u32.to_le_bytes());
        for (i, v) in [-1.5f32, -2.5, -3.5, 1.5, 2.5, 3.5].into_iter().enumerate() {
            let o = 108 + 4 * i;
            payload[o..o + 4].copy_from_slice(&v.to_le_bytes());
        }
        let bytes = synthetic(&[0xCCCC_0000], &[&payload]);
        let cgf = parse_cgf(&bytes).unwrap();
        assert_eq!(
            cgf.bounding_box(&bytes).unwrap(),
            Some(([-1.5, -2.5, -3.5], [1.5, 2.5, 3.5]))
        );
        // Absent chunk -> None.
        let plain = synthetic(&[0xCCCC_0016], &[b"aaaaaaaaaaaaaaaaaaaaaaaa"]);
        let plain_cgf = parse_cgf(&plain).unwrap();
        assert_eq!(plain_cgf.bounding_box(&plain).unwrap(), None);
        // Short mesh chunk -> layout error.
        let short = synthetic(&[0xCCCC_0000], &[b"tiny"]);
        let short_cgf = parse_cgf(&short).unwrap();
        assert_eq!(short_cgf.bounding_box(&short), Err(CgfError::StreamLayout(0)));
    }

    fn info_payload(word1: u32, indices: u32, verts: u32, radius: f32) -> Vec<u8> {
        let mut v = vec![0u8; 52];
        v[4..8].copy_from_slice(&word1.to_le_bytes());
        v[20..24].copy_from_slice(&indices.to_le_bytes());
        v[28..32].copy_from_slice(&verts.to_le_bytes());
        v[36..40].copy_from_slice(&radius.to_le_bytes());
        v
    }

    #[test]
    fn synthetic_two_mesh_groups() {
        let mut pos_a = Vec::new();
        for p in [[0.0f32, 0.0, 0.0], [1.0, 0.0, 0.0], [1.0, 1.0, 0.0], [0.0, 1.0, 0.0]] {
            for v in p {
                pos_a.extend_from_slice(&v.to_le_bytes());
            }
        }
        let mut idx_a = Vec::new();
        for i in [0u16, 1, 2, 0, 2, 3] {
            idx_a.extend_from_slice(&i.to_le_bytes());
        }
        let mut pos_b = Vec::new();
        for p in [[5.0f32, 0.0, 0.0], [6.0, 0.0, 0.0], [5.5, 1.0, 0.0]] {
            for v in p {
                pos_b.extend_from_slice(&v.to_le_bytes());
            }
        }
        let p_info_a = info_payload(1, 6, 4, 2.0);
        let p_info_b = info_payload(2, 3, 3, 3.0);
        let p_pos_a = stream_payload(0, &pos_a, 4, 12);
        let p_idx_a = stream_payload(5, &idx_a, 6, 2);
        let p_pos_b = stream_payload(0, &pos_b, 3, 12);
        let mut name_a = b"PieceA".to_vec();
        name_a.push(0);
        let mut name_b = b"PieceB".to_vec();
        name_b.push(0);
        let bytes = synthetic(
            &[0xCCCC_0017, 0xCCCC_0016, 0xCCCC_0016, 0xCCCC_000B, 0xCCCC_0017, 0xCCCC_0016, 0xCCCC_000B],
            &[&p_info_a, &p_pos_a, &p_idx_a, &name_a, &p_info_b, &p_pos_b, &name_b],
        );
        let cgf = parse_cgf(&bytes).unwrap();
        let groups = cgf.mesh_groups(&bytes).unwrap();
        assert_eq!(groups.len(), 2);
        assert_eq!(groups[0].info.vertex_count, 4);
        assert_eq!(groups[0].info.index_count, 6);
        assert_eq!(groups[0].info.declaration_word1, 1);
        assert!((groups[0].info.bounding_radius - 2.0).abs() < 1e-6);
        assert_eq!(groups[0].object_name.as_deref(), Some("PieceA"));
        assert_eq!(groups[0].chunk_range, 0..4);
        assert_eq!(groups[1].info.declaration_word1, 2);
        assert_eq!(groups[1].object_name.as_deref(), Some("PieceB"));
        assert_eq!(groups[1].chunk_range, 4..7);
        // Group-scoped streams stay within their group.
        assert_eq!(cgf.group_positions(&bytes, &groups[0]).unwrap().len(), 4);
        assert_eq!(cgf.group_positions(&bytes, &groups[1]).unwrap()[0], [5.0, 0.0, 0.0]);
        assert_eq!(cgf.group_indices(&bytes, &groups[0]).unwrap(), vec![0, 1, 2, 0, 2, 3]);
        assert!(cgf.group_indices(&bytes, &groups[1]).is_err());
        assert_eq!(cgf.group_bounding_box(&bytes, &groups[0]).unwrap(), None);
        // Whole-file positions() still returns the first stream.
        assert_eq!(cgf.positions(&bytes).unwrap().len(), 4);
    }

    #[test]
    fn real_brush_cgf_via_pak_matches_oracle() {
        use crate::pak::PakArchive;
        let pak_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../extracted/game/Game/Levels/island/level.pak");
        let Ok(bytes) = std::fs::read(&pak_path) else {
            eprintln!("skipping real-file differential: {} absent", pak_path.display());
            return;
        };
        let pak = PakArchive::open(bytes).unwrap();
        let name = "brush/crouch_solid_{a3bbd61d-e70e-4e2a-aa39-29bf0295190d}.cgf";
        let data = pak.extract(name).unwrap();
        assert_eq!(data.len(), 3036);
        let cgf = parse_cgf(&data).unwrap();
        assert_eq!(cgf.header_words, [0xFFFF_0000, 1860, 20]);
        assert_eq!(cgf.chunks.len(), 11);
        let types: Vec<u32> = cgf.chunks.iter().map(|c| c.chunk_type).collect();
        assert_eq!(
            types,
            vec![
                0xCCCC_0015, 0xCCCC_0014, 0xCCCC_0017, 0xCCCC_0016, 0xCCCC_0016, 0xCCCC_0016,
                0xCCCC_0016, 0xCCCC_0016, 0xCCCC_0018, 0xCCCC_0000, 0xCCCC_000B
            ]
        );
        let payload_lens: Vec<usize> = cgf.chunks.iter().map(|c| c.payload_len).collect();
        assert_eq!(payload_lens, vec![164, 408, 52, 312, 312, 216, 96, 408, 228, 260, 204]);
        assert_eq!(cgf.chunks[0].offset, 200);
        assert_eq!(cgf.chunks[10].offset, 2816);
        assert_eq!(cgf.chunks_of_type(0xCCCC_0016).len(), 5);
        // Geometry streams (Python oracle): 24 cuboid positions, 36 indices.
        let streams = cgf.vertex_streams(&data).unwrap();
        assert_eq!(streams.len(), 5);
        assert_eq!(streams[0].stream_id, 0);
        assert_eq!(streams[0].count, 24);
        let positions = cgf.positions(&data).unwrap();
        assert_eq!(positions.len(), 24);
        let approx = |p: [f32; 3], e: [f32; 3]| {
            p.iter().zip(e).all(|(a, b)| (a - b).abs() < 0.01)
        };
        assert!(approx(positions[0], [-6.88, 1.515, 1.303]), "{:?}", positions[0]);
        assert!(approx(positions[1], [-6.88, 1.515, -1.303]), "{:?}", positions[1]);
        assert!(approx(positions[4], [6.881, 1.515, 1.303]), "{:?}", positions[4]);
        // Every vertex sits on the cuboid faces (|x|≈6.88 or |y|≈1.515 or |z|≈1.303 per axis bounds).
        for p in &positions {
            assert!(p[0].abs() < 6.89 && p[1].abs() < 1.52 && p[2].abs() < 1.31, "{p:?}");
        }
        let indices = cgf.indices(&data).unwrap();
        assert_eq!(indices.len(), 36);
        assert_eq!(&indices[..18], &[0, 1, 2, 0, 2, 3, 4, 5, 6, 4, 6, 7, 8, 9, 10, 8, 10, 11]);
        assert!(indices.iter().all(|i| *i < 24));
        let normals = cgf.normals(&data).unwrap();
        assert_eq!(normals.len(), 24);
        assert!(normals.iter().all(|n| (n[0] * n[0] + n[1] * n[1] + n[2] * n[2] - 1.0).abs() < 0.01));
        assert_eq!(cgf.uvs(&data).unwrap().len(), 24);
        // Tangents: 24 unit xyz records, w = ±1 handedness.
        let tangents = cgf.tangents(&data).unwrap();
        assert_eq!(tangents.len(), 24);
        assert_eq!(tangents[0], [0.0, -1.0, 0.0, -1.0]);
        for t in &tangents {
            let len = (t[0] * t[0] + t[1] * t[1] + t[2] * t[2]).sqrt();
            assert!(len > 0.99 && len < 1.01, "tangent {t:?} len {len}");
            assert!(t[3] == 1.0 || t[3] == -1.0, "handedness {t:?}");
        }
        let raw = cgf.tangents_i16(&data).unwrap();
        assert_eq!(raw[0], [0, -32767, 0, -32767]);
        assert_eq!(raw[4], [-32767, 0, 0, -32767]);
        // Mesh declaration + material name (oracle-pinned).
        let info = cgf.mesh_info(&data).unwrap().unwrap();
        assert_eq!(info.index_count, 36);
        assert_eq!(info.vertex_count, 24);
        assert!((info.bounding_radius - 7.165).abs() < 0.01, "radius={}", info.bounding_radius);
        assert_eq!(cgf.material_names(&data).unwrap(), vec!["editor/objects/grid".to_string()]);
        let mats = cgf.materials(&data).unwrap();
        assert_eq!(mats.len(), 1);
        assert_eq!(mats[0].word0, 0);
        assert_eq!(mats[0].sh_opacity, 1.0);
        assert_eq!(cgf.object_name(&data).unwrap().as_deref(), Some("Merged"));
        // Single mesh group spanning declaration..name chunk.
        let groups = cgf.mesh_groups(&data).unwrap();
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].chunk_range, 2..11);
        assert_eq!(groups[0].object_name.as_deref(), Some("Merged"));
        assert_eq!(groups[0].info.declaration_word1, 1);
        assert_eq!(cgf.group_positions(&data, &groups[0]).unwrap(), positions);
        assert_eq!(cgf.group_indices(&data, &groups[0]).unwrap(), indices);
        assert_eq!(cgf.source_info(&data).unwrap(), None);
        assert_eq!(cgf.exporter_version(&data).unwrap(), None);
        // Bounding box from the 0x00 chunk matches stream-0 extremes.
        let (min, max) = cgf.bounding_box(&data).unwrap().unwrap();
        let computed_min = [
            positions.iter().map(|p| p[0]).fold(f32::INFINITY, f32::min),
            positions.iter().map(|p| p[1]).fold(f32::INFINITY, f32::min),
            positions.iter().map(|p| p[2]).fold(f32::INFINITY, f32::min),
        ];
        let computed_max = [
            positions.iter().map(|p| p[0]).fold(f32::NEG_INFINITY, f32::max),
            positions.iter().map(|p| p[1]).fold(f32::NEG_INFINITY, f32::max),
            positions.iter().map(|p| p[2]).fold(f32::NEG_INFINITY, f32::max),
        ];
        for i in 0..3 {
            assert!((min[i] - computed_min[i]).abs() < 0.01, "min[{i}] {} vs {}", min[i], computed_min[i]);
            assert!((max[i] - computed_max[i]).abs() < 0.01, "max[{i}] {} vs {}", max[i], computed_max[i]);
        }
        assert_eq!(cgf.group_bounding_box(&data, &groups[0]).unwrap(), Some((min, max)));
    }

    #[test]
    fn synthetic_global_range_parse() {
        let mut payload = vec![0u8; 52];
        payload[0..4].copy_from_slice(&(1.0f32 / 4800.0).to_le_bytes());
        payload[4..8].copy_from_slice(&160u32.to_le_bytes());
        payload[8..19].copy_from_slice(b"GlobalRange");
        payload[40..44].copy_from_slice(&u32::MAX.to_le_bytes());
        payload[44..48].copy_from_slice(&110u32.to_le_bytes());
        let bytes = synthetic(&[0xCCCC_000E], &[&payload]);
        let cgf = parse_cgf(&bytes).unwrap();
        let g = cgf.global_range(&bytes).unwrap().unwrap();
        assert_eq!(g.secs_per_tick.to_bits(), (1.0f32 / 4800.0).to_bits());
        assert_eq!(g.ticks_per_frame, 160);
        assert_eq!(g.name, "GlobalRange");
        assert_eq!((g.range_start, g.range_end, g.sub_ranges), (-1, 110, 0));
        // Absent chunk -> None; short payload -> typed error.
        let bytes = synthetic(&[0xCCCC_0016], &[b"aaaaaaaaaaaaaaaaaaaaaaaa"]);
        let cgf = parse_cgf(&bytes).unwrap();
        assert_eq!(cgf.global_range(&bytes).unwrap(), None);
        let bytes = synthetic(&[0xCCCC_000E], &[b"short"]);
        let cgf = parse_cgf(&bytes).unwrap();
        assert!(matches!(cgf.global_range(&bytes), Err(CgfError::StreamLayout(0))));
    }

    #[test]
    fn real_global_range_matches_oracle() {
        use crate::pak::PakArchive;
        // Plane.cgf from Objects.pak carries the 0x0E chunk.
        let pak_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../extracted/game/Game/Objects.pak");
        let Ok(bytes) = std::fs::read(&pak_path) else {
            eprintln!("skipping real-file differential: {} absent", pak_path.display());
            return;
        };
        let pak = PakArchive::open(bytes).unwrap();
        let data = pak.extract("Objects/Library/Architecture/Fleet/Plane.cgf").unwrap();
        let cgf = parse_cgf(&data).unwrap();
        let g = cgf.global_range(&data).unwrap().unwrap();
        assert_eq!(g.secs_per_tick.to_bits(), (1.0f32 / 4800.0).to_bits());
        assert_eq!(g.ticks_per_frame, 160);
        assert_eq!(g.name, "GlobalRange");
        assert_eq!((g.range_start, g.range_end, g.sub_ranges), (0, 110, 0));
        // Island brushes have no 0x0E chunk.
        let pak_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../extracted/game/Game/Levels/island/level.pak");
        let Ok(bytes) = std::fs::read(&pak_path) else {
            eprintln!("skipping real-file differential: {} absent", pak_path.display());
            return;
        };
        let pak = PakArchive::open(bytes).unwrap();
        let data = pak.extract("brush/crouch_solid_{a3bbd61d-e70e-4e2a-aa39-29bf0295190d}.cgf").unwrap();
        let cgf = parse_cgf(&data).unwrap();
        assert_eq!(cgf.global_range(&data).unwrap(), None);
    }

    #[test]
    fn synthetic_physics_chunk_infos() {
        // Minimal 228-byte payload with matching size word.
        let mut p228 = vec![0u8; 228];
        p228[0..4].copy_from_slice(&204u32.to_le_bytes());
        p228[24..28].copy_from_slice(&1u32.to_le_bytes()); // word6
        p228[224..228].copy_from_slice(&1u32.to_le_bytes()); // minimal tail word
        p228[56..60].copy_from_slice(&1.0f32.to_le_bytes()); // word14: identity quaternion
        for (i, v) in [1.0f32, 2.0, 3.0].iter().enumerate() {
            p228[32 + i * 4..36 + i * 4].copy_from_slice(&v.to_le_bytes()); // words 8..11
        }
        for (i, v) in [4.0f32, 5.0, 6.0].iter().enumerate() {
            p228[60 + i * 4..64 + i * 4].copy_from_slice(&v.to_le_bytes()); // words 15..18
        }
        p228[72..76].copy_from_slice(&42.5f32.to_le_bytes()); // word18
        // Larger payload with a deliberately wrong size word.
        let mut p300 = vec![0u8; 300];
        p300[0..4].copy_from_slice(&999u32.to_le_bytes());
        let bytes = synthetic(&[0xCCCC_0018, 0xCCCC_0016, 0xCCCC_0018], &[&p228, b"aaaaaaaaaaaaaaaaaaaaaaaa", &p300]);
        let cgf = parse_cgf(&bytes).unwrap();
        let infos = cgf.physics_chunk_infos(&bytes).unwrap();
        assert_eq!(infos.len(), 2);
        assert_eq!(infos[0], PhysicsChunkInfo { payload_len: 228, size_word: 204, n_data_size: 204, n_flags: 0, n_tetrahedra_data_size: 0, n_tetrahedra_chunk_id: 0, reserved: [0, 0], is_minimal_228: true, minimal_tail_word: Some(1), embedded_offset: None, embedded_vertex_count: 0, embedded_trailer_len: None, embedded_trailer_triples: Vec::new(), quaternion: Some([0.0, 0.0, 0.0, 1.0]), minimal_words8_10: Some([1.0, 2.0, 3.0]), minimal_center: Some([4.0, 5.0, 6.0]), minimal_word18: Some(42.5), class_word23: Some(0), subheader: None, dedup_remap: Vec::new(), tri_permutation: Vec::new(), post_ab_offset: None });
        assert_eq!(infos[1].minimal_words8_10, None);
        // Identity quaternion: world tensor = diag(words8..10).
        assert_eq!(infos[0].inertia_tensor_world(), Some([1.0, 0.0, 0.0, 0.0, 2.0, 0.0, 0.0, 0.0, 3.0]));
        // 90° about Z (x,y,z,w)=(0,0,√½,√½): body x/y swap in world.
        let mut rotated = infos[0].clone();
        rotated.quaternion = Some([0.0, 0.0, std::f32::consts::FRAC_1_SQRT_2, std::f32::consts::FRAC_1_SQRT_2]);
        let t = rotated.inertia_tensor_world().unwrap();
        assert!((t[0] - 2.0).abs() < 1e-6 && (t[4] - 1.0).abs() < 1e-6 && (t[8] - 3.0).abs() < 1e-6, "{t:?}");
        assert!(t.iter().enumerate().all(|(i, v)| i % 4 == 0 || v.abs() < 1e-6), "{t:?}");
        assert_eq!(infos[1].minimal_center, None);
        assert_eq!(infos[1].minimal_word18, None);
        assert_eq!(infos[1].payload_len, 300);
        assert_eq!(infos[1].size_word, 999);
        assert!(!infos[1].is_minimal_228);
        assert_eq!(infos[1].minimal_tail_word, None);
        // Embedded class: stream-0 triples copied into the payload.
        let mut stream = vec![0u8; 24];
        stream[4..8].copy_from_slice(&0u32.to_le_bytes()); // stream_id 0
        stream[8..12].copy_from_slice(&3u32.to_le_bytes()); // count
        stream[12..16].copy_from_slice(&12u32.to_le_bytes()); // stride
        for v in [1.0f32, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0] {
            stream.extend_from_slice(&v.to_le_bytes());
        }
        let mut phys = vec![7u8; 200];
        for (i, v) in [0.0f32, 0.0, 0.0, 1.0].iter().enumerate() {
            phys[44 + i * 4..48 + i * 4].copy_from_slice(&v.to_le_bytes());
        }
        phys[100..136].copy_from_slice(&stream[24..]);
        let bytes = synthetic(&[0xCCCC_0016, 0xCCCC_0018], &[&stream, &phys]);
        let cgf = parse_cgf(&bytes).unwrap();
        let infos = cgf.physics_chunk_infos(&bytes).unwrap();
        assert_eq!(infos.len(), 1);
        assert_eq!(infos[0].embedded_offset, Some(100));
        assert_eq!(infos[0].embedded_vertex_count, 3);
        assert_eq!(infos[0].embedded_trailer_len, Some(64));
        assert_eq!(infos[0].embedded_trailer_triples.len(), 5);
        assert_eq!(infos[0].quaternion, Some([0.0, 0.0, 0.0, 1.0]));
        // No 0x18 chunks -> empty vec.
        let bytes = synthetic(&[0xCCCC_0016], &[b"aaaaaaaaaaaaaaaaaaaaaaaa"]);
        let cgf = parse_cgf(&bytes).unwrap();
        assert!(cgf.physics_chunk_infos(&bytes).unwrap().is_empty());
    }

    #[test]
    fn real_physics_chunk_infos_match_oracle() {
        use crate::pak::PakArchive;
        let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../extracted/game/Game");
        // Brush: one minimal chunk.
        let Ok(bytes) = std::fs::read(base.join("Levels/island/level.pak")) else {
            eprintln!("skipping real-file differential: island level.pak absent");
            return;
        };
        let pak = PakArchive::open(bytes).unwrap();
        let data = pak.extract("brush/crouch_solid_{a3bbd61d-e70e-4e2a-aa39-29bf0295190d}.cgf").unwrap();
        let cgf = parse_cgf(&data).unwrap();
        let infos = cgf.physics_chunk_infos(&data).unwrap();
        assert_eq!(infos, vec![PhysicsChunkInfo { payload_len: 228, size_word: 204, n_data_size: 204, n_flags: 0, n_tetrahedra_data_size: 0, n_tetrahedra_chunk_id: 0, reserved: [0, 0], is_minimal_228: true, minimal_tail_word: Some(1), embedded_offset: None, embedded_vertex_count: 0, embedded_trailer_len: None, embedded_trailer_triples: Vec::new(), quaternion: Some([0.0, 0.0, 0.0, 1.0]), minimal_words8_10: infos[0].minimal_words8_10, minimal_center: infos[0].minimal_center, minimal_word18: infos[0].minimal_word18, class_word23: infos[0].class_word23, subheader: infos[0].subheader, dedup_remap: infos[0].dedup_remap.clone(), tri_permutation: infos[0].tri_permutation.clone(), post_ab_offset: infos[0].post_ab_offset }]);
        // Words 15..17 equal the 0x00 bounding-box center.
        let (bmin, bmax) = cgf.bounding_box(&data).unwrap().unwrap();
        let center = infos[0].minimal_center.unwrap();
        for k in 0..3 {
            assert!((center[k] - (bmin[k] + bmax[k]) / 2.0).abs() < 0.01, "center {center:?} vs bbox {bmin:?}..{bmax:?}");
        }
        let off = infos[0].minimal_words8_10.unwrap();
        assert!((off[0] - 144.4729).abs() < 0.01 && (off[1] - 1775.3527).abs() < 0.01 && (off[2] - 1796.9486).abs() < 0.01, "{off:?}");
        // Word18 equals the bbox volume for this box-like brush.
        let w18 = infos[0].minimal_word18.unwrap();
        let vol: f32 = (0..3).map(|k| bmax[k] - bmin[k]).product();
        assert!((w18 - vol).abs() / vol < 0.01, "w18 {w18} vs vol {vol}");
        // Words 8..10 are the box-formula principal inertia diagonal (density 1):
        // I = V/12 · (sy²+sz², sx²+sz², sx²+sy²) — exact on this box brush.
        let sz: [f32; 3] = [bmax[0] - bmin[0], bmax[1] - bmin[1], bmax[2] - bmin[2]];
        let expect = [
            vol / 12.0 * (sz[1] * sz[1] + sz[2] * sz[2]),
            vol / 12.0 * (sz[0] * sz[0] + sz[2] * sz[2]),
            vol / 12.0 * (sz[0] * sz[0] + sz[1] * sz[1]),
        ];
        for k in 0..3 {
            assert!((off[k] - expect[k]).abs() / expect[k] < 0.001, "inertia[{k}] {} vs {}", off[k], expect[k]);
        }
        // Trooper debris: 15 chunks, 3 minimal (groups 1/3/6).
        let Ok(bytes) = std::fs::read(base.join("Objects.pak")) else {
            eprintln!("skipping real-file differential: Objects.pak absent");
            return;
        };
        let pak = PakArchive::open(bytes).unwrap();
        let data = pak.extract("Objects/Characters/Alien/trooper/trooper_debris_pieces_new.cgf").unwrap();
        let cgf = parse_cgf(&data).unwrap();
        let infos = cgf.physics_chunk_infos(&data).unwrap();
        assert_eq!(infos.len(), 15);
        assert_eq!(infos.iter().filter(|i| i.is_minimal_228).count(), 3);
        assert!(infos.iter().filter(|i| i.is_minimal_228).all(|i| i.minimal_tail_word == Some(1)));
        assert!(infos.iter().filter(|i| !i.is_minimal_228).all(|i| i.minimal_tail_word.is_none()));
        assert_eq!(infos[0].payload_len, 2881);
        assert_eq!(infos[0].size_word, 2857);
        // Trooper subclass embeds stream-0 verbatim at 162+2*verts.
        assert_eq!(infos[0].embedded_offset, Some(460));
        assert_eq!(infos[0].embedded_vertex_count, 149);
        assert_eq!(infos[0].embedded_trailer_len, Some(633));
        assert_eq!(infos[9].embedded_trailer_len, Some(609)); // group-9 anomaly
        // Trailer leading triples: 30 entries, 9 unique (8 corners + origin).
        let triples = &infos[0].embedded_trailer_triples;
        assert_eq!(triples.len(), 30);
        let uniq: std::collections::HashSet<[i64; 3]> = triples
            .iter()
            .map(|t| [(t[0] * 100000.0).round() as i64, (t[1] * 100000.0).round() as i64, (t[2] * 100000.0).round() as i64])
            .collect();
        assert_eq!(uniq.len(), 9);
        assert!(triples.iter().any(|t| t.iter().all(|v| v.abs() < 1e-4)));
        // Pre-region quaternion (words 11..15) is unit-norm.
        let q = infos[0].quaternion.unwrap();
        let norm_sq: f32 = q.iter().map(|v| v * v).sum();
        assert!((norm_sq - 1.0).abs() < 0.01, "{q:?}");
        assert!((q[3] - 0.9966).abs() < 0.001, "{q:?}");
        // Minimal-class quaternions are unit too (group 1: (±0.5)^4).
        let q1 = infos[1].quaternion.unwrap();
        assert!(q1.iter().all(|v| (v.abs() - 0.5).abs() < 0.01), "{q1:?}");
        assert!(infos.iter().all(|i| i.quaternion.map_or(true, |q| {
            (q.iter().map(|v| v * v).sum::<f32>() - 1.0).abs() < 0.01
        })));
        assert!(infos.iter().filter(|i| i.is_minimal_228).all(|i| i.embedded_offset.is_none() && i.embedded_vertex_count == 0));
        // Universal invariant: size_word == payload_len - 24.
        assert!(infos.iter().all(|i| i.size_word as usize + 24 == i.payload_len));
    }

    #[test]
    fn synthetic_physics_other_layout() {
        // Stream-0 positions (2 verts) that do NOT appear in the
        // physics payload (no embedded copy -> "other" layout).
        let mut pos_bytes = Vec::new();
        for v in [9.0f32, 9.0, 9.0, 8.0, 8.0, 8.0] {
            pos_bytes.extend_from_slice(&v.to_le_bytes());
        }
        let stream = stream_payload(0, &pos_bytes, 2, 12);
        // Other-class payload: w23=1, subheader w24=3,w25=2,w26=6,w27=64,
        // A (dedup remap) u16[3] at 113, B (tri permutation) u16[2] at 120.
        let mut phys = vec![0u8; 200];
        let put = |p: &mut [u8], off: usize, v: u32| p[off..off + 4].copy_from_slice(&v.to_le_bytes());
        put(&mut phys, 0, 200 - 24);
        put(&mut phys, 24, 1); // word6
        put(&mut phys, 56, 1.0f32.to_bits()); // identity quaternion w
        put(&mut phys, 92, 1); // word23
        put(&mut phys, 96, 3);
        put(&mut phys, 100, 2);
        put(&mut phys, 104, 6);
        put(&mut phys, 108, 64);
        phys[112] = 1;
        for (i, v) in [0u16, 0, 1].iter().enumerate() {
            phys[113 + 2 * i..115 + 2 * i].copy_from_slice(&v.to_le_bytes());
        }
        for (i, v) in [5u16, 3].iter().enumerate() {
            phys[120 + 2 * i..122 + 2 * i].copy_from_slice(&v.to_le_bytes());
        }
        let bytes = synthetic(&[0xCCCC_0016, 0xCCCC_0018], &[&stream, &phys]);
        let cgf = parse_cgf(&bytes).unwrap();
        let infos = cgf.physics_chunk_infos(&bytes).unwrap();
        assert_eq!(infos.len(), 1);
        let info = &infos[0];
        assert_eq!(info.class_word23, Some(1));
        assert_eq!(info.subheader, Some([3, 2, 6, 64]));
        assert_eq!(info.dedup_remap, vec![0, 0, 1]);
        assert_eq!(info.tri_permutation, vec![5, 3]);
        assert_eq!(info.post_ab_offset, Some(124));
        assert_eq!(info.embedded_offset, None);
    }

    #[test]
    fn real_physics_other_and_phase2_embedded() {
        use crate::pak::PakArchive;
        let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../extracted/game/Game");
        let Ok(pak) = PakArchive::open_file(&base.join("Objects.pak")) else {
            eprintln!("skipping real-file differential: Objects.pak absent");
            return;
        };
        // turret.cgf: "other" class — dedup remap + tri permutation
        // by reference, no position copy (oracle census; tubePose
        // has the same layout but is strict-rejected, Q-CGF-1).
        let data = pak.extract("Objects/Characters/Alien/warrior/turret.cgf").unwrap();
        let cgf = parse_cgf(&data).unwrap();
        let infos = cgf.physics_chunk_infos(&data).unwrap();
        assert_eq!(infos.len(), 1);
        let info = &infos[0];
        assert_eq!(info.payload_len, 4684);
        assert_eq!(info.class_word23, Some(1));
        assert_eq!(info.subheader, Some([587, 320, 6, 64]));
        assert_eq!(info.embedded_offset, None);
        assert_eq!(info.dedup_remap.len(), 587);
        let uniq: std::collections::HashSet<u16> = info.dedup_remap.iter().copied().collect();
        assert_eq!(uniq.len(), 162);
        assert_eq!(info.tri_permutation.len(), 320);
        assert_eq!(info.post_ab_offset, Some(1928));
        assert_eq!(info.payload_len - info.post_ab_offset.unwrap(), 2756);
        // pf_hall_ceiling03: phase-2 embedded copy at 242 (2 mod 4) —
        // the any-phase detector must find it (114 + 2*64 = 242).
        // (Hunter_debris has phase-2 copies too but is strict-rejected.)
        let data = pak.extract("Objects/Library/Architecture/Multiplayer/prototype_factory/interior/pf_hall_ceiling03.cgf").unwrap();
        let cgf = parse_cgf(&data).unwrap();
        let infos = cgf.physics_chunk_infos(&data).unwrap();
        let hit = infos.iter().find(|i| i.embedded_offset == Some(242)).expect("phase-2 embedded copy");
        assert_eq!(hit.embedded_vertex_count, 42);
        assert_eq!(hit.class_word23, Some(1));
        assert_eq!(hit.subheader.map(|s| s[0]), Some(64));
        assert_eq!(hit.post_ab_offset, Some(242 + 42 * 12));
        assert_eq!(hit.dedup_remap.len(), 64);
        assert!(hit.tri_permutation.is_empty());
    }

    fn synthetic_chunk_d(header: [u32; 4], records: &[[u32; 10]]) -> Vec<u8> {
        let mut p = Vec::new();
        for w in header {
            p.extend_from_slice(&w.to_le_bytes());
        }
        for r in records {
            for w in r {
                p.extend_from_slice(&w.to_le_bytes());
            }
        }
        p
    }

    #[test]
    fn synthetic_chunk_d_parse() {
        let one = f32::to_bits(1.0);
        let neg_one = f32::to_bits(-1.0);
        let rec0 = [35200, one, neg_one, one, 0, 0, 0, 0, 0, 0];
        let rec1 = [41600, one, one, one, 0, 0, 0, 0, 0, 0];
        let payload = synthetic_chunk_d([6, 2, 0, 16], &[rec0, rec1]);
        assert_eq!(payload.len(), 96);
        let bytes = synthetic(&[0xCCCC_000D], &[&payload]);
        let cgf = parse_cgf(&bytes).unwrap();
        let infos = cgf.chunk_d_infos(&bytes).unwrap();
        assert_eq!(infos.len(), 1);
        assert_eq!(infos[0].header_words, [6, 2, 0, 16]);
        assert_eq!(infos[0].record_stride, 40);
        assert_eq!(infos[0].records.len(), 2);
        assert_eq!(infos[0].records[0].id_word, 35200);
        assert_eq!(infos[0].records[0].floats, [1.0, -1.0, 1.0]);
        assert_eq!(infos[0].records[0].tail_words, vec![0; 6]);
        assert_eq!(infos[0].records[1].id_word, 41600);
        // 36-byte stride subtype (52-byte payload).
        let mut p52 = Vec::new();
        for w in [9u32, 1, 0, 4] {
            p52.extend_from_slice(&w.to_le_bytes());
        }
        for w in [0u32, 7, 0, 0, 0, 0, 0, 0, 0] {
            p52.extend_from_slice(&w.to_le_bytes());
        }
        assert_eq!(p52.len(), 52);
        let bytes = synthetic(&[0xCCCC_000D], &[&p52]);
        let cgf = parse_cgf(&bytes).unwrap();
        let infos = cgf.chunk_d_infos(&bytes).unwrap();
        assert_eq!(infos[0].record_stride, 36);
        assert_eq!(infos[0].records[0].tail_words.len(), 5);
        // Malformed sizes are typed errors, not panics.
        let bytes = synthetic(&[0xCCCC_000D], &[b"tiny"]);
        let cgf = parse_cgf(&bytes).unwrap();
        assert!(matches!(cgf.chunk_d_infos(&bytes), Err(CgfError::StreamLayout(0))));
        let bad = synthetic_chunk_d([6, 3, 0, 0], &[rec0]); // (56-16) % 3 != 0
        let bytes = synthetic(&[0xCCCC_000D], &[&bad]);
        let cgf = parse_cgf(&bytes).unwrap();
        assert!(matches!(cgf.chunk_d_infos(&bytes), Err(CgfError::StreamLayout(0))));
        // Absent chunk -> empty.
        let bytes = synthetic(&[0xCCCC_0016], &[b"aaaaaaaaaaaaaaaaaaaaaaaa"]);
        let cgf = parse_cgf(&bytes).unwrap();
        assert!(cgf.chunk_d_infos(&bytes).unwrap().is_empty());
    }

    #[test]
    fn real_chunk_d_matches_oracle() {
        use crate::pak::PakArchive;
        let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../extracted/game/Game/Objects.pak");
        let Ok(bytes) = std::fs::read(&base) else {
            eprintln!("skipping real-file differential: {} absent", base.display());
            return;
        };
        let pak = PakArchive::open(bytes).unwrap();
        let find = |needle: &str| {
            pak.entries()
                .iter()
                .find(|e| e.name.contains(needle))
                .map(|e| e.name.clone())
                .unwrap_or_else(|| panic!("{needle} entry"))
        };
        // Barnes: one 52-byte chunk (36-byte stride subtype).
        // (Alien_tubePose_01's 0x0D directory entry disagrees
        // with its repeated chunk header, so the strict
        // container parser rejects that file outright.)
        let data = pak.extract(&find("Barnes.cgf")).unwrap();
        let cgf = parse_cgf(&data).unwrap();
        let infos = cgf.chunk_d_infos(&data).unwrap();
        assert_eq!(infos.len(), 3);
        assert_eq!(infos[0].header_words, [9, 1, 0, 4]);
        assert_eq!(infos[0].record_stride, 36);
        assert_eq!(infos[1].header_words, [10, 1, 0, 5]);
        assert_eq!(infos[1].record_stride, 40);
        assert_eq!(infos[0].records[0].id_word, 0);
        assert_eq!(infos[0].records[0].floats[1], 0.0);
        assert_eq!(infos[0].records[0].floats[2], 0.0);
        // Hunter: one 96-byte chunk, two records.
        let data = pak.extract(&find("Hunter.cgf")).unwrap();
        let cgf = parse_cgf(&data).unwrap();
        let infos = cgf.chunk_d_infos(&data).unwrap();
        assert_eq!(infos.len(), 1);
        assert_eq!(infos[0].header_words, [6, 2, 0, 16]);
        assert_eq!(infos[0].records.len(), 2);
        assert_eq!(infos[0].records[0].id_word, 35200);
        assert_eq!(infos[0].records[1].id_word, 41600);
        assert!(infos[0].records.iter().all(|r| r.floats.iter().all(|v| (v.abs() - 1.0).abs() < 0.01)));
    }

    #[test]
    fn synthetic_bone_names_parse() {
        let bytes = synthetic(&[0xCCCC_0005], &[b"Pelvis\0Bip01 Spine\0\0"]);
        let cgf = parse_cgf(&bytes).unwrap();
        assert_eq!(
            cgf.bone_names(&bytes).unwrap(),
            Some(vec!["Pelvis".to_string(), "Bip01 Spine".to_string()])
        );
        // Absent chunk -> None; empty payload -> empty list.
        let bytes = synthetic(&[0xCCCC_0016], &[b"aaaaaaaaaaaaaaaaaaaaaaaa"]);
        let cgf = parse_cgf(&bytes).unwrap();
        assert_eq!(cgf.bone_names(&bytes).unwrap(), None);
        let bytes = synthetic(&[0xCCCC_0005], &[b"\0\0\0"]);
        let cgf = parse_cgf(&bytes).unwrap();
        assert_eq!(cgf.bone_names(&bytes).unwrap(), Some(Vec::new()));
    }

    #[test]
    fn real_bone_names_match_oracle() {
        use crate::pak::PakArchive;
        let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../extracted/game/Game/Objects.pak");
        let Ok(bytes) = std::fs::read(&base) else {
            eprintln!("skipping real-file differential: {} absent", base.display());
            return;
        };
        let pak = PakArchive::open(bytes).unwrap();
        let find = |needle: &str| {
            pak.entries()
                .iter()
                .find(|e| e.name.ends_with(needle))
                .map(|e| e.name.clone())
                .unwrap_or_else(|| panic!("{needle} entry"))
        };
        // Humanoid rig: 56 bone names, Pelvis first.
        let data = pak.extract(&find("Harry_Cortez.cgf")).unwrap();
        let cgf = parse_cgf(&data).unwrap();
        let names = cgf.bone_names(&data).unwrap().unwrap();
        assert_eq!(names.len(), 56);
        assert_eq!(names[0], "Pelvis");
        assert_eq!(names[1], "Bip01 Spine");
        assert_eq!(names[55], "Bip01 R Toe0");
        assert!(names.iter().any(|n| n == "weapon_bone"));
        // Note: reef_fish01 and trooper_idleVert carry 0x05 bone
        // lists too (2 and 84 names by oracle walk), but their
        // chunk directory entries disagree with the repeated
        // headers, so the strict container parser rejects those
        // files before bone_names can run (documented in
        // VERIFICATION.md); Harry_Cortez parses cleanly.
    }

    #[test]
    fn synthetic_bone_records_parse() {
        use crate::hash::crc32;
        let mut payload = Vec::new();
        payload.extend_from_slice(&2u32.to_le_bytes());
        // Record 0: root "Root", parent -1, 1 child, limits ±1e10, scale 1s.
        let mut r0 = vec![0u8; 152];
        r0[0..4].copy_from_slice(&0u32.to_le_bytes());
        r0[4..8].copy_from_slice(&(-1i32).to_le_bytes());
        r0[8..12].copy_from_slice(&1u32.to_le_bytes());
        r0[12..16].copy_from_slice(&crc32(b"Root").to_le_bytes());
        r0[48..52].copy_from_slice(&8i32.to_le_bytes()); // sequential_id
        for (i, v) in [-1e10f32, -1e10, -1e10, 1e10, 1e10, 1e10].iter().enumerate() {
            r0[56 + i * 4..60 + i * 4].copy_from_slice(&v.to_le_bytes());
        }
        for i in 0..3 {
            r0[92 + i * 4..96 + i * 4].copy_from_slice(&1.0f32.to_le_bytes());
        }
        payload.extend_from_slice(&r0);
        // Record 1: child "Child", parent 0, marker matrix word29=100.
        let mut r1 = vec![0u8; 152];
        r1[0..4].copy_from_slice(&1u32.to_le_bytes());
        r1[8..12].copy_from_slice(&0u32.to_le_bytes()); // child_count 0 (word2 at +8? parent at +4=0)
        r1[12..16].copy_from_slice(&crc32(b"Child").to_le_bytes());
        r1[116..120].copy_from_slice(&100.0f32.to_le_bytes());
        payload.extend_from_slice(&r1);
        let bytes = synthetic(&[0xCCCC_0003], &[&payload]);
        let cgf = parse_cgf(&bytes).unwrap();
        let infos = cgf.bone_records(&bytes).unwrap();
        assert_eq!(infos.len(), 1);
        assert_eq!(infos[0].header_word0, 2);
        let recs = &infos[0].records;
        assert_eq!(recs.len(), 2);
        assert_eq!((recs[0].index, recs[0].parent, recs[0].child_count), (0, -1, 1));
        assert_eq!(recs[0].name_crc32, crc32(b"Root"));
        assert_eq!(recs[0].sequential_id, 8);
        assert_eq!(recs[0].limits, [-1e10, -1e10, -1e10, 1e10, 1e10, 1e10]);
        assert_eq!(recs[0].scale, [1.0, 1.0, 1.0]);
        assert_eq!((recs[1].index, recs[1].parent), (1, 0));
        assert_eq!(recs[1].name_crc32, crc32(b"Child"));
        assert_eq!(recs[1].matrix_or_marker[0], 100.0);
        // Malformed length -> typed error; absent chunk -> empty.
        let bad = synthetic(&[0xCCCC_0003], &[b"tiny"]);
        let cgf = parse_cgf(&bad).unwrap();
        assert!(matches!(cgf.bone_records(&bad), Err(CgfError::StreamLayout(0))));
        let bytes = synthetic(&[0xCCCC_0016], &[b"aaaaaaaaaaaaaaaaaaaaaaaa"]);
        let cgf = parse_cgf(&bytes).unwrap();
        assert!(cgf.bone_records(&bytes).unwrap().is_empty());
    }

    #[test]
    fn real_bone_records_match_oracle() {
        use crate::hash::crc32;
        use crate::pak::PakArchive;
        let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../extracted/game/Game/Objects.pak");
        let Ok(bytes) = std::fs::read(&base) else {
            eprintln!("skipping real-file differential: {} absent", base.display());
            return;
        };
        let pak = PakArchive::open(bytes).unwrap();
        let name = pak
            .entries()
            .iter()
            .find(|e| e.name.ends_with("Harry_Cortez.cgf"))
            .map(|e| e.name.clone())
            .expect("Harry_Cortez.cgf entry");
        let data = pak.extract(&name).unwrap();
        let cgf = parse_cgf(&data).unwrap();
        let infos = cgf.bone_records(&data).unwrap();
        assert_eq!(infos.len(), 1);
        assert_eq!(infos[0].header_word0, 57);
        let recs = &infos[0].records;
        assert_eq!(recs.len(), 57);
        // Structural invariants (verified fleet-wide by oracle).
        assert!(recs.iter().enumerate().all(|(i, r)| r.index as usize == i));
        assert_eq!(recs[0].parent, -1);
        assert!(recs.iter().skip(1).all(|r| r.parent >= 0 && (r.parent as u32) < r.index));
        for (i, r) in recs.iter().enumerate() {
            let counted = recs.iter().filter(|c| c.parent == i as i32).count() as u32;
            assert_eq!(r.child_count, counted, "child count at {i}");
        }
        // Name CRCs match the true bone names (0x05 payload's
        // first names are overwritten by its repeated header in
        // this file, so record 0/1 names come from the CRCs).
        assert_eq!(recs[0].name_crc32, crc32(b"Bip01"));
        assert_eq!(recs[1].name_crc32, crc32(b"Bip01 Pelvis"));
    }

    #[test]
    fn synthetic_skeleton_joins_names_by_crc() {
        use crate::hash::crc32;
        let mut payload = Vec::new();
        payload.extend_from_slice(&2u32.to_le_bytes());
        for (idx, parent, crc_name) in [(0u32, -1i32, "Root"), (1, 0, "Child")] {
            let mut rec = vec![0u8; 152];
            rec[0..4].copy_from_slice(&idx.to_le_bytes());
            rec[4..8].copy_from_slice(&parent.to_le_bytes());
            rec[12..16].copy_from_slice(&crc32(crc_name.as_bytes()).to_le_bytes());
            payload.extend_from_slice(&rec);
        }
        let bytes = synthetic(
            &[0xCCCC_0003, 0xCCCC_0005],
            &[&payload, b"Root\0Child\0\0"],
        );
        let cgf = parse_cgf(&bytes).unwrap();
        let skel = cgf.skeleton(&bytes).unwrap().unwrap();
        assert_eq!(skel.len(), 2);
        assert_eq!(skel[0].name.as_deref(), Some("Root"));
        assert_eq!(skel[0].record.parent, -1);
        assert_eq!(skel[1].name.as_deref(), Some("Child"));
        assert_eq!(skel[1].record.parent, 0);
        // No 0x03 chunk -> None.
        let bytes = synthetic(&[0xCCCC_0005], &[b"Root\0\0"]);
        let cgf = parse_cgf(&bytes).unwrap();
        assert_eq!(cgf.skeleton(&bytes).unwrap(), None);
    }

    #[test]
    fn real_skeleton_matches_oracle() {
        use crate::pak::PakArchive;
        let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../extracted/game/Game/Objects.pak");
        let Ok(bytes) = std::fs::read(&base) else {
            eprintln!("skipping real-file differential: {} absent", base.display());
            return;
        };
        let pak = PakArchive::open(bytes).unwrap();
        let name = pak
            .entries()
            .iter()
            .find(|e| e.name.ends_with("Harry_Cortez.cgf"))
            .map(|e| e.name.clone())
            .expect("Harry_Cortez.cgf entry");
        let data = pak.extract(&name).unwrap();
        let cgf = parse_cgf(&data).unwrap();
        let skel = cgf.skeleton(&data).unwrap().unwrap();
        assert_eq!(skel.len(), 57);
        // First two true names were overwritten by the repeated
        // 0x05 header in-file, so they cannot be recovered.
        assert_eq!(skel[0].name, None);
        assert_eq!(skel[1].name, None);
        assert_eq!(skel[1].record.parent, 0);
        assert_eq!(skel[2].name.as_deref(), Some("Bip01 Spine"));
        assert!(skel.iter().filter(|b| b.name.is_some()).count() >= 50);
    }

    #[test]
    fn synthetic_chr_bones_parse() {
        use crate::hash::crc32;
        // ACDC0000: 32B header + 2 records of 584B (name at +312).
        let mut names_payload = vec![0u8; 32 + 2 * 584];
        for (r, name) in [(0usize, "Bip01"), (1, "Bip01 Pelvis")] {
            let base = 32 + r * 584;
            names_payload[base..base + 4].copy_from_slice(&crc32(name.as_bytes()).to_le_bytes());
            names_payload[base + 312..base + 312 + name.len()].copy_from_slice(name.as_bytes());
        }
        // ACDC0001: 32B header + 2 records of 152B (0x03 field layout).
        let mut recs_payload = vec![0u8; 32 + 2 * 152];
        for (r, (parent, crc_name)) in [(-1i32, "Bip01"), (0, "Bip01 Pelvis")].iter().enumerate() {
            let base = 32 + r * 152;
            recs_payload[base..base + 4].copy_from_slice(&(r as u32).to_le_bytes());
            recs_payload[base + 4..base + 8].copy_from_slice(&parent.to_le_bytes());
            recs_payload[base + 12..base + 16].copy_from_slice(&crc32(crc_name.as_bytes()).to_le_bytes());
        }
        let bytes = synthetic(
            &[0xACDC_0000, 0xACDC_0001],
            &[&names_payload, &recs_payload],
        );
        let cgf = parse_cgf(&bytes).unwrap();
        assert_eq!(
            cgf.chr_bone_names(&bytes).unwrap(),
            Some(vec!["Bip01".to_string(), "Bip01 Pelvis".to_string()])
        );
        let recs = cgf.chr_bone_records(&bytes).unwrap().unwrap();
        assert_eq!(recs.len(), 2);
        assert_eq!((recs[0].parent, recs[1].parent), (-1, 0));
        let skel = cgf.skeleton_chr(&bytes).unwrap().unwrap();
        assert_eq!(skel[0].name.as_deref(), Some("Bip01"));
        assert_eq!(skel[1].name.as_deref(), Some("Bip01 Pelvis"));
        assert_eq!(skel[1].record.parent, 0);
        // Absent chunks -> None; malformed stride -> typed error.
        let bytes = synthetic(&[0xCCCC_0003], &[b"aaaaaaaaaaaaaaaaaaaa"]);
        let cgf = parse_cgf(&bytes).unwrap();
        assert_eq!(cgf.chr_bone_names(&bytes).unwrap(), None);
        assert_eq!(cgf.skeleton_chr(&bytes).unwrap(), None);
        let bad = synthetic(&[0xACDC_0000], &[b"short"]);
        let cgf = parse_cgf(&bad).unwrap();
        assert!(matches!(cgf.chr_bone_names(&bad), Err(CgfError::StreamLayout(0))));
    }

    #[test]
    fn real_chr_skeleton_matches_oracle() {
        use crate::pak::PakArchive;
        let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../extracted/game/Game/Objects.pak");
        let Ok(pak) = PakArchive::open_file(&base) else {
            eprintln!("skipping real-file differential: {} absent", base.display());
            return;
        };
        let data = pak
            .extract("Objects/Characters/Heads/Story/Harry_Cortez/Harry_Cortez.chr")
            .unwrap();
        let cgf = parse_cgf(&data).unwrap();
        let names = cgf.chr_bone_names(&data).unwrap().unwrap();
        assert_eq!(names.len(), 57);
        assert_eq!(names[0], "Bip01");
        assert_eq!(names[1], "Bip01 Pelvis");
        assert_eq!(names[56], "Bip01 R Toe0");
        let skel = cgf.skeleton_chr(&data).unwrap().unwrap();
        assert_eq!(skel.len(), 57);
        assert_eq!(skel[0].name.as_deref(), Some("Bip01"));
        assert_eq!(skel[0].record.parent, -1);
        assert_eq!(skel[1].name.as_deref(), Some("Bip01 Pelvis"));
        assert_eq!(skel[1].record.parent, 0);
        assert!(skel.iter().all(|b| b.name.is_some()));
    }

    #[test]
    fn synthetic_skin_lists_parse() {
        let mut payload = vec![0u8; 32 + 2 * 3];
        payload[0..4].copy_from_slice(&7u32.to_le_bytes());
        for (i, v) in [-0.0882f32, -0.0881, 1.5347].iter().enumerate() {
            payload[4 + i * 4..8 + i * 4].copy_from_slice(&v.to_le_bytes());
        }
        payload[28..32].copy_from_slice(&3u32.to_le_bytes());
        for (i, v) in [600u16, 601, 757].iter().enumerate() {
            payload[32 + i * 2..34 + i * 2].copy_from_slice(&v.to_le_bytes());
        }
        let bytes = synthetic(&[0xAAFC_0004], &[&payload]);
        let cgf = parse_cgf(&bytes).unwrap();
        let lists = cgf.skin_lists(&bytes).unwrap();
        assert_eq!(lists.len(), 1);
        assert_eq!(lists[0].sequential_id, 7);
        assert!((lists[0].bounds_a[2] - 1.5347).abs() < 1e-6);
        assert_eq!(lists[0].vertex_indices, vec![600, 601, 757]);
        // Count/length mismatch -> typed error; absent -> empty.
        let mut bad = payload.clone();
        bad[28..32].copy_from_slice(&99u32.to_le_bytes());
        let bytes = synthetic(&[0xAAFC_0004], &[&bad]);
        let cgf = parse_cgf(&bytes).unwrap();
        assert!(matches!(cgf.skin_lists(&bytes), Err(CgfError::StreamLayout(0))));
        let bytes = synthetic(&[0xCCCC_0016], &[b"aaaaaaaaaaaaaaaaaaaaaaaa"]);
        let cgf = parse_cgf(&bytes).unwrap();
        assert!(cgf.skin_lists(&bytes).unwrap().is_empty());
    }

    #[test]
    fn real_skin_lists_match_oracle() {
        use crate::pak::PakArchive;
        let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../extracted/game/Game/Objects.pak");
        let Ok(pak) = PakArchive::open_file(&base) else {
            eprintln!("skipping real-file differential: {} absent", base.display());
            return;
        };
        let data = pak
            .extract("Objects/Characters/Heads/Story/Harry_Cortez/Harry_Cortez.chr")
            .unwrap();
        let cgf = parse_cgf(&data).unwrap();
        let lists = cgf.skin_lists(&data).unwrap();
        assert!(lists.len() >= 3);
        assert_eq!(lists[0].vertex_indices.len(), 0);
        assert_eq!(lists[1].sequential_id, 7);
        assert_eq!(lists[1].vertex_indices.len(), 326);
        assert_eq!(&lists[1].vertex_indices[..3], &[600, 601, 757]);
        assert_eq!(lists[2].vertex_indices.len(), 3923);
        assert_eq!(&lists[2].vertex_indices[..4], &[0, 1, 2, 3]);
        assert!(lists.iter().all(|l| {
            (0..3).all(|k| l.bounds_a[k] < l.bounds_b[k])
        }));
    }

    fn caf_track_payload(
        crc: u32,
        rot_type: u8,
        tcode: u8,
        keys: &[u64],
        times: &[u32],
        translations: &[[f32; 3]],
        own_times: bool,
    ) -> Vec<u8> {
        let a = keys.len() as u16;
        let b = translations.len() as u16;
        let mut p = Vec::new();
        p.extend_from_slice(&crc.to_le_bytes());
        p.extend_from_slice(&a.to_le_bytes());
        p.extend_from_slice(&b.to_le_bytes());
        p.push(rot_type);
        p.push(tcode);
        p.push(if translations.is_empty() { 0 } else { 2 });
        p.push(if own_times { 1 } else { 0 });
        p.extend_from_slice(&(if own_times { 1u32 } else { 0 }).to_le_bytes());
        for k in keys {
            p.extend_from_slice(&k.to_le_bytes()[..6]);
        }
        for t in times {
            if tcode == 1 {
                p.extend_from_slice(&(*t as u16).to_le_bytes());
            } else {
                p.push(*t as u8);
            }
        }
        for tr in translations {
            for v in tr {
                p.extend_from_slice(&v.to_le_bytes());
            }
        }
        if own_times {
            for tr in translations.iter().enumerate() {
                let t = times.get(tr.0).copied().unwrap_or(0);
                p.extend_from_slice(&(t as u16).to_le_bytes());
            }
        }
        p
    }

    #[test]
    fn synthetic_caf_tracks_parse() {
        use crate::hash::crc32;
        // Identity key (idx=3, fields 16384) and x=1 key (idx=0).
        let identity: u64 = 16384 | (16384 << 15) | (16384u64 << 30) | (3 << 46);
        let x_only: u64 = 16384 | (16384 << 15) | (16384u64 << 30);
        let payload = caf_track_payload(
            crc32(b"Bip01"),
            5,
            1,
            &[identity, x_only],
            &[0, 10],
            &[[0.0, 0.0, 0.0], [0.1, 0.0, 0.0]],
            true,
        );
        let bytes = synthetic(&[0xCCCC_000D], &[&payload]);
        let cgf = parse_cgf(&bytes).unwrap();
        let tracks = cgf.caf_tracks(&bytes).unwrap();
        assert_eq!(tracks.len(), 1);
        let tr = &tracks[0];
        assert_eq!(tr.name_crc32, crc32(b"Bip01"));
        assert_eq!(tr.rotation_times, vec![0, 10]);
        assert_eq!(tr.translation_times, vec![0, 10]);
        assert_eq!(tr.translations, vec![[0.0, 0.0, 0.0], [0.1, 0.0, 0.0]]);
        match tr.rotations[0] {
            CafRotationKey::SmallestThree(q) => {
                assert!(q[0].abs() < 1e-6 && q[1].abs() < 1e-6 && (q[3] - 1.0).abs() < 1e-6, "{q:?}");
            }
            other => panic!("expected SmallestThree, got {other:?}"),
        }
        match tr.rotations[1] {
            CafRotationKey::SmallestThree(q) => {
                assert!((q[0] - 1.0).abs() < 1e-6 && q[1].abs() < 1e-6 && q[3].abs() < 1e-6, "{q:?}");
            }
            other => panic!("expected SmallestThree, got {other:?}"),
        }
        // Type-8 keys pass through raw; malformed length errors.
        let mut raw_payload = Vec::new();
        raw_payload.extend_from_slice(&0xDEADBEEFu32.to_le_bytes());
        raw_payload.extend_from_slice(&1u16.to_le_bytes());
        raw_payload.extend_from_slice(&0u16.to_le_bytes());
        raw_payload.extend_from_slice(&[8, 2, 0, 0]);
        raw_payload.extend_from_slice(&0u32.to_le_bytes());
        raw_payload.extend_from_slice(&[1, 2, 3, 4, 5, 6, 7, 8]);
        raw_payload.push(7); // u8 time (tcode1=2)
        let bytes = synthetic(&[0xCCCC_000D], &[&raw_payload]);
        let cgf = parse_cgf(&bytes).unwrap();
        let tracks = cgf.caf_tracks(&bytes).unwrap();
        assert_eq!(tracks[0].rotations, vec![CafRotationKey::Raw8([1, 2, 3, 4, 5, 6, 7, 8])]);
        assert_eq!(tracks[0].rotation_times, vec![7]);
        let mut bad = raw_payload.clone();
        bad.truncate(bad.len() - 3);
        let bytes = synthetic(&[0xCCCC_000D], &[&bad]);
        let cgf = parse_cgf(&bytes).unwrap();
        assert!(matches!(cgf.caf_tracks(&bytes), Err(CgfError::StreamLayout(0))));
    }

    #[test]
    fn real_caf_tracks_match_oracle() {
        use crate::pak::PakArchive;
        let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../extracted/game/Game/Animations.pak");
        let Ok(pak) = PakArchive::open_file(&base) else {
            eprintln!("skipping real-file differential: {} absent", base.display());
            return;
        };
        let data = pak
            .extract("Animations/human/male/cinematics/mine/ab3/cineMine_ab3_VTOLMarineRepelUpIdle_01.caf")
            .unwrap();
        let cgf = parse_cgf(&data).unwrap();
        let tracks = cgf.caf_tracks(&data).unwrap();
        assert_eq!(tracks.len(), 63);
        let first = &tracks[0];
        assert_eq!(first.name_crc32, crate::hash::crc32(b"Bip01"));
        assert_eq!(first.rotations.len(), 2);
        match first.rotations[0] {
            CafRotationKey::SmallestThree(q) => {
                assert!(q[0].abs() < 0.01 && q[1].abs() < 0.01 && (q[3] - 1.0).abs() < 0.01, "{q:?}");
            }
            other => panic!("expected SmallestThree, got {other:?}"),
        }
        assert_eq!(first.translation_times, first.rotation_times);
        assert!(tracks.iter().all(|t| t.rotation_times.windows(2).all(|w| w[0] <= w[1])));
    }

    #[test]
    fn synthetic_caf_track_sampling() {
        use crate::hash::crc32;
        // Key B: stored (32767,16384,16384) idx3 -> quat ~(0.70706,0,0,0.70713).
        let key_b: u64 = 32767 | (16384 << 15) | (16384u64 << 30) | (3 << 46);
        let identity: u64 = 16384 | (16384 << 15) | (16384u64 << 30) | (3 << 46);
        let payload = caf_track_payload(
            crc32(b"Bip01"),
            5,
            1,
            &[identity, key_b],
            &[0, 10],
            &[[0.0, 0.0, 0.0], [0.1, 0.0, 0.0]],
            true,
        );
        let bytes = synthetic(&[0xCCCC_000D], &[&payload]);
        let cgf = parse_cgf(&bytes).unwrap();
        let tracks = cgf.caf_tracks(&bytes).unwrap();
        let tr = &tracks[0];
        // Endpoints clamp to the keyed quaternions.
        let q0 = tr.rotation_at(0).unwrap();
        assert!(q0[0].abs() < 1e-6 && (q0[3] - 1.0).abs() < 1e-6, "{q0:?}");
        let q1 = tr.rotation_at(10).unwrap();
        assert!((q1[0] - 0.70706).abs() < 1e-3 && (q1[3] - 0.70713).abs() < 1e-3, "{q1:?}");
        assert_eq!(tr.rotation_at(999), Some(q1));
        // Midpoint: half-way slerp toward the 90-degree x-rotation.
        let mid = tr.rotation_at(5).unwrap();
        assert!((mid[0] - 0.38268).abs() < 1e-3, "{mid:?}");
        assert!((mid[3] - 0.92388).abs() < 1e-3, "{mid:?}");
        let norm: f32 = mid.iter().map(|v| v * v).sum::<f32>().sqrt();
        assert!((norm - 1.0).abs() < 1e-5, "{norm}");
        // Translation lerp midpoint.
        assert_eq!(tr.translation_at(5), Some([0.05, 0.0, 0.0]));
        assert_eq!(tr.translation_at(0), Some([0.0, 0.0, 0.0]));
    }

    #[test]
    fn real_caf_track_sampling_matches_keys() {
        use crate::pak::PakArchive;
        let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../extracted/game/Game/Animations.pak");
        let Ok(pak) = PakArchive::open_file(&base) else {
            eprintln!("skipping real-file differential: {} absent", base.display());
            return;
        };
        let data = pak
            .extract("Animations/human/male/cinematics/mine/ab3/cineMine_ab3_VTOLMarineRepelUpIdle_01.caf")
            .unwrap();
        let cgf = parse_cgf(&data).unwrap();
        let tracks = cgf.caf_tracks(&data).unwrap();
        let first = &tracks[0];
        // Sampling at the first/last keyed ticks reproduces the keys.
        let t0 = first.rotation_times[0];
        let t1 = *first.rotation_times.last().unwrap();
        let q0 = first.rotation_at(t0).expect("type-5 track 0 keys");
        let q1 = first.rotation_at(t1).expect("type-5 track 0 keys");
        assert_eq!(q0, match first.rotations[0] { CafRotationKey::SmallestThree(q) => q, _ => unreachable!() });
        assert_eq!(q1, match first.rotations[first.rotations.len() - 1] { CafRotationKey::SmallestThree(q) => q, _ => unreachable!() });
        assert_eq!(first.translation_at(t0), first.translations.first().copied());
    }

    #[test]
    fn caf_tracks_join_to_skeleton_by_crc() {
        use crate::hash::crc32;
        use crate::pak::PakArchive;
        // Synthetic join: two bones, tracks for bone1 + unknown bone.
        let bone = |crc_name: &str, parent: i32| SkeletonBone {
            name: Some(crc_name.to_string()),
            record: BoneRecord {
                index: 0,
                parent,
                child_count: 0,
                name_crc32: crc32(crc_name.as_bytes()),
                name_field: [0; 32],
                sequential_id: -1,
                tag: -1,
                limits: [0.0; 6],
                reserved_words: [0; 3],
                scale: [1.0; 3],
                fractions: [0.0; 3],
                matrix_or_marker: [0.0; 9],
            },
        };
        let track = |crc_name: &str| CafTrack {
            name_crc32: crc32(crc_name.as_bytes()),
            rotations: vec![],
            rotation_times: vec![],
            translations: vec![],
            translation_times: vec![],
        };
        let skel = vec![bone("Root", -1), bone("Child", 0)];
        let tracks = vec![track("Child"), track("Missing"), track("Root")];
        assert_eq!(
            caf_track_bone_indices(&skel, &tracks),
            vec![Some(1), None, Some(0)]
        );
        // Real: smallest CAF track 0 (Bip01) joins Harry CHR bone 0.
        let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../extracted/game/Game");
        let Ok(pak) = PakArchive::open_file(base.join("Animations.pak")) else {
            eprintln!("skipping real-file differential: Animations.pak absent");
            return;
        };
        let caf = pak
            .extract("Animations/human/male/cinematics/mine/ab3/cineMine_ab3_VTOLMarineRepelUpIdle_01.caf")
            .unwrap();
        let caf_cgf = parse_cgf(&caf).unwrap();
        let tracks = caf_cgf.caf_tracks(&caf).unwrap();
        let Ok(pak2) = PakArchive::open_file(base.join("Objects.pak")) else {
            eprintln!("skipping real-file differential: Objects.pak absent");
            return;
        };
        let chr = pak2
            .extract("Objects/Characters/Heads/Story/Harry_Cortez/Harry_Cortez.chr")
            .unwrap();
        let chr_cgf = parse_cgf(&chr).unwrap();
        let skel = chr_cgf.skeleton_chr(&chr).unwrap().unwrap();
        let joined = caf_track_bone_indices(&skel, &tracks);
        assert_eq!(joined.len(), tracks.len());
        assert_eq!(joined[0], Some(0));
    }

    #[test]
    fn synthetic_skinned_positions_math() {
        let ident = [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0];
        let shift_x = [1.0, 0.0, 0.0, 10.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0];
        let shift_y = [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 10.0, 0.0, 0.0, 1.0, 0.0];
        let positions = [[1.0, 2.0, 3.0], [1.0, 2.0, 3.0]];
        let weights = vec![
            SkinWeights { palette: [0, 0, 0, 0], weights: [255, 0, 0, 0] },
            SkinWeights { palette: [0, 1, 0, 0], weights: [128, 127, 0, 0] },
        ];
        let globals = vec![Some(shift_x), Some(shift_y)];
        let rests = vec![Some(ident), Some(ident)];
        let out = skinned_positions(&positions, &weights, &[0, 1], &globals, &rests);
        assert_eq!(out[0], [11.0, 2.0, 3.0]);
        let expect_x = 1.0 + 128.0 / 255.0 * 10.0;
        let expect_y = 2.0 + 127.0 / 255.0 * 10.0;
        assert!((out[1][0] - expect_x).abs() < 1e-5 && (out[1][1] - expect_y).abs() < 1e-5, "{:?}", out[1]);
        // Identity pose (globals == rests) leaves positions unchanged.
        let globals_id = vec![Some(ident), Some(ident)];
        let out_id = skinned_positions(&positions, &weights, &[0, 1], &globals_id, &rests);
        assert_eq!(out_id, positions);
    }

    #[test]
    fn real_skin_weights_and_identity_pose() {
        use crate::pak::PakArchive;
        let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../extracted/game/Game/Objects.pak");
        let Ok(pak) = PakArchive::open_file(&base) else {
            eprintln!("skipping real-file differential: {} absent", base.display());
            return;
        };
        let data = pak
            .extract("Objects/Characters/Heads/Story/Harry_Cortez/Harry_Cortez.chr")
            .unwrap();
        let cgf = parse_cgf(&data).unwrap();
        let weights = cgf.skin_weights(&data).unwrap().expect("stream 9");
        assert_eq!(weights.len(), 2359);
        assert!(weights.iter().all(|w| w.weights.iter().sum::<u8>() == 255));
        assert!(weights.iter().all(|w| w.palette.iter().all(|&p| p == 0 || p == 1)));
        // Identity pose: globals == rests (by CRC lookup) -> positions unchanged.
        let positions = cgf.positions(&data).unwrap();
        assert_eq!(positions.len(), 2359);
        let rest = cgf.chr_rest_bones(&data).unwrap().unwrap();
        let skel = cgf.skeleton_chr(&data).unwrap().unwrap();
        let rest_by_bone: Vec<Option<[f32; 12]>> = skel
            .iter()
            .map(|b| rest.iter().find(|r| r.name_crc32 == b.record.name_crc32).map(|r| r.matrix))
            .collect();
        let out = skinned_positions(&positions, &weights, &[0, 1], &rest_by_bone, &rest_by_bone);
        for (a, b) in out.iter().zip(positions.iter()) {
            assert!((a[0] - b[0]).abs() < 1e-4 && (a[1] - b[1]).abs() < 1e-4 && (a[2] - b[2]).abs() < 1e-4, "{a:?} vs {b:?}");
        }
    }

    #[test]
    fn synthetic_rest_local_matrices() {
        use crate::hash::crc32;
        let bone = |name: &str, parent: i32| SkeletonBone {
            name: None,
            record: BoneRecord {
                index: 0,
                parent,
                child_count: 0,
                name_crc32: crc32(name.as_bytes()),
                name_field: [0; 32],
                sequential_id: -1,
                tag: -1,
                limits: [0.0; 6],
                reserved_words: [0; 3],
                scale: [1.0; 3],
                fractions: [0.0; 3],
                matrix_or_marker: [0.0; 9],
            },
        };
        let ident_t = |tx: f32, ty: f32, tz: f32| [1.0, 0.0, 0.0, tx, 0.0, 1.0, 0.0, ty, 0.0, 0.0, 1.0, tz];
        let rotz90_t = |tx: f32, ty: f32, tz: f32| [0.0, -1.0, 0.0, tx, 1.0, 0.0, 0.0, ty, 0.0, 0.0, 1.0, tz];
        let skel = vec![bone("Root", -1), bone("Child", 0), bone("GrandChild", 1)];
        let rest = vec![
            ChrRestBone { name_crc32: crc32(b"Root"), matrix: rotz90_t(10.0, 0.0, 0.0) },
            ChrRestBone { name_crc32: crc32(b"Child"), matrix: ident_t(10.0, 5.0, 0.0) },
            ChrRestBone { name_crc32: crc32(b"GrandChild"), matrix: ident_t(13.0, 5.0, 2.0) },
        ];
        let locals = rest_local_matrices(&skel, &rest);
        assert_eq!(locals[0], Some(rotz90_t(10.0, 0.0, 0.0)));
        // Child local t = Rz90^T * ((10,5,0)-(10,0,0)) = (5,0,0).
        let lt = locals[1].unwrap();
        assert!((lt[3] - 5.0).abs() < 1e-6 && lt[7].abs() < 1e-6 && lt[11].abs() < 1e-6, "{lt:?}");
        // GrandChild local t = inv(Child global) * GC global = (3,0,2).
        let gt = locals[2].unwrap();
        assert!((gt[3] - 3.0).abs() < 1e-6 && gt[7].abs() < 1e-6 && (gt[11] - 2.0).abs() < 1e-6, "{gt:?}");
        // Missing rest entry -> None.
        let skel2 = vec![bone("Orphan", -1)];
        assert_eq!(rest_local_matrices(&skel2, &rest), vec![None]);
    }

    #[test]
    fn real_chr_rest_matrices_match_oracle() {
        use crate::pak::PakArchive;
        let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../extracted/game/Game/Objects.pak");
        let Ok(pak) = PakArchive::open_file(&base) else {
            eprintln!("skipping real-file differential: {} absent", base.display());
            return;
        };
        let data = pak
            .extract("Objects/Characters/Heads/Story/Harry_Cortez/Harry_Cortez.chr")
            .unwrap();
        let cgf = parse_cgf(&data).unwrap();
        let rest = cgf.chr_rest_bones(&data).unwrap().unwrap();
        assert_eq!(rest.len(), 57);
        // Root rest translation (tx, ty, tz) at matrix indices 3, 7, 11.
        let root = &rest[0];
        assert!((root.matrix[3] - (-0.03824)).abs() < 1e-4, "{:?}", root.matrix);
        assert!((root.matrix[11] - 0.984266).abs() < 1e-4, "{:?}", root.matrix);
        // Spine rest height.
        let skel = cgf.skeleton_chr(&data).unwrap().unwrap();
        let spine_idx = skel.iter().position(|b| b.name.as_deref() == Some("Bip01 Spine")).unwrap();
        let spine_crc = skel[spine_idx].record.name_crc32;
        let spine_rest = rest.iter().find(|r| r.name_crc32 == spine_crc).unwrap();
        assert!((spine_rest.matrix[11] - 1.086239).abs() < 1e-4, "{:?}", spine_rest.matrix);
        // Local rest for Pelvis (bone 1): t ≈ (0.0382, -0.0382, 0).
        let locals = rest_local_matrices(&skel, &rest);
        assert_eq!(locals.len(), 57);
        assert!(locals.iter().all(|l| l.is_some()));
        let pelvis_t = locals[1].unwrap();
        assert!((pelvis_t[3] - 0.0382).abs() < 1e-3, "{pelvis_t:?}");
        assert!((pelvis_t[7] - (-0.0382)).abs() < 1e-3, "{pelvis_t:?}");
        assert!(pelvis_t[11].abs() < 1e-3, "{pelvis_t:?}");
        // Root local equals its global rest matrix.
        assert_eq!(locals[0], Some(root.matrix));
    }

    #[test]
    fn synthetic_fk_pose_evaluates() {
        use crate::hash::crc32;
        let bone = |name: &str, parent: i32| SkeletonBone {
            name: Some(name.to_string()),
            record: BoneRecord {
                index: 0,
                parent,
                child_count: 0,
                name_crc32: crc32(name.as_bytes()),
                name_field: [0; 32],
                sequential_id: -1,
                tag: -1,
                limits: [0.0; 6],
                reserved_words: [0; 3],
                scale: [1.0; 3],
                fractions: [0.0; 3],
                matrix_or_marker: [0.0; 9],
            },
        };
        let ident_t = |tx: f32, ty: f32, tz: f32| [1.0, 0.0, 0.0, tx, 0.0, 1.0, 0.0, ty, 0.0, 0.0, 1.0, tz];
        let rotz90_t = |tx: f32, ty: f32, tz: f32| [0.0, -1.0, 0.0, tx, 1.0, 0.0, 0.0, ty, 0.0, 0.0, 1.0, tz];
        let skel = vec![bone("Root", -1), bone("Child", 0)];
        let rest = vec![
            ChrRestBone { name_crc32: crc32(b"Root"), matrix: rotz90_t(10.0, 0.0, 0.0) },
            ChrRestBone { name_crc32: crc32(b"Child"), matrix: ident_t(15.0, 0.0, 0.0) },
        ];
        let locals = rest_local_matrices(&skel, &rest);
        // No tracks: FK round-trips to the child's rest global (15,0,0).
        let globals = evaluate_pose(&skel, &locals, &[], 0);
        let ct = globals[1].unwrap();
        assert!((ct[3] - 15.0).abs() < 1e-6 && ct[7].abs() < 1e-6, "{ct:?}");
        // Track overrides child local translation to (0,7,0):
        // global = (10,0,0) + Rz90*(0,7,0) = (3,0,0).
        let track = CafTrack {
            name_crc32: crc32(b"Child"),
            rotations: vec![CafRotationKey::SmallestThree([0.0, 0.0, 0.0, 1.0])],
            rotation_times: vec![0],
            translations: vec![[0.0, 7.0, 0.0]],
            translation_times: vec![0],
        };
        let globals = evaluate_pose(&skel, &locals, &[track], 0);
        let ct = globals[1].unwrap();
        assert!((ct[3] - 3.0).abs() < 1e-6 && ct[7].abs() < 1e-6, "{ct:?}");
        // Root keeps rest global (no track for it).
        assert_eq!(globals[0], Some(rotz90_t(10.0, 0.0, 0.0)));
    }

    #[test]
    fn anim_oracle_fixture_matches() {
        // Independent differential: tools/anim_oracle.py
        // reimplements slerp/lerp/FK/old-CAF sampling in float64
        // from first principles. Regenerate with
        // `python3 tools/anim_oracle.py`.
        use crate::hash::crc32;
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../analysis/fixtures/anim_oracle.txt");
        let text = std::fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("anim fixture {}: {e}", path.display()));
        let fv = |t: &[&str]| -> Vec<f32> { t.iter().map(|x| x.parse().unwrap()).collect() };
        let close4 = |a: &[f32; 4], b: &[f32; 4], tol: f32, ctx: &str| {
            for i in 0..4 {
                assert!((a[i] - b[i]).abs() <= tol, "{ctx} component {i}: {} vs {}", a[i], b[i]);
            }
        };
        let close3 = |a: &[f32; 3], b: &[f32; 3], tol: f32, ctx: &str| {
            for i in 0..3 {
                assert!((a[i] - b[i]).abs() <= tol, "{ctx} component {i}: {} vs {}", a[i], b[i]);
            }
        };
        let close12 = |a: &[f32; 12], b: &[f32; 12], ctx: &str| {
            for i in 0..12 {
                assert!((a[i] - b[i]).abs() <= 5e-6, "{ctx} component {i}: {} vs {}", a[i], b[i]);
            }
        };
        let mk_track = |rots: Vec<[f32; 4]>, rtimes: Vec<u32>, trans: Vec<[f32; 3]>, ttimes: Vec<u32>| CafTrack {
            name_crc32: 0,
            rotations: rots.into_iter().map(CafRotationKey::SmallestThree).collect(),
            rotation_times: rtimes,
            translations: trans,
            translation_times: ttimes,
        };
        // FK block state.
        struct Fk {
            name: String,
            old: bool,
            tick: u32,
            names: Vec<String>,
            parents: Vec<i32>,
            rests: Vec<[f32; 12]>,
            has_rest: Vec<bool>,
            tracks: Vec<CafTrack>,
            otracks: Vec<OldCafTrack>,
            samples: Vec<(usize, Option<[f32; 4]>, Option<[f32; 3]>)>,
            exp_local: Vec<Option<[f32; 12]>>,
            exp_global: Vec<Option<[f32; 12]>>,
            ee: Option<(usize, [f32; 4])>,
        }
        let mut fk: Option<Fk> = None;
        let mut checked = 0usize;
        for line in text.lines() {
            let t: Vec<&str> = line.split_whitespace().collect();
            if t.is_empty() || t[0].starts_with('#') {
                continue;
            }
            match t[0] {
                "slerp" => {
                    let tick: u32 = t[2].parse().unwrap();
                    let qa = fv(&t[3..7]);
                    let qb = fv(&t[7..11]);
                    let want = fv(&t[11..15]);
                    let tr = mk_track(
                        vec![[qa[0], qa[1], qa[2], qa[3]], [qb[0], qb[1], qb[2], qb[3]]],
                        vec![16, 32],
                        vec![],
                        vec![],
                    );
                    let got = tr.rotation_at(tick).unwrap();
                    close4(&got, &[want[0], want[1], want[2], want[3]], 2e-6, t[1]);
                    checked += 1;
                }
                "rot3" => {
                    let tick: u32 = t[2].parse().unwrap();
                    let mut qs = Vec::new();
                    for s in 0..3 {
                        let v = fv(&t[3 + s * 4..7 + s * 4]);
                        qs.push([v[0], v[1], v[2], v[3]]);
                    }
                    let want = fv(&t[15..19]);
                    let tr = mk_track(qs, vec![16, 32, 48], vec![], vec![]);
                    close4(&tr.rotation_at(tick).unwrap(), &[want[0], want[1], want[2], want[3]], 2e-6, t[1]);
                    checked += 1;
                }
                "trans" => {
                    let tick: u32 = t[2].parse().unwrap();
                    let a = fv(&t[3..6]);
                    let b = fv(&t[6..9]);
                    let want = fv(&t[9..12]);
                    let tr = mk_track(vec![], vec![], vec![[a[0], a[1], a[2]], [b[0], b[1], b[2]]], vec![16, 32]);
                    close3(&tr.translation_at(tick).unwrap(), &[want[0], want[1], want[2]], 2e-6, t[1]);
                    checked += 1;
                }
                "trans3" => {
                    let tick: u32 = t[2].parse().unwrap();
                    let mut vs = Vec::new();
                    for s in 0..3 {
                        let v = fv(&t[3 + s * 3..6 + s * 3]);
                        vs.push([v[0], v[1], v[2]]);
                    }
                    let want = fv(&t[12..15]);
                    let tr = mk_track(vec![], vec![], vs, vec![16, 32, 48]);
                    close3(&tr.translation_at(tick).unwrap(), &[want[0], want[1], want[2]], 2e-6, t[1]);
                    checked += 1;
                }
                "rotnone" => {
                    let tr = match t[2] {
                        "raw8" => CafTrack {
                            name_crc32: 0,
                            rotations: vec![CafRotationKey::Raw8([0; 8])],
                            rotation_times: vec![16],
                            translations: vec![],
                            translation_times: vec![],
                        },
                        "empty" => mk_track(vec![], vec![], vec![], vec![]),
                        "mismatch" => CafTrack {
                            name_crc32: 0,
                            rotations: vec![CafRotationKey::SmallestThree([0.0, 0.0, 0.0, 1.0])],
                            rotation_times: vec![16, 32],
                            translations: vec![],
                            translation_times: vec![],
                        },
                        other => panic!("rotnone kind {other}"),
                    };
                    assert!(tr.rotation_at(24).is_none(), "rotnone {}", t[2]);
                    checked += 1;
                }
                "transnone" => {
                    let tr = match t[2] {
                        "empty" => mk_track(vec![], vec![], vec![], vec![]),
                        "mismatch" => mk_track(vec![], vec![], vec![[0.0; 3]], vec![16, 32]),
                        other => panic!("transnone kind {other}"),
                    };
                    assert!(tr.translation_at(24).is_none(), "transnone {}", t[2]);
                    checked += 1;
                }
                "oldcaf" => {
                    let tick: u32 = t[2].parse().unwrap();
                    let v = fv(&t[3..]);
                    let key = |i: usize| OldCafKey {
                        time_ticks: [160, 320][i],
                        position: [v[i * 6], v[i * 6 + 1], v[i * 6 + 2]],
                        rotation_euler: [v[i * 6 + 3], v[i * 6 + 4], v[i * 6 + 5]],
                    };
                    let track = OldCafTrack {
                        bone_name_crc32: 0,
                        bone_index: None,
                        bone_name: Some("B".to_string()),
                        keys: vec![key(0), key(1)],
                    };
                    let (p, e) = track.sample_at(tick).unwrap();
                    close3(&p, &[v[12], v[13], v[14]], 1e-3, t[1]);
                    close3(&e, &[v[15], v[16], v[17]], 2e-6, t[1]);
                    checked += 1;
                }
                "fkbegin" => {
                    fk = Some(Fk {
                        name: t[1].to_string(),
                        old: t[2] == "old",
                        tick: t[3].parse().unwrap(),
                        names: Vec::new(),
                        parents: Vec::new(),
                        rests: Vec::new(),
                        has_rest: Vec::new(),
                        tracks: Vec::new(),
                        otracks: Vec::new(),
                        samples: Vec::new(),
                        exp_local: Vec::new(),
                        exp_global: Vec::new(),
                        ee: None,
                    });
                }
                "bonename" => {
                    let f = fk.as_mut().unwrap();
                    let idx: usize = t[1].parse().unwrap();
                    if f.names.len() <= idx {
                        f.names.resize(idx + 1, String::new());
                        f.parents.resize(idx + 1, 0);
                        f.rests.resize(idx + 1, [0.0; 12]);
                        f.has_rest.resize(idx + 1, false);
                    }
                    f.names[idx] = t[2].to_string();
                }
                "parent" => {
                    fk.as_mut().unwrap().parents[t[1].parse::<usize>().unwrap()] =
                        t[2].parse().unwrap();
                }
                "rest" => {
                    let f = fk.as_mut().unwrap();
                    let idx: usize = t[1].parse().unwrap();
                    if t[2] == "none" {
                        f.has_rest[idx] = false;
                    } else {
                        let v = fv(&t[2..14]);
                        f.rests[idx] = v.try_into().unwrap();
                        f.has_rest[idx] = true;
                    }
                }
                "trackrot" => {
                    let f = fk.as_mut().unwrap();
                    let idx: usize = t[1].parse().unwrap();
                    let n: usize = t[2].parse().unwrap();
                    let times: Vec<u32> = t[3..3 + n].iter().map(|x| x.parse().unwrap()).collect();
                    let mut qs = Vec::new();
                    for s in 0..n {
                        let v = fv(&t[3 + n + s * 4..7 + n + s * 4]);
                        qs.push(CafRotationKey::SmallestThree([v[0], v[1], v[2], v[3]]));
                    }
                    if f.tracks.len() <= idx {
                        f.tracks.resize_with(idx + 1, || CafTrack {
                            name_crc32: 0,
                            rotations: Vec::new(),
                            rotation_times: Vec::new(),
                            translations: Vec::new(),
                            translation_times: Vec::new(),
                        });
                    }
                    f.tracks[idx].rotations = qs;
                    f.tracks[idx].rotation_times = times;
                    f.tracks[idx].name_crc32 = crc32(f.names[idx].as_bytes());
                }
                "tracktrans" => {
                    let f = fk.as_mut().unwrap();
                    let idx: usize = t[1].parse().unwrap();
                    let n: usize = t[2].parse().unwrap();
                    let times: Vec<u32> = t[3..3 + n].iter().map(|x| x.parse().unwrap()).collect();
                    let mut vs = Vec::new();
                    for s in 0..n {
                        let v = fv(&t[3 + n + s * 3..6 + n + s * 3]);
                        vs.push([v[0], v[1], v[2]]);
                    }
                    if f.tracks.len() <= idx {
                        f.tracks.resize_with(idx + 1, || CafTrack {
                            name_crc32: 0,
                            rotations: Vec::new(),
                            rotation_times: Vec::new(),
                            translations: Vec::new(),
                            translation_times: Vec::new(),
                        });
                    }
                    f.tracks[idx].translations = vs;
                    f.tracks[idx].translation_times = times;
                    f.tracks[idx].name_crc32 = crc32(f.names[idx].as_bytes());
                }
                "tracksample" => {
                    // tracksample <i> <hasrot> <q:4> <hastrans> <t:3>
                    let f = fk.as_mut().unwrap();
                    let idx: usize = t[1].parse().unwrap();
                    let hasrot = t[2] == "1";
                    let qv = fv(&t[3..7]);
                    let hastrans = t[7] == "1";
                    let tv = fv(&t[8..11]);
                    f.samples.push((
                        idx,
                        hasrot.then_some([qv[0], qv[1], qv[2], qv[3]]),
                        hastrans.then_some([tv[0], tv[1], tv[2]]),
                    ));
                }
                "otrack" => {
                    // otrack <i> <nk> <times:nk> <pos:3*nk> <eul:3*nk>
                    // (positions grouped, then eulers grouped).
                    let f = fk.as_mut().unwrap();
                    let idx: usize = t[1].parse().unwrap();
                    let nk: usize = t[2].parse().unwrap();
                    let v = fv(&t[3..]);
                    let key = |k: usize| OldCafKey {
                        time_ticks: v[k] as u32,
                        position: [v[nk + k * 3], v[nk + k * 3 + 1], v[nk + k * 3 + 2]],
                        rotation_euler: [
                            v[nk + 3 * nk + k * 3],
                            v[nk + 3 * nk + k * 3 + 1],
                            v[nk + 3 * nk + k * 3 + 2],
                        ],
                    };
                    if f.otracks.len() <= idx {
                        f.otracks.resize_with(idx + 1, || OldCafTrack {
                            bone_name_crc32: 0,
                            bone_index: None,
                            bone_name: None,
                            keys: Vec::new(),
                        });
                    }
                    f.otracks[idx].keys = (0..nk).map(key).collect();
                    f.otracks[idx].bone_name = Some(f.names[idx].clone());
                }
                "expectlocal" | "expectglobal" => {
                    let f = fk.as_mut().unwrap();
                    let idx: usize = t[1].parse().unwrap();
                    let want = if t[2] == "none" {
                        None
                    } else {
                        let v = fv(&t[2..14]);
                        Some(v.try_into().unwrap())
                    };
                    let slot = if t[0] == "expectlocal" {
                        &mut f.exp_local
                    } else {
                        &mut f.exp_global
                    };
                    if slot.len() <= idx {
                        slot.resize(idx + 1, None);
                    }
                    slot[idx] = want;
                }
                "eequat" => {
                    let f = fk.as_mut().unwrap();
                    let idx: usize = t[1].parse().unwrap();
                    let v = fv(&t[2..6]);
                    f.ee = Some((idx, [v[0], v[1], v[2], v[3]]));
                }
                "fkend" => {
                    let f = fk.take().unwrap();
                    let skel: Vec<SkeletonBone> = f
                        .names
                        .iter()
                        .enumerate()
                        .map(|(i, name)| SkeletonBone {
                            name: Some(name.clone()),
                            record: BoneRecord {
                                index: i as u32,
                                parent: f.parents[i],
                                child_count: 0,
                                name_crc32: crc32(name.as_bytes()),
                                name_field: [0; 32],
                                sequential_id: -1,
                                tag: -1,
                                limits: [0.0; 6],
                                reserved_words: [0; 3],
                                scale: [1.0; 3],
                                fractions: [0.0; 3],
                                matrix_or_marker: [0.0; 9],
                            },
                        })
                        .collect();
                    let rest: Vec<ChrRestBone> = f
                        .rests
                        .iter()
                        .enumerate()
                        .filter(|(i, _)| f.has_rest[*i])
                        .map(|(i, m)| ChrRestBone { name_crc32: crc32(f.names[i].as_bytes()), matrix: *m })
                        .collect();
                    let rest_locals = rest_local_matrices(&skel, &rest);
                    // For old blocks the fixture `rest` lines are
                    // already locals; expectlocal is the effective
                    // local AFTER track replacement, which only
                    // evaluate_pose_old_caf computes internally.
                    // Verify it by recomputing globals from the
                    // expected locals through the same FK chain
                    // (parent composition is affine_mul, exercised
                    // end-to-end via expectglobal too).
                    let locals = if f.old {
                        f.rests
                            .iter()
                            .enumerate()
                            .map(|(i, m)| f.has_rest[i].then_some(*m))
                            .collect::<Vec<_>>()
                    } else {
                        rest_locals
                    };
                    let globals = if f.old {
                        evaluate_pose_old_caf(&skel, &locals, &f.otracks, f.tick, &OldCafPoseParams::DEFAULT)
                    } else {
                        evaluate_pose(&skel, &locals, &f.tracks, f.tick)
                    };
                    // tracksample checks (new-kind only).
                    for (idx, eq, et) in &f.samples {
                        let tr = &f.tracks[*idx];
                        if let Some(eq) = eq {
                            close4(&tr.rotation_at(f.tick).unwrap(), eq, 2e-6, "tracksample rot");
                        }
                        if let Some(et) = et {
                            close3(&tr.translation_at(f.tick).unwrap(), et, 2e-6, "tracksample trans");
                        }
                        checked += 1;
                    }
                    // expectlocal: new-kind compares against
                    // rest_local_matrices output directly.
                    if !f.old {
                        for (i, want) in f.exp_local.iter().enumerate() {
                            match (want, locals.get(i).copied().flatten()) {
                                (None, None) => {}
                                (Some(w), Some(g)) => close12(&g, w, "expectlocal"),
                                (w, g) => panic!("expectlocal[{i}] want {w:?} got {g:?}"),
                            }
                            checked += 1;
                        }
                    }
                    if f.old {
                        // Old-kind expectlocal = effective local
                        // after track replacement (internal to
                        // evaluate_pose_old_caf). Globals compose
                        // locals rigidly, so composing the EXPECTED
                        // locals through the parent chain must
                        // reproduce expectglobal; combined with the
                        // actual-globals check below this pins the
                        // effective locals (root local == global).
                        let mut composed: Vec<Option<[f32; 12]>> = vec![None; f.parents.len()];
                        for i in 0..f.parents.len() {
                            let Some(local) = f.exp_local.get(i).copied().flatten() else {
                                continue;
                            };
                            let p = f.parents[i];
                            composed[i] = if p < 0 {
                                Some(local)
                            } else {
                                composed[p as usize].map(|pg| affine_mul(pg, local))
                            };
                        }
                        for (i, want) in f.exp_global.iter().enumerate() {
                            match (want, composed.get(i).copied().flatten()) {
                                (None, None) => {}
                                (Some(w), Some(g)) => close12(&g, w, "expectlocal-composed"),
                                (w, g) => panic!("expectlocal-composed[{i}] want {w:?} got {g:?}"),
                            }
                            checked += 1;
                        }
                    }
                    for (i, want) in f.exp_global.iter().enumerate() {
                        match (want, globals.get(i).copied().flatten()) {
                            (None, None) => {}
                            (Some(w), Some(g)) => {
                                let ctx = format!("expectglobal {}#{i}", f.name);
                                close12(&g, w, &ctx);
                            }
                            (w, g) => panic!("expectglobal[{}#{i}] want {w:?} got {g:?}", f.name),
                        }
                        checked += 1;
                    }
                    // eequat: matrix->quat of the expected global
                    // rotation (standard largest-diagonal branch,
                    // w>=0 canonicalisation as in the oracle).
                    if let Some((idx, want)) = f.ee {
                        let m = globals[idx].unwrap();
                        let m00 = m[0];
                        let m11 = m[5];
                        let m22 = m[10];
                        let tr = m00 + m11 + m22;
                        let mut q = if tr > 0.0 {
                            let s = (tr + 1.0).sqrt() * 2.0;
                            [(m[9] - m[6]) / s, (m[2] - m[8]) / s, (m[4] - m[1]) / s, 0.25 * s]
                        } else if m00 > m11 && m00 > m22 {
                            let s = (1.0 + m00 - m11 - m22).sqrt() * 2.0;
                            [0.25 * s, (m[1] + m[4]) / s, (m[2] + m[8]) / s, (m[9] - m[6]) / s]
                        } else if m11 > m22 {
                            let s = (1.0 + m11 - m00 - m22).sqrt() * 2.0;
                            [(m[1] + m[4]) / s, 0.25 * s, (m[6] + m[9]) / s, (m[2] - m[8]) / s]
                        } else {
                            let s = (1.0 + m22 - m00 - m11).sqrt() * 2.0;
                            [(m[2] + m[8]) / s, (m[6] + m[9]) / s, 0.25 * s, (m[4] - m[1]) / s]
                        };
                        let n = (q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3]).sqrt();
                        for c in q.iter_mut() {
                            *c /= n;
                        }
                        if q[3] < 0.0 {
                            for c in q.iter_mut() {
                                *c = -*c;
                            }
                        }
                        close4(&q, &want, 2e-6, "eequat");
                        checked += 1;
                    }
                }
                _ => {}
            }
        }
        assert!(checked > 50, "oracle records checked: {checked}");
    }

    #[test]
    fn real_pose_evaluates_at_first_tick() {
        use crate::pak::PakArchive;
        let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../extracted/game/Game");
        let Ok(pak) = PakArchive::open_file(base.join("Objects.pak")) else {
            eprintln!("skipping real-file differential: Objects.pak absent");
            return;
        };
        let chr = pak
            .extract("Objects/Characters/Heads/Story/Harry_Cortez/Harry_Cortez.chr")
            .unwrap();
        let chr_cgf = parse_cgf(&chr).unwrap();
        let skel = chr_cgf.skeleton_chr(&chr).unwrap().unwrap();
        let rest = chr_cgf.chr_rest_bones(&chr).unwrap().unwrap();
        let locals = rest_local_matrices(&skel, &rest);
        let Ok(pak2) = PakArchive::open_file(base.join("Animations.pak")) else {
            eprintln!("skipping real-file differential: Animations.pak absent");
            return;
        };
        let caf = pak2
            .extract("Animations/human/female/cinematics/fleet/ab1/cineFleet_ab1_FlightDeckHelenaIdle_01.caf")
            .unwrap();
        let caf_cgf = parse_cgf(&caf).unwrap();
        let tracks = caf_cgf.caf_tracks(&caf).unwrap();
        let globals = evaluate_pose(&skel, &locals, &tracks, 26);
        assert_eq!(globals.len(), skel.len());
        assert!(globals.iter().all(|g| g.is_some_and(|m| m.iter().all(|v| v.is_finite()))));
        // Root track translation at tick 26 is (0,0,0): root global t = track t.
        let root_t = tracks[0].translation_at(26).unwrap();
        assert_eq!(root_t, [0.0, 0.0, 0.0]);
        let g0 = globals[0].unwrap();
        assert!((g0[3] - root_t[0]).abs() < 1e-6 && (g0[7] - root_t[1]).abs() < 1e-6 && (g0[11] - root_t[2]).abs() < 1e-6, "{g0:?}");
    }

    #[test]
    fn synthetic_old_caf_roundtrip() {
        use crate::hash::crc32;
        // Build a minimal old-generation CAF: header + track chunk
        // (2 keys for bone "root") + bone-names chunk + directory.
        let mut b: Vec<u8> = Vec::new();
        let w = |b: &mut Vec<u8>, v: u32| b.extend_from_slice(&v.to_le_bytes());
        let f = |b: &mut Vec<u8>, v: f32| b.extend_from_slice(&v.to_le_bytes());
        // Track payload at offset 20.
        w(&mut b, 0x5479_7243); w(&mut b, 0x6b65); w(&mut b, 0xffff_0001); w(&mut b, 0x744);
        w(&mut b, 0); // dir offset patched below
        let track_off = b.len();
        w(&mut b, 2); // key count
        w(&mut b, crc32(b"root"));
        w(&mut b, 160); f(&mut b, 1.0); f(&mut b, 2.0); f(&mut b, 3.0); f(&mut b, 0.1); f(&mut b, 0.2); f(&mut b, 0.3);
        w(&mut b, 320); f(&mut b, 3.0); f(&mut b, 4.0); f(&mut b, 5.0); f(&mut b, 0.3); f(&mut b, 0.2); f(&mut b, 0.1);
        let names_off = b.len();
        w(&mut b, 1); b.extend_from_slice(b"root\0");
        let dir_off = b.len();
        // Directory: names entry first, then track entry (rotated fields).
        w(&mut b, 5); w(&mut b, OLD_CAF_BONE_NAMES); w(&mut b, 0x745); w(&mut b, names_off as u32);
        w(&mut b, 0); w(&mut b, OLD_CAF_TRACK); w(&mut b, 0x827); w(&mut b, track_off as u32);
        b[16..20].copy_from_slice(&(dir_off as u32).to_le_bytes());
        let caf = parse_old_caf(&b).unwrap();
        assert_eq!(caf.bone_names, ["root"]);
        assert_eq!(caf.tracks.len(), 1);
        let t = &caf.tracks[0];
        assert_eq!(t.bone_name.as_deref(), Some("root"));
        assert_eq!(t.bone_index, Some(0));
        assert_eq!(t.keys.len(), 2);
        assert_eq!(t.keys[0].time_ticks, 160);
        assert_eq!(t.keys[0].position, [1.0, 2.0, 3.0]);
        assert_eq!(t.keys[1].rotation_euler, [0.3, 0.2, 0.1]);
        let (pos, rot) = t.sample_at(240).unwrap();
        assert_eq!(pos, [2.0, 3.0, 4.0]);
        assert!((rot[0] - 0.2).abs() < 1e-6);
        assert_eq!(t.sample_at(0).unwrap().0, [1.0, 2.0, 3.0]);
        assert_eq!(t.sample_at(9999).unwrap().0, [3.0, 4.0, 5.0]);
        assert!(t.keys[0].seconds() > 0.033 && t.keys[0].seconds() < 0.034);
        // Truncated / bad-magic rejection.
        assert!(parse_old_caf(&b[..10]).is_err());
        let mut bad = b.clone();
        bad[8] = 0xff;
        assert!(parse_old_caf(&bad).is_err());
    }

    #[test]
    fn real_old_caf_fleet_and_chicken() {
        use crate::pak::PakArchive;
        let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../extracted/game/Game");
        let Ok(pak) = PakArchive::open_file(&base.join("Objects.pak")) else {
            eprintln!("skipping real-file differential: Objects.pak absent");
            return;
        };
        // Fleet walk: every .caf parses with exact track lengths.
        let names: Vec<String> = pak
            .entries()
            .iter()
            .filter(|e| e.name.to_lowercase().ends_with(".caf"))
            .map(|e| e.name.clone())
            .collect();
        assert_eq!(names.len(), 71);
        let mut total_tracks = 0usize;
        let mut joined = 0usize;
        for n in &names {
            let data = pak.extract(n).unwrap();
            let caf = parse_old_caf(&data).unwrap();
            total_tracks += caf.tracks.len();
            joined += caf.tracks.iter().filter(|t| t.bone_name.is_some()).count();
            assert!(caf
                .tracks
                .iter()
                .all(|t| t.keys.iter().all(|k| k.time_ticks % 160 == 0
                    && k.position.iter().all(|v| v.is_finite())
                    && k.rotation_euler.iter().all(|v| v.abs() <= std::f32::consts::PI))));
        }
        assert_eq!(total_tracks, 1552);
        // 1546/1552 track CRCs join to the names list; the 6 outliers
        // (crab phys bones, mp_flags) match no listed name (oracle-verified).
        assert_eq!(joined, 1546);
        // Chicken spot values from the oracle walk.
        let data = pak
            .extract("Objects/Characters/animals/Birds/chicken/chicken_idle_01.caf")
            .unwrap();
        let caf = parse_old_caf(&data).unwrap();
        assert_eq!(caf.bone_names.len(), 23);
        assert_eq!(caf.bone_names[0], "root");
        assert_eq!(caf.tracks.len(), 23);
        let root = &caf.tracks[0];
        assert_eq!(root.bone_name.as_deref(), Some("root"));
        assert_eq!(root.keys.len(), 154);
        assert_eq!(root.keys[0].time_ticks, 160);
        assert_eq!(root.keys[1].time_ticks, 320);
        let p = root.keys[0].position;
        assert!((p[0] + 1.7636).abs() < 1e-3 && (p[1] + 8.9985).abs() < 1e-3 && (p[2] - 40.1559).abs() < 1e-3, "{p:?}");
    }

    #[test]
    fn synthetic_unified_skin_join() {
        // ACDC0005: 32B zero header + 2 records (64B each);
        // ACDC0006: split map [1, 0, 1].
        let mut skin: Vec<u8> = vec![0u8; 32];
        let rec = |skin: &mut Vec<u8>, pos: [f32; 3], bones: [u16; 4], w: [f32; 4]| {
            let mut r = vec![0u8; 64];
            for (i, v) in pos.iter().enumerate() {
                r[12 + i * 4..16 + i * 4].copy_from_slice(&v.to_le_bytes());
            }
            for (i, b) in bones.iter().enumerate() {
                r[36 + i * 2..38 + i * 2].copy_from_slice(&b.to_le_bytes());
            }
            for (i, v) in w.iter().enumerate() {
                r[44 + i * 4..48 + i * 4].copy_from_slice(&v.to_le_bytes());
            }
            skin.extend_from_slice(&r);
        };
        rec(&mut skin, [1.0, 2.0, 3.0], [2, 0, 0, 0], [1.0, 0.0, 0.0, 0.0]);
        rec(&mut skin, [4.0, 5.0, 6.0], [5, 7, 0, 0], [0.25, 0.75, 0.0, 0.0]);
        let mut map: Vec<u8> = Vec::new();
        for id in [1u16, 0, 1] {
            map.extend_from_slice(&id.to_le_bytes());
        }
        let bytes = synthetic(&[CHUNK_CHR_UNIFIED_SKIN, CHUNK_CHR_SPLIT_MAP], &[&skin, &map]);
        let cgf = parse_cgf(&bytes).unwrap();
        let u = cgf.unified_skin(&bytes).unwrap().expect("skin chunks");
        assert_eq!(u.unified_positions, [[1.0, 2.0, 3.0], [4.0, 5.0, 6.0]]);
        assert_eq!(u.bones, [[5, 7, 0, 0], [2, 0, 0, 0], [5, 7, 0, 0]]);
        assert_eq!(u.weights[0], [0.25, 0.75, 0.0, 0.0]);
        assert_eq!(u.weights[1], [1.0, 0.0, 0.0, 0.0]);
        // Absent chunks -> None; out-of-range map id -> typed error.
        let empty = synthetic(&[0xCCCC_0013], &[b"\0\0\0\0"]);
        assert!(parse_cgf(&empty).unwrap().unified_skin(&empty).unwrap().is_none());
        let mut bad_map: Vec<u8> = Vec::new();
        bad_map.extend_from_slice(&9u16.to_le_bytes());
        let bad = synthetic(&[CHUNK_CHR_UNIFIED_SKIN, CHUNK_CHR_SPLIT_MAP], &[&skin, &bad_map]);
        assert!(parse_cgf(&bad).unwrap().unified_skin(&bad).is_err());
    }

    #[test]
    fn real_unified_skin_harry_differential() {
        use crate::pak::PakArchive;
        let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../extracted/game/Game");
        let Ok(pak) = PakArchive::open_file(&base.join("Objects.pak")) else {
            eprintln!("skipping real-file differential: Objects.pak absent");
            return;
        };
        // Heads Harry strict-parses (Human/story Harry is rejected by
        // the strict container parser — repeated-header mismatch,
        // Q-CGF-1; its ACDC identities were oracle-verified in Python).
        for (path, nv, nu, nb, dom) in [(
            "Objects/Characters/Heads/Story/Harry_Cortez/Harry_Cortez.chr",
            2359usize, 2033usize, 57u16, 9u16,
        )] {
            let data = pak.extract(path).unwrap();
            let cgf = parse_cgf(&data).unwrap();
            let skin = cgf.unified_skin(&data).unwrap().expect("ACDC5/6 present");
            assert_eq!(skin.bones.len(), nv, "{path}");
            assert_eq!(skin.unified_positions.len(), nu, "{path}");
            assert!(skin.bones.iter().flatten().all(|&b| b < nb), "{path}");
            assert!(skin
                .weights
                .iter()
                .all(|w| (w.iter().sum::<f32>() - 1.0).abs() < 1e-3), "{path}");
            // Every unified position is a stream-0 position (exact f32 bits).
            let positions = cgf.positions(&data).unwrap();
            assert_eq!(positions.len(), nv, "{path}");
            let bits: std::collections::HashSet<[u32; 3]> =
                positions.iter().map(|p| p.map(|v| v.to_bits())).collect();
            assert!(skin
                .unified_positions
                .iter()
                .all(|p| bits.contains(&p.map(|v| v.to_bits()))), "{path}");
            // Dominant-bone mode for Heads is bone 9 (Bip01 Head, ACDC0 order);
            // Human max slot bone must be a valid index (checked above).
            let _ = dom;
            let corners = cgf.chr_corner_ids(&data).unwrap().expect("ACDC4");
            assert_eq!(corners.len() % 3, 0, "{path}");
            assert!(corners.iter().all(|&c| (c as usize) < nu), "{path}");
        }
        // Fleet sweep over strictly-parsing .chr files: joined skin
        // length matches stream-0 count and weights sum to 1.
        let chr_names: Vec<String> = pak
            .entries()
            .iter()
            .filter(|e| e.name.to_lowercase().ends_with(".chr"))
            .map(|e| e.name.clone())
            .collect();
        let mut checked = 0usize;
        for n in &chr_names {
            let data = pak.extract(n).unwrap();
            let Ok(cgf) = parse_cgf(&data) else { continue };
            let Ok(Some(skin)) = cgf.unified_skin(&data) else { continue };
            if skin.bones.is_empty() {
                continue;
            }
            if checked < 60 {
                let positions = cgf.positions(&data).unwrap();
                assert_eq!(skin.bones.len(), positions.len(), "{n}");
            }
            assert!(skin
                .weights
                .iter()
                .all(|w| (w.iter().sum::<f32>() - 1.0).abs() < 1e-3), "{n}");
            checked += 1;
        }
        assert!(checked > 100, "fleet sweep checked only {checked}");
    }

    #[test]
    fn synthetic_unified_skinning_translates_exactly() {
        let ident = [1.0f32, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0];
        let shifted = [1.0f32, 0.0, 0.0, 10.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0];
        let skin = UnifiedSkin {
            unified_positions: vec![[0.0; 3]; 3],
            bones: vec![[0, 0, 0, 0], [1, 0, 0, 0], [0, 1, 0, 0]],
            weights: vec![[1.0, 0.0, 0.0, 0.0], [1.0, 0.0, 0.0, 0.0], [0.5, 0.5, 0.0, 0.0]],
        };
        let positions = [[1.0, 0.0, 0.0], [1.0, 0.0, 0.0], [1.0, 0.0, 0.0]];
        let globals = [Some(ident), Some(shifted), None];
        let rests = [Some(ident), Some(ident), None];
        let out = skinned_positions_unified(&positions, &skin, &globals, &rests);
        assert_eq!(out[0], [1.0, 0.0, 0.0]);
        assert_eq!(out[1], [11.0, 0.0, 0.0]);
        assert_eq!(out[2], [6.0, 0.0, 0.0]);
        // ACDC0->skeleton index mapping by CRC.
        let skel_name = "Bip01 Head";
        let skeleton = vec![
            SkeletonBone {
                name: Some("Pelvis".into()),
                record: BoneRecord {
                    index: 0, parent: -1, child_count: 0,
                    name_crc32: crate::hash::crc32(b"Pelvis"),
                    name_field: [0; 32], sequential_id: -1, tag: -1, limits: [0.0; 6], reserved_words: [0; 3], scale: [1.0; 3], fractions: [0.0; 3], matrix_or_marker: [0.0; 9],
                },
            },
            SkeletonBone {
                name: Some(skel_name.into()),
                record: BoneRecord {
                    index: 1, parent: 0, child_count: 0,
                    name_crc32: crate::hash::crc32(skel_name.as_bytes()),
                    name_field: [0; 32], sequential_id: -1, tag: -1, limits: [0.0; 6], reserved_words: [0; 3], scale: [1.0; 3], fractions: [0.0; 3], matrix_or_marker: [0.0; 9],
                },
            },
        ];
        let map = acdc0_to_skeleton_index(&skeleton, &["Bip01 Head".into(), "Nope".into()]);
        assert_eq!(map, [Some(1), None]);
    }

    #[test]
    fn real_unified_skinning_rest_identity_and_bone9_shift() {
        use crate::pak::PakArchive;
        let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../extracted/game/Game");
        let Ok(pak) = PakArchive::open_file(&base.join("Objects.pak")) else {
            eprintln!("skipping real-file differential: Objects.pak absent");
            return;
        };
        let data = pak
            .extract("Objects/Characters/Heads/Story/Harry_Cortez/Harry_Cortez.chr")
            .unwrap();
        let cgf = parse_cgf(&data).unwrap();
        let skin = cgf.unified_skin(&data).unwrap().expect("ACDC5/6");
        let positions = cgf.positions(&data).unwrap();
        let names = cgf.chr_bone_names(&data).unwrap().expect("names");
        let rest_bones = cgf.chr_rest_bones(&data).unwrap().expect("rest");
        // rests in ACDC0000 order via CRC join on names.
        let rests: Vec<Option<[f32; 12]>> = names
            .iter()
            .map(|n| {
                let crc = crate::hash::crc32(n.as_bytes());
                rest_bones.iter().find(|r| r.name_crc32 == crc).map(|r| r.matrix)
            })
            .collect();
        assert!(rests.iter().all(|r| r.is_some()), "all 57 ACDC0 rests joined");
        // Rest pose: globals == rests -> skinning is the identity.
        let out = skinned_positions_unified(&positions, &skin, &rests, &rests);
        let max_err = out
            .iter()
            .zip(&positions)
            .map(|(a, b)| (0..3).map(|k| (a[k] - b[k]).abs()).fold(0.0f32, f32::max))
            .fold(0.0f32, f32::max);
        assert!(max_err < 1e-4, "rest identity max err {max_err}");
        // Shift bone 9 (Bip01 Head) by +1 x in world translation:
        // rigid bone-9 verts move by exactly (1,0,0).
        let mut posed = rests.clone();
        let m = posed[9].as_mut().expect("bone9 rest");
        m[3] += 1.0;
        let out2 = skinned_positions_unified(&positions, &skin, &posed, &rests);
        let mut checked = 0usize;
        for v in 0..positions.len() {
            let dom = skin.weights[v]
                .iter()
                .enumerate()
                .max_by(|a, b| a.1.partial_cmp(b.1).unwrap())
                .unwrap();
            if skin.bones[v][dom.0] == 9 && *dom.1 > 0.99 {
                let d = [
                    out2[v][0] - positions[v][0],
                    out2[v][1] - positions[v][1],
                    out2[v][2] - positions[v][2],
                ];
                assert!((d[0] - 1.0).abs() < 1e-3 && d[1].abs() < 1e-3 && d[2].abs() < 1e-3, "vert {v} d={d:?}");
                checked += 1;
            }
        }
        assert!(checked > 100, "rigid bone-9 verts checked {checked}");
    }

    #[test]
    fn synthetic_old_caf_pose_translation_and_rotation() {
        let ident = [1.0f32, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0];
        let mk = |name: &str, idx: u32, parent: i32| SkeletonBone {
            name: Some(name.into()),
            record: BoneRecord {
                index: idx, parent, child_count: 0,
                name_crc32: crate::hash::crc32(name.as_bytes()),
                name_field: [0; 32], sequential_id: -1, tag: -1,
                limits: [0.0; 6], reserved_words: [0; 3], scale: [1.0; 3],
                fractions: [0.0; 3], matrix_or_marker: [0.0; 9],
            },
        };
        let skel = vec![mk("root", 0, -1), mk("child", 1, 0)];
        let rests = [Some(ident), Some(ident)];
        // DEFAULT params: component_for_axis [2,0,1], order [1,0,2], absolute.
        // Stored euler (a,b,c) -> axis X uses c, Y uses a, Z uses b;
        // multiply order Y*X*Z. Key: pos cm (100,0,0)->(1,0,0)m, euler (0,0,pi/2)
        // -> only X rotation by pi/2.
        let tracks = vec![OldCafTrack {
            bone_name_crc32: 0,
            bone_index: Some(1),
            bone_name: Some("child".into()),
            keys: vec![OldCafKey {
                time_ticks: 160,
                position: [100.0, 0.0, 0.0],
                rotation_euler: [0.0, 0.0, std::f32::consts::FRAC_PI_2],
            }],
        }];
        let globals = evaluate_pose_old_caf(&skel, &rests, &tracks, 160, &OldCafPoseParams::DEFAULT);
        let child = globals[1].expect("child global");
        assert!((child[3] - 1.0).abs() < 1e-6 && child[7].abs() < 1e-6 && child[11].abs() < 1e-6, "{child:?}");
        // Rx(90deg): y-axis -> z: local Y column (m[4],m[8]... row-major [4]=row1col0)
        // Rotation part rows: row0=(1,0,0) row1=(0,cos,-sin)=(0,0,-1) row2=(0,sin,cos)=(0,1,0).
        assert!((child[5]).abs() < 1e-6 && (child[6] + 1.0).abs() < 1e-6, "{child:?}");
        assert!((child[9] - 1.0).abs() < 1e-6 && child[10].abs() < 1e-6, "{child:?}");
        // Root untouched by child's track.
        assert_eq!(globals[0], Some(ident));
    }

    #[test]
    fn real_old_caf_chicken_pose_semantics() {
        use crate::pak::PakArchive;
        let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../extracted/game/Game");
        let Ok(pak) = PakArchive::open_file(&base.join("Objects.pak")) else {
            eprintln!("skipping: Objects.pak absent");
            return;
        };
        let chr = pak.extract("Objects/Characters/animals/Birds/chicken/chicken.chr").unwrap();
        let cgf = parse_cgf(&chr).unwrap();
        let skel = cgf.skeleton_chr(&chr).unwrap().expect("skeleton");
        let rest = cgf.chr_rest_bones(&chr).unwrap().expect("rest");
        let locals = rest_local_matrices(&skel, &rest);
        let caf_data = pak.extract("Objects/Characters/animals/Birds/chicken/chicken_idle_01.caf").unwrap();
        let caf = parse_old_caf(&caf_data).unwrap();
        // Translation semantics: track pos/100 (cm->m) tracks rest-local
        // translations (Spine1 matches to <0.01 m at key 0 — verified probe).
        let spine1 = skel.iter().position(|b| b.name.as_deref() == Some("Bip01 Spine1")).unwrap();
        let rl = locals[spine1].unwrap();
        let tr = caf.tracks.iter().find(|t| t.bone_name.as_deref() == Some("Bip01 Spine1")).unwrap();
        let tp = tr.keys[0].position;
        assert!((tp[0] / 100.0 - rl[3]).abs() < 0.01, "x {} vs {}", tp[0] / 100.0, rl[3]);
        assert!((tp[1] / 100.0 - rl[7]).abs() < 0.01);
        assert!((tp[2] / 100.0 - rl[11]).abs() < 0.01);
        // Posed output finite at several ticks.
        let positions = cgf.positions(&chr).unwrap();
        let skin = cgf.unified_skin(&chr).unwrap().expect("skin");
        let names = cgf.chr_bone_names(&chr).unwrap().expect("names");
        let rests_acdc0: Vec<Option<[f32; 12]>> = names.iter().map(|n| {
            let crc = crate::hash::crc32(n.as_bytes());
            rest.iter().find(|r| r.name_crc32 == crc).map(|r| r.matrix)
        }).collect();
        let map = acdc0_to_skeleton_index(&skel, &names);
        for tick in [160u32, 8000, 16000] {
            let globals = evaluate_pose_old_caf(&skel, &locals, &caf.tracks, tick, &OldCafPoseParams::DEFAULT);
            let g_acdc0: Vec<Option<[f32; 12]>> = map.iter().map(|m| m.and_then(|si| globals.get(si).copied().flatten())).collect();
            let posed = skinned_positions_unified(&positions, &skin, &g_acdc0, &rests_acdc0);
            assert!(posed.iter().all(|p| p.iter().all(|v| v.is_finite())), "tick {tick}");
        }
    }

    #[test]
    fn morph_targets_parse_head_assets_exactly() {
        let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../extracted/game/Game");
        let Ok(pak) = crate::pak::PakArchive::open_file(&base.join("Objects.pak")) else {
            eprintln!("skipping: Objects.pak absent");
            return;
        };
        // Harry: 89 targets, first named #Blowing_cheeks with 643 deltas.
        let data = pak.extract("Objects/Characters/Heads/Story/Harry_Cortez/Harry_Cortez.chr").expect("harry chr");
        let cgf = parse_cgf(&data).expect("parse");
        let verts = cgf.positions(&data).expect("positions").len();
        let morphs = cgf.morph_targets(&data).expect("morph walk exact");
        assert_eq!(morphs.len(), 89);
        assert_eq!(morphs[0].name, "#Blowing_cheeks");
        assert_eq!(morphs[0].deltas.len(), 643);
        assert_eq!(morphs[0].normal_deltas.len(), 715);
        assert!(morphs.iter().all(|m| m.deltas.iter().all(|(i, _)| (*i as usize) < verts)));
        assert!(morphs.iter().flat_map(|m| &m.deltas).all(|(_, d)| d.iter().all(|v| v.is_finite())));
        assert!(morphs.iter().any(|m| m.name == "#Jaw_dropper_01"));
        assert!(morphs.iter().any(|m| m.name == "#Tongue_up"));
        // Helena head: same chunk shape, 89 targets.
        let data2 = pak.extract("Objects/Characters/Heads/Story/Helena_Rosenthal/Helena_Rosenthal_Head.chr").expect("helena head");
        let cgf2 = parse_cgf(&data2).expect("parse2");
        let morphs2 = cgf2.morph_targets(&data2).expect("morph walk exact 2");
        assert_eq!(morphs2.len(), 89);
        // Full-body Helena has an empty (4-byte count=0) morph chunk.
        let data3 = pak.extract("Objects/Characters/Human/story/Helena_Rosenthal/Helena_Rosenthal.chr").expect("helena body");
        let cgf3 = parse_cgf(&data3).expect("parse3");
        assert!(cgf3.morph_targets(&data3).expect("empty morphs").is_empty());
    }

    #[test]
    fn helena_locomotion_clips_join_skeleton() {
        let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../extracted/game/Game");
        let Ok(pak) = crate::pak::PakArchive::open_file(&base.join("Objects.pak")) else {
            eprintln!("skipping: Objects.pak absent");
            return;
        };
        let Ok(data) = pak.extract("Objects/Characters/Human/story/Helena_Rosenthal/Helena_Rosenthal.chr") else {
            eprintln!("skipping: helena chr absent");
            return;
        };
        let cgf = parse_cgf(&data).expect("helena chr parses");
        let skel = cgf.skeleton_chr(&data).expect("skeleton").expect("skeleton present");
        assert_eq!(skel.len(), 164);
        assert!(cgf.unified_skin(&data).expect("skin").is_some());
        assert_eq!(cgf.positions(&data).expect("positions").len(), 4516);
        let apak = crate::pak::PakArchive::open_file(&base.join("Animations.pak")).expect("Animations.pak");
        let joined = |clip: &str| -> usize {
            let caf = apak.extract(clip).expect("clip present");
            let cf = parse_cgf(&caf).expect("clip parses");
            let tracks = cf.caf_tracks(&caf).expect("tracks");
            caf_track_bone_indices(&skel, &tracks).iter().filter(|i| i.is_some()).count()
        };
        assert_eq!(joined("Animations/human/female/cinematics/fleet/ab1/cineFleet_ab1_FlightDeckHelenaIdle_01.caf"), 164);
        assert!(joined("Animations/human/female/combat/combat_walk_nw_forward_fast_01.caf") >= 70);
        assert!(joined("Animations/human/female/combat/combat_run_nw_forward_fast_01.caf") >= 70);
    }

    fn subsets_payload(records: &[(i32, i32, i32, i32, i32, f32, [f32; 3])]) -> Vec<u8> {
        let mut v = Vec::new();
        for w in [0u32, records.len() as u32, 0, 0] {
            v.extend_from_slice(&w.to_le_bytes());
        }
        for r in records {
            for i in [r.0, r.1, r.2, r.3, r.4] {
                v.extend_from_slice(&i.to_le_bytes());
            }
            v.extend_from_slice(&r.5.to_le_bytes());
            for c in r.6 {
                v.extend_from_slice(&c.to_le_bytes());
            }
        }
        v
    }

    fn subset_material_payload(word0: u32, name: &str, sub_ids: &[u32]) -> Vec<u8> {
        let mut v = vec![0u8; 408];
        v[0..4].copy_from_slice(&word0.to_le_bytes());
        v[8..8 + name.len()].copy_from_slice(name.as_bytes());
        if word0 == 1 {
            v[140..144].copy_from_slice(&(sub_ids.len() as u32).to_le_bytes());
            for (k, id) in sub_ids.iter().enumerate() {
                let o = 144 + 4 * k;
                v[o..o + 4].copy_from_slice(&id.to_le_bytes());
            }
        }
        v
    }

    /// Directory-only CGF walk (no repeated-header check), for
    /// files the strict parser rejects (e.g. Alien_tubePose_01,
    /// whose `0x0D` directory entry disagrees with its repeated
    /// header — Q-CGF-1). Mirrors the oracle's chunk walk.
    fn directory_only_cgf(bytes: &[u8]) -> CgfFile {
        let header_words = [
            u32le(bytes, 8).unwrap(),
            u32le(bytes, 12).unwrap(),
            u32le(bytes, 16).unwrap(),
        ];
        let count = u32le(bytes, 20).unwrap() as usize;
        let mut chunks = Vec::with_capacity(count);
        for i in 0..count {
            let base = 24 + 16 * i;
            chunks.push(CgfChunk {
                chunk_type: u32le(bytes, base).unwrap(),
                flags: u32le(bytes, base + 4).unwrap(),
                offset: u32le(bytes, base + 8).unwrap(),
                id: u32le(bytes, base + 12).unwrap(),
                payload_len: 0,
            });
        }
        for i in 0..chunks.len() {
            let end = if i + 1 < chunks.len() {
                chunks[i + 1].offset as usize
            } else {
                bytes.len()
            };
            chunks[i].payload_len = end - chunks[i].offset as usize - 16;
        }
        CgfFile { header_words, chunks }
    }

    #[test]
    fn synthetic_mesh_subsets_parse_and_errors() {
        let rec0 = (0i32, 36, 0, 24, 0, 7.16f32, [0.0f32, 1.5, 0.0]);
        let rec1 = (36, 12, 24, 8, 1, 2.5, [-1.0, 2.0, 3.0]);
        let payload = subsets_payload(&[rec0, rec1]);
        assert_eq!(payload.len(), 16 + 36 * 2);
        let bytes = synthetic(&[0xCCCC_0017], &[&payload]);
        let cgf = parse_cgf(&bytes).unwrap();
        assert_eq!(
            cgf.subsets(&bytes).unwrap(),
            vec![
                MeshSubset {
                    first_index: 0,
                    num_indices: 36,
                    first_vertex: 0,
                    num_vertices: 24,
                    material_id: 0,
                    radius: 7.16,
                    center: [0.0, 1.5, 0.0],
                },
                MeshSubset {
                    first_index: 36,
                    num_indices: 12,
                    first_vertex: 24,
                    num_vertices: 8,
                    material_id: 1,
                    radius: 2.5,
                    center: [-1.0, 2.0, 3.0],
                },
            ]
        );
        // Multiple 0x17 chunks concatenate in chunk order.
        let p0 = subsets_payload(&[rec0]);
        let p1 = subsets_payload(&[rec1]);
        let bytes = synthetic(&[0xCCCC_0017, 0xCCCC_0017], &[&p0, &p1]);
        let cgf = parse_cgf(&bytes).unwrap();
        let subs = cgf.subsets(&bytes).unwrap();
        assert_eq!(subs.len(), 2);
        assert_eq!((subs[0].num_indices, subs[1].num_indices), (36, 12));
        // No 0x17 chunk -> empty vec.
        let plain = synthetic(&[0xCCCC_0016], &[b"aaaaaaaaaaaaaaaaaaaaaaaa"]);
        let plain_cgf = parse_cgf(&plain).unwrap();
        assert!(plain_cgf.subsets(&plain).unwrap().is_empty());
        // Length mismatch: header count says 2, bytes carry 1 record.
        let mut bad = subsets_payload(&[rec0]);
        bad[4..8].copy_from_slice(&2u32.to_le_bytes());
        let bytes = synthetic(&[0xCCCC_0017], &[&bad]);
        let cgf = parse_cgf(&bytes).unwrap();
        assert_eq!(cgf.subsets(&bytes), Err(CgfError::StreamLayout(0)));
        // Negative i32 field -> layout error, not wrapping.
        let neg = subsets_payload(&[(-1, 36, 0, 24, 0, 7.16, [0.0, 0.0, 0.0])]);
        let bytes = synthetic(&[0xCCCC_0017], &[&neg]);
        let cgf = parse_cgf(&bytes).unwrap();
        assert_eq!(cgf.subsets(&bytes), Err(CgfError::StreamLayout(0)));
    }

    #[test]
    fn synthetic_effective_material_names() {
        let filler = vec![0u8; 16];
        // Library root (id 1) listing chunk ids [7, 9]; the
        // synthetic helper assigns ids position+1, so children
        // sit at chunk indices 6 (id 7) and 8 (id 9).
        let owned: Vec<Vec<u8>> = vec![
            subset_material_payload(1, "root", &[7, 9]),
            filler.clone(),
            filler.clone(),
            filler.clone(),
            filler.clone(),
            filler.clone(),
            subset_material_payload(18, "childA", &[]),
            filler.clone(),
            subset_material_payload(18, "childB", &[]),
        ];
        let refs: Vec<&[u8]> = owned.iter().map(|v| v.as_slice()).collect();
        let types = [
            0xCCCC_0014, 0xCCCC_0015, 0xCCCC_0015, 0xCCCC_0015, 0xCCCC_0015,
            0xCCCC_0015, 0xCCCC_0014, 0xCCCC_0015, 0xCCCC_0014,
        ];
        let bytes = synthetic(&types, &refs);
        let cgf = parse_cgf(&bytes).unwrap();
        let mats = cgf.materials(&bytes).unwrap();
        assert_eq!(mats.iter().map(|m| m.chunk_id).collect::<Vec<_>>(), vec![1, 7, 9]);
        assert_eq!(mats[0].submaterial_ids, vec![7, 9]);
        assert_eq!(
            cgf.effective_material_names(&bytes).unwrap(),
            vec!["childA".to_string(), "childB".to_string()]
        );
        // Missing listed id -> empty-string placeholder in place.
        let owned: Vec<Vec<u8>> = vec![
            subset_material_payload(1, "root", &[7, 99]),
            filler.clone(),
            filler.clone(),
            filler.clone(),
            filler.clone(),
            filler.clone(),
            subset_material_payload(18, "childA", &[]),
        ];
        let refs: Vec<&[u8]> = owned.iter().map(|v| v.as_slice()).collect();
        let types = [
            0xCCCC_0014, 0xCCCC_0015, 0xCCCC_0015, 0xCCCC_0015, 0xCCCC_0015,
            0xCCCC_0015, 0xCCCC_0014,
        ];
        let bytes = synthetic(&types, &refs);
        let cgf = parse_cgf(&bytes).unwrap();
        assert_eq!(
            cgf.effective_material_names(&bytes).unwrap(),
            vec!["childA".to_string(), String::new()]
        );
        // Non-library file -> all material names in chunk order.
        let m0 = subset_material_payload(0, "first", &[]);
        let m1 = subset_material_payload(18, "second", &[]);
        let bytes = synthetic(&[0xCCCC_0014, 0xCCCC_0014], &[&m0, &m1]);
        let cgf = parse_cgf(&bytes).unwrap();
        assert_eq!(
            cgf.effective_material_names(&bytes).unwrap(),
            vec!["first".to_string(), "second".to_string()]
        );
        // No materials -> empty vec.
        let plain = synthetic(&[0xCCCC_0016], &[b"aaaaaaaaaaaaaaaaaaaaaaaa"]);
        let plain_cgf = parse_cgf(&plain).unwrap();
        assert!(plain_cgf.effective_material_names(&plain).unwrap().is_empty());
    }

    #[test]
    fn real_brush_subsets_and_effective_material() {
        use crate::pak::PakArchive;
        let pak_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../extracted/game/Game/Levels/island/level.pak");
        let Ok(bytes) = std::fs::read(&pak_path) else {
            eprintln!("skipping real-file differential: {} absent", pak_path.display());
            return;
        };
        let pak = PakArchive::open(bytes).unwrap();
        let name = "brush/crouch_solid_{a3bbd61d-e70e-4e2a-aa39-29bf0295190d}.cgf";
        let data = pak.extract(name).unwrap();
        let cgf = parse_cgf(&data).unwrap();
        let subs = cgf.subsets(&data).unwrap();
        assert_eq!(subs.len(), 1);
        let s = subs[0];
        assert_eq!(
            (s.first_index, s.num_indices, s.first_vertex, s.num_vertices, s.material_id),
            (0, 36, 0, 24, 0)
        );
        assert!((s.radius - 7.16).abs() < 0.05, "radius={}", s.radius);
        assert_eq!(
            cgf.effective_material_names(&data).unwrap(),
            vec!["editor/objects/grid".to_string()]
        );
        let mats = cgf.materials(&data).unwrap();
        assert_eq!(mats.len(), 1);
        assert_eq!(mats[0].chunk_id, 2);
    }

    #[test]
    fn real_alien_tubepose_subsets_and_effective_materials() {
        use crate::pak::PakArchive;
        let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../extracted/game/Game");
        let Ok(pak) = PakArchive::open_file(base.join("Objects.pak")) else {
            eprintln!("skipping real-file differential: Objects.pak absent");
            return;
        };
        let data = pak
            .extract("Objects/Characters/Alien/AlienBase/Alien_tubePose_01.cgf")
            .unwrap();
        // Strict parse_cgf rejects this file (Q-CGF-1: chunk 2's
        // directory offset 460 disagrees with its repeated header
        // at 600); fall back to the oracle-style directory-only
        // walk so the 0x17/0x14 layouts are still differentially
        // verified.
        let cgf = match parse_cgf(&data) {
            Ok(c) => c,
            Err(CgfError::HeaderMismatch(idx)) => {
                eprintln!(
                    "Alien_tubePose_01 strict parse rejected at chunk {idx}; \
                     using directory-only walk for subsets/materials differential"
                );
                directory_only_cgf(&data)
            }
            Err(e) => panic!("unexpected parse error for Alien_tubePose_01.cgf: {e}"),
        };
        let subs = cgf.subsets(&data).unwrap();
        assert_eq!(subs.len(), 2);
        assert_eq!(subs.iter().map(|s| s.material_id).collect::<Vec<_>>(), vec![1, 0]);
        assert_eq!(subs.iter().map(|s| s.num_indices).collect::<Vec<_>>(), vec![8874, 15408]);
        assert_eq!(
            cgf.effective_material_names(&data).unwrap(),
            vec!["Body".to_string(), "head".to_string()]
        );
        let mats = cgf.materials(&data).unwrap();
        let root = mats.iter().find(|m| m.word0 == 1).expect("library root");
        assert_eq!(root.chunk_id, 5);
        assert_eq!(root.submaterial_ids, vec![6, 7]);
        assert_eq!(
            mats.iter().filter(|m| m.word0 != 1).map(|m| m.chunk_id).collect::<Vec<_>>(),
            vec![6, 7]
        );
    }

    #[test]
    fn real_banana_tree_group0_subsets_isolate_sentinels() {
        use crate::pak::PakArchive;
        let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../extracted/game/Game");
        let Ok(pak) = PakArchive::open_file(base.join("Objects.pak")) else {
            eprintln!("skipping real-file differential: Objects.pak absent");
            return;
        };
        let data = pak
            .extract("Objects/Natural/Trees/Banana_Tree/Bananatree_med_a.cgf")
            .unwrap();
        let cgf = match parse_cgf(&data) {
            Ok(c) => c,
            Err(CgfError::HeaderMismatch(_)) => directory_only_cgf(&data),
            Err(e) => panic!("unexpected parse error for Bananatree_med_a.cgf: {e}"),
        };
        // Later groups carry sentinel records (negative vertex
        // offsets), so the whole-file read fails; group 0 is clean.
        assert!(cgf.subsets(&data).is_err(), "sentinel groups poison whole-file subsets");
        let groups = cgf.mesh_groups(&data).unwrap();
        assert!(groups.len() >= 2, "multi-group tree, got {}", groups.len());
        let g0 = cgf.subsets_in_range(&data, groups[0].chunk_range.clone()).unwrap();
        assert!(!g0.is_empty());
        assert_eq!(
            (g0[0].first_index, g0[0].num_indices, g0[0].first_vertex, g0[0].num_vertices, g0[0].material_id),
            (0, 228, 0, 76, 0)
        );
        let largest = g0.iter().max_by_key(|s| s.num_indices).unwrap();
        assert_eq!(largest.num_indices, 2694);
        assert_eq!(largest.material_id, 1);
        let eff = cgf.effective_material_names(&data).unwrap();
        assert_eq!(eff.get(1).map(|s| s.as_str()), Some("detail"));
    }

}
