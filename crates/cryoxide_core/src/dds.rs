//! DDS texture header parser (legacy asset compatibility).
//!
//! Parses the 128-byte `DDS_HEADER` (magic, size, dimensions,
//! mip count, pixel-format fourCC and channel masks), computes
//! the standard mip-chain data length, and decodes DXT1/DXT3/
//! DXT5 levels and uncompressed levels (8/16/24/32-bit channels
//! described by masks) to RGBA8. A `DX10` fourCC additionally
//! carries the 20-byte `DDS_HEADER_DXT10` extension (DXGI format,
//! resource dimension, array size); DXGI formats that map onto the
//! decoders above are decoded, every other DXGI format is a typed
//! `UnsupportedDxgiFormat` error. Differential reference:
//! headers of the authorized extracted `Game/Levels/**` textures
//! (e.g. Armada.dds: 2048x2048 DXT1, 12 mips). Note those files
//! carry trailing bytes beyond the computed chain (observed +32
//! on Armada, +20 on core.dds) — recorded as unresolved in
//! `KNOWN_ISSUES.md`; the computed length follows the standard.

use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DdsHeader {
    pub width: u32,
    pub height: u32,
    pub mip_maps: u32,
    pub depth: u32,
    pub pitch_or_linear_size: u32,
    pub flags: u32,
    pub four_cc: Option<[u8; 4]>,
    pub rgb_bit_count: u32,
    /// Channel masks `[red, green, blue, alpha]` (offsets
    /// 92, 96, 100, 104); all zero for compressed formats.
    pub masks: [u32; 4],
    pub caps: u32,
    /// The 20-byte DX10 extension, present exactly when
    /// `four_cc == Some(*b"DX10")`.
    pub dx10: Option<Dx10Header>,
}

/// The `DDS_HEADER_DXT10` extension that follows the 128-byte
/// header when the fourCC is `DX10`. Fields keep their DirectX
/// names: `dxgi_format`, `resource_dimension` (2 = 1D,
/// 3 = 2D, 4 = 3D), `misc_flag`, `array_size` (1 for a plain
/// texture, 6 for a cubemap, N for an array) and `misc_flags2`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dx10Header {
    pub dxgi_format: u32,
    pub resource_dimension: u32,
    pub misc_flag: u32,
    pub array_size: u32,
    pub misc_flags2: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DdsError {
    Truncated,
    BadMagic,
    BadHeaderSize(u32),
    ZeroDimension,
    UnsupportedFourCc([u8; 4]),
    /// A `DX10` header names a DXGI format this decoder does
    /// not implement (the payload is the DXGI format number).
    UnsupportedDxgiFormat(u32),
    InvalidLevel(u32),
    UnsupportedBitCount(u32),
    InvalidMask(u32),
}

impl fmt::Display for DdsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Truncated => write!(f, "truncated DDS data"),
            Self::BadMagic => write!(f, "missing DDS magic"),
            Self::BadHeaderSize(s) => write!(f, "bad DDS header size {s} (expected 124)"),
            Self::ZeroDimension => write!(f, "zero DDS dimension"),
            Self::UnsupportedFourCc(cc) => {
                write!(f, "unsupported DDS fourCC {:?}", String::from_utf8_lossy(cc))
            }
            Self::UnsupportedDxgiFormat(n) => write!(f, "unsupported DXGI format {n}"),
            Self::InvalidLevel(l) => write!(f, "invalid mip level {l}"),
            Self::UnsupportedBitCount(n) => {
                write!(f, "unsupported DDS bit count {n} (expected 8, 16, 24 or 32)")
            }
            Self::InvalidMask(m) => write!(f, "invalid DDS channel mask {m:#010x}"),
        }
    }
}

impl std::error::Error for DdsError {}

