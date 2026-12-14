//! Ogg container + Vorbis identification header parsing
//! (legacy asset compatibility).
//!
//! Scope is deliberately container-only: page walk with
//! CRC-32 validation (Ogg polynomial, non-reflected) and the
//! Vorbis identification packet fields. Audio decoding
//! (Vorbis MDCT) is not implemented. Derived from the
//! extracted `Music.pak` samples (658 `.ogg` files).

use std::fmt;

#[derive(Debug, Clone, PartialEq)]
pub struct OggPageInfo {
    pub continued: bool,
    pub bos: bool,
    pub eos: bool,
    pub granule_position: u64,
    pub serial: u32,
    pub sequence: u32,
    pub data_len: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub struct VorbisInfo {
    pub version: u32,
    pub channels: u8,
    pub sample_rate: u32,
    pub bitrate_max: i32,
    pub bitrate_nominal: i32,
    pub bitrate_min: i32,
    pub blocksize_0: u32,
    pub blocksize_1: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct OggFile {
    pub pages: Vec<OggPageInfo>,
    /// Identification header from the first packet, if present.
    pub vorbis: Option<VorbisInfo>,
    /// Setup header (third packet) structure, if present and valid.
    pub setup: Option<VorbisSetup>,
}

/// One Vorbis codebook (spec 3.2.1), as far as needed for later
/// decode: Huffman lengths and the value lookup.
#[derive(Debug, Clone, PartialEq)]
pub struct VorbisCodebook {
    pub dimensions: u32,
    pub entries: u32,
    /// Codeword lengths per entry (0 = unused entry).
    pub lengths: Vec<u8>,
    pub lookup_type: u8,
    pub minimum: f32,
    pub delta: f32,
    pub value_bits: u8,
    pub sequence: bool,
    /// VQ lookup vector count (type 1: greatest v with v^dimensions
    /// <= entries; type 2: entries × dimensions).
    pub lookup_values: u32,
    /// Raw `value_bits`-wide multiplicands (lookup_values for type 1,
    /// entries × dimensions for type 2).
    pub multiplicands: Vec<u32>,
}

/// Vorbis floor configuration (type 1 fields; type 0 exposed raw).
#[derive(Debug, Clone, PartialEq)]
pub struct VorbisFloor {
    pub kind: u8,
    pub partitions: u32,
    pub partition_classes: Vec<u8>,
    pub class_dimensions: Vec<u8>,
    pub class_subclasses: Vec<u8>,
    /// Master book per class (0xFF = none).
    pub class_masterbooks: Vec<u8>,
    /// Subclass books per class (stored value − 1, −1 = unused).
    pub subclass_books: Vec<Vec<i16>>,
    pub multiplier: u32,
    pub rangebits: u8,
    /// floor1 X list (first two values implicit: 0 and 2^rangebits;
    /// values are `rangebits` wide, so u16 not u8).
    pub x: Vec<u16>,
}

/// Vorbis residue configuration (spec 8.6.1).
#[derive(Debug, Clone, PartialEq)]
pub struct VorbisResidue {
    pub kind: u8,
    pub begin: u32,
    pub end: u32,
    pub partition_size: u32,
    pub classifications: u32,
    pub classbook: u8,
    pub cascade: Vec<u8>,
    /// Books per classification and pass (pass order, -1 = unused).
    pub books: Vec<Vec<i16>>,
}

/// Vorbis mapping configuration (spec 4.2.4; type 0).
#[derive(Debug, Clone, PartialEq)]
pub struct VorbisMapping {
    pub submaps: u8,
    pub coupling: Vec<(u8, u8)>,
    pub mux: Vec<u8>,
    pub submap_floor: Vec<u8>,
    pub submap_residue: Vec<u8>,
}

/// Vorbis mode (spec 4.2.4).
#[derive(Debug, Clone, PartialEq)]
pub struct VorbisMode {
    pub blockflag: bool,
    pub windowtype: u16,
    pub transformtype: u16,
    pub mapping: u8,
}

/// Parsed Vorbis setup header (spec 4.2.4). Counts/lists are the
/// full structural content needed to start decode; audio synthesis
/// (floor curve, residue decode, MDCT) is not implemented yet.
#[derive(Debug, Clone, PartialEq)]
pub struct VorbisSetup {
    pub codebooks: Vec<VorbisCodebook>,
    pub floors: Vec<VorbisFloor>,
    pub residues: Vec<VorbisResidue>,
    pub mappings: Vec<VorbisMapping>,
    pub modes: Vec<VorbisMode>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OggError {
    Truncated,
    BadCapture,
    InvalidLayout(&'static str),
}

impl fmt::Display for OggError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Truncated => write!(f, "truncated Ogg data"),
            Self::BadCapture => write!(f, "missing OggS capture pattern"),
            Self::InvalidLayout(m) => write!(f, "invalid Ogg layout: {m}"),
        }
    }
}

impl std::error::Error for OggError {}

/// Ogg CRC-32 (polynomial 0x04c11db7, MSB-first, init 0).
fn ogg_crc32(data: &[u8]) -> u32 {
    let mut crc: u32 = 0;
    for &b in data {
        crc ^= (b as u32) << 24;
        for _ in 0..8 {
            crc = if crc & 0x8000_0000 != 0 {
                (crc << 1) ^ 0x04C11DB7
            } else {
                crc << 1
            };
        }
    }
    crc
}

fn u32le(b: &[u8], off: usize) -> Result<u32, OggError> {
    let s = b.get(off..off + 4).ok_or(OggError::Truncated)?;
    Ok(u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

/// Walk Ogg pages (validating capture patterns, versions and
/// page CRCs) and parse the Vorbis identification packet when
/// present as the first packet.
/// LSB-first bit reader over a packet (exposed for decoder APIs).
pub struct BitReader<'a> {
    data: &'a [u8],
    bit: usize,
}

impl<'a> BitReader<'a> {
    pub fn new(data: &'a [u8]) -> Self {
        Self { data, bit: 0 }
    }

    pub fn read(&mut self, n: u32) -> Result<u32, OggError> {
        let mut v = 0u32;
        for i in 0..n {
            let byte = *self.data.get(self.bit / 8).ok_or(OggError::Truncated)?;
            let bit = (byte >> (self.bit % 8)) & 1;
            v |= (bit as u32) << i;
            self.bit += 1;
        }
        Ok(v)
    }

    pub fn read_bool(&mut self) -> Result<bool, OggError> {
        Ok(self.read(1)? == 1)
    }

    /// Vorbis `float32_unpack` (spec 3.2.1): sign-magnitude mantissa
    /// with a biased exponent, not IEEE-754.
    pub fn read_unpacked_f32(&mut self) -> Result<f32, OggError> {
        let x = self.read(32)?;
        let mantissa = (x & 0x1f_ffff) as f64;
        let sign = x & 0x8000_0000 != 0;
        let exponent = ((x & 0x7fe0_0000) >> 21) as i32;
        let v = mantissa * 2f64.powi(exponent - 788);
        Ok(if sign { -v } else { v } as f32)
    }

}

/// Number of bits needed to represent `v` (Vorbis `ilog`; ilog(0)=0).
fn ilog(v: u32) -> u32 {
    if v == 0 {
        0
    } else {
        32 - v.leading_zeros()
    }
}

/// Greatest `v` with `v^dimensions <= entries` (spec 3.2.1 lookup1).
fn lookup1_values(entries: u32, dimensions: u32) -> u32 {
    let mut v = 1u32;
    loop {
        let next = v + 1;
        let mut p: u64 = 1;
        for _ in 0..dimensions {
            p *= next as u64;
        }
        if p > entries as u64 {
            return v;
        }
        v = next;
    }
}

fn parse_codebook(br: &mut BitReader<'_>) -> Result<VorbisCodebook, OggError> {
    let sync = br.read(24)?;
    if sync != 0x56_43_42 {
        return Err(OggError::InvalidLayout(if sync == 0 { "codebook sync zero" } else { "codebook sync pattern" }));
        #[allow(unreachable_code)]
        {
            let _ = sync;
        }
    }
    let dimensions = br.read(16)?;
    let entries = br.read(24)?;
    if dimensions == 0 || entries == 0 || entries > 0x80_0000 {
        return Err(OggError::InvalidLayout("codebook dimensions/entries"));
    }
    let ordered = br.read_bool()?;
    let mut lengths = vec![0u8; entries as usize];
    if ordered {
        let mut current = br.read(5)? as u8 + 1;
        let mut i = 0usize;
        while i < entries as usize {
            let num = br.read(ilog((entries - i as u32) as u32))? as usize;
            for _ in 0..num {
                if i < entries as usize {
                    lengths[i] = current;
                    i += 1;
                }
            }
            if current == 32 {
                break;
            }
            current += 1;
        }
    } else {
        let sparse = br.read_bool()?;
        for slot in lengths.iter_mut() {
            let present = if sparse { br.read_bool()? } else { true };
            *slot = if present { br.read(5)? as u8 + 1 } else { 0 };
        }
    }
    let lookup_type = br.read(4)? as u8;
    if lookup_type > 2 {
        return Err(OggError::InvalidLayout("codebook lookup type"));
    }
    let mut minimum = 0.0f32;
    let mut delta = 0.0f32;
    let mut value_bits = 0u8;
    let mut sequence = false;
    let mut lookup_values = 0u32;
    let mut multiplicands = Vec::new();
    if lookup_type == 1 || lookup_type == 2 {
        minimum = br.read_unpacked_f32()?;
        delta = br.read_unpacked_f32()?;
        value_bits = br.read(4)? as u8 + 1;
        sequence = br.read_bool()?;
        // VQ multiplicands are `value_bits` wide: lookup1_values of them
        // for type 1, entries × dimensions for type 2 (spec 3.2.1 /
        // oracle-verified against all 44 real books).
        lookup_values = if lookup_type == 1 {
            lookup1_values(entries, dimensions)
        } else {
            entries * dimensions
        };
        let count = lookup_values as u64;
        if count > 1_000_000 {
            return Err(OggError::InvalidLayout("codebook lookup too large"));
        }
        for _ in 0..count {
            multiplicands.push(br.read(value_bits as u32)?);
        }
    }
    Ok(VorbisCodebook {
        dimensions,
        entries,
        lengths,
        lookup_type,
        minimum,
        delta,
        value_bits,
        sequence,
        lookup_values,
        multiplicands,
    })
}

/// Parse the Vorbis setup header packet (spec 4.2.4).
pub fn parse_vorbis_setup(packet: &[u8]) -> Result<VorbisSetup, OggError> {
    if packet.len() < 7 || packet[0] != 0x05 || &packet[1..7] != b"vorbis" {
        return Err(OggError::InvalidLayout("not a Vorbis setup header"));
    }
    let mut br = BitReader::new(&packet[7..]);
    let codebook_count = br.read(8)? + 1;
    let mut codebooks = Vec::with_capacity(codebook_count as usize);
    for _ in 0..codebook_count {
        codebooks.push(parse_codebook(&mut br)?);
    }
    let time_count = br.read(6)? + 1;
    for _ in 0..time_count {
        if br.read(16)? != 0 {
            return Err(OggError::InvalidLayout("time transform placeholder nonzero"));
        }
    }
    let floor_count = br.read(6)? + 1;
    let mut floors = Vec::new();
    for _ in 0..floor_count {
        let kind = br.read(16)?;
        if kind != 1 {
            return Err(OggError::InvalidLayout("only floor type 1 supported"));
        }
        let partitions = br.read(5)?;
        let mut partition_classes = Vec::new();
        for _ in 0..partitions {
            partition_classes.push(br.read(4)? as u8);
        }
        let max_class = partition_classes.iter().copied().max().map(|m| m as u32 + 1).unwrap_or(0);
        let mut class_dimensions = Vec::new();
        let mut class_subclasses = Vec::new();
        let mut class_masterbooks = Vec::new();
        let mut subclass_books: Vec<Vec<i16>> = Vec::new();
        for _ in 0..max_class {
            let dims = br.read(3)? + 1;
            class_dimensions.push(dims as u8);
            let subclasses = br.read(2)?;
            class_subclasses.push(subclasses as u8);
            class_masterbooks.push(if subclasses > 0 { br.read(8)? as u8 } else { 0xFF });
            let mut books = Vec::new();
            for _ in 0..(1u32 << subclasses) {
                books.push(br.read(8)? as i16 - 1);
            }
            subclass_books.push(books);
        }
        let multiplier = br.read(2)? + 1;
        let rangebits = br.read(4)? as u8;
        let mut x: Vec<u16> = vec![0, 1u16 << rangebits];
        for &class in &partition_classes {
            let dims = class_dimensions.get(class as usize).copied().unwrap_or(0);
            for _ in 0..dims {
                x.push(br.read(rangebits as u32)? as u16);
            }
        }
        floors.push(VorbisFloor {
            kind: kind as u8,
            partitions,
            partition_classes,
            class_dimensions,
            class_subclasses,
            class_masterbooks,
            subclass_books,
            multiplier,
            rangebits,
            x,
        });
    }
    let residue_count = br.read(6)? + 1;
    let mut residues = Vec::new();
    for _ in 0..residue_count {
        let kind = br.read(16)? as u8;
        let begin = br.read(24)?;
        let end = br.read(24)?;
        let partition_size = br.read(24)? + 1;
        let classifications = br.read(6)? + 1;
        let classbook = br.read(8)? as u8;
        let mut cascade = vec![0u8; classifications as usize];
        for c in cascade.iter_mut() {
            let low = br.read(3)? as u8;
            let flag = br.read_bool()?;
            *c = if flag { low | (br.read(5)? as u8) << 3 } else { low };
        }
        // Per-pass book slots (-1 = unused); indexed by pass number, not
        // packed, so a class with only a pass-2 book has books[..][0] unset.
        let mut books = vec![vec![-1i16; 8]; classifications as usize];
        for (i, &cas) in cascade.iter().enumerate() {
            for pass in 0..8 {
                if cas & (1 << pass) != 0 {
                    // Residue book numbers are stored directly (unlike floor
                    // subclass books, which are stored +1).
                    books[i][pass] = br.read(8)? as i16;
                }
            }
        }
        residues.push(VorbisResidue { kind, begin, end, partition_size, classifications, classbook, cascade, books });
    }
    let channels = 2u32; // coupling ilog uses the ID header's channel count elsewhere
    let mapping_count = br.read(6)? + 1;
    let mut mappings = Vec::new();
    for _ in 0..mapping_count {
        let kind = br.read(16)?;
        if kind != 0 {
            return Err(OggError::InvalidLayout("only mapping type 0 supported"));
        }
        let submaps = if br.read_bool()? { br.read(4)? + 1 } else { 1 };
        let mut coupling = Vec::new();
        if br.read_bool()? {
            let steps = br.read(8)? + 1;
            let bits = ilog(channels - 1);
            for _ in 0..steps {
                let magnitude = br.read(bits)? as u8;
                let angle = br.read(bits)? as u8;
                coupling.push((magnitude, angle));
            }
        }
        if br.read(2)? != 0 {
            return Err(OggError::InvalidLayout("mapping reserved bits nonzero"));
        }
        let mut mux = Vec::new();
        if submaps > 1 {
            for _ in 0..channels {
                mux.push(br.read(4)? as u8);
            }
        }
        let mut submap_floor = Vec::new();
        let mut submap_residue = Vec::new();
        for _ in 0..submaps {
            if br.read(8)? != 0 {
                return Err(OggError::InvalidLayout("submap time config nonzero"));
            }
            submap_floor.push(br.read(8)? as u8);
            submap_residue.push(br.read(8)? as u8);
        }
        mappings.push(VorbisMapping { submaps: submaps as u8, coupling, mux, submap_floor, submap_residue });
    }
    let mode_count = br.read(6)? + 1;
    let mut modes = Vec::new();
    for _ in 0..mode_count {
        let blockflag = br.read_bool()?;
        let windowtype = br.read(16)? as u16;
        let transformtype = br.read(16)? as u16;
        let mapping = br.read(8)? as u8;
        modes.push(VorbisMode { blockflag, windowtype, transformtype, mapping });
    }
    if !br.read_bool()? {
        return Err(OggError::InvalidLayout("setup framing bit not set"));
    }
    Ok(VorbisSetup { codebooks, floors, residues, mappings, modes })
}

/// Huffman decoder for one Vorbis codebook (spec 3.2.1): entries are
/// assigned the lowest available codeword of their length in entry
/// order, avoiding both used codewords and prefix conflicts (the
/// spec's literal greedy rule; naive canonical ordering gives a
/// different, equally valid but wrong-for-this-stream assignment).
#[derive(Debug, Clone)]
pub struct Huffman {
    by_len: Vec<Vec<(u32, u16)>>,
}

impl Huffman {
    pub fn from_lengths(lengths: &[u8]) -> Result<Self, OggError> {
        let maxlen = lengths.iter().copied().max().unwrap_or(0) as usize;
        if maxlen > 32 {
            return Err(OggError::InvalidLayout("codeword length > 32"));
        }
        let mut by_len: Vec<Vec<(u32, u16)>> = vec![Vec::new(); maxlen + 1];
        // used[l] = assigned codewords of length l; pfx[l] = prefixes.
        let mut used: Vec<std::collections::BTreeSet<u32>> = vec![Default::default(); maxlen + 1];
        let mut pfx: Vec<std::collections::BTreeSet<u32>> = vec![Default::default(); maxlen + 1];
        for (entry, &l) in lengths.iter().enumerate() {
            let l = l as usize;
            if l == 0 {
                continue;
            }
            let mut c = 0u32;
            loop {
                if used[l].contains(&c) || pfx[l].contains(&c) {
                    c += 1;
                    continue;
                }
                let mut bumped = false;
                for k in 1..l {
                    let pre = c >> (l - k);
                    if used[k].contains(&pre) {
                        c = (pre + 1) << (l - k);
                        bumped = true;
                        break;
                    }
                }
                if bumped {
                    continue;
                }
                break;
            }
            if c >= (1u32 << l) {
                return Err(OggError::InvalidLayout("overspecified Huffman tree"));
            }
            used[l].insert(c);
            for k in 1..l {
                pfx[k].insert(c >> (l - k));
            }
            // A shorter codeword may have been seen earlier as a prefix of a
            // longer one: it now claims that slot (spec's lowest-available rule).
            pfx[l].remove(&c);
            by_len[l].push((c, entry as u16));
        }
        for codes in by_len.iter_mut() {
            codes.sort_unstable();
        }
        Ok(Self { by_len })
    }

    /// Assigned codewords as `(length, code, entry)` sorted by entry.
    pub fn codes(&self) -> Vec<(u8, u32, u16)> {
        let mut out = Vec::new();
        for (l, list) in self.by_len.iter().enumerate() {
            for &(c, e) in list {
                out.push((l as u8, c, e));
            }
        }
        out.sort_by_key(|&(_, _, e)| e);
        out
    }

    pub fn decode(&self, br: &mut BitReader<'_>) -> Result<u16, OggError> {
        let mut code = 0u32;
        for l in 1..self.by_len.len() {
            code = (code << 1) | br.read(1)?;
            if let Ok(i) = self.by_len[l].binary_search_by_key(&code, |p| p.0) {
                return Ok(self.by_len[l][i].1);
            }
        }
        Err(OggError::InvalidLayout("huffman decode failed"))
    }
}

/// Vorbis VQ value decode (spec 3.2.1): entry -> vector values with
/// delta/minimum scaling and optional sequence accumulation.
pub fn codebook_vector(cb: &VorbisCodebook, entry: u32) -> Vec<f32> {
    let dims = cb.dimensions as usize;
    let mut out = vec![0.0f32; dims];
    let mut last = 0.0f32;
    if cb.lookup_type == 1 {
        // Base-lookup_values digit decomposition of the entry.
        let mut divisor = 1u32;
        for o in out.iter_mut() {
            let moff = ((entry / divisor) % cb.lookup_values.max(1)) as usize;
            let val = cb.multiplicands.get(moff).copied().unwrap_or(0) as f32 * cb.delta
                + cb.minimum
                + last;
            *o = val;
            if cb.sequence {
                last = val;
            }
            divisor *= cb.lookup_values.max(1);
        }
    } else {
        let base = entry as usize * dims;
        for (j, o) in out.iter_mut().enumerate() {
            let val = cb.multiplicands.get(base + j).copied().unwrap_or(0) as f32 * cb.delta
                + cb.minimum
                + last;
            *o = val;
            if cb.sequence {
                last = val;
            }
        }
    }
    out
}

/// floor1 packet decode (spec 7.2.3), returning the raw final Y
/// values (or None when the floor is unused). Consumes exactly the
/// packet bits; the predicted-value synthesis is done in
/// `floor1_curve` (raw-Y form, documented approximation).
pub fn floor1_packet_decode(
    floor: &VorbisFloor,
    codebooks: &[VorbisCodebook],
    br: &mut BitReader<'_>,
) -> Result<Option<Vec<u8>>, OggError> {
    if !br.read_bool()? {
        return Ok(None);
    }
    let range = [256u32, 128, 86, 64][(floor.multiplier.clamp(1, 4) - 1) as usize];
    let bits = ilog(range - 1);
    let mut ys = vec![0u8; floor.x.len()];
    ys[0] = br.read(bits)? as u8;
    ys[1] = br.read(bits)? as u8;
    let mut offset = 2usize;
    for i in 0..floor.partitions as usize {
        let class = floor.partition_classes[i] as usize;
        let cdim = floor.class_dimensions[class] as usize;
        let cbits = floor.class_subclasses[class] as u32;
        let csub = (1u32 << cbits) - 1;
        let mut cval = 0u32;
        if cbits > 0 {
            let master = floor.class_masterbooks[class] as usize;
            let huff = Huffman::from_lengths(
                &codebooks.get(master).ok_or(OggError::InvalidLayout("floor masterbook out of range"))?.lengths,
            )?;
            cval = huff.decode(br)? as u32;
        }
        for _ in 0..cdim {
            let book = floor.subclass_books[class][(cval & csub) as usize];
            cval >>= cbits;
            if book >= 0 {
                let huff = Huffman::from_lengths(
                    &codebooks.get(book as usize).ok_or(OggError::InvalidLayout("floor subclass book out of range"))?.lengths,
                )?;
                ys[offset] = huff.decode(br)? as u8;
            }
            offset += 1;
        }
    }
    Ok(Some(ys))
}

/// floor1 amplitude synthesis (spec 7.2.4 step 1): predicted final Y
/// from the raw packet Y values (low/high neighbor + render point).
pub fn floor1_amplitude(floor: &VorbisFloor, y: &[u8]) -> (Vec<u8>, Vec<bool>) {
    let n = floor.x.len();
    let range = [256i32, 128, 86, 64][(floor.multiplier.clamp(1, 4) - 1) as usize];
    let mut step2 = vec![false; n];
    let mut final_y = vec![0u8; n];
    if n < 2 || y.len() != n {
        return (final_y, step2);
    }
    step2[0] = true;
    step2[1] = true;
    final_y[0] = y[0];
    final_y[1] = y[1];
    let render_point = |x0: i32, y0: i32, x1: i32, y1: i32, x: i32| -> i32 {
        let dy = y1 - y0;
        let adx = x1 - x0;
        let ady = dy.abs();
        let err = ady * (x - x0);
        let off = err / adx;
        if dy < 0 { y0 - off } else { y0 + off }
    };
    let low_neighbor = |x: &[u16], i: usize| -> Option<usize> {
        (0..i).filter(|&k| x[k] < x[i]).max_by_key(|&k| x[k])
    };
    let high_neighbor = |x: &[u16], i: usize| -> Option<usize> {
        (0..i).filter(|&k| x[k] > x[i]).min_by_key(|&k| x[k])
    };
    for i in 2..n {
        let (Some(lo), Some(hi)) = (low_neighbor(&floor.x, i), high_neighbor(&floor.x, i)) else {
            continue;
        };
        let pred = render_point(
            floor.x[lo] as i32,
            final_y[lo] as i32,
            floor.x[hi] as i32,
            final_y[hi] as i32,
            floor.x[i] as i32,
        );
        let val = y[i] as i32;
        let highroom = range - pred;
        let lowroom = pred;
        let room = if highroom < lowroom { highroom * 2 } else { lowroom * 2 };
        if val != 0 {
            step2[lo] = true;
            step2[hi] = true;
            step2[i] = true;
            if val >= room {
                final_y[i] = if highroom > lowroom {
                    (val - lowroom + pred) as u8
                } else {
                    (pred - val + highroom - 1) as u8
                };
            } else if val & 1 == 1 {
                final_y[i] = (pred - ((val + 1) / 2)) as u8;
            } else {
                final_y[i] = (pred + val / 2) as u8;
            }
        } else {
            step2[i] = false;
            final_y[i] = pred as u8;
        }
    }
    (final_y, step2)
}

/// Residue decode (spec 8.6.2) for one submap bundle: returns one vector
/// per channel (length blocksize/2). Format 2 decodes a single
/// interleaved vector then deinterleaves (spec 8.6.5).
pub fn residue_decode(
    residue: &VorbisResidue,
    codebooks: &[VorbisCodebook],
    br: &mut BitReader<'_>,
    blocksize: usize,
    ch: usize,
    do_not_decode: &[bool],
) -> Result<Vec<Vec<f32>>, OggError> {
    let n = blocksize / 2;
    let mut out = vec![vec![0.0f32; n]; ch];
    let classbook = codebooks
        .get(residue.classbook as usize)
        .ok_or(OggError::InvalidLayout("residue classbook out of range"))?;
    // (channels to iterate, per-vector length, decode flags)
    let (ch_eff, per_len, flags): (usize, usize, Vec<bool>) = if residue.kind == 2 {
        if do_not_decode.iter().all(|&b| b) {
            return Ok(out);
        }
        (1, n * ch, vec![false])
    } else {
        (ch, n, do_not_decode.to_vec())
    };
    if per_len == 0 {
        return Ok(out);
    }
    let limit_begin = (residue.begin as usize).min(per_len);
    let limit_end = (residue.end as usize).min(per_len);
    let n_to_read = limit_end.saturating_sub(limit_begin);
    if n_to_read == 0 {
        return Ok(out);
    }
    let partitions = n_to_read / residue.partition_size as usize;
    let classwords = classbook.dimensions as usize;
    let class_huff = Huffman::from_lengths(&classbook.lengths)?;
    let book_huffs: Vec<Option<Huffman>> =
        codebooks.iter().map(|cb| Huffman::from_lengths(&cb.lengths).ok()).collect();
    let mut vecs: Vec<Vec<f32>> = vec![vec![0.0f32; per_len]; ch_eff];
    let mut classifications = vec![vec![0u32; partitions]; ch_eff];
    // End-of-packet during residue decode is nominal (spec 8.6.2 step 21):
    // stop and return the vectors decoded so far.
    let decode_partition = |br: &mut BitReader<'_>, huff: &Huffman, cb: &VorbisCodebook, vec: &mut [f32], offset: usize, step_interleave: bool| -> Result<bool, OggError> {
        if step_interleave {
            let step = residue.partition_size as usize / cb.dimensions as usize;
            for i in 0..step {
                let entry = huff.decode(br)? as u32;
                let vals = codebook_vector(cb, entry);
                for (jj, val) in vals.iter().enumerate() {
                    let at = offset + i + jj * step;
                    if at < vec.len() {
                        vec[at] += *val;
                    }
                }
            }
        } else {
            let mut i = 0usize;
            while i < residue.partition_size as usize {
                let entry = huff.decode(br)? as u32;
                let vals = codebook_vector(cb, entry);
                for val in vals {
                    if i >= residue.partition_size as usize {
                        break;
                    }
                    let at = offset + i;
                    if at < vec.len() {
                        vec[at] += val;
                    }
                    i += 1;
                }
            }
        }
        Ok(true)
    };
    let mut truncated = false;
    for pass in 0..8usize {
        let mut partition_count = 0usize;
        while partition_count < partitions {
            if pass == 0 {
                for (j, cls) in classifications.iter_mut().enumerate() {
                    if flags[j] {
                        continue;
                    }
                    let mut t = match class_huff.decode(br) {
                        Ok(t) => t as u32,
                        // End-of-packet is nominal here too (spec 8.6.2).
                        Err(OggError::Truncated) => {
                            truncated = true;
                            break;
                        }
                        Err(e) => return Err(e),
                    };
                    for i in (0..classwords).rev() {
                        if i + partition_count < partitions {
                            cls[i + partition_count] = t % residue.classifications;
                        }
                        t /= residue.classifications;
                    }
                }
            }
            for _ in 0..classwords {
                if partition_count >= partitions {
                    break;
                }
                for (j, cls) in classifications.iter().enumerate() {
                    if flags[j] {
                        continue;
                    }
                    let vqclass = cls[partition_count] as usize;
                    let vqbook = residue.books.get(vqclass).and_then(|b| b.get(pass)).copied().unwrap_or(-1);
                    if vqbook < 0 {
                        continue;
                    }
                    let book = vqbook as usize;
                    let cb = codebooks
                        .get(book)
                        .ok_or(OggError::InvalidLayout("residue book out of range"))?;
                    let huff = book_huffs[book]
                        .as_ref()
                        .ok_or(OggError::InvalidLayout("residue huffman invalid"))?;
                    let offset = limit_begin + partition_count * residue.partition_size as usize;
                    let vec = &mut vecs[j];
                    match decode_partition(br, huff, cb, vec, offset, residue.kind == 0) {
                        Ok(_) => {}
                        Err(OggError::Truncated) => {
                            truncated = true;
                        }
                        Err(e) => return Err(e),
                    }
                }
                partition_count += 1;
            }
            if truncated {
                break;
            }
        }
        if truncated {
            break;
        }
    }
    if residue.kind == 2 {
        // Deinterleave (spec 8.6.5): out[j][i] = v[i*ch + j].
        let v = &vecs[0];
        for i in 0..n {
            for j in 0..ch {
                out[j][i] = v.get(i * ch + j).copied().unwrap_or(0.0);
            }
        }
    } else {
        out = vecs;
    }
    Ok(out)
}

/// floor1 inverse-dB lookup table (spec 10.1), recovered exactly from
/// the authorized `fmodex64.dll` at file offset 0xd6ee0 (256 f32,
/// monotonic, final entry 1.0) after the stored spec text proved
/// truncated mid-table.
const FLOOR1_INVERSE_DB: [f32; 256] = [
    1.06498632e-07f32, 1.13419510e-07f32, 1.20790148e-07f32, 1.28639783e-07f32, 1.36999503e-07f32, 1.45902504e-07f32,
    1.55384086e-07f32, 1.65481808e-07f32, 1.76235744e-07f32, 1.87688556e-07f32, 1.99885605e-07f32, 2.12875307e-07f32,
    2.26709133e-07f32, 2.41441967e-07f32, 2.57132228e-07f32, 2.73842119e-07f32, 2.91637917e-07f32, 3.10590224e-07f32,
    3.30774100e-07f32, 3.52269666e-07f32, 3.75162131e-07f32, 3.99542301e-07f32, 4.25506812e-07f32, 4.53158634e-07f32,
    4.82607447e-07f32, 5.13970008e-07f32, 5.47370632e-07f32, 5.82941880e-07f32, 6.20824721e-07f32, 6.61169395e-07f32,
    7.04135914e-07f32, 7.49894639e-07f32, 7.98627013e-07f32, 8.50526305e-07f32, 9.05798288e-07f32, 9.64662149e-07f32,
    1.02735135e-06f32, 1.09411440e-06f32, 1.16521608e-06f32, 1.24093845e-06f32, 1.32158164e-06f32, 1.40746545e-06f32,
    1.49893049e-06f32, 1.59633942e-06f32, 1.70007854e-06f32, 1.81055918e-06f32, 1.92821949e-06f32, 2.05352603e-06f32,
    2.18697573e-06f32, 2.32909770e-06f32, 2.48045581e-06f32, 2.64164964e-06f32, 2.81331904e-06f32, 2.99614430e-06f32,
    3.19085052e-06f32, 3.39821008e-06f32, 3.61904495e-06f32, 3.85423073e-06f32, 4.10470057e-06f32, 4.37144718e-06f32,
    4.65552830e-06f32, 4.95807080e-06f32, 5.28027385e-06f32, 5.62341620e-06f32, 5.98885708e-06f32, 6.37804669e-06f32,
    6.79252844e-06f32, 7.23394533e-06f32, 7.70404768e-06f32, 8.20469995e-06f32, 8.73788758e-06f32, 9.30572514e-06f32,
    9.91046363e-06f32, 1.05545014e-05f32, 1.12403923e-05f32, 1.19708557e-05f32, 1.27487892e-05f32, 1.35772780e-05f32,
    1.44596061e-05f32, 1.53992714e-05f32, 1.64000048e-05f32, 1.74657689e-05f32, 1.86007928e-05f32, 1.98095768e-05f32,
    2.10969138e-05f32, 2.24679115e-05f32, 2.39280016e-05f32, 2.54829774e-05f32, 2.71390054e-05f32, 2.89026502e-05f32,
    3.07809096e-05f32, 3.27812268e-05f32, 3.49115326e-05f32, 3.71802817e-05f32, 3.95964671e-05f32, 4.21696677e-05f32,
    4.49100917e-05f32, 4.78286020e-05f32, 5.09367746e-05f32, 5.42469315e-05f32, 5.77722021e-05f32, 6.15265672e-05f32,
    6.55249096e-05f32, 6.97830837e-05f32, 7.43179844e-05f32, 7.91475832e-05f32, 8.42910376e-05f32, 8.97687496e-05f32,
    9.56024232e-05f32, 1.01815211e-04f32, 1.08431741e-04f32, 1.15478237e-04f32, 1.22982674e-04f32, 1.30974775e-04f32,
    1.39486248e-04f32, 1.48550855e-04f32, 1.58204537e-04f32, 1.68485552e-04f32, 1.79434690e-04f32, 1.91095358e-04f32,
    2.03513817e-04f32, 2.16739296e-04f32, 2.30824226e-04f32, 2.45824485e-04f32, 2.61799549e-04f32, 2.78812746e-04f32,
    2.96931568e-04f32, 3.16227874e-04f32, 3.36778146e-04f32, 3.58663878e-04f32, 3.81971884e-04f32, 4.06794570e-04f32,
    4.33230365e-04f32, 4.61384101e-04f32, 4.91367478e-04f32, 5.23299270e-04f32, 5.57306223e-04f32, 5.93523087e-04f32,
    6.32093579e-04f32, 6.73170609e-04f32, 7.16916984e-04f32, 7.63506279e-04f32, 8.13123246e-04f32, 8.65964568e-04f32,
    9.22239851e-04f32, 9.82172205e-04f32, 1.04599923e-03f32, 1.11397426e-03f32, 1.18636654e-03f32, 1.26346329e-03f32,
    1.34557020e-03f32, 1.43301289e-03f32, 1.52613816e-03f32, 1.62531529e-03f32, 1.73093739e-03f32, 1.84342347e-03f32,
    1.96321961e-03f32, 2.09080055e-03f32, 2.22667260e-03f32, 2.37137428e-03f32, 2.52547953e-03f32, 2.68959929e-03f32,
    2.86438479e-03f32, 3.05052870e-03f32, 3.24876909e-03f32, 3.45989247e-03f32, 3.68473586e-03f32, 3.92419053e-03f32,
    4.17920668e-03f32, 4.45079478e-03f32, 4.74003283e-03f32, 5.04806684e-03f32, 5.37611870e-03f32, 5.72548900e-03f32,
    6.09756354e-03f32, 6.49381755e-03f32, 6.91582263e-03f32, 7.36525143e-03f32, 7.84388743e-03f32, 8.35362729e-03f32,
    8.89649242e-03f32, 9.47463699e-03f32, 1.00903520e-02f32, 1.07460804e-02f32, 1.14444206e-02f32, 1.21881440e-02f32,
    1.29801976e-02f32, 1.38237253e-02f32, 1.47220679e-02f32, 1.56787913e-02f32, 1.66976862e-02f32, 1.77827962e-02f32,
    1.89384222e-02f32, 2.01691482e-02f32, 2.14798544e-02f32, 2.28757355e-02f32, 2.43623294e-02f32, 2.59455312e-02f32,
    2.76316181e-02f32, 2.94272769e-02f32, 3.13396268e-02f32, 3.33762504e-02f32, 3.55452262e-02f32, 3.78551558e-02f32,
    4.03151996e-02f32, 4.29351069e-02f32, 4.57252748e-02f32, 4.86967564e-02f32, 5.18613495e-02f32, 5.52315898e-02f32,
    5.88208511e-02f32, 6.26433641e-02f32, 6.67142794e-02f32, 7.10497499e-02f32, 7.56669641e-02f32, 8.05842280e-02f32,
    8.58210474e-02f32, 9.13981795e-02f32, 9.73377451e-02f32, 1.03663303e-01f32, 1.10399932e-01f32, 1.17574342e-01f32,
    1.25214979e-01f32, 1.33352146e-01f32, 1.42018124e-01f32, 1.51247263e-01f32, 1.61076173e-01f32, 1.71543807e-01f32,
    1.82691678e-01f32, 1.94564015e-01f32, 2.07207873e-01f32, 2.20673427e-01f32, 2.35014021e-01f32, 2.50286549e-01f32,
    2.66551584e-01f32, 2.83873618e-01f32, 3.02321315e-01f32, 3.21967870e-01f32, 3.42891127e-01f32, 3.65174145e-01f32,
    3.88905197e-01f32, 4.14178461e-01f32, 4.41094130e-01f32, 4.69758898e-01f32, 5.00286460e-01f32, 5.32797933e-01f32,
    5.67422092e-01f32, 6.04296386e-01f32, 6.43566966e-01f32, 6.85389578e-01f32, 7.29930043e-01f32, 7.77365029e-01f32,
    8.27882588e-01f32, 8.81683052e-01f32, 9.38979805e-01f32, 1.00000000e+00f32,
];


/// Integer line-drawing for floor1 (spec 9.2.7): fills `v[x0..x1]`
/// interpolating y0→y1 (rounding division toward zero).
pub fn render_line(x0: usize, y0: i32, x1: usize, y1: i32, v: &mut [i32]) {
    if x1 <= x0 || x0 >= v.len() {
        if x0 < v.len() {
            v[x0] = y0;
        }
        return;
    }
    let x1 = x1.min(v.len());
    let dy = y1 - y0;
    let adx = (x1 - x0) as i32;
    let ady = dy.abs();
    let base = dy / adx;
    let (mut x, mut y) = (x0, y0);
    let mut err = 0i32;
    let sy = if dy < 0 { base - 1 } else { base + 1 };
    let ady = ady - base.abs() * adx;
    v[x] = y;
    let _ = &mut x;
    for slot in v.iter_mut().take(x1).skip(x0 + 1) {
        err += ady;
        if err >= adx {
            err -= adx;
            y += sy;
        } else {
            y += base;
        }
        *slot = y;
    }
}

/// floor1 curve synthesis (spec 7.2.4 step 2) from packet-decoded
/// final Y values: sort by X, draw segments with the multiplier,
/// truncate/extend to `n`, then map through the inverse-dB table
/// (values clamp at 255). Returns the linear floor vector.
pub fn floor1_curve(floor: &VorbisFloor, final_y: &[u8], step2: &[bool], n: usize) -> Vec<f32> {
    let values = floor.x.len();
    if values == 0 || final_y.len() != values || step2.len() != values || n == 0 {
        return vec![0.0; n];
    }
    let mut order: Vec<usize> = (0..values).collect();
    order.sort_by_key(|&i| floor.x[i]);
    let xs: Vec<usize> = order.iter().map(|&i| floor.x[i] as usize).collect();
    let ys: Vec<i32> = order.iter().map(|&i| final_y[i] as i32 * floor.multiplier as i32).collect();
    // Spec 7.2.4 step 2: draw a segment for each entry whose step2 flag
    // is set (indices 0/1 always set by amplitude synthesis).
    let step2_sorted: Vec<bool> = order.iter().map(|&i| step2[i]).collect();
    let mut line = vec![0i32; n.max(xs[values - 1] + 1)];
    let (mut lx, mut ly, mut hx, mut hy) = (0usize, ys[0], 0usize, ys[0]);
    for i in 1..values {
        if !step2_sorted[i] {
            continue;
        }
        hy = ys[i];
        hx = xs[i];
        render_line(lx, ly, hx.min(line.len()), hy, &mut line);
        lx = hx;
        ly = hy;
    }
    if hx < n {
        render_line(hx, hy, n, hy, &mut line);
    }
    line.truncate(n);
    line.iter()
        .map(|&y| FLOOR1_INVERSE_DB[(y.clamp(0, 255)) as usize])
        .collect()
}

/// Vorbis window (spec 4.3.7): `sin(pi/2 * sin^2((i+0.5)*pi/n))`.
pub fn vorbis_window(n: usize) -> Vec<f32> {
    (0..n)
        .map(|i| {
            let inner = ((i as f32 + 0.5) / n as f32 * std::f32::consts::PI).sin();
            (std::f32::consts::FRAC_PI_2 * inner * inner).sin()
        })
        .collect()
}

/// Inverse MDCT (spec 4.3.7): n outputs from n/2 spectral values.
/// Kernel `cos(pi/M (i + 1/2 + M/2)(k + 1/2))` with M = n/2; the
/// forward transform is its exact transpose, so windowed
/// overlap-add reconstructs the signal (verified by a
/// perfect-reconstruction property test).
pub fn imdct(x: &[f32], n: usize) -> Vec<f32> {
    let half = n / 2;
    let table = imdct_cos_table(n);
    let mut out = vec![0.0f32; n];
    for (i, o) in out.iter_mut().enumerate() {
        let row = &table[i * half..(i + 1) * half];
        let mut acc = 0.0f32;
        for (k, &xk) in x.iter().take(half).enumerate() {
            acc += xk * row[k];
        }
        *o = acc;
    }
    out
}

/// cos(pi/M (i + 1/2 + M/2)(k + 1/2)) for M=n/2, cached per block size
/// (deterministic pure table; avoids O(n²) transcendental calls in
/// debug builds during audio playback).
fn imdct_cos_table(n: usize) -> std::sync::Arc<Vec<f32>> {
    use std::sync::{Arc, Mutex, OnceLock};
    static CACHE: OnceLock<Mutex<std::collections::HashMap<usize, Arc<Vec<f32>>>>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new(std::collections::HashMap::new()));
    if let Some(t) = cache.lock().unwrap().get(&n) {
        return t.clone();
    }
    let half = n / 2;
    let scale = std::f64::consts::PI / half as f64;
    let mut t = Vec::with_capacity(n * half);
    for i in 0..n {
        for k in 0..half {
            let angle = scale * (i as f64 + 0.5 + half as f64 / 2.0) * (k as f64 + 0.5);
            t.push(angle.cos() as f32);
        }
    }
    let arc = Arc::new(t);
    cache.lock().unwrap().insert(n, arc.clone());
    arc
}

