/* 404Next drums: the two sections of pythonic's voice that the PO-32's 21 numbers can't hold, played live.

   Metal (struct mt): six free-running squares into two band-passes, each driven and under its own decay, then a
   high-pass. It adds to a classic voice, before its shaper. The same sums as pythonic's, sample for sample.

   A section (struct ps): up to 96 decaying partials and 32 bands of noise, in place of the classic voice. The
   partials are pythonic's: a resonator each, two multiplications a sample. Its noise is 32 bands of eight filters
   each under its own decay: 256 filters a sample are far too many here. So the bands are mixed beforehand into four
   loops, once for each sound (px_step, a little at a time), and only the loops' four levels move while it plays. The
   levels and the mix are fitted to the bands' own power over time (src/tools/make_extra.py).

   Everything is on the voices' 4-sample blocks, and runs on the host for the tests. */
#ifndef DRUM_EXTRA_H
#define DRUM_EXTRA_H
#include "dmath.h"

#define PS_MAX    96
#define PS_LOOPS  4
#define PS_BANDS  32
#define PS_KNOTS  28
#define PS_UNIT   5000.0f                        /* a loop's level: 1 rms, 16 bits hold 6.5 times that */
#define DX_RELEASE (4.0f * 100.0f / 44100.0f)    /* a block's part of 10 ms */

/* ------------------------------------------------------------------ what a sound is (extra_kit.h) */

struct mt_sound { float hz[6], f1, t1, l1, q1, f2, t2, l2, q2, curve, drive, hp, vel, split; };   /* t: samples to -60 dB */

struct ps_partial { unsigned short f, d; short a, ph; unsigned short life; };
/* f: 1/6000 octave from 20 Hz; d: 1/3000 octave from 4 samples, to 1/e; a: 1/256 dB; ph: 2^-16 turns; life: in 16
   blocks. The longest lived come first. */
#define PS_HZ0    (20.0f / 44100.0f)

struct ps_sound {
    const struct ps_partial *p;
    unsigned char np, loops, lg, gentle;         /* 2^lg samples a loop; gentle: its bands fall 24 dB an octave, not 48 */
    float gain, ngain, vel;                      /* of the section, of its noise; what velocity does, 0..2 */
    float rise, cut, fade;                       /* blocks; 0: none */
    unsigned char env[PS_LOOPS][PS_KNOTS];       /* half dB under ngain, at the blocks of ps_at; 255: silent */
    unsigned char mix[PS_LOOPS][PS_BANDS];       /* half dB: each band's part in a loop; 255: none */
};
/* The blocks where the levels are given: between them they go straight in dB, after the last one as over the three
   stretches before it, and never up. */
static const unsigned short ps_at[PS_KNOTS] = { 0, 1, 2, 3, 4, 6, 8, 11, 16, 23, 33, 47, 68, 98, 141, 203, 292, 420, 605, 871,
                                                1255, 1807, 2602, 3747, 5396, 7770, 11189, 16112 };

/* One of the two, and the drum's own 21 numbers: metal adds to that voice, a section takes its level. */
struct dx_sound { const struct mt_sound *mt; const struct ps_sound *ps; unsigned short n[21]; };

/* 2^x, one copy for what runs at a hit or now and then: inlined everywhere it would not fit in the plugin's memory. */
static __attribute__((noinline)) float de_exp2(float x) { return dm_exp2(x); }
DM_INLINE float de_exp10(float x) { return de_exp2(x * DM_LOG2_10); }
DM_INLINE float de_exp(float x) { return de_exp2(x * DM_LOG2_E); }

DM_INLINE float dx_velg(float vel, float sens) {              /* as voice.h's dv_velg */
    float x = dm_max(0.0f, 1.0f - (1.0f - (vel - 1.0f) * (1.0f / 126.0f)) * sens);
    return x * dm_exp(x * 4.259782314f - 4.259782314f);
}

/* ------------------------------------------------------------------ metal */

struct mt {
    u32 inc[6], ph[6], seed;
    float rinc[6];                               /* 1 / inc */
    float b1, a11, a12, b2, a21, a22, bh, ah1, ah2;
    float z[6];
    float dc[2], ls[2], lvl[2], curve, drive, keep;           /* a block's decay; keep: 1 - split */
    float zs, z0, t0, k;                         /* the drive: k (tanh at zs u + z0 of the table, less t0) */
    float x[2], l[2], vel, sens;                 /* sens: what velocity does, 0..2 */
    unsigned char st;                            /* 0 off, 1 on, 2 released */
};
#define MT_DUTY  2104533975u                     /* 0.49 of a turn */
#define MT_BIAS  0.35f
#define MT_KNEE  3.0f

