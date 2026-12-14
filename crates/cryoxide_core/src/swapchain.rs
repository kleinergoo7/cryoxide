//! Swapchain description construction, recovered from decompilation
//! of the reference `CryRenderD3D10.dll` (Ghidra pseudo-C +
//! disassembly cross-checked; artifacts in
//! `analysis/decompilation/CryRender-swapdesc*`):
//!
//! - `FUN_381c5b90` builds a 0x78-byte descriptor (header word +
//!   28 payload words) plus a companion 17-word mode struct. All
//!   defaults below are the exact constants stored there; settings
//!   fields of the global 0xd80-byte settings block override them.
//! - `FUN_381c9870` converts the payload between the two layouts
//!   (used when the settings selector at +0x298 equals 10), with
//!   `FUN_381c9680` translating format codes through a jump table.
//! - `FUN_380c8710` (ChangeResolution) clamps width to >= 512 and
//!   height to >= 300, snaps depth to 16 bits (< 24 requested) or
//!   32 bits, and detects unchanged resolutions.
//! - `FUN_381c03d0` builds the backbuffer texture/view descriptors
//!   (mip levels 1, array size 1, bind flags 0x40, RTV dimension
//!   3 normally / 5 when multisampled).
//!
//! This module is pure planning: no graphics-API calls. Word indices
//! refer to the 30-dword descriptor (`_Dst[i]` in the reference
//! `FUN_381c4be0`): index 0 is the header, indices 2.. are the
//! payload built by `FUN_381c5b90` (payload word `p` = index `p+2`).

/// Size of the reference global settings block (`FUN_381bf9e0` alloc).
pub const SETTINGS_BLOCK_SIZE: usize = 0xd80;
/// Bytes zeroed in that block (byte at +0xd78 is explicitly cleared).
pub const SETTINGS_ZEROED_SIZE: usize = 0xd78;
/// `E_FAIL`, returned by `FUN_381c5b90` when the settings byte at
/// +0x284 (device busy) is set.
pub const E_FAIL: u32 = 0x8000_4005;
/// `0x80040901`, returned by `FUN_381bf9e0` when DXGI factory
/// creation yields null.
pub const DXGI_INIT_FAILED: u32 = 0x8004_0901;

/// Subset of the reference global settings block (offsets in field
/// names) read by the swapchain builder.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DisplaySettings {
    /// Selector at +0x298 (default -1). 9 and 10 set companion word
    /// 0 to 1; 10 additionally converts the payload and sets the
    /// descriptor header to 1.
    pub selector_298: i32,
    /// Field at +0x29c (default -1): when != -1, payload word 0 is
    /// set from it and companion word 3 becomes 1.
    pub setting_29c: i32,
    /// Field at +0x2c4 (default -1): 0 -> payload word 19 forced to
    /// 0x80000000; 1 -> forced to 0; either also sets companion
    /// word 16 to 1.
    pub flags_2c4: i32,
    pub width_override_2b4: i32,
    pub height_override_2b8: i32,
    /// Byte at +0x2a8: forces payload word 14 (windowed) to 0.
    pub force_windowed0_2a8: bool,
    /// Byte at +0x2a0: forces payload word 14 to 1 (applied after
    /// the 2a8 rule, so it wins when both are set).
    pub force_windowed1_2a0: bool,
    pub refresh_flag_2bc: bool,
    pub refresh_flag_2bd: bool,
    pub refresh_flag_2be: bool,
    pub scanline_flag_2c0: bool,
    pub scanline_flag_2c1: bool,
    /// Byte at +0x284: nonzero makes the builder fail with E_FAIL.
    pub device_busy_284: bool,
}

impl Default for DisplaySettings {
    fn default() -> Self {
        // Matches the settings-block initialiser in `FUN_381bf9e0`:
        // +0x298/+0x29c/+0x2a4/+0x2ac/+0x2b0/+0x2c4 = -1, rest zeroed.
        Self {
            selector_298: -1,
            setting_29c: -1,
            flags_2c4: -1,
            width_override_2b4: 0,
            height_override_2b8: 0,
            force_windowed0_2a8: false,
            force_windowed1_2a0: false,
            refresh_flag_2bc: false,
            refresh_flag_2bd: false,
            refresh_flag_2be: false,
            scanline_flag_2c0: false,
            scanline_flag_2c1: false,
            device_busy_284: false,
        }
    }
}

/// Result of `FUN_381bf9e0`'s factory initialisation step:
/// `(hresult, byte at settings+0x168)` — already-initialised is a
/// successful no-op returning 0 with the byte untouched by this
/// helper's caller-visible state (modeled as `Some(byte)`).
pub fn factory_init_result(factory_null: bool, already_initialised: bool) -> (u32, Option<u8>) {
    if already_initialised {
        return (0, None);
    }
    if factory_null {
        (DXGI_INIT_FAILED, Some(0))
    } else {
        (0, Some(1))
    }
}

/// Format-code translation table of `FUN_381c9680` (asm jump table
/// at 0x381c9680; unlisted inputs map to 0).
pub fn convert_format(code: u32) -> u32 {
    match code {
        0x14 | 0x15 | 0x16 | 0x1a | 0x1b | 0x1d | 0x1e => 0x1c,
        0x17 => 0x55,
        0x18 | 0x19 => 0x56,
        0x1c => 0x41,
        0x1f | 0x23 => 0x18,
        0x20 | 0x21 => 0x57,
        0x22 => 0x23,
        0x24 => 0xb,
        0x47 | 0x4d => 0x28,
        0x4b => 0x2d,
        0x6f => 0x36,
        0x70 => 0x22,
        0x71 => 10,
        0x72 => 0x29,
        0x73 => 0x10,
        0x74 => 2,
        _ => 0,
    }
}

/// Payload conversion of `FUN_381c9870`: maps a 28-word payload to
/// the alternate layout. The caller zeroes the output first, so
/// words the reference leaves unset are 0 here.
pub fn convert_payload(input: &[u32; 28]) -> [u32; 28] {
    let mut out = [0u32; 28];
    out[0] = input[0];
    out[1] = match input[1] {
        1 => 0,
        2 => 1,
        4 => 2,
        _ => 0,
    };
    // out[2], out[3] stay 0.
    out[4] = input[4];
    out[5] = input[5];
    out[6] = input[18];
    out[7] = 1;
    out[8] = convert_format(input[6]);
    if input[8] == 1 {
        out[12] = 0;
        out[11] = input[9];
    } else {
        out[11] = input[8];
        out[12] = input[9];
    }
    out[13] = 0x20;
    out[14] = input[7];
    out[16] = input[12];
    out[17] = input[13];
    out[18] = input[14];
    // out[22] = 0 explicitly in the reference.
    if input[16] != 0 {
        out[25] = 1;
    }
    out[26] = convert_format(input[16]);
    match input[19] {
        1 => {
            out[23] = 1;
            out[24] = 0;
        }
        2 => {
            out[23] = 2;
            out[24] = 0;
        }
        4 => {
            out[23] = 3;
            out[24] = 0;
        }
        8 => {
            out[23] = 4;
        }
        other => {
            out[24] = 0;
            out[23] = u32::from(other != 0x8000_0000);
        }
    }
    out
}

