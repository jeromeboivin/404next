/* 404Next drums: the bass, one voice beside the drums' four. Two oscillators (or a supersaw), a resonant low-pass, a sub
   sine beside it, drive, and an envelope each for the level, the filter and the start of the pitch. Mono. The line that
   plays it is in bline.h.

   A sound is eleven settings of 0..127 that the page changes and the card keeps (struct bv_set), and what is fixed for
   it (struct bv_kit, bass_kit.h). bv_derive turns them into what the loop needs, bv_on and bv_off play it, bv_render adds
   4-sample blocks: in the audio interrupt (drums.c), over a buffer for a render to a pad, and on the host for the tests.

   The oscillators, the filter and the drive run at twice the rate, 8 samples a block, and the decimator is the drum
   voice's. What moves slowly (the envelopes, the pitch, the filter's coefficients) is worked out once a block. */
#ifndef BASS_H
#define BASS_H
#include "dmath.h"
#include "extra.h"

#define BV_SR  44100.0f
#define BV_BLK (4.0f / BV_SR)                    /* a block, in seconds */

enum { BV_W1, BV_W2, BV_SPREAD, BV_SUB, BV_CUT, BV_RES, BV_ENV, BV_DEC, BV_GLIDE, BV_ACC, BV_DRIVE, BV_NSET };
enum { BW_SAW, BW_SQUARE, BW_TRI, BW_SINE, BW_SUPER, BW_N };           /* the first's wave; the second's: 0 none, then + 1 */
struct bv_set { unsigned char v[BV_NSET + 1]; };                       /* one spare, for a whole number of words */

enum { BF_LADDER, BF_DIODE };                    /* the filter: four equal stages, or a diode ladder's, for acid */
struct bv_kit {
    struct bv_set set;                           /* as it comes */
    char name[4];                                /* on the display */
    unsigned char filter, cut;                   /* cut: ticks (48 a step) a note ends before its last step does */
    signed char semi, drop;                      /* the second oscillator's semitones; what the pitch falls by at the start */
    float cents, mix;                            /* the second oscillator's detune, its level where it has one */
    float adec, afol, sus, rel;                  /* the level: its decay in seconds, and in filter decays; sustain; release */
    float dropt, gain;                           /* the fall's time; what makes the sounds about as loud as each other */
};

enum { BS_OFF, BS_FADE, BS_ATTACK, BS_DECAY, BS_RELEASE };

struct bv {
    /* from the sound: bv_derive */
    float r2, mix, sub, spread[7];               /* the second's frequency ratio; levels; the supersaw's ratios */
    float cut, cutw, env, k, res, acc, comp;     /* octaves above 1 Hz, now and where it glides to; octaves; feedback, and 0..1; its loss made up for */
    float dg, mk;                                /* the drive's gain, and what brings the level back */
    float kglide, kfd, kfa, kad, kr, kdrop, sus, drop, gain;           /* a block's share of the way */
    unsigned char w1, w2, diode;
    /* what plays */
    unsigned char st, on, hot;                   /* on: a note is held; hot: the note is accented */
    unsigned char next, nhot;                    /* the note a fade makes way for */
    float pitch, want;                           /* octaves above 1 Hz, now and where it glides to */
    float bend, bendw, open, openw;              /* played over MIDI, in octaves, now and where they go: the pitch's, and what
                                                    opens the filter further. Not the sound's: never saved nor rendered */
    float lev, loud, m, mm, fall, cap;           /* the level, and an accent's part in it; the filter's envelope and it smoothed; the pitch's; an accent's
                                                    charge, which the next one finds */
    float f[4], lp;                              /* the filter's stages, and the feedback's low end */
    float px, py;                                /* the decimator */
    u32 ph[7], phs;                              /* the oscillators' phases (or the supersaw's saws), the sub's */
};

/* ------------------------------------------------------------------ settings */

DM_INLINE float bv_01(int v) { return (float)v * (1.0f / 127.0f); }
/* The share of the way an exponential with this time constant goes in a block. */
static __attribute__((noinline)) float bv_share(float t) {
    t = -BV_BLK * DM_LOG2_E / t;
    return dm_abs(t) <= 0.5f ? -dm_exp2m1(t) : 1.0f - de_exp2(t);
}
#define BV_DECAY(x) (0.02f * de_exp2(7.0f * (x)))                      /* 20 ms to 2.6 s */
#define BV_LOW 4.906890596f                      /* log2(30): the lowest cutoff, Hz */

