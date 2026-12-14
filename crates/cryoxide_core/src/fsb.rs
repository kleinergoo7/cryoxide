//! FMOD FSB3 audio bank container (legacy asset compatibility).
//!
//! Layout derived by census over the extracted game archives
//! (`Sounds.pak` / `ZPatch1.pak`: 156 `.fsb` files, 9,979
//! samples): a 24-byte global header
//! `{magic "FSB3", num_samples, header_size, data_size,
//! version_word, word5}`, then per-sample headers walked by
//! each header's own u16 stride field (80 bytes typical), then
//! the data section whose start is `file_len - data_size`;
//! per-sample stored lengths sum exactly to `data_size` in
//! all 156 files. Sample payloads are almost all compressed
//! (99.6%): only the small PCM cluster — where
//! `stored_len >= frames * channels * 2` — is decoded here
//! (int16 LE, mono mixdown like `wav::WavData`); compressed
//! samples decode to `None`, never a guess.

use std::fmt;

#[derive(Debug, Clone, PartialEq)]
pub struct FsbSample {
    /// Source name from the 30-byte field at header+2.
    pub name: String,
    /// Decoded frame count (header+32).
    pub frames: u32,
    /// Stored byte length in the data section (header+36).
    pub stored_len: u32,
    /// Four mode bytes at header+48 (semantics unpinned).
    pub mode_bytes: [u8; 4],
    /// Sample rate in Hz (header+52).
    pub sample_rate: u32,
    /// Channel count (header+62).
    pub channels: u16,
    /// Absolute offset of this sample's data in the file.
    pub data_offset: usize,
    /// `Some(count)` when the payload is MPEG-1 Layer II framed
    /// (sync `FF FD` at computed frame lengths — cluster B,
    /// 160 kbit/s @ 44.1 kHz in samples): the number of whole
    /// frames walked. Decoding is not implemented (needs an
    /// MDCT/filterbank decoder); `None` otherwise.
    pub mp2_frame_count: Option<usize>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct FsbFile {
    pub num_samples_word: u32,
    pub header_size_word: u32,
    pub data_size: u32,
    pub version_word: u32,
    pub samples: Vec<FsbSample>,
    /// Absolute offset where the data section begins.
    pub data_start: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FsbError {
    Truncated,
    BadMagic,
    InvalidLayout(&'static str),
    SampleIndexOutOfRange(usize),
}

impl fmt::Display for FsbError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Truncated => write!(f, "truncated FSB data"),
            Self::BadMagic => write!(f, "missing FSB3 magic"),
            Self::InvalidLayout(m) => write!(f, "invalid FSB layout: {m}"),
            Self::SampleIndexOutOfRange(i) => write!(f, "FSB sample index out of range: {i}"),
        }
    }
}

impl std::error::Error for FsbError {}

fn u16le(b: &[u8], off: usize) -> Result<u16, FsbError> {
    let s = b.get(off..off + 2).ok_or(FsbError::Truncated)?;
    Ok(u16::from_le_bytes([s[0], s[1]]))
}