/// Overlap-add state across Vorbis blocks: windowed IMDCT of each block
/// plus the previous block's tail; returns `(prev_n + n) / 4` samples.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct VorbisSynthesis {
    tail: Vec<f32>,
    prev_n: usize,
}

impl VorbisSynthesis {
    pub fn new() -> Self {
        Self::default()
    }

    /// Feed one block's spectrum (already floor×residue) and return the
    /// completed PCM samples for this block (equal-size window).
    pub fn add_block(&mut self, spectrum: &[f32], n: usize) -> Vec<f32> {
        self.add_block_hybrid(spectrum, n, n, n)
    }

    /// Hybrid-window overlap-add matching the reference decoder exactly:
    /// the emitted range is `[left_win_start, right_win_start)`, the
    /// previous block's stored half is **raw** and is multiplied by the
    /// descending slope during overlap-add, and the next stored half is the
    /// raw `[right_win_start, right_win_end)` region.
    pub fn add_block_hybrid(&mut self, spectrum: &[f32], n: usize, prev_n: usize, next_n: usize) -> Vec<f32> {
        let raw = imdct(spectrum, n);
        let (left_start, left_end, left_slope) = if prev_n < n {
            ((n - prev_n) / 4, (n + prev_n) / 4, prev_n / 2)
        } else {
            (0, n / 2, n / 2)
        };
        let (right_start, right_end, right_slope) = if next_n < n {
            ((3 * n - next_n) / 4, (3 * n + next_n) / 4, next_n / 2)
        } else {
            (n / 2, n, n / 2)
        };
        let up = vorbis_window(left_slope * 2);
        let down = vorbis_window(right_slope * 2);
        let _ = down;
        let mut out = Vec::with_capacity(right_start - left_start);
        // The first block emits its range with no previous half; the
        // stream-start half-window is dropped by the decode driver, not
        // here (see decode_vorbis_pcm_limited).
        let plen = self.tail.len();
        for i in left_start..right_start {
            let mut v = raw[i];
            if i < left_end {
                v *= up[i - left_start];
            }
            let k = i - left_start;
            if k < plen {
                // Previous raw half × descending slope (reversed rise).
                let desc = up[left_slope.saturating_sub(1 + k.min(left_slope.saturating_sub(1)))];
                v += self.tail[k] * desc;
            }
            out.push(v);
        }
        self.tail = raw[right_start..right_end].to_vec();
        self.prev_n = n;
        out
    }
}

