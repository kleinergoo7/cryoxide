//! CryEngine `heightmap.dat` header parser (legacy compatibility).
//!
//! The header layout below was derived empirically and verified
//! across all 11 shipped level archives (ascension/core/fleet/
//! harbor/ice/island/mine/rescue/sphere/tank/village): word0 is
//! always 22, word1 always equals the file size, and the size/
//! unit/sector/water/max-height fields match `leveldata.xml`.
//!
//! ```text
//! u32 +0  version-like (22 in all samples)
//! u32 +4  total file size (== actual length)
//! u32 +8  heightmap size (samples per side, e.g. 4096)
//! u32 +12 unit size (metres per sample: 1 or 2)
//! u32 +16 terrain sector size in metres (64 in samples)
//! u32 +20 size/32 in samples (sector subdivision count)
//! f32 +24 height scale (1/64 or 1/256 in samples; semantics
//!         beyond the raw value are not claimed)
//! f32 +28 water level
//! u32 +32 max height (1024 in most samples; fleet stores 0
//!         with 1000 at +36 — recorded anomaly, exposed raw)
//! u32 +36 reserved word (usually 0)
//! char +40 vegetation layer path, NUL-terminated (may be empty)
//! ```
//!
//! The sector-compressed sample data after the header is not
//! decoded (see `KNOWN_ISSUES.md`).

use std::fmt;

#[derive(Debug, Clone, PartialEq)]
pub struct HeightmapHeader {
    pub version_word: u32,
    pub total_size: u32,
    pub heightmap_size: u32,
    pub unit_size: u32,
    pub sector_size_m: u32,
    /// Word at +20 (equals heightmap_size/32 in samples).
    pub subdivisions: u32,
    pub height_scale: f32,
    pub water_level: f32,
    pub max_height: u32,
    pub reserved_word: u32,
    pub vegetation_layer: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HeightmapError {
    Truncated,
    SizeMismatch { declared: u32, actual: usize },
    InvalidLayout(&'static str),
}

impl fmt::Display for HeightmapError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Truncated => write!(f, "truncated heightmap data"),
            Self::SizeMismatch { declared, actual } => {
                write!(f, "heightmap size word {declared} != file length {actual}")
            }
            Self::InvalidLayout(m) => write!(f, "invalid heightmap header: {m}"),
        }
    }
}

impl std::error::Error for HeightmapError {}

fn u32le(b: &[u8], off: usize) -> Result<u32, HeightmapError> {
    let s = b.get(off..off + 4).ok_or(HeightmapError::Truncated)?;
    Ok(u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

fn f32le(b: &[u8], off: usize) -> Result<f32, HeightmapError> {
    Ok(f32::from_bits(u32le(b, off)?))
}

/// One 260/332-byte named record from the post-header arrays:
/// a 256-byte NUL-padded name field plus raw tail bytes
/// (76 bytes for S1 records, 4 bytes for A/B records).
#[derive(Debug, Clone, PartialEq)]
pub struct SectionRecord {
    pub name: String,
    pub tail_bytes: Vec<u8>,
}

/// The named-record sections after the 40-byte header, verified
/// by exact walks on island and core (standard layout) and on
/// fleet (variant layout, selected by header word9 ≠ 0):
/// standard S1 = 1024 records × 332 B at +40 (name[256] + 76 B
/// tail; island: 128 named, 893 bit-identical empty templates;
/// core: 0 named, 3 distinct records); fleet S1 = `word9`
/// records × 260 B at +44 (name[256] + u32 tail, same record
/// shape as A/B). These are vegetation/material descriptors,
/// **not** height sectors. At S1_end−4 a u32 holds `count_a`
/// (doubling as S1's last record tail word), followed by a zero
/// word; section A = `count_a` records × 260 B (all named); a
/// zero separator word; section B = `a_records.last().tail`
/// records × 260 B (B's last tail word is 5 in island/core).
/// `after_b_offset` is where the quadtree node stream begins.
#[derive(Debug, Clone, PartialEq)]
pub struct HeightmapSections {
    pub s1: Vec<SectionRecord>,
    pub count_a: u32,
    pub a_records: Vec<SectionRecord>,
    pub b_records: Vec<SectionRecord>,
    pub after_b_offset: usize,
}

fn parse_named_records(
    bytes: &[u8],
    start: usize,
    count: usize,
    stride: usize,
) -> Result<Vec<SectionRecord>, HeightmapError> {
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let base = start
            .checked_add(i.checked_mul(stride).ok_or(HeightmapError::InvalidLayout("record overflow"))?)
            .ok_or(HeightmapError::InvalidLayout("record overflow"))?;
        let name_end = base + 256;
        let rec_end = base + stride;
        let name_field = bytes.get(base..name_end).ok_or(HeightmapError::Truncated)?;
        let tail = bytes.get(name_end..rec_end).ok_or(HeightmapError::Truncated)?;
        let end = name_field.iter().position(|b| *b == 0).unwrap_or(name_field.len());
        out.push(SectionRecord {
            name: String::from_utf8_lossy(&name_field[..end]).into_owned(),
            tail_bytes: tail.to_vec(),
        });
    }
    Ok(out)
}

/// Parse the S1/A/B named-record sections (see
/// `HeightmapSections`). Errors are typed, never panics.
/// Variant selection: header word9 (+36) ≠ 0 → fleet layout
/// (S1 at +44, word9 records × 260 B); otherwise standard
/// layout (S1 at +40, 1024 records × 332 B). Verified exact
/// on all 11 shipped levels (10 standard + fleet).
pub fn parse_heightmap_sections(bytes: &[u8]) -> Result<HeightmapSections, HeightmapError> {
    let word9 = u32le(bytes, 36)?;
    let (s1_start, s1_count, s1_stride) = if word9 != 0 {
        if word9 > 1_000_000 {
            return Err(HeightmapError::InvalidLayout("fleet S1 count too large"));
        }
        (44usize, word9 as usize, 260usize)
    } else {
        (40usize, 1024usize, 332usize)
    };
    let s1 = parse_named_records(bytes, s1_start, s1_count, s1_stride)?;
    let s1_end = s1_start + s1_count * s1_stride;
    let count_a = u32le(bytes, s1_end - 4)?;
    if count_a > 1_000_000 {
        return Err(HeightmapError::InvalidLayout("section A count too large"));
    }
    if u32le(bytes, s1_end)? != 0 {
        return Err(HeightmapError::InvalidLayout("expected zero word after S1"));
    }
    let a_start = s1_end + 4;
    let a_records = parse_named_records(bytes, a_start, count_a as usize, 260)?;
    let a_end = a_start + count_a as usize * 260;
    if u32le(bytes, a_end)? != 0 {
        return Err(HeightmapError::InvalidLayout("expected zero separator after section A"));
    }
    let count_b = a_records
        .last()
        .and_then(|r| r.tail_bytes.first().map(|_| {
            u32::from_le_bytes([r.tail_bytes[0], r.tail_bytes[1], r.tail_bytes[2], r.tail_bytes[3]])
        }))
        .unwrap_or(0);
    if count_b > 1_000_000 {
        return Err(HeightmapError::InvalidLayout("section B count too large"));
    }
    let b_start = a_end + 4;
    let b_records = parse_named_records(bytes, b_start, count_b as usize, 260)?;
    let after_b_offset = b_start + count_b as usize * 260;
    if after_b_offset > bytes.len() {
        return Err(HeightmapError::Truncated);
    }
    Ok(HeightmapSections { s1, count_a, a_records, b_records, after_b_offset })
}

/// One quadtree node from the afterB stream (layout verified
/// by whole-file walks on island + core; supersedes the
/// earlier marker-walk framing, which grouped several nodes
/// per "record" because the `00 05 00 00` marker only appears
/// at the end of u37=1 nodes).
///
/// Header (41 B): AABB min f32×3 @+0, AABB max f32×3 @+12,
/// flag u8 @+24, min height f32 @+25 (equals AABB minZ),
/// height scale f32 @+29, samples-per-side u32 @+33
/// (0 = internal node; leaves ∈ {2,3,5,9,17,33}), u37 u32
/// @+37. Samples: u16[n²] column-major (index = x·n + y) for
/// leaves. Footer: 20 bytes + u37 bytes + u32 terminator (5).
/// Total node size = `41 + 2·n² + 24 + u37`. Leaf heights
/// decode as `min_height + raw · height_scale`, grids include
/// both sector edges (n = 33 at full resolution over a 64 m
/// sector); inter-sector edge continuity was verified to
/// sub-centimetre by the probing subagent.
#[derive(Debug, Clone, PartialEq)]
pub struct AfterBNode {
    pub offset: usize,
    pub min: [f32; 3],
    pub max: [f32; 3],
    pub flag24: u8,
    pub min_height: f32,
    pub height_scale: f32,
    pub samples_per_side: u32,
    pub u37: u32,
    /// Raw u16 samples (empty for internal nodes).
    pub samples: Vec<u16>,
}

impl AfterBNode {
    /// Decoded heights `min_height + (raw & ~15) * height_scale`
    /// for leaf nodes (empty for internal nodes). SDK
    /// `SRangeInfo::GetHeight` masks the low 4 surface-type bits
    /// (`STYPE_BIT_MASK=15`, `terrain_hmap.cpp`); 15 = hole.
    pub fn decoded_heights(&self) -> Vec<f32> {
        self.samples
            .iter()
            .map(|&r| self.min_height + (r & !15u16) as f32 * self.height_scale)
            .collect()
    }

    /// Per-sample surface-type nibble (low 4 bits of each raw u16;
    /// 15 = hole). Empty for internal nodes.
    pub fn surface_types(&self) -> Vec<u8> {
        self.samples.iter().map(|&r| (r & 15) as u8).collect()
    }
}

/// Validated header parse at `pos`: returns the node (samples
/// filled when the full node fits) and its total size.
/// Validation: finite square AABB (min ≤ max, width_x ==
/// width_y > 0), min_height == AABB minZ, samples-per-side in
/// {0,2,3,5,9,17,33}, u37 ≤ 4096, node fits in the file.
fn parse_node_at(bytes: &[u8], pos: usize) -> Option<(AfterBNode, usize)> {
    if pos + 41 > bytes.len() {
        return None;
    }
    let f = |off: usize| -> f32 {
        let o = pos + off;
        f32::from_le_bytes([bytes[o], bytes[o + 1], bytes[o + 2], bytes[o + 3]])
    };
    let min = [f(0), f(4), f(8)];
    let max = [f(12), f(16), f(20)];
    if !min.iter().chain(max.iter()).all(|v| v.is_finite()) {
        return None;
    }
    if !(0..3).all(|k| min[k] <= max[k]) {
        return None;
    }
    let width_x = max[0] - min[0];
    let width_y = max[1] - min[1];
    if width_x <= 0.0 || width_x != width_y {
        return None;
    }
    // Note: min_height equals AABB minZ in lowland nodes but
    // reads 0.0 in many mountain leaves — not used as a
    // validity check (relaxed walk is exact: 21,845 island
    // nodes with zero resyncs).
    let min_height = f(25);
    let height_scale = f(29);
    if !height_scale.is_finite() || height_scale < 0.0 {
        return None;
    }
    let n = u32le(bytes, pos + 33).ok()?;
    if ![0u32, 2, 3, 5, 9, 17, 33].contains(&n) {
        return None;
    }
    let u37 = u32le(bytes, pos + 37).ok()?;
    if u37 > 4096 {
        return None;
    }
    let size = 41 + 2 * (n as usize) * (n as usize) + 24 + u37 as usize;
    if pos + size > bytes.len() {
        return None;
    }
    let mut samples = Vec::with_capacity((n as usize) * (n as usize));
    for i in 0..(n as usize) * (n as usize) {
        let o = pos + 41 + i * 2;
        samples.push(u16::from_le_bytes([bytes[o], bytes[o + 1]]));
    }
    Some((
        AfterBNode {
            offset: pos,
            min,
            max,
            flag24: bytes[pos + 24],
            min_height,
            height_scale,
            samples_per_side: n,
            u37,
            samples,
        },
        size,
    ))
}

/// Walk the afterB quadtree node stream from `after_b_offset`.
/// Nodes are consumed by their exact size formula (island:
/// 21,845 nodes with zero resyncs, including the nested
/// 4096 m/2048 m internal nodes right after the root); on an
/// invalid header the walk resyncs by scanning forward up to
/// 4096 bytes for the next header passing validation, and
/// stops when no valid header remains (e.g. core's Voxel
/// section or island's non-node tail).
pub fn parse_after_b_nodes(
    bytes: &[u8],
    after_b_offset: usize,
) -> Result<Vec<AfterBNode>, HeightmapError> {
    if after_b_offset >= bytes.len() {
        return Err(HeightmapError::Truncated);
    }
    let mut nodes = Vec::new();
    let mut pos = after_b_offset;
    while pos + 41 <= bytes.len() {
        match parse_node_at(bytes, pos) {
            Some((node, size)) => {
                pos += size;
                nodes.push(node);
            }
            None => {
                // Resync: scan forward for the next valid header.
                let mut found = None;
                let limit = (pos + 4096).min(bytes.len().saturating_sub(41));
                let mut q = pos + 1;
                while q <= limit {
                    if parse_node_at(bytes, q).is_some() {
                        found = Some(q);
                        break;
                    }
                    q += 1;
                }
                match found {
                    Some(q) => pos = q,
                    None => break,
                }
            }
        }
    }
    Ok(nodes)
}

/// End offset of the afterB node stream (first byte of the tail
/// stream that follows the nodes), walking exact node sizes
/// with the same resync rule as `parse_after_b_nodes`.
pub fn after_b_stream_end(bytes: &[u8], after_b_offset: usize) -> usize {
    let mut pos = after_b_offset;
    while pos + 41 <= bytes.len() {
        match parse_node_at(bytes, pos) {
            Some((_, size)) => pos += size,
            None => {
                let mut found = None;
                let limit = (pos + 4096).min(bytes.len().saturating_sub(41));
                let mut q = pos + 1;
                while q <= limit {
                    if parse_node_at(bytes, q).is_some() {
                        found = Some(q);
                        break;
                    }
                    q += 1;
                }
                match found {
                    Some(q) => pos = q,
                    None => break,
                }
            }
        }
    }
    pos
}

/// One vegetation instance decoded from the post-node tail
/// stream: a world position (CryEngine axes, metres) plus the
/// sector header words when one was recognised.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VegInstance {
    pub position: [f32; 3],
    /// 24-byte sector header `[count, 0, f32bits, 0, f32bits,
    /// packed]` when the run was immediately preceded by a
    /// header whose count word equals the run length.
    pub header: Option<[u32; 6]>,
}

