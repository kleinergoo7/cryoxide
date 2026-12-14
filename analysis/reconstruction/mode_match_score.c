/*
 * Reconstructed from the Ghidra pseudo-C of CryRenderD3D10.dll
 * FUN_381c6650 (mode match) and FUN_381c6860 (mode score)
 * (authorized extracted binary; see /tmp/opencode/decompiled/
 * modehelpers-decompiled.c).
 *
 * The original walks DXGI adapter/output/mode-list structures. Here the
 * same fields are supplied as plain arrays:
 *   res[]  - display modes: width, height, refresh numerator/denominator
 *            (the original entry is 0x1c bytes; these are the fields read)
 *   fmt[]  - (format id, max value) list used by the format-membership test
 *   m[]    - the candidate mode's words 0..4
 *   req[]  - the requested 28-word descriptor
 *   flags[]- the 17-word selector flags
 *
 * Float constants were read from the DLL's .rdata:
 *   fabs mask 0x7fffffff, refresh tolerance 0.1,
 *   score bonuses 1000/100/10/1, format base 0.9, per-bit penalty 0.2.
 *
 * This C is the parity oracle for the Rust port in
 * cryoxide_core::swapchain. It is a RECONSTRUCTION: parity C<->Rust does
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
    unsigned req[28];
    unsigned flags[17];
    Entry res[RES_MAX];
    int res_count;
    unsigned fmt[FMT_MAX][2];
    int fmt_count;
} In;

static float fabs_(float v)
{
    unsigned u;
    memcpy(&u, &v, 4);
    u &= 0x7fffffffu;
    memcpy(&v, &u, 4);
    return v;
}

static int ratio_close(unsigned num, unsigned den, float target)
{
    return fabs_((float)num / (float)den - target) < 0.1f;
}

/* ---- FUN_381c6650: does the candidate mode satisfy the requested fields? ---- */
static int matches(const In *in)
{
    const unsigned *m = in->m, *r = in->req, *fl = in->flags;
    int i, found;
    if (fl[1] == 1 && m[0] != r[0]) return 0;
    if (fl[3] == 1 && m[1] != r[1]) return 0;
    if (fl[4] == 1 && m[3] != r[0x12]) return 0;
    if (fl[2] == 1 && m[4] != r[2]) return 0;
    if (fl[7] == 1) {
        found = 0;
        for (i = 0; i < in->res_count; i++)
            if (in->res[i].w == r[4] && in->res[i].h == r[5]) found = 1;
        if (!found) return 0;
    }
    if (fl[8] == 1 && m[2] != r[8]) return 0;
    if (fl[10] == 1) {
        found = 0;
        for (i = 0; i < in->fmt_count; i++)
            if (in->fmt[i][0] == r[0xb] && r[0xc] < in->fmt[i][1]) { found = 1; break; }
        if (!found) return 0;
    }
    if (fl[15] == 1) {
        float target = (float)r[6] / (float)r[7];
        found = 0;
        for (i = 0; i < in->res_count; i++)
            if (ratio_close(in->res[i].num, in->res[i].den, target)) found = 1;
        if (!found) return 0;
    }
    return 1;
}

/* Format code -> bit depth, from the two switch tables. */
static int bitdepth(unsigned code)
{
    switch (code) {
    case 1: case 2: case 3: case 4: case 5: case 6: case 7: case 8:
        return 0x20;
    case 9: case 10: case 0xb: case 0xc: case 0xd: case 0xe:
        return 0x10;
    case 0x17: case 0x18: case 0x19:
        return 10;
    case 0x1b: case 0x1c: case 0x1d: case 0x1e: case 0x1f: case 0x20:
        return 8;
    case 0x55: case 0x56:
        return 5;
    default:
        return 0;
    }
}