DM_INLINE void mt_rbj(float f, float q, float *c, float *al, float *ia) {
    float w = dm_clamp(f, 1e-5f, 0.45f);
    *c = dm_sin1(w < 0.25f ? w + 0.25f : w - 0.75f);          /* cos(2 pi w) */
    *al = dm_sin1(w) / (2.0f * q);
    *ia = 1.0f / (1.0f + *al);
}
/* tanh over -5..5, z in eighths from -5: from the nearest eighth's, two terms of its series. Within 0.0001. */
#define MT_TAB 80
static float mt_tab[MT_TAB + 1];
static void mt_table(void) {
    int i;
    for (i = 0; i <= MT_TAB; i++) mt_tab[i] = 1.0f - 2.0f / (dm_exp((float)(i - MT_TAB / 2) * 0.25f) + 1.0f);
}
DM_INLINE float mt_tanh(float z) {
    int i;
    float t;
    z = dm_clamp(z, 0.0f, (float)MT_TAB);
    i = (int)(z + 0.5f);
    t = mt_tab[i];
    z = (z - (float)i) * 0.125f;
    return t + z * (1.0f - t * t) * (1.0f - z * t);
}

/* Between two sounds, m of the way: frequencies by their ratio, the rest straight, as pythonic's morph. */
static __attribute__((noinline)) float mt_ratio(float a, float b, float m) { return a > 0.0f && b > 0.0f ? a * de_exp2(m * dm_log2(b / a)) : a + (b - a) * m; }
static __attribute__((noinline)) void mt_blend(struct mt_sound *o, const struct mt_sound *a, const struct mt_sound *b, float m) {
    const float *x = (const float *)a, *y = (const float *)b;
    float *z = (float *)o;
    int i;
    for (i = 0; i < (int)(sizeof *o / sizeof *z); i++) z[i] = m <= 0.0f ? x[i] : m >= 1.0f ? y[i] : x[i] + (y[i] - x[i]) * m;
    if (m <= 0.0f || m >= 1.0f) return;
    for (i = 0; i < 6; i++) o->hz[i] = mt_ratio(a->hz[i], b->hz[i], m);
    o->f1 = mt_ratio(a->f1, b->f1, m);
    o->f2 = mt_ratio(a->f2, b->f2, m);
    o->hp = mt_ratio(a->hp, b->hp, m);
}

/* ratio: of its pitch; len: of its decays. */
static __attribute__((noinline)) void mt_derive(struct mt *m, const struct mt_sound *s, float ratio, float len) {
    float c, al, ia, w;
    int i;
    for (i = 0; i < 6; i++) {
        w = dm_min(s->hz[i] * ratio * (1.0f / 44100.0f), 0.24f);
        m->inc[i] = w > 0.0f ? dm_turns(w) : 0;
        m->rinc[i] = w > 0.0f ? 1.0f / (w * DM_TURN) : 0.0f;
    }
    mt_rbj(s->f1 * ratio * (1.0f / 44100.0f), s->q1, &c, &al, &ia);
    m->b1 = al * ia; m->a11 = -2.0f * c * ia; m->a12 = (1.0f - al) * ia;
    mt_rbj(s->f2 * ratio * (1.0f / 44100.0f), s->q2, &c, &al, &ia);
    m->b2 = al * ia; m->a21 = -2.0f * c * ia; m->a22 = (1.0f - al) * ia;
    mt_rbj(s->hp * ratio * (1.0f / 44100.0f), 0.70710678f, &c, &al, &ia);
    m->bh = (1.0f + c) * 0.5f * ia; m->ah1 = -2.0f * c * ia; m->ah2 = (1.0f - al) * ia;
    m->sens = s->vel;
    w = 1.0f / (s->t1 * len);
    m->dc[0] = de_exp2(-39.86313714f * w); m->ls[0] = 4.0f * w;                               /* 4 log2(1000) */
    w = 1.0f / (s->t2 * len);
    m->dc[1] = de_exp2(-39.86313714f * w); m->ls[1] = 4.0f * w;
    m->lvl[0] = s->l1 * 0.6f; m->lvl[1] = s->l2 * 0.6f;
    m->curve = s->curve; m->drive = w = 20.0f * s->drive; m->keep = 1.0f - s->split;
    if (w != 0.0f) {
        m->zs = w * (8.0f / MT_KNEE);
        m->z0 = w * (8.0f * MT_BIAS) + MT_TAB / 2;
        m->t0 = mt_tanh(m->z0);
        m->k = MT_KNEE / w;
    }
}
static void mt_start(struct mt *m, float vel) {
    int i, j;
    for (i = 0; i < 6; i++) {                                 /* free-running; copies of a note are one oscillator */
        dm_noise(&m->seed);
        m->ph[i] = m->seed;
        for (j = 0; j < i; j++) if (m->inc[i] == m->inc[j]) { m->ph[i] = m->ph[j]; break; }
    }
    m->x[0] = m->x[1] = m->l[0] = m->l[1] = 1.0f;
    m->vel = dx_velg(vel, m->sens);
    m->st = 1;
}
DM_INLINE void mt_release(struct mt *m) { if (m->st == 1) m->st = 2; }