fn u32le(b: &[u8], off: usize) -> Result<u32, FsbError> {
    let s = b.get(off..off + 4).ok_or(FsbError::Truncated)?;
    Ok(u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

/// Parse an FSB3 bank: global header, per-sample headers by
/// u16 stride, data section located by `file_len - data_size`.
/// Validates (as observed in all 156 census files) that the
/// stored lengths sum exactly to `data_size`.
pub fn parse_fsb(bytes: &[u8]) -> Result<FsbFile, FsbError> {
    if bytes.len() < 24 {
        return Err(FsbError::Truncated);
    }
    if &bytes[0..4] != b"FSB3" {
        return Err(FsbError::BadMagic);
    }
    let num_samples_word = u32le(bytes, 4)?;
    let header_size_word = u32le(bytes, 8)?;
    let data_size = u32le(bytes, 12)?;
    let version_word = u32le(bytes, 16)?;
    if data_size as usize > bytes.len() {
        return Err(FsbError::Truncated);
    }
    let data_start = bytes.len() - data_size as usize;
    let mut samples = Vec::with_capacity(num_samples_word as usize);
    let mut pos = 24usize;
    let mut stored_total: u64 = 0;
    for _ in 0..num_samples_word {
        if pos + 80 > bytes.len() {
            return Err(FsbError::Truncated);
        }
        let stride = u16le(bytes, pos)? as usize;
        if stride < 80 {
            return Err(FsbError::InvalidLayout("sample header stride too small"));
        }
        let name_field = &bytes[pos + 2..pos + 32];
        let end = name_field.iter().position(|b| *b == 0).unwrap_or(name_field.len());
        let name = String::from_utf8_lossy(&name_field[..end]).into_owned();
        let frames = u32le(bytes, pos + 32)?;
        let stored_len = u32le(bytes, pos + 36)?;
        let mode_bytes = [
            bytes[pos + 48],
            bytes[pos + 49],
            bytes[pos + 50],
            bytes[pos + 51],
        ];
        let sample_rate = u32le(bytes, pos + 52)?;
        let channels = u16le(bytes, pos + 62)?;
        stored_total += stored_len as u64;
        samples.push(FsbSample {
            name,
            frames,
            stored_len,
            mode_bytes,
            sample_rate,
            channels,
            data_offset: 0, // filled below once data_start known per-sample
            mp2_frame_count: None, // filled below by framing walk
        });
        pos += stride;
    }
    if pos > data_start {
        return Err(FsbError::InvalidLayout("sample headers overrun data section"));
    }
    if stored_total != data_size as u64 {
        return Err(FsbError::InvalidLayout("stored lengths do not sum to data_size"));
    }
    let mut off = data_start;
    for s in &mut samples {
        s.data_offset = off;
        off += s.stored_len as usize;
    }
    for s in &mut samples {
        s.mp2_frame_count = mp2_frame_count(bytes, s);
    }
    Ok(FsbFile {
        num_samples_word,
        header_size_word,
        data_size,
        version_word,
        samples,
        data_start,
    })
}

/// Walk MPEG-1 Layer II frames in a sample's payload
/// (cluster B: sync `FF FD` every computed frame length,
/// 522 bytes at 160 kbit/s / 44.1 kHz in samples). Returns
/// the whole-frame count, or `None` when the payload does not
/// start with an MPEG1-Layer-II sync. A trailing partial
/// frame is not counted.
fn mp2_frame_count(bytes: &[u8], sample: &FsbSample) -> Option<usize> {
    const BITRATES_KBPS: [u32; 15] = [
        0, 32, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320, 384,
    ];
    const SAMPLE_RATES: [u32; 3] = [44100, 48000, 32000];
    let start = sample.data_offset;
    let end = start + sample.stored_len as usize;
    let data = bytes.get(start..end)?;
    if data.len() < 4 || data[0] != 0xFF || data[1] & 0xFE != 0xFC {
        return None;
    }
    let mut pos = 0usize;
    let mut count = 0usize;
    while pos + 4 <= data.len() {
        if data[pos] != 0xFF || data[pos + 1] & 0xFE != 0xFC {
            break;
        }
        let br_idx = (data[pos + 2] >> 4) as usize;
        let sr_idx = ((data[pos + 2] >> 2) & 3) as usize;
        if br_idx == 0 || br_idx >= 15 || sr_idx >= 3 {
            break;
        }
        let bitrate = BITRATES_KBPS[br_idx] * 1000;
        let rate = SAMPLE_RATES[sr_idx];
        let padding = (data[pos + 2] >> 1 & 1) as usize;
        let frame_len = (144 * bitrate / rate) as usize + padding;
        if frame_len == 0 || pos + frame_len > data.len() {
            break;
        }
        count += 1;
        pos += frame_len;
    }
    if count == 0 {
        None
    } else {
        Some(count)
    }
}

/// Decode a sample as int16 PCM with mono mixdown (per-frame
/// mean of channels, scaled to [-1, 1] like `WavData`).
/// Returns `Ok(None)` for compressed samples — detected by
/// `stored_len < frames * channels * 2`, which separates the
/// PCM cluster from both compressed clusters in the census
/// (whose stored arithmetic is strictly below PCM size).
pub fn decode_pcm16(bytes: &[u8], sample_index: usize) -> Result<Option<Vec<f32>>, FsbError> {
    let file = parse_fsb(bytes)?;
    let sample = file
        .samples
        .get(sample_index)
        .ok_or(FsbError::SampleIndexOutOfRange(sample_index))?;
    let channels = sample.channels as usize;
    if channels == 0 {
        return Err(FsbError::InvalidLayout("zero channels"));
    }
    let pcm_bytes = sample.frames as usize * channels * 2;
    if (sample.stored_len as usize) < pcm_bytes {
        return Ok(None);
    }
    let start = sample.data_offset;
    let end = start + pcm_bytes;
    let data = bytes.get(start..end).ok_or(FsbError::Truncated)?;
    let mut out = Vec::with_capacity(sample.frames as usize);
    for frame in 0..sample.frames as usize {
        let mut sum = 0.0f32;
        for ch in 0..channels {
            let o = (frame * channels + ch) * 2;
            let v = i16::from_le_bytes([data[o], data[o + 1]]) as f32 / 32768.0;
            sum += v;
        }
        out.push(sum / channels as f32);
    }
    Ok(Some(out))
}

/// IMA-ADPCM step table (89 entries) for the provisional
/// cluster-A decode below.
const IMA_STEPS: [i32; 89] = [
    7, 8, 9, 10, 11, 12, 13, 14, 16, 17, 19, 21, 23, 25, 28, 31, 34, 37, 41, 45, 50, 55, 60, 66,
    73, 80, 88, 97, 107, 118, 130, 143, 157, 173, 190, 209, 230, 253, 279, 307, 337, 371, 408, 449,
    494, 544, 598, 658, 724, 796, 876, 963, 1060, 1166, 1282, 1411, 1552, 1707, 1878, 2066, 2272,
    2499, 2749, 3024, 3327, 3660, 4026, 4428, 4871, 5358, 5894, 6484, 7132, 7845, 8630, 9493, 10442,
    11487, 12635, 13899, 15289, 16818, 18500, 20350, 22385, 24623, 27086, 29794, 32767,
];
const IMA_INDEX_ADJUST: [i32; 8] = [-1, -1, -1, -1, 2, 4, 6, 8];

/// Byte length of the IMA storage for `frames`/`channels`
/// at 64 samples per 36-byte block per channel.
fn ima_stored_needed(frames: u32, channels: u16) -> usize {
    let blocks = (frames as usize + 63) / 64;
    blocks * channels as usize * 36
}

/// Decode of the compressed cluster-A IMA variant
/// (7,841 of 9,979 census samples at exactly 4.5 bit/sample):
/// 64-sample blocks of [i16 predictor][u8 step index][pad]
/// [32 nibble bytes, low nibble first]. Framing (pinned by an
/// index-oracle probe: decoded end-of-block step index equals
/// the next header's index on 100% of 3,391 blocks, and
/// nibble 63 is identically 0): the header predictor IS
/// sample 0 of the block; only nibbles 0..62 are decoded
/// (63 samples), nibble 63 is padding. Standard IMA step
/// table + index adjust (applied after the diff), predictor
/// clamped to i16. Multi-channel data is interleaved in
/// 4-byte words round-robin across channels (verified on the
/// stereo cutscene sample: sequential layout gave 13×
/// block-boundary discontinuities, word-interleaved gives
/// ratio ≈1.01). Mono mixdown like `decode_pcm16`.
/// Detection: stored length covers the IMA layout within a
/// small padding tolerance and is below PCM size. Residual
/// ambiguity: shift-form diff vs exact8 rounding differ by
/// ≤36 LSB/sample (indistinguishable by the boundary oracle);
/// shift form kept. See VERIFICATION.md.
pub fn decode_ima(bytes: &[u8], sample_index: usize) -> Result<Option<Vec<f32>>, FsbError> {
    let file = parse_fsb(bytes)?;
    let sample = file
        .samples
        .get(sample_index)
        .ok_or(FsbError::SampleIndexOutOfRange(sample_index))?;
    let channels = sample.channels as usize;
    if channels == 0 {
        return Err(FsbError::InvalidLayout("zero channels"));
    }
    let needed = ima_stored_needed(sample.frames, sample.channels);
    let stored = sample.stored_len as usize;
    if stored < needed || stored - needed > 1024 {
        return Ok(None);
    }
    let frames = sample.frames as usize;
    let blocks_per_channel = (frames + 63) / 64;
    let mut mix = vec![0.0f32; frames];
    // Stereo (multi-channel) IMA layout: channels are interleaved
    // in 4-byte words round-robin (verified on
    // cutscenes_core_streamed: block-boundary jump ratio 13.2
    // sequential vs 1.01 word-interleaved). Mono is a single stream.
    let raw = bytes
        .get(sample.data_offset..sample.data_offset + stored)
        .ok_or(FsbError::Truncated)?;
    let mut streams: Vec<Vec<u8>> = vec![Vec::new(); channels];
    if channels == 1 {
        streams[0] = raw.to_vec();
    } else {
        for (wi, word) in raw.chunks(4).enumerate() {
            streams[wi % channels].extend_from_slice(word);
        }
    }
    for ch in 0..channels {
        let stream = &streams[ch];
        let mut pred: i32;
        let mut idx: i32;
        for b in 0..blocks_per_channel {
            let block_off = b * 36;
            let hdr = stream
                .get(block_off..block_off + 36)
                .ok_or(FsbError::Truncated)?;
            pred = i16::from_le_bytes([hdr[0], hdr[1]]) as i32;
            idx = (hdr[2] as i32).min(88);
            // Header predictor is sample 0 of the block.
            {
                let frame = b * 64;
                if frame < frames {
                    mix[frame] += pred as f32 / 32768.0 / channels as f32;
                }
            }
            for i in 0..63 {
                let frame = b * 64 + 1 + i;
                if frame >= frames {
                    break;
                }
                let byte = hdr[4 + i / 2];
                let nib = if i % 2 == 0 { byte & 15 } else { byte >> 4 } as i32;
                let step = IMA_STEPS[idx as usize];
                let mut diff = step >> 3;
                if nib & 4 != 0 {
                    diff += step;
                }
                if nib & 2 != 0 {
                    diff += step >> 1;
                }
                if nib & 1 != 0 {
                    diff += step >> 2;
                }
                pred = if nib & 8 != 0 { pred - diff } else { pred + diff };
                pred = pred.clamp(-32768, 32767);
                idx = (idx + IMA_INDEX_ADJUST[(nib & 7) as usize]).clamp(0, 88);
                mix[frame] += pred as f32 / 32768.0 / channels as f32;
            }
        }
    }
    Ok(Some(mix))
}

/// One subband's parsed Layer II data for one frame.
#[derive(Debug, Clone, PartialEq)]
pub struct Mp2Band {
    /// Allocation codes per channel (0 = silent; joint-shared
    /// bands carry the shared code in both slots).
    pub alloc_code: [u16; 2],
    /// Quantization levels for the allocation (0 = silent).
    pub levels: u32,
    /// Scalefactor-selection indices per channel (2 bits each).
    pub scfsi: [u8; 2],
    /// 6-bit scalefactor indices per channel (count by scfsi:
    /// 0→3, 1→2, 2→1, 3→2).
    pub scalefactors: [Vec<u8>; 2],
    /// Raw sample codewords per channel in granule order
    /// (grouped levels 3/5/9: 12 codewords of 5/7/10 bits
    /// covering 3 samples each; ungrouped: 36 codewords).
    /// Dequantization and synthesis are not implemented.
    pub codewords: [Vec<u32>; 2],
}

impl Mp2Band {
    /// Dequantized subband samples for one channel (36 values,
    /// granule order): grouped codewords unpacked LSB-first
    /// (c, c/L, c/L²), each value dequantized as
    /// `((2q+1)/levels − 1) · scalefactor` with
    /// `scalefactor = 2^(1 − index/4)`. Scalefactor selection
    /// by scfsi: 0 → thirds [0,1,2], 1 → [0,1,1], 2 → [0,0,0],
    /// 3 → [0,0,1] (per 12-sample thirds; mappings for 1/3 are
    /// spec-memory, smoothness-probed). Empty when silent.
    pub fn dequantized(&self, channel: usize) -> Vec<f32> {
        if self.levels == 0 || channel > 1 {
            return Vec::new();
        }
        let scfs = &self.scalefactors[channel];
        if scfs.is_empty() {
            return Vec::new();
        }
        let scf_at = |sample_idx: usize| -> f32 {
            let third = (sample_idx / 12).min(2);
            let pick = match self.scfsi[channel] {
                0 => third.min(scfs.len() - 1),
                1 => {
                    if third == 0 {
                        0
                    } else {
                        (scfs.len() - 1).min(1)
                    }
                }
                3 => {
                    if third < 2 {
                        0
                    } else {
                        (scfs.len() - 1).min(1)
                    }
                }
                _ => 0,
            };
            2f32.powf(1.0 - scfs[pick] as f32 / 4.0)
        };
        let lv = self.levels as f32;
        let deq = |q: u32, sample_idx: usize| (((2.0 * q as f32) + 1.0) / lv - 1.0) * scf_at(sample_idx);
        let codes = &self.codewords[channel];
        let mut out = Vec::with_capacity(36);
        if matches!(self.levels, 3 | 5 | 9) {
            for (g, &cw) in codes.iter().enumerate() {
                let l = self.levels;
                let parts = [cw % l, (cw / l) % l, cw / (l * l)];
                for (k, p) in parts.iter().enumerate() {
                    out.push(deq(*p, g * 3 + k));
                }
            }
        } else {
            for (i, &c) in codes.iter().enumerate() {
                out.push(deq(c, i));
            }
        }
        out
    }
}

/// One parsed MPEG-1 Layer II frame (allocation, scalefactors
/// and codewords extracted; synthesis filterbank deferred).
#[derive(Debug, Clone, PartialEq)]
pub struct Mp2Frame {
    pub bitrate_bps: u32,
    pub sample_rate: u32,
    /// Frame mode: 0 stereo, 1 joint stereo, 2 dual, 3 mono.
    pub mode: u8,
    pub mode_ext: u8,
    /// Bands 0..sblimit (27 or 30 for tables A/B, 8 for C).
    pub bands: Vec<Mp2Band>,
    /// Trailing zero bits after the sample data.
    pub ancillary_bits: usize,
}

/// MSB-first bit reader over one MP2 frame.
struct BitReader<'a> {
    data: &'a [u8],
    pos: usize, // bit position
}

impl<'a> BitReader<'a> {
    fn read(&mut self, n: usize) -> Option<u32> {
        if self.pos + n > self.data.len() * 8 {
            return None;
        }
        let mut v: u32 = 0;
        for _ in 0..n {
            let byte = self.data[self.pos / 8];
            let bit = (byte >> (7 - self.pos % 8)) & 1;
            v = (v << 1) | bit as u32;
            self.pos += 1;
        }
        Some(v)
    }
    fn remaining(&self) -> usize {
        self.data.len() * 8 - self.pos
    }
}

/// libmad allocation tables (ISO 11172-3 Tables B.8/B.4):
/// per-table subband-limit and per-band offset-type indices.
const SBQUANT_OFFSETS: [(usize, &[usize]); 4] = [
    (27, &[7, 7, 7, 6, 6, 6, 6, 6, 6, 6, 6, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 0, 0, 0, 0]),
    (30, &[7, 7, 7, 6, 6, 6, 6, 6, 6, 6, 6, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 0, 0, 0, 0, 0, 0, 0]),
    (8, &[5, 5, 2, 2, 2, 2, 2, 2]),
    (12, &[5, 5, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2]),
];
/// (nbal, offset-row) by offset type.
const BITALLOC: [(usize, usize); 8] = [(2, 0), (2, 3), (3, 3), (3, 1), (4, 2), (4, 3), (4, 4), (4, 5)];
/// Allocation code (minus 1) to quantization-class index, per offset row.
const OFFSET_ROWS: [&[usize]; 6] = [
    &[0, 1, 16],
    &[0, 1, 2, 3, 4, 5, 16],
    &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14],
    &[0, 1, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15],
    &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 16],
    &[0, 2, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16],
];
/// Quantization classes: (levels, bits per codeword).
const QC: [(u32, usize); 17] = [
    (3, 5),
    (5, 7),
    (7, 3),
    (9, 10),
    (15, 4),
    (31, 5),
    (63, 6),
    (127, 7),
    (255, 8),
    (511, 9),
    (1023, 10),
    (2047, 11),
    (4095, 12),
    (8191, 13),
    (16383, 14),
    (32767, 15),
    (65535, 16),
];