/* ---- FUN_381c6860: score how well the mode matches the request ---- */
static float score(const In *in)
{
    const unsigned *m = in->m, *r = in->req;
    float s = 0.0f, f, target;
    int i, found, diff;
    if (m[0] == r[0]) s += 1000.0f;
    if (m[1] == r[1]) s += 100.0f;
    if (m[1] == 1) s += 0.1f;
    if (m[3] == r[0x12]) s += 10.0f;
    found = 0;
    for (i = 0; i < in->res_count; i++)
        if (in->res[i].w == r[4] && in->res[i].h == r[5]) found = 1;
    if (in->res_count > 0 && found) s += 1.0f;
    f = 1.0f;
    if (m[2] != r[8]) {
        diff = bitdepth(m[2]) - bitdepth(r[8]);
        if (diff < 0) diff = -diff;
        f = 0.9f - (float)diff * 0.2f;
        if (f <= 0.0f) f = 0.0f;
    }
    s += f;
    for (i = 0; i < in->fmt_count; i++)
        if (in->fmt[i][0] == r[0xb] && r[0xc] < in->fmt[i][1]) { s += 1.0f; break; }
    target = (float)r[6] / (float)r[7];
    for (i = 0; i < in->res_count; i++)
        if (ratio_close(in->res[i].num, in->res[i].den, target)) { s += 1.0f; break; }
    return s;
}

/* ---- FUN_381c8f80: select the best matching mode over adapters ---- */
#define AD_MAX 3
#define MODES_MAX 3

typedef struct {
    unsigned m[5];
    Entry res[RES_MAX];
    int res_count;
    unsigned fmt[FMT_MAX][2];
    int fmt_count;
} Cand;

/* Returns 1 when a mode was selected; out gets its 5 words. */
static int select_best(const Cand ads[][MODES_MAX], const int *ad_counts, int ad_count,
                       const unsigned req[28], const unsigned sreq[28], const unsigned fl[17],
                       unsigned out[5])
{
    float best = -1.0f; /* DAT_3824cfdc */
    int found = 0, a, mi;
    for (a = 0; a < ad_count; a++) {
        for (mi = 0; mi < ad_counts[a]; mi++) {
            const Cand *c = &ads[a][mi];
            In tmp;
            float sc;
            memset(&tmp, 0, sizeof tmp);
            memcpy(tmp.m, c->m, sizeof tmp.m);
            memcpy(tmp.req, req, sizeof tmp.req);
            memcpy(tmp.flags, fl, sizeof tmp.flags);
            memcpy(tmp.res, c->res, sizeof(Entry) * c->res_count);
            tmp.res_count = c->res_count;
            memcpy(tmp.fmt, c->fmt, sizeof(unsigned) * 2 * c->fmt_count);
            tmp.fmt_count = c->fmt_count;
            if (!matches(&tmp)) continue;
            memcpy(tmp.req, sreq, sizeof tmp.req);
            sc = score(&tmp);
            if (best < sc) {
                best = sc;
                found = 1;
                memcpy(out, c->m, 5 * sizeof(unsigned));
            }
        }
    }
    return found;
}

/* ---- deterministic random cases (mirrored by the Rust test) ---- */
static unsigned long long rng_state = 0x0f0e0d0c0b0a0908ULL;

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

static void fill_random(In *in)
{
    int i;
    for (i = 0; i < 5; i++) in->m[i] = rnd() & 0xffff;
    for (i = 0; i < 28; i++) in->req[i] = rnd() & 0xffff;
    in->req[7] = (rnd() & 0xffff) | 1;      /* refresh denominator non-zero */
    in->req[8] = (unsigned[]){0, 5, 0xe, 0x18, 0x1d, 0x56, 0x99}[rnd() % 7];
    for (i = 0; i < 17; i++) in->flags[i] = rnd() & 1;
    in->res_count = (int)(rnd() % (RES_MAX + 1));
    for (i = 0; i < in->res_count; i++) {
        in->res[i].w = rnd() & 0xffff;
        in->res[i].h = rnd() & 0xffff;
        in->res[i].num = rnd() & 0xffff;
        in->res[i].den = (rnd() & 0xffff) | 1;
    }
    in->fmt_count = (int)(rnd() % (FMT_MAX + 1));
    for (i = 0; i < in->fmt_count; i++) {
        in->fmt[i][0] = rnd() & 0xffff;
        in->fmt[i][1] = rnd();
    }
}

