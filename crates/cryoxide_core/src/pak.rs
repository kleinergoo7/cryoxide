//! `.pak` archive reader (ZIP container).
//!
//! The extracted game's `.pak` files are standard ZIP archives
//! (verified with Python `zipfile`): entries are stored (method 0)
//! or raw-deflate (method 8). This reader parses the central
//! directory (including ZIP64 end-of-directory records and
//! per-entry ZIP64 extra fields), extracts entries via the local
//! headers, inflates with the dependency-free `inflate` module,
//! and verifies the stored CRC-32. Encrypted entries are typed
//! unsupported errors (documented in `COMPATIBILITY.md`).

use crate::hash::crc32;
use crate::inflate::{inflate, InflateError};
use std::collections::HashMap;
use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PakEntry {
    pub name: String,
    pub method: u16,
    pub flags: u16,
    pub crc32: u32,
    pub compressed_size: u64,
    pub uncompressed_size: u64,
    pub local_offset: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PakError {
    Truncated,
    BadSignature(&'static str),
    UnsupportedZip64,
    UnsupportedMethod(u16),
    Encrypted,
    NotFound(String),
    CrcMismatch { expected: u32, actual: u32 },
    SizeMismatch { expected: usize, actual: usize },
    Inflate(InflateError),
    Io(String),
}

impl fmt::Display for PakError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Truncated => write!(f, "truncated pak archive"),
            Self::BadSignature(what) => write!(f, "bad signature: {what}"),
            Self::UnsupportedZip64 => write!(f, "ZIP64 archives are unsupported"),
            Self::UnsupportedMethod(m) => write!(f, "unsupported compression method {m}"),
            Self::Encrypted => write!(f, "encrypted entries are unsupported"),
            Self::NotFound(name) => write!(f, "entry {name:?} not found"),
            Self::CrcMismatch { expected, actual } => {
                write!(f, "crc32 mismatch (stored {expected:#010x}, computed {actual:#010x})")
            }
            Self::SizeMismatch { expected, actual } => {
                write!(f, "uncompressed size mismatch (expected {expected}, got {actual})")
            }
            Self::Inflate(e) => write!(f, "inflate failed: {e}"),
            Self::Io(m) => write!(f, "archive io error: {m}"),
        }
    }
}

impl std::error::Error for PakError {}

impl From<InflateError> for PakError {
    fn from(e: InflateError) -> Self {
        Self::Inflate(e)
    }
}

fn u16le(b: &[u8], off: usize) -> Result<u16, PakError> {
    let s = b.get(off..off + 2).ok_or(PakError::Truncated)?;
    Ok(u16::from_le_bytes([s[0], s[1]]))
}