/* A soft clip: a slope of 1 at 0, flat from 1.5, where it is 1. */
DM_INLINE float bv_sat(float x) {
    x = dm_clamp(x, -1.5f, 1.5f);
    return x - x * x * x * (4.0f / 27.0f);
}

static __attribute__((noinline)) void bv_derive(struct bv *v, const struct bv_set *s, const struct bv_kit *k) {
    static const float side[7] = { 0.0f, -1.0f, -0.57f, -0.18f, 0.18f, 0.57f, 1.0f };
    float x, d;
    int i;
    v->w1 = s->v[BV_W1] < BW_N ? s->v[BV_W1] : 0;
    v->w2 = v->w1 == BW_SUPER || s->v[BV_W2] > BW_SINE + 1 ? 0 : s->v[BV_W2];
    v->diode = k->filter == BF_DIODE;
    v->r2 = de_exp2(((float)k->semi + (k->mix > 0.0f ? k->cents : 7.0f) * 0.01f) * (1.0f / 12.0f));
    v->mix = v->w2 ? k->mix > 0.0f ? k->mix : 0.6f : 0.0f;
    v->sub = bv_01(s->v[BV_SUB]);
    x = bv_01(s->v[BV_SPREAD]);
    x *= x * (1.0f / 12.0f);                     /* the outer saws: a semitone away at most, a quarter in the middle */
    for (i = 0; i < 7; i++) v->spread[i] = 1.0f + dm_exp2m1(x * side[i]);
    v->cutw = BV_LOW + 9.0f * bv_01(s->v[BV_CUT]);
    if (v->st == BS_OFF) v->cut = v->cutw;       /* while it sounds, a turned knob goes there without steps */
    v->res = x = bv_01(s->v[BV_RES]);
    x = 1.0f - (1.0f - x) * (1.0f - x);
    v->k = x * (v->diode ? 16.6f : 3.9f);        /* they oscillate by themselves at 17 and 4 */
    v->comp = 1.0f + v->k * (v->diode ? 0.2f : 0.35f);
    v->env = 6.0f * bv_01(s->v[BV_ENV]);
    v->acc = (float)s->v[BV_ACC] * (1.0f / 64.0f);
    d = BV_DECAY(bv_01(s->v[BV_DEC]));
    v->kfd = bv_share(d);
    v->kfa = bv_share(dm_min(d, 0.2f));                                /* an accent's: 200 ms, unless it is shorter anyway */
    v->kad = bv_share(k->adec + k->afol * d);
    v->sus = k->sus;
    v->kr = bv_share(k->rel);
    v->kglide = bv_share(0.003f * de_exp2(7.0f * bv_01(s->v[BV_GLIDE])));
    v->drop = (float)k->drop * (1.0f / 12.0f);
    v->kdrop = bv_share(k->dropt);
    v->dg = 0.5f * de_exp2(5.0f * bv_01(s->v[BV_DRIVE]));
    v->mk = 0.45f / bv_sat(0.9f * v->dg);
    v->gain = k->gain;
}

static void bv_init(struct bv *v) {
    unsigned char *p = (unsigned char *)v;
    unsigned i;
    for (i = 0; i < sizeof *v; i++) p[i] = 0;
}

DM_INLINE int bv_active(const struct bv *v) { return v->st != BS_OFF; }

/* ------------------------------------------------------------------ notes */

#define BV_NOTE(n) ((float)(int)(n) * (1.0f / 12.0f) + 3.031359714f)   /* octaves above 1 Hz: 69 is 440 Hz */

static __attribute__((noinline)) void bv_start(struct bv *v, int note, int hot) {
    /* every note from the same phases, so that all are alike; the supersaw's scattered, or the seven would begin as one */
    static const u32 from[7] = { 0x00000000u, 0x5D3A1C00u, 0xA1770F00u, 0x2F81B300u, 0xD2C45900u, 0x7B0E6600u, 0xE99B2A00u };
    int i;
    for (i = 0; i < 7; i++) v->ph[i] = v->w1 == BW_SUPER ? from[i] : 0;
    v->phs = 0;
    v->pitch = v->want = BV_NOTE(note);
    v->fall = v->m = 1.0f;
    v->hot = (unsigned char)hot;
    v->st = BS_ATTACK;
}