/// A built swapchain descriptor plan: header word, 28 payload
/// words, and the 17-word companion mode struct (word 2 is never
/// written by the reference builder on this path; it is 0 here —
/// see `KNOWN_ISSUES.md`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SwapChainDescPlan {
    pub header: u32,
    pub payload: [u32; 28],
    pub companion: [u32; 17],
}

impl SwapChainDescPlan {
    /// Width word (`_Dst[6]` in the reference consumer).
    pub fn width(&self) -> u32 {
        self.payload[4]
    }
    /// Height word (`_Dst[7]`).
    pub fn height(&self) -> u32 {
        self.payload[5]
    }
    /// Windowed word in header-0 layout (`_Dst[0x10]`, payload 14).
    pub fn windowed_word(&self) -> u32 {
        self.payload[14]
    }
}

/// Build the swapchain descriptor exactly as `FUN_381c5b90` does.
///
/// `windowed` is the caller's first argument (its caller passes
/// `fullscreen == 0`); `mode_flag_519f` is the opaque fourth
/// argument (nonzero selects payload word 16 = 0x4b instead of
/// 0x4d and companion word 13 = 2); `depth_bits` is the fifth
/// argument (32 selects format word 0x15, anything else 0x16).
/// `usage_global_nonzero` / `global_28788_nonzero` are the two
/// globals the reference tests (buffer-usage word and word 19
/// default respectively).
pub fn build_swapchain_desc(
    settings: &DisplaySettings,
    windowed: bool,
    width: u32,
    height: u32,
    mode_flag_519f: i32,
    depth_bits: i32,
    usage_global_nonzero: bool,
    global_28788_nonzero: bool,
) -> Result<SwapChainDescPlan, u32> {
    if settings.device_busy_284 {
        return Err(E_FAIL);
    }

    // Companion struct defaults (RSP+0x30 block), index = offset/4.
    let mut companion = [0u32; 17];
    companion[3] = 2;
    companion[4] = 1;
    companion[5] = 2;
    companion[7] = 2;
    companion[8] = 2;
    companion[9] = 2;
    companion[11] = 2;
    companion[12] = 2;
    companion[13] = u32::from(mode_flag_519f != 0) * 2;
    companion[16] = 2;
    if !windowed && (width == 0 || height == 0) {
        companion[7] = 0;
    }

    // Payload defaults (RSP+0x88 block, zeroed by the memset).
    let mut payload = [0u32; 28];
    payload[1] = 1;
    payload[2] = 0x16;
    payload[3] = 2;
    payload[4] = width;
    payload[5] = height;
    payload[6] = if depth_bits == 0x20 { 0x15 } else { 0x16 };
    payload[7] = u32::from(usage_global_nonzero) + 1;
    payload[10] = 1;
    payload[14] = u32::from(windowed);
    payload[16] = if mode_flag_519f != 0 { 0x4b } else { 0x4d };
    payload[19] = if global_28788_nonzero { 0 } else { 0x8000_0000 };

    // The reference sets settings byte +0x2bf to 1 at entry, so the
    // scanline branch below always takes the 0x50 arm on this path
    // (preserved verbatim; the 2c0/2c1 arms are unreachable here).
    let b2bf_after_entry_set = true;
    if b2bf_after_entry_set {
        payload[3] |= 0x50;
        companion[6] = 1;
    } else if settings.scanline_flag_2c0 {
        payload[3] |= 0x40;
        companion[6] = 1;
    } else if settings.scanline_flag_2c1 {
        payload[3] |= 0x20;
        companion[6] = 1;
    }

    if settings.width_override_2b4 != 0 {
        payload[4] = settings.width_override_2b4 as u32;
        companion[7] = 1;
    }
    if settings.height_override_2b8 != 0 {
        payload[5] = settings.height_override_2b8 as u32;
        companion[7] = 1;
    }
    if settings.setting_29c != -1 {
        payload[0] = settings.setting_29c as u32;
        companion[3] = 1;
    }
    if settings.force_windowed0_2a8 {
        payload[14] = 0;
        if settings.width_override_2b4 == 0 && settings.height_override_2b8 == 0 {
            companion[7] = 0;
        }
    }
    if settings.force_windowed1_2a0 {
        payload[14] = 1;
    }
    if settings.refresh_flag_2bc {
        payload[1] = 1;
        companion[3] = 1;
    }
    if settings.refresh_flag_2bd {
        payload[1] = 2;
        companion[3] = 1;
    }
    if settings.refresh_flag_2be {
        payload[1] = 4;
        companion[3] = 1;
    }
    match settings.flags_2c4 {
        0 => {
            payload[19] = 0x8000_0000;
            companion[16] = 1;
        }
        1 => {
            payload[19] = 0;
            companion[16] = 1;
        }
        _ => {}
    }

    let mut header = 0u32;
    match settings.selector_298 {
        9 => {
            companion[0] = 1;
        }
        10 => {
            companion[0] = 1;
            header = 1;
            payload = convert_payload(&payload);
        }
        _ => {}
    }

    Ok(SwapChainDescPlan {
        header,
        payload,
        companion,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResolutionRequest {
    pub width: i32,
    pub height: i32,
    /// Requested bits per pixel (snapped by `normalize_resolution`).
    pub depth_bits: i32,
    pub fullscreen: bool,
    pub refresh_id: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NormalizedResolution {
    pub width: i32,
    pub height: i32,
    pub depth_bits: i32,
    pub fullscreen: bool,
    pub refresh_id: i32,
    /// `FUN_380c8710` zeroes the stored mode-flag field (the builder's
    /// fourth argument) when fullscreen at 16-bit depth.
    pub effective_mode_flag_519f: i32,
}

/// Clamp/snap rules of `FUN_380c8710`: width >= 512, height >= 300,
/// depth 16 if requested < 24 else 32.
pub fn normalize_resolution(req: &ResolutionRequest, current_mode_flag_519f: i32) -> NormalizedResolution {
    let depth_bits = if req.depth_bits < 0x18 { 0x10 } else { 0x20 };
    let effective_mode_flag_519f = if req.fullscreen && depth_bits == 0x10 {
        0
    } else {
        current_mode_flag_519f
    };
    NormalizedResolution {
        width: req.width.max(0x200),
        height: req.height.max(300),
        depth_bits,
        fullscreen: req.fullscreen,
        refresh_id: req.refresh_id,
        effective_mode_flag_519f,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CurrentResolution {
    pub width: i32,
    pub height: i32,
    pub depth_bits: i32,
    pub fullscreen: bool,
    pub refresh_id: i32,
}

/// Unchanged test of `FUN_380c8710`: all five fields equal means no
/// rebuild (its `bVar1 == false` path).
pub fn resolution_unchanged(current: &CurrentResolution, normalized: &NormalizedResolution) -> bool {
    current.width == normalized.width
        && current.height == normalized.height
        && current.depth_bits == normalized.depth_bits
        && current.fullscreen == normalized.fullscreen
        && current.refresh_id == normalized.refresh_id
}

/// Backbuffer texture/view descriptors of `FUN_381c03d0`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BackBufferDesc {
    pub width: u32,
    pub height: u32,
    pub mip_levels: u32,
    pub array_size: u32,
    pub format: u32,
    pub sample_count: u32,
    pub sample_quality: u32,
    pub usage: u32,
    pub bind_flags: u32,
    pub cpu_access_flags: u32,
    pub misc_flags: u32,
    /// RTV dimension word: 3, or 5 when `sample_count > 1`.
    pub rtv_dimension: u32,
    pub rtv_mip_slice: u32,
}

pub fn build_backbuffer_desc(
    mode_width: u32,
    mode_height: u32,
    settings_format_70: u32,
    sample_count_34: u32,
    sample_quality_38: u32,
) -> BackBufferDesc {
    BackBufferDesc {
        width: mode_width,
        height: mode_height,
        mip_levels: 1,
        array_size: 1,
        format: settings_format_70,
        sample_count: sample_count_34,
        sample_quality: sample_quality_38,
        usage: 0,
        bind_flags: 0x40,
        cpu_access_flags: 0,
        misc_flags: 0,
        rtv_dimension: if sample_count_34 > 1 { 5 } else { 3 },
        rtv_mip_slice: 0,
    }
}

/// Current display-mode words that `FUN_381c84f0` leaves in the local
/// mode struct before `FUN_381c86c0` runs: desktop width/height,
/// refresh 0, format 1, interval 0x1c, 0, 0. The adoption logic only
/// reads width, height and interval.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DisplayMode {
    pub width: u32,
    pub height: u32,
    pub interval: u32,
}

impl Default for DisplayMode {
    fn default() -> Self {
        Self { width: 0x280, height: 0x1e0, interval: 0x1c }
    }
}

/// Adopt requested display-mode descriptor fields into the 28-word
/// output descriptor exactly as `FUN_381c86c0` does.
///
/// For each field, a non-zero `flags` word copies the requested value;
/// zero installs the reference default (0, 1, 2, 0x20, 0x28, the
/// desktop width/height, or 0x280×0x1e0 when the format selector is
/// non-zero). Word 0x16 is always 0 and word 0xd always 0x20.
/// The C reconstruction used as the parity oracle is
/// `analysis/reconstruction/adopt_mode_desc.c`.
pub fn adopt_mode_desc(display: &DisplayMode, requested: &[u32; 28], flags: &[u32; 17]) -> [u32; 28] {
    let mut out = [0u32; 28];
    let mut local_24 = display.height;
    let mut local_18 = display.interval;

    out[0] = if flags[1] == 0 { 0 } else { requested[0] };
    out[1] = if flags[3] == 0 { 0 } else { requested[1] };
    out[0x12] = if flags[4] == 0 { 1 } else { requested[0x12] };
    out[2] = if flags[2] == 0 { 0 } else { requested[2] };
    out[0x16] = 0;
    // The width/height block can jump past `out[5] = local_24`.
    let mut skip_height = false;
    if flags[7] == 0 {
        if out[0x12] != 0 {
            out[4] = 0x280;
            out[5] = 0x1e0;
            skip_height = true;
        } else {
            out[4] = display.width;
        }
    } else {
        out[4] = requested[4];
        local_24 = requested[5];
    }
    if !skip_height {
        out[5] = local_24;
    }
    if flags[8] != 0 {
        local_18 = requested[8];
    }
    out[8] = local_18;
    out[0xd] = 0x20;
    out[0xe] = if flags[9] == 0 { 2 } else { requested[0xe] };
    if flags[10] == 0 {
        out[0xb] = 0;
        out[0xc] = 0;
    } else {
        out[0xb] = requested[0xb];
        out[0xc] = requested[0xc];
    }
    out[0x13] = if flags[11] == 0 { 0 } else { requested[0x13] };
    if flags[12] == 0 && flags[13] == 0 {
        out[0x19] = 1;
        out[0x1a] = 0x28;
    } else {
        out[0x19] = requested[0x19];
        out[0x1a] = requested[0x1a];
    }
    out[0x18] = if flags[14] == 0 { 0 } else { requested[0x18] };
    if flags[15] == 0 {
        out[6] = 0;
        out[7] = 1;
    } else {
        out[6] = requested[6];
        out[7] = requested[7];
    }
    out[0x17] = if flags[16] == 0 { 1 } else { requested[0x17] };
    out
}

/// One display mode in the adapter's mode list: the fields read by the
/// reference match/score helpers (the original entry is 0x1c bytes).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DisplayModeEntry {
    pub width: u32,
    pub height: u32,
    pub refresh_num: u32,
    pub refresh_den: u32,
}

/// Inputs of the reference mode-match test (`FUN_381c6650`). The
/// original walks DXGI structures; the fields it reads are supplied
/// here as plain slices.
pub struct ModeMatchInputs<'a> {
    pub mode: [u32; 5],
    pub requested: &'a [u32; 28],
    pub resolutions: &'a [DisplayModeEntry],
    pub formats: &'a [(u32, u32)],
    pub flags: &'a [u32; 17],
}

/// Refresh-ratio closeness test shared by the match and score helpers:
/// `|num/den - target| < 0.1` (the reference masks the sign bit and
/// compares against the 0.1f constant from `.rdata`).
fn refresh_close(num: u32, den: u32, target: f32) -> bool {
    ((num as f32 / den as f32) - target).abs() < 0.1
}

/// Does the candidate mode satisfy every requested field selected by
/// the flags word? Port of `FUN_381c6650`; the C reconstruction is
/// `analysis/reconstruction/mode_match_score.c`.
pub fn mode_matches(input: &ModeMatchInputs<'_>) -> bool {
    let (m, r, fl) = (input.mode, input.requested, input.flags);
    if fl[1] == 1 && m[0] != r[0] {
        return false;
    }
    if fl[3] == 1 && m[1] != r[1] {
        return false;
    }
    if fl[4] == 1 && m[3] != r[0x12] {
        return false;
    }
    if fl[2] == 1 && m[4] != r[2] {
        return false;
    }
    if fl[7] == 1 && !input.resolutions.iter().any(|e| e.width == r[4] && e.height == r[5]) {
        return false;
    }
    if fl[8] == 1 && m[2] != r[8] {
        return false;
    }
    if fl[10] == 1
        && !input
            .formats
            .iter()
            .any(|&(id, max)| id == r[0xb] && r[0xc] < max)
    {
        return false;
    }
    if fl[15] == 1 {
        let target = r[6] as f32 / r[7] as f32;
        if !input
            .resolutions
            .iter()
            .any(|e| refresh_close(e.refresh_num, e.refresh_den, target))
        {
            return false;
        }
    }
    true
}

/// Format code → bit depth, from the two switch tables of
/// `FUN_381c6860`.
fn format_bit_depth(code: u32) -> i32 {
    match code {
        1..=8 => 0x20,
        9..=0xe => 0x10,
        0x17..=0x19 => 10,
        0x1b..=0x20 => 8,
        0x55 | 0x56 => 5,
        _ => 0,
    }
}

/// Score how well the mode matches the request (higher is better).
/// Port of `FUN_381c6860`; the C reconstruction is
/// `analysis/reconstruction/mode_match_score.c`. Summation order and
/// single-precision operations are preserved so the result is
/// bit-identical to the oracle.
pub fn mode_score(
    mode: &[u32; 5],
    requested: &[u32; 28],
    resolutions: &[DisplayModeEntry],
    formats: &[(u32, u32)],
) -> f32 {
    let (m, r) = (mode, requested);
    let mut s = 0.0f32;
    if m[0] == r[0] {
        s += 1000.0;
    }
    if m[1] == r[1] {
        s += 100.0;
    }
    if m[1] == 1 {
        s += 0.1;
    }
    if m[3] == r[0x12] {
        s += 10.0;
    }
    if !resolutions.is_empty() && resolutions.iter().any(|e| e.width == r[4] && e.height == r[5]) {
        s += 1.0;
    }
    let mut f = 1.0f32;
    if m[2] != r[8] {
        let diff = (format_bit_depth(m[2]) - format_bit_depth(r[8])).abs();
        f = 0.9 - diff as f32 * 0.2;
        if f <= 0.0 {
            f = 0.0;
        }
    }
    s += f;
    if formats.iter().any(|&(id, max)| id == r[0xb] && r[0xc] < max) {
        s += 1.0;
    }
    let target = r[6] as f32 / r[7] as f32;
    if resolutions.iter().any(|e| refresh_close(e.refresh_num, e.refresh_den, target)) {
        s += 1.0;
    }
    s
}

/// One candidate display mode with the lists read by the match/score
/// helpers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModeCandidate {
    pub mode: [u32; 5],
    pub resolutions: Vec<DisplayModeEntry>,
    pub formats: Vec<(u32, u32)>,
}

/// Select the best matching mode over adapters in traversal order
/// (port of `FUN_381c8f80`). The reference starts at the `.rdata`
/// constant -1.0f and compares strictly, so ties keep the first
/// candidate. Returns `None` when nothing matches (reference error
/// `0x80040902`).
pub fn select_best_mode(
    adapters: &[Vec<ModeCandidate>],
    requested: &[u32; 28],
    score_request: &[u32; 28],
    flags: &[u32; 17],
) -> Option<[u32; 5]> {
    let mut best = -1.0f32;
    let mut selected = None;
    for modes in adapters {
        for c in modes {
            let input = ModeMatchInputs {
                mode: c.mode,
                requested,
                resolutions: &c.resolutions,
                formats: &c.formats,
                flags,
            };
            if mode_matches(&input) {
                let sc = mode_score(&c.mode, score_request, &c.resolutions, &c.formats);
                if best < sc {
                    best = sc;
                    selected = Some(c.mode);
                }
            }
        }
    }
    selected
}

/// Mode object fields read by the post-selection fill (`FUN_381c8890`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModeObject {
    pub words: [u32; 5],
    pub resolutions: Vec<DisplayModeEntry>,
    pub formats: Vec<(u32, u32)>,
    /// Word 0xd of the first mode entry (sample count at +0x34).
    pub sample_count: u32,
}

