//! Render-pass selection logic recovered from the decompiled D3D10
//! renderer (`CryRenderD3D10.dll FUN_380a6d20`).
//!
//! The reference engine submits a batch and picks between the plain draw
//! helper (`FUN_380a4d00`) and the alpha-blended one (`FUN_380a4dd0`):
//!
//! ```c
//! if ((param_7 == 0) || (param_6 != FUN_3802d6d0)) { plain; }
//! else if ((param_4 != 6) || (DAT_382e9954 != 0)) { alpha; }
//! else { plain; }
//! ```
//!
//! `DAT_382e9954` is the `r_UseAlphaBlend` CVar (default 1). The C
//! reconstruction used as the parity oracle lives in
//! `analysis/reconstruction/alpha_path.c`; parity with it does not by
//! itself prove parity with the shipped engine.

/// Whether the reference renderer would select the alpha-blended draw
/// path for this batch.
///
/// * `pass` - the pass/technique index (decompiled `param_4`).
/// * `use_alpha_blend` - `r_UseAlphaBlend != 0` (`DAT_382e9954`).
/// * `callback_is_default` - the batch callback equals
///   `FUN_3802d6d0` (decompiled `param_6 == FUN_3802d6d0`).
/// * `sorted_submission` - decompiled `param_7 != 0` (the sorted
///   submission path).
pub fn alpha_path_selected(
    pass: i32,
    use_alpha_blend: bool,
    callback_is_default: bool,
    sorted_submission: bool,
) -> bool {
    if !sorted_submission || !callback_is_default {
        return false;
    }
    pass != 6 || use_alpha_blend
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Truth table produced by compiling and running
    /// `analysis/reconstruction/alpha_path.c`
    /// (`gcc -O0 -Wall -Wextra`), rows: pass, use_alpha_blend,
    /// callback_is_default, sorted_submission -> selected.
    const C_ORACLE: &[(i32, bool, bool, bool, bool)] = &[
        (0, false, false, false, false), (0, false, false, true, false),
        (0, false, true, false, false),  (0, false, true, true, true),
        (0, true, false, false, false),  (0, true, false, true, false),
        (0, true, true, false, false),   (0, true, true, true, true),
        (5, false, false, false, false), (5, false, false, true, false),
        (5, false, true, false, false),  (5, false, true, true, true),
        (5, true, false, false, false),  (5, true, false, true, false),
        (5, true, true, false, false),   (5, true, true, true, true),
        (6, false, false, false, false), (6, false, false, true, false),
        (6, false, true, false, false),  (6, false, true, true, false),
        (6, true, false, false, false),  (6, true, false, true, false),
        (6, true, true, false, false),   (6, true, true, true, true),
        (7, false, false, false, false), (7, false, false, true, false),
        (7, false, true, false, false),  (7, false, true, true, true),
        (7, true, false, false, false),  (7, true, false, true, false),
        (7, true, true, false, false),   (7, true, true, true, true),
    ];

    #[test]
    fn matches_reconstructed_c_truth_table() {
        for &(pass, use_alpha, cb_default, sorted, want) in C_ORACLE {
            let got = alpha_path_selected(pass, use_alpha, cb_default, sorted);
            assert_eq!(
                got, want,
                "pass={pass} use_alpha_blend={use_alpha} cb_default={cb_default} sorted={sorted}"
            );
        }
    }

    #[test]
    fn r_use_alpha_blend_only_matters_for_pass_6() {
        // r_UseAlphaBlend gates exactly the pass-6 case; other passes on
        // the sorted default-callback path always take the alpha helper.
        assert!(alpha_path_selected(5, false, true, true));
        assert!(alpha_path_selected(7, false, true, true));
        assert!(!alpha_path_selected(6, false, true, true));
        assert!(alpha_path_selected(6, true, true, true));
    }
}
