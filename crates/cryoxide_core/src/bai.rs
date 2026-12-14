//! CryEngine `.bai` navigation data: areas section parser.
//!
//! Reverse-engineered from the extracted island level archive
//! (`areasmission0.bai`, oracle walks in Python): an 8-byte
//! header `{u32 word0, u32 count}` followed by `count` records
//! of `{u32 name_len, name, u32 point_count, points: f32x3 *
//! point_count}`. The walk lands exactly on the section end
//! (316031 of 366142 bytes); the following navigation-modifier
//! section is parsed by `parse_navigation_modifiers` — later
//! sections have different record layouts and are not parsed
//! here — `section_end` reports where they begin.

use std::fmt;

#[derive(Debug, Clone, PartialEq)]
pub struct BaiArea {
    pub name: String,
    pub points: Vec<[f32; 3]>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AreasFile {
    /// Header word0 (18 in the island sample; semantics unpinned).
    pub header_word0: u32,
    pub areas: Vec<BaiArea>,
    /// Byte offset where the parsed section ends (next section
    /// begins here; may equal file length).
    pub section_end: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BaiError {
    Truncated,
    InvalidLayout(&'static str),
}

impl fmt::Display for BaiError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Truncated => write!(f, "truncated bai data"),
            Self::InvalidLayout(m) => write!(f, "invalid bai layout: {m}"),
        }
    }
}

impl std::error::Error for BaiError {}

const MAX_NAME_LEN: u32 = 65536;
const MAX_POINTS: u32 = 1_000_000;