/// Table selection index (0=A, 1=B, 2=C, 3=D) from bitrate-per-channel.
fn mp2_table_index(bitrate_bps: u32, sample_rate: u32, channels: usize) -> usize {
    let bpc = bitrate_bps / channels as u32;
    if bpc <= 48000 {
        if sample_rate == 32000 { 3 } else { 2 }
    } else if bpc <= 80000 {
        0
    } else if sample_rate == 48000 {
        0
    } else {
        1
    }
}

/// (nbal, levels) for one band/code under table `ti`.
fn allocation_info(ti: usize, band: usize, code: u16) -> (usize, u32) {
    let (nbal, offset_row) = BITALLOC[SBQUANT_OFFSETS[ti].1[band]];
    if code == 0 {
        return (nbal, 0);
    }
    let qc_idx = OFFSET_ROWS[offset_row][(code - 1) as usize];
    (nbal, QC[qc_idx].0)
}

fn codeword_bits(levels: u32) -> usize {
    QC.iter().find(|&&(lv, _)| lv == levels).map(|&(_, b)| b).unwrap_or(0)
}

/// Parse all MP2 frames of a cluster-B sample: header fields,
/// bit allocations, scalefactor selection + scalefactors, and
/// raw sample codewords per band/channel (libmad allocation
/// tables; bit accounting closes exactly on the corpus —
/// alien_scout frame 0: 3684 sample bits, 0 ancillary).
/// Synthesis (dequantization + filterbank) is not implemented.
/// Returns `Ok(None)` when the sample is not MP2-framed;
/// bit-accounting overruns are typed errors.
pub fn decode_mp2_frames(
    bytes: &[u8],
    sample_index: usize,
) -> Result<Option<Vec<Mp2Frame>>, FsbError> {
    let file = parse_fsb(bytes)?;
    let sample = file
        .samples
        .get(sample_index)
        .ok_or(FsbError::SampleIndexOutOfRange(sample_index))?;
    let Some(_count) = sample.mp2_frame_count else {
        return Ok(None);
    };
    let start = sample.data_offset;
    let frame_bytes_all = bytes.get(start..start + sample.stored_len as usize).ok_or(FsbError::Truncated)?;
    decode_mp2_stream(frame_bytes_all)
}

