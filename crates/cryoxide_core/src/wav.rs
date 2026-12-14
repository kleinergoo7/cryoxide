//! RIFF/WAVE audio loader (legacy asset compatibility).
//!
//! Parses PCM WAV files (8/16/24-bit, mono or multi-channel with
//! mono mixdown) from the authorized local game assets and from
//! our own `assets/ui_click.wav`. Little-endian RIFF only;
//! float/compressed formats are typed errors, never panics.
//! Differential reference: Python's `wave` module readings of the
//! extracted `Editor/Sounds/reverb_preview.wav` (44100 Hz mono
//! 16-bit, 290342 frames) are pinned in the tests below.

use std::fmt;

#[derive(Debug, Clone, PartialEq)]
pub struct WavData {
    pub sample_rate: u32,
    pub channels: u16,
    pub bits_per_sample: u16,
    /// Per-frame mono-mixdown samples in [-1, 1].
    pub samples: Vec<f32>,
}

impl WavData {
    pub fn frames(&self) -> usize {
        self.samples.len()
    }

    pub fn duration_secs(&self) -> f64 {
        if self.sample_rate == 0 {
            0.0
        } else {
            self.samples.len() as f64 / self.sample_rate as f64
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WavError {
    Truncated,
    BadMagic,
    MissingFmt,
    MissingData,
    UnsupportedFormat(u16),
    UnsupportedBits(u16),
    InvalidLayout(String),
}

impl fmt::Display for WavError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Truncated => write!(f, "truncated WAV data"),
            Self::BadMagic => write!(f, "missing RIFF/WAVE magic"),
            Self::MissingFmt => write!(f, "missing fmt chunk"),
            Self::MissingData => write!(f, "missing data chunk"),
            Self::UnsupportedFormat(c) => write!(f, "unsupported WAV format code {c}"),
            Self::UnsupportedBits(b) => write!(f, "unsupported bits per sample {b}"),
            Self::InvalidLayout(m) => write!(f, "invalid WAV layout: {m}"),
        }
    }
}

impl std::error::Error for WavError {}

fn u16le(b: &[u8], off: usize) -> Result<u16, WavError> {
    let s = b.get(off..off + 2).ok_or(WavError::Truncated)?;
    Ok(u16::from_le_bytes([s[0], s[1]]))
}