/// Inputs of the post-selection mode-descriptor fill.
pub struct ModeFillInputs<'a> {
    pub mode: &'a ModeObject,
    pub requested: &'a [u32; 28],
    pub flags: &'a [u32; 17],
    /// Current desktop mode (`FUN_381c84f0` probe result).
    pub display: DisplayMode,
    /// Handles returned for mode word 3 == 0 / != 0.
    pub window_handle: u64,
    pub fullscreen_handle: u64,
}

/// Absolute value with the reference's sign-mask arithmetic on the
/// wrapped difference (equivalent to `i32::wrapping_abs` except for
/// `i32::MIN`, which stays negative exactly as in the C).
fn signed_abs(v: u32) -> i32 {
    let x = v as i32;
    if x < 0 {
        x.wrapping_neg()
    } else {
        x
    }
}

/// Closest display mode to `(want_w, want_h)` by Manhattan distance
/// (port of `FUN_381c6de0`). When mode word 3 is non-zero, or no entry
/// has a non-zero width, the wanted size is returned. The reference's
/// fallback copies uninitialized stack words; this corrected profile
/// returns only the wanted size (documented, never UB).
fn resolve_closest(mode: &ModeObject, want_w: i32, want_h: i32) -> (i32, i32) {
    if mode.words[3] as i32 != 0 {
        return (want_w, want_h);
    }
    let mut best = 100000i32;
    let (mut bw, mut bh) = (0i32, 0i32);
    for e in &mode.resolutions {
        let dist = signed_abs(e.width.wrapping_sub(want_w as u32))
            .wrapping_add(signed_abs(e.height.wrapping_sub(want_h as u32)));
        if dist < best {
            bw = e.width as i32;
            bh = e.height as i32;
            best = dist;
            if dist == 0 {
                break;
            }
        }
    }
    if bw == 0 {
        (want_w, want_h)
    } else {
        (bw, bh)
    }
}