/// Decode vegetation instances from the heightmap tail stream
/// (the bytes after the afterB node stream; see
/// `after_b_stream_end`).
///
/// Measured format (island + core, Python-oracle verified before
/// this port): the tail opens with a root AABB `(0,0,0)` to
/// `(extent, extent, extent)`, followed by sector records.
/// Ground-cover sectors store instances as dense runs of
/// 12-byte f32 position triples, preceded (usually) by a 24-byte
/// header `{u32 count, u32 0, f32, u32 0, f32, u32 packed}` whose
/// count equals the run length. Other sector payloads (packed
/// tree instances etc.) do not decode as triples and are
/// skipped — this extractor is therefore a *partial* decode:
/// ground-cover instances only, rotations/scales/types not
/// recovered. Header floats' semantics are unpinned (exposed
/// raw in `header`).
///
/// Extraction rule (deterministic): a triple at byte offset `o`
/// is plausible when `x, y ∈ [0, extent]`, `z ∈ [-50, 600]`, the
/// triple is not all-zero, and no component is nonzero-but-tiny
/// (<1e-6, i.e. an integer header word read as a float).
/// Maximal runs of ≥4 plausible triples at 12-byte stride are
/// emitted; a header is captured when the 24 bytes before the
/// run (allowing up to 2 leading pseudo-triples swallowed from
/// header floats) form `{count == run_len - lead, 0, ..}` —
/// captured runs drop the lead pseudo-instances. Measured
/// yields: island 6,610 instances (45 header-matched runs),
/// core 4 (its tail is the Voxel section, veg layer empty).
pub fn vegetation_instances(tail: &[u8], extent: f32) -> Vec<VegInstance> {
    fn triple(tail: &[u8], off: usize) -> Option<[f32; 3]> {
        let b = tail.get(off..off.checked_add(12)?)?;
        Some([
            f32::from_le_bytes([b[0], b[1], b[2], b[3]]),
            f32::from_le_bytes([b[4], b[5], b[6], b[7]]),
            f32::from_le_bytes([b[8], b[9], b[10], b[11]]),
        ])
    }
    fn plausible(tail: &[u8], off: usize, extent: f32) -> bool {
        let Some([x, y, z]) = triple(tail, off) else { return false };
        if x == 0.0 && y == 0.0 && z == 0.0 {
            return false;
        }
        // Denormal-tiny components come from integer header words
        // read as floats; real positions are never ~1e-38.
        let tiny = |v: f32| v != 0.0 && v.abs() < 1e-6;
        if tiny(x) || tiny(y) || tiny(z) {
            return false;
        }
        (0.0..=extent).contains(&x) && (0.0..=extent).contains(&y) && (-50.0..=600.0).contains(&z)
    }
    let mut out = Vec::new();
    let mut i = 0usize;
    while i + 12 <= tail.len() {
        if plausible(tail, i, extent) && !plausible(tail, i.wrapping_sub(12), extent) {
            let mut n = 0usize;
            while plausible(tail, i + n * 12, extent) {
                n += 1;
            }
            if n >= 4 {
                // Header capture with lead-in tolerance (0..=2
                // pseudo-triples from header floats may precede
                // the true instances inside the detected run).
                let mut captured: Option<([u32; 6], usize)> = None;
                for lead in 0..=2usize {
                    if n <= lead {
                        break;
                    }
                    let hdr_off = i + lead * 12;
                    if hdr_off < 24 {
                        continue;
                    }
                    let h = hdr_off - 24;
                    let w0 = u32::from_le_bytes([tail[h], tail[h + 1], tail[h + 2], tail[h + 3]]);
                    let w1 = u32::from_le_bytes([tail[h + 4], tail[h + 5], tail[h + 6], tail[h + 7]]);
                    if w0 as usize == n - lead && w1 == 0 {
                        let mut words = [0u32; 6];
                        for (k, w) in words.iter_mut().enumerate() {
                            let o = h + k * 4;
                            *w = u32::from_le_bytes([tail[o], tail[o + 1], tail[o + 2], tail[o + 3]]);
                        }
                        captured = Some((words, lead));
                        break;
                    }
                }
                let (header, lead) = match captured {
                    Some((w, lead)) => (Some(w), lead),
                    None => (None, 0),
                };
                for k in lead..n {
                    out.push(VegInstance {
                        position: triple(tail, i + k * 12).expect("run member"),
                        header,
                    });
                }
                i = i + n * 12 - 11;
                continue;
            }
        }
        i += 1;
    }
    out
}

/// One typed vegetation instance from an octree node payload
/// (record type 2 in the decompiled payload processor
/// `FUN_301a5330`: position at +4, scale f32 at +0x37, type
/// index byte at +0x3b into the S1 vegetation table, packed
/// flags word at +0x24).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VegOctreeInstance {
    /// World position `SVegetationChunk::m_vPos` at record +43
    /// (SDK ObjectsTree_Serialize.cpp). NOTE: the triple at +4 is
    /// `SRenderNodeChunk::m_WSBBox` min corner, NOT the position —
    /// an earlier decode used it (misplaced every instance by up
    /// to half the model bbox; fixed 2026-12-15 from SDK source).
    pub position: [f32; 3],
    /// BBox min corner (`m_WSBBox` at +4), kept for diagnostics.
    pub bbox_min: [f32; 3],
    /// Per-instance yaw byte `m_ucAngle` at +61.
    pub angle: u8,
    /// Yaw in radians: DEG2RAD(360/255 * angle) (Vegetation.cpp).
    pub yaw: f32,
    pub scale: f32,
    pub type_idx: u8,
    pub flags24: u32,
    /// View distance at +32: `0.155 × byte40 × scale ×
    /// S1tail6 × CGFheaderBboxDiag` (S1tail6 = f32 at S1 record
    /// tail+24, the per-type multiplier; verified island-wide
    /// in app test `field32_model_diag`). Unlike types 1/12 the
    /// diagonal is the model's header bbox, not record triples.
    pub field32: f32,
    pub byte40: u8,
}

/// Validate + walk one octree node payload (typed records:
/// 1=132B, 2=62B, 6=subtype4 0x47b, 9=115B, 11=123B+counts,
/// 12=155B+count, 13=67B+count, 14=71B, 16=99B; record layout
/// from the decompiled payload processor). Returns the type-2
/// instances (world positions) on success.
/// One static placement decal (octree record type 9, 115 B):
/// bbox corners at +4/+16, centre at +47 (the position printed
/// by the engine's invalid-material warning), orthonormal basis
/// vectors at +71/+83/+95, material byte at +111 (low byte of
/// the word the decompiler reads as an index at +0x6f; the full
/// word also carries flag bits in its high bytes).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VegDecal {
    pub center: [f32; 3],
    pub right: [f32; 3],
    pub up: [f32; 3],
    pub normal: [f32; 3],
    /// Half-extents along right/up from the bbox corners.
    pub half: [f32; 2],
    pub material_byte: u8,
    pub material_word: u32,
}

/// One static object placement (octree record type 1, 132 B;
/// decompiled payload processor `FUN_301a5330` type-1 branch
/// builds a 0x100-byte engine object: bbox +4/+16, position
/// triple +43, the 3×4 affine at +71 copied verbatim, material
/// table index at +0x77 (119), model table index at +0x7f
/// (127)). Field evidence (island, 1,774 records): the +43
/// triple equals the matrix translation column (1774/1774);
/// matrix rows are a rotation × uniform scale (normalized
/// rows orthogonal, det +1, equal row lengths on 1774/1774);
/// the model index ranges 1..228 into section A (245 records)
/// and the material index 3..85 into section B (100 records).
/// These are heightmap static objects (rocks, structures),
/// not mission-XML entities: only 38/1774 translations fall
/// within 0.6 m of a mission entity position.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VegStaticObject {
    /// World-space bbox corners (absolute, not node-local).
    pub bbox_min: [f32; 3],
    pub bbox_max: [f32; 3],
    /// Object origin (== matrix translation column).
    pub position: [f32; 3],
    /// Normalized rotation rows of the 3×4 affine at +71.
    pub rotation_rows: [[f32; 3]; 3],
    /// Uniform scale (common row length; range 0.27..10.49).
    pub scale: f32,
    /// View distance at +32: `0.3 × byte40 × bboxDiagonal`
    /// (editor-computed; verified island-wide to float rounding
    /// ~1e-7 relative on types 1/12/14 — byte40 is a percent-like
    /// scale, 100 default).
    pub field32: f32,
    /// Packed flags word at +36.
    pub flags36: u32,
    pub byte40: u8,
    pub byte41: u8,
    /// Index into section B (material table) at +119.
    pub material_idx: i32,
    /// Index into section A (model table) at +127.
    pub model_idx: i32,
    /// Raw word at +123 (distinct per record; purpose unknown).
    pub field123: u32,
    pub byte131: u8,
}

/// One shoreline strip patch (octree record type 12, 155 B +
/// count×12 B; decompiled payload-processor type-0xc branch
/// builds a 0x148-byte engine object, material index i32 at
/// +107 into the same section-B table as type 1, entries copied
/// verbatim). Island evidence (24 records): unlike types 1/9,
/// +43 is NOT a position (per-instance id-like word; the
/// position is the +47 matrix translation); the 3×4 matrix at
/// +47 has orthonormal rows with row 3 = +Z (planar rotations,
/// 24/24); entries are absolute world positions in a ~1.3 m
/// waterline band (z 99.4..101.1); material index is 19 on
/// 24/24 (section B[19] = island ocean wave material). The
/// +111 tail is an 11-float parameter struct (only 3 distinct
/// tuples island-wide); its sub-semantics are not recoverable
/// from island data alone and are carried raw.
#[derive(Debug, Clone, PartialEq)]
pub struct VegStripPatch {
    pub bbox_min: [f32; 3],
    pub bbox_max: [f32; 3],
    /// View distance at +32: `0.3 × byte40 × bboxDiagonal`
    /// (verified island-wide to ~1e-7 relative; see type 1).
    pub field32: f32,
    pub flags36: u32,
    /// 35 or 60 in island, correlated with the tail tuple/count.
    pub byte40: u8,
    pub byte41: u8,
    /// Registry id at +43 (not a position): the decompiled
    /// +0x1a8 setter stores it at obj+0x38 as the render-node
    /// map key. Unique across island records.
    pub word43: u32,
    /// Raw 3×4 affine at +47: rows of [basis(3), translation].
    pub matrix47: [[f32; 4]; 3],
    /// Matrix translation column (+59/+75/+91): patch origin.
    pub position: [f32; 3],
    /// Index into section B at +107.
    pub material_idx: i32,
    /// Stored by the loader as a pair into the points
    /// container (obj+0x48 struct +0x60/+0x64); likely UV scale
    /// factors for the wave shader (1.0/0.5 island-wide).
    pub field99: f32,
    pub field103: f32,
    /// File floats at +111..151: floats 3..13 of the 56-byte
    /// tail struct copied to obj+0xa0 by the +0x1b0 setter
    /// (alignment inferred: constructor presets end
    /// [-1,-1,0,1] and file tuples share that tail; the
    /// decompiled builder does not read the tail — it feeds
    /// the wave shader/render callback).
    pub tail111: [f32; 11],
    /// Absolute world entry positions (count×12 B at +155).
    pub entries: Vec<[f32; 3]>,
}