/* Adds a square's four samples to o, or its level to *flat when no edge is near. */
DM_INLINE void mt_square(struct mt *m, int i, float *o, float *flat) {
    u32 d = m->inc[i], p = m->ph[i], q;
    float v, t, r = m->rinc[i];
    int k;
    m->ph[i] = p + 4 * d;
    if (p < MT_DUTY) { if (p >= d && MT_DUTY - p >= 4 * d) { *flat += 1.0f; return; } }
    else if (p - MT_DUTY >= d && 0u - p > 4 * d) { *flat -= 1.0f; return; }
    for (k = 0; k < 4; k++, p += d) {
        v = p < MT_DUTY ? 1.0f : -1.0f;
        if (p < d) { t = (float)(int)p * r; v += t + t - t * t - 1.0f; }
        else if (0u - p < d) { t = -(float)(int)(0u - p) * r; v += t * t + t + t + 1.0f; }
        q = p - MT_DUTY;
        if (q < d) { t = (float)(int)q * r; v -= t + t - t * t - 1.0f; }
        else if (0u - q < d) { t = -(float)(int)(0u - q) * r; v -= t * t + t + t + 1.0f; }
        o[k] += v;
    }
}

/* A band: its filter, its drive, and its envelope e (at each block's start and the last one's end). Adds to o. */
static void mt_band(const struct mt *m, const float *x, float *o, int nb, float b0, float a1, float a2, float *z, const float *e) {
    float z1 = z[0], z2 = z[1], u, y, g, s, zs = m->zs, z0 = m->z0, t0 = m->t0, k = m->k;
    int b, i;
    for (b = 0; b < nb; b++) {
        g = e[b]; s = (e[b + 1] - g) * 0.25f;
        if (m->drive != 0.0f)
            for (i = 0; i < 4; i++) {
                u = *x++ * b0;
                y = u + z1;
                z1 = z2 - a1 * y;
                z2 = -u - a2 * y;
                *o++ += (mt_tanh(y * zs + z0) - t0) * k * g;
                g += s;
            }
        else
            for (i = 0; i < 4; i++) {
                u = *x++ * b0;
                y = u + z1;
                z1 = z2 - a1 * y;
                z2 = -u - a2 * y;
                *o++ += y * g;
                g += s;
            }
    }
    z[0] = z1; z[1] = z2;
}

/* Its next nb blocks, 8 at most, into o. */
static __attribute__((noinline)) void mt_render(struct mt *m, float *o, int nb) {
    float x1[32], x2[32], e1[9], e2[9], lo[4], hi[4], fl, fh, a, z1, z2, u, y;
    float keep = m->keep, bh = m->bh, ah1 = m->ah1, ah2 = m->ah2, v = m->vel;
    int i, b, k;
    for (b = 0; b < nb; b++) {
        fl = fh = lo[0] = lo[1] = lo[2] = lo[3] = hi[0] = hi[1] = hi[2] = hi[3] = 0.0f;
        for (i = 0; i < 3; i++) if (m->inc[i]) mt_square(m, i, lo, &fl);
        for (; i < 6; i++) if (m->inc[i]) mt_square(m, i, hi, &fh);
        for (i = 0; i < 4; i++) {
            a = lo[i] + fl; u = hi[i] + fh;
            x1[4 * b + i] = a + u * keep;
            x2[4 * b + i] = u + a * keep;
        }
    }
    for (b = 0; ; b++) {
        e1[b] = (m->x[0] + (m->l[0] - m->x[0]) * m->curve) * m->lvl[0];
        e2[b] = (m->x[1] + (m->l[1] - m->x[1]) * m->curve) * m->lvl[1];
        if (b == nb) break;
        for (i = 0; i < 2; i++)
            if (m->st == 1) { m->x[i] *= m->dc[i]; m->l[i] = dm_max(m->l[i] - m->ls[i], 0.0f); }
            else m->x[i] = m->l[i] = dm_max(m->x[i] + (m->l[i] - m->x[i]) * m->curve - DX_RELEASE, 0.0f);
    }
    if (e1[nb] < 1e-5f && e2[nb] < 1e-5f) m->st = 0;
    for (k = 0; k < 4 * nb; k++) o[k] = 0.0f;
    if (m->lvl[0] > 0.0f) mt_band(m, x1, o, nb, m->b1, m->a11, m->a12, m->z, e1);
    if (m->lvl[1] > 0.0f) mt_band(m, x2, o, nb, m->b2, m->a21, m->a22, m->z + 2, e2);
    z1 = m->z[4]; z2 = m->z[5];
    for (k = 0; k < 4 * nb; k++) {
        u = o[k] * bh;
        y = u + z1;
        z1 = z2 - 2.0f * u - ah1 * y;
        z2 = u - ah2 * y;
        o[k] = y * v;
    }
    m->z[4] = z1; m->z[5] = z2;
}

/* ------------------------------------------------------------------ the partials */

/* A decaying cosine from its own past: y[n] = c1 y[n-2] + c2 y[n-4]. The usual y[n-1] and y[n-2] would do, but this way
   the even and the odd samples don't wait for each other, and low notes keep their pitch in single precision.
   y: the last four samples, oldest first. */