/// Parse a raw MPEG-1 Layer II stream (e.g. loose `.mp2` speech
/// files in Localized paks) with the same frame parser as
/// `decode_mp2_frames`. Returns `Ok(None)` when the data does
/// not start with an MP2 frame sync. Census (Python oracle,
/// libmad tables): 207/207 sampled English.pak `.mp2` files
/// walk exact-to-EOF (17,413 frames; per-frame ancillary
/// residuals 0–24 bits = byte-alignment padding).
pub fn decode_mp2_stream(
    frame_bytes_all: &[u8],
) -> Result<Option<Vec<Mp2Frame>>, FsbError> {
    const BITRATES_KBPS: [u32; 15] = [
        0, 32, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320, 384,
    ];
    const SAMPLE_RATES: [u32; 3] = [44100, 48000, 32000];
    const ALL_CH: [usize; 2] = [0, 1];
    let mut frames = Vec::new();
    let mut pos = 0usize;
    while pos + 4 <= frame_bytes_all.len() {
        let hdr = &frame_bytes_all[pos..];
        if hdr[0] != 0xFF || hdr[1] & 0xFE != 0xFC {
            break;
        }
        let br_idx = (hdr[2] >> 4) as usize;
        let sr_idx = ((hdr[2] >> 2) & 3) as usize;
        if br_idx == 0 || br_idx >= 15 || sr_idx >= 3 {
            break;
        }
        let bitrate_bps = BITRATES_KBPS[br_idx] * 1000;
        let sample_rate = SAMPLE_RATES[sr_idx];
        let padding = (hdr[2] >> 1 & 1) as usize;
        let frame_len = 144 * bitrate_bps as usize / sample_rate as usize + padding;
        if frame_len == 0 || pos + frame_len > frame_bytes_all.len() {
            break;
        }
        let frame_data = &frame_bytes_all[pos..pos + frame_len];
        let mode = hdr[3] >> 6;
        let mode_ext = (hdr[3] >> 4) & 3;
        let protection = hdr[1] & 1;
        let mono = mode == 3;
        let channels = if mono { 1 } else { 2 };
        let table = mp2_table_index(bitrate_bps, sample_rate, channels);
        let sblimit = SBQUANT_OFFSETS[table].0;
        let mut br = BitReader { data: frame_data, pos: 0 };
        // Header (32 bits) + CRC16 when protection bit is 0.
        let _ = br.read(32);
        if protection == 0 {
            let _ = br.read(16);
        }
        let err = || FsbError::InvalidLayout("MP2 frame bit accounting mismatch");
        // Allocation.
        let joint_bound = if mode == 1 {
            (4 + 4 * mode_ext as usize).min(sblimit)
        } else {
            sblimit
        };
        let mut alloc_codes: Vec<[u16; 2]> = Vec::with_capacity(sblimit);
        for band in 0..sblimit {
            let (nbal, _) = allocation_info(table, band, 0);
            if mode == 1 && band >= joint_bound {
                let code = br.read(nbal).ok_or_else(err)? as u16;
                alloc_codes.push([code, code]);
            } else if mono {
                let code = br.read(nbal).ok_or_else(err)? as u16;
                alloc_codes.push([code, 0]);
            } else {
                let c0 = br.read(nbal).ok_or_else(err)? as u16;
                let c1 = br.read(nbal).ok_or_else(err)? as u16;
                alloc_codes.push([c0, c1]);
            }
        }
        // Scalefactor selection (2 bits per band/channel with alloc>0).
        let mut scfsi: Vec<[u8; 2]> = Vec::with_capacity(sblimit);
        for band in 0..sblimit {
            let mut s = [0u8; 2];
            for ch in 0..channels {
                if alloc_codes[band][ch] > 0 {
                    s[ch] = br.read(2).ok_or_else(err)? as u8;
                }
            }
            scfsi.push(s);
        }
        // Scalefactors (6 bits each; count by scfsi).
        let scf_count = |s: u8| -> usize {
            match s {
                0 => 3,
                1 => 2,
                2 => 1,
                _ => 2,
            }
        };
        let mut scalefactors: Vec<[Vec<u8>; 2]> = Vec::with_capacity(sblimit);
        for band in 0..sblimit {
            let mut per_ch: [Vec<u8>; 2] = [Vec::new(), Vec::new()];
            for ch in 0..channels {
                if alloc_codes[band][ch] > 0 {
                    for _ in 0..scf_count(scfsi[band][ch]) {
                        per_ch[ch].push(br.read(6).ok_or_else(err)? as u8);
                    }
                }
            }
            scalefactors.push(per_ch);
        }
        // Sample codewords in granule-major order (12 granules,
        // bands inner; grouped levels 3/5/9 use one codeword
        // per granule, ungrouped one per sample). Accounting
        // closes exactly on the corpus (alien_scout frame 0:
        // 3684 sample bits, 0 ancillary) with libmad tables.
        // Order verified against band-major by smoothness
        // (band0 mean|diff| 0.077 granule-major vs 0.133 band).
        let mut band_codewords: Vec<[Vec<u32>; 2]> =
            (0..sblimit).map(|_| [Vec::new(), Vec::new()]).collect();
        for _granule in 0..12 {
            for band in 0..sblimit {
                // Joint-stereo bands >= bound carry ONE shared sample
                // stream (read once, mirrored to both channels so
                // per-channel dequantization applies each channel's
                // own scalefactors to the common codewords).
                let shared = mode == 1 && band >= joint_bound && channels == 2;
                let ch_iter: &[usize] = if shared { &[0] } else { &ALL_CH[..channels] };
                for &ch in ch_iter {
                    let (_, lv) = allocation_info(table, band, alloc_codes[band][ch]);
                    if lv == 0 {
                        continue;
                    }
                    let bits = codeword_bits(lv);
                    let n_codes = if matches!(lv, 3 | 5 | 9) { 1 } else { 3 };
                    for _ in 0..n_codes {
                        let cw = br.read(bits).ok_or_else(err)?;
                        band_codewords[band][ch].push(cw);
                        if shared {
                            band_codewords[band][1].push(cw);
                        }
                    }
                }
            }
        }
        let mut bands: Vec<Mp2Band> = Vec::with_capacity(sblimit);
        for band in 0..sblimit {
            let (_, levels) = allocation_info(table, band, alloc_codes[band][0]);
            bands.push(Mp2Band {
                alloc_code: alloc_codes[band],
                levels,
                scfsi: scfsi[band],
                scalefactors: std::mem::take(&mut scalefactors[band]),
                codewords: std::mem::take(&mut band_codewords[band]),
            });
        }
        let ancillary_bits = br.remaining();
        frames.push(Mp2Frame {
            bitrate_bps,
            sample_rate,
            mode,
            mode_ext,
            bands,
            ancillary_bits,
        });
        pos += frame_len;
    }
    Ok(if frames.is_empty() { None } else { Some(frames) })
}

