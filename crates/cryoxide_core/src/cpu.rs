//! CPU feature detection semantics recovered from the reference
//! implementation's per-processor detection routine
//! (`FUN_3650a090` in the authorized local `CrySystem.dll`, Ghidra
//! 12.2 pseudo-C cross-checked against its disassembly and against
//! runtime detection output — see `ANALYSIS.md`).
//!
//! Recovered semantics (inferred from decompilation, then verified
//! here with synthetic leaf dumps):
//!
//! - Vendor is matched on CPUID leaf 0 registers in EBX, EDX, ECX
//!   order against `"AuthenticAMD"` / `"GenuineIntel"`.
//! - AMD path: feature flags word = `0x1c` unconditionally, vendor
//!   enum 3. Intel path: flags = `0x18`, vendor enum 1. Unknown
//!   vendor: flags 0, family 15 / model 0 / stepping 0, vendor 0.
//! - Family/model/stepping are the **base** CPUID leaf-1 EAX nibbles
//!   (bits 11:8 / 7:4 / 3:0) with no extended family/model addition —
//!   which is why a Zen 3 CPU reports Family 15, Model 1 here.
//! - The caller's printed features come from that flags word:
//!   bit 1 = MMX, bit 3 = SSE, bit 2 = 3DNow! (hence neither path
//!   reports MMX, and AMD always reports 3DNow! — original quirks,
//!   preserved deliberately and pinned by tests).
//! - FPU "On-Chip" iff leaf-1 ECX bit 0 is set (AMD/Intel paths).
//! - Serial number is never present (bytes cleared in both paths).

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CpuVendor {
    Unknown = 0,
    Intel = 1,
    Amd = 3,
}

/// Raw CPUID register values the detection logic reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CpuidLeaves {
    pub leaf0_ebx: u32,
    pub leaf0_edx: u32,
    pub leaf0_ecx: u32,
    pub leaf1_eax: u32,
    pub leaf1_edx: u32,
    pub leaf1_ecx: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CpuFeatures {
    pub vendor: CpuVendor,
    pub family: u32,
    pub model: u32,
    pub stepping: u32,
    /// Vendor-path feature flags word (see module docs).
    pub flags: u32,
    pub mmx: bool,
    pub sse: bool,
    pub three_d_now: bool,
    pub fpu_on_chip: bool,
    pub serial_present: bool,
}

fn vendor_bytes(leaves: &CpuidLeaves) -> [u8; 12] {
    let mut out = [0u8; 12];
    out[0..4].copy_from_slice(&leaves.leaf0_ebx.to_le_bytes());
    out[4..8].copy_from_slice(&leaves.leaf0_edx.to_le_bytes());
    out[8..12].copy_from_slice(&leaves.leaf0_ecx.to_le_bytes());
    out
}