fn walk_octree_payload(
    payload: &[u8],
    _node_min: [f32; 3],
    out: &mut Vec<VegOctreeInstance>,
    decals: &mut Vec<VegDecal>,
    statics: &mut Vec<VegStaticObject>,
    strips: &mut Vec<VegStripPatch>,
) -> bool {
    let mut p = 0usize;
    while p + 4 <= payload.len() {
        let ty = u32::from_le_bytes([payload[p], payload[p + 1], payload[p + 2], payload[p + 3]]);
        let rec = &payload[p..];
        match ty {
            1 => {
                if rec.len() < 132 {
                    return false;
                }
                let f3 = |o: usize| -> [f32; 3] {
                    [
                        f32::from_le_bytes([rec[o], rec[o + 1], rec[o + 2], rec[o + 3]]),
                        f32::from_le_bytes([rec[o + 4], rec[o + 5], rec[o + 6], rec[o + 7]]),
                        f32::from_le_bytes([rec[o + 8], rec[o + 9], rec[o + 10], rec[o + 11]]),
                    ]
                };
                // 3×4 affine at +71: rows of 3 + translation.
                let mut rows = [[0f32; 3]; 3];
                let mut scale = 0f32;
                for r in 0..3 {
                    let raw = f3(71 + r * 16);
                    let len = (raw[0] * raw[0] + raw[1] * raw[1] + raw[2] * raw[2]).sqrt();
                    if r == 0 {
                        scale = len;
                    }
                    if len > 0.0 {
                        rows[r] = [raw[0] / len, raw[1] / len, raw[2] / len];
                    }
                }
                statics.push(VegStaticObject {
                    bbox_min: f3(4),
                    bbox_max: f3(16),
                    position: f3(43),
                    rotation_rows: rows,
                    scale,
                    field32: f32::from_le_bytes([rec[32], rec[33], rec[34], rec[35]]),
                    flags36: u32::from_le_bytes([rec[36], rec[37], rec[38], rec[39]]),
                    byte40: rec[40],
                    byte41: rec[41],
                    material_idx: i32::from_le_bytes([rec[119], rec[120], rec[121], rec[122]]),
                    model_idx: i32::from_le_bytes([rec[127], rec[128], rec[129], rec[130]]),
                    field123: u32::from_le_bytes([rec[123], rec[124], rec[125], rec[126]]),
                    byte131: rec[131],
                });
                p += 132;
            }
            2 => {
                if rec.len() < 62 {
                    return false;
                }
                let lp = [
                    f32::from_le_bytes([rec[4], rec[5], rec[6], rec[7]]),
                    f32::from_le_bytes([rec[8], rec[9], rec[10], rec[11]]),
                    f32::from_le_bytes([rec[12], rec[13], rec[14], rec[15]]),
                ];
                let pos43 = [
                    f32::from_le_bytes([rec[43], rec[44], rec[45], rec[46]]),
                    f32::from_le_bytes([rec[47], rec[48], rec[49], rec[50]]),
                    f32::from_le_bytes([rec[51], rec[52], rec[53], rec[54]]),
                ];
                let angle = rec[61];
                out.push(VegOctreeInstance {
                    position: pos43,
                    bbox_min: lp,
                    angle,
                    yaw: (angle as f32 * (360.0f32 / 255.0)).to_radians(),
                    scale: f32::from_le_bytes([rec[0x37], rec[0x38], rec[0x39], rec[0x3a]]),
                    type_idx: rec[0x3b],
                    flags24: u32::from_le_bytes([rec[0x24], rec[0x25], rec[0x26], rec[0x27]]),
                    field32: f32::from_le_bytes([rec[32], rec[33], rec[34], rec[35]]),
                    byte40: rec[40],
                });
                p += 62;
            }
            6 => {
                if rec.len() < 0x2b + 4 {
                    return false;
                }
                let sub = u32::from_le_bytes([rec[0x2b], rec[0x2c], rec[0x2d], rec[0x2e]]);
                if sub != 4 {
                    return false;
                }
                p += 0x47b;
            }
            9 => {
                if rec.len() < 115 {
                    return false;
                }
                let f3 = |o: usize| -> [f32; 3] {
                    [
                        f32::from_le_bytes([rec[o], rec[o + 1], rec[o + 2], rec[o + 3]]),
                        f32::from_le_bytes([rec[o + 4], rec[o + 5], rec[o + 6], rec[o + 7]]),
                        f32::from_le_bytes([rec[o + 8], rec[o + 9], rec[o + 10], rec[o + 11]]),
                    ]
                };
                let a = f3(4);
                let b = f3(16);
                let right = f3(71);
                let up = f3(83);
                let half3 = [
                    (b[0] - a[0]) * 0.5,
                    (b[1] - a[1]) * 0.5,
                    (b[2] - a[2]) * 0.5,
                ];
                let dot = |x: [f32; 3], y: [f32; 3]| x[0] * y[0] + x[1] * y[1] + x[2] * y[2];
                decals.push(VegDecal {
                    center: f3(47),
                    right,
                    up,
                    normal: f3(95),
                    half: [dot(half3, right).abs(), dot(half3, up).abs()],
                    material_byte: rec[111],
                    material_word: u32::from_le_bytes([rec[111], rec[112], rec[113], rec[114]]),
                });
                p += 115;
            }
            11 => {
                if rec.len() < 123 {
                    return false;
                }
                let c1 = u32::from_le_bytes([rec[0x6b], rec[0x6c], rec[0x6d], rec[0x6e]]) as usize;
                let c2 = u32::from_le_bytes([rec[0x77], rec[0x78], rec[0x79], rec[0x7a]]) as usize;
                p += 123 + c1 * 12 + c2 * 12;
            }
            12 => {
                if rec.len() < 155 {
                    return false;
                }
                let c = u32::from_le_bytes([rec[0x5f], rec[0x60], rec[0x61], rec[0x62]]) as usize;
                let total = match c.checked_mul(12).and_then(|b| 155usize.checked_add(b)) {
                    Some(t) => t,
                    None => return false,
                };
                if rec.len() < total {
                    return false;
                }
                let f3 = |o: usize| -> [f32; 3] {
                    [
                        f32::from_le_bytes([rec[o], rec[o + 1], rec[o + 2], rec[o + 3]]),
                        f32::from_le_bytes([rec[o + 4], rec[o + 5], rec[o + 6], rec[o + 7]]),
                        f32::from_le_bytes([rec[o + 8], rec[o + 9], rec[o + 10], rec[o + 11]]),
                    ]
                };
                let f4 = |o: usize| -> [f32; 4] {
                    let v = f3(o);
                    [v[0], v[1], v[2], f32::from_le_bytes([rec[o + 12], rec[o + 13], rec[o + 14], rec[o + 15]])]
                };
                let matrix47 = [f4(47), f4(63), f4(79)];
                let mut tail111 = [0f32; 11];
                for (i, t) in tail111.iter_mut().enumerate() {
                    let o = 111 + i * 4;
                    *t = f32::from_le_bytes([rec[o], rec[o + 1], rec[o + 2], rec[o + 3]]);
                }
                let mut entries = Vec::with_capacity(c);
                for i in 0..c {
                    entries.push(f3(155 + i * 12));
                }
                strips.push(VegStripPatch {
                    bbox_min: f3(4),
                    bbox_max: f3(16),
                    field32: f32::from_le_bytes([rec[32], rec[33], rec[34], rec[35]]),
                    flags36: u32::from_le_bytes([rec[36], rec[37], rec[38], rec[39]]),
                    byte40: rec[40],
                    byte41: rec[41],
                    word43: u32::from_le_bytes([rec[43], rec[44], rec[45], rec[46]]),
                    matrix47,
                    position: [matrix47[0][3], matrix47[1][3], matrix47[2][3]],
                    material_idx: i32::from_le_bytes([rec[107], rec[108], rec[109], rec[110]]),
                    field99: f32::from_le_bytes([rec[99], rec[100], rec[101], rec[102]]),
                    field103: f32::from_le_bytes([rec[103], rec[104], rec[105], rec[106]]),
                    tail111,
                    entries,
                });
                p += total;
            }
            13 => {
                if rec.len() < 67 {
                    return false;
                }
                let c = u32::from_le_bytes([rec[43], rec[44], rec[45], rec[46]]) as usize;
                p += 67 + c * 12;
            }
            14 => p += 71,
            16 => p += 99,
            _ => return false,
        }
        if p > payload.len() {
            return false;
        }
    }
    p == payload.len()
}

/// Try a flat pre-order octree walk from `start`: node header
/// 33B `{u32 tag==2, f32 min[3], f32 max[3], u32 payload_size,
/// u8 child_flags}` + payload, repeated. Returns instances iff
/// the walk lands exactly on `tail.len()`.
fn try_octree_walk(
    tail: &[u8],
    start: usize,
    decals: &mut Vec<VegDecal>,
    statics: &mut Vec<VegStaticObject>,
    strips: &mut Vec<VegStripPatch>,
) -> Option<Vec<VegOctreeInstance>> {
    let mut out = Vec::new();
    let mut pos = start;
    while pos + 33 <= tail.len() {
        if u32::from_le_bytes([tail[pos], tail[pos + 1], tail[pos + 2], tail[pos + 3]]) != 2 {
            return None;
        }
        let mut mn = [0f32; 3];
        for k in 0..3 {
            let o = pos + 4 + k * 4;
            mn[k] = f32::from_le_bytes([tail[o], tail[o + 1], tail[o + 2], tail[o + 3]]);
        }
        let size = u32::from_le_bytes([
            tail[pos + 28],
            tail[pos + 29],
            tail[pos + 30],
            tail[pos + 31],
        ]) as usize;
        let end = pos.checked_add(33)?.checked_add(size)?;
        if end > tail.len() {
            return None;
        }
        if size > 0 && !walk_octree_payload(&tail[pos + 33..end], mn, &mut out, decals, statics, strips) {
            return None;
        }
        pos = end;
    }
    if pos == tail.len() {
        Some(out)
    } else {
        None
    }
}

/// Decode typed vegetation instances (record type 2) from the
/// octree stream in the heightmap tail. The stream start is
/// found by scanning for the first node-header candidate whose
/// flat pre-order walk validates every payload and lands
/// exactly on EOF (decompiled loader: recursive octree, nodes
/// in pre-order; flat reading is order-equivalent). Returns
/// None when no candidate walk validates. Island: start at
/// tail+64594, 38k+ instances; core: start 22336 (after its
/// Voxel section), walks to EOF as well.
pub fn vegetation_octree_instances(tail: &[u8]) -> Option<Vec<VegOctreeInstance>> {
    let start = vegetation_octree_start(tail)?;
    let mut decals = Vec::new();
    let mut statics = Vec::new();
    let mut strips = Vec::new();
    try_octree_walk(tail, start, &mut decals, &mut statics, &mut strips)
}

/// Decode type-9 placement decals from the octree stream (same
/// self-validating walk). None when no walk reaches EOF.
pub fn vegetation_decals(tail: &[u8]) -> Option<Vec<VegDecal>> {
    let start = vegetation_octree_start(tail)?;
    let mut decals = Vec::new();
    let mut statics = Vec::new();
    let mut strips = Vec::new();
    try_octree_walk(tail, start, &mut decals, &mut statics, &mut strips)?;
    Some(decals)
}

/// Decode type-1 static object placements from the octree
/// stream (same self-validating walk). None when no walk
/// reaches EOF.
pub fn vegetation_static_objects(tail: &[u8]) -> Option<Vec<VegStaticObject>> {
    let start = vegetation_octree_start(tail)?;
    let mut decals = Vec::new();
    let mut statics = Vec::new();
    let mut strips = Vec::new();
    try_octree_walk(tail, start, &mut decals, &mut statics, &mut strips)?;
    Some(statics)
}

