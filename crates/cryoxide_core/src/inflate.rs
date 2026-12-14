//! DEFLATE (RFC 1951) decompression for ZIP entries.
//!
//! Dependency-free inflater supporting stored, fixed-Huffman, and
//! dynamic-Huffman blocks, written from the format spec (canonical
//! Huffman decoding). Differential fixtures in the tests were
//! produced by Python's `zlib` (raw stream) as an independent
//! oracle. Invalid streams are typed errors, never panics.

use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InflateError {
    Truncated,
    ReservedBlockType,
    BadStoredLength,
    Oversubscribed,
    InvalidCode,
    InvalidDistance,
    InvalidSymbol,
}

impl fmt::Display for InflateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Truncated => write!(f, "truncated deflate stream"),
            Self::ReservedBlockType => write!(f, "reserved deflate block type"),
            Self::BadStoredLength => write!(f, "stored block LEN/NLEN mismatch"),
            Self::Oversubscribed => write!(f, "oversubscribed Huffman code"),
            Self::InvalidCode => write!(f, "invalid Huffman code"),
            Self::InvalidDistance => write!(f, "invalid back-reference distance"),
            Self::InvalidSymbol => write!(f, "invalid literal/length symbol"),
        }
    }
}

impl std::error::Error for InflateError {}

struct BitReader<'a> {
    data: &'a [u8],
    pos: usize, // byte position
    bit: u32,   // bit position within current byte (0..8)
}

impl<'a> BitReader<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self { data, pos: 0, bit: 0 }
    }

    fn read_bit(&mut self) -> Result<u32, InflateError> {
        self.read_bits(1)
    }

    fn read_bits(&mut self, n: u32) -> Result<u32, InflateError> {
        let mut value: u32 = 0;
        for i in 0..n {
            let byte = *self.data.get(self.pos).ok_or(InflateError::Truncated)?;
            let bit = (byte >> self.bit) & 1;
            value |= (bit as u32) << i;
            self.bit += 1;
            if self.bit == 8 {
                self.bit = 0;
                self.pos += 1;
            }
        }
        Ok(value)
    }

    fn align_byte(&mut self) {
        if self.bit != 0 {
            self.bit = 0;
            self.pos += 1;
        }
    }

    fn read_aligned_bytes(&mut self, out: &mut Vec<u8>, n: usize) -> Result<(), InflateError> {
        self.align_byte();
        let end = self.pos.checked_add(n).ok_or(InflateError::Truncated)?;
        let slice = self.data.get(self.pos..end).ok_or(InflateError::Truncated)?;
        out.extend_from_slice(slice);
        self.pos = end;
        Ok(())
    }
}

/// Canonical Huffman decoder (counts + symbols sorted by code).
struct Huffman {
    counts: [u16; 16],
    symbols: Vec<u16>,
}

impl Huffman {
    fn build(lengths: &[u8]) -> Result<Self, InflateError> {
        let mut counts = [0u16; 16];
        for &len in lengths {
            if len > 15 {
                return Err(InflateError::InvalidCode);
            }
            counts[len as usize] += 1;
        }
        counts[0] = 0;
        // Check for over-subscription.
        let mut left: i32 = 1;
        for len in 1..16 {
            left <<= 1;
            left -= counts[len] as i32;
            if left < 0 {
                return Err(InflateError::Oversubscribed);
            }
        }
        // Place symbols in canonical order.
        let mut offs = [0u16; 16];
        for len in 1..15 {
            offs[len + 1] = offs[len] + counts[len];
        }
        let total: usize = counts.iter().map(|c| *c as usize).sum();
        let mut symbols = vec![0u16; total];
        let mut next = offs;
        for (sym, &len) in lengths.iter().enumerate() {
            if len != 0 {
                symbols[next[len as usize] as usize] = sym as u16;
                next[len as usize] += 1;
            }
        }
        Ok(Self { counts, symbols })
    }

    fn decode(&self, reader: &mut BitReader) -> Result<u16, InflateError> {
        let mut code: i32 = 0;
        let mut first: i32 = 0;
        let mut index: i32 = 0;
        for len in 1..16 {
            code |= reader.read_bit()? as i32;
            let count = self.counts[len] as i32;
            if code - first < count {
                return Ok(self.symbols[(index + (code - first)) as usize]);
            }
            index += count;
            first = (first + count) << 1;
            code <<= 1;
        }
        Err(InflateError::InvalidCode)
    }
}