fn u32le(b: &[u8], off: usize) -> Result<u32, BaiError> {
    let s = b.get(off..off + 4).ok_or(BaiError::Truncated)?;
    Ok(u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

fn f32le(b: &[u8], off: usize) -> Result<f32, BaiError> {
    Ok(f32::from_bits(u32le(b, off)?))
}

pub fn parse_areas(bytes: &[u8]) -> Result<AreasFile, BaiError> {
    if bytes.len() < 8 {
        return Err(BaiError::Truncated);
    }
    let header_word0 = u32le(bytes, 0)?;
    let count = u32le(bytes, 4)?;
    if count > 1_000_000 {
        return Err(BaiError::InvalidLayout("area count too large"));
    }
    let mut areas = Vec::with_capacity(count as usize);
    let mut pos = 8usize;
    for _ in 0..count {
        let name_len = u32le(bytes, pos)? as usize;
        if name_len > MAX_NAME_LEN as usize {
            return Err(BaiError::InvalidLayout("area name too long"));
        }
        let name_start = pos + 4;
        let name_end = name_start.checked_add(name_len).ok_or(BaiError::Truncated)?;
        let name_bytes = bytes.get(name_start..name_end).ok_or(BaiError::Truncated)?;
        let name = String::from_utf8_lossy(name_bytes).into_owned();
        let point_count = u32le(bytes, name_end)?;
        if point_count > MAX_POINTS {
            return Err(BaiError::InvalidLayout("area point count too large"));
        }
        let points_start = name_end + 4;
        let points_end = points_start
            .checked_add(point_count as usize * 12)
            .ok_or(BaiError::Truncated)?;
        if points_end > bytes.len() {
            return Err(BaiError::Truncated);
        }
        let mut points = Vec::with_capacity(point_count as usize);
        for i in 0..point_count as usize {
            let o = points_start + i * 12;
            points.push([f32le(bytes, o)?, f32le(bytes, o + 4)?, f32le(bytes, o + 8)?]);
        }
        areas.push(BaiArea { name, points });
        pos = points_end;
    }
    Ok(AreasFile { header_word0, areas, section_end: pos })
}

/// One record of the unified navigation section following the
/// areas section. Post-name layout (42 bytes before the
/// points): 4 u32 header words (word0 is a type-like word: 0
/// for `AINavigationModifier*` records, 1–6 for others;
/// type-0 records carry `(0, 0, 2|3, 0)` in samples), a zero
/// byte, 4 f32 params (in every walked record — island, core,
/// mine — `params[2] - params[3] == params[0]` within f32
/// error; semantics beyond that relation unpinned), a u32
/// that is the sequential record index within the section
/// (0, 1, 2, …), a flag byte (0 except two mine records),
/// then the u32 point count and f32x3 points in file order.
#[derive(Debug, Clone, PartialEq)]
pub struct NavigationModifier {
    pub name: String,
    pub header_words: [u32; 4],
    pub byte16: u8,
    pub params: [f32; 4],
    pub word33: u32,
    pub byte37: u8,
    pub points: Vec<[f32; 3]>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct NavigationModifiersFile {
    /// Leading u32 of the section (19 on island/core, 55/78/48
    /// on mine/ice/harbor; semantics unpinned — not the walked
    /// modifier count in general).
    pub section_word: u32,
    pub modifiers: Vec<NavigationModifier>,
    /// Offset (relative to the slice start) where parsing
    /// stopped: the first following record whose name does not
    /// start with `AINavigationModifier`, or EOF. May be less
    /// than `bytes.len()` when further sections follow.
    pub section_end: usize,
}

/// Parse one record of the unified navigation section at
/// `pos`; returns the record and the offset just past it.
fn parse_nav_record(bytes: &[u8], pos: usize) -> Result<(NavigationModifier, usize), BaiError> {
    let name_len = u32le(bytes, pos)? as usize;
    if name_len > MAX_NAME_LEN as usize {
        return Err(BaiError::InvalidLayout("nav record name too long"));
    }
    let name_start = pos + 4;
    let name_end = name_start.checked_add(name_len).ok_or(BaiError::Truncated)?;
    let name = String::from_utf8_lossy(
        bytes.get(name_start..name_end).ok_or(BaiError::Truncated)?,
    )
    .into_owned();
    let hdr_end = name_end.checked_add(42).ok_or(BaiError::Truncated)?;
    if hdr_end > bytes.len() {
        return Err(BaiError::Truncated);
    }
    let mut header_words = [0u32; 4];
    for (i, w) in header_words.iter_mut().enumerate() {
        *w = u32le(bytes, name_end + i * 4)?;
    }
    let byte16 = bytes[name_end + 16];
    let mut params = [0f32; 4];
    for (i, p) in params.iter_mut().enumerate() {
        *p = f32le(bytes, name_end + 17 + i * 4)?;
    }
    let word33 = u32le(bytes, name_end + 33)?;
    let byte37 = bytes[name_end + 37];
    let point_count = u32le(bytes, name_end + 38)?;
    if point_count > MAX_POINTS {
        return Err(BaiError::InvalidLayout("modifier point count too large"));
    }
    let points_end = hdr_end
        .checked_add(point_count as usize * 12)
        .ok_or(BaiError::Truncated)?;
    if points_end > bytes.len() {
        return Err(BaiError::Truncated);
    }
    let mut points = Vec::with_capacity(point_count as usize);
    for i in 0..point_count as usize {
        let o = hdr_end + i * 12;
        points.push([f32le(bytes, o)?, f32le(bytes, o + 4)?, f32le(bytes, o + 8)?]);
    }
    Ok((
        NavigationModifier { name, header_words, byte16, params, word33, byte37, points },
        points_end,
    ))
}

/// Parse a navigation-modifier section (the section immediately
/// following the areas section in `areasmission0.bai`): a u32
/// section word, then consecutive records named
/// `AINavigationModifier*` in the layout documented on
/// `NavigationModifier`. Parsing stops before the first
/// record with a different name prefix; `section_end` reports
/// that offset. Feed it `&data[areas.section_end..]`. For the
/// whole section (all record types) use `parse_nav_section`.
pub fn parse_navigation_modifiers(bytes: &[u8]) -> Result<NavigationModifiersFile, BaiError> {
    let section_word = u32le(bytes, 0)?;
    let mut modifiers = Vec::new();
    let mut pos = 4usize;
    while pos < bytes.len() {
        let name_len = u32le(bytes, pos)? as usize;
        if name_len > MAX_NAME_LEN as usize {
            break; // not a record of this section: boundary
        }
        let name_start = pos + 4;
        let name_end = name_start.checked_add(name_len).ok_or(BaiError::Truncated)?;
        let name = String::from_utf8_lossy(
            bytes.get(name_start..name_end).ok_or(BaiError::Truncated)?,
        );
        if !name.starts_with("AINavigationModifier") {
            break; // first record of the next section
        }
        let (record, next) = parse_nav_record(bytes, pos)?;
        modifiers.push(record);
        pos = next;
    }
    Ok(NavigationModifiersFile { section_word, modifiers, section_end: pos })
}

#[derive(Debug, Clone, PartialEq)]
pub struct NavSectionFile {
    /// Leading u32: the record count of this section (19 on
    /// island/core, 55 on mine — verified by exact walks).
    pub record_count_word: u32,
    /// All records in file order, whatever their names/types.
    /// `record.header_words[0]` is a type-like word (0 for
    /// `AINavigationModifier*`, 1–6 for the other sampled
    /// records) and `record.word33` is the sequential record
    /// index (0, 1, 2, …) in every walked section.
    pub records: Vec<NavigationModifier>,
    /// Offset (relative to the slice start) just past the last
    /// record of the section.
    pub section_end: usize,
}

/// Parse the unified navigation section following the areas
/// section: a u32 record-count word, then exactly that many
/// records in the `NavigationModifier` layout (42-byte
/// post-name header + f32x3 points), regardless of name or
/// type word. Feed it `&data[areas.section_end..]`;
/// `section_end` is where the next section begins.
pub fn parse_nav_section(bytes: &[u8]) -> Result<NavSectionFile, BaiError> {
    let record_count_word = u32le(bytes, 0)?;
    if record_count_word > MAX_POINTS {
        return Err(BaiError::InvalidLayout("nav section record count too large"));
    }
    let mut records = Vec::with_capacity(record_count_word as usize);
    let mut pos = 4usize;
    for _ in 0..record_count_word {
        let (record, next) = parse_nav_record(bytes, pos)?;
        records.push(record);
        pos = next;
    }
    Ok(NavSectionFile { record_count_word, records, section_end: pos })
}

/// Parse one areas-format record `{u32 name_len, name,
/// u32 point_count, points: f32x3 * point_count}` at `pos`.
fn parse_area_record(bytes: &[u8], pos: usize) -> Result<(BaiArea, usize), BaiError> {
    let name_len = u32le(bytes, pos)? as usize;
    if name_len > MAX_NAME_LEN as usize {
        return Err(BaiError::InvalidLayout("area name too long"));
    }
    let name_start = pos + 4;
    let name_end = name_start.checked_add(name_len).ok_or(BaiError::Truncated)?;
    let name = String::from_utf8_lossy(
        bytes.get(name_start..name_end).ok_or(BaiError::Truncated)?,
    )
    .into_owned();
    let point_count = u32le(bytes, name_end)?;
    if point_count > MAX_POINTS {
        return Err(BaiError::InvalidLayout("area point count too large"));
    }
    let points_start = name_end + 4;
    let points_end = points_start
        .checked_add(point_count as usize * 12)
        .ok_or(BaiError::Truncated)?;
    if points_end > bytes.len() {
        return Err(BaiError::Truncated);
    }
    let mut points = Vec::with_capacity(point_count as usize);
    for i in 0..point_count as usize {
        let o = points_start + i * 12;
        points.push([f32le(bytes, o)?, f32le(bytes, o + 4)?, f32le(bytes, o + 8)?]);
    }
    Ok((BaiArea { name, points }, points_end))
}

#[derive(Debug, Clone, PartialEq)]
pub struct AreasTailFile {
    /// Leading u32 record count (154 on island, 303 on mine,
    /// 1 on core — exact walks).
    pub count_word: u32,
    pub areas: Vec<BaiArea>,
    /// Offset just past the last record (relative to slice).
    pub section_end: usize,
}

/// Parse the areas-format tail section that follows the
/// unified nav section: a u32 count word, then that many
/// records in the areas-section format (`parse_area_record`).
/// Feed it `&data[nav_section_end..]`.
pub fn parse_areas_tail(bytes: &[u8]) -> Result<AreasTailFile, BaiError> {
    let count_word = u32le(bytes, 0)?;
    if count_word > MAX_POINTS {
        return Err(BaiError::InvalidLayout("areas tail count too large"));
    }
    let mut areas = Vec::with_capacity(count_word as usize);
    let mut pos = 4usize;
    for _ in 0..count_word {
        let (area, next) = parse_area_record(bytes, pos)?;
        areas.push(area);
        pos = next;
    }
    Ok(AreasTailFile { count_word, areas, section_end: pos })
}

/// One path record of the section following the areas tail:
/// an areas-format record plus an 8-byte trailer of two i32s
/// (semantics unpinned; sampled trailers are `(2, 802)` for
/// island `AIPath*` records, `(1, -1)` for most others, and
/// `(64, -1)` for mine's first path).
#[derive(Debug, Clone, PartialEq)]
pub struct TrailedPath {
    pub name: String,
    pub points: Vec<[f32; 3]>,
    pub trailer: [i32; 2],
}

#[derive(Debug, Clone, PartialEq)]
pub struct PathSectionFile {
    /// Raw 16-byte header `(0, 0, 0, count)` in the island and
    /// mine samples; `header_words[3]` is the record count.
    pub header_words: [u32; 4],
    pub paths: Vec<TrailedPath>,
    pub section_end: usize,
}

/// Parse the path section following the areas tail: 16-byte
/// header, then `header_words[3]` records of
/// `{name_len, name, point_count, points, trailer: i32x2}`.
pub fn parse_path_section(bytes: &[u8]) -> Result<PathSectionFile, BaiError> {
    if bytes.len() < 16 {
        return Err(BaiError::Truncated);
    }
    let mut header_words = [0u32; 4];
    for (i, w) in header_words.iter_mut().enumerate() {
        *w = u32le(bytes, i * 4)?;
    }
    let count = header_words[3];
    if count > MAX_POINTS {
        return Err(BaiError::InvalidLayout("path section count too large"));
    }
    let mut paths = Vec::with_capacity(count as usize);
    let mut pos = 16usize;
    for _ in 0..count {
        let (area, after_points) = parse_area_record(bytes, pos)?;
        let trailer_end = after_points.checked_add(8).ok_or(BaiError::Truncated)?;
        if trailer_end > bytes.len() {
            return Err(BaiError::Truncated);
        }
        let trailer = [
            u32le(bytes, after_points)? as i32,
            u32le(bytes, after_points + 4)? as i32,
        ];
        paths.push(TrailedPath { name: area.name, points: area.points, trailer });
        pos = trailer_end;
    }
    Ok(PathSectionFile { header_words, paths, section_end: pos })
}

/// One shape record of the final tail section: an
/// areas-format record plus a 16-byte trailer of four i32s
/// (semantics unpinned; every sampled island trailer is
/// `(1, 342, 0, 0)`).
#[derive(Debug, Clone, PartialEq)]
pub struct TrailedShape {
    pub name: String,
    pub points: Vec<[f32; 3]>,
    pub trailer: [i32; 4],
}

#[derive(Debug, Clone, PartialEq)]
pub struct ShapeSectionFile {
    /// Leading u32 record count (9 on island, 8 on mine).
    pub count_word: u32,
    pub shapes: Vec<TrailedShape>,
    pub section_end: usize,
}

/// Parse the final shape section of the areas tail chain: a
/// u32 count word, then that many records of
/// `{name_len, name, point_count, points, trailer: i32x4}`.
pub fn parse_shape_section(bytes: &[u8]) -> Result<ShapeSectionFile, BaiError> {
    let count_word = u32le(bytes, 0)?;
    if count_word > MAX_POINTS {
        return Err(BaiError::InvalidLayout("shape section count too large"));
    }
    let mut shapes = Vec::with_capacity(count_word as usize);
    let mut pos = 4usize;
    for _ in 0..count_word {
        let (area, after_points) = parse_area_record(bytes, pos)?;
        let trailer_end = after_points.checked_add(16).ok_or(BaiError::Truncated)?;
        if trailer_end > bytes.len() {
            return Err(BaiError::Truncated);
        }
        let mut trailer = [0i32; 4];
        for (i, t) in trailer.iter_mut().enumerate() {
            *t = u32le(bytes, after_points + i * 4)? as i32;
        }
        shapes.push(TrailedShape { name: area.name, points: area.points, trailer });
        pos = trailer_end;
    }
    Ok(ShapeSectionFile { count_word, shapes, section_end: pos })
}

/// One forcefield-like record from core's post-areas-tail
/// section: post-name layout is 7 f32s then a u32 point count
/// and f32x3 points. In the sampled records the first six
/// floats read as two corner triples (component-wise
/// min <= max) and the seventh varies (255.0, 296.0, …);
/// semantics beyond that are unpinned and the floats are
/// exposed raw as `bounds_value`.
#[derive(Debug, Clone, PartialEq)]
pub struct ForcefieldRecord {
    pub name: String,
    pub bounds_value: [f32; 7],
    pub points: Vec<[f32; 3]>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ForcefieldSectionFile {
    /// Raw 8-byte header `(0, count)` in the core sample;
    /// `header_words[1]` is the record count (38).
    pub header_words: [u32; 2],
    pub records: Vec<ForcefieldRecord>,
    pub section_end: usize,
}

/// Parse core's forcefield-like section (the section after
/// the 1-record areas tail in core's `areasmission0.bai`):
/// 8-byte header, then `header_words[1]` records of
/// `{name_len, name, f32x7, u32 point_count, points}`.
pub fn parse_forcefield_section(bytes: &[u8]) -> Result<ForcefieldSectionFile, BaiError> {
    if bytes.len() < 8 {
        return Err(BaiError::Truncated);
    }
    let header_words = [u32le(bytes, 0)?, u32le(bytes, 4)?];
    let count = header_words[1];
    if count > MAX_POINTS {
        return Err(BaiError::InvalidLayout("forcefield section count too large"));
    }
    let mut records = Vec::with_capacity(count as usize);
    let mut pos = 8usize;
    for _ in 0..count {
        let name_len = u32le(bytes, pos)? as usize;
        if name_len > MAX_NAME_LEN as usize {
            return Err(BaiError::InvalidLayout("forcefield name too long"));
        }
        let name_start = pos + 4;
        let name_end = name_start.checked_add(name_len).ok_or(BaiError::Truncated)?;
        let name = String::from_utf8_lossy(
            bytes.get(name_start..name_end).ok_or(BaiError::Truncated)?,
        )
        .into_owned();
        let mut bounds_value = [0f32; 7];
        for (i, v) in bounds_value.iter_mut().enumerate() {
            *v = f32le(bytes, name_end + i * 4)?;
        }
        let point_count = u32le(bytes, name_end + 28)?;
        if point_count > MAX_POINTS {
            return Err(BaiError::InvalidLayout("forcefield point count too large"));
        }
        let points_start = name_end + 32;
        let points_end = points_start
            .checked_add(point_count as usize * 12)
            .ok_or(BaiError::Truncated)?;
        if points_end > bytes.len() {
            return Err(BaiError::Truncated);
        }
        let mut points = Vec::with_capacity(point_count as usize);
        for i in 0..point_count as usize {
            let o = points_start + i * 12;
            points.push([f32le(bytes, o)?, f32le(bytes, o + 4)?, f32le(bytes, o + 8)?]);
        }
        records.push(ForcefieldRecord { name, bounds_value, points });
        pos = points_end;
    }
    Ok(ForcefieldSectionFile { header_words, records, section_end: pos })
}

#[derive(Debug, Clone, PartialEq)]
pub struct ScoutPathSectionFile {
    /// Raw 8-byte header `(0, count)` in the core sample;
    /// `header_words[1]` is the record count (3).
    pub header_words: [u32; 2],
    pub paths: Vec<TrailedPath>,
    pub section_end: usize,
}

/// Parse core's final scout-path section: 8-byte header, then
/// `header_words[1]` path records in the `TrailedPath` layout
/// (areas-format record + 8-byte i32-pair trailer; sampled
/// trailers are `(16, -1)`). Parsing stops after the counted
/// records; any following bytes (a lone zero u32 ends the
/// core file) are left to the caller via `section_end`.
pub fn parse_scout_path_section(bytes: &[u8]) -> Result<ScoutPathSectionFile, BaiError> {
    if bytes.len() < 8 {
        return Err(BaiError::Truncated);
    }
    let header_words = [u32le(bytes, 0)?, u32le(bytes, 4)?];
    let count = header_words[1];
    if count > MAX_POINTS {
        return Err(BaiError::InvalidLayout("scout path section count too large"));
    }
    let mut paths = Vec::with_capacity(count as usize);
    let mut pos = 8usize;
    for _ in 0..count {
        let (area, after_points) = parse_area_record(bytes, pos)?;
        let trailer_end = after_points.checked_add(8).ok_or(BaiError::Truncated)?;
        if trailer_end > bytes.len() {
            return Err(BaiError::Truncated);
        }
        let trailer = [
            u32le(bytes, after_points)? as i32,
            u32le(bytes, after_points + 4)? as i32,
        ];
        paths.push(TrailedPath { name: area.name, points: area.points, trailer });
        pos = trailer_end;
    }
    Ok(ScoutPathSectionFile { header_words, paths, section_end: pos })
}

/// One road-path node: position plus two trailing floats whose
/// semantics are unpinned (10.0 and 2.5 in every sampled record;
/// likely width/speed parameters).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RoadPoint {
    pub position: [f32; 3],
    pub trailing: [f32; 2],
}

#[derive(Debug, Clone, PartialEq)]
pub struct RoadPath {
    pub name: String,
    pub points: Vec<RoadPoint>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct RoadPathsFile {
    /// Header word0 (2 in the island sample; semantics unpinned).
    pub header_word0: u32,
    /// Header word1 (8 in the island sample; semantics unpinned).
    pub header_word1: u32,
    pub paths: Vec<RoadPath>,
    /// Offset where parsing ended (== file length when the whole
    /// file is road paths, as in the island sample).
    pub section_end: usize,
}

/// One `fnav` node record (32 bytes). Field meanings beyond the
/// first two plane coordinates are **unpinned**: across the eight
/// shipped `fnavmission0.bai` files, word2 is 0.0 for most nodes
/// (occasionally a float just below word3), word3 varies smoothly
/// between neighbouring nodes (height-like), word4 is 24.0 for
/// most nodes (384.0 in core's single node), word5 ∈ {2, 4, 8,
/// 18, 20, 24}, and the two trailing i32 links are −1 or a valid
/// node index whose planar distance from this node is 0 or ~5.7
/// (link pairs never appear in the edge list in samples).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FnavNode {
    pub x: f32,
    pub y: f32,
    pub field2: f32,
    pub field3: f32,
    pub field4: f32,
    pub word5: u32,
    pub link1: i32,
    pub link2: i32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct FnavFile {
    /// Raw 32-byte header words (word0 = 9 in all samples; word7
    /// is the node count). Words 1–4 correlate with a 16-unit
    /// grid origin/extent in the seven non-core samples
    /// (word1 = floor(min_x/16), signed) but are exposed raw;
    /// core's header (words5/6 = 16/128 vs 2/8 elsewhere) is an
    /// anomalous regime.
    pub header_words: [i32; 8],
    pub nodes: Vec<FnavNode>,
    /// Node-index pairs after the node array: a u32 pair count
    /// followed by that many (i32, i32) pairs. All sampled pairs
    /// are valid node indices at planar distance ≤ 16·√2.
    pub edges: Vec<[i32; 2]>,
    /// Offset where parsing ended (== file length in all eight
    /// sampled files).
    pub section_end: usize,
}

/// Parse an `fnavmission0.bai` file: 8-word header, then
/// `header_words[7]` fixed 32-byte node records, then a u32 edge
/// count and that many node-index pairs.
pub fn parse_fnav(bytes: &[u8]) -> Result<FnavFile, BaiError> {
    if bytes.len() < 32 {
        return Err(BaiError::Truncated);
    }
    let mut header_words = [0i32; 8];
    for (i, w) in header_words.iter_mut().enumerate() {
        *w = u32le(bytes, i * 4)? as i32;
    }
    let node_count = header_words[7] as u32 as usize;
    if node_count > MAX_POINTS as usize {
        return Err(BaiError::InvalidLayout("fnav node count too large"));
    }
    let nodes_start = 32usize;
    let nodes_end = nodes_start
        .checked_add(node_count.checked_mul(32).ok_or(BaiError::InvalidLayout("node count overflow"))?)
        .ok_or(BaiError::InvalidLayout("node count overflow"))?;
    if nodes_end > bytes.len() {
        return Err(BaiError::Truncated);
    }
    let mut nodes = Vec::with_capacity(node_count);
    for i in 0..node_count {
        let o = nodes_start + i * 32;
        nodes.push(FnavNode {
            x: f32le(bytes, o)?,
            y: f32le(bytes, o + 4)?,
            field2: f32le(bytes, o + 8)?,
            field3: f32le(bytes, o + 12)?,
            field4: f32le(bytes, o + 16)?,
            word5: u32le(bytes, o + 20)?,
            link1: u32le(bytes, o + 24)? as i32,
            link2: u32le(bytes, o + 28)? as i32,
        });
    }
    let edge_count = u32le(bytes, nodes_end)? as usize;
    if edge_count > MAX_POINTS as usize {
        return Err(BaiError::InvalidLayout("fnav edge count too large"));
    }
    let edges_start = nodes_end + 4;
    let edges_end = edges_start
        .checked_add(edge_count.checked_mul(8).ok_or(BaiError::InvalidLayout("edge count overflow"))?)
        .ok_or(BaiError::InvalidLayout("edge count overflow"))?;
    if edges_end > bytes.len() {
        return Err(BaiError::Truncated);
    }
    let mut edges = Vec::with_capacity(edge_count);
    for i in 0..edge_count {
        let o = edges_start + i * 8;
        let a = u32le(bytes, o)? as i32;
        let b = u32le(bytes, o + 4)? as i32;
        if a < 0 || b < 0 || a as usize >= node_count || b as usize >= node_count {
            return Err(BaiError::InvalidLayout("fnav edge index out of range"));
        }
        edges.push([a, b]);
    }
    Ok(FnavFile { header_words, nodes, edges, section_end: edges_end })
}

/// Parse a roadnav `.bai` file: 8-byte header `{word0, word1}`,
/// then path records `{u32 name_len, name, u32 count,
/// count * (3*f32 position + 2*f32 trailing)}` until EOF.
pub fn parse_road_paths(bytes: &[u8]) -> Result<RoadPathsFile, BaiError> {
    if bytes.len() < 8 {
        return Err(BaiError::Truncated);
    }
    let header_word0 = u32le(bytes, 0)?;
    let header_word1 = u32le(bytes, 4)?;
    let mut paths = Vec::new();
    let mut pos = 8usize;
    while pos < bytes.len() {
        let name_len = u32le(bytes, pos)? as usize;
        if name_len > MAX_NAME_LEN as usize {
            return Err(BaiError::InvalidLayout("road path name too long"));
        }
        let name_start = pos + 4;
        let name_end = name_start.checked_add(name_len).ok_or(BaiError::Truncated)?;
        let name = String::from_utf8_lossy(
            bytes.get(name_start..name_end).ok_or(BaiError::Truncated)?,
        )
        .into_owned();
        let count = u32le(bytes, name_end)?;
        if count > MAX_POINTS {
            return Err(BaiError::InvalidLayout("road path point count too large"));
        }
        let rec_start = name_end + 4;
        let rec_end = rec_start
            .checked_add(count as usize * 20)
            .ok_or(BaiError::Truncated)?;
        if rec_end > bytes.len() {
            return Err(BaiError::Truncated);
        }
        let mut points = Vec::with_capacity(count as usize);
        for i in 0..count as usize {
            let o = rec_start + i * 20;
            points.push(RoadPoint {
                position: [f32le(bytes, o)?, f32le(bytes, o + 4)?, f32le(bytes, o + 8)?],
                trailing: [f32le(bytes, o + 12)?, f32le(bytes, o + 16)?],
            });
        }
        paths.push(RoadPath { name, points });
        pos = rec_end;
    }
    Ok(RoadPathsFile { header_word0, header_word1, paths, section_end: pos })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pak::PakArchive;

    fn synthetic_areas() -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(&7u32.to_le_bytes()); // word0
        out.extend_from_slice(&2u32.to_le_bytes()); // count
        // Record 1: name + 2 points.
        out.extend_from_slice(&4u32.to_le_bytes());
        out.extend_from_slice(b"Area");
        out.extend_from_slice(&2u32.to_le_bytes());
        for v in [1.0f32, 2.0, 3.0, 4.0, 5.0, 6.0] {
            out.extend_from_slice(&v.to_le_bytes());
        }
        // Record 2: empty points.
        out.extend_from_slice(&3u32.to_le_bytes());
        out.extend_from_slice(b"Box");
        out.extend_from_slice(&0u32.to_le_bytes());
        out
    }

    #[test]
    fn synthetic_areas_parse() {
        let bytes = synthetic_areas();
        let f = parse_areas(&bytes).unwrap();
        assert_eq!(f.header_word0, 7);
        assert_eq!(f.areas.len(), 2);
        assert_eq!(f.areas[0].name, "Area");
        assert_eq!(f.areas[0].points, vec![[1.0, 2.0, 3.0], [4.0, 5.0, 6.0]]);
        assert!(f.areas[1].points.is_empty());
        assert_eq!(f.section_end, bytes.len());
    }

    #[test]
    fn error_cases_do_not_panic() {
        assert_eq!(parse_areas(&[]), Err(BaiError::Truncated));
        assert_eq!(parse_areas(&[1, 2, 3]), Err(BaiError::Truncated));
        // Truncated mid-record.
        let mut bad = synthetic_areas();
        bad.truncate(bad.len() - 3);
        assert_eq!(parse_areas(&bad), Err(BaiError::Truncated));
        // Absurd name length.
        let mut bad = synthetic_areas();
        bad[8..12].copy_from_slice(&999_999u32.to_le_bytes());
        assert!(matches!(parse_areas(&bad), Err(BaiError::InvalidLayout(_))));
    }

    #[test]
    fn synthetic_road_paths_parse() {
        let mut out = Vec::new();
        out.extend_from_slice(&2u32.to_le_bytes());
        out.extend_from_slice(&8u32.to_le_bytes());
        out.extend_from_slice(&7u32.to_le_bytes());
        out.extend_from_slice(b"AIPath1");
        out.extend_from_slice(&2u32.to_le_bytes());
        for v in [1.0f32, 2.0, 3.0, 10.0, 2.5, 4.0, 5.0, 6.0, 10.0, 2.5] {
            out.extend_from_slice(&v.to_le_bytes());
        }
        out.extend_from_slice(&3u32.to_le_bytes());
        out.extend_from_slice(b"Alt");
        out.extend_from_slice(&0u32.to_le_bytes());
        let f = parse_road_paths(&out).unwrap();
        assert_eq!(f.header_word0, 2);
        assert_eq!(f.paths.len(), 2);
        assert_eq!(f.paths[0].name, "AIPath1");
        assert_eq!(f.paths[0].points[0].position, [1.0, 2.0, 3.0]);
        assert_eq!(f.paths[0].points[0].trailing, [10.0, 2.5]);
        assert_eq!(f.paths[0].points[1].position, [4.0, 5.0, 6.0]);
        assert!(f.paths[1].points.is_empty());
        assert_eq!(f.section_end, out.len());
        assert_eq!(parse_road_paths(&[]), Err(BaiError::Truncated));
        let mut bad = out.clone();
        bad.truncate(bad.len() - 5);
        assert_eq!(parse_road_paths(&bad), Err(BaiError::Truncated));
    }

    #[test]
    fn real_island_roadnav_matches_oracle() {
        let pak_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../extracted/game/Game/Levels/island/level.pak");
        let Ok(bytes) = std::fs::read(&pak_path) else {
            eprintln!("skipping real-file differential: {} absent", pak_path.display());
            return;
        };
        let pak = PakArchive::open(bytes).unwrap();
        let data = pak.extract("roadnavmission0.bai").unwrap();
        assert_eq!(data.len(), 2748);
        let f = parse_road_paths(&data).unwrap();
        assert_eq!(f.header_word0, 2);
        assert_eq!(f.section_end, data.len());
        assert_eq!(f.paths.len(), 8);
        let counts: Vec<usize> = f.paths.iter().map(|p| p.points.len()).collect();
        assert_eq!(counts, vec![13, 17, 26, 21, 13, 7, 25, 9]);
        assert_eq!(f.paths[0].name, "AIPath1");
        assert_eq!(f.paths[7].name, "AIPath8");
        let p0 = f.paths[0].points[0].position;
        assert!((p0[0] - 1016.91).abs() < 0.01, "{p0:?}");
        assert!((p0[1] - 3363.41).abs() < 0.01, "{p0:?}");
        assert!((p0[2] - 114.469).abs() < 0.01, "{p0:?}");
        assert!(f
            .paths
            .iter()
            .flat_map(|p| p.points.iter())
            .all(|pt| pt.trailing == [10.0, 2.5]));
    }

    #[test]
    fn real_island_areas_match_oracle() {
        let pak_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../extracted/game/Game/Levels/island/level.pak");
        let Ok(bytes) = std::fs::read(&pak_path) else {
            eprintln!("skipping real-file differential: {} absent", pak_path.display());
            return;
        };
        let pak = PakArchive::open(bytes).unwrap();
        let data = pak.extract("areasmission0.bai").unwrap();
        let f = parse_areas(&data).unwrap();
        assert_eq!(f.header_word0, 18);
        assert_eq!(f.areas.len(), 1089);
        assert_eq!(f.section_end, 316031);
        assert!(f.section_end < data.len(), "second section follows");
        let first = &f.areas[0];
        assert_eq!(first.name, "ForbiddenArea936");
        assert_eq!(first.points.len(), 18);
        let p = first.points[0];
        assert!((p[0] - 1518.8638).abs() < 0.01, "{p:?}");
        assert!((p[1] - 2707.571).abs() < 0.01, "{p:?}");
        assert!((p[2] - 101.0511).abs() < 0.01, "{p:?}");
        assert_eq!(f.areas[1].name, "ForbiddenArea725");
        assert_eq!(f.areas[1].points.len(), 11);
        // Long combined names exist deep in the section.
        assert!(f.areas.iter().any(|a| a.name.contains('+')));
    }

    fn synthetic_fnav() -> Vec<u8> {
        let mut out = Vec::new();
        for w in [9i32, -21, 4, 273, 249, 2, 8, 2] {
            out.extend_from_slice(&w.to_le_bytes());
        }
        // Node 0 and node 1: (x, y, field2, field3, field4, word5, link1, link2).
        for (x, y, f3, link1) in [(1432.0f32, 2408.0f32, 150.611f32, -1i32), (1432.0, 2424.0, 149.403, 0)] {
            out.extend_from_slice(&x.to_le_bytes());
            out.extend_from_slice(&y.to_le_bytes());
            out.extend_from_slice(&0.0f32.to_le_bytes());
            out.extend_from_slice(&f3.to_le_bytes());
            out.extend_from_slice(&24.0f32.to_le_bytes());
            out.extend_from_slice(&20u32.to_le_bytes());
            out.extend_from_slice(&link1.to_le_bytes());
            out.extend_from_slice(&(-1i32).to_le_bytes());
        }
        out.extend_from_slice(&1u32.to_le_bytes()); // edge count
        out.extend_from_slice(&0i32.to_le_bytes());
        out.extend_from_slice(&1i32.to_le_bytes());
        out
    }

    #[test]
    fn synthetic_fnav_parse() {
        let bytes = synthetic_fnav();
        let f = parse_fnav(&bytes).unwrap();
        assert_eq!(f.header_words, [9, -21, 4, 273, 249, 2, 8, 2]);
        assert_eq!(f.nodes.len(), 2);
        let n0 = f.nodes[0];
        assert_eq!((n0.x, n0.y, n0.field2, n0.field4, n0.word5, n0.link1, n0.link2), (1432.0, 2408.0, 0.0, 24.0, 20, -1, -1));
        assert!((n0.field3 - 150.611).abs() < 0.001);
        assert_eq!(f.nodes[1].link1, 0);
        assert_eq!(f.edges, vec![[0, 1]]);
        assert_eq!(f.section_end, bytes.len());
    }

    #[test]
    fn fnav_error_cases_do_not_panic() {
        assert_eq!(parse_fnav(&[]), Err(BaiError::Truncated));
        assert_eq!(parse_fnav(&[0u8; 31]), Err(BaiError::Truncated));
        // Truncated mid-edge-list.
        let mut bad = synthetic_fnav();
        bad.truncate(bad.len() - 3);
        assert_eq!(parse_fnav(&bad), Err(BaiError::Truncated));
        // Truncated mid-node-array.
        let mut bad = synthetic_fnav();
        bad.truncate(40);
        assert_eq!(parse_fnav(&bad), Err(BaiError::Truncated));
        // Edge index out of range.
        let mut bad = synthetic_fnav();
        let n = bad.len();
        bad[n - 4..].copy_from_slice(&7i32.to_le_bytes());
        assert!(matches!(parse_fnav(&bad), Err(BaiError::InvalidLayout(_))));
        // Absurd node count.
        let mut bad = synthetic_fnav();
        bad[28..32].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(matches!(parse_fnav(&bad), Err(BaiError::InvalidLayout(_))));
    }

    #[test]
    fn real_fnav_matches_oracle() {
        let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../extracted/game/Game/Levels");
        // Island: 2 nodes, 1 edge (walk is exact to EOF).
        let pak_path = base.join("island/level.pak");
        let Ok(bytes) = std::fs::read(&pak_path) else {
            eprintln!("skipping real-file differential: {} absent", pak_path.display());
            return;
        };
        let pak = PakArchive::open(bytes).unwrap();
        let data = pak.extract("fnavmission0.bai").unwrap();
        assert_eq!(data.len(), 108);
        let f = parse_fnav(&data).unwrap();
        assert_eq!(f.header_words, [9, 89, 150, 1, 2, 2, 8, 2]);
        assert_eq!(f.section_end, data.len());
        assert_eq!(f.nodes.len(), 2);
        assert_eq!((f.nodes[0].x, f.nodes[0].y), (1432.0, 2408.0));
        assert!((f.nodes[0].field3 - 150.611).abs() < 0.01, "{:?}", f.nodes[0]);
        assert_eq!((f.nodes[0].field4, f.nodes[0].word5, f.nodes[0].link1), (24.0, 20, -1));
        assert_eq!((f.nodes[1].x, f.nodes[1].y), (1432.0, 2424.0));
        assert!((f.nodes[1].field3 - 149.403).abs() < 0.01, "{:?}", f.nodes[1]);
        assert_eq!(f.edges, vec![[0, 1]]);
        // Core: anomalous single-node regime (header words 5/6 = 16/128).
        let pak_path = base.join("core/level.pak");
        let Ok(bytes) = std::fs::read(&pak_path) else {
            eprintln!("skipping real-file differential: {} absent", pak_path.display());
            return;
        };
        let pak = PakArchive::open(bytes).unwrap();
        let data = pak.extract("fnavmission0.bai").unwrap();
        assert_eq!(data.len(), 68);
        let f = parse_fnav(&data).unwrap();
        assert_eq!(f.header_words, [9, 0, 0, 1, 1, 16, 128, 1]);
        assert_eq!(f.section_end, data.len());
        assert_eq!(f.nodes.len(), 1);
        let n0 = f.nodes[0];
        assert_eq!((n0.x, n0.y, n0.field2, n0.field3, n0.field4, n0.word5, n0.link1, n0.link2), (1024.0, 1024.0, 0.0, 0.0, 384.0, 2, -1, -1));
        assert!(f.edges.is_empty());
    }

    fn synthetic_modifier(name: &str, word33: u32, points: &[[f32; 3]]) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(&(name.len() as u32).to_le_bytes());
        out.extend_from_slice(name.as_bytes());
        for w in [0u32, 0, 3, 0] {
            out.extend_from_slice(&w.to_le_bytes());
        }
        out.push(0u8); // byte16
        for p in [3.6f32, 6.0, 118.944, 115.344] {
            out.extend_from_slice(&p.to_le_bytes());
        }
        out.extend_from_slice(&word33.to_le_bytes());
        out.push(0u8); // byte37
        out.extend_from_slice(&(points.len() as u32).to_le_bytes());
        for pt in points {
            for v in *pt {
                out.extend_from_slice(&v.to_le_bytes());
            }
        }
        out
    }

    #[test]
    fn synthetic_navigation_modifiers_parse() {
        let mut bytes = Vec::new();
        bytes.extend_from_slice(&19u32.to_le_bytes());
        bytes.extend_from_slice(&synthetic_modifier("AINavigationModifierX", 0, &[[1.0, 2.0, 3.0], [4.0, 5.0, 6.0]]));
        bytes.extend_from_slice(&synthetic_modifier("AINavigationModifierY", 1, &[]));
        let boundary = bytes.len();
        // Trailing record of a different section: parser stops before it.
        bytes.extend_from_slice(&5u32.to_le_bytes());
        bytes.extend_from_slice(b"Other");
        bytes.extend_from_slice(&99u32.to_le_bytes());
        let f = parse_navigation_modifiers(&bytes).unwrap();
        assert_eq!(f.section_word, 19);
        assert_eq!(f.modifiers.len(), 2);
        let m0 = &f.modifiers[0];
        assert_eq!(m0.name, "AINavigationModifierX");
        assert_eq!(m0.header_words, [0, 0, 3, 0]);
        assert_eq!((m0.byte16, m0.word33, m0.byte37), (0, 0, 0));
        assert!((m0.params[2] - m0.params[3] - m0.params[0]).abs() < 0.01);
        assert_eq!(m0.points, vec![[1.0, 2.0, 3.0], [4.0, 5.0, 6.0]]);
        assert_eq!(f.modifiers[1].word33, 1);
        assert!(f.modifiers[1].points.is_empty());
        assert_eq!(f.section_end, boundary);
        assert!(f.section_end < bytes.len());
    }

    #[test]
    fn navigation_modifiers_error_cases_do_not_panic() {
        assert_eq!(parse_navigation_modifiers(&[]), Err(BaiError::Truncated));
        // Truncated mid-points.
        let mut bad = Vec::new();
        bad.extend_from_slice(&19u32.to_le_bytes());
        bad.extend_from_slice(&synthetic_modifier("AINavigationModifierX", 0, &[[1.0, 2.0, 3.0]]));
        bad.truncate(bad.len() - 5);
        assert_eq!(parse_navigation_modifiers(&bad), Err(BaiError::Truncated));
        // Absurd point count.
        let mut bad = Vec::new();
        bad.extend_from_slice(&19u32.to_le_bytes());
        let mut rec = synthetic_modifier("AINavigationModifierX", 0, &[]);
        let n = rec.len();
        rec[n - 4..].copy_from_slice(&u32::MAX.to_le_bytes());
        bad.extend_from_slice(&rec);
        assert!(matches!(parse_navigation_modifiers(&bad), Err(BaiError::InvalidLayout(_))));
    }

    #[test]
    fn real_navigation_modifiers_match_oracle() {
        let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../extracted/game/Game/Levels");
        // Island: 15 modifiers after the areas section.
        let pak_path = base.join("island/level.pak");
        let Ok(bytes) = std::fs::read(&pak_path) else {
            eprintln!("skipping real-file differential: {} absent", pak_path.display());
            return;
        };
        let pak = PakArchive::open(bytes).unwrap();
        let data = pak.extract("areasmission0.bai").unwrap();
        let areas = parse_areas(&data).unwrap();
        assert_eq!(areas.section_end, 316031);
        let f = parse_navigation_modifiers(&data[areas.section_end..]).unwrap();
        assert_eq!(f.section_word, 19);
        assert_eq!(f.modifiers.len(), 15);
        assert_eq!(areas.section_end + f.section_end, 319765);
        let m0 = &f.modifiers[0];
        assert_eq!(m0.name, "AINavigationModifier14");
        assert_eq!(m0.header_words, [0, 0, 3, 0]);
        assert!((m0.params[0] - 3.6).abs() < 0.01, "{:?}", m0.params);
        assert!((m0.params[2] - m0.params[3] - m0.params[0]).abs() < 0.01, "{:?}", m0.params);
        assert_eq!(m0.word33, 0);
        assert_eq!(m0.points.len(), 16);
        let p0 = m0.points[0];
        assert!((p0[0] - 1256.63).abs() < 0.01, "{p0:?}");
        assert!((p0[1] - 3283.52).abs() < 0.01, "{p0:?}");
        assert!((p0[2] - 115.44).abs() < 0.01, "{p0:?}");
        let last = f.modifiers.last().unwrap();
        assert_eq!(last.name, "AINavigationModifier7");
        assert_eq!(last.word33, 14);
        assert_eq!(last.points.len(), 12);
        assert!(f.modifiers.iter().enumerate().all(|(i, m)| m.word33 as usize == i));
        // Core: single modifier, same layout.
        let pak_path = base.join("core/level.pak");
        let Ok(bytes) = std::fs::read(&pak_path) else {
            eprintln!("skipping real-file differential: {} absent", pak_path.display());
            return;
        };
        let pak = PakArchive::open(bytes).unwrap();
        let data = pak.extract("areasmission0.bai").unwrap();
        let areas = parse_areas(&data).unwrap();
        assert_eq!(areas.section_end, 78);
        let f = parse_navigation_modifiers(&data[areas.section_end..]).unwrap();
        assert_eq!(f.section_word, 19);
        assert_eq!(f.modifiers.len(), 1);
        assert_eq!(areas.section_end + f.section_end, 245);
        let m0 = &f.modifiers[0];
        assert_eq!(m0.name, "AINavigationModifier1");
        assert!((m0.params[0] - 30.0).abs() < 0.01, "{:?}", m0.params);
        assert_eq!(m0.points.len(), 8);
        let p0 = m0.points[0];
        assert!((p0[0] - 1419.0).abs() < 0.01, "{p0:?}");
        assert!((p0[1] - 236.0).abs() < 0.01, "{p0:?}");
        assert!((p0[2] - 213.1).abs() < 0.01, "{p0:?}");
    }

    #[test]
    fn synthetic_nav_section_parse() {
        let mut bytes = Vec::new();
        bytes.extend_from_slice(&3u32.to_le_bytes()); // record count
        bytes.extend_from_slice(&synthetic_modifier("AINavigationModifierX", 0, &[[1.0, 2.0, 3.0]]));
        bytes.extend_from_slice(&synthetic_modifier("Boat_Navigation", 1, &[[4.0, 5.0, 6.0], [7.0, 8.0, 9.0]]));
        bytes.extend_from_slice(&synthetic_modifier("WaterNavigation", 2, &[]));
        let boundary = bytes.len();
        bytes.extend_from_slice(&154u32.to_le_bytes()); // next section word
        let f = parse_nav_section(&bytes).unwrap();
        assert_eq!(f.record_count_word, 3);
        assert_eq!(f.records.len(), 3);
        assert_eq!(f.records[1].name, "Boat_Navigation");
        assert_eq!(f.records[1].points, vec![[4.0, 5.0, 6.0], [7.0, 8.0, 9.0]]);
        assert!(f.records.iter().enumerate().all(|(i, r)| r.word33 as usize == i));
        assert_eq!(f.section_end, boundary);
        assert_eq!(u32::from_le_bytes(bytes[f.section_end..f.section_end + 4].try_into().unwrap()), 154);
    }

    #[test]
    fn nav_section_error_cases_do_not_panic() {
        assert_eq!(parse_nav_section(&[]), Err(BaiError::Truncated));
        // Count promises a second record that is absent.
        let mut bad = Vec::new();
        bad.extend_from_slice(&2u32.to_le_bytes());
        bad.extend_from_slice(&synthetic_modifier("AINavigationModifierX", 0, &[]));
        assert_eq!(parse_nav_section(&bad), Err(BaiError::Truncated));
        // Absurd section record count.
        let mut bad = Vec::new();
        bad.extend_from_slice(&u32::MAX.to_le_bytes());
        assert!(matches!(parse_nav_section(&bad), Err(BaiError::InvalidLayout(_))));
    }

    #[test]
    fn real_nav_section_matches_oracle() {
        let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../extracted/game/Game/Levels");
        let load_areas = |level: &str| -> Option<Vec<u8>> {
            let pak_path = base.join(level).join("level.pak");
            let bytes = std::fs::read(&pak_path).ok()?;
            PakArchive::open(bytes).ok()?.extract("areasmission0.bai").ok()
        };
        // Island: 19 records (15 type-0 modifiers + 4 nav areas).
        let Some(data) = load_areas("island") else {
            eprintln!("skipping real-file differential: island level.pak absent");
            return;
        };
        let areas = parse_areas(&data).unwrap();
        let f = parse_nav_section(&data[areas.section_end..]).unwrap();
        assert_eq!(f.record_count_word, 19);
        assert_eq!(f.records.len(), 19);
        assert_eq!(areas.section_end + f.section_end, 320546);
        assert_eq!(u32le(&data, 320546).unwrap(), 154); // next section word
        assert!(f.records[..15].iter().all(|r| r.header_words[0] == 0));
        let r15 = &f.records[15];
        assert_eq!((r15.name.as_str(), r15.header_words[0], r15.word33, r15.points.len()), ("AI_Navigation_area", 6, 15, 6));
        let r16 = &f.records[16];
        assert_eq!((r16.name.as_str(), r16.header_words[0], r16.points.len()), ("Boat_Navigation", 3, 29));
        let r18 = &f.records[18];
        assert_eq!((r18.name.as_str(), r18.header_words[0], r18.points.len()), ("WaterNavigation", 3, 5));
        assert!(f.records.iter().enumerate().all(|(i, r)| r.word33 as usize == i));
        assert!(f.records.iter().all(|r| (r.params[2] - r.params[3] - r.params[0]).abs() < 0.01));
        // Core: 19 records (1 type-0 + 18 type-1).
        let Some(data) = load_areas("core") else {
            eprintln!("skipping real-file differential: core level.pak absent");
            return;
        };
        let areas = parse_areas(&data).unwrap();
        let f = parse_nav_section(&data[areas.section_end..]).unwrap();
        assert_eq!((f.record_count_word, f.records.len()), (19, 19));
        assert_eq!(areas.section_end + f.section_end, 2403);
        assert_eq!(u32le(&data, 2403).unwrap(), 1);
        assert_eq!(f.records[1].name, "AI_Nav_Modifier_Fog_lake");
        assert_eq!(f.records[1].header_words[0], 1);
        assert_eq!(f.records[18].name, "Nav_modifier_stream_ride_room");
        // Mine: 55 records, incl. type-2 and type-6 records and
        // two records with byte37 = 1 (the earlier "divergence").
        let Some(data) = load_areas("mine") else {
            eprintln!("skipping real-file differential: mine level.pak absent");
            return;
        };
        let areas = parse_areas(&data).unwrap();
        assert_eq!(areas.section_end, 96131);
        let f = parse_nav_section(&data[areas.section_end..]).unwrap();
        assert_eq!((f.record_count_word, f.records.len()), (55, 55));
        assert_eq!(areas.section_end + f.section_end, 105916);
        assert_eq!(u32le(&data, 105916).unwrap(), 303);
        assert_eq!(f.records[10].name, "AINavigationModifier42_Flight");
        assert_eq!(f.records[10].header_words[0], 2);
        let last = f.records.last().unwrap();
        assert_eq!(last.name, "AINavigationModifier_Triangulation");
        assert_eq!((last.header_words[0], last.word33, last.points.len()), (6, 54, 4));
        assert_eq!(f.records.iter().filter(|r| r.byte37 == 1).count(), 2);
        assert!(f.records.iter().enumerate().all(|(i, r)| r.word33 as usize == i));
    }

    fn synthetic_area_record(name: &str, points: &[[f32; 3]]) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(&(name.len() as u32).to_le_bytes());
        out.extend_from_slice(name.as_bytes());
        out.extend_from_slice(&(points.len() as u32).to_le_bytes());
        for pt in points {
            for v in *pt {
                out.extend_from_slice(&v.to_le_bytes());
            }
        }
        out
    }

    #[test]
    fn synthetic_tail_sections_parse_and_chain() {
        // Areas tail: count word + 1 record.
        let mut tail = Vec::new();
        tail.extend_from_slice(&1u32.to_le_bytes());
        tail.extend_from_slice(&synthetic_area_record("ForbiddenArea1", &[[1.0, 2.0, 3.0]]));
        let a = parse_areas_tail(&tail).unwrap();
        assert_eq!(a.count_word, 1);
        assert_eq!(a.areas[0].name, "ForbiddenArea1");
        assert_eq!(a.section_end, tail.len());
        // Path section: (0,0,0,1) + record with (2,802) trailer.
        let mut paths = Vec::new();
        for w in [0u32, 0, 0, 1] {
            paths.extend_from_slice(&w.to_le_bytes());
        }
        paths.extend_from_slice(&synthetic_area_record("AIPath10", &[[4.0, 5.0, 6.0]]));
        paths.extend_from_slice(&2i32.to_le_bytes());
        paths.extend_from_slice(&802i32.to_le_bytes());
        let p = parse_path_section(&paths).unwrap();
        assert_eq!(p.header_words, [0, 0, 0, 1]);
        assert_eq!(p.paths[0].trailer, [2, 802]);
        assert_eq!(p.paths[0].points, vec![[4.0, 5.0, 6.0]]);
        assert_eq!(p.section_end, paths.len());
        // Shape section: count word + record with 16-byte trailer.
        let mut shapes = Vec::new();
        shapes.extend_from_slice(&1u32.to_le_bytes());
        shapes.extend_from_slice(&synthetic_area_record("AIShape1", &[]));
        for t in [1i32, 342, 0, 0] {
            shapes.extend_from_slice(&t.to_le_bytes());
        }
        let s = parse_shape_section(&shapes).unwrap();
        assert_eq!(s.count_word, 1);
        assert_eq!(s.shapes[0].trailer, [1, 342, 0, 0]);
        assert_eq!(s.section_end, shapes.len());
    }

    #[test]
    fn tail_sections_error_cases_do_not_panic() {
        assert_eq!(parse_areas_tail(&[]), Err(BaiError::Truncated));
        assert_eq!(parse_path_section(&[0u8; 15]), Err(BaiError::Truncated));
        assert_eq!(parse_shape_section(&[]), Err(BaiError::Truncated));
        // Truncated path trailer.
        let mut bad = Vec::new();
        for w in [0u32, 0, 0, 1] {
            bad.extend_from_slice(&w.to_le_bytes());
        }
        bad.extend_from_slice(&synthetic_area_record("AIPath10", &[]));
        bad.extend_from_slice(&[1u8; 4]); // only half the trailer
        assert_eq!(parse_path_section(&bad), Err(BaiError::Truncated));
        // Absurd shape count.
        let mut bad = Vec::new();
        bad.extend_from_slice(&u32::MAX.to_le_bytes());
        assert!(matches!(parse_shape_section(&bad), Err(BaiError::InvalidLayout(_))));
        // Areas tail count promises records that are absent.
        let mut bad = Vec::new();
        bad.extend_from_slice(&5u32.to_le_bytes());
        bad.extend_from_slice(&synthetic_area_record("OnlyOne", &[]));
        assert_eq!(parse_areas_tail(&bad), Err(BaiError::Truncated));
    }

    #[test]
    fn real_tail_chain_matches_oracle() {
        let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../extracted/game/Game/Levels");
        let load_areas = |level: &str| -> Option<Vec<u8>> {
            let pak_path = base.join(level).join("level.pak");
            let bytes = std::fs::read(&pak_path).ok()?;
            PakArchive::open(bytes).ok()?.extract("areasmission0.bai").ok()
        };
        // Island: full chain areas-tail -> paths -> shapes -> EOF.
        let Some(data) = load_areas("island") else {
            eprintln!("skipping real-file differential: island level.pak absent");
            return;
        };
        let areas = parse_areas(&data).unwrap();
        let nav = parse_nav_section(&data[areas.section_end..]).unwrap();
        let base_off = areas.section_end + nav.section_end;
        assert_eq!(base_off, 320546);
        let tail = parse_areas_tail(&data[base_off..]).unwrap();
        assert_eq!(tail.count_word, 154);
        assert_eq!(tail.areas.len(), 154);
        assert_eq!(tail.areas[0].name, "ForbiddenArea933");
        assert_eq!(tail.areas[0].points.len(), 18);
        assert_eq!(tail.areas[153].name, "ForbiddenArea921");
        let path_off = base_off + tail.section_end;
        assert_eq!(path_off, 360464);
        let paths = parse_path_section(&data[path_off..]).unwrap();
        assert_eq!(paths.header_words, [0, 0, 0, 15]);
        assert_eq!(paths.paths.len(), 15);
        assert_eq!(paths.paths[0].name, "AIPath10");
        assert_eq!(paths.paths[0].points.len(), 47);
        assert_eq!(paths.paths[0].trailer, [2, 802]);
        assert_eq!(paths.paths[4].name, "Boat_Cove1_path0");
        assert_eq!(paths.paths[4].trailer, [1, -1]);
        let shape_off = path_off + paths.section_end;
        assert_eq!(shape_off, 365168);
        let shapes = parse_shape_section(&data[shape_off..]).unwrap();
        assert_eq!(shapes.count_word, 9);
        assert_eq!(shapes.shapes.len(), 9);
        assert_eq!(shapes.shapes[0].name, "AIShape1");
        assert_eq!(shapes.shapes[0].points.len(), 7);
        assert_eq!(shapes.shapes[0].trailer, [1, 342, 0, 0]);
        assert_eq!(shapes.shapes[8].name, "Settlement_AIShape");
        assert_eq!(shape_off + shapes.section_end, data.len());
        // Mine: areas tail (303) -> paths (19) -> shapes (8) -> EOF.
        let Some(data) = load_areas("mine") else {
            eprintln!("skipping real-file differential: mine level.pak absent");
            return;
        };
        let areas = parse_areas(&data).unwrap();
        let nav = parse_nav_section(&data[areas.section_end..]).unwrap();
        let base_off = areas.section_end + nav.section_end;
        assert_eq!(base_off, 105916);
        let tail = parse_areas_tail(&data[base_off..]).unwrap();
        assert_eq!(tail.count_word, 303);
        let path_off = base_off + tail.section_end;
        assert_eq!(path_off, 177632);
        let paths = parse_path_section(&data[path_off..]).unwrap();
        assert_eq!(paths.header_words, [0, 0, 0, 19]);
        assert_eq!(paths.paths.len(), 19);
        assert_eq!(paths.paths[0].name, "AIPath_campetry_to_levelstart");
        assert_eq!(paths.paths[0].trailer, [64, -1]);
        let shape_off = path_off + paths.section_end;
        let shapes = parse_shape_section(&data[shape_off..]).unwrap();
        assert_eq!(shapes.count_word, 8);
        assert_eq!(shapes.shapes.len(), 8);
        assert_eq!(shape_off + shapes.section_end, data.len());
        // Core: only the areas tail (count 1) fits this chain;
        // the following section uses a different record format.
        let Some(data) = load_areas("core") else {
            eprintln!("skipping real-file differential: core level.pak absent");
            return;
        };
        let areas = parse_areas(&data).unwrap();
        let nav = parse_nav_section(&data[areas.section_end..]).unwrap();
        let base_off = areas.section_end + nav.section_end;
        let tail = parse_areas_tail(&data[base_off..]).unwrap();
        assert_eq!(tail.count_word, 1);
        assert_eq!(tail.areas[0].name, "ForbiddenArea1");
        assert_eq!(base_off + tail.section_end, 2477);
    }

    #[test]
    fn synthetic_forcefield_and_scout_sections_parse() {
        // Forcefield: (0,2) header + 2 records.
        let mut ff = Vec::new();
        ff.extend_from_slice(&0u32.to_le_bytes());
        ff.extend_from_slice(&2u32.to_le_bytes());
        for (name, seventh) in [("AB3_Extra_Cost_Forcefield", 255.0f32), ("AB3_Extra_Cost_Grate", 296.0)] {
            ff.extend_from_slice(&(name.len() as u32).to_le_bytes());
            ff.extend_from_slice(name.as_bytes());
            for v in [100.0f32, 1662.0, 400.0, 240.0, 1666.0, 416.0, seventh] {
                ff.extend_from_slice(&v.to_le_bytes());
            }
            ff.extend_from_slice(&1u32.to_le_bytes());
            for v in [1.0f32, 2.0, 3.0] {
                ff.extend_from_slice(&v.to_le_bytes());
            }
        }
        let f = parse_forcefield_section(&ff).unwrap();
        assert_eq!(f.header_words, [0, 2]);
        assert_eq!(f.records.len(), 2);
        assert_eq!(f.records[0].bounds_value, [100.0, 1662.0, 400.0, 240.0, 1666.0, 416.0, 255.0]);
        assert_eq!(f.records[0].points, vec![[1.0, 2.0, 3.0]]);
        assert_eq!(f.records[1].bounds_value[6], 296.0);
        assert_eq!(f.section_end, ff.len());
        // Scout paths: (0,1) header + 1 trailed path record.
        let mut sp = Vec::new();
        sp.extend_from_slice(&0u32.to_le_bytes());
        sp.extend_from_slice(&1u32.to_le_bytes());
        sp.extend_from_slice(&synthetic_area_record("AB1_Scout_AI_Path1", &[[4.0, 5.0, 6.0]]));
        sp.extend_from_slice(&16i32.to_le_bytes());
        sp.extend_from_slice(&(-1i32).to_le_bytes());
        sp.extend_from_slice(&0u32.to_le_bytes()); // trailing word: not consumed
        let s = parse_scout_path_section(&sp).unwrap();
        assert_eq!(s.header_words, [0, 1]);
        assert_eq!(s.paths[0].trailer, [16, -1]);
        assert_eq!(s.section_end, sp.len() - 4);
        assert_eq!(&sp[s.section_end..], &[0, 0, 0, 0]);
    }

    #[test]
    fn forcefield_section_error_cases_do_not_panic() {
        assert_eq!(parse_forcefield_section(&[]), Err(BaiError::Truncated));
        assert_eq!(parse_scout_path_section(&[0u8; 7]), Err(BaiError::Truncated));
        // Absurd counts in the second header word.
        let mut bad = Vec::new();
        bad.extend_from_slice(&0u32.to_le_bytes());
        bad.extend_from_slice(&u32::MAX.to_le_bytes());
        assert!(matches!(parse_forcefield_section(&bad), Err(BaiError::InvalidLayout(_))));
        assert!(matches!(parse_scout_path_section(&bad), Err(BaiError::InvalidLayout(_))));
        // Truncated mid-points in a forcefield record.
        let mut bad = Vec::new();
        bad.extend_from_slice(&0u32.to_le_bytes());
        bad.extend_from_slice(&1u32.to_le_bytes());
        bad.extend_from_slice(&3u32.to_le_bytes());
        bad.extend_from_slice(b"Abc");
        for v in [1.0f32; 7] {
            bad.extend_from_slice(&v.to_le_bytes());
        }
        bad.extend_from_slice(&2u32.to_le_bytes());
        bad.extend_from_slice(&[0u8; 10]); // only 10 of 24 point bytes
        assert_eq!(parse_forcefield_section(&bad), Err(BaiError::Truncated));
    }

    #[test]
    fn real_core_forcefield_chain_matches_oracle() {
        let pak_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../extracted/game/Game/Levels/core/level.pak");
        let Ok(bytes) = std::fs::read(&pak_path) else {
            eprintln!("skipping real-file differential: {} absent", pak_path.display());
            return;
        };
        let pak = PakArchive::open(bytes).unwrap();
        let data = pak.extract("areasmission0.bai").unwrap();
        assert_eq!(data.len(), 7056);
        let areas = parse_areas(&data).unwrap();
        let nav = parse_nav_section(&data[areas.section_end..]).unwrap();
        let tail = parse_areas_tail(&data[areas.section_end + nav.section_end..]).unwrap();
        let ff_off = areas.section_end + nav.section_end + tail.section_end;
        assert_eq!(ff_off, 2477);
        let ff = parse_forcefield_section(&data[ff_off..]).unwrap();
        assert_eq!(ff.header_words, [0, 38]);
        assert_eq!(ff.records.len(), 38);
        assert_eq!(ff_off + ff.section_end, 6844);
        let r0 = &ff.records[0];
        assert_eq!(r0.name, "AB3_Extra_Cost_Forcefield");
        assert_eq!(r0.bounds_value, [100.0, 1662.0, 400.0, 240.0, 1666.0, 416.0, 255.0]);
        assert_eq!(r0.points.len(), 4);
        assert!(ff.records.iter().all(|r| r.points.len() == 4));
        assert!(ff.records.iter().all(|r| (0..3).all(|k| r.bounds_value[k] <= r.bounds_value[k + 3])));
        assert_eq!(ff.records[37].name, "AINavigationModifier_generator_extra_cost6");
        let sp_off = ff_off + ff.section_end;
        let sp = parse_scout_path_section(&data[sp_off..]).unwrap();
        assert_eq!(sp.header_words, [0, 3]);
        assert_eq!(sp.paths.len(), 3);
        assert_eq!(sp.paths[0].name, "AB1_Scout_AI_Path1");
        assert_eq!(sp.paths[0].trailer, [16, -1]);
        assert_eq!(sp.paths[2].name, "AIPath49");
        assert_eq!(sp_off + sp.section_end, 7052);
        // Lone zero u32 remains at EOF (not consumed).
        assert_eq!(&data[sp_off + sp.section_end..], &[0, 0, 0, 0]);
    }
}