struct ps_osc { float c1, c2, y[4]; };
struct ps_ready { struct ps_osc o[PS_MAX]; };                  /* a sound's partials at a hit, worked out beforehand */

struct ps {
    struct ps_osc o[PS_MAX];
    const struct ps_sound *s;
    const short *loop[PS_LOOPS];
    float g[PS_LOOPS], d[PS_LOOPS];              /* the loops' levels, and what a block does to them */
    u32 pos[PS_LOOPS], step;                     /* in the loops: a whole one is 2^32 */
    u32 seed;
    float level;                                 /* at the sound's level */
    float vel, rel, fall;                        /* rel: what is left of a release; fall: of the cut's fade */
    float ratio, to, want;                       /* the pitch, what it is going to, what is asked for; 1: the sound's own */
    float len, lento, lenwant, longest;          /* the same for their decays; the longest they were in this note */
    float nlen, nlenwant;                        /* and for the noise's levels */
    float next, span, cut, fade;                 /* the block of the levels' next knot, and how far from the last; s->cut and s->fade at that length */
    int tuned;                                   /* the partials already there */
    float ahead[4];                              /* the partials' next block, when they went eight samples at a time past the end */
    int t, m, knot;                              /* blocks since the hit; partials left; the levels' next knot */
    unsigned char st, has, thru;                 /* 0 off, 1 on, 2 released; 1: ahead is made; 1: plays through the
                                                    lane's voice, for its shaper and its EQ (dv_render) */
};

DM_INLINE float ps_cos(float w) { w -= (float)(int)(w + (w < 0.0f ? -0.5f : 0.5f)); return dm_sin1(w < 0.25f ? w + 0.25f : w - 0.75f); }
DM_INLINE float ps_w(const struct ps_partial *p) { return PS_HZ0 * de_exp2((float)(int)p->f * (1.0f / 6000.0f)); }

DM_INLINE u32 ps_step(const struct ps_sound *s, float ratio) { return ratio == 1.0f ? 1u << (32 - s->lg) : (u32)(int)(ratio * (float)(1 << (32 - s->lg))); }
/* Its next sample: a cos(2 pi ph); w: turns a sample; q: what a sample does to its level. */
static void ps_osc_set(struct ps_osc *o, float w, float q, float a, float ph) {
    int k;
    if (q == 0.0f) { o->c1 = o->c2 = o->y[0] = o->y[1] = o->y[2] = o->y[3] = 0.0f; return; }
    o->c1 = 2.0f * q * q * ps_cos(2.0f * w);
    o->c2 = -q * q * q * q;
    q = 1.0f / q;
    for (k = 3; k >= 0; k--) { a *= q; ph -= w; o->y[k] = a * ps_cos(ph); }
}
DM_INLINE float ps_q(const struct ps_partial *p, float len) { return de_exp2(-1.442695041f * 0.25f / len * de_exp2((float)(int)p->d * (-1.0f / 3000.0f))); }     /* exp(-1 / decay) */
static void ps_work_out(struct ps_ready *r, const struct ps_sound *s, int i) {
    const struct ps_partial *p = &s->p[i];
    float q = ps_q(p, 1.0f);
    ps_osc_set(&r->o[i], ps_w(p), q, de_exp2((float)(int)p->a * (0.1660964047f / 256.0f)), (float)(int)p->ph * (1.0f / 65536.0f));
}

/* The next n partials go to another pitch or decay, each from where it is: the level and the phase of its last two samples. A few
   at a time, all of them in 128 samples, or 384 for the decay alone: it takes far longer than playing them. */
static __attribute__((noinline)) void ps_retune(struct ps *x, int n) {
    int i, k;
    float w, c, sn, q, a, b, u;
    if (x->to == x->ratio && x->lento == x->len) {
        if (x->want == x->ratio && x->lenwant == x->len) return;
        x->to = x->want;
        x->lento = x->lenwant;
        x->tuned = 0;
        x->step = ps_step(x->s, x->to);
    }
    for (i = x->tuned; n > 0 && i < x->m; i++, n--) {
        struct ps_osc *o = &x->o[i];
        if (o->c2 == 0.0f) continue;
        w = ps_w(&x->s->p[i]);
        if (w * x->to >= 0.45f) { ps_osc_set(o, 0.0f, 0.0f, 0.0f, 0.0f); continue; }
        q = dm_sqrt(dm_sqrt(-o->c2));
        c = ps_cos(w * x->ratio);
        sn = dm_sin1(w * x->ratio);
        a = o->y[3];
        b = (a * c - o->y[2] * q) / dm_max(sn, 1e-5f);        /* a quarter of a turn from it: a sin where a is a cos */
        w *= x->to;
        if (x->lento != x->len) { q = ps_q(&x->s->p[i], x->lento); o->c2 = -q * q * q * q; }
        o->c1 = 2.0f * q * q * ps_cos(2.0f * w);
        c = ps_cos(w); sn = dm_sin1(w);
        q = 1.0f / q;
        for (k = 2; k >= 0; k--) {                            /* back a sample at a time */
            u = (a * c - b * sn) * q;
            b = (b * c + a * sn) * q;
            a = u;
            o->y[k] = a;
        }
    }
    x->tuned = i;
    if (i >= x->m) { x->ratio = x->to; x->len = x->lento; }
}