/// Fill the post-selection mode descriptor (port of `FUN_381c8890`).
/// The C reconstruction used as the parity oracle is
/// `analysis/reconstruction/fill_mode_desc.c`. Write-only locals of the
/// reference are omitted; uninitialized reads are replaced by documented
/// corrected behavior (see the oracle file).
pub fn fill_mode_desc(input: &ModeFillInputs<'_>) -> [u32; 28] {
    let mo = input.mode;
    let r = input.requested;
    let fl = input.flags;

    let (w, h) = if fl[7] == 1 || fl[7] == 2 {
        (r[4] as i32, r[5] as i32)
    } else {
        let (want_w, want_h) = if mo.words[3] == 0 {
            (input.display.width as i32, input.display.height as i32)
        } else {
            (0x280, 0x1e0)
        };
        resolve_closest(mo, want_w, want_h)
    };

    let local_c4 = if fl[9] == 1 {
        r[0xe] as i32
    } else if fl[9] == 0 {
        2
    } else if r[0xe] < 4 {
        if r[0xe] == 0 { 1 } else { r[0xe] as i32 }
    } else {
        3
    };

    let mut i_var12 = 1i32;
    let mut u_var18 = 0u32;
    if r[0x13] == 0 {
        if fl[10] == 1 {
            i_var12 = r[0xb] as i32;
            u_var18 = r[0xc];
        } else if fl[10] == 2 {
            for &(a, b) in &mo.formats {
                if signed_abs(a.wrapping_sub(r[0xb]))
                    < signed_abs((i_var12 as u32).wrapping_sub(r[0xb]))
                {
                    i_var12 = a as i32;
                    u_var18 = r[0xc];
                    if b.wrapping_sub(1) < r[0xc] {
                        u_var18 = b.wrapping_sub(1);
                    }
                }
            }
        }
    }

    let i_var13 = if fl[11] == 1 {
        r[0x13] as i32
    } else if fl[11] == 0 {
        0
    } else if r[0x13] != 0 && r[0x13] != 1 {
        0
    } else {
        r[0x13] as i32
    };

    let (u_var1, local_c8) = if fl[12] == 0 && fl[13] == 0 {
        (1u32, 0x28u32)
    } else {
        (r[0x19], r[0x1a])
    };

    let mut u_var11: u64 = 0x1_0000_0000;
    if mo.words[3] == 0 {
        if fl[15] == 1 {
            u_var11 = (r[6] as u64) | ((r[7] as u64) << 32);
        } else {
            let local_88 = (r[6] as u64) | ((r[7] as u64) << 32);
            let target = (local_88 as u32) as f32 / ((local_88 >> 32) as u32) as f32;
            let mut best = 100000.0f32;
            let mut best_v = 0x1_0000_0000u64;
            for e in &mo.resolutions {
                if e.height as i32 == h && e.width as i32 == w {
                    let ratio = e.refresh_num as f32 / e.refresh_den as f32;
                    let diff = (ratio - target).abs();
                    if diff < best {
                        best_v = (e.refresh_num as u64) | ((e.refresh_den as u64) << 32);
                        best = diff;
                        if diff < 0.1 {
                            break;
                        }
                    }
                }
            }
            u_var11 = best_v;
        }
    }

    let u_var20 = if fl[16] != 0 { r[0x17] } else { 1 };

    let mut out = [0u32; 28];
    out[0] = mo.words[0];
    out[1] = mo.words[1];
    out[4] = w as u32;
    out[5] = h as u32;
    out[8] = mo.words[2];
    out[0xb] = i_var12 as u32;
    out[0xc] = u_var18;
    out[0x13] = i_var13 as u32;
    out[0xd] = mo.sample_count | 0x20;
    out[0xe] = local_c4 as u32;
    let handle = if mo.words[3] == 0 { input.window_handle } else { input.fullscreen_handle };
    out[0x10] = handle as u32;
    out[0x11] = (handle >> 32) as u32;
    out[0x16] |= 1;
    out[6] = u_var11 as u32;
    out[7] = (u_var11 >> 32) as u32;
    out[0x12] = mo.words[3];
    out[0x17] = u_var20;
    out[0x19] = u_var1;
    out[0x1a] = local_c8;
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_match_reference_stores() {
        let s = DisplaySettings::default();
        let plan = build_swapchain_desc(&s, true, 1920, 1080, 0, 32, false, false).unwrap();
        assert_eq!(plan.header, 0);
        assert_eq!(plan.payload[1], 1);
        assert_eq!(plan.payload[2], 0x16);
        // 2 | 0x50 (entry-set byte +0x2bf arm).
        assert_eq!(plan.payload[3], 0x52);
        assert_eq!(plan.width(), 1920);
        assert_eq!(plan.height(), 1080);
        assert_eq!(plan.payload[6], 0x15); // depth 32
        assert_eq!(plan.payload[7], 1); // usage global zero
        assert_eq!(plan.payload[10], 1);
        assert_eq!(plan.windowed_word(), 1);
        assert_eq!(plan.payload[16], 0x4d); // mode flag zero
        assert_eq!(plan.payload[19], 0x8000_0000);
        assert_eq!(plan.companion[0], 0);
        assert_eq!(plan.companion[3], 2);
        assert_eq!(plan.companion[6], 1);
        assert_eq!(plan.companion[7], 2);
        assert_eq!(plan.companion[13], 0);
        assert_eq!(plan.companion[16], 2);
        assert_eq!(plan.companion[2], 0); // unwritten in reference; 0 here
    }

    #[test]
    fn depth16_and_mode_flag_and_usage_global() {
        let s = DisplaySettings::default();
        let plan = build_swapchain_desc(&s, false, 1024, 768, 7, 16, true, true).unwrap();
        assert_eq!(plan.payload[6], 0x16);
        assert_eq!(plan.payload[7], 2);
        assert_eq!(plan.payload[16], 0x4b);
        assert_eq!(plan.payload[19], 0); // global 28788 nonzero, 2c4 default -1
        assert_eq!(plan.companion[13], 2);
        assert_eq!(plan.windowed_word(), 0);
    }

    #[test]
    fn busy_settings_fail_with_e_fail() {
        let mut s = DisplaySettings::default();
        s.device_busy_284 = true;
        assert_eq!(
            build_swapchain_desc(&s, true, 800, 600, 0, 32, false, false),
            Err(E_FAIL)
        );
        assert_eq!(E_FAIL, 0x8000_4005);
    }

    #[test]
    fn overrides_width_height_and_29c() {
        let mut s = DisplaySettings::default();
        s.width_override_2b4 = 1280;
        s.height_override_2b8 = 720;
        s.setting_29c = 99;
        let plan = build_swapchain_desc(&s, true, 1920, 1080, 0, 32, false, false).unwrap();
        assert_eq!(plan.width(), 1280);
        assert_eq!(plan.height(), 720);
        assert_eq!(plan.payload[0], 99);
        assert_eq!(plan.companion[3], 1);
        assert_eq!(plan.companion[7], 1);
    }

    #[test]
    fn windowed_force_precedence_and_companion7_reset() {
        let mut s = DisplaySettings::default();
        s.force_windowed0_2a8 = true;
        let plan = build_swapchain_desc(&s, true, 1920, 1080, 0, 32, false, false).unwrap();
        assert_eq!(plan.windowed_word(), 0);
        // No size overrides: companion[7] reset to 0 by the 2a8 rule.
        assert_eq!(plan.companion[7], 0);
        s.force_windowed1_2a0 = true;
        let plan = build_swapchain_desc(&s, true, 1920, 1080, 0, 32, false, false).unwrap();
        assert_eq!(plan.windowed_word(), 1); // 2a0 applied after 2a8
    }

    #[test]
    fn refresh_flags_sequential_later_wins() {
        let mut s = DisplaySettings::default();
        s.refresh_flag_2bd = true;
        s.refresh_flag_2be = true;
        let plan = build_swapchain_desc(&s, true, 1920, 1080, 0, 32, false, false).unwrap();
        assert_eq!(plan.payload[1], 4);
        assert_eq!(plan.companion[3], 1);
        s.refresh_flag_2be = false;
        let plan = build_swapchain_desc(&s, true, 1920, 1080, 0, 32, false, false).unwrap();
        assert_eq!(plan.payload[1], 2);
    }

    #[test]
    fn flags_2c4_mapping() {
        let mut s = DisplaySettings::default();
        s.flags_2c4 = 1;
        let plan = build_swapchain_desc(&s, true, 800, 600, 0, 32, false, false).unwrap();
        assert_eq!(plan.payload[19], 0);
        assert_eq!(plan.companion[16], 1);
        s.flags_2c4 = 0;
        let plan = build_swapchain_desc(&s, true, 800, 600, 0, 32, false, true).unwrap();
        assert_eq!(plan.payload[19], 0x8000_0000);
        assert_eq!(plan.companion[16], 1);
    }

    #[test]
    fn selector10_converts_payload() {
        let mut s = DisplaySettings::default();
        s.selector_298 = 10;
        let plan = build_swapchain_desc(&s, true, 1920, 1080, 0, 32, false, false).unwrap();
        assert_eq!(plan.header, 1);
        assert_eq!(plan.companion[0], 1);
        // Converted layout: width at word 4, height at word 5.
        assert_eq!(plan.payload[4], 1920);
        assert_eq!(plan.payload[5], 1080);
        // format word: convert_format(0x15) = 0x1c.
        assert_eq!(plan.payload[8], 0x1c);
        // windowed (input word 14) -> converted word 18.
        assert_eq!(plan.payload[18], 1);
        // input word 16 (0x4d) -> word 25 = 1, word 26 = convert(0x4d)=0x28.
        assert_eq!(plan.payload[25], 1);
        assert_eq!(plan.payload[26], 0x28);
        // input word 19 (0x80000000) -> word 23 = 0, word 24 = 0.
        assert_eq!(plan.payload[23], 0);
        // Selector 9: no conversion, header stays 0.
        s.selector_298 = 9;
        let plan9 = build_swapchain_desc(&s, true, 1920, 1080, 0, 32, false, false).unwrap();
        assert_eq!(plan9.header, 0);
        assert_eq!(plan9.companion[0], 1);
        assert_eq!(plan9.payload[4], 1920);
        assert_eq!(plan9.payload[2], 0x16);
    }

    #[test]
    fn format_table_and_default() {
        assert_eq!(convert_format(0x15), 0x1c);
        assert_eq!(convert_format(0x16), 0x1c);
        assert_eq!(convert_format(0x17), 0x55);
        assert_eq!(convert_format(0x1c), 0x41);
        assert_eq!(convert_format(0x22), 0x23);
        assert_eq!(convert_format(0x24), 0xb);
        assert_eq!(convert_format(0x47), 0x28);
        assert_eq!(convert_format(0x4b), 0x2d);
        assert_eq!(convert_format(0x4d), 0x28);
        assert_eq!(convert_format(0x6f), 0x36);
        assert_eq!(convert_format(0x74), 2);
        assert_eq!(convert_format(0), 0);
        assert_eq!(convert_format(0x75), 0);
        assert_eq!(convert_format(0xffff_ffff), 0);
    }

    #[test]
    fn convert_payload_refresh_and_swapword_arms() {
        let mut input = [0u32; 28];
        input[1] = 2;
        input[8] = 1;
        input[9] = 60;
        input[19] = 8;
        let out = convert_payload(&input);
        assert_eq!(out[1], 1);
        assert_eq!(out[11], 60);
        assert_eq!(out[12], 0);
        assert_eq!(out[23], 4);
        input[8] = 59;
        input[19] = 0x8000_0000;
        let out = convert_payload(&input);
        assert_eq!(out[11], 59);
        assert_eq!(out[12], 60);
        assert_eq!(out[23], 0); // == -0x80000000 arm
        input[19] = 3;
        let out = convert_payload(&input);
        assert_eq!(out[23], 1);
    }

    #[test]
    fn normalize_resolution_clamps_and_snaps() {
        let req = ResolutionRequest { width: 100, height: 100, depth_bits: 8, fullscreen: true, refresh_id: 3 };
        let n = normalize_resolution(&req, 5);
        assert_eq!(n.width, 512);
        assert_eq!(n.height, 300);
        assert_eq!(n.depth_bits, 16);
        assert_eq!(n.effective_mode_flag_519f, 0); // fullscreen16 zeroes it
        let req32 = ResolutionRequest { depth_bits: 24, ..req };
        let n32 = normalize_resolution(&req32, 5);
        assert_eq!(n32.depth_bits, 32);
        assert_eq!(n32.effective_mode_flag_519f, 5);
        let reqw = ResolutionRequest { fullscreen: false, ..req };
        assert_eq!(normalize_resolution(&reqw, 5).effective_mode_flag_519f, 5);
        // Runtime cross-check: 1920x1080x32 in Game.log stays itself.
        let live = ResolutionRequest { width: 1920, height: 1080, depth_bits: 32, fullscreen: true, refresh_id: 0 };
        let nl = normalize_resolution(&live, 0);
        assert_eq!((nl.width, nl.height, nl.depth_bits), (1920, 1080, 32));
    }

    #[test]
    fn unchanged_detection() {
        let cur = CurrentResolution { width: 1920, height: 1080, depth_bits: 32, fullscreen: true, refresh_id: 1 };
        let same = NormalizedResolution { width: 1920, height: 1080, depth_bits: 32, fullscreen: true, refresh_id: 1, effective_mode_flag_519f: 0 };
        assert!(resolution_unchanged(&cur, &same));
        let diff = NormalizedResolution { refresh_id: 2, ..same };
        assert!(!resolution_unchanged(&cur, &diff));
        let diff_depth = NormalizedResolution { depth_bits: 16, ..same };
        assert!(!resolution_unchanged(&cur, &diff_depth));
    }

    #[test]
    fn backbuffer_desc_msaa_dimension() {
        let bb = build_backbuffer_desc(1920, 1080, 28, 4, 0);
        assert_eq!(bb.mip_levels, 1);
        assert_eq!(bb.array_size, 1);
        assert_eq!(bb.format, 28);
        assert_eq!(bb.bind_flags, 0x40);
        assert_eq!(bb.rtv_dimension, 5);
        let bb1 = build_backbuffer_desc(1920, 1080, 28, 1, 0);
        assert_eq!(bb1.rtv_dimension, 3);
        let bb0 = build_backbuffer_desc(1920, 1080, 28, 0, 0);
        assert_eq!(bb0.rtv_dimension, 3);
    }

    #[test]
    fn factory_init_semantics() {
        assert_eq!(factory_init_result(false, true), (0, None));
        assert_eq!(factory_init_result(true, false), (DXGI_INIT_FAILED, Some(0)));
        assert_eq!(factory_init_result(false, false), (0, Some(1)));
        assert_eq!(DXGI_INIT_FAILED, 0x8004_0901);
        assert_eq!(SETTINGS_BLOCK_SIZE, 0xd80);
    }

    #[test]
    fn settings_defaults_sentinels() {
        let s = DisplaySettings::default();
        assert_eq!(s.selector_298, -1);
        assert_eq!(s.setting_29c, -1);
        assert_eq!(s.flags_2c4, -1);
        assert_eq!(s.width_override_2b4, 0);
    }

    /// Inputs shared by the explicit cases below: requested word i = 0x100+i.
    fn adopt_case_inputs() -> (DisplayMode, [u32; 28]) {
        let display = DisplayMode { width: 1920, height: 1080, interval: 0x1c };
        let mut req = [0u32; 28];
        for (i, w) in req.iter_mut().enumerate() {
            *w = 0x100 + i as u32;
        }
        (display, req)
    }

    #[test]
    fn adopt_mode_desc_matches_reconstructed_c() {
        let (display, req) = adopt_case_inputs();
        // Vectors printed by the compiled C oracle.
        let zero = adopt_mode_desc(&display, &req, &[0; 17]);
        assert_eq!(
            zero,
            [
                0, 0, 0, 0, 0x280, 0x1e0, 0, 1, 0x1c, 0, 0, 0, 0, 0x20, 2, 0, 0, 0, 1, 0, 0, 0, 0,
                1, 0, 1, 0x28, 0
            ]
        );
        let one = adopt_mode_desc(&display, &req, &[1; 17]);
        assert_eq!(
            one,
            [
                0x100, 0x101, 0x102, 0, 0x104, 0x105, 0x106, 0x107, 0x108, 0, 0, 0x10b, 0x10c,
                0x20, 0x10e, 0, 0, 0, 0x112, 0x113, 0, 0, 0, 0x117, 0x118, 0x119, 0x11a, 0
            ]
        );
        // Only the 0x12 selector: width/height fall back to 0x280x0x1e0.
        let mut flags = [0u32; 17];
        flags[4] = 1;
        let selector = adopt_mode_desc(&display, &req, &flags);
        assert_eq!((selector[4], selector[5], selector[0x12]), (0x280, 0x1e0, 0x112));
    }

    #[test]
    fn adopt_mode_desc_random_digest_matches_c() {
        // Same xorshift64 generator and FNV-1a 64 accumulator as
        // analysis/reconstruction/adopt_mode_desc.c (2000 random cases).
        let mut state = 0x1234_5678_9abc_def0u64;
        let mut rnd = || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state >> 16) as u32
        };
        let mut h = 14_695_981_039_346_656_037u64;
        for _ in 0..2000 {
            let mut req = [0u32; 28];
            for w in req.iter_mut() {
                *w = rnd();
            }
            let mut flags = [0u32; 17];
            for f in flags.iter_mut() {
                *f = rnd() & 1;
            }
            let display = DisplayMode { width: rnd() & 0xffff, height: rnd() & 0xffff, interval: rnd() & 0xffff };
            for v in adopt_mode_desc(&display, &req, &flags) {
                for i in 0..4 {
                    h ^= ((v >> (i * 8)) & 0xff) as u64;
                    h = h.wrapping_mul(1_099_511_628_211);
                }
            }
        }
        assert_eq!(h, 0x23ea_7c74_8054_0b42, "digest of the C oracle's 2000 cases");
    }

    #[test]
    fn mode_match_score_explicit_cases() {
        // Mirrors the explicit case in analysis/reconstruction/mode_match_score.c.
        let m = [0x200, 0x201, 0x202, 0x203, 0x204];
        let mut req = [0u32; 28];
        for (i, w) in req.iter_mut().enumerate() {
            *w = 0x300 + i as u32;
        }
        req[7] = 2;
        let res = [
            DisplayModeEntry { width: 0x100, height: 0x101, refresh_num: 0x102, refresh_den: 0x103 },
            DisplayModeEntry { width: 0x304, height: 0x305, refresh_num: 0x306, refresh_den: 1 },
        ];
        let fmts = [(0x30b, 0xffff_ffff)];
        let flags = [0u32; 17];
        assert!(mode_matches(&ModeMatchInputs {
            mode: m,
            requested: &req,
            resolutions: &res,
            formats: &fmts,
            flags: &flags
        }));
        assert_eq!(mode_score(&m, &req, &res, &fmts).to_bits(), 0x4039_999a);
        assert!(!mode_matches(&ModeMatchInputs {
            mode: m,
            requested: &req,
            resolutions: &res,
            formats: &fmts,
            flags: &[1; 17]
        }));
    }

    #[test]
    fn mode_match_score_random_digests_match_c() {
        // Mirrors fill_random()/main() of the C oracle exactly (xorshift64
        // seed, draw order, FNV-1a over the match bit and score bits).
        const RES_MAX: usize = 6;
        const FMT_MAX: usize = 6;
        let mut state = 0x0f0e_0d0c_0b0a_0908u64;
        let mut rnd = || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state >> 16) as u32
        };
        let fmt_codes = [0u32, 5, 0xe, 0x18, 0x1d, 0x56, 0x99];
        let fnv = |h: &mut u64, v: u32| {
            for i in 0..4 {
                *h ^= ((v >> (i * 8)) & 0xff) as u64;
                *h = h.wrapping_mul(1_099_511_628_211);
            }
        };
        let mut hm = 14_695_981_039_346_656_037u64;
        let mut hs = hm;
        for _ in 0..2000 {
            let mut m = [0u32; 5];
            for w in m.iter_mut() {
                *w = rnd() & 0xffff;
            }
            let mut req = [0u32; 28];
            for w in req.iter_mut() {
                *w = rnd() & 0xffff;
            }
            req[7] = (rnd() & 0xffff) | 1;
            req[8] = fmt_codes[(rnd() % 7) as usize];
            let mut flags = [0u32; 17];
            for f in flags.iter_mut() {
                *f = rnd() & 1;
            }
            let res_count = (rnd() % (RES_MAX as u32 + 1)) as usize;
            let mut res = Vec::new();
            for _ in 0..res_count {
                res.push(DisplayModeEntry {
                    width: rnd() & 0xffff,
                    height: rnd() & 0xffff,
                    refresh_num: rnd() & 0xffff,
                    refresh_den: (rnd() & 0xffff) | 1,
                });
            }
            let fmt_count = (rnd() % (FMT_MAX as u32 + 1)) as usize;
            let mut fmts = Vec::new();
            for _ in 0..fmt_count {
                fmts.push((rnd() & 0xffff, rnd()));
            }
            let matched = mode_matches(&ModeMatchInputs {
                mode: m,
                requested: &req,
                resolutions: &res,
                formats: &fmts,
                flags: &flags,
            });
            fnv(&mut hm, matched as u32);
            fnv(&mut hs, mode_score(&m, &req, &res, &fmts).to_bits());
        }
        assert_eq!(hm, 0x7eb9_664a_972c_5144, "match digest");
        assert_eq!(hs, 0xf157_ab2e_c2b8_01f3, "score digest");

        // Selection loop (FUN_381c8f80): the C oracle continues with the same
        // RNG state, so this must follow the 2000 cases above in the same test.
        let codes = [0u32, 5, 0xe, 0x18, 0x1d, 0x56, 0x99];
        let mut hsel = 14_695_981_039_346_656_037u64;
        for _ in 0..500 {
            let ad_count = (rnd() % 4) as usize;
            let mut ads: Vec<Vec<ModeCandidate>> = Vec::new();
            for _ in 0..ad_count {
                let mode_count = (rnd() % 4) as usize;
                let mut modes = Vec::new();
                for _ in 0..mode_count {
                    let mut mode = [0u32; 5];
                    for w in mode.iter_mut() {
                        *w = rnd() & 0xffff;
                    }
                    let res_count = (rnd() % 7) as usize;
                    let mut resolutions = Vec::new();
                    for _ in 0..res_count {
                        resolutions.push(DisplayModeEntry {
                            width: rnd() & 0xffff,
                            height: rnd() & 0xffff,
                            refresh_num: rnd() & 0xffff,
                            refresh_den: (rnd() & 0xffff) | 1,
                        });
                    }
                    let fmt_count = (rnd() % 7) as usize;
                    let mut formats = Vec::new();
                    for _ in 0..fmt_count {
                        formats.push((rnd() & 0xffff, rnd()));
                    }
                    modes.push(ModeCandidate { mode, resolutions, formats });
                }
                ads.push(modes);
            }
            let mut req = [0u32; 28];
            for w in req.iter_mut() {
                *w = rnd() & 0xffff;
            }
            req[7] = (rnd() & 0xffff) | 1;
            req[8] = codes[(rnd() % 7) as usize];
            let mut sreq = [0u32; 28];
            for w in sreq.iter_mut() {
                *w = rnd() & 0xffff;
            }
            sreq[7] = (rnd() & 0xffff) | 1;
            let mut flags = [0u32; 17];
            for f in flags.iter_mut() {
                *f = rnd() & 1;
            }
            // Per-candidate trace, then the selection result.
            for modes in &ads {
                for c in modes {
                    let input = ModeMatchInputs {
                        mode: c.mode,
                        requested: &req,
                        resolutions: &c.resolutions,
                        formats: &c.formats,
                        flags: &flags,
                    };
                    fnv(&mut hsel, mode_matches(&input) as u32);
                    fnv(&mut hsel, mode_score(&c.mode, &sreq, &c.resolutions, &c.formats).to_bits());
                }
            }
            let selected = select_best_mode(&ads, &req, &sreq, &flags);
            for j in 0..5 {
                fnv(&mut hsel, selected.map(|m| m[j]).unwrap_or(0xffff_ffff));
            }
            fnv(&mut hsel, selected.is_some() as u32);
        }
        assert_eq!(hsel, 0x1e76_cacb_63ae_2a9b, "selection digest");
    }

    #[test]
    fn fill_mode_desc_digest_matches_c() {
        // Mirrors analysis/reconstruction/fill_mode_desc.c (xorshift64 seed,
        // draw order and FNV-1a over the 28 output words, 500 cases).
        const RES_MAX: usize = 6;
        const FMT_MAX: usize = 6;
        let mut state = 0x0102_0304_0506_0708u64;
        let mut rnd = || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state >> 16) as u32
        };
        let fnv = |h: &mut u64, v: u32| {
            for i in 0..4 {
                *h ^= ((v >> (i * 8)) & 0xff) as u64;
                *h = h.wrapping_mul(1_099_511_628_211);
            }
        };
        let mut h = 14_695_981_039_346_656_037u64;
        for _ in 0..500 {
            let mut words = [0u32; 5];
            for w in words.iter_mut() {
                *w = rnd() & 0xffff;
            }
            let res_count = (rnd() % (RES_MAX as u32 + 1)) as usize;
            let mut resolutions = Vec::new();
            for _ in 0..res_count {
                resolutions.push(DisplayModeEntry {
                    width: rnd() & 0xffff,
                    height: rnd() & 0xffff,
                    refresh_num: rnd() & 0xffff,
                    refresh_den: (rnd() & 0xffff) | 1,
                });
            }
            let fmt_count = (rnd() % (FMT_MAX as u32 + 1)) as usize;
            let mut formats = Vec::new();
            for _ in 0..fmt_count {
                formats.push((rnd() & 0xffff, rnd()));
            }
            let sample_count = rnd();
            let mut requested = [0u32; 28];
            for w in requested.iter_mut() {
                *w = rnd() & 0xffff;
            }
            requested[7] = (rnd() & 0xffff) | 1;
            let mut flags = [0u32; 17];
            for f in flags.iter_mut() {
                *f = rnd() % 3;
            }
            let display = DisplayMode { width: rnd() & 0xffff, height: rnd() & 0xffff, interval: 0 };
            let (hi, lo) = (rnd() as u64, rnd() as u64);
            let window_handle = (hi << 32) | lo;
            let (hi, lo) = (rnd() as u64, rnd() as u64);
            let fullscreen_handle = (hi << 32) | lo;
            let mode = ModeObject { words, resolutions, formats, sample_count };
            let out = fill_mode_desc(&ModeFillInputs {
                mode: &mode,
                requested: &requested,
                flags: &flags,
                display,
                window_handle,
                fullscreen_handle,
            });
            for v in out {
                fnv(&mut h, v);
            }
        }
        assert_eq!(h, 0x9b18_5169_9908_d2c7, "fill digest");
    }
}