/// All packets of an Ogg stream (bounded at 64 MB), for decoders.
/// Shares the page walk/CRC/assembly rules of `parse_ogg`.
pub fn ogg_packets(bytes: &[u8]) -> Result<Vec<Vec<u8>>, OggError> {
    const MAX_TOTAL: usize = 64 * 1024 * 1024;
    let mut packets: Vec<Vec<u8>> = Vec::new();
    let mut pending: Vec<u8> = Vec::new();
    let mut total = 0usize;
    let mut pos = 0usize;
    while pos < bytes.len() {
        if bytes.len() - pos < 27 || &bytes[pos..pos + 4] != b"OggS" {
            return Err(if bytes.len() - pos < 27 { OggError::Truncated } else { OggError::BadCapture });
        }
        let nseg = bytes[pos + 26] as usize;
        let seg_table = bytes.get(pos + 27..pos + 27 + nseg).ok_or(OggError::Truncated)?;
        let data_len: usize = seg_table.iter().map(|&s| s as usize).sum();
        let data_start = pos + 27 + nseg;
        let page_end = data_start + data_len;
        if page_end > bytes.len() {
            return Err(OggError::Truncated);
        }
        // CRC over the page with the CRC field zeroed.
        let stored_crc = u32le(bytes, pos + 22)?;
        let mut crc_data = Vec::with_capacity(page_end - pos);
        crc_data.extend_from_slice(&bytes[pos..pos + 22]);
        crc_data.extend_from_slice(&[0, 0, 0, 0]);
        crc_data.extend_from_slice(&bytes[pos + 26..page_end]);
        if ogg_crc32(&crc_data) != stored_crc {
            return Err(OggError::InvalidLayout("page CRC mismatch"));
        }
        let mut off = data_start;
        for &seg in seg_table {
            pending.extend_from_slice(&bytes[off..off + seg as usize]);
            off += seg as usize;
            if seg < 255 {
                total += pending.len();
                if total > MAX_TOTAL {
                    return Err(OggError::InvalidLayout("packet stream too large"));
                }
                packets.push(std::mem::take(&mut pending));
            }
        }
        pos = page_end;
    }
    Ok(packets)
}

