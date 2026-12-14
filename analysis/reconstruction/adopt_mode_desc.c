/*
 * Reconstructed from the Ghidra pseudo-C of CryRenderD3D10.dll FUN_381c86c0
 * (authorized extracted binary; see /tmp/opencode/decompiled/modesel-decompiled.c
 * and analysis/decompilation/).
 *
 * FUN_381c86c0(out, requested, flags) zeroes the 28-word output descriptor,
 * seeds a display-mode struct (FUN_381c84f0: current desktop width/height,
 * refresh 0, format 1, interval 0x1c, 0, 0), then copies each field from the
 * requested descriptor only when the corresponding flags word is non-zero,
 * otherwise installing the reference default for that field.
 *
 * This C is the parity oracle for the Rust port
 * (cryoxide_core::swapchain::adopt_mode_desc). It is a RECONSTRUCTION of the
 * pseudo-C, not the original source: parity C<->Rust does not by itself
 * prove parity with the shipped engine.
 */
#include <stdio.h>
#include <string.h>

typedef struct {
    unsigned w, h, refresh, fmt, interval, p5, p6;
} Display;

typedef struct {
    unsigned f[17];
} Flags;

static void adopt(const Display *d, const unsigned req[28], const Flags *fl, unsigned out[28])
{
    unsigned local_28 = d->w;
    unsigned local_24 = d->h;
    unsigned local_18 = d->interval;

    memset(out, 0, 28 * sizeof(unsigned));
    if (fl->f[1] == 0) out[0] = 0; else out[0] = req[0];
    if (fl->f[3] == 0) out[1] = 0; else out[1] = req[1];
    if (fl->f[4] == 0) out[0x12] = 1; else out[0x12] = req[0x12];
    if (fl->f[2] == 0) out[2] = 0; else out[2] = req[2];
    out[0x16] = 0;
    if (fl->f[7] == 0) {
        if (out[0x12] != 0) {
            out[4] = 0x280;
            out[5] = 0x1e0;
            goto after_wh;
        }
        out[4] = local_28;
    } else {
        out[4] = req[4];
        local_24 = req[5];
    }
    out[5] = local_24;
after_wh:
    if (fl->f[8] != 0) local_18 = req[8];
    out[8] = local_18;
    out[0xd] = 0x20;
    if (fl->f[9] == 0) out[0xe] = 2; else out[0xe] = req[0xe];
    if (fl->f[10] == 0) { out[0xb] = 0; out[0xc] = 0; }
    else { out[0xb] = req[0xb]; out[0xc] = req[0xc]; }
    if (fl->f[11] == 0) out[0x13] = 0; else out[0x13] = req[0x13];
    if (fl->f[12] == 0 && fl->f[13] == 0) { out[0x19] = 1; out[0x1a] = 0x28; }
    else { out[0x19] = req[0x19]; out[0x1a] = req[0x1a]; }
    if (fl->f[14] == 0) out[0x18] = 0; else out[0x18] = req[0x18];
    if (fl->f[15] == 0) { out[6] = 0; out[7] = 1; }
    else { out[6] = req[6]; out[7] = req[7]; }
    if (fl->f[16] == 0) { out[0x17] = 1; return; }
    out[0x17] = req[0x17];
}

static unsigned long long rng_state = 0x123456789abcdef0ULL;

static unsigned rnd(void)
{
    rng_state ^= rng_state << 13;
    rng_state ^= rng_state >> 7;
    rng_state ^= rng_state << 17;
    return (unsigned)(rng_state >> 16);
}

static unsigned long long fnv(unsigned long long h, unsigned v)
{
    int i;
    for (i = 0; i < 4; i++) {
        h ^= (v >> (i * 8)) & 0xff;
        h *= 1099511628211ULL;
    }
    return h;
}

static void print_case(const Display *d, const unsigned req[28], const Flags *fl)
{
    unsigned out[28];
    int i;
    adopt(d, req, fl, out);
    for (i = 0; i < 28; i++) printf("%08x ", out[i]);
    printf("\n");
}

int main(void)
{
    unsigned long long h = 14695981039346656037ULL;
    Display d;
    Flags fl;
    unsigned req[28];
    int it, i;

    d.w = 1920; d.h = 1080; d.refresh = 0; d.fmt = 1; d.interval = 0x1c; d.p5 = 0; d.p6 = 0;
    for (i = 0; i < 28; i++) req[i] = (unsigned)(0x100 + i);
    memset(&fl, 0, sizeof fl);
    printf("all-zero flags: ");
    print_case(&d, req, &fl);
    for (i = 0; i < 17; i++) fl.f[i] = 1;
    printf("all-one flags:  ");
    print_case(&d, req, &fl);
    /* Only the 0x12-selector flag set: out[0x12] becomes non-zero and the
       w/h branch installs the 0x280/0x1e0 defaults. */
    memset(&fl, 0, sizeof fl);
    fl.f[4] = 1;
    printf("wh-selector:    ");
    print_case(&d, req, &fl);

    for (it = 0; it < 2000; it++) {
        unsigned out[28];
        for (i = 0; i < 28; i++) req[i] = rnd();
        for (i = 0; i < 17; i++) fl.f[i] = rnd() & 1;
        d.w = rnd() & 0xffff;
        d.h = rnd() & 0xffff;
        d.interval = rnd() & 0xffff;
        adopt(&d, req, &fl, out);
        for (i = 0; i < 28; i++) h = fnv(h, out[i]);
    }
    printf("random digest: %016llx\n", h);
    return 0;
}