fn u32le(b: &[u8], off: usize) -> Result<u32, PakError> {
    let s = b.get(off..off + 4).ok_or(PakError::Truncated)?;
    Ok(u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

fn u64le(b: &[u8], off: usize) -> Result<u64, PakError> {
    let s = b.get(off..off + 8).ok_or(PakError::Truncated)?;
    Ok(u64::from_le_bytes([s[0], s[1], s[2], s[3], s[4], s[5], s[6], s[7]]))
}

/// Extract the payload of the ZIP64 extra field (id 0x0001).
fn parse_zip64_extra(extra: &[u8]) -> Option<&[u8]> {
    let mut pos = 0usize;
    while pos + 4 <= extra.len() {
        let id = u16::from_le_bytes([extra[pos], extra[pos + 1]]);
        let size = u16::from_le_bytes([extra[pos + 2], extra[pos + 3]]) as usize;
        let start = pos + 4;
        let end = start.checked_add(size)?;
        if end > extra.len() {
            return None;
        }
        if id == 0x0001 {
            return Some(&extra[start..end]);
        }
        pos = end;
    }
    None
}

/// Archive backing store: fully in memory, or file-backed with
/// seek reads (only the tail + central directory are read at
/// open; entry data is read on demand).
pub enum PakSource {
    Memory(Vec<u8>),
    File(std::path::PathBuf),
}

fn read_range_at(source: &PakSource, start: u64, len: u64) -> Result<Vec<u8>, PakError> {
    let len_usize = usize::try_from(len).map_err(|_| PakError::Truncated)?;
    match source {
        PakSource::Memory(bytes) => {
            let s = usize::try_from(start).map_err(|_| PakError::Truncated)?;
            let e = s.checked_add(len_usize).ok_or(PakError::Truncated)?;
            bytes.get(s..e).map(|slice| slice.to_vec()).ok_or(PakError::Truncated)
        }
        PakSource::File(path) => {
            use std::io::{Read, Seek, SeekFrom};
            let mut f = std::fs::File::open(path).map_err(|e| PakError::Io(e.to_string()))?;
            f.seek(SeekFrom::Start(start)).map_err(|e| PakError::Io(e.to_string()))?;
            let mut buf = vec![0u8; len_usize];
            f.read_exact(&mut buf).map_err(|_| PakError::Truncated)?;
            Ok(buf)
        }
    }
}

fn parse_entries(
    source: &PakSource,
    file_len: u64,
) -> Result<Vec<PakEntry>, PakError> {
    // Tail window holding the EOCD (comment can be up to 64 KiB).
    let tail_len = file_len.min(22 + 65536);
    let tail_start = file_len - tail_len;
    let tail = read_range_at(source, tail_start, tail_len)?;
    let mut eocd_rel: Option<usize> = None;
    let mut i = tail.len().saturating_sub(22);
    loop {
        if tail.get(i..i + 4) == Some(b"PK\x05\x06") {
            eocd_rel = Some(i);
            break;
        }
        if i == 0 {
            break;
        }
        i -= 1;
    }
    let eocd_rel = eocd_rel.ok_or(PakError::BadSignature("end of central directory"))?;
    let eocd_abs = tail_start + eocd_rel as u64;
    let total16 = u16le(&tail, eocd_rel + 10)?;
    let cd_size32 = u32le(&tail, eocd_rel + 12)?;
    let cd_offset32 = u32le(&tail, eocd_rel + 16)?;
    let (total, cd_offset): (u64, u64) =
        if total16 == 0xFFFF || cd_size32 == 0xFFFF_FFFF || cd_offset32 == 0xFFFF_FFFF {
            let loc = eocd_abs.checked_sub(20).ok_or(PakError::UnsupportedZip64)?;
            let locator = read_range_at(source, loc, 20)?;
            if locator.get(0..4) != Some(b"PK\x06\x07") {
                return Err(PakError::UnsupportedZip64);
            }
            let rec = u64le(&locator, 8)?;
            let record = read_range_at(source, rec, 56)?;
            if record.get(0..4) != Some(b"PK\x06\x06") {
                return Err(PakError::UnsupportedZip64);
            }
            (u64le(&record, 32)?, u64le(&record, 48)?)
        } else {
            (total16 as u64, cd_offset32 as u64)
        };
    if total > 1_000_000 {
        return Err(PakError::UnsupportedZip64);
    }
    let mut entries = Vec::with_capacity(total as usize);
    let mut pos = cd_offset;
    for _ in 0..total {
        let hdr = read_range_at(source, pos, 46)?;
        if hdr.get(0..4) != Some(b"PK\x01\x02") {
            return Err(PakError::BadSignature("central directory"));
        }
        let flags = u16le(&hdr, 8)?;
        let method = u16le(&hdr, 10)?;
        let crc = u32le(&hdr, 16)?;
        let mut compressed_size = u32le(&hdr, 20)? as u64;
        let mut uncompressed_size = u32le(&hdr, 24)? as u64;
        let name_len = u16le(&hdr, 28)? as usize;
        let extra_len = u16le(&hdr, 30)? as usize;
        let comment_len = u16le(&hdr, 32)? as usize;
        let disk_start = u16le(&hdr, 34)?;
        let mut local_offset = u32le(&hdr, 42)? as u64;
        let rest = read_range_at(
            source,
            pos + 46,
            (name_len + extra_len + comment_len) as u64,
        )?;
        let name = String::from_utf8_lossy(&rest[..name_len]).into_owned();
        let extra = &rest[name_len..name_len + extra_len];
        if uncompressed_size == 0xFFFF_FFFF
            || compressed_size == 0xFFFF_FFFF
            || local_offset == 0xFFFF_FFFF
            || disk_start == 0xFFFF
        {
            let z64 = parse_zip64_extra(extra).ok_or(PakError::UnsupportedZip64)?;
            let mut cur = z64;
            let take = |cur: &mut &[u8]| -> Result<u64, PakError> {
                let v = u64le(cur, 0).map_err(|_| PakError::UnsupportedZip64)?;
                *cur = &cur[8..];
                Ok(v)
            };
            if uncompressed_size == 0xFFFF_FFFF {
                uncompressed_size = take(&mut cur)?;
            }
            if compressed_size == 0xFFFF_FFFF {
                compressed_size = take(&mut cur)?;
            }
            if local_offset == 0xFFFF_FFFF {
                local_offset = take(&mut cur)?;
            }
        }
        entries.push(PakEntry {
            name,
            method,
            flags,
            crc32: crc,
            compressed_size,
            uncompressed_size,
            local_offset,
        });
        pos += 46 + (name_len + extra_len + comment_len) as u64;
    }
    Ok(entries)
}

pub struct PakArchive {
    source: PakSource,
    entries: Vec<PakEntry>,
    /// Normalized entry name -> index into `entries`.
    ///
    /// Built once when the archive is opened so lookups are O(1)
    /// instead of rescanning the central directory. `entries` itself
    /// keeps the central-directory order.
    index: HashMap<String, usize>,
}

impl PakArchive {
    fn from_entries(source: PakSource, entries: Vec<PakEntry>) -> Self {
        let index = Self::build_index(&entries);
        Self { source, entries, index }
    }

    fn build_index(entries: &[PakEntry]) -> HashMap<String, usize> {
        let mut index = HashMap::with_capacity(entries.len());
        for (i, entry) in entries.iter().enumerate() {
            // Duplicate names (including names that only collide after
            // backslash normalization): the original linear search
            // returned the FIRST central-directory match, so keep the
            // earliest index and ignore later duplicates.
            index.entry(Self::normalize(&entry.name)).or_insert(i);
        }
        index
    }

    /// Open an archive from in-memory bytes.
    pub fn open(bytes: Vec<u8>) -> Result<Self, PakError> {
        let file_len = bytes.len() as u64;
        let source = PakSource::Memory(bytes);
        let entries = parse_entries(&source, file_len)?;
        Ok(Self::from_entries(source, entries))
    }

    /// Open an archive file without loading it whole: only the
    /// tail window and central directory are read up front;
    /// entry data is seek-read on extraction.
    pub fn open_file(path: impl AsRef<std::path::Path>) -> Result<Self, PakError> {
        let path = path.as_ref().to_path_buf();
        let file_len = std::fs::metadata(&path)
            .map_err(|e| PakError::Io(e.to_string()))?
            .len();
        let source = PakSource::File(path);
        let entries = parse_entries(&source, file_len)?;
        Ok(Self::from_entries(source, entries))
    }

    pub fn entries(&self) -> &[PakEntry] {
        &self.entries
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    fn normalize(name: &str) -> String {
        name.replace('\\', "/")
    }

    fn find_index(&self, want: &str) -> Option<usize> {
        if let Some(&i) = self.index.get(want) {
            return Some(i);
        }
        // Defensive fallback: if the index is empty but entries exist
        // (e.g. an archive assembled without one), do the original
        // linear scan instead of silently reporting "not found".
        if self.index.is_empty() && !self.entries.is_empty() {
            return self.entries.iter().position(|e| Self::normalize(&e.name) == want);
        }
        None
    }

    pub fn find(&self, name: &str) -> Option<&PakEntry> {
        let want = Self::normalize(name);
        self.find_index(&want).map(|i| &self.entries[i])
    }

    pub fn extract(&self, name: &str) -> Result<Vec<u8>, PakError> {
        let entry = self.find(name).ok_or_else(|| PakError::NotFound(name.to_string()))?;
        self.extract_entry(entry)
    }

    pub fn extract_entry(&self, entry: &PakEntry) -> Result<Vec<u8>, PakError> {
        if entry.flags & 0x1 != 0 {
            return Err(PakError::Encrypted);
        }
        let hdr = read_range_at(&self.source, entry.local_offset, 30)?;
        if hdr.get(0..4) != Some(b"PK\x03\x04") {
            return Err(PakError::BadSignature("local file header"));
        }
        let name_len = u16le(&hdr, 26)? as u64;
        let extra_len = u16le(&hdr, 28)? as u64;
        let data_start = entry
            .local_offset
            .checked_add(30 + name_len + extra_len)
            .ok_or(PakError::Truncated)?;
        let compressed = read_range_at(&self.source, data_start, entry.compressed_size)?;
        let data = match entry.method {
            0 => compressed,
            8 => inflate(&compressed)?,
            other => return Err(PakError::UnsupportedMethod(other)),
        };
        if data.len() as u64 != entry.uncompressed_size {
            return Err(PakError::SizeMismatch {
                expected: usize::try_from(entry.uncompressed_size).unwrap_or(usize::MAX),
                actual: data.len(),
            });
        }
        let actual_crc = crc32(&data);
        if actual_crc != entry.crc32 {
            return Err(PakError::CrcMismatch { expected: entry.crc32, actual: actual_crc });
        }
        Ok(data)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Build a minimal ZIP from `(name, method, compressed, plain)` rows.
    /// The central directory is emitted in the given order.
    fn build_zip(entries: &[(&str, u16, &[u8], &[u8])]) -> Vec<u8> {
        let mut local = Vec::new();
        let mut central = Vec::new();
        for (name, method, compressed, plain) in entries {
            let local_offset = local.len() as u32;
            let crc = crc32(plain);
            local.extend_from_slice(b"PK\x03\x04");
            local.extend_from_slice(&20u16.to_le_bytes()); // version
            local.extend_from_slice(&0u16.to_le_bytes()); // flags
            local.extend_from_slice(&method.to_le_bytes());
            local.extend_from_slice(&0u16.to_le_bytes()); // time
            local.extend_from_slice(&0u16.to_le_bytes()); // date
            local.extend_from_slice(&crc.to_le_bytes());
            local.extend_from_slice(&(compressed.len() as u32).to_le_bytes());
            local.extend_from_slice(&(plain.len() as u32).to_le_bytes());
            local.extend_from_slice(&(name.len() as u16).to_le_bytes());
            local.extend_from_slice(&0u16.to_le_bytes()); // extra
            local.extend_from_slice(name.as_bytes());
            local.extend_from_slice(compressed);

            central.extend_from_slice(b"PK\x01\x02");
            central.extend_from_slice(&20u16.to_le_bytes());
            central.extend_from_slice(&20u16.to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes()); // flags
            central.extend_from_slice(&method.to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&crc.to_le_bytes());
            central.extend_from_slice(&(compressed.len() as u32).to_le_bytes());
            central.extend_from_slice(&(plain.len() as u32).to_le_bytes());
            central.extend_from_slice(&(name.len() as u16).to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes()); // extra
            central.extend_from_slice(&0u16.to_le_bytes()); // comment
            central.extend_from_slice(&0u16.to_le_bytes()); // disk
            central.extend_from_slice(&0u16.to_le_bytes()); // int attrs
            central.extend_from_slice(&0u32.to_le_bytes()); // ext attrs
            central.extend_from_slice(&local_offset.to_le_bytes());
            central.extend_from_slice(name.as_bytes());
        }
        let cd_offset = local.len() as u32;
        let mut out = local;
        out.extend_from_slice(&central);
        out.extend_from_slice(b"PK\x05\x06");
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
        out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
        out.extend_from_slice(&(central.len() as u32).to_le_bytes());
        out.extend_from_slice(&cd_offset.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out
    }

    /// Build a minimal ZIP with stored + deflate entries.
    /// `deflate_raw` is a Python-zlib raw stream for `deflate_plain`.
    fn synthetic_zip() -> Vec<u8> {
        let stored_plain = b"stored hello";
        let deflate_plain: Vec<u8> = b"hello hello hello world world world!".repeat(3);
        // Raw deflate bytes produced by Python zlib (level 9) for deflate_plain.
        let deflate_raw: Vec<u8> = hex_bytes("cb48cdc9c957c84022cbf38b72529049c50c2aa90100");
        assert_eq!(deflate_plain.len(), 108);
        build_zip(&[
            ("dir/stored.txt", 0, &stored_plain[..], &stored_plain[..]),
            ("dir/deflated.txt", 8, deflate_raw.as_slice(), deflate_plain.as_slice()),
        ])
    }

    fn hex_bytes(s: &str) -> Vec<u8> {
        (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect()
    }

    #[test]
    fn synthetic_stored_and_deflate_entries() {
        let pak = PakArchive::open(synthetic_zip()).unwrap();
        assert_eq!(pak.len(), 2);
        assert_eq!(pak.extract("dir/stored.txt").unwrap(), b"stored hello");
        assert_eq!(
            pak.extract("dir/deflated.txt").unwrap(),
            b"hello hello hello world world world!".repeat(3)
        );
        // Backslash path normalisation.
        assert!(pak.find("dir\\stored.txt").is_some());
        assert!(pak.find("missing.txt").is_none());
        assert_eq!(pak.extract("nope"), Err(PakError::NotFound("nope".to_string())));
        // Unknown names keep the ORIGINAL query (not the normalized form).
        assert_eq!(
            pak.extract("missing\\thing"),
            Err(PakError::NotFound("missing\\thing".to_string()))
        );
    }

    #[test]
    fn index_resolves_every_entry_name() {
        let pak = PakArchive::open(synthetic_zip()).unwrap();
        for entry in pak.entries() {
            let found = pak.find(&entry.name).expect("entry name must resolve");
            assert_eq!(found.name, entry.name);
            assert_eq!(found.local_offset, entry.local_offset);
            // Normalization is applied to lookups, not to stored names.
            let backslashed = entry.name.replace('/', "\\");
            assert_eq!(pak.find(&backslashed).unwrap().local_offset, entry.local_offset);
        }
    }

    #[test]
    fn duplicate_names_resolve_to_first_central_directory_entry() {
        let zip = build_zip(&[
            ("dup.txt", 0, b"first", b"first"),
            ("other.txt", 0, b"other", b"other"),
            ("dup.txt", 0, b"second", b"second"),
            ("nested/dup.txt", 0, b"slash", b"slash"),
            ("nested\\dup.txt", 0, b"backslash", b"backslash"),
        ]);
        let pak = PakArchive::open(zip.clone()).unwrap();
        assert_eq!(pak.len(), 5);
        // entries() keeps central-directory order (duplicates included).
        let names: Vec<&str> = pak.entries().iter().map(|e| e.name.as_str()).collect();
        assert_eq!(
            names,
            ["dup.txt", "other.txt", "dup.txt", "nested/dup.txt", "nested\\dup.txt"]
        );
        // The old linear search returned the FIRST match in
        // central-directory order; the index preserves that for exact
        // duplicates ...
        assert_eq!(pak.find("dup.txt").unwrap().local_offset, pak.entries()[0].local_offset);
        assert_eq!(pak.extract("dup.txt").unwrap(), b"first");
        // ... and for names that collide only after backslash normalization.
        assert_eq!(
            pak.find("nested\\dup.txt").unwrap().local_offset,
            pak.entries()[3].local_offset
        );
        assert_eq!(pak.find("nested/dup.txt").unwrap().local_offset, pak.entries()[3].local_offset);
        assert_eq!(pak.extract("nested/dup.txt").unwrap(), b"slash");
        assert_eq!(pak.extract("nested\\dup.txt").unwrap(), b"slash");

        // File-backed (streaming) mode builds the same index.
        let path = std::env::temp_dir()
            .join(format!("cryoxide-pak-dup-test-{}.zip", std::process::id()));
        std::fs::write(&path, zip).unwrap();
        let file_pak = PakArchive::open_file(&path).unwrap();
        assert_eq!(file_pak.extract("dup.txt").unwrap(), b"first");
        assert_eq!(file_pak.extract("nested/dup.txt").unwrap(), b"slash");
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn empty_index_falls_back_to_linear_scan() {
        // Defensive path: an archive whose index was not populated must
        // still resolve names instead of reporting "not found".
        let pak = PakArchive::open(synthetic_zip()).unwrap();
        let PakArchive { source, entries, .. } = pak;
        let pak = PakArchive { source, entries, index: std::collections::HashMap::new() };
        assert_eq!(pak.extract("dir/stored.txt").unwrap(), b"stored hello");
        assert!(pak.find("dir\\deflated.txt").is_some());
        assert!(pak.find("missing.txt").is_none());
        assert_eq!(pak.extract("nope"), Err(PakError::NotFound("nope".to_string())));
    }

    #[test]
    fn crc_mismatch_and_truncation_are_errors() {
        let mut bytes = synthetic_zip();
        // Corrupt the stored entry's central CRC (last central record area):
        // find the stored.txt central header and flip its crc byte.
        let pos = bytes.windows(4).position(|w| w == b"PK\x01\x02").unwrap();
        bytes[pos + 16] ^= 0xFF;
        let pak = PakArchive::open(bytes).unwrap();
        assert!(matches!(pak.extract("dir/stored.txt"), Err(PakError::CrcMismatch { .. })));
        // No EOCD.
        assert!(matches!(PakArchive::open(vec![1, 2, 3]), Err(PakError::BadSignature(_))));
        // Truncated central directory.
        let mut t = synthetic_zip();
        t.truncate(t.len() - 30);
        assert!(PakArchive::open(t).is_err());
    }

    #[test]
    fn zip64_extra_fields_and_eocd64_record() {
        // Real Python-zipfile ZIP64 sample (force_zip64 extra fields).
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../analysis/fixtures/zip64-sample.zip");
        let bytes = std::fs::read(&path).expect("zip64 fixture must exist (generated by Python zipfile)");
        let pak = PakArchive::open(bytes).unwrap();
        assert_eq!(pak.len(), 3);
        let hello = pak.find("hello64.txt").unwrap();
        assert_eq!(hello.uncompressed_size, 360);
        assert_eq!(hello.crc32, 0x3b93a614);
        assert_eq!(pak.extract("hello64.txt").unwrap(), b"hello zip64 world ".repeat(20));
        let stored = pak.extract("stored64.bin").unwrap();
        assert_eq!(stored, (0..=255u8).collect::<Vec<_>>());
        assert_eq!(pak.extract("plain.txt").unwrap(), b"plain entry");

        // Crafted ZIP64 EOCD: classic EOCD sentinels + locator + record
        // over the synthetic archive's central directory.
        let zip = synthetic_zip();
        // Locate classic EOCD and rewrite its counts/sizes to sentinels.
        let eocd_pos = zip.windows(4).rposition(|w| w == b"PK\x05\x06").unwrap();
        let cd_offset = u32::from_le_bytes(zip[eocd_pos + 16..eocd_pos + 20].try_into().unwrap());
        let cd_size = u32::from_le_bytes(zip[eocd_pos + 12..eocd_pos + 16].try_into().unwrap());
        let total = u16::from_le_bytes(zip[eocd_pos + 10..eocd_pos + 12].try_into().unwrap());
        let record_pos = eocd_pos; // zip64 record starts where classic EOCD was
        let mut z64 = Vec::new();
        z64.extend_from_slice(b"PK\x06\x06");
        z64.extend_from_slice(&44u64.to_le_bytes()); // record size after this field
        z64.extend_from_slice(&45u16.to_le_bytes());
        z64.extend_from_slice(&45u16.to_le_bytes());
        z64.extend_from_slice(&0u32.to_le_bytes());
        z64.extend_from_slice(&0u32.to_le_bytes());
        z64.extend_from_slice(&(total as u64).to_le_bytes());
        z64.extend_from_slice(&(total as u64).to_le_bytes());
        z64.extend_from_slice(&(cd_size as u64).to_le_bytes());
        z64.extend_from_slice(&(cd_offset as u64).to_le_bytes());
        assert_eq!(z64.len(), 56);
        let mut out = zip[..eocd_pos].to_vec();
        out.extend_from_slice(&z64);
        out.extend_from_slice(b"PK\x06\x07");
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&(record_pos as u64).to_le_bytes());
        out.extend_from_slice(&1u32.to_le_bytes());
        out.extend_from_slice(b"PK\x05\x06");
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0xFFFFu16.to_le_bytes());
        out.extend_from_slice(&0xFFFFu16.to_le_bytes());
        out.extend_from_slice(&0xFFFF_FFFFu32.to_le_bytes());
        out.extend_from_slice(&0xFFFF_FFFFu32.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        let pak = PakArchive::open(out).unwrap();
        assert_eq!(pak.len(), 2);
        assert_eq!(pak.extract("dir/stored.txt").unwrap(), b"stored hello");
        assert_eq!(
            pak.extract("dir/deflated.txt").unwrap(),
            b"hello hello hello world world world!".repeat(3)
        );
    }

    #[test]
    fn file_backed_streaming_matches_memory() {
        // Synthetic archive via a temp file (always runs).
        let dir = std::env::temp_dir();
        let path = dir.join(format!("cryoxide-pak-test-{}.zip", std::process::id()));
        std::fs::write(&path, synthetic_zip()).unwrap();
        let pak = PakArchive::open_file(&path).unwrap();
        assert_eq!(pak.len(), 2);
        assert_eq!(pak.extract("dir/stored.txt").unwrap(), b"stored hello");
        assert_eq!(
            pak.extract("dir/deflated.txt").unwrap(),
            b"hello hello hello world world world!".repeat(3)
        );
        let _ = std::fs::remove_file(&path);
        // Missing file is an Io error, not a panic.
        assert!(matches!(
            PakArchive::open_file(dir.join("cryoxide-no-such-pak-xyz.zip")),
            Err(PakError::Io(_))
        ));

        // Real archive: file-backed extraction byte-equals memory-backed.
        let real = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../extracted/game/Game/GameData.pak");
        if let Ok(bytes) = std::fs::read(&real) {
            let mem = PakArchive::open(bytes).unwrap();
            let file = PakArchive::open_file(&real).unwrap();
            assert_eq!(file.len(), mem.len());
            assert_eq!(file.len(), 5139);
            for name in ["Entities/AdvancedDoor.ent", "Libs/Readability/Sound/Kyong.xml"] {
                assert_eq!(file.extract(name).unwrap(), mem.extract(name).unwrap(), "{name}");
            }
        } else {
            eprintln!("skipping streaming differential: {} absent", real.display());
        }
    }

    #[test]
    fn real_gamedata_pak_matches_zipfile_oracle() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../extracted/game/Game/GameData.pak");
        let Ok(bytes) = std::fs::read(&path) else {
            eprintln!("skipping real-file differential: {} absent", path.display());
            return;
        };
        let pak = PakArchive::open(bytes).unwrap();
        // Python zipfile oracle: 5139 entries.
        assert_eq!(pak.len(), 5139);
        let door = pak.find("Entities/AdvancedDoor.ent").expect("AdvancedDoor entry");
        assert_eq!(door.method, 8);
        assert_eq!(door.uncompressed_size, 85);
        assert_eq!(door.crc32, 0x20e7186c);
        let data = pak.extract("Entities/AdvancedDoor.ent").unwrap();
        assert!(data.starts_with(b"<Entity"));
        assert!(String::from_utf8_lossy(&data).contains("AdvancedDoor.lua"));
        // Large dynamic-Huffman entry (191751 bytes, crc oracle-pinned).
        let big = pak.find("Libs/Readability/Sound/Kyong.xml").expect("Kyong entry");
        assert_eq!(big.uncompressed_size, 191751);
        assert_eq!(big.crc32, 0xe41abca5);
        let data = pak.extract("Libs/Readability/Sound/Kyong.xml").unwrap();
        assert_eq!(data.len(), 191751);
    }

    #[test]
    fn real_gamedata_index_matches_linear_scan_and_extract() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../extracted/game/Game/GameData.pak");
        let Ok(bytes) = std::fs::read(&path) else {
            eprintln!("skipping real-file index differential: {} absent", path.display());
            return;
        };
        let pak = PakArchive::open(bytes).unwrap();
        // Independent first-occurrence map, exactly what the old linear
        // search would return for each normalized name.
        let mut first: std::collections::BTreeMap<String, usize> =
            std::collections::BTreeMap::new();
        for (i, entry) in pak.entries().iter().enumerate() {
            first.entry(entry.name.replace('\\', "/")).or_insert(i);
        }
        let mut extracted = 0usize;
        for (i, entry) in pak.entries().iter().enumerate() {
            let expected = first[&entry.name.replace('\\', "/")];
            let found = pak.find(&entry.name).expect("every entry name must resolve");
            assert_eq!(found.local_offset, pak.entries()[expected].local_offset, "{}", entry.name);
            // extract-by-name goes through the index; extract_entry does
            // not. Compare bytes for a bounded sample of small entries.
            if i == expected && entry.uncompressed_size <= 4096 {
                assert_eq!(
                    pak.extract(&entry.name).unwrap(),
                    pak.extract_entry(entry).unwrap(),
                    "{}",
                    entry.name
                );
                extracted += 1;
            }
        }
        assert!(extracted > 0, "expected at least one small entry to compare");
        eprintln!("index differential: compared {extracted} extract-by-name results");
    }
}