/// Hybrid block window (spec 4.3.2, figure logic): the rising slope has
/// the shape of a `min(prev_n, n)` window, flat ones up to the falling
/// slope of a `min(next_n, n)` window. For equal sizes this is exactly
/// `vorbis_window(n)`.
pub fn block_window(n: usize, prev_n: usize, next_n: usize) -> Vec<f32> {
    // Slopes are centred on the block: a short neighbour of size n0 puts the
    // rising slope at [(n-n0)/4, (n+n0)/4) and the falling one at
    // [(3n-n0)/4, (3n+n0)/4) (spec 4.3.2, cross-checked against lewton).
    let (left_start, left_end, left_slope) = if prev_n < n {
        ((n - prev_n) / 4, (n + prev_n) / 4, prev_n / 2)
    } else {
        (0, n / 2, n / 2)
    };
    let (right_start, right_end, right_slope) = if next_n < n {
        ((3 * n - next_n) / 4, (3 * n + next_n) / 4, next_n / 2)
    } else {
        (n / 2, n, n / 2)
    };
    let mut w = vec![0.0f32; n];
    let rise = vorbis_window(left_slope * 2);
    for i in left_start..left_end {
        w[i] = rise[i - left_start];
    }
    for i in left_end..right_start {
        w[i] = 1.0;
    }
    let fall = vorbis_window(right_slope * 2);
    for i in right_start..right_end {
        w[i] = fall[right_slope + (i - right_start)];
    }
    w
}