fn u32le(b: &[u8], off: usize) -> Result<u32, WavError> {
    let s = b.get(off..off + 4).ok_or(WavError::Truncated)?;
    Ok(u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

struct Fmt {
    channels: u16,
    sample_rate: u32,
    bits: u16,
}

pub fn parse_wav(bytes: &[u8]) -> Result<WavData, WavError> {
    if bytes.len() < 12 {
        return Err(WavError::Truncated);
    }
    if &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return Err(WavError::BadMagic);
    }
    let mut fmt: Option<Fmt> = None;
    let mut data: Option<&[u8]> = None;
    let mut offset = 12usize;
    while offset + 8 <= bytes.len() {
        let id = &bytes[offset..offset + 4];
        let size = u32le(bytes, offset + 4)? as usize;
        let body_start = offset + 8;
        let body_end = body_start.checked_add(size).ok_or(WavError::Truncated)?;
        if body_end > bytes.len() {
            return Err(WavError::Truncated);
        }
        let body = &bytes[body_start..body_end];
        if id == b"fmt " {
            if size < 16 {
                return Err(WavError::InvalidLayout("fmt chunk too small".to_string()));
            }
            let format = u16le(body, 0)?;
            let channels = u16le(body, 2)?;
            let sample_rate = u32le(body, 4)?;
            let bits = u16le(body, 14)?;
            // WAVE_FORMAT_EXTENSIBLE: first GUID word is the real format.
            let format = if format == 0xFFFE {
                if size < 40 {
                    return Err(WavError::InvalidLayout("extensible fmt too small".to_string()));
                }
                u16le(body, 24)?
            } else {
                format
            };
            if format != 1 {
                return Err(WavError::UnsupportedFormat(format));
            }
            if !(matches!(bits, 8 | 16 | 24)) {
                return Err(WavError::UnsupportedBits(bits));
            }
            if channels == 0 || sample_rate == 0 {
                return Err(WavError::InvalidLayout("zero channels/sample rate".to_string()));
            }
            fmt = Some(Fmt { channels, sample_rate, bits });
        } else if id == b"data" {
            data = Some(body);
        }
        // Chunks are word-aligned: odd sizes carry one pad byte.
        offset = body_end + (size % 2);
    }
    let fmt = fmt.ok_or(WavError::MissingFmt)?;
    let data = data.ok_or(WavError::MissingData)?;

    let bytes_per_sample = (fmt.bits / 8) as usize;
    let frame_size = bytes_per_sample * fmt.channels as usize;
    if frame_size == 0 {
        return Err(WavError::InvalidLayout("zero frame size".to_string()));
    }
    let frames = data.len() / frame_size;
    let mut samples = Vec::with_capacity(frames);
    for f in 0..frames {
        let frame = &data[f * frame_size..(f + 1) * frame_size];
        let mut sum = 0.0f32;
        for c in 0..fmt.channels as usize {
            let chunk = &frame[c * bytes_per_sample..(c + 1) * bytes_per_sample];
            let v = match fmt.bits {
                8 => (chunk[0] as f32 - 128.0) / 128.0,
                16 => i16::from_le_bytes([chunk[0], chunk[1]]) as f32 / 32768.0,
                24 => {
                    let raw = chunk[0] as i32 | (chunk[1] as i32) << 8 | (chunk[2] as i32) << 16;
                    let signed = if raw & 0x800000 != 0 { raw - 0x1000000 } else { raw };
                    signed as f32 / 8388608.0
                }
                _ => unreachable!(),
            };
            sum += v;
        }
        samples.push(sum / fmt.channels as f32);
    }
    Ok(WavData {
        sample_rate: fmt.sample_rate,
        channels: fmt.channels,
        bits_per_sample: fmt.bits,
        samples,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chunk(id: &[u8; 4], body: &[u8]) -> Vec<u8> {
        let mut v = Vec::new();
        v.extend_from_slice(id);
        v.extend_from_slice(&(body.len() as u32).to_le_bytes());
        v.extend_from_slice(body);
        if body.len() % 2 == 1 {
            v.push(0);
        }
        v
    }

    fn fmt_chunk(format: u16, channels: u16, rate: u32, bits: u16) -> Vec<u8> {
        let block = channels * (bits / 8);
        let mut b = Vec::new();
        b.extend_from_slice(&format.to_le_bytes());
        b.extend_from_slice(&channels.to_le_bytes());
        b.extend_from_slice(&rate.to_le_bytes());
        b.extend_from_slice(&(rate * block as u32).to_le_bytes());
        b.extend_from_slice(&block.to_le_bytes());
        b.extend_from_slice(&bits.to_le_bytes());
        chunk(b"fmt ", &b)
    }

    fn wav(bytes_chunks: &[Vec<u8>]) -> Vec<u8> {
        let mut body = Vec::new();
        body.extend_from_slice(b"WAVE");
        for c in bytes_chunks {
            body.extend_from_slice(c);
        }
        let mut out = Vec::new();
        out.extend_from_slice(b"RIFF");
        out.extend_from_slice(&(body.len() as u32).to_le_bytes());
        out.extend_from_slice(&body);
        out
    }

    fn pcm16(samples: &[i16]) -> Vec<u8> {
        samples.iter().flat_map(|s| s.to_le_bytes()).collect()
    }

    #[test]
    fn mono16_decode_exact() {
        let data = wav(&[
            fmt_chunk(1, 1, 22050, 16),
            chunk(b"data", &pcm16(&[0, 16384, -16384, 32767, -32768])),
        ]);
        let w = parse_wav(&data).unwrap();
        assert_eq!(w.sample_rate, 22050);
        assert_eq!(w.channels, 1);
        assert_eq!(w.frames(), 5);
        assert_eq!(w.samples, vec![0.0, 0.5, -0.5, 32767.0 / 32768.0, -1.0]);
        assert!((w.duration_secs() - 5.0 / 22050.0).abs() < 1e-12);
    }

    #[test]
    fn stereo_mixdown_averages_channels() {
        // Frame pairs (L,R): (16384,-16384)->0, (32767,32767)->~1.
        let data = wav(&[
            fmt_chunk(1, 2, 44100, 16),
            chunk(b"data", &pcm16(&[16384, -16384, 32767, 32767])),
        ]);
        let w = parse_wav(&data).unwrap();
        assert_eq!(w.frames(), 2);
        assert_eq!(w.samples[0], 0.0);
        assert!((w.samples[1] - 32767.0 / 32768.0).abs() < 1e-7);
    }

    #[test]
    fn pcm8_and_pcm24_decode() {
        let d8 = wav(&[fmt_chunk(1, 1, 8000, 8), chunk(b"data", &[0u8, 128, 255])]);
        let w = parse_wav(&d8).unwrap();
        assert_eq!(w.samples, vec![-1.0, 0.0, 127.0 / 128.0]);
        // 24-bit: 0x400000 = 0.5, 0x800000 sign-extended = -1.0.
        let d24 = wav(&[
            fmt_chunk(1, 1, 8000, 24),
            chunk(b"data", &[0x00, 0x00, 0x40, 0x00, 0x00, 0x80]),
        ]);
        let w = parse_wav(&d24).unwrap();
        assert_eq!(w.samples, vec![0.5, -1.0]);
    }

    #[test]
    fn unknown_odd_chunk_before_data_is_skipped() {
        let data = wav(&[
            fmt_chunk(1, 1, 8000, 16),
            chunk(b"LIST", &[1, 2, 3]), // odd size + pad byte
            chunk(b"data", &pcm16(&[1000])),
        ]);
        let w = parse_wav(&data).unwrap();
        assert_eq!(w.samples, vec![1000.0 / 32768.0]);
    }

    #[test]
    fn error_cases_do_not_panic() {
        assert_eq!(parse_wav(&[]), Err(WavError::Truncated));
        assert_eq!(parse_wav(b"RIFF"), Err(WavError::Truncated));
        assert_eq!(parse_wav(b"NOPE12345678"), Err(WavError::BadMagic));
        // Truncated chunk body.
        let mut bad = wav(&[fmt_chunk(1, 1, 8000, 16), chunk(b"data", &pcm16(&[1, 2]))]);
        bad.truncate(bad.len() - 1);
        assert_eq!(parse_wav(&bad), Err(WavError::Truncated));
        // Missing fmt / data.
        assert_eq!(parse_wav(&wav(&[chunk(b"data", &pcm16(&[1]))])), Err(WavError::MissingFmt));
        assert_eq!(parse_wav(&wav(&[fmt_chunk(1, 1, 8000, 16)])), Err(WavError::MissingData));
        // Unsupported format (3 = float) and bits.
        let f = wav(&[fmt_chunk(3, 1, 8000, 32), chunk(b"data", &[0; 4])]);
        assert_eq!(parse_wav(&f), Err(WavError::UnsupportedFormat(3)));
        let f = wav(&[fmt_chunk(1, 1, 8000, 12), chunk(b"data", &[0; 2])]);
        assert_eq!(parse_wav(&f), Err(WavError::UnsupportedBits(12)));
    }

    #[test]
    fn real_reverb_preview_matches_python_wave_oracle() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../extracted/game/Editor/Sounds/reverb_preview.wav");
        let Ok(bytes) = std::fs::read(&path) else {
            eprintln!("skipping real-file differential: {} absent", path.display());
            return;
        };
        let w = parse_wav(&bytes).unwrap();
        assert_eq!(w.sample_rate, 44100);
        assert_eq!(w.channels, 1);
        assert_eq!(w.bits_per_sample, 16);
        assert_eq!(w.frames(), 290342);
        // Python wave oracle: min/max raw, first nonzero at 31683 = -67.
        let min = w.samples.iter().cloned().fold(f32::INFINITY, f32::min);
        let max = w.samples.iter().cloned().fold(f32::NEG_INFINITY, f32::max);
        assert!((min - (-31192.0 / 32768.0)).abs() < 1e-6, "min={min}");
        assert!((max - (32215.0 / 32768.0)).abs() < 1e-6, "max={max}");
        assert!(w.samples[..31683].iter().all(|s| *s == 0.0));
        assert!((w.samples[31683] - (-67.0 / 32768.0)).abs() < 1e-9);
        let mean_abs: f32 = w.samples.iter().map(|s| s.abs()).sum::<f32>() / w.frames() as f32;
        let expected = 666.102031f32 / 32768.0;
        assert!((mean_abs - expected).abs() / expected < 1e-3, "mean_abs={mean_abs} expected={expected}");
    }
}