int main(void)
{
    In in;
    unsigned long long hm = 14695981039346656037ULL;
    unsigned long long hs = 14695981039346656037ULL;
    int it, i;

    memset(&in, 0, sizeof in);
    for (i = 0; i < 5; i++) in.m[i] = (unsigned)(0x200 + i);
    for (i = 0; i < 28; i++) in.req[i] = (unsigned)(0x300 + i);
    in.req[7] = 2;
    in.res_count = 2;
    in.res[0] = (Entry){0x100, 0x101, 0x102, 0x103};
    in.res[1] = (Entry){0x304, 0x305, 0x306, 1};
    in.fmt_count = 1;
    in.fmt[0][0] = 0x30b;
    in.fmt[0][1] = 0xffffffffu;
    printf("base (no flags): match=%d score=%08x\n", matches(&in), *(unsigned *)&(float){(float)score(&in)});
    for (i = 0; i < 17; i++) in.flags[i] = 1;
    printf("base (all flags): match=%d\n", matches(&in));

    for (it = 0; it < 2000; it++) {
        float sc;
        fill_random(&in);
        hm = fnv(hm, (unsigned)matches(&in));
        sc = score(&in);
        hs = fnv(hs, *(unsigned *)&sc);
    }
    printf("match digest: %016llx\n", hm);
    printf("score digest: %016llx\n", hs);

    /* --- selection loop (FUN_381c8f80) --- */
    {
        unsigned long long hsel = 14695981039346656037ULL;
        int a, mi, j;
        for (it = 0; it < 500; it++) {
            Cand ads[AD_MAX][MODES_MAX];
            int ad_counts[AD_MAX];
            unsigned req[28], sreq[28], fl[17], out[5];
            int ad_count = (int)(rnd() % (AD_MAX + 1));
            int found;
            memset(ads, 0, sizeof ads);
            for (a = 0; a < ad_count; a++) {
                ad_counts[a] = (int)(rnd() % (MODES_MAX + 1));
                for (mi = 0; mi < ad_counts[a]; mi++) {
                    Cand *c = &ads[a][mi];
                    for (j = 0; j < 5; j++) c->m[j] = rnd() & 0xffff;
                    c->res_count = (int)(rnd() % (RES_MAX + 1));
                    for (j = 0; j < c->res_count; j++) {
                        c->res[j].w = rnd() & 0xffff;
                        c->res[j].h = rnd() & 0xffff;
                        c->res[j].num = rnd() & 0xffff;
                        c->res[j].den = (rnd() & 0xffff) | 1;
                    }
                    c->fmt_count = (int)(rnd() % (FMT_MAX + 1));
                    for (j = 0; j < c->fmt_count; j++) {
                        c->fmt[j][0] = rnd() & 0xffff;
                        c->fmt[j][1] = rnd();
                    }
                }
            }
            for (j = 0; j < 28; j++) req[j] = rnd() & 0xffff;
            req[7] = (rnd() & 0xffff) | 1;
            req[8] = (unsigned[]){0, 5, 0xe, 0x18, 0x1d, 0x56, 0x99}[rnd() % 7];
            for (j = 0; j < 28; j++) sreq[j] = rnd() & 0xffff;
            sreq[7] = (rnd() & 0xffff) | 1;
            for (j = 0; j < 17; j++) fl[j] = rnd() & 1;
            /* Per-candidate trace then the selection result. */
            for (a = 0; a < ad_count; a++) {
                for (mi = 0; mi < ad_counts[a]; mi++) {
                    Cand *c = &ads[a][mi];
                    In tmp;
                    float sc;
                    memset(&tmp, 0, sizeof tmp);
                    memcpy(tmp.m, c->m, sizeof tmp.m);
                    memcpy(tmp.req, req, sizeof tmp.req);
                    memcpy(tmp.flags, fl, sizeof tmp.flags);
                    memcpy(tmp.res, c->res, sizeof(Entry) * c->res_count);
                    tmp.res_count = c->res_count;
                    memcpy(tmp.fmt, c->fmt, sizeof(unsigned) * 2 * c->fmt_count);
                    tmp.fmt_count = c->fmt_count;
                    hsel = fnv(hsel, (unsigned)matches(&tmp));
                    memcpy(tmp.req, sreq, sizeof tmp.req);
                    sc = score(&tmp);
                    hsel = fnv(hsel, *(unsigned *)&sc);
                }
            }
            found = select_best(ads, ad_counts, ad_count, req, sreq, fl, out);
            for (j = 0; j < 5; j++) hsel = fnv(hsel, found ? out[j] : 0xffffffffu);
            hsel = fnv(hsel, (unsigned)found);
        }
        printf("select digest: %016llx\n", hsel);
    }
    return 0;
}
