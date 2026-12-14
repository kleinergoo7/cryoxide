//! Small deterministic checksums/hashes (not cryptographic).
//!
//! - CRC-32 (IEEE, reflected) for snapshot/recording integrity.
//!   Known check value: `crc32(b"123456789") == 0xCBF43926`
//!   (independently derived, see `VERIFICATION.md`).
//! - FNV-1a 64 for state fingerprinting in tests/tools.

const CRC_TABLE: [u32; 256] = build_crc_table();

const fn build_crc_table() -> [u32; 256] {
    let mut table = [0u32; 256];
    let mut i = 0;
    while i < 256 {
        let mut c = i as u32;
        let mut k = 0;
        while k < 8 {
            c = if c & 1 != 0 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
            k += 1;
        }
        table[i] = c;
        i += 1;
    }
    table
}

pub fn crc32(data: &[u8]) -> u32 {
    crc32_update(0, data)
}

/// Incremental CRC-32: pass the previous return value to continue.
pub fn crc32_update(mut crc: u32, data: &[u8]) -> u32 {
    crc = !crc;
    for &b in data {
        crc = CRC_TABLE[((crc ^ b as u32) & 0xFF) as usize] ^ (crc >> 8);
    }
    !crc
}

/// FNV-1a 64-bit hash.
pub fn fnv1a64(data: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in data {
        hash ^= b as u64;
        hash = hash.wrapping_mul(0x0000_0100_0000_01B3);
    }
    hash
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crc32_known_check_value() {
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
        assert_eq!(crc32(b""), 0);
    }

    #[test]
    fn crc32_incremental_matches_one_shot() {
        let mut crc = crc32_update(0, b"1234");
        crc = crc32_update(crc, b"56789");
        assert_eq!(crc, crc32(b"123456789"));
    }

    #[test]
    fn fnv1a64_empty_and_deterministic() {
        assert_eq!(fnv1a64(b""), 0xcbf2_9ce4_8422_2325);
        assert_eq!(fnv1a64(b"crysis"), fnv1a64(b"crysis"));
        assert_ne!(fnv1a64(b"crysis"), fnv1a64(b"cry sis"));
    }
}