const LEN_BASE: [u32; 29] = [
    3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131,
    163, 195, 227, 258,
];
const LEN_EXTRA: [u32; 29] = [
    0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0,
];
const DIST_BASE: [u32; 30] = [
    1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537,
    2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577,
];
const DIST_EXTRA: [u32; 30] = [
    0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13,
    13,
];
const CLEN_ORDER: [usize; 19] = [16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15];

fn inflate_block(
    reader: &mut BitReader,
    out: &mut Vec<u8>,
    litlen: &Huffman,
    dist: &Huffman,
) -> Result<(), InflateError> {
    loop {
        let sym = litlen.decode(reader)?;
        if sym < 256 {
            out.push(sym as u8);
        } else if sym == 256 {
            return Ok(());
        } else {
            let idx = (sym - 257) as usize;
            if idx >= LEN_BASE.len() {
                return Err(InflateError::InvalidSymbol);
            }
            let length = LEN_BASE[idx] + reader.read_bits(LEN_EXTRA[idx])?;
            let dsym = dist.decode(reader)?;
            if dsym as usize >= DIST_BASE.len() {
                return Err(InflateError::InvalidDistance);
            }
            let distance =
                DIST_BASE[dsym as usize] + reader.read_bits(DIST_EXTRA[dsym as usize])?;
            let distance = distance as usize;
            if distance == 0 || distance > out.len() {
                return Err(InflateError::InvalidDistance);
            }
            let start = out.len() - distance;
            for i in 0..length as usize {
                let b = out[start + i];
                out.push(b);
            }
        }
    }
}

fn fixed_tables() -> Result<(Huffman, Huffman), InflateError> {
    let mut litlen_lengths = [0u8; 288];
    for (i, l) in litlen_lengths.iter_mut().enumerate() {
        *l = match i {
            0..=143 => 8,
            144..=255 => 9,
            256..=279 => 7,
            _ => 8,
        };
    }
    let dist_lengths = [5u8; 32];
    Ok((Huffman::build(&litlen_lengths)?, Huffman::build(&dist_lengths)?))
}

fn dynamic_tables(reader: &mut BitReader) -> Result<(Huffman, Huffman), InflateError> {
    let hlit = reader.read_bits(5)? as usize + 257;
    let hdist = reader.read_bits(5)? as usize + 1;
    let hclen = reader.read_bits(4)? as usize + 4;
    if hlit > 288 || hdist > 32 {
        return Err(InflateError::InvalidSymbol);
    }
    let mut clen_lengths = [0u8; 19];
    for i in 0..hclen {
        clen_lengths[CLEN_ORDER[i]] = reader.read_bits(3)? as u8;
    }
    let clen = Huffman::build(&clen_lengths)?;
    let total = hlit + hdist;
    let mut lengths = vec![0u8; total];
    let mut i = 0;
    while i < total {
        let sym = clen.decode(reader)?;
        match sym {
            0..=15 => {
                lengths[i] = sym as u8;
                i += 1;
            }
            16 => {
                if i == 0 {
                    return Err(InflateError::InvalidCode);
                }
                let prev = lengths[i - 1];
                let repeat = 3 + reader.read_bits(2)? as usize;
                if i + repeat > total {
                    return Err(InflateError::InvalidCode);
                }
                lengths[i..i + repeat].fill(prev);
                i += repeat;
            }
            17 => {
                let repeat = 3 + reader.read_bits(3)? as usize;
                if i + repeat > total {
                    return Err(InflateError::InvalidCode);
                }
                i += repeat;
            }
            18 => {
                let repeat = 11 + reader.read_bits(7)? as usize;
                if i + repeat > total {
                    return Err(InflateError::InvalidCode);
                }
                i += repeat;
            }
            _ => return Err(InflateError::InvalidCode),
        }
    }
    Ok((
        Huffman::build(&lengths[..hlit])?,
        Huffman::build(&lengths[hlit..])?,
    ))
}