fn u32le(b: &[u8], off: usize) -> Result<u32, DdsError> {
    let s = b.get(off..off + 4).ok_or(DdsError::Truncated)?;
    Ok(u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

pub fn parse_dds(bytes: &[u8]) -> Result<DdsHeader, DdsError> {
    if bytes.len() < 128 {
        return Err(DdsError::Truncated);
    }
    if &bytes[0..4] != b"DDS " {
        return Err(DdsError::BadMagic);
    }
    let header_size = u32le(bytes, 4)?;
    if header_size != 124 {
        return Err(DdsError::BadHeaderSize(header_size));
    }
    let flags = u32le(bytes, 8)?;
    let height = u32le(bytes, 12)?;
    let width = u32le(bytes, 16)?;
    let pitch_or_linear_size = u32le(bytes, 20)?;
    let depth = u32le(bytes, 24)?;
    let mip_maps = u32le(bytes, 28)?;
    // Pixel format block starts at 76: size, flags, fourCC, bit count.
    let four_cc_raw = [bytes[84], bytes[85], bytes[86], bytes[87]];
    let four_cc = if four_cc_raw.iter().all(|b| *b == 0) { None } else { Some(four_cc_raw) };
    let rgb_bit_count = u32le(bytes, 88)?;
    let masks = [
        u32le(bytes, 92)?,
        u32le(bytes, 96)?,
        u32le(bytes, 100)?,
        u32le(bytes, 104)?,
    ];
    let caps = u32le(bytes, 108)?;
    if width == 0 || height == 0 {
        return Err(DdsError::ZeroDimension);
    }
    let dx10 = if four_cc == Some(*b"DX10") {
        // The DX10 extension follows the 128-byte header; its
        // presence is part of the header, so a short file is
        // truncated rather than a valid legacy header.
        Some(Dx10Header {
            dxgi_format: u32le(bytes, 128)?,
            resource_dimension: u32le(bytes, 132)?,
            misc_flag: u32le(bytes, 136)?,
            array_size: u32le(bytes, 140)?,
            misc_flags2: u32le(bytes, 144)?,
        })
    } else {
        None
    };
    Ok(DdsHeader {
        width,
        height,
        mip_maps,
        depth,
        pitch_or_linear_size,
        flags,
        four_cc,
        rgb_bit_count,
        masks,
        caps,
        dx10,
    })
}

/// Channel masks for the two 32-bit DXGI formats we decode
/// (byte order in memory, as the legacy masks describe it).
const RGBA8_MASKS: [u32; 4] = [0x0000_00ff, 0x0000_ff00, 0x00ff_0000, 0xff00_0000];
const BGRA8_MASKS: [u32; 4] = [0x00ff_0000, 0x0000_ff00, 0x0000_00ff, 0xff00_0000];

/// The pixel layout addressed by the chain/level helpers: either
/// a 4x4 block-compressed format or an uncompressed mask layout.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SurfaceLayout {
    Block { four_cc: [u8; 4], block_bytes: u64 },
    Uncompressed { bytes_per_pixel: u64, bit_count: u32, masks: [u32; 4] },
}

impl DdsHeader {
    pub fn four_cc_name(&self) -> String {
        match self.four_cc {
            Some(cc) => String::from_utf8_lossy(&cc).into_owned(),
            None => "UNCOMPRESSED".to_string(),
        }
    }

    /// DXGI format to the layouts our decoders already implement.
    /// Everything else (BC7, floating point, depth, ...) is
    /// deliberately absent so it becomes a typed error rather
    /// than a guessed decode.
    fn dxgi_layout(dxgi_format: u32) -> Option<SurfaceLayout> {
        Some(match dxgi_format {
            28 | 29 => SurfaceLayout::Uncompressed {
                bytes_per_pixel: 4,
                bit_count: 32,
                masks: RGBA8_MASKS,
            },
            87 | 91 => SurfaceLayout::Uncompressed {
                bytes_per_pixel: 4,
                bit_count: 32,
                masks: BGRA8_MASKS,
            },
            71 | 72 => SurfaceLayout::Block { four_cc: *b"DXT1", block_bytes: 8 },
            74 | 75 => SurfaceLayout::Block { four_cc: *b"DXT3", block_bytes: 16 },
            77 | 78 => SurfaceLayout::Block { four_cc: *b"DXT5", block_bytes: 16 },
            _ => return None,
        })
    }

    /// Layout used for chain length/offset math, or `None` when
    /// the format is unknown/unsupported (no error detail).
    fn layout(&self) -> Option<SurfaceLayout> {
        if let Some(dx10) = &self.dx10 {
            return Self::dxgi_layout(dx10.dxgi_format);
        }
        if let Some(cc) = self.four_cc {
            return match cc {
                [b'D', b'X', b'T', b'1'] => {
                    Some(SurfaceLayout::Block { four_cc: cc, block_bytes: 8 })
                }
                [b'D', b'X', b'T', b'3'] | [b'D', b'X', b'T', b'5'] => {
                    Some(SurfaceLayout::Block { four_cc: cc, block_bytes: 16 })
                }
                _ => None,
            };
        }
        let bytes_per_pixel = match self.rgb_bit_count {
            8 => 1,
            16 => 2,
            24 => 3,
            32 => 4,
            _ => return None,
        };
        Some(SurfaceLayout::Uncompressed {
            bytes_per_pixel,
            bit_count: self.rgb_bit_count,
            masks: self.masks,
        })
    }

    /// Like [`Self::layout`], but distinguishes unsupported
    /// formats with the typed decode error.
    fn decode_layout(&self) -> Result<SurfaceLayout, DdsError> {
        if let Some(dx10) = &self.dx10 {
            return Self::dxgi_layout(dx10.dxgi_format)
                .ok_or(DdsError::UnsupportedDxgiFormat(dx10.dxgi_format));
        }
        if let Some(layout) = self.layout() {
            return Ok(layout);
        }
        match self.four_cc {
            Some(cc) => Err(DdsError::UnsupportedFourCc(cc)),
            None => Err(DdsError::UnsupportedBitCount(self.rgb_bit_count)),
        }
    }

    /// Bytes per 4x4 block for DXT1 (8) / DXT3 / DXT5 (16),
    /// including DX10 headers mapped onto those formats;
    /// `None` for uncompressed or unknown formats.
    pub fn block_bytes(&self) -> Option<u64> {
        match self.layout()? {
            SurfaceLayout::Block { block_bytes, .. } => Some(block_bytes),
            SurfaceLayout::Uncompressed { .. } => None,
        }
    }

    /// Bytes per pixel for a supported uncompressed format
    /// (8/16/24/32-bit, or a DX10 header mapped onto one), or
    /// `None` for compressed/unknown formats and for
    /// `rgb_bit_count == 0` or any other bit count. A zero bit
    /// count therefore yields no chain length (the
    /// synthetic-header case); decoding such a header reports
    /// `UnsupportedBitCount(0)` instead.
    fn uncompressed_bytes_per_pixel(&self) -> Option<u64> {
        match self.layout()? {
            SurfaceLayout::Uncompressed { bytes_per_pixel, .. } => Some(bytes_per_pixel),
            SurfaceLayout::Block { .. } => None,
        }
    }

    /// Mip levels to walk: `mip_maps` (0 treated as 1) capped at
    /// the longest possible chain for the dimensions
    /// (`floor(log2(max(w, h))) + 1`). The cap only affects
    /// malformed headers and prevents unbounded work.
    fn level_count(&self) -> u32 {
        let declared = if self.mip_maps == 0 { 1 } else { self.mip_maps };
        let max_dim = self.width.max(self.height).max(1);
        declared.min(32 - max_dim.leading_zeros())
    }

    /// Standard mip-chain data length: for compressed formats
    /// sum over levels of ceil(w/4)*ceil(h/4)*block_bytes, for
    /// supported uncompressed formats sum of w*h*bytes_per_pixel,
    /// with dimensions halved per level (min 1). Level count is
    /// `mip_maps` (0 treated as 1, capped as in
    /// [`Self::level_count`]). `None` for unknown formats and
    /// uncompressed headers with bit count 0/unsupported.
    pub fn expected_data_len(&self) -> Option<u64> {
        let levels = self.level_count();
        let mut total: u64 = 0;
        if let Some(block) = self.block_bytes() {
            for l in 0..levels {
                let w = (self.width >> l).max(1) as u64;
                let h = (self.height >> l).max(1) as u64;
                total = total.checked_add(
                    ((w + 3) / 4).checked_mul((h + 3) / 4)?.checked_mul(block)?,
                )?;
            }
        } else if let Some(bpp) = self.uncompressed_bytes_per_pixel() {
            for l in 0..levels {
                let w = (self.width >> l).max(1) as u64;
                let h = (self.height >> l).max(1) as u64;
                total = total.checked_add(w.checked_mul(h)?.checked_mul(bpp)?)?;
            }
        } else {
            return None;
        }
        Some(total)
    }
}

/// Decoded level-0 image as row-major RGBA8.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecodedImage {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

fn expand565(c: u16) -> [u8; 3] {
    let r = ((c >> 11) & 31) as u8;
    let g = ((c >> 5) & 31) as u8;
    let b = (c & 31) as u8;
    [(r << 3) | (r >> 2), (g << 3) | (g >> 2), (b << 3) | (b >> 2)]
}

/// `(a*num + b*(den-num)) / den` per channel, truncating division
/// (the common integer BC interpolation; pinned by tests).
fn mix(a: [u8; 3], b: [u8; 3], num: u32, den: u32) -> [u8; 3] {
    let mut out = [0u8; 3];
    for i in 0..3 {
        out[i] = ((a[i] as u32 * num + b[i] as u32 * (den - num)) / den) as u8;
    }
    out
}

/// Decode one 4x4 DXT block (BC1/BC2/BC3) to row-major RGBA pixels.
pub fn decode_block(four_cc: &[u8; 4], block: &[u8]) -> Result<[[u8; 4]; 16], DdsError> {
    let unsupported = || DdsError::UnsupportedFourCc(*four_cc);
    let need = |n: usize| -> Result<(), DdsError> {
        if block.len() < n { Err(DdsError::Truncated) } else { Ok(()) }
    };
    let color_block = |off: usize| -> ([[u8; 3]; 4], u16, u16) {
        let c0 = u16::from_le_bytes([block[off], block[off + 1]]);
        let c1 = u16::from_le_bytes([block[off + 2], block[off + 3]]);
        let (a, b) = (expand565(c0), expand565(c1));
        let cols = if four_cc == b"DXT1" && c0 <= c1 {
            [a, b, mix(a, b, 1, 2), [0, 0, 0]]
        } else {
            [a, b, mix(a, b, 2, 3), mix(a, b, 1, 3)]
        };
        (cols, c0, c1)
    };
    let mut out = [[0u8; 4]; 16];
    if four_cc == b"DXT1" {
        need(8)?;
        let (cols, c0, c1) = color_block(0);
        let bits = u32::from_le_bytes([block[4], block[5], block[6], block[7]]) as u64;
        for i in 0..16 {
            let idx = ((bits >> (2 * i)) & 3) as usize;
            let alpha = if c0 <= c1 && idx == 3 { 0 } else { 255 };
            out[i] = [cols[idx][0], cols[idx][1], cols[idx][2], alpha];
        }
    } else if four_cc == b"DXT3" {
        need(16)?;
        let (cols, _, _) = color_block(8);
        let bits = u32::from_le_bytes([block[12], block[13], block[14], block[15]]) as u64;
        for i in 0..16 {
            let idx = ((bits >> (2 * i)) & 3) as usize;
            let nib = (block[i / 2] >> (4 * (i % 2))) & 0xF;
            let alpha = (nib << 4) | nib;
            out[i] = [cols[idx][0], cols[idx][1], cols[idx][2], alpha];
        }
    } else if four_cc == b"DXT5" {
        need(16)?;
        let (cols, _, _) = color_block(8);
        let a0 = block[0] as u32;
        let a1 = block[1] as u32;
        let alphas: [u8; 8] = if a0 > a1 {
            [
                a0 as u8,
                ((6 * a0 + a1) / 7) as u8,
                ((5 * a0 + 2 * a1) / 7) as u8,
                ((4 * a0 + 3 * a1) / 7) as u8,
                ((3 * a0 + 4 * a1) / 7) as u8,
                ((2 * a0 + 5 * a1) / 7) as u8,
                ((a0 + 6 * a1) / 7) as u8,
                a1 as u8,
            ]
        } else {
            [
                a0 as u8,
                ((4 * a0 + a1) / 5) as u8,
                ((3 * a0 + 2 * a1) / 5) as u8,
                ((2 * a0 + 3 * a1) / 5) as u8,
                ((a0 + 4 * a1) / 5) as u8,
                a1 as u8,
                0,
                255,
            ]
        };
        let mut stream: u64 = 0;
        for i in 0..6 {
            stream |= (block[2 + i] as u64) << (8 * i);
        }
        let bits = u32::from_le_bytes([block[12], block[13], block[14], block[15]]) as u64;
        for i in 0..16 {
            let idx = ((bits >> (2 * i)) & 3) as usize;
            let aidx = ((stream >> (3 * i)) & 7) as usize;
            out[i] = [cols[idx][0], cols[idx][1], cols[idx][2], alphas[aidx]];
        }
    } else {
        return Err(unsupported());
    }
    Ok(out)
}

/// Decode level 0 of a DXT1/DXT3/DXT5 or uncompressed DDS
/// file to RGBA8 (row-major, cropped to header dimensions).
/// Trailing bytes beyond level 0 (mip chain, Crytek trailers)
/// are ignored.
pub fn decode_dxt(bytes: &[u8]) -> Result<DecodedImage, DdsError> {
    decode_level(bytes, 0)
}

/// Dimensions of mip `level`: each axis halved (shift) per level,
/// minimum 1. `None` when the level does not exist (level count
/// is `mip_maps`, or 1 when `mip_maps == 0`, capped at the
/// longest possible chain for the dimensions).
pub fn level_dimensions(header: &DdsHeader, level: u32) -> Option<(u32, u32)> {
    if level >= header.level_count() {
        return None;
    }
    Some(((header.width >> level).max(1), (header.height >> level).max(1)))
}

/// Byte offset of mip `level`'s data within the file (128-byte
/// header, plus the 20-byte DX10 extension when present, plus the
/// standard sizes of preceding levels: compressed block sizes for
/// DXT, w*h*bytes_per_pixel for uncompressed). `pitch_or_linear_size`
/// is intentionally not used: the extracted Crytek files store 0 or
/// a level-linear size there (gradb.dds: 3072 for a 32x32x24bpp
/// level), not a padded row pitch, and the chain is tightly packed.
pub fn level_byte_offset(header: &DdsHeader, level: u32) -> Option<usize> {
    level_dimensions(header, level)?;
    let mut offset: u64 = 128 + if header.dx10.is_some() { 20 } else { 0 };
    if let Some(block) = header.block_bytes() {
        for l in 0..level {
            let (w, h) = level_dimensions(header, l)?;
            let w = w as u64;
            let h = h as u64;
            offset = offset.checked_add(
                ((w + 3) / 4).checked_mul((h + 3) / 4)?.checked_mul(block)?,
            )?;
        }
    } else if let Some(bpp) = header.uncompressed_bytes_per_pixel() {
        for l in 0..level {
            let (w, h) = level_dimensions(header, l)?;
            offset = offset.checked_add((w as u64).checked_mul(h as u64)?.checked_mul(bpp)?)?;
        }
    } else {
        return None;
    }
    usize::try_from(offset).ok()
}

/// Validate one channel mask: must be a contiguous run of bits
/// within `rgb_bit_count`. Returns `(shift, max)` for scaling,
/// or `None` for a zero mask.
fn uncompressed_channel(mask: u32, rgb_bit_count: u32) -> Result<Option<(u32, u64)>, DdsError> {
    if mask == 0 {
        return Ok(None);
    }
    if rgb_bit_count < 32 && mask >> rgb_bit_count != 0 {
        return Err(DdsError::InvalidMask(mask));
    }
    let shift = mask.trailing_zeros();
    let bits = mask.count_ones();
    let contiguous = (mask >> shift) == if bits == 32 { u32::MAX } else { (1u32 << bits) - 1 };
    if !contiguous {
        return Err(DdsError::InvalidMask(mask));
    }
    let max = if bits == 32 { u32::MAX as u64 } else { (1u64 << bits) - 1 };
    Ok(Some((shift, max)))
}

fn scale_channel(pixel: u32, params: Option<(u32, u64)>, is_alpha: bool) -> u8 {
    match params {
        None => if is_alpha { 255 } else { 0 },
        Some((shift, max)) => {
            let v = ((pixel >> shift) as u64) & max;
            ((v * 255 + max / 2) / max) as u8
        }
    }
}

/// Decode mip `level` of an uncompressed surface by generic
/// mask extraction. Stored channel values are output faithfully
/// (scaled to 8 bits); a present alpha mask whose bytes are all
/// zero therefore yields alpha 0 — remapping is the
/// presentation layer's job, not the decoder's.
fn decode_uncompressed_level(
    bytes: &[u8],
    header: &DdsHeader,
    level: u32,
    bytes_per_pixel: u64,
    bit_count: u32,
    masks: [u32; 4],
) -> Result<DecodedImage, DdsError> {
    let (width, height) =
        level_dimensions(header, level).ok_or(DdsError::InvalidLevel(level))?;
    let bpp = usize::try_from(bytes_per_pixel)
        .map_err(|_| DdsError::UnsupportedBitCount(bit_count))?;
    let mut params = [None; 4];
    for (i, mask) in masks.iter().enumerate() {
        params[i] = uncompressed_channel(*mask, bit_count)?;
    }
    let start = level_byte_offset(header, level).ok_or(DdsError::InvalidLevel(level))?;
    let pixels = (width as usize)
        .checked_mul(height as usize)
        .ok_or(DdsError::Truncated)?;
    let needed = pixels.checked_mul(bpp).ok_or(DdsError::Truncated)?;
    let end = start.checked_add(needed).ok_or(DdsError::Truncated)?;
    let data = bytes.get(start..end).ok_or(DdsError::Truncated)?;
    let mut rgba = vec![0u8; pixels.checked_mul(4).ok_or(DdsError::Truncated)?];
    for i in 0..pixels {
        let chunk = &data[i * bpp..(i + 1) * bpp];
        let mut pixel: u32 = 0;
        for (j, b) in chunk.iter().enumerate() {
            pixel |= (*b as u32) << (8 * j);
        }
        for ch in 0..4 {
            rgba[i * 4 + ch] = scale_channel(pixel, params[ch], ch == 3);
        }
    }
    Ok(DecodedImage { width, height, rgba })
}

/// Decode mip `level` of a block-compressed surface to RGBA8,
/// cropping edge blocks to the level dimensions.
fn decode_block_level(
    bytes: &[u8],
    header: &DdsHeader,
    level: u32,
    four_cc: &[u8; 4],
    block_bytes: usize,
) -> Result<DecodedImage, DdsError> {
    let (width, height) =
        level_dimensions(header, level).ok_or(DdsError::InvalidLevel(level))?;
    let start = level_byte_offset(header, level).ok_or(DdsError::InvalidLevel(level))?;
    let blocks_x = width.div_ceil(4) as usize;
    let blocks_y = height.div_ceil(4) as usize;
    let needed = blocks_x
        .checked_mul(blocks_y)
        .and_then(|n| n.checked_mul(block_bytes))
        .ok_or(DdsError::Truncated)?;
    let end = start.checked_add(needed).ok_or(DdsError::Truncated)?;
    let data = bytes.get(start..end).ok_or(DdsError::Truncated)?;
    let pixel_count = (width as usize)
        .checked_mul(height as usize)
        .ok_or(DdsError::Truncated)?;
    let mut rgba = vec![0u8; pixel_count.checked_mul(4).ok_or(DdsError::Truncated)?];
    for by in 0..blocks_y {
        for bx in 0..blocks_x {
            let off = (by * blocks_x + bx) * block_bytes;
            let pixels = decode_block(four_cc, &data[off..off + block_bytes])?;
            for y in 0..4u32 {
                for x in 0..4u32 {
                    let (px, py) = (bx as u32 * 4 + x, by as u32 * 4 + y);
                    if px < width && py < height {
                        let o = (py as usize * width as usize + px as usize) * 4;
                        rgba[o..o + 4].copy_from_slice(&pixels[(y * 4 + x) as usize]);
                    }
                }
            }
        }
    }
    Ok(DecodedImage { width, height, rgba })
}

/// Decode mip `level` of a DXT1/DXT3/DXT5 or uncompressed
/// (8/16/24/32-bit, mask-described) DDS file to RGBA8, including
/// `DX10` headers whose DXGI format maps onto those decoders.
/// Levels are laid out at their standard offsets; trailing bytes
/// after the full chain (e.g. Crytek trailers in the extracted
/// files) are ignored. Unsupported DXGI formats are reported as
/// `UnsupportedDxgiFormat`.
pub fn decode_level(bytes: &[u8], level: u32) -> Result<DecodedImage, DdsError> {
    let header = parse_dds(bytes)?;
    match header.decode_layout()? {
        SurfaceLayout::Uncompressed { bytes_per_pixel, bit_count, masks } => {
            decode_uncompressed_level(bytes, &header, level, bytes_per_pixel, bit_count, masks)
        }
        SurfaceLayout::Block { four_cc, block_bytes } => {
            decode_block_level(bytes, &header, level, &four_cc, block_bytes as usize)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn synthetic(width: u32, height: u32, mips: u32, fourcc: &[u8; 4]) -> Vec<u8> {
        let mut b = vec![0u8; 128];
        b[0..4].copy_from_slice(b"DDS ");
        b[4..8].copy_from_slice(&124u32.to_le_bytes());
        b[8..12].copy_from_slice(&0x00081007u32.to_le_bytes());
        b[12..16].copy_from_slice(&height.to_le_bytes());
        b[16..20].copy_from_slice(&width.to_le_bytes());
        b[20..24].copy_from_slice(&0u32.to_le_bytes());
        b[24..28].copy_from_slice(&0u32.to_le_bytes());
        b[28..32].copy_from_slice(&mips.to_le_bytes());
        b[76..80].copy_from_slice(&32u32.to_le_bytes());
        b[80..84].copy_from_slice(&4u32.to_le_bytes());
        b[84..88].copy_from_slice(fourcc);
        b[108..112].copy_from_slice(&0x1000u32.to_le_bytes());
        b
    }

    fn synthetic_uncompressed(
        width: u32,
        height: u32,
        mips: u32,
        bit_count: u32,
        masks: [u32; 4],
    ) -> Vec<u8> {
        let mut b = synthetic(width, height, mips, &[0, 0, 0, 0]);
        b[88..92].copy_from_slice(&bit_count.to_le_bytes());
        for (i, m) in masks.iter().enumerate() {
            b[92 + i * 4..96 + i * 4].copy_from_slice(&m.to_le_bytes());
        }
        b
    }

    /// 128-byte header with a `DX10` fourCC followed by the 20-byte
    /// DX10 extension (miscFlag and miscFlags2 default to 0).
    fn synthetic_dx10(
        width: u32,
        height: u32,
        mips: u32,
        dxgi_format: u32,
        resource_dimension: u32,
        array_size: u32,
    ) -> Vec<u8> {
        let mut b = synthetic(width, height, mips, b"DX10");
        b.extend_from_slice(&dxgi_format.to_le_bytes());
        b.extend_from_slice(&resource_dimension.to_le_bytes());
        b.extend_from_slice(&0u32.to_le_bytes()); // miscFlag
        b.extend_from_slice(&array_size.to_le_bytes());
        b.extend_from_slice(&0u32.to_le_bytes()); // miscFlags2
        b
    }

    #[test]
    fn synthetic_header_and_chain_lengths() {
        let h = parse_dds(&synthetic(64, 64, 3, b"DXT1")).unwrap();
        assert_eq!((h.width, h.height, h.mip_maps), (64, 64, 3));
        assert_eq!(h.four_cc_name(), "DXT1");
        // Levels: 64x64 -> 16*16*8=2048; 32x32 -> 512; 16x16 -> 128.
        assert_eq!(h.expected_data_len(), Some(2048 + 512 + 128));
        let h5 = parse_dds(&synthetic(16, 16, 1, b"DXT5")).unwrap();
        assert_eq!(h5.expected_data_len(), Some(4 * 4 * 16));
        // 0 mips means a single level.
        let h0 = parse_dds(&synthetic(8, 8, 0, b"DXT1")).unwrap();
        assert_eq!(h0.expected_data_len(), Some(2 * 2 * 8));
        // Uncompressed: no fourCC. The synthetic helper leaves
        // rgb_bit_count == 0, so (by design) there is no chain
        // length; uncompressed headers with a supported bit
        // count do report one (see uncompressed tests below).
        let hu = parse_dds(&synthetic(4, 4, 1, &[0, 0, 0, 0])).unwrap();
        assert_eq!(hu.four_cc, None);
        assert_eq!(hu.four_cc_name(), "UNCOMPRESSED");
        assert_eq!(hu.rgb_bit_count, 0);
        assert_eq!(hu.masks, [0; 4]);
        assert_eq!(hu.expected_data_len(), None);
    }

    #[test]
    fn error_cases_do_not_panic() {
        assert_eq!(parse_dds(&[]), Err(DdsError::Truncated));
        assert_eq!(parse_dds(&[0u8; 127]), Err(DdsError::Truncated));
        let mut bad = synthetic(4, 4, 1, b"DXT1");
        bad[0] = b'X';
        assert_eq!(parse_dds(&bad), Err(DdsError::BadMagic));
        let mut bad = synthetic(4, 4, 1, b"DXT1");
        bad[4..8].copy_from_slice(&100u32.to_le_bytes());
        assert_eq!(parse_dds(&bad), Err(DdsError::BadHeaderSize(100)));
        let bad = synthetic(0, 4, 1, b"DXT1");
        assert_eq!(parse_dds(&bad), Err(DdsError::ZeroDimension));
    }

    fn real_path(rel: &str) -> std::path::PathBuf {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..").join(rel)
    }

    #[test]
    fn real_armada_header_matches_oracle() {
        let path = real_path("extracted/game/Game/Levels/Multiplayer/IA/Armada/Armada.dds");
        let Ok(bytes) = std::fs::read(&path) else {
            eprintln!("skipping real-file differential: {} absent", path.display());
            return;
        };
        let h = parse_dds(&bytes).unwrap();
        assert_eq!((h.width, h.height), (2048, 2048));
        assert_eq!(h.mip_maps, 12);
        assert_eq!(h.four_cc_name(), "DXT1");
        // Observed: these files store 0 here (not the DXT1 linear size).
        assert_eq!(h.pitch_or_linear_size, 0);
        // Standard chain length (Python-computed); the file carries
        // 32 trailing bytes beyond header+chain (recorded unresolved).
        assert_eq!(h.expected_data_len(), Some(2796216));
        let core = real_path("extracted/game/Game/Levels/core/core.dds");
        if let Ok(bytes) = std::fs::read(&core) {
            let h = parse_dds(&bytes).unwrap();
            assert_eq!((h.width, h.height, h.mip_maps), (4, 4, 3));
            assert_eq!(h.expected_data_len(), Some(24));
        }
    }

    fn fnv1a32(data: &[u8]) -> u32 {
        let mut h: u32 = 2166136261;
        for b in data {
            h ^= *b as u32;
            h = h.wrapping_mul(16777619);
        }
        h
    }

    #[test]
    fn dxt1_block_colors_and_alpha_rule() {
        // c0 = pure red (0xF800), c1 = pure blue (0x001F); indices row0 = 0,1,2,3.
        let mut block = Vec::new();
        block.extend_from_slice(&0xF800u16.to_le_bytes());
        block.extend_from_slice(&0x001Fu16.to_le_bytes());
        let mut bits: u32 = 0;
        for i in 0..16 {
            bits |= ((i % 4) as u32) << (2 * i);
        }
        block.extend_from_slice(&bits.to_le_bytes());
        let px = decode_block(b"DXT1", &block).unwrap();
        assert_eq!(px[0], [255, 0, 0, 255]);
        assert_eq!(px[1], [0, 0, 255, 255]);
        assert_eq!(px[2], [170, 0, 85, 255]); // (2a+b)/3
        assert_eq!(px[3], [85, 0, 170, 255]); // (a+2b)/3
        assert_eq!(px[4], px[0]);
        // c0 <= c1: index 3 becomes transparent black, index 2 the midpoint.
        let mut block2 = Vec::new();
        block2.extend_from_slice(&0x001Fu16.to_le_bytes());
        block2.extend_from_slice(&0xF800u16.to_le_bytes());
        block2.extend_from_slice(&bits.to_le_bytes());
        let px = decode_block(b"DXT1", &block2).unwrap();
        assert_eq!(px[3], [0, 0, 0, 0]);
        assert_eq!(px[2], [127, 0, 127, 255]);
        // Truncated block errors.
        assert_eq!(decode_block(b"DXT1", &[0u8; 4]), Err(DdsError::Truncated));
        assert!(matches!(decode_block(b"ATI1", &[0u8; 8]), Err(DdsError::UnsupportedFourCc(_))));
    }

    #[test]
    fn dxt3_alpha_nibbles() {
        let mut block = vec![0u8; 16];
        // Color block at offset 8: c0=c1=black, indices 0.
        block[0] = 0xF0; // low nibble = pixel 0 (0), high = pixel 1 (F)
        block[1] = 0x28; // pixels 2,3: 8,2
        let px = decode_block(b"DXT3", &block).unwrap();
        assert_eq!(px[0][3], 0);
        assert_eq!(px[1][3], 255);
        assert_eq!(px[2][3], 0x88);
        assert_eq!(px[3][3], 0x22);
        assert_eq!(px[0], [0, 0, 0, 0]);
    }

    #[test]
    fn dxt5_alpha_interpolation() {
        // a0=255 > a1=0: table [255, 218, 182, 145, 109, 72, 36, 0] (truncating /7).
        let mut block = vec![0u8; 16];
        block[0] = 255;
        block[1] = 0;
        // Stream: pixel i index = i % 8 packed 3-bit LSB-first.
        let mut stream: u64 = 0;
        for i in 0..16 {
            stream |= ((i % 8) as u64) << (3 * i);
        }
        block[2..8].copy_from_slice(&stream.to_le_bytes()[..6]);
        let px = decode_block(b"DXT5", &block).unwrap();
        let expected = [255u8, 218, 182, 145, 109, 72, 36, 0];
        for i in 0..8 {
            assert_eq!(px[i][3], expected[i], "pixel {i}");
        }
        assert_eq!(px[8][3], 255);
        // a0 <= a1 branch: indices 6,7 = 0,255.
        let mut block2 = vec![0u8; 16];
        block2[0] = 0;
        block2[1] = 250;
        let mut s2: u64 = 0;
        s2 |= 6u64; // pixel0 idx6
        s2 |= 7u64 << 3; // pixel1 idx7
        block2[2..8].copy_from_slice(&s2.to_le_bytes()[..6]);
        let px = decode_block(b"DXT5", &block2).unwrap();
        assert_eq!(px[0][3], 0);
        assert_eq!(px[1][3], 255);
    }

    #[test]
    fn decode_dxt_truncated_and_unsupported() {
        let mut f = synthetic(8, 8, 1, b"DXT1");
        f.extend_from_slice(&[0u8; 4]); // needs 32 bytes level0
        assert_eq!(decode_dxt(&f), Err(DdsError::Truncated));
        let f = synthetic(8, 8, 1, b"ATI1");
        assert!(matches!(decode_dxt(&f), Err(DdsError::UnsupportedFourCc(_))));
        // Non-multiple-of-4 dimensions crop correctly.
        let mut f = synthetic(6, 5, 1, b"DXT1");
        f.extend_from_slice(&[0u8; 32]);
        let img = decode_dxt(&f).unwrap();
        assert_eq!((img.width, img.height), (6, 5));
        assert_eq!(img.rgba.len(), 6 * 5 * 4);
    }

    #[test]
    fn mip_levels_synthetic_offsets_and_decode() {
        // 64x64 DXT1, 3 mips. Level data: black, solid red, solid blue blocks.
        let mut f = synthetic(64, 64, 3, b"DXT1");
        let header = parse_dds(&f).unwrap();
        assert_eq!(level_dimensions(&header, 0), Some((64, 64)));
        assert_eq!(level_dimensions(&header, 1), Some((32, 32)));
        assert_eq!(level_dimensions(&header, 2), Some((16, 16)));
        assert_eq!(level_dimensions(&header, 3), None);
        assert_eq!(level_byte_offset(&header, 0), Some(128));
        assert_eq!(level_byte_offset(&header, 1), Some(128 + 2048));
        assert_eq!(level_byte_offset(&header, 2), Some(128 + 2048 + 512));
        // Level 0: 256 zero blocks (black, opaque via c0<=c1 index0).
        f.extend_from_slice(&vec![0u8; 2048]);
        // Level 1: 64 red blocks (c0=c1=0xF800, indices 0 -> endpoint red).
        let mut red = Vec::new();
        red.extend_from_slice(&0xF800u16.to_le_bytes());
        red.extend_from_slice(&0xF800u16.to_le_bytes());
        red.extend_from_slice(&0u32.to_le_bytes());
        for _ in 0..64 {
            f.extend_from_slice(&red);
        }
        // Level 2: 16 blue blocks.
        let mut blue = Vec::new();
        blue.extend_from_slice(&0x001Fu16.to_le_bytes());
        blue.extend_from_slice(&0x001Fu16.to_le_bytes());
        blue.extend_from_slice(&0u32.to_le_bytes());
        for _ in 0..16 {
            f.extend_from_slice(&blue);
        }
        let l0 = decode_level(&f, 0).unwrap();
        assert_eq!((l0.width, l0.height), (64, 64));
        assert_eq!(&l0.rgba[0..4], &[0, 0, 0, 255]);
        let l1 = decode_level(&f, 1).unwrap();
        assert_eq!((l1.width, l1.height), (32, 32));
        assert!(l1.rgba.chunks_exact(4).all(|p| p == [255, 0, 0, 255]));
        let l2 = decode_level(&f, 2).unwrap();
        assert_eq!((l2.width, l2.height), (16, 16));
        assert!(l2.rgba.chunks_exact(4).all(|p| p == [0, 0, 255, 255]));
        assert_eq!(decode_level(&f, 3), Err(DdsError::InvalidLevel(3)));
        // mip_maps == 0 means only level 0 exists.
        let mut f0 = synthetic(8, 8, 0, b"DXT1");
        f0.extend_from_slice(&vec![0u8; 32]);
        assert!(decode_level(&f0, 0).is_ok());
        assert_eq!(decode_level(&f0, 1), Err(DdsError::InvalidLevel(1)));
        // Non-power-of-two dimensions halve by shift.
        let h = parse_dds(&synthetic(100, 50, 3, b"DXT1")).unwrap();
        assert_eq!(level_dimensions(&h, 1), Some((50, 25)));
        assert_eq!(level_dimensions(&h, 2), Some((25, 12)));
    }

    #[test]
    fn real_mip_levels_match_python_oracle_checksums() {
        let core = real_path("extracted/game/Game/Levels/core/core.dds");
        if let Ok(bytes) = std::fs::read(&core) {
            let l1 = decode_level(&bytes, 1).unwrap();
            assert_eq!((l1.width, l1.height), (2, 2));
            assert_eq!(fnv1a32(&l1.rgba), 0x2ea3_7165);
            let l2 = decode_level(&bytes, 2).unwrap();
            assert_eq!((l2.width, l2.height), (1, 1));
            assert_eq!(fnv1a32(&l2.rgba), 0xdc95_4658);
            assert_eq!(decode_level(&bytes, 3), Err(DdsError::InvalidLevel(3)));
        }
        let armada = real_path("extracted/game/Game/Levels/Multiplayer/IA/Armada/Armada.dds");
        if let Ok(bytes) = std::fs::read(&armada) {
            let l1 = decode_level(&bytes, 1).unwrap();
            assert_eq!((l1.width, l1.height), (1024, 1024));
            assert_eq!(&l1.rgba[0..4], &[82, 167, 82, 255]);
            assert_eq!(fnv1a32(&l1.rgba), 0x8efa_4c1d);
            let l5 = decode_level(&bytes, 5).unwrap();
            assert_eq!((l5.width, l5.height), (64, 64));
            assert_eq!(fnv1a32(&l5.rgba), 0xfdbc_6d4c);
            let l11 = decode_level(&bytes, 11).unwrap();
            assert_eq!((l11.width, l11.height), (1, 1));
            assert_eq!(&l11.rgba[0..4], &[74, 156, 74, 255]);
            assert_eq!(fnv1a32(&l11.rgba), 0x220d_65ec);
        }
    }

    #[test]
    fn real_files_decode_match_python_oracle_checksums() {
        let core = real_path("extracted/game/Game/Levels/core/core.dds");
        if let Ok(bytes) = std::fs::read(&core) {
            let img = decode_dxt(&bytes).unwrap();
            assert_eq!((img.width, img.height), (4, 4));
            assert!(img.rgba.iter().step_by(4).all(|v| *v == 0));
            assert_eq!(fnv1a32(&img.rgba), 0x3559_8445);
        }
        let armada = real_path("extracted/game/Game/Levels/Multiplayer/IA/Armada/Armada.dds");
        if let Ok(bytes) = std::fs::read(&armada) {
            let img = decode_dxt(&bytes).unwrap();
            assert_eq!((img.width, img.height), (2048, 2048));
            assert_eq!(&img.rgba[0..4], &[74, 148, 74, 255]);
            assert_eq!(&img.rgba[img.rgba.len() - 4..], &[68, 137, 68, 255]);
            assert_eq!(fnv1a32(&img.rgba), 0x3845_a8c2);
        }
    }

    #[test]
    fn uncompressed_bgra32_levels_and_offset() {
        // BGRA byte order: R=0xff0000 G=0xff00 B=0xff A=0xff000000.
        let masks = [0x00ff_0000, 0x0000_ff00, 0x0000_00ff, 0xff00_0000];
        let mut f = synthetic_uncompressed(4, 4, 2, 32, masks);
        let header = parse_dds(&f).unwrap();
        assert_eq!(header.masks, masks);
        assert_eq!(header.rgb_bit_count, 32);
        assert_eq!(header.expected_data_len(), Some(16 * 4 + 4 * 4));
        assert_eq!(level_byte_offset(&header, 0), Some(128));
        assert_eq!(level_byte_offset(&header, 1), Some(128 + 64));
        // Level 0: BGRA bytes [B,G,R,A] per pixel.
        for i in 0..16u8 {
            f.extend_from_slice(&[i + 32, i + 16, i, 255 - i]);
        }
        // Level 1 (2x2): distinct values incl. stored alpha 0.
        let level1: [[u8; 4]; 4] = [
            [30, 20, 10, 40],
            [128, 0, 255, 255],
            [1, 2, 3, 0],
            [255, 254, 253, 252],
        ];
        for p in &level1 {
            f.extend_from_slice(p);
        }
        let img = decode_level(&f, 0).unwrap();
        assert_eq!((img.width, img.height), (4, 4));
        // Pixel 0 stored BGRA [32,16,0,255] -> RGBA [0,16,32,255].
        assert_eq!(&img.rgba[0..4], &[0, 16, 32, 255]);
        // Pixel 1 stored BGRA [33,17,1,254] -> RGBA [1,17,33,254].
        assert_eq!(&img.rgba[4..8], &[1, 17, 33, 254]);
        for i in 0..16usize {
            let base = i as u8;
            assert_eq!(
                &img.rgba[i * 4..i * 4 + 4],
                &[base, base + 16, base + 32, 255 - base],
                "level0 pixel {i}"
            );
        }
        let l1 = decode_level(&f, 1).unwrap();
        assert_eq!((l1.width, l1.height), (2, 2));
        assert_eq!(&l1.rgba[0..4], &[10, 20, 30, 40]);
        assert_eq!(&l1.rgba[4..8], &[255, 0, 128, 255]);
        // Stored alpha 0 is preserved faithfully (no invention).
        assert_eq!(&l1.rgba[8..12], &[3, 2, 1, 0]);
        assert_eq!(&l1.rgba[12..16], &[253, 254, 255, 252]);
        assert_eq!(decode_level(&f, 2), Err(DdsError::InvalidLevel(2)));
    }

    #[test]
    fn uncompressed_rgba32_channel_order_flips_vs_bgra() {
        // RGBA byte order: R=0xff G=0xff00 B=0xff0000 A=0xff000000.
        let masks = [0x0000_00ff, 0x0000_ff00, 0x00ff_0000, 0xff00_0000];
        let mut f = synthetic_uncompressed(4, 4, 1, 32, masks);
        assert_eq!(parse_dds(&f).unwrap().masks, masks);
        // Identical bytes to the BGRA test's first level-1 pixel:
        // [30,20,10,40] decodes as RGBA here vs [10,20,30,40] BGRA.
        f.extend_from_slice(&[30, 20, 10, 40]);
        f.extend_from_slice(&vec![0u8; 16 * 4 - 4]);
        let img = decode_level(&f, 0).unwrap();
        assert_eq!(&img.rgba[0..4], &[30, 20, 10, 40]);
    }

    #[test]
    fn uncompressed_24bit_bgr_alpha_defaults_opaque() {
        // BGR24: R=0xff0000 G=0xff00 B=0xff, bitcount 24, no alpha.
        let masks = [0x00ff_0000, 0x0000_ff00, 0x0000_00ff, 0];
        let mut f = synthetic_uncompressed(2, 1, 1, 24, masks);
        let header = parse_dds(&f).unwrap();
        assert_eq!(header.expected_data_len(), Some(2 * 3));
        assert_eq!(level_byte_offset(&header, 0), Some(128));
        f.extend_from_slice(&[30, 20, 10]); // B,G,R -> RGBA [10,20,30,255]
        f.extend_from_slice(&[0, 0, 255]); // -> [255,0,0,255]
        let img = decode_level(&f, 0).unwrap();
        assert_eq!((img.width, img.height), (2, 1));
        assert_eq!(&img.rgba[0..4], &[10, 20, 30, 255]);
        assert_eq!(&img.rgba[4..8], &[255, 0, 0, 255]);
    }

    #[test]
    fn uncompressed_16bit_mask_scaling() {
        // RGB565: R=0xF800 G=0x07E0 B=0x001F, no alpha.
        let masks = [0xf800, 0x07e0, 0x001f, 0];
        let mut f = synthetic_uncompressed(3, 1, 1, 16, masks);
        f.extend_from_slice(&0xf800u16.to_le_bytes()); // red -> 255
        // R=16 of 31: (16*255 + 15)/31 = 132.
        f.extend_from_slice(&0x8000u16.to_le_bytes());
        // G=32 of 63: (32*255 + 31)/63 = 130.
        f.extend_from_slice(&0x0400u16.to_le_bytes());
        let img = decode_level(&f, 0).unwrap();
        assert_eq!(&img.rgba[0..4], &[255, 0, 0, 255]);
        assert_eq!(&img.rgba[4..8], &[132, 0, 0, 255]);
        assert_eq!(&img.rgba[8..12], &[0, 130, 0, 255]);
    }

    #[test]
    fn uncompressed_truncated_and_unsupported_errors() {
        let masks = [0x00ff_0000, 0x0000_ff00, 0x0000_00ff, 0xff00_0000];
        // Truncated level data: 4x4x32bpp needs 64 bytes.
        let mut f = synthetic_uncompressed(4, 4, 1, 32, masks);
        f.extend_from_slice(&[0u8; 10]);
        assert_eq!(decode_level(&f, 0), Err(DdsError::Truncated));
        // Unsupported bit counts are typed errors, never panics.
        let f12 = synthetic_uncompressed(4, 4, 1, 12, masks);
        assert_eq!(
            decode_level(&f12, 0),
            Err(DdsError::UnsupportedBitCount(12))
        );
        assert_eq!(parse_dds(&f12).unwrap().expected_data_len(), None);
        let f0 = synthetic_uncompressed(4, 4, 1, 0, [0; 4]);
        assert_eq!(decode_level(&f0, 0), Err(DdsError::UnsupportedBitCount(0)));
        // Non-contiguous mask is rejected.
        let bad_masks = [0x00ff_00ff, 0x0000_ff00, 0x0000_00ff, 0xff00_0000];
        let mut fb = synthetic_uncompressed(4, 4, 1, 32, bad_masks);
        fb.extend_from_slice(&vec![0u8; 64]);
        assert_eq!(
            decode_level(&fb, 0),
            Err(DdsError::InvalidMask(0x00ff_00ff))
        );
    }

    #[test]
    fn real_plains_grass_green_uncompressed_matches_python_oracle() {
        let pak_path = real_path("extracted/game/Game/Textures.pak");
        let pak = match crate::pak::PakArchive::open_file(&pak_path) {
            Ok(p) => p,
            Err(e) => {
                eprintln!("skipping real-file differential: {} ({e})", pak_path.display());
                return;
            }
        };
        let bytes = match pak.extract("Textures/Terrain/plains_grass_green.dds") {
            Ok(b) => b,
            Err(e) => {
                eprintln!("skipping real-file differential: entry absent ({e})");
                return;
            }
        };
        let h = parse_dds(&bytes).unwrap();
        assert_eq!((h.width, h.height, h.mip_maps), (256, 256, 9));
        assert_eq!(h.four_cc, None);
        assert_eq!(h.rgb_bit_count, 32);
        assert_eq!(h.masks, [0x00ff_0000, 0x0000_ff00, 0x0000_00ff, 0xff00_0000]);
        assert_eq!(h.expected_data_len(), Some(349_524));
        let img = decode_level(&bytes, 0).unwrap();
        assert_eq!((img.width, img.height), (256, 256));
        // Stored BGRA [20,51,36,0]; alpha 0 preserved faithfully.
        assert_eq!(&img.rgba[0..4], &[36, 51, 20, 0]);
        // FNV-1a32 of level-0 RGBA, Python oracle (zipfile +
        // independent mask extraction): 0xbed91630.
        assert_eq!(fnv1a32(&img.rgba), 0xbed9_1630);
        let l8 = decode_level(&bytes, 8).unwrap();
        assert_eq!((l8.width, l8.height), (1, 1));
        assert_eq!(&l8.rgba[..], &[38, 53, 23, 0]);
    }

    #[test]
    fn uncompressed_multi_mip_offsets_dimensions_and_pixels() {
        // RGBA byte order so stored bytes equal decoded RGBA.
        let masks = [0x0000_00ff, 0x0000_ff00, 0x00ff_0000, 0xff00_0000];
        let mut f = synthetic_uncompressed(8, 4, 4, 32, masks);
        let header = parse_dds(&f).unwrap();
        // 8x4 + 4x2 + 2x1 + 1x1, four bytes each.
        assert_eq!(header.expected_data_len(), Some(128 + 32 + 8 + 4));
        assert_eq!(level_dimensions(&header, 0), Some((8, 4)));
        assert_eq!(level_dimensions(&header, 1), Some((4, 2)));
        assert_eq!(level_dimensions(&header, 2), Some((2, 1)));
        assert_eq!(level_dimensions(&header, 3), Some((1, 1)));
        assert_eq!(level_dimensions(&header, 4), None);
        assert_eq!(level_byte_offset(&header, 0), Some(128));
        assert_eq!(level_byte_offset(&header, 1), Some(128 + 128));
        assert_eq!(level_byte_offset(&header, 2), Some(128 + 128 + 32));
        assert_eq!(level_byte_offset(&header, 3), Some(128 + 128 + 32 + 8));
        // A nonzero pitch is parsed but does not change the tightly
        // packed chain (real Crytek files store 0 or a linear size).
        let mut pitched = f.clone();
        pitched[20..24].copy_from_slice(&3072u32.to_le_bytes());
        let hp = parse_dds(&pitched).unwrap();
        assert_eq!(hp.pitch_or_linear_size, 3072);
        assert_eq!(level_byte_offset(&hp, 3), level_byte_offset(&header, 3));
        // Distinct RGBA bytes per level: [level, pixel index, 128, 255].
        let mut expected = Vec::new();
        for level in 0..4u32 {
            let (w, h) = level_dimensions(&header, level).unwrap();
            let mut level_bytes = Vec::new();
            for i in 0..(w * h) as u8 {
                level_bytes.extend_from_slice(&[level as u8, i, 128, 255]);
            }
            f.extend_from_slice(&level_bytes);
            expected.push(level_bytes);
        }
        for level in 0..4u32 {
            let img = decode_level(&f, level).unwrap();
            let (w, h) = level_dimensions(&header, level).unwrap();
            assert_eq!((img.width, img.height), (w, h), "level {level}");
            assert_eq!(img.rgba, expected[level as usize], "level {level}");
        }
    }

    #[test]
    fn dx10_rgba8_decodes_all_mips_at_extension_offset() {
        // DXGI_FORMAT_R8G8B8A8_UNORM = 28, TEXTURE2D = 3.
        let mut f = synthetic_dx10(4, 2, 2, 28, 3, 1);
        let header = parse_dds(&f).unwrap();
        assert_eq!(header.four_cc_name(), "DX10");
        let dx = header.dx10.as_ref().unwrap();
        assert_eq!(
            (dx.dxgi_format, dx.resource_dimension, dx.array_size),
            (28, 3, 1)
        );
        assert_eq!(header.block_bytes(), None);
        assert_eq!(header.expected_data_len(), Some(32 + 8));
        // Level data starts after the 20-byte DX10 extension.
        assert_eq!(level_byte_offset(&header, 0), Some(148));
        assert_eq!(level_byte_offset(&header, 1), Some(148 + 32));
        for i in 0..8u8 {
            f.extend_from_slice(&[i, i + 10, i + 20, 255 - i]);
        }
        for i in 0..2u8 {
            f.extend_from_slice(&[200 + i, 100 + i, 50 + i, i]);
        }
        let l0 = decode_level(&f, 0).unwrap();
        assert_eq!((l0.width, l0.height), (4, 2));
        for i in 0..8u8 {
            assert_eq!(
                &l0.rgba[i as usize * 4..i as usize * 4 + 4],
                &[i, i + 10, i + 20, 255 - i]
            );
        }
        assert_eq!(decode_dxt(&f).unwrap(), l0);
        let l1 = decode_level(&f, 1).unwrap();
        assert_eq!((l1.width, l1.height), (2, 1));
        assert_eq!(&l1.rgba[0..4], &[200, 100, 50, 0]);
        assert_eq!(&l1.rgba[4..8], &[201, 101, 51, 1]);
        assert_eq!(decode_level(&f, 2), Err(DdsError::InvalidLevel(2)));
    }

    #[test]
    fn dx10_bgra8_and_bc_formats_map_to_existing_decoders() {
        // DXGI_FORMAT_B8G8R8A8_UNORM = 87: stored BGRA -> decoded RGBA.
        let mut f = synthetic_dx10(2, 1, 1, 87, 3, 1);
        f.extend_from_slice(&[30, 20, 10, 40]);
        f.extend_from_slice(&[1, 2, 3, 4]);
        let img = decode_dxt(&f).unwrap();
        assert_eq!(&img.rgba[0..4], &[10, 20, 30, 40]);
        assert_eq!(&img.rgba[4..8], &[3, 2, 1, 4]);

        // DXGI_FORMAT_BC1_UNORM = 71: one solid-red block.
        let mut f = synthetic_dx10(4, 4, 1, 71, 3, 1);
        f.extend_from_slice(&0xF800u16.to_le_bytes());
        f.extend_from_slice(&0xF800u16.to_le_bytes());
        f.extend_from_slice(&0u32.to_le_bytes());
        let h = parse_dds(&f).unwrap();
        assert_eq!(h.block_bytes(), Some(8));
        assert_eq!(h.expected_data_len(), Some(8));
        let img = decode_dxt(&f).unwrap();
        assert!(img.rgba.chunks_exact(4).all(|p| p == [255, 0, 0, 255]));

        // DXGI_FORMAT_BC3_UNORM = 77: all-zero block (black, alpha 0).
        let mut f = synthetic_dx10(4, 4, 1, 77, 3, 1);
        f.extend_from_slice(&[0u8; 16]);
        let h = parse_dds(&f).unwrap();
        assert_eq!(h.block_bytes(), Some(16));
        let img = decode_dxt(&f).unwrap();
        assert_eq!(&img.rgba[0..4], &[0, 0, 0, 0]);

        // DXGI_FORMAT_BC2_UNORM = 74 maps onto the DXT3 decoder.
        let mut f = synthetic_dx10(4, 4, 1, 74, 3, 1);
        f.extend_from_slice(&[0u8; 16]);
        assert_eq!(parse_dds(&f).unwrap().block_bytes(), Some(16));
        assert!(decode_dxt(&f).is_ok());
    }

    #[test]
    fn dx10_bc7_and_unknown_dxgi_formats_are_typed_unsupported() {
        // DXGI_FORMAT_BC7_UNORM = 98, with non-default extension fields.
        let mut f = synthetic_dx10(8, 8, 2, 98, 3, 6);
        f[136..140].copy_from_slice(&0x4u32.to_le_bytes()); // miscFlag (cube)
        f[144..148].copy_from_slice(&0x1u32.to_le_bytes()); // miscFlags2
        f.extend_from_slice(&[0u8; 16 * 4 + 4 * 4]); // payload is present but undecodable
        let h = parse_dds(&f).unwrap();
        let dx = h.dx10.as_ref().unwrap();
        assert_eq!(dx.dxgi_format, 98);
        assert_eq!(dx.resource_dimension, 3);
        assert_eq!(dx.misc_flag, 0x4);
        assert_eq!(dx.array_size, 6);
        assert_eq!(dx.misc_flags2, 0x1);
        assert_eq!(h.block_bytes(), None);
        assert_eq!(h.expected_data_len(), None);
        assert_eq!(decode_dxt(&f), Err(DdsError::UnsupportedDxgiFormat(98)));
        assert_eq!(decode_level(&f, 0), Err(DdsError::UnsupportedDxgiFormat(98)));
        assert!(DdsError::UnsupportedDxgiFormat(98).to_string().contains("98"));

        // DXGI_FORMAT_R32G32B32A32_FLOAT = 2 is not in the mapping:
        // never guess a decode for it.
        let mut f = synthetic_dx10(4, 4, 1, 2, 3, 1);
        f.extend_from_slice(&[0u8; 64]);
        assert_eq!(decode_dxt(&f), Err(DdsError::UnsupportedDxgiFormat(2)));
    }

    #[test]
    fn dx10_truncated_header_and_payload_are_typed_errors() {
        // DX10 fourCC but no extension.
        let f = synthetic(4, 4, 1, b"DX10");
        assert_eq!(parse_dds(&f), Err(DdsError::Truncated));
        assert_eq!(decode_dxt(&f), Err(DdsError::Truncated));
        // Partial extension.
        let mut f = synthetic(4, 4, 1, b"DX10");
        f.extend_from_slice(&[0u8; 10]);
        assert_eq!(parse_dds(&f), Err(DdsError::Truncated));
        // Full header, missing level 0 payload.
        let f = synthetic_dx10(4, 4, 1, 28, 3, 1);
        assert_eq!(parse_dds(&f).unwrap().dx10.unwrap().dxgi_format, 28);
        assert_eq!(decode_dxt(&f), Err(DdsError::Truncated));
        // Level 0 complete, level 1 truncated.
        let mut f = synthetic_dx10(4, 2, 2, 28, 3, 1);
        f.extend_from_slice(&[0u8; 4 * 2 * 4]);
        f.extend_from_slice(&[0u8; 3]); // level 1 needs 8 bytes
        assert!(decode_level(&f, 0).is_ok());
        assert_eq!(decode_level(&f, 1), Err(DdsError::Truncated));
    }

    #[test]
    fn garbage_and_mutated_headers_never_panic() {
        fn exercise(bytes: &[u8]) {
            if let Ok(header) = parse_dds(bytes) {
                let _ = header.expected_data_len();
                let _ = header.block_bytes();
                for level in [0, 1, 3, 7, u32::MAX] {
                    let _ = level_dimensions(&header, level);
                    let _ = level_byte_offset(&header, level);
                    let _ = decode_level(bytes, level);
                }
                let _ = decode_dxt(bytes);
            }
        }
        // Deterministic LCG so failures reproduce.
        let mut state = 0x1234_5678u32;
        let mut next = || {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            state
        };
        for len in 0..200usize {
            let buf: Vec<u8> = (0..len).map(|_| next() as u8).collect();
            exercise(&buf);
        }
        // Mutate valid headers so the parser/decoder paths (not just
        // BadMagic) are fuzzed too.
        for _ in 0..300 {
            let mut f = match next() % 4 {
                0 => synthetic(8, 4, 3, b"DXT1"),
                1 => synthetic_uncompressed(
                    8,
                    4,
                    3,
                    32,
                    [0xff, 0xff00, 0xff0000, 0xff000000],
                ),
                2 => synthetic_dx10(8, 4, 3, 28, 3, 1),
                _ => synthetic_dx10(8, 4, 3, 98, 3, 1),
            };
            f.extend_from_slice(&[0u8; 256]);
            let mutations = 1 + next() % 8;
            for _ in 0..mutations {
                let idx = next() as usize % f.len();
                f[idx] = next() as u8;
            }
            exercise(&f);
        }
    }

    #[test]
    fn real_uncompressed_mip_chains_match_python_oracle() {
        // Census of the extracted assets found zero DX10/BC7 DDS
        // files, so the real-file differential covers uncompressed
        // multi-mip surfaces instead (Python oracle: independent
        // header/mask extraction and FNV-1a32 per level).
        let cloud = real_path("extracted/game/Game/Levels/sphere/cloud_shadow.dds");
        if let Ok(bytes) = std::fs::read(&cloud) {
            let h = parse_dds(&bytes).unwrap();
            assert_eq!((h.width, h.height, h.mip_maps), (512, 512, 10));
            assert_eq!(h.four_cc, None);
            assert_eq!(h.rgb_bit_count, 32);
            assert_eq!(h.masks, [0x00ff_0000, 0x0000_ff00, 0x0000_00ff, 0xff00_0000]);
            assert_eq!(h.expected_data_len(), Some(1_398_100));
            assert_eq!(level_byte_offset(&h, 9), Some(128 + 1_398_096));
            let cases: [(u32, u32, u32, u32, [u8; 4]); 3] = [
                (0, 512, 512, 0xe4a7_de43, [255, 255, 255, 0]),
                (5, 16, 16, 0x54bc_3c54, [227, 227, 227, 0]),
                (9, 1, 1, 0x1cd8_4998, [139, 139, 139, 0]),
            ];
            for (level, w, h, fnv, first) in cases {
                let img = decode_level(&bytes, level).unwrap();
                assert_eq!((img.width, img.height), (w, h), "level {level}");
                assert_eq!(&img.rgba[0..4], &first, "level {level}");
                assert_eq!(fnv1a32(&img.rgba), fnv, "level {level}");
            }
        }
        let gradb = real_path("extracted/game/Editor/Objects/gradb.dds");
        if let Ok(bytes) = std::fs::read(&gradb) {
            let h = parse_dds(&bytes).unwrap();
            assert_eq!((h.width, h.height, h.mip_maps), (32, 32, 6));
            assert_eq!(h.four_cc, None);
            assert_eq!(h.rgb_bit_count, 24);
            assert_eq!(h.masks, [0x00ff_0000, 0x0000_ff00, 0x0000_00ff, 0]);
            // Exact chain, no trailer: 128 + 3 * 1365.
            assert_eq!(bytes.len(), 4223);
            assert_eq!(h.expected_data_len(), Some(4095));
            assert_eq!(level_byte_offset(&h, 5), Some(4220));
            let cases: [(u32, u32, u32, u32, [u8; 4]); 3] = [
                (0, 32, 32, 0x3de7_3797, [0, 0, 255, 255]),
                (3, 4, 4, 0x2123_37df, [43, 43, 255, 255]),
                (5, 1, 1, 0x7f97_b105, [113, 113, 255, 255]),
            ];
            for (level, w, h, fnv, first) in cases {
                let img = decode_level(&bytes, level).unwrap();
                assert_eq!((img.width, img.height), (w, h), "level {level}");
                assert_eq!(&img.rgba[0..4], &first, "level {level}");
                assert_eq!(fnv1a32(&img.rgba), fnv, "level {level}");
            }
        }
    }
}