/// Decode type-12 shoreline strip patches from the octree
/// stream (same self-validating walk). None when no walk
/// reaches EOF.
pub fn vegetation_strip_patches(tail: &[u8]) -> Option<Vec<VegStripPatch>> {
    let start = vegetation_octree_start(tail)?;
    let mut decals = Vec::new();
    let mut statics = Vec::new();
    let mut strips = Vec::new();
    try_octree_walk(tail, start, &mut decals, &mut statics, &mut strips)?;
    Some(strips)
}

/// Find the octree stream start in a heightmap tail: the first
/// node-header candidate whose flat pre-order walk validates
/// every payload and lands exactly on EOF.
pub fn vegetation_octree_start(tail: &[u8]) -> Option<usize> {
    let upper = tail.len().saturating_sub(33).min(400_000);
    for start in 0..upper {
        if u32::from_le_bytes([tail[start], tail[start + 1], tail[start + 2], tail[start + 3]]) != 2 {
            continue;
        }
        let size = u32::from_le_bytes([
            tail[start + 28],
            tail[start + 29],
            tail[start + 30],
            tail[start + 31],
        ]) as usize;
        if start + 33 + size > tail.len() {
            continue;
        }
        let mut sink = Vec::new();
        let mut sink2 = Vec::new();
        let mut sink3 = Vec::new();
        if try_octree_walk(tail, start, &mut sink, &mut sink2, &mut sink3).is_some() {
            return Some(start);
        }
    }
    None
}

/// One type-14 "distance cloud" record (71 B) from the packed
/// block preceding the octree stream (decompiled payload
/// processor, type 14 branch): two position triples (record
/// +4 and +43; the warning path prints the +43 triple) and a
/// brush-material index at +67 into the section-B material list.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VegCloud {
    pub a: [f32; 3],
    pub b: [f32; 3],
    pub material_idx: i32,
}

/// Decode the type-14 cloud block immediately preceding the
/// octree stream at `octree_start`: scans for the longest run
/// of consecutive 71-byte type-14 records ending exactly at
/// `octree_start`. Returns an empty vec when none is found.
pub fn vegetation_clouds(tail: &[u8], octree_start: usize) -> Vec<VegCloud> {
    let mut best: Vec<VegCloud> = Vec::new();
    let mut off = octree_start;
    // Walk backwards record-by-record from the octree start.
    let mut rev = Vec::new();
    while off >= 71 {
        let start = off - 71;
        if u32::from_le_bytes([tail[start], tail[start + 1], tail[start + 2], tail[start + 3]]) != 14 {
            break;
        }
        let f3 = |o: usize| -> [f32; 3] {
            [
                f32::from_le_bytes([tail[o], tail[o + 1], tail[o + 2], tail[o + 3]]),
                f32::from_le_bytes([tail[o + 4], tail[o + 5], tail[o + 6], tail[o + 7]]),
                f32::from_le_bytes([tail[o + 8], tail[o + 9], tail[o + 10], tail[o + 11]]),
            ]
        };
        rev.push(VegCloud {
            a: f3(start + 4),
            b: f3(start + 43),
            material_idx: i32::from_le_bytes([tail[start + 67], tail[start + 68], tail[start + 69], tail[start + 70]]),
        });
        off = start;
    }
    rev.reverse();
    if rev.len() > best.len() {
        best = rev;
    }
    best
}

/// Bilinear height query over the leaf nodes of an afterB
/// stream: finds the leaf whose AABB XY contains `(x, y)`
/// (first match in stream order) and bilinearly samples its
/// edge-inclusive `n×n` decoded grid (column-major,
/// index = xi·n + yi). Returns `None` outside all leaves.
/// Edge continuity between adjacent sectors was verified by
/// the probing subagent (sub-centimetre agreement).
pub fn height_at(nodes: &[AfterBNode], x: f32, y: f32) -> Option<f32> {
    let leaf = nodes.iter().find(|n| {
        n.samples_per_side > 0
            && x >= n.min[0]
            && x <= n.max[0]
            && y >= n.min[1]
            && y <= n.max[1]
    })?;
    let heights = leaf.decoded_heights();
    let n = leaf.samples_per_side as usize;
    if n < 2 || heights.len() != n * n {
        return None;
    }
    let u = (x - leaf.min[0]) / (leaf.max[0] - leaf.min[0]) * (n - 1) as f32;
    let v = (y - leaf.min[1]) / (leaf.max[1] - leaf.min[1]) * (n - 1) as f32;
    let x0 = (u.floor() as usize).min(n - 2);
    let y0 = (v.floor() as usize).min(n - 2);
    let fx = (u - x0 as f32).clamp(0.0, 1.0);
    let fy = (v - y0 as f32).clamp(0.0, 1.0);
    let at = |xi: usize, yi: usize| heights[xi * n + yi];
    let top = at(x0, y0) + (at(x0, y0 + 1) - at(x0, y0)) * fy;
    let bot = at(x0 + 1, y0) + (at(x0 + 1, y0 + 1) - at(x0 + 1, y0)) * fy;
    Some(top + (bot - top) * fx)
}

/// Fast whole-grid rasterization from leaf nodes: fills a
/// `width × depth` grid (row-major, `iz·width + ix`) of decoded
/// heights at `cell` spacing from `origin`. Leaves are copied
/// directly (edge-inclusive samples land exactly on grid points
/// when `cell` divides the sector size); grid cells outside every
/// leaf keep `f32::NAN`. Points covered by a leaf equal
/// `height_at()` at grid coordinates (differential-tested).
pub fn rasterize_grid(
    nodes: &[AfterBNode],
    origin_x: f32,
    origin_y: f32,
    cell: f32,
    width: usize,
    depth: usize,
) -> Vec<f32> {
    let mut grid = vec![f32::NAN; width * depth];
    if !(cell > 0.0) {
        return grid;
    }
    for node in nodes {
        let n = node.samples_per_side as usize;
        if n < 2 {
            continue;
        }
        let heights = node.decoded_heights();
        if heights.len() != n * n {
            continue;
        }
        // Grid index range covered by this leaf (inclusive edges).
        // Signed ends first: a leaf entirely outside the grid must be
        // skipped, not clamped onto the edge row/column.
        let (ix0f, ix1f) = (
            ((node.min[0] - origin_x) / cell).ceil(),
            ((node.max[0] - origin_x) / cell).floor(),
        );
        let (iz0f, iz1f) = (
            ((node.min[1] - origin_y) / cell).ceil(),
            ((node.max[1] - origin_y) / cell).floor(),
        );
        let (wmax, dmax) = ((width - 1) as f32, (depth - 1) as f32);
        if ix1f < 0.0 || iz1f < 0.0 || ix0f > wmax || iz0f > dmax {
            continue;
        }
        let ix0 = ix0f.max(0.0) as usize;
        let ix1 = ix1f.min(wmax) as usize;
        let iz0 = iz0f.max(0.0) as usize;
        let iz1 = iz1f.min(dmax) as usize;
        let span_x = node.max[0] - node.min[0];
        let span_y = node.max[1] - node.min[1];
        if span_x <= 0.0 || span_y <= 0.0 {
            continue;
        }
        for iz in iz0..=iz1.min(depth - 1) {
            let y = origin_y + iz as f32 * cell;
            let v = (y - node.min[1]) / span_y * (n - 1) as f32;
            let y0 = (v.floor() as usize).min(n - 2);
            let fy = (v - y0 as f32).clamp(0.0, 1.0);
            for ix in ix0..=ix1.min(width - 1) {
                let x = origin_x + ix as f32 * cell;
                let u = (x - node.min[0]) / span_x * (n - 1) as f32;
                let x0 = (u.floor() as usize).min(n - 2);
                let fx = (u - x0 as f32).clamp(0.0, 1.0);
                let at = |xi: usize, yi: usize| heights[xi * n + yi];
                let top = at(x0, y0) + (at(x0, y0 + 1) - at(x0, y0)) * fy;
                let bot = at(x0 + 1, y0) + (at(x0 + 1, y0 + 1) - at(x0 + 1, y0)) * fy;
                // First leaf wins (same rule as `height_at`); overlapping
                // leaves agree to sub-centimetre at shared edges anyway.
                let slot = &mut grid[iz * width + ix];
                if slot.is_nan() {
                    *slot = top + (bot - top) * fx;
                }
            }
        }
    }
    grid
}