/* A note (0..127, 60 is C4), accented or not. slide: from the one held, without a new attack; if none is, it starts. */
static __attribute__((noinline)) void bv_on(struct bv *v, int note, int hot, int slide) {
    int held = v->on;
    v->on = 1;
    if (slide && held && v->st != BS_OFF) {
        if (v->st == BS_FADE) { v->next = (unsigned char)note; v->nhot = (unsigned char)hot; return; }
        v->want = BV_NOTE(note);
        v->hot = (unsigned char)hot;
        return;
    }
    if (v->st != BS_OFF && v->lev > 0.004f) {    /* out of the way first, in a millisecond: no click */
        v->next = (unsigned char)note;
        v->nhot = (unsigned char)hot;
        v->st = BS_FADE;
    } else bv_start(v, note, hot);
}
static void bv_off(struct bv *v) {
    v->on = 0;
    if (v->st == BS_ATTACK || v->st == BS_DECAY) v->st = BS_RELEASE;
}

/* ------------------------------------------------------------------ the loop */

/* A saw's step taken off smoothly over a sample each side of it: ph is where it is, inc how far it goes in a sample. */
DM_INLINE float bv_blep(u32 ph, u32 inc, float rinc) {
    float t;
    if (ph < inc) { t = (float)(int)(ph >> 1) * rinc - 1.0f; return -t * t; }
    if (ph > 0u - inc) { t = (float)(int)((0u - ph) >> 1) * rinc - 1.0f; return t * t; }
    return 0.0f;
}
DM_INLINE float bv_ramp(u32 ph) { return (float)(int)(ph ^ 0x80000000u) * (2.0f / DM_TURN); }          /* -1..1 */

/* Adds 8 samples of a wave, times g, to x. w: cycles a sample. */
static __attribute__((noinline)) void bv_osc(float *x, int wave, u32 *phase, float w, float g) {
    u32 ph = *phase, inc = dm_turns(w);
    float rinc = 1.0f / (w * (DM_TURN * 0.5f)), y;
    int i;
    switch (wave) {
    case BW_SAW:
        for (i = 0; i < 8; i++) { x[i] += (bv_ramp(ph) - bv_blep(ph, inc, rinc)) * g; ph += inc; }
        break;
    case BW_SQUARE:
        for (i = 0; i < 8; i++) {
            y = (int)ph < 0 ? -0.8f : 0.8f;
            x[i] += (y + 0.8f * (bv_blep(ph, inc, rinc) - bv_blep(ph + 0x80000000u, inc, rinc))) * g;
            ph += inc;
        }
        break;
    case BW_TRI:
        for (i = 0; i < 8; i++) { x[i] += (2.0f * dm_abs(bv_ramp(ph + 0x40000000u)) - 1.0f) * g; ph += inc; }
        break;
    default:
        for (i = 0; i < 8; i++) { x[i] += dm_sin1(dm_phase(ph)) * g; ph += inc; }
    }
    *phase = ph;
}

/* Adds 8 samples of the supersaw to x: a saw in tune, and three on each side, added up as integers; the few samples next
   to a saw's step are then put right. */
static __attribute__((noinline)) void bv_super(float *x, u32 *phase, const float *ratio, float w) {
    int sum[8], i, j;
    u32 ph, inc;
    float r;
    bv_osc(x, BW_SAW, phase, w, 0.5f);
    for (j = 0; j < 8; j++) sum[j] = 0;
    for (i = 1; i < 7; i++) {
        r = w * ratio[i];
        inc = dm_turns(r);
        ph = phase[i];
        for (j = 0; j < 8; j++) { sum[j] += (int)(ph ^ 0x80000000u) >> 3; ph += inc; }
        if (ph + inc < 10 * inc) {               /* it went round, or is about to */
            r = 1.0f / (r * (DM_TURN * 0.5f));
            ph = phase[i];
            for (j = 0; j < 8; j++) { x[j] -= 0.34f * bv_blep(ph, inc, r); ph += inc; }
        }
        phase[i] = ph;
    }
    for (j = 0; j < 8; j++) x[j] += (float)sum[j] * (0.34f * 16.0f / DM_TURN);
}