pub fn detect_cpu_features(leaves: &CpuidLeaves) -> CpuFeatures {
    let vendor = match &vendor_bytes(leaves) {
        b"AuthenticAMD" => CpuVendor::Amd,
        b"GenuineIntel" => CpuVendor::Intel,
        _ => CpuVendor::Unknown,
    };

    let (family, model, stepping, flags) = match vendor {
        CpuVendor::Amd => (
            (leaves.leaf1_eax >> 8) & 0xF,
            (leaves.leaf1_eax >> 4) & 0xF,
            leaves.leaf1_eax & 0xF,
            0x1c,
        ),
        CpuVendor::Intel => (
            (leaves.leaf1_eax >> 8) & 0xF,
            (leaves.leaf1_eax >> 4) & 0xF,
            leaves.leaf1_eax & 0xF,
            0x18,
        ),
        CpuVendor::Unknown => (15, 0, 0, 0),
    };

    CpuFeatures {
        vendor,
        family,
        model,
        stepping,
        flags,
        mmx: flags & 0x2 != 0,
        sse: flags & 0x8 != 0,
        three_d_now: flags & 0x4 != 0,
        // SDK HasFPUOnChip reads leaf-1 EDX bit 0 (CPUDetect.cpp),
        // not ECX (ECX bit0 is SSE3) — latent bug fixed 2026-12-15.
        fpu_on_chip: vendor != CpuVendor::Unknown && leaves.leaf1_edx & 1 != 0,
        serial_present: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn leaves_for(vendor: &[u8; 12], eax: u32, ecx: u32) -> CpuidLeaves {
        CpuidLeaves {
            leaf0_ebx: u32::from_le_bytes(vendor[0..4].try_into().unwrap()),
            leaf0_edx: u32::from_le_bytes(vendor[4..8].try_into().unwrap()),
            leaf0_ecx: u32::from_le_bytes(vendor[8..12].try_into().unwrap()),
            leaf1_eax: eax,
            leaf1_edx: ecx,
            leaf1_ecx: ecx,
        }
    }

    #[test]
    fn amd_zen3_like_leaf_matches_runtime_log() {
        // Zen 3 leaf-1 EAX low bits: stepping 0, model 1, family 15.
        // Runtime reference log reported: Family 15, Model 1,
        // Stepping 0, MMX not present, SSE present, 3DNow present.
        let f = detect_cpu_features(&leaves_for(b"AuthenticAMD", 0x0000_0F10, 1));
        assert_eq!(f.vendor, CpuVendor::Amd);
        assert_eq!((f.family, f.model, f.stepping), (15, 1, 0));
        assert_eq!(f.flags, 0x1c);
        assert!(!f.mmx);
        assert!(f.sse);
        assert!(f.three_d_now);
        assert!(f.fpu_on_chip);
        assert!(!f.serial_present);
    }

    #[test]
    fn intel_path_flags_and_base_family_model() {
        // EAX 0x000906EA: stepping A (10), base model 0xE (14), base
        // family 6; extended model bits (0x9 << 4) ignored by design.
        let f = detect_cpu_features(&leaves_for(b"GenuineIntel", 0x0009_06EA, 0));
        assert_eq!(f.vendor, CpuVendor::Intel);
        assert_eq!((f.family, f.model, f.stepping), (6, 14, 10));
        assert_eq!(f.flags, 0x18);
        assert!(!f.mmx, "recovered quirk: Intel path never sets the MMX bit");
        assert!(f.sse);
        assert!(!f.three_d_now);
        assert!(!f.fpu_on_chip); // leaf1 EDX bit0 clear in this dump
    }

    #[test]
    fn unknown_vendor_fallback_values() {
        let f = detect_cpu_features(&leaves_for(b"CentaurHauls", 0x0000_0F10, 1));
        assert_eq!(f.vendor, CpuVendor::Unknown);
        assert_eq!((f.family, f.model, f.stepping), (15, 0, 0));
        assert_eq!(f.flags, 0);
        assert!(!f.mmx && !f.sse && !f.three_d_now && !f.fpu_on_chip);
    }

    #[test]
    fn extended_family_model_bits_are_ignored() {
        // Same base nibbles, different extended fields (bits 19:16
        // extended family, 27:20 extended model): must not change
        // the recovered base-only family/model/stepping result.
        let a = detect_cpu_features(&leaves_for(b"AuthenticAMD", 0x0000_0F10, 1));
        let b = detect_cpu_features(&leaves_for(b"AuthenticAMD", 0x00A8_0F10, 1));
        assert_eq!(a.family, b.family);
        assert_eq!(a.model, b.model);
        assert_eq!(a.stepping, b.stepping);
    }

    #[test]
    fn fpu_bit_comes_from_edx_not_ecx() {
        // SDK HasFPUOnChip: leaf1 EDX bit0. ECX bit0 set but EDX clear
        // must report no FPU; EDX set with ECX clear reports FPU.
        let mut l = leaves_for(b"AuthenticAMD", 0x0000_0F10, 1);
        l.leaf1_edx = 0;
        assert!(!detect_cpu_features(&l).fpu_on_chip);
        let mut l = leaves_for(b"AuthenticAMD", 0x0000_0F10, 0);
        l.leaf1_edx = 1;
        assert!(detect_cpu_features(&l).fpu_on_chip);
    }

    #[test]
    fn vendor_enum_values_match_reference() {
        assert_eq!(CpuVendor::Intel as u32, 1);
        assert_eq!(CpuVendor::Amd as u32, 3);
        assert_eq!(CpuVendor::Unknown as u32, 0);
    }
}