DM_INLINE float ps_db2(unsigned v) { return (float)(int)v * (-0.5f * 0.1660964047f); }        /* half dB down, as log2 */

/* What a block does to the levels from knot k on, and how long that lasts: nlen times as long where they fall. Where
   they rise it is the bands' filters answering the hit, which takes its own time. */
static __attribute__((noinline)) float ps_slopes(struct ps *x, int k) {
    float n = (float)(ps_at[k + 1] - ps_at[k]), rise = 0.0f;
    int j;
    if (x->nlen != 1.0f) {
        for (j = 0; j < x->s->loops; j++) rise += de_exp2(2.0f * ps_db2(x->s->env[j][k + 1])) - de_exp2(2.0f * ps_db2(x->s->env[j][k]));
        if (rise <= 0.0f) n *= x->nlen;
    }
    for (j = 0; j < x->s->loops; j++) {
        unsigned a = x->s->env[j][k], b = x->s->env[j][k + 1];
        x->d[j] = a == 255 || b == 255 ? 1.0f : de_exp2((float)((int)a - (int)b) * (0.5f * 0.1660964047f) / dm_max(n, 1.0f));
    }
    x->span = n;
    return n;
}
static __attribute__((noinline)) void ps_knot(struct ps *x) {           /* the levels' next stretch begins */
    int k = x->knot, j;
    if (k == PS_KNOTS - 1) {                     /* the last: one stretch alone may rise, and would go on rising */
        for (j = 0; j < x->s->loops; j++) {
            unsigned a = x->s->env[j][k - 3], b = x->s->env[j][k];
            x->d[j] = a >= b || a == 255 || b == 255 ? 1.0f :
                      de_exp2((float)((int)a - (int)b) * (0.5f * 0.1660964047f) / ((float)(ps_at[k] - ps_at[k - 3]) * x->nlen));
        }
        x->knot = PS_KNOTS;
        return;
    }
    for (j = 0; j < x->s->loops; j++) {
        unsigned a = x->s->env[j][k];
        x->g[j] = a == 255 ? 0.0f : x->s->ngain * de_exp2(ps_db2(a));
    }
    x->next += ps_slopes(x, k);
    x->knot = k + 1;
}

/* Asks for decays len times the sound's own, and nlen times for its noise: at once for what sounds, from where it is. */
static __attribute__((noinline)) void ps_lengthen(struct ps *x, float len, float nlen) {
    float r, t = (float)x->t;
    if (x->st && (len != x->lenwant || nlen != x->nlenwant)) {
        r = x->s->np ? len / x->lenwant : nlen / x->nlenwant;                     /* the cut goes with what there is most of */
        x->cut = t + (x->cut - t) * r;
        x->fade *= r;
        x->longest = dm_max(x->longest, len);
        r = x->span;
        x->nlen = nlen;
        x->next = t + (x->next - t) * (ps_slopes(x, x->knot - 1) / r);
    }
    x->lenwant = len; x->nlenwant = nlen;
}

static __attribute__((noinline)) void ps_start(struct ps *x, const struct ps_sound *s, const struct ps_ready *r, const short *loops, float vel) {
    int i, n = 1 << s->lg;
    for (i = 0; i < s->np; i++) x->o[i] = r->o[i];
    x->s = s;
    for (i = 0; i < s->loops; i++) {
        x->loop[i] = loops ? loops + i * n : 0;
        dm_noise(&x->seed);
        x->pos[i] = x->seed & ~(0xFFFFFFFFu >> (s->lg - 2));  /* another part of the loop, on a block */
    }
    x->ratio = x->to = 1.0f;                     /* and on to the one asked for */
    x->step = ps_step(s, 1.0f);
    x->m = s->np;
    x->t = 0;
    x->knot = 0;
    x->next = 0.0f;
    x->len = x->lento = 1.0f;
    x->longest = dm_max(x->lenwant, 1.0f);
    x->nlen = x->nlenwant;
    { float r = s->np ? x->lenwant : x->nlenwant; x->cut = s->cut * r; x->fade = s->fade * r; }
    ps_knot(x);
    x->vel = dx_velg(vel, s->vel) * s->gain;
    x->rel = x->fall = 1.0f;
    x->st = 1;
    x->has = 0;
}
DM_INLINE void ps_release(struct ps *x) { if (x->st == 1) x->st = 2; }

/* Adds the partials' next n samples (a multiple of 4) to t. Eight samples of all of them at a time: the sums stay in
   registers. */
#ifdef __sh__
/* The compiler writes ten instructions where the SH-2A needs three: a product, a product added, a sum, one a cycle, with
   the loads and stores beside them. By hand, then: fr4..fr11 the eight sums, fr0 and fr1 a partial's c1 and c2, fr2,
   fr3, fr12, fr13 its last samples. What needs a result is three instructions after it. */