/* The filter for a cutoff (where it rings), cycles a sample. Four stages, each a capacitor's voltage f, solved together
   for each sample (trapezoidal): with d the voltages at its middle, d = P (f + g b u), then f = 2 d - f, all as one matrix,
   m = 2 P - 1, which the FPU gets through without waiting. The equal stages only feed the next one; the diodes' pull on the
   one before as well, and the first capacitor is half the others: that is what makes the original's knee so soft and its
   ringing need 17 times the output. */
struct bv_flt { float m[4][4], b[4]; };       /* m by columns: in the order the loop takes them */
static __attribute__((noinline)) void bv_coefs(struct bv_flt *c, float w, int diode) {
    float a = w * 3.141592654f, y = a * a, d, g, g2, t2, t3, r, p2, p3;
    g = a * (1.0f + y * (0.3333333333f + y * (0.1333333333f + y * (0.0539682540f + y * 0.0218694885f))));    /* tan */
    if (diode) {                                 /* the inverse of a matrix of three diagonals, by its minors */
        g *= 0.7071067812f;
        d = 1.0f + 2.0f * g;
        g2 = g * g;
        t2 = d * d - 2.0f * g2;
        t3 = d * t2 - g2 * d;
        p3 = d * d - g2;
        p2 = d * p3 - g2 * d;
        r = 2.0f / (d * t3 - g2 * t2);           /* both 2s, of m and of the first stage's current, are in it */
        c->m[0][0] = r * p2 - 1.0f;    c->m[1][1] = r * d * p3 - 1.0f;
        c->m[2][2] = r * t2 * d - 1.0f; c->m[3][3] = r * t3 - 1.0f;
        r *= g;
        c->m[0][1] = r * p3;           c->m[1][0] = 2.0f * c->m[0][1];
        c->m[1][2] = c->m[2][1] = r * d * d;
        c->m[2][3] = c->m[3][2] = r * t2;
        r *= g;
        c->m[0][2] = r * d;            c->m[2][0] = 2.0f * c->m[0][2];
        c->m[1][3] = c->m[3][1] = r * d;
        c->m[0][3] = r * g;            c->m[3][0] = 2.0f * c->m[0][3];
        g *= 2.0f;
    } else {
        r = 2.0f / (1.0f + g);
        d = 0.5f * r * g;
        c->m[0][0] = c->m[1][1] = c->m[2][2] = c->m[3][3] = r - 1.0f;
        c->m[1][0] = c->m[2][0] = c->m[3][0] = c->m[2][1] = c->m[3][1] = c->m[3][2] = 0.0f;
        c->m[0][1] = c->m[1][2] = c->m[2][3] = r *= d;
        c->m[0][2] = c->m[1][3] = r *= d;
        c->m[0][3] = r * d;
    }
    c->b[0] = g * (c->m[0][0] + 1.0f);           /* what the input does to them */
    c->b[1] = g * c->m[0][1];
    c->b[2] = g * c->m[0][2];
    c->b[3] = g * c->m[0][3];
}

#define BV_FBLP 0.0085f                          /* the feedback leaves out what is under 120 Hz: ringing doesn't thin the low end */

/* 8 samples of x through the filter, in place. */
static __attribute__((noinline)) void bv_filter(struct bv *v, const struct bv_flt *c, float *x) {
    float f1 = v->f[0], f2 = v->f[1], f3 = v->f[2], f4 = v->f[3], n1, n2, n3, n4, u, lp = v->lp, k = v->k;
    float n = 1.0f / (1.0f + k * 0.5f * c->b[3]);
    const float *m;
    int i;
    for (i = 8; i; i--) {
        m = c->m[0];
        n1 = *m++ * f1; n2 = *m++ * f1; n3 = *m++ * f1; n4 = *m++ * f1;
        n1 += *m++ * f2; n2 += *m++ * f2; n3 += *m++ * f2; n4 += *m++ * f2;
        n1 += *m++ * f3; n2 += *m++ * f3; n3 += *m++ * f3; n4 += *m++ * f3;
        n1 += *m++ * f4; n2 += *m++ * f4; n3 += *m++ * f4; n4 += *m++ * f4;
        u = 2.0f * bv_sat((*x - k * (0.5f * (n4 + f4) - lp)) * n * 0.5f);
        f1 = n1 + *m++ * u; f2 = n2 + *m++ * u; f3 = n3 + *m++ * u;
        n1 = f4;
        f4 = n4 + *m * u;
        n1 = 0.5f * (n1 + f4);
        lp += (n1 - lp) * BV_FBLP;
        *x++ = n1;
    }
    v->f[0] = f1; v->f[1] = f2; v->f[2] = f3; v->f[3] = f4; v->lp = lp;
}