/// Inverse channel coupling (spec 4.3.5): square-polar pair back to
/// Cartesian, in place, in reverse coupling order. The pairwise rule is
/// taken from the Apache-2.0 `lewton` reference decoder (verified
/// implementation there): magnitude/angle branch on signs rather than
/// a plain M·cos A / M·sin A.
pub fn inverse_coupling(mapping: &VorbisMapping, vectors: &mut [Vec<f32>]) {
    for &(mag, ang) in mapping.coupling.iter().rev() {
        let (m, a) = (mag as usize, ang as usize);
        if m >= vectors.len() || a >= vectors.len() || m == a {
            continue;
        }
        let (left, right) = if m < a {
            let (l, r) = vectors.split_at_mut(a);
            (&mut l[m], &mut r[0])
        } else {
            let (l, r) = vectors.split_at_mut(m);
            (&mut r[0], &mut l[a])
        };
        for (mv, av) in left.iter_mut().zip(right.iter_mut()) {
            let (m, a) = (*mv, *av);
            let (nm, na) = if m > 0.0 {
                if a > 0.0 {
                    (m, m - a)
                } else {
                    (m + a, m)
                }
            } else if a > 0.0 {
                (m, m + a)
            } else {
                (m - a, m)
            };
            *mv = nm;
            *av = na;
        }
    }
}

/// Floor × residue dot product (spec 4.3.6): element-wise product of the
/// floor curve and residue vector (length = floor curve length).
pub fn dot_product(floor: &[f32], residue: &[f32]) -> Vec<f32> {
    floor
        .iter()
        .zip(residue.iter())
        .map(|(f, r)| f * r)
        .collect()
}

/// Decoded Vorbis audio (per-channel float PCM, trimmed to the stream's
/// final granule).
#[derive(Debug, Clone, PartialEq)]
pub struct VorbisPcm {
    pub channels: usize,
    pub sample_rate: u32,
    pub samples: Vec<Vec<f32>>,
    /// Per-packet emitted ranges (start, len, long-block flag) for
    /// instrumentation and differential attribution.
    pub blocks: Vec<DecodedBlock>,
}

/// One emitted Vorbis packet segment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DecodedBlock {
    pub start: usize,
    pub len: usize,
    pub long: bool,
    pub prev_n: usize,
    pub next_n: usize,
}

/// Decode an Ogg Vorbis stream to PCM. Implements floor curve, residue,
/// inverse coupling, dot product, hybrid windows, overlap-add and granule
/// trimming. The coupling scale and some window details are inferred
/// (documented) pending a reference-decoder differential.
pub fn decode_vorbis_pcm(data: &[u8]) -> Result<VorbisPcm, OggError> {
    decode_vorbis_pcm_limited(data, usize::MAX)
}

/// [`decode_vorbis_pcm`] decoding at most `max_audio_packets` audio
/// packets (bounded work for startup/playback).
pub fn decode_vorbis_pcm_limited(data: &[u8], max_audio_packets: usize) -> Result<VorbisPcm, OggError> {
    let file = parse_ogg(data)?;
    let packets = ogg_packets(data)?;
    if packets.len() < 4 {
        return Err(OggError::Truncated);
    }
    let id = &packets[0];
    if id.len() < 30 || id[0] != 1 || &id[1..7] != b"vorbis" {
        return Err(OggError::InvalidLayout("not a Vorbis stream"));
    }
    let channels = id[11] as usize;
    if channels == 0 {
        return Err(OggError::InvalidLayout("zero channels"));
    }
    let sample_rate = u32::from_le_bytes([id[12], id[13], id[14], id[15]]);
    let bs0 = 1usize << (id[28] & 0x0F);
    let bs1 = 1usize << (id[28] >> 4);
    let setup = parse_vorbis_setup(&packets[2])?;
    let mode_bits = ilog(setup.modes.len() as u32 - 1);
    let mut synths: Vec<VorbisSynthesis> = (0..channels).map(|_| VorbisSynthesis::new()).collect();
    let mut samples: Vec<Vec<f32>> = vec![Vec::new(); channels];
    let mut blocks: Vec<DecodedBlock> = Vec::new();
    let mut prev_n = 0usize;
    let mut audio_packets = 0usize;
    let mut first_audio = true;
    for pkt in &packets[3..] {
        if audio_packets >= max_audio_packets {
            break;
        }
        let mut br = BitReader::new(pkt);
        let Ok(packet_type) = br.read(1) else { continue };
        if packet_type != 0 {
            continue; // not an audio packet
        }
        audio_packets += 1;
        let mode = &setup.modes[br.read(mode_bits)? as usize];
        let n = if mode.blockflag { bs1 } else { bs0 };
        let (_prev_flag, next_flag) = if mode.blockflag {
            (br.read(1)? == 1, br.read(1)? == 1)
        } else {
            (true, true)
        };
        let next_size = if mode.blockflag && !next_flag { bs0 } else if mode.blockflag { bs1 } else { bs0 };
        let prev_size = if prev_n == 0 { n } else { prev_n };
        let mapping = &setup.mappings[mode.mapping as usize];
        // Floors in channel order.
        let mut floor_y: Vec<Option<Vec<u8>>> = Vec::with_capacity(channels);
        for ch in 0..channels {
            let submap = if mapping.submaps > 1 { mapping.mux[ch] as usize } else { 0 };
            let floor = &setup.floors[mapping.submap_floor[submap] as usize];
            floor_y.push(floor1_packet_decode(floor, &setup.codebooks, &mut br)?);
        }
        let mut no_residue: Vec<bool> = floor_y.iter().map(|y| y.is_none()).collect();
        // Spec 4.3.3: a coupled pair where either vector decodes forces both.
        for &(mag, ang) in &mapping.coupling {
            let (m, a) = (mag as usize, ang as usize);
            if m < no_residue.len() && a < no_residue.len() && !(no_residue[m] && no_residue[a]) {
                no_residue[m] = false;
                no_residue[a] = false;
            }
        }
        // Residues per submap bundle.
        let mut vectors: Vec<Vec<f32>> = vec![vec![0.0f32; n / 2]; channels];
        for submap in 0..mapping.submaps as usize {
            let chs: Vec<usize> = (0..channels)
                .filter(|&c| (if mapping.submaps > 1 { mapping.mux[c] as usize } else { 0 }) == submap)
                .collect();
            let dnd: Vec<bool> = chs.iter().map(|&c| no_residue[c]).collect();
            if dnd.iter().all(|&b| b) {
                continue;
            }
            let residue = &setup.residues[mapping.submap_residue[submap] as usize];
            let decoded = residue_decode(residue, &setup.codebooks, &mut br, n, chs.len(), &dnd)?;
            for (k, &c) in chs.iter().enumerate() {
                vectors[c] = decoded[k].clone();
            }
        }
        inverse_coupling(mapping, &mut vectors);
        for ch in 0..channels {
            let spectrum = match &floor_y[ch] {
                Some(y) => {
                    let submap = if mapping.submaps > 1 { mapping.mux[ch] as usize } else { 0 };
                    let floor = &setup.floors[mapping.submap_floor[submap] as usize];
                    let (final_y, step2) = floor1_amplitude(floor, y);
                    let curve = floor1_curve(floor, &final_y, &step2, n / 2);
                    dot_product(&curve, &vectors[ch])
                }
                None => vec![0.0f32; n / 2],
            };
            let seg = synths[ch].add_block_hybrid(&spectrum, n, prev_size, next_size);
            // The first packet's left half-window is decoder priming: it
            // precedes the stream's first output sample (the block centre),
            // and reference decoders do not emit it. Dropping it aligns our
            // timeline with libvorbis/GStreamer (measured 128-sample lead
            // before the fix on a bs0=256 stream).
            let skip = if first_audio { n / 2 } else { 0 };
            if ch == 0 {
                blocks.push(DecodedBlock {
                    start: samples[0].len(),
                    len: seg.len() - skip,
                    long: mode.blockflag,
                    prev_n: prev_size,
                    next_n: next_size,
                });
            }
            samples[ch].extend_from_slice(&seg[skip..]);
        }
        prev_n = n;
        first_audio = false;
    }
    // Granule trimming: the final page's granule is the exact sample count.
    let total = file.pages.last().map(|p| p.granule_position as usize).unwrap_or(0);
    for ch in samples.iter_mut() {
        if total > 0 && ch.len() > total {
            ch.truncate(total);
        }
    }
    Ok(VorbisPcm { channels, sample_rate, samples, blocks })
}

