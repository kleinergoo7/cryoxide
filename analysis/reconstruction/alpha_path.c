/*
 * Reconstructed from the Ghidra pseudo-C of CryRenderD3D10.dll FUN_380a6d20
 * (authorized extracted binary; see analysis/decompilation/).
 *
 * The original submits a batch and chooses between the plain draw helper
 * (FUN_380a4d00) and the alpha-blended draw helper (FUN_380a4dd0). Only the
 * selection condition is reproduced here:
 *
 *   if ((param_7 == 0) || (param_6 != FUN_3802d6d0)) {
 *       ... plain path ...
 *   } else if ((param_4 != 6) || (DAT_382e9954 != 0)) {
 *       FUN_380a4dd0(...);          // alpha-blended path
 *   } else {
 *       FUN_380a4d00(...);          // plain path
 *   }
 *
 * where DAT_382e9954 is the r_UseAlphaBlend CVar (default 1, registered in
 * CryRender-device-targeted.c), param_4 is a pass/technique index and
 * param_6 is the batch callback.
 *
 * This C is the parity oracle for the Rust port in
 * cryoxide_core::render_state. It is a RECONSTRUCTION of the pseudo-C, not
 * the original source: parity C<->Rust does not by itself prove parity with
 * the shipped engine.
 */
#include <stdio.h>

/* Returns 1 when the alpha-blended draw helper is selected. */
int alpha_path_selected(int pass, int use_alpha_blend, int callback_is_default, int sorted_submission)
{
    if (sorted_submission == 0 || callback_is_default == 0) {
        return 0;
    }
    if (pass != 6) {
        return 1;
    }
    return use_alpha_blend != 0;
}

int main(void)
{
    const int passes[] = {0, 5, 6, 7};
    int i;
    for (i = 0; i < 4; i++) {
        int u, c, s;
        for (u = 0; u < 2; u++) {
            for (c = 0; c < 2; c++) {
                for (s = 0; s < 2; s++) {
                    printf("%d %d %d %d %d\n", passes[i], u, c, s,
                           alpha_path_selected(passes[i], u, c, s));
                }
            }
        }
    }
    return 0;
}