/// Synthesis window int32 table (257 entries) from the
/// authorized `fmodex64.dll` at file offset 0xcca50 — the
/// actual MPEG Layer II window used by FMOD's decoder
/// (identified by disassembly of the synth routines at
/// VA 0x180076168/0x180076fa8 + native execution harness:
/// reproduces FMOD output to RMS 0.03 LSB, max 1 LSB).
/// W[n] = INT[min(n, 512-n)] / 65536, signed, peak 75038/65536.
const MP2_WINDOW_INT: [i32; 257] = [
    0, -1, -1, -1, -1, -1, -1, -2,
    -2, -2, -2, -3, -3, -4, -4, -5,
    -5, -6, -7, -7, -8, -9, -10, -11,
    -13, -14, -16, -17, -19, -21, -24, -26,
    -29, -31, -35, -38, -41, -45, -49, -53,
    -58, -63, -68, -73, -79, -85, -91, -97,
    -104, -111, -117, -125, -132, -139, -147, -154,
    -161, -169, -176, -183, -190, -196, -202, -208,
    -213, -218, -222, -225, -227, -228, -228, -227,
    -224, -221, -215, -208, -200, -189, -177, -163,
    -146, -127, -106, -83, -57, -29, 2, 36,
    72, 111, 153, 197, 244, 294, 347, 401,
    459, 519, 581, 645, 711, 779, 848, 919,
    991, 1064, 1137, 1210, 1283, 1356, 1428, 1498,
    1567, 1634, 1698, 1759, 1817, 1870, 1919, 1962,
    2001, 2032, 2057, 2075, 2085, 2087, 2080, 2063,
    2037, 2000, 1952, 1893, 1822, 1739, 1644, 1535,
    1414, 1280, 1131, 970, 794, 605, 402, 185,
    -45, -288, -545, -814, -1095, -1388, -1692, -2006,
    -2330, -2663, -3004, -3351, -3705, -4063, -4425, -4788,
    -5153, -5517, -5879, -6237, -6589, -6935, -7271, -7597,
    -7910, -8209, -8491, -8755, -8998, -9219, -9416, -9585,
    -9727, -9838, -9916, -9959, -9966, -9935, -9863, -9750,
    -9592, -9389, -9139, -8840, -8492, -8092, -7640, -7134,
    -6574, -5959, -5288, -4561, -3776, -2935, -2037, -1082,
    -70, 998, 2122, 3300, 4533, 5818, 7154, 8540,
    9975, 11455, 12980, 14548, 16155, 17799, 19478, 21189,
    22929, 24694, 26482, 28289, 30112, 31947, 33791, 35640,
    37489, 39336, 41176, 43006, 44821, 46617, 48390, 50137,
    51853, 53534, 55178, 56778, 58333, 59838, 61289, 62684,
    64019, 65290, 66494, 67629, 68692, 69679, 70590, 71420,
    72169, 72835, 73415, 73908, 74313, 74630, 74856, 74992,
    75038,
];

fn mp2_window(n: usize) -> f32 {
    MP2_WINDOW_INT[n.min(512 - n)] as f32 / 65536.0
}

/// Per-channel MPEG-1 Layer II synthesis filterbank with the
/// exact net formula identified from FMOD's decoder:
/// `out[t][j] = Σ_q Σ_i S_i[t-q] · W[32q+j] · cos((2i+1)π(32q+j+16)/64)`
/// over a 16-block (512-sample) history. Float output is
/// unscaled (FMOD's int16 path multiplies by 32767 and clips).
pub struct Mp2Synthesizer {
    /// Ring of past subband blocks, newest first after push.
    history: [[f32; 32]; 16],
    /// cos_table[i][n] = cos((2i+1)π(n+16)/64), i,n in 0..32/512.
    cos_table: Box<[[f32; 512]; 32]>,
    window: [f32; 512],
}

impl Mp2Synthesizer {
    pub fn new() -> Self {
        let mut cos_table = Box::new([[0.0f32; 512]; 32]);
        for i in 0..32 {
            for n in 0..512 {
                cos_table[i][n] =
                    ((2 * i + 1) as f32 * std::f32::consts::PI * (n + 16) as f32 / 64.0).cos();
            }
        }
        let mut window = [0.0f32; 512];
        for (n, w) in window.iter_mut().enumerate() {
            *w = mp2_window(n);
        }
        Self { history: [[0.0; 32]; 16], cos_table, window }
    }

    /// Push one block of 32 dequantized subband samples
    /// (one per subband, band 0 first) and return 32 PCM samples.
    pub fn push_block(&mut self, s: [f32; 32]) -> [f32; 32] {
        self.history.rotate_right(1);
        self.history[0] = s;
        let mut out = [0.0f32; 32];
        for j in 0..32 {
            let mut acc = 0.0f32;
            for q in 0..16 {
                let n = 32 * q + j;
                let w = self.window[n];
                if w == 0.0 {
                    continue;
                }
                let hist = &self.history[q];
                let mut sum_i = 0.0f32;
                for i in 0..32 {
                    sum_i += hist[i] * self.cos_table[i][n];
                }
                acc += w * sum_i;
            }
            out[j] = acc;
        }
        out
    }
}

impl Default for Mp2Synthesizer {
    fn default() -> Self {
        Self::new()
    }
}

/// Synthesize mono-mixdown float PCM from parsed MP2 frames
/// (per-channel synthesizers with persistent history across
/// frames; silent/short bands contribute zeros).
pub fn synthesize_mp2_frames(frames: &[Mp2Frame]) -> Vec<f32> {
    let mut synths = [Mp2Synthesizer::new(), Mp2Synthesizer::new()];
    let mut out: Vec<f32> = Vec::with_capacity(frames.len() * 1152);
    for frame in frames {
        let channels = if frame.mode == 3 { 1 } else { 2 };
        // Dequantized subband samples per channel: [ch][band][36].
        let mut chan_bands: [Vec<Vec<f32>>; 2] = [Vec::new(), Vec::new()];
        for ch in 0..channels {
            for band in &frame.bands {
                chan_bands[ch].push(band.dequantized(ch));
            }
        }
        for block in 0..36 {
            let mut mix = [0.0f32; 32];
            for ch in 0..channels {
                let mut s = [0.0f32; 32];
                for (i, samples) in chan_bands[ch].iter().enumerate().take(32) {
                    if block < samples.len() {
                        s[i] = samples[block];
                    }
                }
                let pcm = synths[ch].push_block(s);
                for j in 0..32 {
                    mix[j] += pcm[j] / channels as f32;
                }
            }
            out.extend_from_slice(&mix);
        }
    }
    out
}

/// Decode a cluster-B FSB sample to mono float PCM via MP2
/// frame parsing + synthesis. `Ok(None)` when not MP2-framed.
pub fn decode_mp2_pcm(
    bytes: &[u8],
    sample_index: usize,
) -> Result<Option<Vec<f32>>, FsbError> {
    match decode_mp2_frames(bytes, sample_index)? {
        Some(frames) => Ok(Some(synthesize_mp2_frames(&frames))),
        None => Ok(None),
    }
}