/// Decompress a raw DEFLATE stream (no zlib wrapper/header).
pub fn inflate(data: &[u8]) -> Result<Vec<u8>, InflateError> {
    let mut reader = BitReader::new(data);
    let mut out: Vec<u8> = Vec::new();
    loop {
        let final_block = reader.read_bit()?;
        let block_type = reader.read_bits(2)?;
        match block_type {
            0 => {
                reader.align_byte();
                let len_bytes = reader
                    .data
                    .get(reader.pos..reader.pos + 4)
                    .ok_or(InflateError::Truncated)?;
                let len = u16::from_le_bytes([len_bytes[0], len_bytes[1]]) as usize;
                let nlen = u16::from_le_bytes([len_bytes[2], len_bytes[3]]);
                if (len as u16) != !nlen {
                    return Err(InflateError::BadStoredLength);
                }
                reader.pos += 4;
                reader.read_aligned_bytes(&mut out, len)?;
            }
            1 => {
                let (litlen, dist) = fixed_tables()?;
                inflate_block(&mut reader, &mut out, &litlen, &dist)?;
            }
            2 => {
                let (litlen, dist) = dynamic_tables(&mut reader)?;
                inflate_block(&mut reader, &mut out, &litlen, &dist)?;
            }
            _ => return Err(InflateError::ReservedBlockType),
        }
        if final_block == 1 {
            return Ok(out);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(s: &str) -> Vec<u8> {
        (0..s.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
            .collect()
    }

    #[test]
    fn stored_block_decodes() {
        // BFINAL=1, BTYPE=00 -> byte 0x01, then LEN/NLEN + payload.
        let mut data = vec![0x01u8];
        data.extend_from_slice(&5u16.to_le_bytes());
        data.extend_from_slice(&(!5u16).to_le_bytes());
        data.extend_from_slice(b"abcde");
        assert_eq!(inflate(&data).unwrap(), b"abcde");
        // Bad complement.
        let bad = vec![0x01u8, 5, 0, 0, 0, b'a', b'b', b'c', b'd', b'e'];
        assert_eq!(inflate(&bad), Err(InflateError::BadStoredLength));
    }

    #[test]
    fn fixed_huffman_oracle_stream() {
        // Python zlib raw (level 9): "hello hello hello world world world!" x3.
        let data = hex("cb48cdc9c957c84022cbf38b72529049c50c2aa90100");
        let expected: Vec<u8> = b"hello hello hello world world world!".repeat(3);
        assert_eq!(inflate(&data).unwrap(), expected);
    }

    #[test]
    fn dynamic_huffman_oracle_stream() {
        // Python zlib raw (level 9) of bytes 0..256 repeated 4x (1024 bytes).
        let data = hex(
            "6360646266616563e7e0e4e2e6e1e5e3171014121611151397909492969195935750545256515553d7d0d4d2d6d1d5d33730343236313533b7b0b4b2b6b1b5b37770747276717573f7f0f4f2f6f1f5f30f080c0a0e090d0b8f888c8a8e898d8b4f484c4a4e494d4bcfc8cccacec9cdcb2f282c2a2e292d2bafa8acaaaea9adab6f686c6a6e696d6befe8eceaeee9edeb9f3071d2e42953a74d9f3173d6ec3973e7cd5fb070d1e2254b972d5fb172d5ea356bd7addfb071d3e62d5bb76ddfb173d7ee3d7bf7ed3f70f0d0e123478f1d3f71f2d4e93367cf9dbf70f1d2e52b57af5dbf71f3d6ed3b77efdd7ff0f0d1e3274f9f3d7ff1f2d5eb376fdfbdfff0f1d3e72f5fbf7dfff1f3d7ef3f7ffffd6718f5ffa8ff47b0ff01",
        );
        let expected: Vec<u8> = (0..4).flat_map(|_| 0..=255u8).collect();
        assert_eq!(inflate(&data).unwrap(), expected);
    }

    #[test]
    fn dynamic_text_oracle_stream() {
        let data = hex(
            "0bc94855282ccd4cce56482aca2fcf5348cbaf50c82acd2d2856c82f4b2d5228014ae72456552aa4e4a7eb29848c2a1e553caa98da8a01",
        );
        let expected: Vec<u8> = b"The quick brown fox jumps over the lazy dog. ".repeat(20);
        assert_eq!(inflate(&data).unwrap(), expected);
    }

    #[test]
    fn error_cases_do_not_panic() {
        assert_eq!(inflate(&[]), Err(InflateError::Truncated));
        // BTYPE=3 (reserved): bits LSB-first 1,1,1 -> 0x07.
        assert_eq!(inflate(&[0x07]), Err(InflateError::ReservedBlockType));
        // Truncated fixed stream.
        let data = hex("cb48cdc9c957c84022cbf38b72529049c50c2aa90100");
        assert!(inflate(&data[..4]).is_err());
    }
}
