/*
 * Reconstructed from the Ghidra pseudo-C of CryRenderD3D10.dll
 * FUN_381c8890 (post-selection mode-descriptor fill) and FUN_381c6de0
 * (closest display-mode pick) (authorized extracted binary; see
 * /tmp/opencode/decompiled/modehelpers-decompiled.c and
 * modefill-decompiled.c).
 *
 * Modeled inputs replace the live DXGI/CryEngine objects:
 *   mode   - candidate mode object: words 0..4, its resolution list
 *            (width, height, refresh num/den), its format list
 *            (id, max) and word 0xd (sample count at +0x34)
 *   req    - requested 28-word descriptor
 *   flags  - 17-word selector flags
 *   disp   - current desktop width/height (FUN_381c84f0 probe)
 *   win/full - the two window handles returned by FUN_381bee90 /
 *              FUN_381bef60 for mode word 3 == 0 / != 0
 *
 * DELIBERATE CORRECTION (never reproduces undefined behavior): the
 * original copies uninitialized stack words in FUN_381c6de0's fallback
 * and reads local_88 when the 0x3c flag is neither 1 nor 2. This
 * reconstruction zeroes the unmodeled words and always seeds local_88
 * from the requested refresh.
 *
 * Float constants from .rdata: fabs mask 0x7fffffff, tolerance 0.1,
 * initial best refresh diff 100000.0f (DAT_3824e344).
 *
 * This C is the parity oracle for the Rust port; parity C<->Rust does
 * not by itself prove parity with the shipped engine.
 */
#include <stdio.h>
#include <string.h>

#define RES_MAX 6
#define FMT_MAX 6

typedef struct {
    unsigned w, h, num, den;
} Entry;

typedef struct {
    unsigned m[5];
    Entry res[RES_MAX];
    int res_count;
    unsigned fmt[FMT_MAX][2];
    int fmt_count;
    unsigned sample;   /* word 0xd of the first mode entry */
} Mode;

typedef struct {
    Mode mode;
    unsigned req[28];
    unsigned flags[17];
    unsigned disp_w, disp_h;
    unsigned long long win, full;
} In;

static int iabs(int v)
{
    unsigned u = (unsigned)v;
    unsigned s = (unsigned)(v >> 31);
    return (int)((u ^ s) - s);
}

static void resolve_closest(const Mode *m, int want_w, int want_h, int *out_w, int *out_h)
{
    int best = 100000, bw = 0, bh = 0, i;
    if ((int)m->m[3] != 0) {          /* param_1 + 0xc */
        *out_w = want_w;
        *out_h = want_h;
        return;
    }
    for (i = 0; i < m->res_count; i++) {
        int dist = iabs((int)(m->res[i].w - (unsigned)want_w)) +
                   iabs((int)(m->res[i].h - (unsigned)want_h));
        if (dist < best) {
            bw = (int)m->res[i].w;
            bh = (int)m->res[i].h;
            best = dist;
            if (dist == 0) break;
        }
    }
    if (bw == 0) {                   /* reference returns 0x80004005 */
        *out_w = want_w;
        *out_h = want_h;
    } else {
        *out_w = bw;
        *out_h = bh;
    }
}