/// Decode a raw MP2 stream (loose `.mp2`) to mono float PCM.
pub fn decode_mp2_stream_pcm(data: &[u8]) -> Result<Option<Vec<f32>>, FsbError> {
    match decode_mp2_stream(data)? {
        Some(frames) => Ok(Some(synthesize_mp2_frames(&frames))),
        None => Ok(None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pak::PakArchive;

    fn synthetic_fsb(samples: &[(u32, u32, u32, u16, &[i16])], data_size_override: Option<u32>) -> Vec<u8> {
        // samples: (frames, stored_len, rate, channels, pcm_values)
        // Pad each sample's data to its stored_len with zeros.
        let mut payload: Vec<u8> = Vec::new();
        for (frames, stored, _, ch, pcm) in samples {
            let mut chunk: Vec<u8> = Vec::new();
            for v in *pcm {
                chunk.extend_from_slice(&v.to_le_bytes());
            }
            let need = *frames as usize * *ch as usize * 2;
            chunk.truncate(need.min(*stored as usize));
            while chunk.len() < *stored as usize {
                chunk.push(0);
            }
            payload.extend_from_slice(&chunk);
        }
        let data_size = data_size_override.unwrap_or(payload.len() as u32);
        let mut out = Vec::new();
        out.extend_from_slice(b"FSB3");
        out.extend_from_slice(&(samples.len() as u32).to_le_bytes());
        out.extend_from_slice(&((80 * samples.len()) as u32).to_le_bytes());
        out.extend_from_slice(&data_size.to_le_bytes());
        out.extend_from_slice(&0x0003_0001u32.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        for (i, (frames, stored, rate, ch, _)) in samples.iter().enumerate() {
            let name = format!("sample{i}.wav");
            let mut header = [0u8; 80];
            header[0..2].copy_from_slice(&80u16.to_le_bytes());
            header[2..2 + name.len()].copy_from_slice(name.as_bytes());
            header[32..36].copy_from_slice(&frames.to_le_bytes());
            header[36..40].copy_from_slice(&stored.to_le_bytes());
            header[44..48].copy_from_slice(&(frames - 1).to_le_bytes());
            header[48..52].copy_from_slice(&[0x20, 0x00, 0x50, 0x00]);
            header[52..56].copy_from_slice(&rate.to_le_bytes());
            header[62..64].copy_from_slice(&ch.to_le_bytes());
            out.extend_from_slice(&header);
        }
        out.extend_from_slice(&payload);
        out
    }

    #[test]
    fn synthetic_pcm_bank_parse_and_decode() {
        // Mono PCM sample: 4 frames, stored 12 (8 data + 4 pad).
        let bank = synthetic_fsb(&[(4, 12, 22050, 1, &[0, 16384, -16384, 32767])], None);
        let f = parse_fsb(&bank).unwrap();
        assert_eq!(f.num_samples_word, 1);
        assert_eq!(f.samples.len(), 1);
        assert_eq!(f.samples[0].name, "sample0.wav");
        assert_eq!(f.samples[0].sample_rate, 22050);
        assert_eq!(f.samples[0].channels, 1);
        assert_eq!(f.samples[0].frames, 4);
        let pcm = decode_pcm16(&bank, 0).unwrap().unwrap();
        assert_eq!(pcm, vec![0.0, 0.5, -0.5, 32767.0 / 32768.0]);
    }

    #[test]
    fn synthetic_compressed_sample_decodes_none() {
        // stored (8) < frames*ch*2 (16): compressed cluster shape.
        let bank = synthetic_fsb(&[(8, 8, 32000, 1, &[1, 2, 3, 4])], None);
        let f = parse_fsb(&bank).unwrap();
        assert_eq!(f.samples[0].frames, 8);
        assert_eq!(decode_pcm16(&bank, 0).unwrap(), None);
        assert!(matches!(decode_pcm16(&bank, 5), Err(FsbError::SampleIndexOutOfRange(5))));
    }

    #[test]
    fn fsb_error_cases_do_not_panic() {
        assert_eq!(parse_fsb(&[]), Err(FsbError::Truncated));
        assert_eq!(parse_fsb(b"XXXX" ), Err(FsbError::Truncated));
        let mut bad = synthetic_fsb(&[(4, 12, 22050, 1, &[0, 1, 2, 3])], None);
        bad[0..4].copy_from_slice(b"XXXX");
        assert_eq!(parse_fsb(&bad), Err(FsbError::BadMagic));
        // data_size_override breaks the stored-sum invariant.
        let bad = synthetic_fsb(&[(4, 12, 22050, 1, &[0, 1, 2, 3])], Some(8));
        assert!(matches!(parse_fsb(&bad), Err(FsbError::InvalidLayout(_))));
        // Truncated mid-sample-header.
        let mut bank = synthetic_fsb(&[(4, 12, 22050, 1, &[0, 1, 2, 3])], None);
        bank.truncate(40);
        assert!(parse_fsb(&bank).is_err());
    }

    #[test]
    fn real_fsb_banks_match_oracle() {
        let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../extracted/game/Game/Sounds.pak");
        let Ok(pak) = PakArchive::open_file(&base) else {
            eprintln!("skipping real-file differential: {} absent", base.display());
            return;
        };
        // Compressed trolly bank: container fields exact, decode None.
        let data = pak.extract("Sounds/vehicles/vehicles_trolly.fsb").unwrap();
        let f = parse_fsb(&data).unwrap();
        assert_eq!(f.num_samples_word, 1);
        assert_eq!(f.samples.len(), 1);
        let s = &f.samples[0];
        assert_eq!(s.name, "trolly_rolling_loop.wav");
        assert_eq!((s.frames, s.stored_len, s.sample_rate, s.channels), (211200, 118800, 32000, 1));
        assert_eq!(decode_pcm16(&data, 0).unwrap(), None);
        // PCM weapons bank: 17 samples, first decodes to frames.
        let data = pak.extract("Sounds/weapons/weapons_pcm.fsb").unwrap();
        let f = parse_fsb(&data).unwrap();
        assert_eq!(f.num_samples_word, 17);
        assert_eq!(f.samples[0].name, "pistol_ch_16_fp_outdoor_01.wav");
        assert_eq!((f.samples[0].sample_rate, f.samples[0].channels), (44100, 2));
        let pcm = decode_pcm16(&data, 0).unwrap().expect("PCM cluster sample");
        assert_eq!(pcm.len(), f.samples[0].frames as usize);
        assert!(pcm.iter().any(|v| *v != 0.0));
    }

    #[test]
    fn synthetic_ima_block_decodes() {
        // One mono block: pred 0, idx 0, all nibbles 15 (lo-first).
        let mut bank = Vec::new();
        bank.extend_from_slice(b"FSB3");
        bank.extend_from_slice(&1u32.to_le_bytes());
        bank.extend_from_slice(&80u32.to_le_bytes());
        bank.extend_from_slice(&36u32.to_le_bytes());
        bank.extend_from_slice(&0x0003_0001u32.to_le_bytes());
        bank.extend_from_slice(&0u32.to_le_bytes());
        let mut header = [0u8; 80];
        header[0..2].copy_from_slice(&80u16.to_le_bytes());
        header[2..12].copy_from_slice(b"ima.wav\x00\x00\x00");
        header[32..36].copy_from_slice(&64u32.to_le_bytes()); // frames
        header[36..40].copy_from_slice(&36u32.to_le_bytes()); // stored
        header[52..56].copy_from_slice(&32000u32.to_le_bytes());
        header[62..64].copy_from_slice(&1u16.to_le_bytes());
        bank.extend_from_slice(&header);
        let mut block = vec![0xFFu8; 36]; // header pred=idx=0 overwritten below
        block[0..4].copy_from_slice(&[0, 0, 0, 0]);
        bank.extend_from_slice(&block);
        let out = decode_ima(&bank, 0).unwrap().expect("IMA cluster");
        assert_eq!(out.len(), 64);
        // Framing: header pred (0) IS sample 0; nibble 63 (hi nibble
        // of byte 35, here 15) is padding and must be ignored.
        // step0=7: diff=(7>>3)+7+3+1=11, sign negative -> -11; idx->8, step16: diff=2+16+8+4=30 -> -41.
        assert_eq!(out[0], 0.0);
        assert_eq!(out[1], -11.0 / 32768.0);
        assert_eq!(out[2], -41.0 / 32768.0);
        // PCM-shaped sample is not IMA: detection rejects by size.
        let pcm_bank = synthetic_fsb(&[(4, 12, 22050, 1, &[0, 1, 2, 3])], None);
        assert_eq!(decode_ima(&pcm_bank, 0).unwrap(), None);
        assert!(matches!(decode_ima(&pcm_bank, 9), Err(FsbError::SampleIndexOutOfRange(9))));
    }

    #[test]
    fn real_ima_banks_decode_provisional() {
        let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../extracted/game/Game/Sounds.pak");
        let Ok(pak) = PakArchive::open_file(&base) else {
            eprintln!("skipping real-file differential: {} absent", base.display());
            return;
        };
        let rms = |v: &[f32]| (v.iter().map(|x| x * x).sum::<f32>() / v.len() as f32).sqrt();
        // Mono trolly: full-length provisional decode.
        let data = pak.extract("Sounds/vehicles/vehicles_trolly.fsb").unwrap();
        let out = decode_ima(&data, 0).unwrap().expect("IMA cluster");
        assert_eq!(out.len(), 211200);
        assert!(rms(&out) > 0.1, "rms={}", rms(&out));
        // Mono dialog sample 0.
        let data = pak.extract("Sounds/dialog/dialog_start_stop.fsb").unwrap();
        let out = decode_ima(&data, 0).unwrap().expect("IMA cluster");
        assert_eq!(out.len(), 5824);
        assert!(rms(&out) > 0.1);
        // Stereo cutscene sample (4-byte-word interleaved channels):
        // block-boundary steps must be comparable to interior steps.
        let data = pak.extract("Sounds/cutscenes/cutscenes_core_streamed.fsb").unwrap();
        let out = decode_ima(&data, 0).unwrap().expect("IMA cluster");
        assert_eq!(out.len(), 280320);
        assert!(rms(&out) > 0.1, "rms={}", rms(&out));
        let boundary: Vec<f32> = (64..out.len()).step_by(64).map(|i| (out[i] - out[i - 1]).abs()).collect();
        let interior: Vec<f32> = out.windows(2).enumerate()
            .filter(|(i, _)| i % 64 != 63)
            .map(|(_, w)| (w[1] - w[0]).abs())
            .collect();
        let mean = |v: &[f32]| v.iter().sum::<f32>() / v.len() as f32;
        let (b, i) = (mean(&boundary), mean(&interior));
        assert!(i > 0.0 && b / i < 2.0, "boundary/interior = {} (b={b} i={i})", b / i);
        // PCM bank sample is not IMA-detected.
        let data = pak.extract("Sounds/weapons/weapons_pcm.fsb").unwrap();
        assert_eq!(decode_ima(&data, 0).unwrap(), None);
    }

    #[test]
    fn synthetic_mp2_framing_detected() {
        // Two fake MP2 frames (FF FD 90 00 + 518 zero bytes each).
        let mut payload = vec![0u8; 1044];
        for f in 0..2 {
            payload[f * 522] = 0xFF;
            payload[f * 522 + 1] = 0xFD;
            payload[f * 522 + 2] = 0x90; // 160 kbps, 44100 Hz
        }
        let mut bank = Vec::new();
        bank.extend_from_slice(b"FSB3");
        bank.extend_from_slice(&1u32.to_le_bytes());
        bank.extend_from_slice(&80u32.to_le_bytes());
        bank.extend_from_slice(&1044u32.to_le_bytes());
        bank.extend_from_slice(&0x0003_0001u32.to_le_bytes());
        bank.extend_from_slice(&0u32.to_le_bytes());
        let mut header = [0u8; 80];
        header[0..2].copy_from_slice(&80u16.to_le_bytes());
        header[32..36].copy_from_slice(&2304u32.to_le_bytes());
        header[36..40].copy_from_slice(&1044u32.to_le_bytes());
        header[52..56].copy_from_slice(&44100u32.to_le_bytes());
        header[62..64].copy_from_slice(&1u16.to_le_bytes());
        bank.extend_from_slice(&header);
        bank.extend_from_slice(&payload);
        let f = parse_fsb(&bank).unwrap();
        assert_eq!(f.samples[0].mp2_frame_count, Some(2));
        // PCM-synthetic sample is not MP2-framed.
        let pcm_bank = synthetic_fsb(&[(4, 12, 22050, 1, &[0, 1, 2, 3])], None);
        assert_eq!(parse_fsb(&pcm_bank).unwrap().samples[0].mp2_frame_count, None);
    }

    #[test]
    fn real_mp2_framing_detected() {
        let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../extracted/game/Game/Sounds.pak");
        let Ok(pak) = PakArchive::open_file(&base) else {
            eprintln!("skipping real-file differential: {} absent", base.display());
            return;
        };
        // Cluster-B bank: sample 0 = 66816 frames = 58 MP2 frames.
        let data = pak.extract("Sounds/alien/alien_scout.fsb").unwrap();
        let f = parse_fsb(&data).unwrap();
        assert_eq!(f.samples[0].frames, 66816);
        assert_eq!(f.samples[0].mp2_frame_count, Some(58));
        // Cluster-A trolly sample is not MP2-framed.
        let data = pak.extract("Sounds/vehicles/vehicles_trolly.fsb").unwrap();
        assert_eq!(parse_fsb(&data).unwrap().samples[0].mp2_frame_count, None);
    }

    fn synthetic_mp2_bank() -> Vec<u8> {
        // One mono sample, one all-zero-allocation MP2 frame (313 B).
        let mut frame = vec![0u8; 313];
        frame[0] = 0xFF;
        frame[1] = 0xFD;
        frame[2] = 0x60; // bitrate idx 6 (96k), sr idx 0 (44100), pad 0
        frame[3] = 0xC0; // mode 3 (mono)
        let mut bank = Vec::new();
        bank.extend_from_slice(b"FSB3");
        bank.extend_from_slice(&1u32.to_le_bytes());
        bank.extend_from_slice(&80u32.to_le_bytes());
        bank.extend_from_slice(&313u32.to_le_bytes());
        bank.extend_from_slice(&0x0003_0001u32.to_le_bytes());
        bank.extend_from_slice(&0u32.to_le_bytes());
        let mut header = [0u8; 80];
        header[0..2].copy_from_slice(&80u16.to_le_bytes());
        header[32..36].copy_from_slice(&1152u32.to_le_bytes());
        header[36..40].copy_from_slice(&313u32.to_le_bytes());
        header[52..56].copy_from_slice(&44100u32.to_le_bytes());
        header[62..64].copy_from_slice(&1u16.to_le_bytes());
        bank.extend_from_slice(&header);
        bank.extend_from_slice(&frame);
        bank
    }

    #[test]
    fn synthetic_mp2_frame_parses() {
        let bank = synthetic_mp2_bank();
        let frames = decode_mp2_frames(&bank, 0).unwrap().expect("MP2 sample");
        assert_eq!(frames.len(), 1);
        let f = &frames[0];
        assert_eq!((f.bitrate_bps, f.sample_rate, f.mode), (96000, 44100, 3));
        assert_eq!(f.bands.len(), 30);
        assert!(f.bands.iter().all(|b| b.levels == 0 && b.codewords[0].is_empty()));
        // 313*8 - 32 header - 94 allocation bits = 2378 ancillary bits.
        assert_eq!(f.ancillary_bits, 2378);
        // Non-MP2 sample -> None; bad index -> typed error.
        let pcm_bank = synthetic_fsb(&[(4, 12, 22050, 1, &[0, 1, 2, 3])], None);
        assert_eq!(decode_mp2_frames(&pcm_bank, 0).unwrap(), None);
        assert!(matches!(decode_mp2_frames(&pcm_bank, 9), Err(FsbError::SampleIndexOutOfRange(9))));
    }

    #[test]
    fn real_mp2_frames_parse() {
        let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../extracted/game/Game/Sounds.pak");
        let Ok(pak) = PakArchive::open_file(&base) else {
            eprintln!("skipping real-file differential: {} absent", base.display());
            return;
        };
        let data = pak.extract("Sounds/alien/alien_scout.fsb").unwrap();
        let frames = decode_mp2_frames(&data, 0).unwrap().expect("MP2 sample");
        assert_eq!(frames.len(), 58);
        let f0 = &frames[0];
        assert_eq!((f0.bitrate_bps, f0.sample_rate, f0.mode), (160000, 44100, 3));
        // Census frame-0 allocation vector prefix (bands 0..=2 codes 8,7,6).
        let codes: Vec<u16> = f0.bands[..3].iter().map(|b| b.alloc_code[0]).collect();
        assert_eq!(codes, vec![8, 7, 6]);
        // Frame 0 accounting closes exactly: 0 ancillary bits.
        assert_eq!(f0.ancillary_bits, 0);
        assert!(!f0.bands[0].codewords[0].is_empty());
        assert!(frames.iter().all(|f| f.bands.iter().all(|b| {
            b.scalefactors[0].iter().all(|&s| s < 63)
        })));
    }

    #[test]
    fn synthetic_mp2_dequantize() {
        // Grouped L=5 band, scf all index 0 (=2.0), codewords: center (62 -> (2,2,2)) and 0.
        let band = Mp2Band {
            alloc_code: [2, 0],
            levels: 5,
            scfsi: [0, 0],
            scalefactors: [vec![0, 0, 0], Vec::new()],
            codewords: [vec![62, 0, 62, 62, 62, 62, 62, 62, 62, 62, 62, 62], Vec::new()],
        };
        let out = band.dequantized(0);
        assert_eq!(out.len(), 36);
        assert_eq!(&out[0..3], &[0.0, 0.0, 0.0]);
        // Codeword 0 -> parts (0,0,0): ((1)/5 - 1) * 2.0 = -1.6.
        assert!((out[3] - (-1.6)).abs() < 1e-6, "{}", out[3]);
        assert!(band.dequantized(1).is_empty());
        // Silent band -> empty.
        let silent = Mp2Band {
            alloc_code: [0, 0],
            levels: 0,
            scfsi: [0, 0],
            scalefactors: [Vec::new(), Vec::new()],
            codewords: [Vec::new(), Vec::new()],
        };
        assert!(silent.dequantized(0).is_empty());
    }

    #[test]
    fn real_mp2_dequantize_frame0() {
        let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../extracted/game/Game/Sounds.pak");
        let Ok(pak) = PakArchive::open_file(&base) else {
            eprintln!("skipping real-file differential: {} absent", base.display());
            return;
        };
        let data = pak.extract("Sounds/alien/alien_scout.fsb").unwrap();
        let frames = decode_mp2_frames(&data, 0).unwrap().expect("MP2 sample");
        let band0 = &frames[0].bands[0];
        assert_eq!(band0.levels, 511);
        let vals = band0.dequantized(0);
        assert_eq!(vals.len(), 36);
        // First codewords are 255 (exact center for 511 levels) -> 0.0.
        assert_eq!(&vals[0..3], &[0.0, 0.0, 0.0]);
        assert!(vals.iter().all(|v| v.is_finite()));
        // Granule-major reading: band0 codewords are granule-interleaved
        // in the bitstream but stored per-band in granule order here.
        assert_eq!(band0.codewords[0].len(), 36);
        assert_eq!(band0.codewords[0][0], 255);
    }

    #[test]
    fn synthetic_mp2_stream_rejects_non_mp2() {
        assert_eq!(decode_mp2_stream(&[]).unwrap(), None);
        assert_eq!(decode_mp2_stream(&[0u8; 64]).unwrap(), None);
    }

    #[test]
    fn real_mp2_speech_census() {
        let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../extracted/game/Game/Localized/English.pak");
        let Ok(pak) = PakArchive::open_file(&base) else {
            eprintln!("skipping real-file differential: {} absent", base.display());
            return;
        };
        let names: Vec<String> = pak
            .entries()
            .iter()
            .filter(|e| e.name.to_lowercase().ends_with(".mp2"))
            .map(|e| e.name.clone())
            .collect();
        assert_eq!(names.len(), 7632);
        let mut checked = 0usize;
        let mut total_frames = 0usize;
        for name in names.iter().step_by(37) {
            let data = pak.extract(name).unwrap();
            let frames = decode_mp2_stream(&data)
                .unwrap_or_else(|e| panic!("{name}: {e:?}"))
                .unwrap_or_else(|| panic!("{name} did not parse as MP2 stream"));
            assert!(!frames.is_empty(), "{name}");
            // Ancillary is byte-alignment padding only (oracle census: 0..=24 bits).
            assert!(frames.iter().all(|f| f.ancillary_bits <= 32), "{name}");
            assert!(frames
                .iter()
                .flat_map(|f| &f.bands)
                .all(|b| b.codewords[0].iter().all(|&c| (c as u64) < (b.levels.max(1) as u64).pow(3) || b.levels == 0)));
            total_frames += frames.len();
            checked += 1;
        }
        assert_eq!(checked, 207);
        assert!(total_frames > 10000, "frames {total_frames}");
    }

    #[test]
    fn synthetic_mp2_synthesis_silence_and_tone() {
        let mut synth = Mp2Synthesizer::new();
        for _ in 0..4 {
            assert_eq!(synth.push_block([0.0; 32]), [0.0; 32]);
        }
        // Constant single-band input (band 5 at 0.1): unity gain in
        // steady state (FMOD harness measured RMS 0.1000).
        let mut last = [0.0f32; 32];
        for _ in 0..200 {
            let mut s = [0.0f32; 32];
            s[5] = 0.1;
            last = synth.push_block(s);
        }
        let rms = (last.iter().map(|x| x * x).sum::<f32>() / 32.0).sqrt();
        assert!((rms - 0.1).abs() < 0.01, "steady rms {rms}");
        assert!(last.iter().all(|v| v.is_finite()));
    }

    #[test]
    fn real_mp2_synthesis_alien_scout() {
        let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../extracted/game/Game/Sounds.pak");
        let Ok(pak) = PakArchive::open_file(&base) else {
            eprintln!("skipping real-file differential: {} absent", base.display());
            return;
        };
        let data = pak.extract("Sounds/alien/alien_scout.fsb").unwrap();
        let pcm = decode_mp2_pcm(&data, 0).unwrap().expect("MP2 sample");
        assert_eq!(pcm.len(), 66816);
        let rms = (pcm.iter().map(|x| x * x).sum::<f32>() / pcm.len() as f32).sqrt();
        // FMOD native reference: RMS 0.2896, peak 1.0 (clipped int16).
        assert!((0.15..0.5).contains(&rms), "rms {rms}");
        let peak = pcm.iter().map(|x| x.abs()).fold(0.0f32, f32::max);
        // Float-domain overshoot: FMOD's int16 path clips at ±1.0
        // (0.46% of samples); unclipped float peak legitimately exceeds 1.
        assert!(peak < 2.0, "peak {peak}");
        // History ramp-up: first block output is tiny (W[0..31] ~ 0).
        assert!(pcm[..32].iter().all(|v| v.abs() < 0.01), "first block {:?}", &pcm[..4]);
        // Block-boundary continuity comparable to interior (FMOD: 1.02).
        let boundary: Vec<f32> = (32..pcm.len()).step_by(32).map(|i| (pcm[i] - pcm[i - 1]).abs()).collect();
        let interior: Vec<f32> = pcm.windows(2).enumerate()
            .filter(|(i, _)| i % 32 != 31)
            .map(|(_, w)| (w[1] - w[0]).abs())
            .collect();
        let mean = |v: &[f32]| v.iter().sum::<f32>() / v.len() as f32;
        let ratio = mean(&boundary) / mean(&interior);
        assert!(ratio < 1.5, "boundary ratio {ratio}");
        assert!(pcm.iter().all(|v| v.is_finite()));
    }
}