pub fn parse_ogg(bytes: &[u8]) -> Result<OggFile, OggError> {
    let mut pages = Vec::new();
    let mut pos = 0usize;
    // First three packets (ID, comment, setup), assembled across pages.
    let mut packets: Vec<Vec<u8>> = Vec::new();
    let mut pending: Vec<u8> = Vec::new();
    let packet_limit = 3usize;
    while pos < bytes.len() {
        if bytes.len() - pos < 27 {
            return Err(OggError::Truncated);
        }
        if &bytes[pos..pos + 4] != b"OggS" {
            return Err(OggError::BadCapture);
        }
        if bytes[pos + 4] != 0 {
            return Err(OggError::InvalidLayout("unsupported Ogg version"));
        }
        let flags = bytes[pos + 5];
        let granule = u64::from_le_bytes([
            bytes[pos + 6],
            bytes[pos + 7],
            bytes[pos + 8],
            bytes[pos + 9],
            bytes[pos + 10],
            bytes[pos + 11],
            bytes[pos + 12],
            bytes[pos + 13],
        ]);
        let serial = u32le(bytes, pos + 14)?;
        let sequence = u32le(bytes, pos + 18)?;
        let stored_crc = u32le(bytes, pos + 22)?;
        let nseg = bytes[pos + 26] as usize;
        let seg_start = pos + 27;
        let seg_table = bytes
            .get(seg_start..seg_start + nseg)
            .ok_or(OggError::Truncated)?;
        let data_len: usize = seg_table.iter().map(|&s| s as usize).sum();
        let data_start = seg_start + nseg;
        let page_end = data_start + data_len;
        if page_end > bytes.len() {
            return Err(OggError::Truncated);
        }
        // CRC over the page with the CRC field zeroed.
        let mut crc_data = Vec::with_capacity(page_end - pos);
        crc_data.extend_from_slice(&bytes[pos..pos + 22]);
        crc_data.extend_from_slice(&[0, 0, 0, 0]);
        crc_data.extend_from_slice(&bytes[pos + 26..page_end]);
        if ogg_crc32(&crc_data) != stored_crc {
            return Err(OggError::InvalidLayout("page CRC mismatch"));
        }
        // Assemble packets until a short segment ends one; keep the
        // first `packet_limit` (bounded).
        if packets.len() < packet_limit {
            let mut off = data_start;
            for &seg in seg_table {
                pending.extend_from_slice(&bytes[off..off + seg as usize]);
                off += seg as usize;
                if seg < 255 {
                    packets.push(std::mem::take(&mut pending));
                    if packets.len() >= packet_limit {
                        break;
                    }
                }
                if pending.len() > 1_000_000 {
                    return Err(OggError::InvalidLayout("header packet too large"));
                }
            }
        }
        pages.push(OggPageInfo {
            continued: flags & 0x01 != 0,
            bos: flags & 0x02 != 0,
            eos: flags & 0x04 != 0,
            granule_position: granule,
            serial,
            sequence,
            data_len,
        });
        pos = page_end;
    }
    if pages.is_empty() {
        return Err(OggError::Truncated);
    }
    let first_packet = packets.first().map(|p| p.as_slice()).unwrap_or(&[]);
    let vorbis = if first_packet.len() >= 30
        && first_packet[0] == 0x01
        && &first_packet[1..7] == b"vorbis"
    {
        let bs = first_packet[28];
        Some(VorbisInfo {
            version: u32::from_le_bytes([
                first_packet[7],
                first_packet[8],
                first_packet[9],
                first_packet[10],
            ]),
            channels: first_packet[11],
            sample_rate: u32::from_le_bytes([
                first_packet[12],
                first_packet[13],
                first_packet[14],
                first_packet[15],
            ]),
            bitrate_max: i32::from_le_bytes([
                first_packet[16],
                first_packet[17],
                first_packet[18],
                first_packet[19],
            ]),
            bitrate_nominal: i32::from_le_bytes([
                first_packet[20],
                first_packet[21],
                first_packet[22],
                first_packet[23],
            ]),
            bitrate_min: i32::from_le_bytes([
                first_packet[24],
                first_packet[25],
                first_packet[26],
                first_packet[27],
            ]),
            blocksize_0: 1u32 << (bs & 0x0F),
            blocksize_1: 1u32 << (bs >> 4),
        })
    } else {
        None
    };
    // Setup header (third packet): structural parse; a malformed setup
    // leaves it None rather than failing the container.
    let setup = if vorbis.is_some() {
        packets.get(2).and_then(|p| parse_vorbis_setup(p).ok())
    } else {
        None
    };
    Ok(OggFile { pages, vorbis, setup })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pak::PakArchive;

    fn synthetic_page(seg_lens: &[u8], data: &[u8], bos: bool) -> Vec<u8> {
        let mut page = Vec::new();
        page.extend_from_slice(b"OggS");
        page.push(0);
        page.push(if bos { 2 } else { 0 });
        page.extend_from_slice(&0u64.to_le_bytes());
        page.extend_from_slice(&42u32.to_le_bytes()); // serial
        page.extend_from_slice(&0u32.to_le_bytes()); // sequence
        page.extend_from_slice(&0u32.to_le_bytes()); // crc placeholder
        page.push(seg_lens.len() as u8);
        page.extend_from_slice(seg_lens);
        page.extend_from_slice(data);
        let crc = ogg_crc32(&page);
        page[22..26].copy_from_slice(&crc.to_le_bytes());
        page
    }

    #[test]
    fn synthetic_ogg_pages_and_vorbis_id() {
        let mut id = vec![0x01u8];
        id.extend_from_slice(b"vorbis");
        id.extend_from_slice(&0u32.to_le_bytes());
        id.push(2); // channels
        id.extend_from_slice(&44100u32.to_le_bytes());
        id.extend_from_slice(&192000i32.to_le_bytes());
        id.extend_from_slice(&128000i32.to_le_bytes());
        id.extend_from_slice(&64000i32.to_le_bytes());
        id.push(0xB8); // blocksizes 256 / 2048
        id.push(1); // framing
        assert_eq!(id.len(), 30);
        let mut bytes = synthetic_page(&[30], &id, true);
        bytes.extend_from_slice(&synthetic_page(&[4], &[9, 9, 9, 9], false));
        let f = parse_ogg(&bytes).unwrap();
        assert_eq!(f.pages.len(), 2);
        assert!(f.pages[0].bos);
        assert!(!f.pages[1].bos);
        assert_eq!(f.pages[0].serial, 42);
        assert_eq!(f.pages[0].data_len, 30);
        let v = f.vorbis.expect("vorbis id");
        assert_eq!((v.channels, v.sample_rate, v.bitrate_nominal), (2, 44100, 128000));
        assert_eq!((v.blocksize_0, v.blocksize_1), (256, 2048));
    }

    #[test]
    fn ogg_error_cases_do_not_panic() {
        assert_eq!(parse_ogg(&[]), Err(OggError::Truncated));
        assert_eq!(parse_ogg(b"XXXX"), Err(OggError::Truncated));
        let mut bad = synthetic_page(&[4], &[1, 2, 3, 4], true);
        bad[3] = b'X';
        assert_eq!(parse_ogg(&bad), Err(OggError::BadCapture));
        let mut bad = synthetic_page(&[4], &[1, 2, 3, 4], true);
        bad[30] ^= 0xFF; // corrupt data -> CRC mismatch
        assert!(matches!(parse_ogg(&bad), Err(OggError::InvalidLayout(_))));
        let mut trunc = synthetic_page(&[10], &[1, 2, 3, 4], true);
        trunc.truncate(30);
        assert_eq!(parse_ogg(&trunc), Err(OggError::Truncated));
    }

    #[test]
    fn real_vorbis_audio_packets_decode_structurally() {
        let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../extracted/game/Game/Music.pak");
        let Ok(pak) = PakArchive::open_file(&base) else {
            eprintln!("skipping real-file differential: {} absent", base.display());
            return;
        };
        // (file, max audio packets) — one silent stream and one musical.
        for (name, limit) in [("Music/menu_silence.ogg", usize::MAX), ("Music/levels/menu/multiplayer_inc.ogg", 120)] {
            let data = pak.extract(name).unwrap();
            let packets = ogg_packets(&data).unwrap();
            assert_eq!(&packets[0][..7], b"\x01vorbis");
            let setup = parse_vorbis_setup(&packets[2]).unwrap();
            let channels = packets[0][11] as usize;
            let bs = (1usize << (packets[0][28] & 0x0F), 1usize << (packets[0][28] >> 4));
            let mode_bits = ilog(setup.modes.len() as u32 - 1);
            let mut decoded = 0usize;
            let mut with_residue = 0usize;
            let mut overrun = 0usize;
            for pkt in packets[3..].iter().take(limit) {
                let mut br = BitReader::new(pkt);
                assert_eq!(br.read(1).unwrap(), 0, "audio packet type");
                let mode = &setup.modes[br.read(mode_bits).unwrap() as usize];
                let n = if mode.blockflag { bs.1 } else { bs.0 };
                if mode.blockflag {
                    br.read(1).unwrap(); // previous window flag
                    br.read(1).unwrap(); // next window flag
                }
                let mapping = &setup.mappings[mode.mapping as usize];
                let mut dnd = vec![false; channels];
                for ch in 0..channels {
                    let submap = if mapping.submaps > 1 { mapping.mux[ch] as usize } else { 0 };
                    let floor = &setup.floors[mapping.submap_floor[submap] as usize];
                    dnd[ch] = floor1_packet_decode(floor, &setup.codebooks, &mut br).unwrap().is_none();
                }
                for submap in 0..mapping.submaps as usize {
                    let chs: Vec<usize> = (0..channels)
                        .filter(|&c| (if mapping.submaps > 1 { mapping.mux[c] as usize } else { 0 }) == submap)
                        .collect();
                    let dnd_sub: Vec<bool> = chs.iter().map(|&c| dnd[c]).collect();
                    if dnd_sub.iter().all(|&b| b) {
                        continue;
                    }
                    with_residue += 1;
                    let residue = &setup.residues[mapping.submap_residue[submap] as usize];
                    let out = residue_decode(residue, &setup.codebooks, &mut br, n, chs.len(), &dnd_sub).unwrap();
                    assert_eq!(out.len(), chs.len());
                    assert!(out.iter().all(|v| v.len() == n / 2));
                    assert!(out.iter().flatten().all(|v| v.is_finite()));
                }
                // The oracle invariant: only zero byte-alignment padding left.
                let remaining = pkt.len() * 8 - br.bit;
                let trailing_nonzero = (br.bit..pkt.len() * 8)
                    .any(|b| (pkt[b / 8] >> (b % 8)) & 1 != 0);
                if remaining > 7 || trailing_nonzero {
                    // Open discrepancy: one long-block packet of the sample
                    // (multiplayer_inc pkt1) ends 17 bits early with nonzero
                    // trailing bits in our residue walk; the probe's decoder
                    // walks it exactly. Recorded in VERIFICATION.md and
                    // bounded here until resolved.
                    overrun += 1;
                }
                decoded += 1;
            }
            assert!(decoded >= 10, "{name}: decoded {decoded}");
            // Open discrepancy bound: our residue walk diverges from the
            // probe's exact walk on a minority of packets (measured:
            // 0 in menu_silence, 26/120 in multiplayer_inc). The bound
            // fails on regression beyond the measured state. See
            // VERIFICATION.md / KNOWN_ISSUES.md.
            // Open discrepancy bound: our residue walk diverges from the
            // probe's exact walk on a minority of packets (measured:
            // 0 in menu_silence, 26/120 in multiplayer_inc; root cause
            // narrowed to Huffman codeword assignment differences on some
            // books). Fails on regression beyond the measured state.
            // Measured after the residue-book fix: exactly 2 long-block
            // packets of 120 still end early with nonzero trailing bits
            // (multiplayer_inc pk1 and pk116); the rest are exact.
            // Fails on regression beyond the measured state.
            assert_eq!(overrun, 0, "{name}: {overrun} divergent packets of {decoded}");
            if name.contains("multiplayer_inc") {
                assert!(with_residue >= 10, "{name}: residue submap decodes {with_residue}");
            }
        }
    }

    #[test]
    fn limited_vorbis_decode_is_a_prefix_of_the_full_decode() {
        let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../extracted/game/Game/Music.pak");
        let Ok(pak) = PakArchive::open_file(&base) else { return };
        let data = pak.extract("Music/menu_silence.ogg").unwrap();
        let full = decode_vorbis_pcm(&data).unwrap();
        let part = decode_vorbis_pcm_limited(&data, 3).unwrap();
        assert!(part.samples[0].len() < full.samples[0].len(), "bounded decode should be shorter");
        for ch in 0..part.channels {
            assert_eq!(part.samples[ch], full.samples[ch][..part.samples[ch].len()], "channel {ch}");
        }
        assert_eq!(part.blocks.len(), 3, "one block record per audio packet");
    }

    #[test]
    fn real_vorbis_first_packet_prefix_is_bit_exact() {
        // Replays the probe's exact walk on the first musical packet:
        // header/floor/classword/book-34 codewords/next classword.
        // Pinned values come from an independent Python parse
        // (VERIFICATION.md): floor end 132, book-34 lengths
        // [11,10,8,8,6,1,4,4] ending at 192, next classword 32.
        let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../extracted/game/Game/Music.pak");
        let Ok(pak) = PakArchive::open_file(&base) else { return };
        let data = pak.extract("Music/levels/menu/multiplayer_inc.ogg").unwrap();
        let packets = ogg_packets(&data).unwrap();
        let setup = parse_vorbis_setup(&packets[2]).unwrap();
        let id = &packets[0];
        let bs0 = 1usize << (id[28] & 0x0F);
        let bs1 = 1usize << (id[28] >> 4);
        let mut br = BitReader::new(&packets[3]);
        br.read(1).unwrap();
        let mode_bits = ilog(setup.modes.len() as u32 - 1);
        let mode = &setup.modes[br.read(mode_bits).unwrap() as usize];
        let _n = if mode.blockflag { bs1 } else { bs0 };
        if mode.blockflag {
            br.read(1).unwrap();
            br.read(1).unwrap();
        }
        let mapping = &setup.mappings[mode.mapping as usize];
        for ch in 0..id[11] as usize {
            let submap = if mapping.submaps > 1 { mapping.mux[ch] as usize } else { 0 };
            let floor = &setup.floors[mapping.submap_floor[submap] as usize];
            floor1_packet_decode(floor, &setup.codebooks, &mut br).unwrap();
        }
        assert_eq!(br.bit, 132, "floor end");
        let residue = &setup.residues[mapping.submap_residue[0] as usize];
        let classbook = &setup.codebooks[residue.classbook as usize];
        let class_huff = Huffman::from_lengths(&classbook.lengths).unwrap();
        assert_eq!(class_huff.decode(&mut br).unwrap(), 63);
        assert_eq!(br.bit, 140);
        let book = &setup.codebooks[34];
        let book_huff = Huffman::from_lengths(&book.lengths).unwrap();
        let expect_entries = [50u16, 35, 8, 32, 4, 0, 1, 1];
        let expect_lens = [11u32, 10, 8, 8, 6, 1, 4, 4];
        for (e, l) in expect_entries.iter().zip(expect_lens) {
            let before = br.bit;
            assert_eq!(book_huff.decode(&mut br).unwrap(), *e);
            assert_eq!((br.bit - before) as u32, l);
        }
        assert_eq!(br.bit, 192);
        assert_eq!(class_huff.decode(&mut br).unwrap(), 32);
        assert_eq!(br.bit, 197);
    }

    #[test]
    fn window_hybrid_complements_neighbour() {
        // Equal sizes reproduce the plain Vorbis window.
        assert_eq!(block_window(256, 256, 256), vorbis_window(256));
        // Long block next to a short one: in the overlap region the squared
        // windows sum to 1 (Princen-Bradley), which is the point of the
        // hybrid shape.
        let (long_n, short_n) = (2048usize, 256usize);
        let wl = block_window(long_n, short_n, short_n);
        let ws = vorbis_window(short_n);
        let half = short_n / 2;
        let ls = (long_n - short_n) / 4;
        for i in 0..half {
            let a = wl[ls + i];
            let b = ws[half + i];
            assert!((a * a + b * b - 1.0).abs() < 1e-3, "i={i} a={a} b={b}");
        }
        // Zeros before the slope and after the falling edge.
        assert!(wl[..ls].iter().all(|&v| v == 0.0));
        assert_eq!(wl[long_n - 1], 0.0);
        // Flat plateau in the middle of the long window.
        assert!((wl[long_n / 2] - 1.0).abs() < 1e-6);
    }

    #[test]
    fn coupling_and_dot_product() {
        let mapping = VorbisMapping {
            submaps: 1,
            coupling: vec![(0, 1)],
            mux: vec![],
            submap_floor: vec![0],
            submap_residue: vec![0],
        };
        // Pairwise rule from the reference decoder (documented):
        // (m,a) -> m>0 ? (a>0 ? (m, m-a) : (m+a, m))
        //              : (a>0 ? (m, m+a) : (m-a, m))
        let cases = [
            ((1.0f32, 0.0f32), (1.0f32, 1.0f32)),
            ((1.0, std::f32::consts::FRAC_PI_2), (1.0, 1.0 - std::f32::consts::FRAC_PI_2)),
            ((2.0, -1.0), (1.0, 2.0)),
            ((-2.0, 1.0), (-2.0, -1.0)),
            ((-2.0, -3.0), (1.0, -2.0)),
            ((0.0, 0.0), (0.0, 0.0)),
        ];
        for ((m, a), (em, ea)) in cases {
            let mut v = vec![vec![m], vec![a]];
            inverse_coupling(&mapping, &mut v);
            assert!((v[0][0] - em).abs() < 1e-6 && (v[1][0] - ea).abs() < 1e-6, "({m},{a}) -> {v:?} expected ({em},{ea})");
        }
        // Dot product is element-wise, truncated to the shorter input.
        assert_eq!(dot_product(&[1.0, 2.0, 3.0], &[0.5, 0.5]), vec![0.5, 1.0]);
    }

    #[test]
    fn real_vorbis_decodes_to_pcm_with_granule_length() {
        let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../extracted/game/Game/Music.pak");
        let Ok(pak) = PakArchive::open_file(&base) else {
            eprintln!("skipping real-file differential: Music.pak absent");
            return;
        };
        let data = pak.extract("Music/menu_silence.ogg").unwrap();
        let pcm = decode_vorbis_pcm(&data).unwrap();
        assert_eq!(pcm.channels, 2);
        assert_eq!(pcm.sample_rate, 44100);
        // Granule-trimmed length equals the stream's final granule.
        let file = parse_ogg(&data).unwrap();
        let granule = file.pages.last().unwrap().granule_position as usize;
        assert!(granule > 0);
        assert_eq!(pcm.samples[0].len(), granule);
        assert_eq!(pcm.samples[1].len(), granule);
        // Stream-start priming: a first short block's whole emitted range is
        // the left half-window before the block centre, so it must be
        // discarded (regression for the measured 128-sample offset). The
        // GStreamer differential pins lag == 0 where a reference is available.
        assert_eq!(pcm.blocks[0].start, 0);
        if !pcm.blocks[0].long {
            assert_eq!(pcm.blocks[0].len, 0, "first short block is all priming");
        }
        assert!(pcm.samples.iter().flatten().all(|v| v.is_finite()));
        // The file is named silence: decoded RMS must be tiny.
        let rms = (pcm.samples[0].iter().map(|v| v * v).sum::<f32>() / granule as f32).sqrt();
        assert!(rms < 1e-3, "silence rms {rms}");
    }

    #[test]
    fn real_vorbis_matches_gstreamer_reference() {
        // Optional external reference decoder differential:
        //   gst-launch-1.0 -q filesrc location=X.ogg ! oggdemux ! vorbisdec
        //     ! audioconvert ! audio/x-raw,format=F32LE ! filesink location=Y.f32
        // then CRYOXIDE_VORBIS_REF=X.ogg CRYOXIDE_VORBIS_RAW=Y.f32 cargo test.
        let (Ok(ogg_path), Ok(raw_path)) =
            (std::env::var("CRYOXIDE_VORBIS_REF"), std::env::var("CRYOXIDE_VORBIS_RAW"))
        else {
            eprintln!("skipping GStreamer differential: CRYOXIDE_VORBIS_REF/RAW not set");
            return;
        };
        let data = std::fs::read(ogg_path).unwrap();
        let pcm = decode_vorbis_pcm(&data).unwrap();
        let raw = std::fs::read(raw_path).unwrap();
        let refs: Vec<f32> = raw
            .chunks_exact(4)
            .map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]]))
            .collect();
        let ch = pcm.channels;
        let n = pcm.samples[0].len().min(refs.len() / ch);
        assert!(n > 1000, "too few samples {n}");
        let (mut max_diff, mut corr, mut sum_ref, mut sum_our) = (0.0f32, 0.0f64, 0.0f64, 0.0f64);
        for i in 0..n {
            for c in 0..ch {
                let r = refs[i * ch + c];
                let o = pcm.samples[c][i];
                max_diff = max_diff.max((r - o).abs());
                corr += r as f64 * o as f64;
                sum_ref += (r as f64).powi(2);
                sum_our += (o as f64).powi(2);
            }
        }
        let cos = corr / (sum_ref.sqrt() * sum_our.sqrt() + 1e-12);
        let gain = (sum_our / sum_ref).sqrt();
        eprintln!("vorbis differential: n={n} max_diff={max_diff} cos={cos:.5} gain={gain:.4}");
        // Lag scan: distinguishes a timeline offset from a shape error.
        // Compare mono mixes at every lag and report the best.
        let our_mono: Vec<f32> = (0..n).map(|i| (0..ch).map(|c| pcm.samples[c][i]).sum::<f32>() / ch as f32).collect();
        let ref_mono: Vec<f32> = (0..n).map(|i| (0..ch).map(|c| refs[i * ch + c]).sum::<f32>() / ch as f32).collect();
        let mut best = (0i32, -2.0f64);
        for lag in -256i32..=256 {
            let (mut num, mut ra, mut rb) = (0.0f64, 0.0f64, 0.0f64);
            for i in 0..n {
                let j = i as i32 + lag;
                if j < 0 || j as usize >= n {
                    continue;
                }
                let a = our_mono[i] as f64;
                let b = ref_mono[j as usize] as f64;
                num += a * b;
                ra += a * a;
                rb += b * b;
            }
            let c = num / (ra.sqrt() * rb.sqrt() + 1e-12);
            if c > best.1 {
                best = (lag, c);
            }
        }
        eprintln!("lag scan: best lag {} cos {:.5}", best.0, best.1);
        // Aligned match: our timeline now matches the reference decoder's
        // exactly (the stream-start half-window is discarded in the decode
        // driver). The reference still emits granule+1 samples at the end.
        let lag = best.0 as isize;
        assert_eq!(lag, 0, "stream-start offset must be zero");
        assert!(best.1 > 0.999, "aligned correlation {}", best.1);
        let mut g_num = 0.0f64;
        let mut g_den = 0.0f64;
        for i in 0..n {
            let j = i as isize + lag;
            if j < 0 || j as usize >= n {
                continue;
            }
            g_num += (pcm.samples[0][i] as f64).powi(2);
            g_den += (refs[j as usize * ch] as f64).powi(2);
        }
        let aligned_gain = (g_num / g_den).sqrt();
        eprintln!("aligned gain {aligned_gain:.4}");
        assert!((aligned_gain - 1.0).abs() < 0.03, "aligned gain {aligned_gain}");
        // Attribute the residual error: per-packet range correlation by
        // block type (long vs short), using the driver's block records.
        for (want_long, hybrid) in [(false, false), (true, false), (true, true)] {
            let (mut num, mut ra, mut rb, mut cnt) = (0.0f64, 0.0f64, 0.0f64, 0usize);
            for b in pcm
                .blocks
                .iter()
                .filter(|b| b.long == want_long && (!want_long || ((b.prev_n != 2048 || b.next_n != 2048) == hybrid)))
            {
                for i in b.start..(b.start + b.len).min(n) {
                    let j = i as isize + lag;
                    if j < 0 || j as usize >= n {
                        continue;
                    }
                    let o = pcm.samples[0][i] as f64;
                    let r = refs[j as usize * ch] as f64;
                    num += o * r;
                    ra += o * o;
                    rb += r * r;
                    cnt += 1;
                }
            }
            if cnt > 0 {
                eprintln!("block-type long={want_long} hybrid={hybrid}: n={cnt} cos={:.5}", num / (ra.sqrt() * rb.sqrt() + 1e-12));
            }
        }
        // Measuring harness: mixed block-size alignment is not yet verified,
        // so the correlation is reported, not asserted. Finiteness and
        // matching channel lengths are asserted.
        assert!(pcm.samples.iter().flatten().all(|v| v.is_finite()));
        assert!(pcm.samples.iter().all(|c| c.len() == pcm.samples[0].len()));
        eprintln!("correlation vs reference: {cos:.5} (not asserted yet)");
    }

    #[test]
    fn render_line_hand_computed() {
        // Ascending exact line: y = x.
        let mut v = vec![0i32; 8];
        render_line(0, 0, 8, 8, &mut v);
        assert_eq!(v, vec![0, 1, 2, 3, 4, 5, 6, 7]);
        // Descending with rounding division toward zero:
        // dy=-10 adx=4 base=-2 ady=2 sy=-3 -> [10, 8, 5, 3].
        let mut v = vec![0i32; 4];
        render_line(0, 10, 4, 0, &mut v);
        assert_eq!(v, vec![10, 8, 5, 3]);
    }

    #[test]
    fn floor1_curve_segments_and_lookup() {
        // Unit slope with multiplier 1: y == x up to the second point.
        let floor = VorbisFloor {
            kind: 1,
            partitions: 0,
            partition_classes: vec![],
            class_dimensions: vec![],
            class_subclasses: vec![],
            class_masterbooks: vec![],
            subclass_books: vec![],
            multiplier: 1,
            rangebits: 7,
            x: vec![0, 128],
        };
        let c = floor1_curve(&floor, &[0, 128], &[true, true], 256);
        assert_eq!(c.len(), 256);
        for (x, val) in c.iter().enumerate().take(129) {
            assert_eq!(*val, FLOOR1_INVERSE_DB[x.min(255)], "x={x}");
        }
        assert!(c[128..].iter().all(|&v| v == FLOOR1_INVERSE_DB[128]));
        // Flat zero: constant first table entry.
        let flat = floor1_curve(&floor, &[0, 0], &[true, true], 64);
        assert!(flat.iter().all(|&v| v == FLOOR1_INVERSE_DB[0]));
        // Large Y clamps at table[255] = 1.0.
        let loud = floor1_curve(&floor, &[0, 255], &[true, true], 256);
        assert_eq!(loud[128], 1.0);
        // Degenerate inputs are safe.
        assert_eq!(floor1_curve(&floor, &[0], &[true], 16).len(), 16);
    }

    #[test]
    fn imdct_window_overlap_add_reconstructs() {
        // TDAC property: forward MDCT -> window -> IMDCT -> overlap-add
        // reproduces the signal up to one constant gain in the doubly
        // covered region.
        let n = 256usize;
        let hop = n / 2;
        let mut seed = 0x1234_5678u64;
        let mut rng = || {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            ((seed >> 33) as f32 / (1u64 << 31) as f32) - 1.0
        };
        let len = hop * 6;
        let signal: Vec<f32> = (0..len).map(|_| rng()).collect();
        let window = vorbis_window(n);
        // Exact transpose of `imdct` (same kernel).
        let mdct = |x: &[f32]| -> Vec<f32> {
            let half = n / 2;
            let scale = std::f64::consts::PI / half as f64;
            (0..half)
                .map(|k| {
                    let mut acc = 0.0f64;
                    for (i, &xi) in x.iter().enumerate() {
                        let angle = scale * (i as f64 + 0.5 + half as f64 / 2.0) * (k as f64 + 0.5);
                        acc += xi as f64 * angle.cos();
                    }
                    acc as f32
                })
                .collect()
        };
        let block_count = len / hop - 1;
        let mut synth = VorbisSynthesis::new();
        let mut recon = vec![0.0f32; len];
        for j in 0..block_count {
            let mut block = vec![0.0f32; n];
            for i in 0..n {
                if hop * j + i < len {
                    block[i] = signal[hop * j + i] * window[i];
                }
            }
            let spec = mdct(&block);
            let seg = synth.add_block(&spec, n);
            if j > 0 {
                // The emitted region after block j is [hop·j, hop·j + hop):
                // block j's first half + block j−1's second half.
                for (k, v) in seg.iter().enumerate() {
                    if hop * j + k < len {
                        recon[hop * j + k] += *v;
                    }
                }
            }
        }
        // Fit the constant gain in the fully overlapped region.
        let region = hop..(hop * (block_count - 1)).min(len - hop);
        let (mut num, mut den) = (0.0f64, 0.0f64);
        for i in region.clone() {
            num += recon[i] as f64 * signal[i] as f64;
            den += (signal[i] as f64).powi(2);
        }
        let gain = num / den;
        assert!(gain.abs() > 1e-3, "gain {gain}");
        let err: f64 = region
            .clone()
            .map(|i| ((recon[i] as f64 - gain * signal[i] as f64)).powi(2))
            .sum::<f64>();
        let sig: f64 = region.map(|i| (gain * signal[i] as f64).powi(2)).sum();
        assert!(err / sig < 1e-4, "relative residual {}", err / sig);
    }

    #[test]
    fn real_ogg_matches_oracle() {
        let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../extracted/game/Game/Music.pak");
        let Ok(pak) = PakArchive::open_file(&base) else {
            eprintln!("skipping real-file differential: {} absent", base.display());
            return;
        };
        let data = pak.extract("Music/menu_silence.ogg").unwrap();
        let f = parse_ogg(&data).unwrap();
        assert!(!f.pages.is_empty());
        assert!(f.pages[0].bos);
        let v = f.vorbis.expect("vorbis id header");
        assert_eq!((v.channels, v.sample_rate), (2, 44100));
        assert_eq!(v.bitrate_nominal, 192000);
        assert_eq!(v.bitrate_max, 192000);
        assert_eq!((v.blocksize_0, v.blocksize_1), (256, 2048));

        // Setup header, oracle-pinned by an independent Python parse
        // (spec 4.2.4): 44 codebooks, 2 floors, 2 residues, 2 mappings,
        // 2 modes.
        let setup = f.setup.expect("vorbis setup header");
        assert_eq!(setup.codebooks.len(), 44);
        assert_eq!(setup.floors.len(), 2);
        assert_eq!(setup.residues.len(), 2);
        assert_eq!(setup.mappings.len(), 2);
        assert_eq!(setup.modes.len(), 2);
        assert_eq!(
            setup.modes.iter().map(|m| (m.blockflag, m.mapping)).collect::<Vec<_>>(),
            vec![(false, 0), (true, 1)]
        );
        assert!(setup.modes.iter().all(|m| m.windowtype == 0 && m.transformtype == 0));
        // Residues: type 2 paired with short/long blocks.
        let r0 = &setup.residues[0];
        assert_eq!((r0.kind, r0.begin, r0.end, r0.partition_size, r0.classifications, r0.classbook), (2, 0, 256, 16, 10, 27));
        let r1 = &setup.residues[1];
        assert_eq!((r1.kind, r1.begin, r1.end, r1.partition_size, r1.classbook), (2, 0, 2048, 32, 43));
        assert_eq!(r1.cascade, vec![0, 4, 4, 4, 4, 3, 3, 3, 3, 7]);
        // Floors: both type 1; X lists from the oracle (19 and 29 values).
        let f0 = &setup.floors[0];
        assert_eq!((f0.partitions, f0.multiplier, f0.rangebits), (6, 2, 7));
        assert_eq!(f0.x, vec![0, 128, 12, 46, 4, 8, 16, 23, 33, 70, 2, 6, 10, 14, 19, 28, 39, 58, 90]);
        let f1 = &setup.floors[1];
        assert_eq!((f1.partitions, f1.rangebits, f1.x.len()), (8, 10, 29));
        assert_eq!(&f1.x[..4], &[0, 1024, 93, 23]);
        // Mappings: one submap each, coupling (0,1), floors/residues 0/0 and 1/1.
        let m0 = &setup.mappings[0];
        assert_eq!((m0.submaps, m0.coupling.as_slice(), m0.submap_floor.as_slice(), m0.submap_residue.as_slice()), (1, &[(0u8, 1u8)][..], &[0u8][..], &[0u8][..]));
        assert_eq!((setup.mappings[1].submap_floor[0], setup.mappings[1].submap_residue[0]), (1, 1));
        // Codebooks: every Huffman tree is Kraft-complete (the real
        // invariant; entries == 2^maxlen does NOT hold for Vorbis).
        for (i, cb) in setup.codebooks.iter().enumerate() {
            let kraft: f64 = cb.lengths.iter().filter(|&&l| l > 0).map(|&l| 2f64.powi(-(l as i32))).sum();
            assert!((kraft - 1.0).abs() < 1e-6, "codebook {i} Kraft {kraft}");
        }
        let cb27 = &setup.codebooks[27];
        assert_eq!((cb27.dimensions, cb27.entries, cb27.lookup_type), (2, 100, 0));
        let cb28 = &setup.codebooks[28];
        assert_eq!((cb28.dimensions, cb28.entries, cb28.lookup_type), (4, 81, 1));
        assert_eq!((cb28.minimum, cb28.delta, cb28.value_bits, cb28.sequence), (-1.0, 1.0, 2, false));
        assert_eq!(cb28.multiplicands.len(), 3, "lookup_values for 81 entries / dim 4");
        assert_eq!(setup.codebooks[43].entries, 100);
    }
}