pub fn parse_heightmap_header(bytes: &[u8]) -> Result<HeightmapHeader, HeightmapError> {
    if bytes.len() < 40 {
        return Err(HeightmapError::Truncated);
    }
    let total_size = u32le(bytes, 4)?;
    if total_size as usize != bytes.len() {
        return Err(HeightmapError::SizeMismatch {
            declared: total_size,
            actual: bytes.len(),
        });
    }
    let heightmap_size = u32le(bytes, 8)?;
    let unit_size = u32le(bytes, 12)?;
    let sector_size_m = u32le(bytes, 16)?;
    if heightmap_size == 0 || unit_size == 0 || sector_size_m == 0 {
        return Err(HeightmapError::InvalidLayout(
            "heightmap size/unit/sector must be non-zero",
        ));
    }
    let string_bytes = &bytes[40..];
    let end = string_bytes
        .iter()
        .position(|b| *b == 0)
        .ok_or(HeightmapError::InvalidLayout("vegetation layer string not NUL-terminated"))?;
    Ok(HeightmapHeader {
        version_word: u32le(bytes, 0)?,
        total_size,
        heightmap_size,
        unit_size,
        sector_size_m,
        subdivisions: u32le(bytes, 20)?,
        height_scale: f32le(bytes, 24)?,
        water_level: f32le(bytes, 28)?,
        max_height: u32le(bytes, 32)?,
        reserved_word: u32le(bytes, 36)?,
        vegetation_layer: String::from_utf8_lossy(&string_bytes[..end]).into_owned(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pak::PakArchive;

    fn synthetic(total_len: usize, veg: &str) -> Vec<u8> {
        let mut b = vec![0u8; total_len];
        let put = |b: &mut [u8], off: usize, v: u32| b[off..off + 4].copy_from_slice(&v.to_le_bytes());
        put(&mut b, 0, 22);
        put(&mut b, 4, total_len as u32);
        put(&mut b, 8, 2048);
        put(&mut b, 12, 2);
        put(&mut b, 16, 64);
        put(&mut b, 20, 64);
        b[24..28].copy_from_slice(&0.015625f32.to_le_bytes());
        b[28..32].copy_from_slice(&98.0f32.to_le_bytes());
        put(&mut b, 32, 1024);
        b[40..40 + veg.len()].copy_from_slice(veg.as_bytes());
        b
    }

    #[test]
    fn synthetic_header_fields() {
        let bytes = synthetic(4096, "objects/natural/trees/palm_tree/palm_tree.cgf");
        let h = parse_heightmap_header(&bytes).unwrap();
        assert_eq!(h.version_word, 22);
        assert_eq!(h.total_size, 4096);
        assert_eq!(h.heightmap_size, 2048);
        assert_eq!(h.unit_size, 2);
        assert_eq!(h.sector_size_m, 64);
        assert_eq!(h.subdivisions, 64);
        assert!((h.height_scale - 0.015625).abs() < 1e-9);
        assert_eq!(h.water_level, 98.0);
        assert_eq!(h.max_height, 1024);
        assert_eq!(h.vegetation_layer, "objects/natural/trees/palm_tree/palm_tree.cgf");
    }

    #[test]
    fn error_cases_do_not_panic() {
        assert_eq!(parse_heightmap_header(&[]), Err(HeightmapError::Truncated));
        assert_eq!(parse_heightmap_header(&[0u8; 39]), Err(HeightmapError::Truncated));
        // Declared size mismatch.
        let mut bad = synthetic(4096, "veg");
        bad[4..8].copy_from_slice(&1234u32.to_le_bytes());
        assert!(matches!(
            parse_heightmap_header(&bad),
            Err(HeightmapError::SizeMismatch { declared: 1234, actual: 4096 })
        ));
        // Zero heightmap size.
        let mut bad = synthetic(4096, "veg");
        bad[8..12].copy_from_slice(&0u32.to_le_bytes());
        assert!(matches!(parse_heightmap_header(&bad), Err(HeightmapError::InvalidLayout(_))));
        // Unterminated vegetation string (fills to EOF).
        let mut bad = synthetic(200, "");
        for b in &mut bad[40..] {
            *b = b'a';
        }
        assert!(matches!(parse_heightmap_header(&bad), Err(HeightmapError::InvalidLayout(_))));
    }

    fn real_heightmap(level: &str) -> Option<Vec<u8>> {
        let pak_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join(format!("../../../extracted/game/Game/Levels/{level}/level.pak"));
        let bytes = std::fs::read(&pak_path).ok()?;
        let pak = PakArchive::open(bytes).ok()?;
        pak.extract("terrain/heightmap.dat").ok()
    }

    #[test]
    fn heightmap_matches_python_oracle() {
        // Independent differential: tools/heightmap_oracle.py
        // reimplements header/sections/afterB walk + leaf
        // height_at from the layout spec. Regenerate with
        // `python3 tools/heightmap_oracle.py`.
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../analysis/fixtures/heightmap_oracle.txt");
        let text = std::fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("heightmap fixture {}: {e}", path.display()));
        fn fnv(mut h: u64, bytes: &[u8]) -> u64 {
            for &b in bytes {
                h ^= b as u64;
                h = h.wrapping_mul(0x100000001B3);
            }
            h
        }
        fn name_hash<'a>(names: impl Iterator<Item = &'a String>) -> u64 {
            let mut h = 0xCBF29CE484222325u64;
            for n in names {
                h = fnv(h, n.as_bytes());
                h = fnv(h, &[0]);
            }
            h
        }
        let mut level: Option<String> = None;
        let mut data: Vec<u8> = Vec::new();
        let mut nodes: Vec<AfterBNode> = Vec::new();
        let mut samples = 0usize;
        for line in text.lines() {
            let t: Vec<&str> = line.split_whitespace().collect();
            if t.is_empty() {
                continue;
            }
            match t[0] {
                "level" => {
                    level = Some(t[1].to_string());
                    data = real_heightmap(t[1])
                        .unwrap_or_else(|| panic!("extracted game absent for {}", t[1]));
                    nodes = Vec::new();
                }
                "header" => {
                    let h = parse_heightmap_header(&data).unwrap();
                    let ints = |i: usize| t[i].parse::<u64>().unwrap();
                    assert_eq!(h.version_word as u64, ints(1), "version");
                    assert_eq!(h.total_size as u64, ints(2), "total_size");
                    assert_eq!(h.heightmap_size as u64, ints(3), "heightmap_size");
                    assert_eq!(h.unit_size as u64, ints(4), "unit_size");
                    assert_eq!(h.sector_size_m as u64, ints(5), "sector_size_m");
                    assert_eq!(h.subdivisions as u64, ints(6), "subdivisions");
                    assert!((h.height_scale - t[7].parse::<f32>().unwrap()).abs() < 1e-9, "height_scale");
                    assert!((h.water_level - t[8].parse::<f32>().unwrap()).abs() < 1e-6, "water_level");
                    assert_eq!(h.max_height as u64, ints(9), "max_height");
                    assert_eq!(h.reserved_word as u64, ints(10), "reserved");
                }
                "sections" => {
                    let s = parse_heightmap_sections(&data).unwrap();
                    assert_eq!(s.s1.len(), t[1].parse::<usize>().unwrap());
                    assert_eq!(s.a_records.len(), t[2].parse::<usize>().unwrap());
                    assert_eq!(s.b_records.len(), t[3].parse::<usize>().unwrap());
                    assert_eq!(s.after_b_offset, t[4].parse::<usize>().unwrap());
                    let hs = |names: &Vec<SectionRecord>| format!("{:016x}", name_hash(names.iter().map(|r| &r.name)));
                    assert_eq!(hs(&s.s1), t[5], "s1 name hash");
                    assert_eq!(hs(&s.a_records), t[6], "a name hash");
                    assert_eq!(hs(&s.b_records), t[7], "b name hash");
                }
                "nodes" => {
                    let s = parse_heightmap_sections(&data).unwrap();
                    nodes = parse_after_b_nodes(&data, s.after_b_offset).unwrap();
                    assert_eq!(nodes.len(), t[1].parse::<usize>().unwrap(), "node count");
                    assert_eq!(
                        after_b_stream_end(&data, s.after_b_offset),
                        t[2].parse::<usize>().unwrap(),
                        "stream end"
                    );
                    let mut h = 0xCBF29CE484222325u64;
                    for nd in &nodes {
                        h = fnv(h, &nd.offset.to_le_bytes());
                        for v in nd.min.iter().chain(nd.max.iter()) {
                            h = fnv(h, &v.to_bits().to_le_bytes());
                        }
                        h = fnv(h, &nd.samples_per_side.to_le_bytes());
                        h = fnv(h, &nd.u37.to_le_bytes());
                        for smp in &nd.samples {
                            h = fnv(h, &smp.to_le_bytes());
                        }
                    }
                    assert_eq!(format!("{h:016x}"), t[3], "node hash");
                }
                "sample" => {
                    let x: f32 = t[1].parse().unwrap();
                    let y: f32 = t[2].parse().unwrap();
                    let got = height_at(&nodes, x, y);
                    if t[3] == "none" {
                        assert!(got.is_none(), "sample ({x},{y}): oracle none, rust {got:?}");
                    } else {
                        let want: f32 = t[3].parse().unwrap();
                        let got = got.unwrap_or_else(|| panic!("sample ({x},{y}): oracle {want}, rust none"));
                        assert!(
                            (got - want).abs() <= 2e-3,
                            "sample ({x},{y}): rust {got} vs oracle {want}"
                        );
                    }
                    samples += 1;
                }
                other => panic!("unknown fixture line {other}"),
            }
        }
        let _ = level;
        assert_eq!(samples, 4800, "oracle sample count");
    }

    #[test]
    fn real_rasterized_grid_matches_height_at() {
        let Some(data) = real_heightmap("island") else {
            eprintln!("skipping rasterize differential: extracted game absent");
            return;
        };
        let sections = parse_heightmap_sections(&data).unwrap();
        let nodes = parse_after_b_nodes(&data, sections.after_b_offset).unwrap();
        // 1 km window at 4 m spacing (cell divides the 64 m sector).
        let (ox, oy, cell, w, d) = (2048.0f32, 2048.0f32, 4.0f32, 250usize, 250usize);
        let grid = rasterize_grid(&nodes, ox, oy, cell, w, d);
        let mut checked = 0usize;
        for iz in 0..d {
            for ix in 0..w {
                let x = ox + ix as f32 * cell;
                let y = oy + iz as f32 * cell;
                let g = grid[iz * w + ix];
                let Some(h) = height_at(&nodes, x, y) else {
                    assert!(g.is_nan(), "grid has value outside leaves");
                    continue;
                };
                assert!((g - h).abs() < 1e-3, "at ({x},{y}) grid {g} vs height_at {h}");
                checked += 1;
            }
        }
        assert_eq!(checked, 62_500);
    }

    #[test]
    fn real_island_and_core_headers_match_oracle() {
        if let Some(data) = real_heightmap("island") {
            let h = parse_heightmap_header(&data).unwrap();
            assert_eq!(h.version_word, 22);
            assert_eq!(h.total_size as usize, data.len());
            assert_eq!(h.heightmap_size, 4096);
            assert_eq!(h.unit_size, 2);
            assert_eq!(h.sector_size_m, 64);
            assert_eq!(h.subdivisions, 128);
            assert!((h.height_scale - 0.015625).abs() < 1e-9);
            assert_eq!(h.water_level, 100.0);
            assert_eq!(h.max_height, 1024);
            assert_eq!(h.reserved_word, 0);
            assert_eq!(
                h.vegetation_layer,
                "objects/natural/ground_plants/grass/frozen_nicegrass_green_m.cgf"
            );
        } else {
            eprintln!("skipping island differential: extracted game absent");
        }
        if let Some(data) = real_heightmap("core") {
            let h = parse_heightmap_header(&data).unwrap();
            assert_eq!(h.heightmap_size, 1024);
            assert_eq!(h.subdivisions, 32);
            assert!((h.height_scale - 0.00390625).abs() < 1e-9);
            assert_eq!(h.water_level, 16.0);
            assert_eq!(h.vegetation_layer, "");
        } else {
            eprintln!("skipping core differential: extracted game absent");
        }
    }

    fn synthetic_sections() -> Vec<u8> {
        // Layout: header(40) + S1(1024x332) + countA@340004 + zero@340008
        // + A(2x260) + sep0 + B(1x260) + 16 pad bytes.
        let total = 340_012 + 2 * 260 + 4 + 260 + 16;
        let mut b = vec![0u8; total];
        let put = |b: &mut [u8], off: usize, v: u32| b[off..off + 4].copy_from_slice(&v.to_le_bytes());
        put(&mut b, 0, 22);
        put(&mut b, 4, total as u32);
        put(&mut b, 8, 1024);
        put(&mut b, 12, 2);
        put(&mut b, 16, 64);
        put(&mut b, 20, 32);
        // S1 record 0 name + countA in last S1 tail word.
        b[40..40 + 11].copy_from_slice(b"veg/a.cgf\0x");
        put(&mut b, 340_004, 2);
        // A records at 340012: names + tails (last tail = B count 1).
        b[340_012..340_012 + 13].copy_from_slice(b"brush/a.cgf\0\0");
        let a1 = 340_012 + 260;
        b[a1..a1 + 13].copy_from_slice(b"brush/b.cgf\0\0");
        put(&mut b, a1 + 256, 1);
        // Separator zero already; B record.
        let bstart = a1 + 260 + 4;
        b[bstart..bstart + 12].copy_from_slice(b"veg/b.cgf\0\0\0");
        put(&mut b, bstart + 256, 5);
        b
    }

    #[test]
    fn synthetic_sections_parse() {
        let bytes = synthetic_sections();
        let s = parse_heightmap_sections(&bytes).unwrap();
        assert_eq!(s.s1.len(), 1024);
        assert_eq!(s.s1[0].name, "veg/a.cgf");
        assert!(s.s1[1].name.is_empty());
        assert_eq!(s.s1[0].tail_bytes.len(), 76);
        assert_eq!(s.count_a, 2);
        assert_eq!(s.a_records.len(), 2);
        assert_eq!(s.a_records[0].name, "brush/a.cgf");
        assert_eq!(s.b_records.len(), 1);
        assert_eq!(s.b_records[0].name, "veg/b.cgf");
        assert_eq!(s.after_b_offset, bytes.len() - 16);
        // Truncated file cannot hold S1.
        assert_eq!(parse_heightmap_sections(&bytes[..1000]), Err(HeightmapError::Truncated));
        // Absurd count_a is a typed error.
        let mut bad = synthetic_sections();
        bad[340_004..340_008].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(matches!(parse_heightmap_sections(&bad), Err(HeightmapError::InvalidLayout(_))));
    }

    #[test]
    fn real_sections_match_oracle() {
        if let Some(data) = real_heightmap("island") {
            let s = parse_heightmap_sections(&data).unwrap();
            assert_eq!(s.s1.len(), 1024);
            assert_eq!(s.s1[0].name, "objects/natural/ground_plants/grass/frozen_nicegrass_green_m.cgf");
            assert_eq!(s.s1.iter().filter(|r| !r.name.is_empty()).count(), 128);
            assert_eq!(s.count_a, 245);
            assert_eq!(s.a_records.len(), 245);
            assert_eq!(s.a_records[0].name, "objects/library/alien/alien_mountain/amountain_island.cgf");
            assert_eq!(s.b_records.len(), 100);
            assert_eq!(s.b_records[0].name, "objects/natural/ground_plants/small_leaves/small_leaves_white");
            assert_eq!(s.after_b_offset, 429_716);
        } else {
            eprintln!("skipping island sections differential: extracted game absent");
        }
        if let Some(data) = real_heightmap("core") {
            let s = parse_heightmap_sections(&data).unwrap();
            assert_eq!(s.s1.len(), 1024);
            assert!(s.s1.iter().all(|r| r.name.is_empty()));
            assert_eq!(s.count_a, 380);
            assert_eq!(s.b_records.len(), 84);
            assert_eq!(s.after_b_offset, 460_656);
        } else {
            eprintln!("skipping core sections differential: extracted game absent");
        }
        // Fleet variant (word9=1000): S1 at +44, 1000×260 B.
        if let Some(data) = real_heightmap("fleet") {
            let s = parse_heightmap_sections(&data).unwrap();
            assert_eq!(s.s1.len(), 1000);
            assert_eq!(s.s1[0].name, "Objects/library/Architecture/Fleet/heightmap3D.cgf");
            assert_eq!(s.count_a, 391);
            assert_eq!(s.a_records.len(), 391);
            assert_eq!(s.a_records[0].name, "objects/library/Architecture/Fleet/distant_island");
            // Node walk from the fleet after-B offset yields finite heights.
            let nodes = parse_after_b_nodes(&data, s.after_b_offset).unwrap();
            assert!(nodes.len() > 4096, "fleet nodes {}", nodes.len());
            let h = height_at(&nodes, 1024.0, 1024.0);
            assert!(h.map(|v| v.is_finite()).unwrap_or(false), "fleet height {h:?}");
        } else {
            eprintln!("skipping fleet sections differential: extracted game absent");
        }
    }

    fn synthetic_node_stream() -> Vec<u8> {
        // Node 0: internal, AABB (0,0,0)-(128,128,100), n=0, u37=1 (66 B).
        // Node 1: leaf n=3, AABB (0,0,10)-(64,64,20), minH=10, scale=0.001,
        // samples 0..9, u37=2 (41+18+24+2 = 85 B).
        let mut out = vec![0u8; 66 + 85];
        let put_f = |b: &mut [u8], off: usize, v: f32| b[off..off + 4].copy_from_slice(&v.to_le_bytes());
        let put_u = |b: &mut [u8], off: usize, v: u32| b[off..off + 4].copy_from_slice(&v.to_le_bytes());
        put_f(&mut out, 12, 128.0);
        put_f(&mut out, 16, 128.0);
        put_f(&mut out, 20, 100.0);
        put_u(&mut out, 37, 1);
        out[61..65].copy_from_slice(&[0x00, 0x05, 0x00, 0x00]);
        let b = 66;
        put_f(&mut out, b + 8, 10.0);
        put_f(&mut out, b + 12, 64.0);
        put_f(&mut out, b + 16, 64.0);
        put_f(&mut out, b + 20, 20.0);
        put_f(&mut out, b + 25, 10.0);
        put_f(&mut out, b + 29, 0.001);
        put_u(&mut out, b + 33, 3);
        put_u(&mut out, b + 37, 2);
        for i in 0..9u16 {
            out[b + 41 + i as usize * 2..b + 43 + i as usize * 2].copy_from_slice(&i.to_le_bytes());
        }
        out[b + 85 - 4..b + 85].copy_from_slice(&5u32.to_le_bytes()); // footer terminator
        out
    }

    #[test]
    fn synthetic_after_b_nodes_parse() {
        let bytes = synthetic_node_stream();
        let nodes = parse_after_b_nodes(&bytes, 0).unwrap();
        assert_eq!(nodes.len(), 2);
        assert_eq!(nodes[0].offset, 0);
        assert_eq!(nodes[0].max, [128.0, 128.0, 100.0]);
        assert_eq!(nodes[0].samples_per_side, 0);
        assert!(nodes[0].samples.is_empty());
        assert_eq!(nodes[1].offset, 66);
        assert_eq!(nodes[1].samples_per_side, 3);
        assert_eq!(nodes[1].samples, vec![0, 1, 2, 3, 4, 5, 6, 7, 8]);
        let h = nodes[1].decoded_heights();
        assert!((h[0] - 10.0).abs() < 1e-6);
        // Raw 4 masked to 0 by the SDK surface-type bits (& ~15).
        assert!((h[4] - 10.0).abs() < 1e-6);
        assert_eq!(parse_after_b_nodes(&bytes, 10_000), Err(HeightmapError::Truncated));
    }

    #[test]
    fn real_after_b_nodes_match_oracle() {
        if let Some(data) = real_heightmap("core") {
            let s = parse_heightmap_sections(&data).unwrap();
            let nodes = parse_after_b_nodes(&data, s.after_b_offset).unwrap();
            assert!(nodes.len() > 1000, "nodes={}", nodes.len());
            assert_eq!(nodes[0].min, [0.0, 0.0, 0.0]);
            assert_eq!(nodes[0].max, [2048.0, 2048.0, 16.0]);
            assert_eq!(nodes[0].samples_per_side, 0);
            assert_eq!(nodes[1].max, [1024.0, 1024.0, 16.0]);
            // First leaf's decoded heights stay inside its AABB z-range.
            let leaf = nodes.iter().find(|n| n.samples_per_side > 0).expect("core leaf");
            assert!(leaf.decoded_heights().iter().all(|h| *h >= leaf.min[2] - 0.01 && *h <= leaf.max[2] + 0.01));
        } else {
            eprintln!("skipping core afterB differential: extracted game absent");
        }
        if let Some(data) = real_heightmap("island") {
            let s = parse_heightmap_sections(&data).unwrap();
            let nodes = parse_after_b_nodes(&data, s.after_b_offset).unwrap();
            assert!(nodes.len() > 20000, "nodes={}", nodes.len());
            assert_eq!(nodes[0].max, [8192.0, 8192.0, 1024.0]);
            // Quadtree descent: whole-map root, then 4096 m and
            // 2048 m internal nodes at exact size-formula offsets.
            assert_eq!(nodes[1].offset, s.after_b_offset + 79);
            assert_eq!(nodes[1].max[0], 4096.0);
            assert_eq!(nodes[2].offset, s.after_b_offset + 158);
            assert_eq!(nodes[2].max[0], 2048.0);
            assert_eq!(nodes[3].offset, s.after_b_offset + 234);
            assert_eq!(nodes[3].max, [1024.0, 1024.0, 100.0]);
            // A full-resolution leaf decodes inside its AABB.
            let leaf = nodes.iter().find(|n| n.samples_per_side == 33).expect("island n=33 leaf");
            assert!(leaf.decoded_heights().iter().all(|h| *h >= leaf.min[2] - 0.01 && *h <= leaf.max[2] + 0.01));
        } else {
            eprintln!("skipping island afterB differential: extracted game absent");
        }
    }

    fn synthetic_leaf(min: [f32; 3], max: [f32; 3], samples: Vec<u16>, scale: f32) -> AfterBNode {
        let n = (samples.len() as f64).sqrt() as u32;
        AfterBNode {
            offset: 0,
            min,
            max,
            flag24: 0,
            min_height: min[2],
            height_scale: scale,
            samples_per_side: n,
            u37: 1,
            samples,
        }
    }

    #[test]
    fn synthetic_height_at_bilinear() {
        // Two 2x2 leaves sharing the edge x=64 (raw samples are
        // multiples of 16 so the SDK surface-bit mask is a no-op).
        let left = synthetic_leaf([0.0, 0.0, 10.0], [64.0, 64.0, 58.0], vec![0, 16, 32, 48], 1.0);
        let right = synthetic_leaf([64.0, 0.0, 10.0], [128.0, 64.0, 90.0], vec![32, 48, 64, 80], 1.0);
        let nodes = vec![left, right];
        // Column-major: index = x*n+y. Left leaf heights: (0,0)=10,(0,1)=26,(1,0)=42,(1,1)=58.
        assert_eq!(height_at(&nodes, 0.0, 0.0), Some(10.0));
        assert_eq!(height_at(&nodes, 32.0, 32.0), Some(34.0)); // center of left leaf
        // Shared edge x=64: left leaf right column (42,58 @y=0,64) vs right leaf left column (42,58): continuous.
        assert_eq!(height_at(&nodes, 64.0, 0.0), Some(42.0));
        assert_eq!(height_at(&nodes, 64.0, 64.0), Some(58.0));
        assert_eq!(height_at(&nodes, 128.0, 64.0), Some(90.0));
        assert_eq!(height_at(&nodes, -1.0, 64.0), None);
        assert_eq!(height_at(&nodes, 64.0, 65.0), None);
    }

    #[test]
    fn real_height_at_matches_leaves() {
        if let Some(data) = real_heightmap("island") {
            let s = parse_heightmap_sections(&data).unwrap();
            let nodes = parse_after_b_nodes(&data, s.after_b_offset).unwrap();
            // A full-resolution leaf: center sample reproduces exactly.
            let leaf = nodes.iter().find(|n| n.samples_per_side == 33).unwrap();
            let cx = (leaf.min[0] + leaf.max[0]) / 2.0;
            let cy = (leaf.min[1] + leaf.max[1]) / 2.0;
            let center_exact = leaf.min_height + (leaf.samples[16 * 33 + 16] & !15u16) as f32 * leaf.height_scale;
            let got = height_at(&nodes, cx, cy).unwrap();
            assert!((got - center_exact).abs() < 1e-4, "{got} vs {center_exact}");
            // Edge continuity: sample just inside both sides of this
            // leaf's right edge along its length; neighbor leaf must
            // agree to sub-centimetre mean (probe-verified property).
            let y_mid = cy;
            let h_in = height_at(&nodes, leaf.max[0] - 0.001, y_mid).unwrap();
            let h_edge = height_at(&nodes, leaf.max[0], y_mid).unwrap();
            assert!((h_edge - h_in).abs() < 0.5, "{h_edge} vs {h_in}");
            assert_eq!(height_at(&nodes, -100.0, -100.0), None);
        } else {
            eprintln!("skipping island height_at differential: extracted game absent");
        }
        if let Some(data) = real_heightmap("core") {
            let s = parse_heightmap_sections(&data).unwrap();
            let nodes = parse_after_b_nodes(&data, s.after_b_offset).unwrap();
            let leaf = nodes.iter().find(|n| n.samples_per_side > 0).unwrap();
            let cx = (leaf.min[0] + leaf.max[0]) / 2.0;
            let cy = (leaf.min[1] + leaf.max[1]) / 2.0;
            assert!(height_at(&nodes, cx, cy).is_some());
        } else {
            eprintln!("skipping core height_at differential: extracted game absent");
        }
    }

    fn veg_triple(buf: &mut Vec<u8>, x: f32, y: f32, z: f32) {
        buf.extend_from_slice(&x.to_le_bytes());
        buf.extend_from_slice(&y.to_le_bytes());
        buf.extend_from_slice(&z.to_le_bytes());
    }

    #[test]
    fn vegetation_instances_synthetic_runs_and_headers() {
        // Sector: 24B header {count=4, 0, f32 700, 0, f32 800,
        // packed} + 4 triples. Header float slots use values
        // >600 so header-internal triples are implausible as
        // positions (as in real headers, whose floats we saw at
        // 8.089/14.48/35.04 — small values that DO form plausible
        // shifted triples occasionally; the lead-tolerant
        // capture handles those).
        let mut buf = vec![0xFFu8; 24];
        let hdr_at = buf.len();
        for w in [4u32, 0, 700.0f32.to_bits(), 0, 800.0f32.to_bits(), 0x0001_0005] {
            buf.extend_from_slice(&w.to_le_bytes());
        }
        assert_eq!(hdr_at, 24);
        for k in 0..4 {
            veg_triple(&mut buf, 100.0 + k as f32, 200.0, 101.0);
        }
        // Headerless run of 5 triples after garbage bytes.
        buf.extend_from_slice(&[0xAA; 7]);
        let run2_start = buf.len();
        for k in 0..5 {
            veg_triple(&mut buf, 500.0, 600.0 + k as f32, 90.0);
        }
        // Short run of 3 must be excluded.
        buf.extend_from_slice(&[0xBB; 5]);
        for _k in 0..3 {
            veg_triple(&mut buf, 700.0, 700.0, 50.0);
        }
        let _ = run2_start;
        let inst = vegetation_instances(&buf, 8192.0);
        // The headed sector's 4 designed instances carry the
        // captured header; headerless designed instances follow.
        // (Misaligned rescans may add spurious runs — the
        // extractor is a documented heuristic, so assert on the
        // headed subset and presence, not an exact total.)
        let headed: Vec<_> = inst.iter().filter(|i| i.header.is_some()).collect();
        assert_eq!(headed.len(), 4, "exactly the designed sector instances");
        assert_eq!(headed[0].position, [100.0, 200.0, 101.0]);
        assert_eq!(headed[3].position, [103.0, 200.0, 101.0]);
        let hdr = headed[0].header.expect("sector header captured");
        assert_eq!(hdr[0], 4);
        assert_eq!(f32::from_bits(hdr[2]), 700.0);
        assert_eq!(f32::from_bits(hdr[4]), 800.0);
        assert_eq!(hdr[5], 0x0001_0005);
        assert!(inst.len() >= 9, "4 headed + 5 headerless designed instances present");
        assert!(
            inst.iter().any(|i| i.position == [500.0, 604.0, 90.0]),
            "last headerless designed instance present"
        );
        // Empty tail -> no instances, no panic.
        assert!(vegetation_instances(&[], 8192.0).is_empty());
        assert!(vegetation_instances(&[0u8; 64], 8192.0).is_empty());
    }

    #[test]
    fn vegetation_sector_walk_first_block_island() {
        // Sector format (measured): 24-byte header {u32 count,
        // u32/f32 fields, u32 packed} + count x 12-byte f32
        // position triples + 43-byte footer starting with a
        // small word (13 in 91/92 walked sectors). The walk
        // holds from the first sector header (tail+204) for 92
        // sectors / 4,696 instances, then the stream switches
        // to a packed-only block (format unresolved).
        let Some(data) = real_heightmap("island") else {
            eprintln!("skipping island sector-walk differential: extracted game absent");
            return;
        };
        let sections = parse_heightmap_sections(&data).unwrap();
        let end = after_b_stream_end(&data, sections.after_b_offset);
        let tail = &data[end..];
        let plausible = |off: usize| -> bool {
            let Some([x, y, z]) = triple_at(tail, off) else { return false };
            !(x == 0.0 && y == 0.0 && z == 0.0)
                && (0.0..=8192.0).contains(&x)
                && (0.0..=8192.0).contains(&y)
                && (-50.0..=600.0).contains(&z)
                && ![x, y, z].iter().any(|v| *v != 0.0 && v.abs() < 1e-6)
        };
        fn triple_at(tail: &[u8], off: usize) -> Option<[f32; 3]> {
            let b = tail.get(off..off.checked_add(12)?)?;
            Some([
                f32::from_le_bytes([b[0], b[1], b[2], b[3]]),
                f32::from_le_bytes([b[4], b[5], b[6], b[7]]),
                f32::from_le_bytes([b[8], b[9], b[10], b[11]]),
            ])
        }
        let mut pos = 204usize;
        let mut sectors = 0usize;
        let mut instances = 0usize;
        while pos + 24 <= tail.len() {
            let cnt = u32::from_le_bytes([tail[pos], tail[pos + 1], tail[pos + 2], tail[pos + 3]]) as usize;
            if cnt == 0 || cnt > 5000 || pos + 24 + cnt * 12 + 43 > tail.len() {
                break;
            }
            let bad = (0..cnt).filter(|k| !plausible(pos + 24 + k * 12)).count();
            if bad > (cnt / 4).max(2) {
                break;
            }
            sectors += 1;
            instances += cnt;
            pos += 24 + cnt * 12 + 43;
        }
        assert_eq!(sectors, 92, "walked sectors before format switch");
        assert_eq!(instances, 4696);
    }

    #[test]
    fn field32_view_distance_formula_real() {
        // field32 == 0.3 * byte40 * bboxDiagonal for types 1/12
        // (and 14 in the Python oracle) — byte40 in {35,40,60,100,
        // 150,250} island-wide, relative error at float rounding.
        let Some(data) = real_heightmap("island") else {
            eprintln!("skipping field32 differential: extracted game absent");
            return;
        };
        let sections = parse_heightmap_sections(&data).unwrap();
        let end = after_b_stream_end(&data, sections.after_b_offset);
        let tail = &data[end..];
        let diag = |a: [f32; 3], b: [f32; 3]| {
            ((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2) + (b[2] - a[2]).powi(2)).sqrt()
        };
        let mut checked = 0usize;
        for o in vegetation_static_objects(tail).expect("walk reaches EOF") {
            let pred = 0.3 * o.byte40 as f32 * diag(o.bbox_min, o.bbox_max);
            assert!(
                (o.field32 - pred).abs() <= pred * 1e-5 + 1e-3,
                "type1 field32 {} pred {}",
                o.field32,
                pred
            );
            checked += 1;
        }
        for s in vegetation_strip_patches(tail).expect("walk reaches EOF") {
            let pred = 0.3 * s.byte40 as f32 * diag(s.bbox_min, s.bbox_max);
            assert!(
                (s.field32 - pred).abs() <= pred * 1e-5 + 1e-3,
                "type12 field32 {} pred {}",
                s.field32,
                pred
            );
            checked += 1;
        }
        assert_eq!(checked, 1774 + 24);
    }

    #[test]
    fn vegetation_octree_synthetic_walk() {
        // Garbage prefix, then one leaf node (bbox min (10,20,30))
        // with two type-2 records (62B each). Record positions
        // are WORLD absolute (node bbox is not added).
        let mut buf = vec![0xEEu8; 10];
        let rec = |pos: [f32; 3], scale: f32, ty: u8, flags: u32| -> Vec<u8> {
            let mut r = vec![0u8; 62];
            r[0..4].copy_from_slice(&2u32.to_le_bytes());
            // +4 = bbox min (distinct from m_vPos to pin the field).
            for (i, v) in pos.iter().enumerate() {
                r[4 + i * 4..8 + i * 4].copy_from_slice(&(v + 100.0).to_le_bytes());
            }
            // +43 = m_vPos (SDK SVegetationChunk).
            for (i, v) in pos.iter().enumerate() {
                r[43 + i * 4..47 + i * 4].copy_from_slice(&v.to_le_bytes());
            }
            r[61] = 128;
            r[0x24..0x28].copy_from_slice(&flags.to_le_bytes());
            r[32..36].copy_from_slice(&56.32f32.to_le_bytes());
            r[40] = 100;
            r[0x37..0x3b].copy_from_slice(&scale.to_le_bytes());
            r[0x3b] = ty;
            r
        };
        let r1 = rec([1.0, 2.0, 3.0], 1.5, 9, 2052);
        let r2 = rec([4.0, 5.0, 6.0], 2.0, 49, 2060);
        let mut node = Vec::new();
        node.extend_from_slice(&2u32.to_le_bytes());
        for v in [10.0f32, 20.0, 30.0, 74.0, 84.0, 94.0] {
            node.extend_from_slice(&v.to_le_bytes());
        }
        node.extend_from_slice(&124u32.to_le_bytes());
        node.push(0);
        assert_eq!(node.len(), 33);
        buf.extend_from_slice(&node);
        buf.extend_from_slice(&r1);
        buf.extend_from_slice(&r2);
        let inst = vegetation_octree_instances(&buf).expect("walk reaches EOF");
        assert_eq!(inst.len(), 2);
        assert_eq!(inst[0].position, [1.0, 2.0, 3.0]);
        assert_eq!(inst[0].bbox_min, [101.0, 102.0, 103.0]);
        assert_eq!(inst[0].angle, 128);
        assert!((inst[0].yaw - (128.0f32 * (360.0 / 255.0)).to_radians()).abs() < 1e-6);
        assert_eq!(inst[0].scale, 1.5);
        assert_eq!(inst[0].type_idx, 9);
        assert_eq!(inst[0].flags24, 2052);
        assert!((inst[0].field32 - 56.32).abs() < 0.01);
        assert_eq!(inst[0].byte40, 100);
        assert_eq!(inst[1].position, [4.0, 5.0, 6.0]);
        assert_eq!(inst[1].type_idx, 49);
        // No valid walk in pure garbage.
        assert!(vegetation_octree_instances(&[0xEEu8; 128]).is_none());
        assert!(vegetation_octree_instances(&[]).is_none());
    }

    #[test]
    fn vegetation_octree_real_island_and_core() {
        for (level, min_count) in [("island", 30_000usize), ("core", 0usize)] {
            let Some(data) = real_heightmap(level) else {
                eprintln!("skipping {level} octree differential: extracted game absent");
                continue;
            };
            let sections = parse_heightmap_sections(&data).unwrap();
            let end = after_b_stream_end(&data, sections.after_b_offset);
            let inst = vegetation_octree_instances(&data[end..])
                .unwrap_or_else(|| panic!("{level}: octree walk must reach EOF"));
            eprintln!("{level} octree instances: {}", inst.len());
            assert!(inst.len() >= min_count, "{level}: {} instances", inst.len());
            if level == "island" {
                // First leaf's first instance: m_vPos at +43 is
                // (30.406, 49.188, 79.114); its bboxMin (+4) is
                // (27.144, 45.925, 78.863) — SDK field fix pinned.
                let known = inst.iter().any(|i| {
                    (i.position[0] - 30.406).abs() < 0.5
                        && (i.position[1] - 49.188).abs() < 0.5
                        && (i.position[2] - 79.114).abs() < 0.5
                        && (i.bbox_min[0] - 27.144).abs() < 0.5
                });
                assert!(known, "known octree instance present");
                // World semantics: ~19.4k instances fall in the
                // spawn patch (±1030 m of CE (1449,2111)); the
                // old node_min-add decode placed 0 there.
                let in_patch = inst
                    .iter()
                    .filter(|i| (i.position[0] - 1449.0).abs() <= 1030.0 && (i.position[1] - 2111.0).abs() <= 1030.0)
                    .count();
                assert!(in_patch > 15_000, "in-patch typed instances {in_patch}");
                let type9 = inst.iter().filter(|i| i.type_idx == 9).count();
                assert!(type9 > 1000, "type9 (bigpatch grass) count {type9}");
            }
        }
    }

    #[test]
    fn vegetation_clouds_synthetic_and_real() {
        // Two 71B type-14 records followed by a dummy octree header.
        let mut buf = vec![0xEEu8; 9];
        for k in 0..2 {
            let mut r = vec![0u8; 71];
            r[0..4].copy_from_slice(&14u32.to_le_bytes());
            for (i, v) in [100.0f32 + k as f32, 200.0, 300.0].iter().enumerate() {
                r[4 + i * 4..8 + i * 4].copy_from_slice(&v.to_le_bytes());
            }
            for (i, v) in [400.0f32, 500.0 - k as f32, 600.0].iter().enumerate() {
                r[43 + i * 4..47 + i * 4].copy_from_slice(&v.to_le_bytes());
            }
            r[67..71].copy_from_slice(&(12 + k as i32).to_le_bytes());
            buf.extend_from_slice(&r);
        }
        let octree_start = buf.len();
        buf.extend_from_slice(&2u32.to_le_bytes());
        buf.extend_from_slice(&[0u8; 64]);
        let clouds = vegetation_clouds(&buf, octree_start);
        assert_eq!(clouds.len(), 2);
        assert_eq!(clouds[0].a, [100.0, 200.0, 300.0]);
        assert_eq!(clouds[0].b, [400.0, 500.0, 600.0]);
        assert_eq!(clouds[0].material_idx, 12);
        assert_eq!(clouds[1].material_idx, 13);
        assert!(vegetation_clouds(&buf, 4).is_empty());

        // Real island: 27 clouds ending exactly at the octree start.
        let Some(data) = real_heightmap("island") else {
            eprintln!("skipping island cloud differential: extracted game absent");
            return;
        };
        let sections = parse_heightmap_sections(&data).unwrap();
        let end = after_b_stream_end(&data, sections.after_b_offset);
        let tail = &data[end..];
        let start = vegetation_octree_start(tail).expect("octree start found");
        assert_eq!(start, 64594, "measured octree start");
        let clouds = vegetation_clouds(tail, start);
        assert_eq!(clouds.len(), 27);
        assert!((clouds[0].a[0] - -1451.0).abs() < 0.5, "cloud0 a.x {}", clouds[0].a[0]);
        assert!((clouds[0].b[2] - 1225.7).abs() < 0.5, "cloud0 b.z {}", clouds[0].b[2]);
        assert_eq!(clouds[0].material_idx, 12);
        assert_eq!(clouds[1].material_idx, 13);
    }

    #[test]
    fn vegetation_static_objects_synthetic_and_real() {
        // Synthetic: one leaf node, payload = one type-1 record
        // with a 90°-about-Z rotation scaled 2×.
        let mut rec = vec![0u8; 132];
        rec[0..4].copy_from_slice(&1u32.to_le_bytes());
        let put3 = |r: &mut Vec<u8>, off: usize, v: [f32; 3]| {
            for (i, x) in v.iter().enumerate() {
                r[off + i * 4..off + i * 4 + 4].copy_from_slice(&x.to_le_bytes());
            }
        };
        let putf = |r: &mut Vec<u8>, off: usize, v: f32| {
            r[off..off + 4].copy_from_slice(&v.to_le_bytes());
        };
        put3(&mut rec, 4, [90.0, 190.0, 40.0]); // bbox min (world)
        put3(&mut rec, 16, [110.0, 210.0, 60.0]); // bbox max
        putf(&mut rec, 32, 383.0);
        rec[36..40].copy_from_slice(&1064u32.to_le_bytes());
        rec[40] = 100;
        rec[41] = 100;
        put3(&mut rec, 43, [100.0, 200.0, 50.0]); // position
        // 3x4 at +71: rows (0,2,0),( -2,0,0),(0,0,2) + translation
        put3(&mut rec, 71, [0.0, 2.0, 0.0]);
        put3(&mut rec, 87, [-2.0, 0.0, 0.0]);
        put3(&mut rec, 103, [0.0, 0.0, 2.0]);
        rec[119..123].copy_from_slice(&17i32.to_le_bytes());
        rec[127..131].copy_from_slice(&1i32.to_le_bytes());
        let mut buf = Vec::new();
        buf.extend_from_slice(&2u32.to_le_bytes());
        for v in [0.0f32, 0.0, 0.0, 64.0, 64.0, 64.0] {
            buf.extend_from_slice(&v.to_le_bytes());
        }
        buf.extend_from_slice(&132u32.to_le_bytes());
        buf.push(0);
        buf.extend_from_slice(&rec);
        let objs = vegetation_static_objects(&buf).expect("walk reaches EOF");
        assert_eq!(objs.len(), 1);
        let o = objs[0];
        assert_eq!(o.bbox_min, [90.0, 190.0, 40.0]);
        assert_eq!(o.position, [100.0, 200.0, 50.0]);
        assert_eq!(o.rotation_rows, [[0.0, 1.0, 0.0], [-1.0, 0.0, 0.0], [0.0, 0.0, 1.0]]);
        assert_eq!(o.scale, 2.0);
        assert_eq!(o.field32, 383.0);
        assert_eq!(o.flags36, 1064);
        assert_eq!(o.material_idx, 17);
        assert_eq!(o.model_idx, 1);

        // Real island: 1,774 static objects; pinned fields from
        // the Python oracle (first record = kuanti hull pair).
        let Some(data) = real_heightmap("island") else {
            eprintln!("skipping island static-object differential: extracted game absent");
            return;
        };
        let sections = parse_heightmap_sections(&data).unwrap();
        let end = after_b_stream_end(&data, sections.after_b_offset);
        let objs = vegetation_static_objects(&data[end..]).expect("octree walk reaches EOF");
        assert_eq!(objs.len(), 1774);
        assert_eq!(objs[0].model_idx, 1);
        assert_eq!(objs[0].material_idx, 17);
        assert!((objs[0].position[0] - 702.902).abs() < 0.01);
        assert!((objs[0].field32 - 5622.664).abs() < 0.01);
        assert_eq!(sections.a_records.len(), 245);
        assert_eq!(sections.b_records.len(), 100);
        assert!(sections.a_records[1].name.contains("kuanti_hull"));
        assert!(objs.iter().all(|o| o.model_idx >= 0 && (o.model_idx as usize) < sections.a_records.len()));
        assert!(objs.iter().all(|o| o.material_idx >= 0 && (o.material_idx as usize) < sections.b_records.len()));
        assert!(objs.iter().all(|o| o.scale > 0.0));
        assert!(objs.iter().all(|o| (0..3).all(|i| o.bbox_max[i] >= o.bbox_min[i])));
        let unit = |v: [f32; 3]| (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
        assert!(objs.iter().all(|o| o.rotation_rows.iter().all(|r| (unit(*r) - 1.0).abs() < 0.01)));
    }

    #[test]
    fn vegetation_strip_patches_synthetic_and_real() {
        // Synthetic: one leaf node, payload = one type-12 record
        // (count=2) with identity rotation at (10,20,30).
        let mut rec = vec![0u8; 155 + 2 * 12];
        rec[0..4].copy_from_slice(&12u32.to_le_bytes());
        let put3 = |r: &mut Vec<u8>, off: usize, v: [f32; 3]| {
            for (i, x) in v.iter().enumerate() {
                r[off + i * 4..off + i * 4 + 4].copy_from_slice(&x.to_le_bytes());
            }
        };
        let putf = |r: &mut Vec<u8>, off: usize, v: f32| {
            r[off..off + 4].copy_from_slice(&v.to_le_bytes());
        };
        put3(&mut rec, 4, [0.0, 10.0, 29.0]);
        put3(&mut rec, 16, [20.0, 30.0, 31.0]);
        putf(&mut rec, 32, 1311.93);
        rec[40] = 35;
        rec[41] = 100;
        rec[43..47].copy_from_slice(&0xc377e53bu32.to_le_bytes());
        // 3x4 at +47: identity rows, translation (10,20,30) at +59/+75/+91
        put3(&mut rec, 47, [1.0, 0.0, 0.0]);
        putf(&mut rec, 59, 10.0);
        put3(&mut rec, 63, [0.0, 1.0, 0.0]);
        putf(&mut rec, 75, 20.0);
        put3(&mut rec, 79, [0.0, 0.0, 1.0]);
        putf(&mut rec, 91, 30.0);
        rec[95..99].copy_from_slice(&2u32.to_le_bytes());
        putf(&mut rec, 99, 1.0);
        putf(&mut rec, 103, 0.5);
        rec[107..111].copy_from_slice(&19i32.to_le_bytes());
        putf(&mut rec, 111, 6.0);
        put3(&mut rec, 155, [11.0, 21.0, 30.0]);
        put3(&mut rec, 167, [12.0, 22.0, 30.5]);
        let mut buf = Vec::new();
        buf.extend_from_slice(&2u32.to_le_bytes());
        for v in [0.0f32, 0.0, 0.0, 64.0, 64.0, 64.0] {
            buf.extend_from_slice(&v.to_le_bytes());
        }
        buf.extend_from_slice(&(rec.len() as u32).to_le_bytes());
        buf.push(0);
        buf.extend_from_slice(&rec);
        let strips = vegetation_strip_patches(&buf).expect("walk reaches EOF");
        assert_eq!(strips.len(), 1);
        let s = &strips[0];
        assert_eq!(s.position, [10.0, 20.0, 30.0]);
        assert_eq!(s.word43, 0xc377e53b);
        assert_eq!(s.material_idx, 19);
        assert_eq!(s.entries, vec![[11.0, 21.0, 30.0], [12.0, 22.0, 30.5]]);
        assert_eq!(s.tail111[0], 6.0);

        // Real island: 24 strips, all material 19, counts 40×20
        // + 44×4 = 976 entries; first record pinned from oracle.
        let Some(data) = real_heightmap("island") else {
            eprintln!("skipping island strip differential: extracted game absent");
            return;
        };
        let sections = parse_heightmap_sections(&data).unwrap();
        let end = after_b_stream_end(&data, sections.after_b_offset);
        let strips = vegetation_strip_patches(&data[end..]).expect("octree walk reaches EOF");
        assert_eq!(strips.len(), 24);
        assert!(strips.iter().all(|s| s.material_idx == 19));
        assert!(sections.b_records[19].name.contains("water_wave_for_ocean_island"));
        assert_eq!(strips.iter().map(|s| s.entries.len()).sum::<usize>(), 976);
        assert_eq!(strips.iter().filter(|s| s.entries.len() == 40).count(), 20);
        assert_eq!(strips.iter().filter(|s| s.entries.len() == 44).count(), 4);
        let s0 = &strips[0];
        assert!((s0.bbox_min[0] - 853.395).abs() < 0.01);
        assert!((s0.position[0] - 864.622).abs() < 0.01);
        assert!((s0.field32 - 1311.934).abs() < 0.01);
        assert_eq!(s0.byte40, 35);
        assert_eq!(s0.word43, 0xc377e53b);
        assert_eq!(s0.tail111, [6.0, 1.0, 12.0, 2.0, 5.0, 1.0, 0.5, -1.0, -1.0, 0.0, 1.0]);
        assert!((s0.entries[0][0] - 862.043).abs() < 0.01);
        // Decompiled CWaterWaveRenderNode setter semantics:
        // word43 is the registry id (obj+0x38 map key) — unique
        // per record; tail111 maps to floats 3..13 of the
        // 56-byte tail struct (trailing [-1,-1,0,1] matches the
        // constructor presets on all 24 records).
        let mut ids: Vec<u32> = strips.iter().map(|s| s.word43).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), 24, "word43 ids unique");
        assert!(strips.iter().all(|s| s.tail111[7..11] == [-1.0, -1.0, 0.0, 1.0]));
        assert!(strips.iter().all(|s| s.field99 == 1.0 && s.field103 == 0.5));
        // Planar: row 3 of every matrix is (0,0,1).
        assert!(strips.iter().all(|s| s.matrix47[2][0].abs() < 1e-6 && s.matrix47[2][1].abs() < 1e-6 && (s.matrix47[2][2] - 1.0).abs() < 1e-6));
    }

    #[test]
    fn vegetation_decals_synthetic_and_real() {
        // Synthetic: one leaf node, payload = one type-9 record.
        let mut rec = vec![0u8; 115];
        rec[0..4].copy_from_slice(&9u32.to_le_bytes());
        let put3 = |r: &mut Vec<u8>, off: usize, v: [f32; 3]| {
            for (i, x) in v.iter().enumerate() {
                r[off + i * 4..off + i * 4 + 4].copy_from_slice(&x.to_le_bytes());
            }
        };
        put3(&mut rec, 4, [10.0, 20.0, 30.0]); // bbox min
        put3(&mut rec, 16, [18.0, 28.0, 34.0]); // bbox max
        put3(&mut rec, 47, [14.0, 24.0, 32.0]); // center
        put3(&mut rec, 71, [1.0, 0.0, 0.0]); // right
        put3(&mut rec, 83, [0.0, 1.0, 0.0]); // up
        put3(&mut rec, 95, [0.0, 0.0, 1.0]); // normal
        rec[111] = 42;
        let mut buf = Vec::new();
        buf.extend_from_slice(&2u32.to_le_bytes());
        for v in [0.0f32, 0.0, 0.0, 64.0, 64.0, 64.0] {
            buf.extend_from_slice(&v.to_le_bytes());
        }
        buf.extend_from_slice(&115u32.to_le_bytes());
        buf.push(0);
        buf.extend_from_slice(&rec);
        let decals = vegetation_decals(&buf).expect("walk reaches EOF");
        assert_eq!(decals.len(), 1);
        assert_eq!(decals[0].center, [14.0, 24.0, 32.0]);
        assert_eq!(decals[0].right, [1.0, 0.0, 0.0]);
        assert_eq!(decals[0].half, [4.0, 4.0]);
        assert_eq!(decals[0].material_byte, 42);

        // Real island: 1,101 decals; first sampled fields pinned
        // from the Python oracle (center/basis/unit checks).
        let Some(data) = real_heightmap("island") else {
            eprintln!("skipping island decal differential: extracted game absent");
            return;
        };
        let sections = parse_heightmap_sections(&data).unwrap();
        let end = after_b_stream_end(&data, sections.after_b_offset);
        let decals = vegetation_decals(&data[end..]).expect("octree walk reaches EOF");
        assert_eq!(decals.len(), 1101);
        let unit = |v: [f32; 3]| (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
        assert!(decals.iter().all(|d| (unit(d.right) - 1.0).abs() < 0.05));
        assert!(decals.iter().all(|d| (unit(d.up) - 1.0).abs() < 0.05));
        assert!(decals.iter().all(|d| (unit(d.normal) - 1.0).abs() < 0.05));
        assert!(decals.iter().all(|d| d.half[0] > 0.0 && d.half[1] > 0.0));
    }

    #[test]
    fn vegetation_instances_real_island_and_core() {
        for (level, extent, min_count) in [("island", 8192.0f32, 5_000usize), ("core", 2048.0, 1usize)] {
            let Some(data) = real_heightmap(level) else {
                eprintln!("skipping {level} vegetation differential: extracted game absent");
                continue;
            };
            let sections = parse_heightmap_sections(&data).unwrap();
            let end = after_b_stream_end(&data, sections.after_b_offset);
            assert!(end < data.len(), "{level}: tail must exist");
            let inst = vegetation_instances(&data[end..], extent);
            eprintln!("{level} vegetation instances: {}", inst.len());
            assert!(inst.len() >= min_count, "{level}: {} instances", inst.len());
            assert!(
                inst.iter().all(|i| (0.0..=extent).contains(&i.position[0])
                    && (0.0..=extent).contains(&i.position[1])
                    && (-50.0..=600.0).contains(&i.position[2])),
                "{level}: all positions in bounds (by construction)"
            );
            if level == "island" {
                // Known dense grass patch instance (Python-oracle verified).
                let known = inst.iter().any(|i| {
                    (i.position[0] - 1313.874).abs() < 0.01
                        && (i.position[1] - 3132.146).abs() < 0.01
                });
                assert!(known, "known island instance (1313.87, 3132.15) present");
                let headed = inst.iter().filter(|i| i.header.is_some()).count();
                eprintln!("island headed instances: {headed}");
                assert!(headed > 0, "some sectors carry captured headers");
                assert!(inst.len() < 20_000, "tightened plausibility keeps count honest: {}", inst.len());
            }
            if level == "core" {
                // Core's tail is the Voxel section; ground-cover
                // triples are essentially absent (empty veg layer).
                assert!(inst.len() <= 100, "core: {} instances", inst.len());
            }
        }
    }
}