void ps_eight(struct ps_osc *o, int m, float *t);
__asm__(
    "    .section .text.ps_eight,\"ax\"\n    .align 2\n    .global ps_eight\n"
    "ps_eight:\n"
    "    sts.l   fpscr,@-r15\n    mov.l   2f,r0\n    lds     r0,fpscr\n"
    "    fmov.s  fr12,@-r15\n    fmov.s  fr13,@-r15\n"
    "    fmov.s  @r6+,fr4\n    fmov.s  @r6+,fr5\n    fmov.s  @r6+,fr6\n    fmov.s  @r6+,fr7\n"
    "    fmov.s  @r6+,fr8\n    fmov.s  @r6+,fr9\n    fmov.s  @r6+,fr10\n    fmov.s  @r6+,fr11\n"
    "    .align 2\n"
    "1:  fmov.s  @r4+,fr0\n"
    "    fmov.s  @r4+,fr1\n"
    "    fmov.s  @r4+,fr2\n"
    "    fmov.s  @r4+,fr3\n"
    "    fmul    fr1,fr2\n"
    "    fmov.s  @r4+,fr12\n"
    "    fmul    fr1,fr3\n"
    "    fmov.s  @r4+,fr13\n"
    "    mov     r4,r1\n"
    "    fmac    fr0,fr12,fr2\n"
    "    dt      r5\n"
    "    fmac    fr0,fr13,fr3\n"
    "    fmul    fr1,fr12\n"
    "    fmul    fr1,fr13\n"
    "    fadd    fr2,fr4\n"
    "    fmac    fr0,fr2,fr12\n"
    "    fmac    fr0,fr3,fr13\n"
    "    fadd    fr3,fr5\n"
    "    fmul    fr1,fr2\n"
    "    fmul    fr1,fr3\n"
    "    fadd    fr12,fr6\n"
    "    fmac    fr0,fr12,fr2\n"
    "    fmac    fr0,fr13,fr3\n"
    "    fadd    fr13,fr7\n"
    "    fmul    fr1,fr12\n"
    "    fmul    fr1,fr13\n"
    "    fadd    fr2,fr8\n"
    "    fmac    fr0,fr2,fr12\n"
    "    fmac    fr0,fr3,fr13\n"
    "    fadd    fr3,fr9\n"
    "    fadd    fr12,fr10\n"
    "    fmov.s  fr13,@-r1\n"
    "    fadd    fr13,fr11\n"
    "    fmov.s  fr12,@-r1\n"
    "    fmov.s  fr3,@-r1\n"
    "    bf.s    1b\n"
    "    fmov.s  fr2,@-r1\n"
    "    fmov.s  fr11,@-r6\n    fmov.s  fr10,@-r6\n    fmov.s  fr9,@-r6\n    fmov.s  fr8,@-r6\n"
    "    fmov.s  fr7,@-r6\n    fmov.s  fr6,@-r6\n    fmov.s  fr5,@-r6\n    fmov.s  fr4,@-r6\n"
    "    fmov.s  @r15+,fr13\n    fmov.s  @r15+,fr12\n    lds.l   @r15+,fpscr\n    rts\n    nop\n"
    "    .align 2\n2:  .long   0x00040000\n    .previous\n");
#else
static void ps_eight(struct ps_osc *o, int m, float *t) {
    int k;
    for (; m > 0; m--, o++)
        for (k = 0; k < 8; k++) { o->y[k & 3] = o->c2 * o->y[k & 3] + o->c1 * o->y[(k + 2) & 3]; t[k] += o->y[k & 3]; }
}
#endif
/* The partials' next nb blocks into t, which has room for one more. */
DM_INLINE void ps_partials(struct ps *x, float *t, int nb) {
    int i, k = 0;
    for (i = 0; i < 4 * nb + 4; i++) t[i] = 0.0f;
    if (x->has) {
        for (; k < 4; k++) t[k] = x->ahead[k];
        x->has = 0;
    }
    if (!x->m) return;
    for (; k < 4 * nb; k += 8) ps_eight(x->o, x->m, t + k);
    if (k > 4 * nb) {
        x->has = 1;
        for (i = 0; i < 4; i++) x->ahead[i] = t[4 * nb + i];
    }
}

/* Adds nb blocks of a loop to t, its level going straight from g by s a sample. */
static void ps_loop(struct ps *x, int j, float *t, int nb, float g, float s) {
    int lg = x->s->lg, i, n = 4 * nb;
    u32 q = x->pos[j], one = (1u << lg) - 1;
    const short *l = x->loop[j];
    if (x->to == 1.0f) {
        while (n) {                                           /* to the loop's end, and on */
            int a = (int)(q >> (32 - lg)), m = (int)(one + 1) - a;
            const short *p = l + a;
            if (m > n) m = n;
            for (i = 0; i < m; i++) { *t++ += (float)(int)*p++ * g; g += s; }
            n -= m;
            q += (u32)m << (32 - lg);
        }
    } else for (i = 0; i < n; i++) {
        u32 a = q >> (32 - lg);
        float y = (float)(int)l[a], f = (float)(int)(q << lg >> 8) * (1.0f / 16777216.0f);
        *t++ += (y + ((float)(int)l[(a + 1) & one] - y) * f) * g;
        g += s;
        q += x->step;
    }
    x->pos[j] = q;
}