static void fill(const In *in, unsigned out[28])
{
    const Mode *mo = &in->mode;
    const unsigned *r = in->req, *fl = in->flags;
    int i, w, h, iVar12, uVar18, iVar13, local_c4;
    int uVar1, local_c8, uVar20;
    unsigned long long uVar11 = 0x100000000ULL;

    if (fl[7] == 1) {
        h = (int)r[5];
        w = (int)r[4];
    } else if (fl[7] == 2) {
        w = (int)r[4];
        h = (int)r[5];
    } else {
        int want_w = (mo->m[3] == 0) ? (int)in->disp_w : 0x280;
        int want_h = (mo->m[3] == 0) ? (int)in->disp_h : 0x1e0;
        resolve_closest(mo, want_w, want_h, &w, &h);
    }
    if (fl[9] == 1) local_c4 = (int)r[0xe];
    else if (fl[9] == 0) local_c4 = 2;
    else if (r[0xe] < 4) local_c4 = (r[0xe] == 0) ? 1 : (int)r[0xe];
    else local_c4 = 3;

    iVar12 = 1;
    uVar18 = 0;
    if (r[0x13] == 0) {
        if (fl[10] == 1) {
            iVar12 = (int)r[0xb];
            uVar18 = (int)r[0xc];
        } else if (fl[10] == 2) {
            for (i = 0; i < mo->fmt_count; i++) {
                unsigned a = mo->fmt[i][0], b = mo->fmt[i][1];
                if (iabs((int)(a - r[0xb])) < iabs((int)((unsigned)iVar12 - r[0xb]))) {
                    iVar12 = (int)a;
                    uVar18 = (int)r[0xc];
                    if (b - 1U < r[0xc]) uVar18 = (int)(b - 1U);
                }
            }
        }
    }
    if (fl[11] == 1) iVar13 = (int)r[0x13];
    else if (fl[11] == 0) iVar13 = 0;
    else iVar13 = (r[0x13] != 0 && r[0x13] != 1) ? 0 : (int)r[0x13];

    if (fl[12] == 0 && fl[13] == 0) { uVar1 = 1; local_c8 = 0x28; }
    else { uVar1 = (int)r[0x19]; local_c8 = (int)r[0x1a]; }

    if (mo->m[3] == 0) {
        if (fl[15] == 1) {
            uVar11 = (unsigned long long)r[6] | ((unsigned long long)r[7] << 32);
        } else {
            unsigned long long local_88 = (unsigned long long)r[6] | ((unsigned long long)r[7] << 32);
            float target = (float)(unsigned)local_88 / (float)(unsigned)(local_88 >> 32);
            float best = 100000.0f; /* DAT_3824e344 */
            unsigned long long best_v = 0x100000000ULL;
            for (i = 0; i < mo->res_count; i++) {
                if ((int)mo->res[i].h == h && (int)mo->res[i].w == w) {
                    float ratio = (float)mo->res[i].num / (float)mo->res[i].den;
                    float diff;
                    unsigned bits;
                    float raw = ratio - target;
                    memcpy(&bits, &raw, 4);
                    bits &= 0x7fffffffu;
                    memcpy(&diff, &bits, 4);
                    if (diff < best) {
                        best_v = (unsigned long long)mo->res[i].num | ((unsigned long long)mo->res[i].den << 32);
                        best = diff;
                        if (diff < 0.1f) break;
                    }
                }
            }
            uVar11 = best_v;
        }
    }
    uVar20 = (fl[16] != 0) ? (int)r[0x17] : 1;

    memset(out, 0, 28 * sizeof(unsigned));
    out[0] = mo->m[0];
    out[1] = mo->m[1];
    out[4] = (unsigned)w;
    out[5] = (unsigned)h;
    out[8] = mo->m[2];
    out[0xb] = (unsigned)iVar12;
    out[0xc] = (unsigned)uVar18;
    out[0x13] = (unsigned)iVar13;
    out[0xd] = mo->sample | 0x20;
    out[0xe] = (unsigned)local_c4;
    {
        unsigned long long handle = (mo->m[3] == 0) ? in->win : in->full;
        out[0x10] = (unsigned)handle;
        out[0x11] = (unsigned)(handle >> 32);
    }
    out[0x16] |= 1;
    out[6] = (unsigned)uVar11;
    out[7] = (unsigned)(uVar11 >> 32);
    out[0x12] = mo->m[3];
    out[0x17] = (unsigned)uVar20;
    out[0x19] = (unsigned)uVar1;
    out[0x1a] = (unsigned)local_c8;
}

/* ---- deterministic random cases (mirrored by the Rust test) ---- */
static unsigned long long rng_state = 0x0102030405060708ULL;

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

int main(void)
{
    unsigned long long h = 14695981039346656037ULL;
    In in;
    int it, i, j;

    for (it = 0; it < 500; it++) {
        unsigned out[28];
        memset(&in, 0, sizeof in);
        for (i = 0; i < 5; i++) in.mode.m[i] = rnd() & 0xffff;
        in.mode.res_count = (int)(rnd() % (RES_MAX + 1));
        for (i = 0; i < in.mode.res_count; i++) {
            in.mode.res[i].w = rnd() & 0xffff;
            in.mode.res[i].h = rnd() & 0xffff;
            in.mode.res[i].num = rnd() & 0xffff;
            in.mode.res[i].den = (rnd() & 0xffff) | 1;
        }
        in.mode.fmt_count = (int)(rnd() % (FMT_MAX + 1));
        for (i = 0; i < in.mode.fmt_count; i++) {
            in.mode.fmt[i][0] = rnd() & 0xffff;
            in.mode.fmt[i][1] = rnd();
        }
        in.mode.sample = rnd();
        for (i = 0; i < 28; i++) in.req[i] = rnd() & 0xffff;
        in.req[7] = (rnd() & 0xffff) | 1;
        for (i = 0; i < 17; i++) in.flags[i] = rnd() % 3;
        in.disp_w = rnd() & 0xffff;
        in.disp_h = rnd() & 0xffff;
        {
            unsigned long long hi = rnd(), lo = rnd();
            in.win = (hi << 32) | lo;
            hi = rnd();
            lo = rnd();
            in.full = (hi << 32) | lo;
        }
        fill(&in, out);
        for (j = 0; j < 28; j++) h = fnv(h, out[j]);
    }
    printf("fill digest: %016llx\n", h);
    return 0;
}