/* The sub and the drive, 8 samples, then 4 of them added to out: the level goes from l to to, times g. */
static __attribute__((noinline)) void bv_down(struct bv *v, const float *x, float *out, u32 inc, float l, float to, float g) {
    float dl = (to - l) * 0.25f, y = v->py, px = v->px, a, b, cm = v->comp * v->dg, sg = v->sub * v->dg;
    u32 ph = v->phs;
    int i;
    for (i = 4; i; i--) {
        a = *x++ * cm;
        b = *x++ * cm;
        if (sg != 0.0f) { a += sg * dm_sin1(dm_phase(ph)); b += sg * dm_sin1(dm_phase(ph + inc)); }
        ph += 2 * inc;
        a = bv_sat(a);
        b = bv_sat(b);
        y = 0.07314892858f * (a + px) + b + a + (0.07314892858f * 0.07314892858f) * y;
        px = b;
        l += dl;
        *out++ += y * l * g;
    }
    v->phs = ph; v->px = px; v->py = y;
}

/* Adds nb blocks to out[0..4 nb), times gain. */
static __attribute__((noinline)) void bv_render(struct bv *v, float *out, int nb, float gain) {
    struct bv_flt c;
    float x[8], w, l, am;
    int i;
    for (; nb > 0 && v->st != BS_OFF; nb--, out += 4) {
        /* the envelopes */
        l = v->lev;
        switch (v->st) {
        case BS_FADE:
            v->lev -= l * 0.1f + 0.002f;
            if (v->lev <= 0.0f) { v->lev = 0.0f; bv_start(v, v->next, v->nhot); if (!v->on) v->st = BS_RELEASE; }
            break;
        case BS_ATTACK:
            v->lev += (1.05f - l) * 0.12f;                             /* 0.7 ms */
            if (v->lev >= 1.0f) { v->lev = 1.0f; v->st = BS_DECAY; }
            break;
        case BS_DECAY: v->lev += (v->sus - l) * v->kad; break;
        case BS_RELEASE:
            v->lev -= l * v->kr;
        }
        if (v->lev < 1e-4f && (v->st == BS_RELEASE || (v->st == BS_DECAY && v->sus <= 0.0f))) { v->lev = 0.0f; v->st = BS_OFF; }
        v->m -= v->m * (v->hot ? v->kfa : v->kfd);
        v->mm += (v->m - v->mm) * 0.087f;                              /* 1 ms */
        v->fall -= v->fall * v->kdrop;
        v->pitch += (v->want - v->pitch) * v->kglide;
        v->cut += (v->cutw - v->cut) * 0.01f;
        v->bend += (v->bendw - v->bend) * 0.03f;                       /* 3 ms */
        v->open += (v->openw - v->open) * 0.01f;
        /* An accent opens the filter by its envelope; the more it rings the more by way of a capacitor (147 ms), which the
           next accent finds charged still. */
        am = v->hot ? v->mm * v->acc : 0.0f;
        l *= v->loud;                                                  /* and is louder by its envelope */
        v->loud = 1.0f + (v->diode ? 1.5f : 0.6f) * am;
        v->cap += (am - v->cap) * (BV_BLK / 0.147f);
        w = v->cut + v->open + v->env * v->mm + (1.0f - v->res) * 0.6f * am + v->res * (0.55f * am + 1.0f * v->cap);
        w = de_exp2(dm_min(w, 14.1f)) * (0.5f / BV_SR);
        bv_coefs(&c, w, v->diode);

        /* the oscillators */
        w = de_exp2(v->pitch + v->bend + v->drop * v->fall) * (0.5f / BV_SR);
        for (i = 0; i < 8; i++) x[i] = 0.0f;
        if (v->w1 == BW_SUPER) bv_super(x, v->ph, v->spread, w);
        else {
            bv_osc(x, v->w1, &v->ph[0], w, 1.0f);
            if (v->w2) bv_osc(x, v->w2 - 1, &v->ph[1], w * v->r2, v->mix);
        }

        /* the filter, the sub and the drive, down to 4 samples */
        bv_filter(v, &c, x);
        bv_down(v, x, out, dm_turns(w * 0.5f), l, v->lev * v->loud, gain * v->gain * v->mk * 0.4634255171f);
    }
}

#endif