/* Adds nb blocks of the noise to t, from block x->t on. */
DM_INLINE void ps_noise(struct ps *x, float *t, int nb) {
    int at = x->t, n, j;
    float g, d;
    while (nb > 0) {
        while (x->knot < PS_KNOTS && (float)at >= x->next) ps_knot(x);
        n = at < 16 ? 1 : nb;                                 /* a level's curve is straight enough over 32 samples by then */
        if (n > nb) n = nb;
        if (x->knot < PS_KNOTS && (float)(at + n) > x->next) n = (int)(x->next - (float)at + 0.999f);
        for (j = 0; j < x->s->loops; j++) {
            g = d = x->g[j];
            if (n & 1) d *= x->d[j];
            if (n > 1) { float e = x->d[j] * x->d[j]; if (n & 2) d *= e; e *= e; if (n & 4) d *= e; if (n & 8) d *= e * e; }
            x->g[j] = d;
            if (g < 1e-9f) x->pos[j] += (u32)(4 * n) * x->step;
            else ps_loop(x, j, t, n, g, (d - g) / (float)(4 * n));
        }
        t += 4 * n; at += n; nb -= n;
    }
}

/* Adds nb blocks (8 at most) to out, times gain, and times its level unless the voice it goes through does that. */
static __attribute__((noinline)) void ps_render(struct ps *x, float *out, int nb, float gain) {
    float t[36], g, h;
    const struct ps_sound *s = x->s;
    int i, b;
    if (!x->st) return;
    while (x->m && (float)((int)s->p[x->m - 1].life * 16) * x->longest <= (float)x->t) x->m--;
    ps_retune(x, x->want == x->ratio && x->to == x->ratio ? nb : 3 * nb);        /* a decay alone can take its time */
    ps_partials(x, t, nb);
    if (x->loop[0]) ps_noise(x, t, nb);
    gain *= x->vel;
    if (!x->thru) gain *= x->level;
    if (x->st == 1 && (float)x->t >= s->rise && (s->cut == 0.0f || (float)(x->t + nb) < x->cut)) {
        for (i = 0; i < 4 * nb; i++) out[i] += t[i] * gain;
        x->t += nb;
    } else for (b = 0; b < nb; b++, out += 4) {
        g = x->rel * x->fall;
        if (x->st == 2) x->rel = dm_max(x->rel - DX_RELEASE, 0.0f);
        if (s->cut > 0.0f && (float)x->t >= x->cut) {
            h = (float)x->t + 1.0f - x->cut;
            x->fall = h >= x->fade ? 0.0f : dm_exp2(-9.965784285f * h / x->fade);
        }
        h = x->rel * x->fall;
        if ((float)x->t < s->rise) { float k = 1.0f / s->rise; g *= (float)x->t * k; h *= dm_min((float)(x->t + 1) * k, 1.0f); }
        g *= gain; h = (h * gain - g) * 0.25f;
        for (i = 0; i < 4; i++, g += h) out[i] += t[4 * b + i] * g;
        x->t++;
        if (x->rel * x->fall <= 0.0f) { x->st = 0; return; }
    }
    if (!x->m && x->t >= 16 && x->g[0] + x->g[1] + x->g[2] + x->g[3] <= 1e-4f * s->ngain) x->st = 0;
}

/* ------------------------------------------------------------------ the loops */

/* Works out a sound's partials and makes its loops, a few bins or butterflies a call: interrupts are out meanwhile. Two loops at a time, as the real
   and the imaginary part of one inverse Fourier transform over bins of the bands' own response and random phases. */
struct px {
    const struct ps_sound *s;
    struct ps_ready *r;                          /* the partials go here, */
    short *out;                                  /* and the loops right after */
    float (*w)[2];                               /* room for 2^lg */
    float edge[PS_BANDS + 1], amp[2][PS_BANDS];
    u32 seed;
    int pair, stage, i;
    float sum[2];                                /* the bins' power */
};
DM_INLINE float px_tan(float w) { return dm_sin1(w * 0.5f) / dm_sin1(0.25f - w * 0.5f + 0.0f); }  /* tan(pi w), w < 0.5 */
DM_INLINE u32 px_rev(u32 v, int bits) {
    u32 r = 0;
    while (bits-- > 0) { r = r << 1 | (v & 1); v >>= 1; }
    return r;
}
#define PX_SIZE(s) (sizeof(struct ps_ready) + ((unsigned)(s)->loops << (s)->lg) * 2)
static void px_begin(struct px *p, const struct ps_sound *s, float (*w)[2], struct ps_ready *r, u32 seed) {
    int b;
    p->s = s; p->w = w; p->r = r; p->out = (short *)(r + 1); p->seed = seed;
    p->pair = p->i = 0;
    p->stage = -1;
    for (b = 0; b <= PS_BANDS; b++) {                         /* 100 Hz to 22050, geometric */
        float f = 100.0f / 44100.0f * dm_exp2((float)b * (7.784634846f / PS_BANDS));
        p->edge[b] = f >= 0.45f ? 0.0f : px_tan(f);
    }
}
#define DX_SEED(sound, side) (0x9E3779B9u * (u32)(2 * (sound) + (side) + 1))
/* Returns 1 when all is made. */
static int px_step(struct px *p) {
    const struct ps_sound *s = p->s;
    int lg = s->lg, n = 1 << lg, k, b, j, c;
    if (p->stage < 0) {
        for (c = 0; c < 8 && p->i < s->np; c++, p->i++) ps_work_out(p->r, s, p->i);
        if (p->i < s->np) return 0;
        p->stage = p->i = 0;
        return s->loops == 0;
    }
    if (p->pair * 2 >= s->loops) return 1;
    if (p->stage == 0) {                                      /* the bins */
        if (p->i == 0) {
            for (j = 0; j < 2; j++) for (b = 0; b < PS_BANDS; b++) {
                c = 2 * p->pair + j < s->loops ? s->mix[2 * p->pair + j][b] : 255;
                p->amp[j][b] = c == 255 ? 0.0f : dm_exp2(2.0f * ps_db2((unsigned)c));                 /* a power */
            }
            p->w[0][0] = p->w[0][1] = 0.0f;
            p->w[px_rev((u32)n >> 1, lg)][0] = p->w[px_rev((u32)n >> 1, lg)][1] = 0.0f;
            p->sum[0] = p->sum[1] = 0.0f;
            p->i = 1;
        }
        for (c = 0; c < 8 && p->i < n / 2; c++, p->i++) {
            float t = px_tan((float)p->i / (float)n), m[2] = { 0.0f, 0.0f }, x, y, ar, ai, br, bi, ph, r;
            for (b = 0; b < PS_BANDS; b++) {
                if (p->edge[b] == 0.0f || p->edge[b] > 4.0f * t) break;
                if (p->edge[b + 1] != 0.0f && 4.0f * p->edge[b + 1] < t) continue;
                x = p->edge[b] / t; x *= x; x *= x; if (!s->gentle) x *= x;     /* a Butterworth of order 8, or 4 */
                r = 1.0f / (1.0f + x * x);
                if (p->edge[b + 1] != 0.0f) { x = t / p->edge[b + 1]; x *= x; x *= x; if (!s->gentle) x *= x; r *= 1.0f / (1.0f + x * x); }
                m[0] += r * p->amp[0][b]; m[1] += r * p->amp[1][b];
            }
            p->sum[0] += m[0]; p->sum[1] += m[1];
            x = dm_sqrt(m[0]); y = dm_sqrt(m[1]);
            ph = dm_noise(&p->seed) * 0.5f; ar = x * ps_cos(ph); ai = x * dm_sin1(ph);
            ph = dm_noise(&p->seed) * 0.5f; br = y * ps_cos(ph); bi = y * dm_sin1(ph);
            k = (int)px_rev((u32)p->i, lg);
            p->w[k][0] = ar - bi; p->w[k][1] = ai + br;       /* A + iB */
            k = (int)px_rev((u32)(n - p->i), lg);
            p->w[k][0] = ar + bi; p->w[k][1] = br - ai;       /* A* + iB* */
        }
        if (p->i >= n / 2) { p->stage = 1; p->i = 0; }
        return 0;
    }
    if (p->stage <= lg) {                                     /* the butterflies */
        int h = 1 << (p->stage - 1);
        for (c = 0; c < 32 && p->i < n / 2; c++, p->i++) {
            int lo = p->i & (h - 1), a = (p->i - lo) * 2 + lo;
            float w = (float)lo / (float)(2 * h), wr = ps_cos(w), wi = dm_sin1(w);
            float *u = p->w[a], *v = p->w[a + h];
            float x = v[0] * wr - v[1] * wi, y = v[0] * wi + v[1] * wr;
            v[0] = u[0] - x; v[1] = u[1] - y;
            u[0] += x; u[1] += y;
        }
        if (p->i >= n / 2) { p->stage++; p->i = 0; }
        return 0;
    }
    {
        float g[2];
        for (j = 0; j < 2; j++) g[j] = PS_UNIT / dm_sqrt(dm_max(2.0f * p->sum[j], 1e-20f));       /* each loop at 1 rms */
        for (c = 0; c < 64 && p->i < n; c++, p->i++)
            for (j = 0; j < 2 && 2 * p->pair + j < s->loops; j++)
                p->out[(2 * p->pair + j) * n + p->i] = (short)(int)dm_clamp(p->w[p->i][j] * g[j], -32767.0f, 32767.0f);
    }
    if (p->i >= n) { p->pair++; p->stage = p->i = 0; }
    return p->pair * 2 >= s->loops;
}
#endif
