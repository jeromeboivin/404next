/* 404Next drums: one voice of the drum synthesizer. A port of pythonic's voice (voice.py, voice_kernel.py), the
   classic path: an oscillator with pitch modulation, 2x oversampled, and filtered noise, each under its envelope;
   mixed, distorted, through one band of EQ. Mono. The sums are the same on the same grid, so a sound without noise
   comes out as pythonic's to about 1e-4 (src/tests/test_drums_voice.py).

   A sound is 21 numbers from 0 to 1 (the order of the transfer's patches, dv_* below). dv_derive turns them into
   what the loop needs; dv_trigger starts a hit; dv_render adds 4-sample blocks. Everything runs in the audio
   interrupt (drums.c), and on the host for the tests. */
#ifndef DRUM_VOICE_H
#define DRUM_VOICE_H
#include "dmath.h"
#include "extra.h"

#define DV_SR 44100.0f

enum { DV_WAVE, DV_FREQ, DV_ATK, DV_DCY, DV_MMODE, DV_MRATE, DV_MAMT, DV_FMODE, DV_FFREQ, DV_FQ, DV_NENV, DV_NATK,
       DV_NDCY, DV_MIX, DV_DIST, DV_EQFREQ, DV_EQGAIN, DV_LEVEL, DV_OVEL, DV_NVEL, DV_MVEL, DV_N };

enum { DVW_SINE, DVW_TRI, DVW_SAW };
enum { DVM_DECAY, DVM_SINE, DVM_NOISE };
enum { DVF_LP, DVF_BP, DVF_HP };
enum { DVE_EXP, DVE_LINEAR, DVE_MOD };
enum { DVS_FADE, DVS_ATTACK, DVS_DECAY, DVS_RELEASE, DVS_OFF };          /* envelope stages */
enum { DVG_OSC, DVG_NOISE, DVG_DRIVE, DVG_OUT, DVG_EQ, DVG_N };

#define DV_MAX_INC   (10000.0f / DV_SR)
#define DV_RELEASE   (-100.0f / DV_SR)
#define DV_DEC_A     0.07314892858f              /* the decimator's two all-passes */
#define DV_OSC_GAIN  0.4634255171f
#define DV_VEL_K     4.259782314f
#define DV_SMOOTH    0.005682897f                /* gains glide to a new value: 1 - exp(-2 pi 40 / 44100) a block */

/* The state-variable filter's coefficients (pythonic's svf_coefs): v = u p0 - s1 - s2 p7, and one output tap,
   y = s1 c1 + s2 c2 + v cv. */
struct dv_svf { float p0, p6, p7, c1, c2, cv; };

struct dv_drv {
    unsigned char wave, mmode, fmode, nenv;
    unsigned char atk, natk, bursts, mhold8;
    float inc0;
    float oup[4], odn[4], ofade;                 /* osc envelope: growth and loss after 1..4 samples; fade slope */
    float nup[4], ndn[4], nfade, nlup, nldn;     /* noise envelope: the same, and the linear one's steps */
    float mod_a, mod_scale, mod_dc8, mod_dc1, mod_b0, mod_b4, mod_lpc;
    struct dv_svf nf, eq;
    float ngain;
    float g[DVG_N];
    float sh_d, sh_k, sh_dc;
};

struct dv {
    struct dv_drv d;
    float ovel, nvel, mvf;                       /* velocity gains, and the modulation's velocity factor */
    float olvl, oslope, nlvl, nslope;
    float A, penv, hold, nlp0, nlp1;
    float decx, decy;
    float ns1, ns2, es1, es2;
    float g[DVG_N];
    u32 ph, lfo, seed;
    unsigned char ost, nst, ncount, smode, latch, tail, smooth;
    float mvel, ovels, nvels;                    /* the sound's three velocity sensitivities, 0..2 */
};

/* ------------------------------------------------------------------ a sound's constants */

DM_INLINE void dv_svf_coefs(struct dv_svf *s, float f, float k, int mode) {
    float t = dm_sin1(f * 0.5f), sn = dm_sin1(f) * 0.5f;      /* sin(pi f), sin(2 pi f) / 2; f in 0..0.5 */
    float a = 1.0f / (sn * k + 1.0f), t2 = t * t, b = a * t2, c = 1.0f - t2, ic = 1.0f / c;
    float sb = dm_sqrt(b), isb = 1.0f / sb;
    s->p0 = c;
    s->p6 = 2.0f * sb;
    s->p7 = a * sn * k * isb;                                 /* (1 - a) / sb, without the cancellation */
    s->c1 = s->c2 = 0.0f;
    if (mode == DVF_LP) { s->c1 = ic; s->cv = b * ic; }
    else if (mode == DVF_BP) { s->cv = -(a * sn * ic); s->c2 = a * sn * ic * isb; }
    else s->cv = (a - b) * ic;
}

/* 1000^(x / n) - 1 after 1..4 samples, exact for the longest times; n at least 1. */
DM_INLINE void dv_steps(float *t, float x, float n) {
    float r = x * 9.965784285f / dm_max(n, 1.0f);             /* log2(1000) */
    int i;
    for (i = 1; i <= 4; i++) {
        float y = r * (float)i;
        t[i - 1] = dm_abs(y) <= 0.5f ? dm_exp2m1(y) : dm_exp2(y) - 1.0f;
    }
}

DM_INLINE int dv_pick(float n) {                              /* one of three, rounded as the transfer's are */
    return n <= 0.25f ? 0 : n < 0.75f ? 1 : 2;
}
DM_INLINE float dv_hz(float n) { return 523.25f * de_exp2((n - 0.4725600599f) * 9.965784285f); }
DM_INLINE float dv_attack(float n) { return n <= 0.0f ? 0.0f : n * de_exp(n * 5.526204586f - 3.223619223f); }

static void dv_derive(struct dv_drv *d, const float *n) {
    float x, f, k, t, G, gn, mix;
    d->wave = (unsigned char)dv_pick(n[DV_WAVE]);
    d->mmode = (unsigned char)dv_pick(n[DV_MMODE]);
    d->fmode = (unsigned char)dv_pick(n[DV_FMODE]);
    d->nenv = (unsigned char)dv_pick(n[DV_NENV]);

    d->inc0 = dm_min(dv_hz(n[DV_FREQ]) * (0.5f / DV_SR), DV_MAX_INC);
    t = dv_attack(n[DV_ATK]) * DV_SR;
    d->atk = t > 0.0f;
    d->ofade = -1.0f / dm_max(dm_min(t, 0.01f * DV_SR), 1.0f);
    dv_steps(d->oup, 1.0f, t);
    dv_steps(d->odn, -1.0f, de_exp10(3.0f * n[DV_DCY] - 2.0f) * DV_SR);

    /* the pitch modulation */
    d->mod_a = 2.0f * n[DV_MAMT] - 1.0f;
    d->mod_scale = d->mmode == DVM_DECAY ? 8.0f : 4.0f;
    d->mod_dc8 = d->mod_dc1 = d->mod_b0 = d->mod_b4 = d->mod_lpc = 0.0f;
    d->mhold8 = 0;
    x = n[DV_MRATE];
    if (d->mmode == DVM_DECAY) {
        t = x <= 0.0f ? 10.0f : (1.03f - x) / (3.0f * x);                                 /* seconds */
        t = -9.965784285f / dm_max(t * (DV_SR * 2.0f), 1.0f);
        d->mod_dc1 = dm_abs(t) < 0.5f ? dm_exp2m1(t) : de_exp2(t) - 1.0f;                 /* after one, and eight */
        t *= 8.0f;
        d->mod_dc8 = dm_abs(t) < 0.5f ? dm_exp2m1(t) : de_exp2(t) - 1.0f;                 /* oversampled samples */
    } else if (d->mmode == DVM_SINE) {
        t = x <= 0.0f ? 0.0f : 2000.0f * x * de_exp10(3.5f * (x - 1.0f));
        d->mod_b0 = dm_min(t * (0.5f / DV_SR), DV_MAX_INC);
    } else {
        t = x <= 0.0f ? 0.0f : 20000.0f * x * de_exp10(4.0f * (x - 1.0f));
        t = dm_min(t * (0.5f / DV_SR), DV_MAX_INC);
        f = 2.0f * t;
        if (t <= 0.0015f) { f *= 4.0f; d->mhold8 = 1; }
        d->mod_b4 = f > 1e-13f ? dm_sqrt(0.5f / f) : 0.0f;
        d->mod_lpc = ((f * 11.01200485f - 13.33381844f) * f + 5.846880913f) * f;
    }

    /* the noise */
    f = dm_clamp(dv_hz(n[DV_FFREQ]) * (1.0f / DV_SR), 1e-4f, 2.0f * DV_MAX_INC);
    x = dm_clamp(0.1f * de_exp2(n[DV_FQ] * 16.60978471f), 0.1f, 10000.0f);                /* log2(100010) */
    k = 1.0f / x;
    dv_svf_coefs(&d->nf, f, k, d->fmode);
    if (d->fmode == DVF_BP) d->ngain = dm_sqrt((1.0f / 6.0f) * k / ((0.5f - f) * f));
    else if (d->fmode == DVF_HP) d->ngain = dm_sqrt(k / (((2.0f * k - 3.0f) * f - k) * (2.0f * f - 1.0f)));
    else d->ngain = dm_sqrt(k / (((4.0f * k - 6.0f) * f + 3.0f) * f));
    x = n[DV_NATK];
    t = dv_attack(x);
    f = de_exp10(3.0f * n[DV_NDCY] - 2.0f);
    if (d->nenv == DVE_LINEAR) { t *= 1.0f / 1.5f; f *= 1.0f / 1.5f; }
    d->bursts = 1;
    if (d->nenv == DVE_MOD && t > 0.0f) {
        int c = (int)(t / (x * 0.095f + 0.005f) + 2.12f);
        d->bursts = (unsigned char)(c < 1 ? 1 : c > 255 ? 255 : c);
        dv_steps(d->nup, -0.4f, t * DV_SR / (float)d->bursts);                            /* 15.85 = 1000^0.4 */
    } else dv_steps(d->nup, 1.0f, t * DV_SR);
    t *= DV_SR;
    f *= DV_SR;
    d->natk = t > 0.0f;
    d->nfade = -1.0f / dm_max(dm_min(t, 0.01f * DV_SR), 1.0f);
    dv_steps(d->ndn, -1.0f, f);
    d->nlup = 1.0f / dm_max(t, 1.0f);
    d->nldn = 1.0f / dm_max(f, 1.0f);

    /* the mix, the shaper, the EQ, the level */
    mix = dm_clamp(n[DV_MIX], 0.0f, 1.0f);                                                /* 1: noise alone */
    x = mix * 2.0f - 1.0f;
    d->g[DVG_OSC] = x > 0.0f ? de_exp(x * -2.878231525f) * (1.0f - x) : 1.0f;
    d->g[DVG_NOISE] = x < 0.0f ? de_exp(x * 2.878231525f) * (1.0f + x) : 1.0f;
    x = dm_clamp(n[DV_DIST], 0.0f, 1.0f);
    t = 1.0f;                                                                             /* the makeup gain */
    d->sh_d = 0.0f; d->sh_k = 1.0f; d->sh_dc = 0.0f; d->g[DVG_DRIVE] = 1.0f;
    if (x >= 1e-4f) {
        d->sh_d = x = x * x * x * 200.0f;
        if (x < 1.0f) {
            d->sh_k = (dm_sqrt((x + 3.0f) / x) + 1.0f) * (1.0f / 3.0f);
            d->sh_dc = ((2.0f / 9.0f) * x + 1.0f) * (-1.0f / 3.0f);
            t = 1.0f - x * (1.0f / 30.0f);
        } else {
            d->g[DVG_DRIVE] = x;
            t = 0.2f / ((x - 0.9589490891f) + 0.4761904776f) + 0.58f;
        }
    }
    gn = dm_clamp(n[DV_EQGAIN], 0.0f, 1.0f);
    G = de_exp10(2.0f * gn - 1.0f);
    k = gn >= 0.5f ? 2.0f : 0.5f;
    x = k / G;
    d->g[DVG_EQ] = dm_abs(gn - 0.5f) < 1e-5f ? 0.0f : G * k - x;
    f = dm_clamp(dv_hz(n[DV_EQFREQ]) * (1.0f / DV_SR), 1e-4f, 2.0f * DV_MAX_INC);
    dv_svf_coefs(&d->eq, f, x, DVF_BP);
    if (gn > 0.5f) t /= G;
    x = n[DV_LEVEL];
    d->g[DVG_OUT] = x <= 0.0666667f ? 0.0f :                                                 /* -60 dB is off */
                    de_exp10((60.0f * x - 49.0f - 1.0f / x) * 0.05f) * t * (0.5f * 0.75f);
}

/* ------------------------------------------------------------------ a hit */

DM_INLINE float dv_velf(float vel, float sens) {              /* vel 1..127, sens 0..2 */
    return dm_max(0.0f, 1.0f - (1.0f - (vel - 1.0f) * (1.0f / 126.0f)) * sens);
}
DM_INLINE float dv_velg(float vel, float sens) {
    float x = dv_velf(vel, sens);
    x *= dm_exp(x * DV_VEL_K - DV_VEL_K);
    return x < 1e-10f ? 0.0f : x;
}

DM_INLINE float dv_pow2d(float x) {                           /* 2^x, as the decay and random modulations take it */
    float p = (((x * 4.074710159e-05f + 0.0009640406934f) * x + 0.01495699305f) * x + 0.1719395369f) * x + 1.0f;
    p *= p;
    return p * p;
}
DM_INLINE float dv_pow2s(float x) {                           /* ... and the sine one */
    float p = (((x * 3.834385643e-05f + 0.0008906660951f) * x + 0.01501070894f) * x + 0.1732061803f) * x + 1.0f;
    p *= p;
    return p * p;
}
DM_INLINE float dv_cosf(u32 ph) {                             /* a cosine for every sample ... */
    float x = dm_phase(ph), y = x * x;
    return (((y * 46.29878998f - 82.69654846f) * y + 64.71379089f) * y - 19.73277473f) * y + 0.9999709725f;
}
DM_INLINE float dv_cosc(u32 ph) {                             /* ... and for every block */
    float x = dm_phase(ph), y = x * x;
    return (((y * 52.90157318f - 85.04795837f) * y + 64.88814545f) * y - 19.72719574f) * y + 0.9996777177f;
}

/* How often the sine modulation is worked out: 0 never, 1 every oversampled sample, 2 every second one, 3 every
   block, 4 every 16 blocks (pythonic's sine_mod_granularity). */
static void dv_set_smode(struct dv *v) {
    const struct dv_drv *d = &v->d;
    float A = dm_abs(v->A), x;
    if (d->mmode != DVM_SINE || A <= 1e-4f) { v->smode = 0; return; }
    x = d->mod_b0 * 8.0f + 0.7853981853f;                     /* radians: under 2.6 */
    x = (dv_pow2s(dm_sin1(x * 0.1591549431f) * A) - dv_pow2s(A * 0.7071067691f)) * d->inc0;
    if (x >= 1e-7f) v->smode = x >= 0.028f ? 1 : x >= 8e-5f ? 2 : 3;
    else v->smode = d->mod_b0 * 128.0f > DV_MAX_INC ? 3 : 4;
}

static void dv_sine_hold(struct dv *v) {
    v->hold = dm_min(v->d.inc0 * dv_pow2s(v->A * dv_cosc(v->lfo)), DV_MAX_INC);
    v->lfo += dm_turns(v->d.mod_b0) * 128u;
}

static void dv_reset_osc(struct dv *v) {
    v->ph = 0x20000000u;                                      /* an eighth of a turn */
    v->decy = 0.0f;
    v->lfo = 0;
    v->penv = 1.0f;
    v->latch = 0;
    v->nlp0 = v->nlp1 = dm_noise(&v->seed);
    dv_set_smode(v);
    v->hold = v->d.inc0;
    if (v->smode == 4) dv_sine_hold(v);
}

DM_INLINE void dv_set_amount(struct dv *v) {
    float am = v->d.mod_a * v->mvf;
    v->A = dm_abs(am) * v->d.mod_scale * am;
}

static void dv_init(struct dv *v, u32 seed) {
    unsigned char *p = (unsigned char *)v;
    unsigned i;
    for (i = 0; i < sizeof *v; i++) p[i] = 0;
    v->ost = v->nst = DVS_OFF;
    v->seed = seed;
}

DM_INLINE int dv_active(const struct dv *v) { return v->ost != DVS_OFF || v->nst != DVS_OFF || v->tail; }

/* A strong drive that ends goes at once: the shaper that held it down is gone already, and it would come out as it is. */
DM_INLINE void dv_undrive(struct dv *v) { if (v->d.sh_d < 1.0f) v->g[DVG_DRIVE] = v->d.g[DVG_DRIVE]; }

/* New constants for the voice (v->d is filled in): while it sounds the gains glide to them. */
static void dv_changed(struct dv *v, const float *n) {
    int i;
    v->ovels = 2.0f * n[DV_OVEL];
    v->nvels = 2.0f * n[DV_NVEL];
    v->mvel = 2.0f * n[DV_MVEL];
    if (dv_active(v)) { dv_undrive(v); v->smooth = 1; dv_set_amount(v); dv_set_smode(v); }
    else for (i = 0; i < DVG_N; i++) v->g[i] = v->d.g[i];
}

/* A hit, at velocity 1..127. The filters keep ringing from the last one, as pythonic's do. */
static void dv_trigger(struct dv *v, float vel) {
    int i;
    for (i = 0; i < DVG_N; i++) v->g[i] = v->d.g[i];
    v->smooth = 0;
    v->ovel = dv_velg(vel, v->ovels) * DV_OSC_GAIN;
    v->nvel = dv_velg(vel, v->nvels);
    v->mvf = dv_velf(vel, v->mvel);
    dv_set_amount(v);
    if (v->d.atk) {
        v->ost = DVS_FADE;
        v->oslope = dm_max(v->olvl, 1e-6f) * v->d.ofade;
    } else {
        v->olvl = v->ovel;
        v->ost = DVS_DECAY;
        dv_reset_osc(v);
    }
    if (v->d.nenv == DVE_MOD || !v->d.natk) {
        v->nlvl = v->nvel;
        v->nst = v->d.natk ? DVS_ATTACK : DVS_DECAY;
        v->ncount = 0;
    } else {
        v->nst = DVS_FADE;
        v->nslope = dm_max(v->nlvl, 1e-6f) * v->d.nfade;
    }
}

/* Ends the sound within 10 ms. */
static void dv_choke(struct dv *v) {
    if (v->ost != DVS_OFF) { v->oslope = dm_max(v->olvl, 1e-6f) * DV_RELEASE; v->ost = DVS_RELEASE; }
    if (v->nst != DVS_OFF) { v->nslope = dm_max(v->nlvl, 1e-6f) * DV_RELEASE; v->nst = DVS_RELEASE; }
}

/* ------------------------------------------------------------------ the loop */

/* One block (4 samples) of the oscillator's envelope; 1 when the oscillator starts again after it. */
DM_INLINE int dv_osc_env(struct dv *v, float *e) {
    float l = v->olvl, m;
    int i;
    switch (v->ost) {
    case DVS_DECAY:
        for (i = 0; i < 4; i++) e[i] = l + l * v->d.odn[i];
        v->olvl = e[3];
        if (e[3] <= 1e-6f) { v->oslope = dm_max(e[3], 1e-6f) * DV_RELEASE; v->ost = DVS_RELEASE; }
        return 0;
    case DVS_ATTACK:
        for (i = 0; i < 4; i++) { m = l + l * v->d.oup[i]; e[i] = dm_min(m, v->ovel); }
        v->olvl = m;
        if (m >= v->ovel) { v->olvl = v->ovel; v->ost = DVS_DECAY; }
        return 0;
    case DVS_FADE:
    case DVS_RELEASE:
        for (i = 0; i < 4; i++) { l += v->oslope; e[i] = dm_max(l, 0.0f); }
        v->olvl = l;
        if (l > 1e-13f) return 0;
        if (v->ost == DVS_FADE) { v->ost = DVS_ATTACK; v->olvl = dm_max(v->ovel * 0.001f, 1e-6f); return 1; }
        v->ost = DVS_OFF;
        v->olvl = 0.0f;
        return 0;
    }
    e[0] = e[1] = e[2] = e[3] = 0.0f;
    return 0;
}

DM_INLINE void dv_noise_env(struct dv *v, float *e) {
    float l = v->nlvl, m = 0.0f;
    int i, mode = v->d.nenv;
    switch (v->nst) {
    case DVS_DECAY:
        if (mode == DVE_LINEAR) {
            m = v->d.nldn * v->nvel;
            for (i = 0; i < 4; i++) { l -= m; e[i] = dm_max(l, 0.0f); }
            v->nlvl = l;
            if (l <= 1e-13f) { v->nst = DVS_OFF; v->nlvl = 0.0f; }
            return;
        }
        for (i = 0; i < 4; i++) e[i] = l + l * v->d.ndn[i];
        v->nlvl = e[3];
        if (e[3] <= 1e-6f) { v->nslope = dm_max(e[3], 1e-6f) * DV_RELEASE; v->nst = DVS_RELEASE; }
        return;
    case DVS_ATTACK:
        if (mode == DVE_MOD) {                                /* a burst of the clap */
            for (i = 0; i < 4; i++) e[i] = l + l * v->d.nup[i];
            v->nlvl = e[3];
            if (e[3] <= v->nvel * 0.06309573352f) {
                v->nlvl = v->nvel;
                if (++v->ncount >= v->d.bursts) v->nst = DVS_DECAY;
            }
            return;
        }
        for (i = 0; i < 4; i++) {
            if (mode == DVE_LINEAR) m = l += v->d.nlup * v->nvel;
            else m = l + l * v->d.nup[i];
            e[i] = dm_min(m, v->nvel);
        }
        v->nlvl = m;
        if (m >= v->nvel) { v->nlvl = v->nvel; v->nst = DVS_DECAY; }
        return;
    case DVS_FADE:
    case DVS_RELEASE:
        for (i = 0; i < 4; i++) { l += v->nslope; e[i] = dm_max(l, 0.0f); }
        v->nlvl = l;
        if (l > 1e-13f) return;
        if (v->nst == DVS_FADE) {
            v->nst = DVS_ATTACK;
            v->nlvl = mode == DVE_EXP ? dm_max(v->nvel * 0.001f, 1e-6f) : 0.0f;
        } else { v->nst = DVS_OFF; v->nlvl = 0.0f; }
        return;
    }
    e[0] = e[1] = e[2] = e[3] = 0.0f;
}

/* The pitch of a block's 8 oversampled samples, as phase increments, into w; 1 when they are all w[0]. */
DM_INLINE int dv_incs(struct dv *v, float *w, u32 blk) {
    const struct dv_drv *d = &v->d;
    float inc0 = d->inc0, A = v->A, x, y, m;
    int i, step;
    u32 lfo, b0;
    if (dm_abs(A) <= 1e-4f) { w[0] = inc0; return 1; }
    if (d->mmode == DVM_DECAY) {
        x = v->penv;
        w[0] = dm_min(inc0 * dv_pow2d(A * x), DV_MAX_INC);
        v->penv = x + x * d->mod_dc8;
        if (!(blk & 15)) {                                    /* the slow end of the sweep goes by steps */
            if (x < 0.001f) x = v->penv = 0.0f;
            y = A * x;
            m = dv_pow2d(y);
            v->latch = dm_abs(dv_pow2d(y + y * d->mod_dc1) - m) * inc0 < 1e-7f;
            if (v->latch) v->hold = dm_min(inc0 * m, DV_MAX_INC);
        }
        if (v->latch) w[0] = v->hold;
        return 1;
    }
    if (d->mmode == DVM_SINE) {
        if (v->smode == 1 || v->smode == 2) {
            b0 = dm_turns(d->mod_b0);
            lfo = v->lfo;
            if (v->smode == 1)
                for (i = 0; i < 8; i++) { w[i] = dm_min(inc0 * dv_pow2s(A * dv_cosf(lfo)), DV_MAX_INC); lfo += b0; }
            else
                for (i = 0; i < 8; i += 2) {
                    w[i] = w[i + 1] = dm_min(inc0 * dv_pow2s(A * dv_cosf(lfo)), DV_MAX_INC);
                    lfo += 2 * b0;
                }
            v->lfo = lfo;
            return 0;
        }
        if (v->smode == 3) {
            w[0] = dm_min(inc0 * dv_pow2s(A * dv_cosc(v->lfo)), DV_MAX_INC);
            v->lfo += 8 * dm_turns(d->mod_b0);
        } else {
            if (!(blk & 15)) dv_sine_hold(v);
            w[0] = v->hold;
        }
        return 1;
    }
    step = d->mhold8 ? 8 : 2;                                 /* noise through two one-pole low-passes */
    y = d->mod_lpc;
    for (i = 0; i < 8; i += step) {
        x = dm_noise(&v->seed) * d->mod_b4;
        v->nlp0 += (x - v->nlp0) * y;
        v->nlp1 += (v->nlp0 - v->nlp1) * y;
        w[i] = dm_min(inc0 * dv_pow2d(A * dm_clamp(v->nlp1, -2.0f, 2.0f)), DV_MAX_INC);
        if (step == 2) w[i + 1] = w[i];
    }
    return step == 8;
}

/* A waveform's shape at one increment: band-limited as pythonic's _wave. */
struct dv_shape { int kind; float a, b, c, d; };
enum { DVK_SIN, DVK_TRI, DVK_TRIR, DVK_SAW, DVK_SAWR };

DM_INLINE void dv_shape_for(struct dv_shape *s, int wave, float w) {
    float D, amp, x;
    s->kind = DVK_SIN;
    if (wave == DVW_SINE) { s->a = 0.8164966f; return; }
    if (wave == DVW_TRI) {
        if (w > 0.1f) { s->a = 0.8f; return; }
        s->kind = DVK_TRI;
        if (w <= 1.0f / 60.0f) return;
        s->kind = DVK_TRIR;                                   /* rounded corners */
        x = 1.2f - 12.0f * w;
        s->a = 1.0f / (x * 0.2f + 0.8f);
        s->b = 1.0f - x;
        s->c = 1.0f / (1.0f - x);
        s->d = x;
        return;
    }
    if (w > 0.1034082696f) { s->a = 0.58f; return; }
    if (w <= 0.00125f) { s->kind = DVK_SAW; return; }
    s->kind = DVK_SAWR;
    D = ((34.40639877f - w * 239.1292725f) * w + 1.416769266f) * w;
    amp = 1.0f;
    s->d = 0.0f;
    if (w > 0.04118342325f) { amp = 1.0f - D * D * D * 26.87999916f; s->d = amp * 4.0f * D; }
    s->a = amp;
    s->b = D;
    s->c = 1.0f / (D * (D - 0.5f));                           /* one division for both slopes */
}

DM_INLINE float dv_sat(float x) {
    float y = x * x;
    return ((y * 0.06132304668f - 0.6244748235f) * y + 1.566493511f) * x;
}

DM_INLINE float dv_wave(const struct dv_shape *s, u32 ph) {
    float x = dm_phase(ph), y, z;
    switch (s->kind) {
    case DVK_SIN: return s->a * dm_sin1(x);
    case DVK_TRI:
    case DVK_TRIR:
        y = 4.0f * x;
        if (x > 0.25f) y = 2.0f - y;
        else if (x < -0.25f) y = -2.0f - y;
        if (s->kind == DVK_TRI) return y;
        z = 1.0f - dm_abs(y);
        if (z < s->b) {
            z *= s->c;
            z *= z;
            z = ((z * 0.1431494355f - 0.7790188193f) * z + 0.6363011003f) * s->b + s->d;
            return (y >= 0.0f ? z : -z) * s->a;
        }
        return y * s->a;
    case DVK_SAW: return (x < 0.0f ? -1.0f : 1.0f) - 2.0f * x;
    }
    if (dm_abs(x) < s->b) return dv_sat(x * (s->c * (s->b - 0.5f))) * s->a;
    x = (x < 0.0f ? x + 0.5f : x - 0.5f) * (s->c * s->b);
    return dv_sat(x) * s->d + (s->a - s->d) * x;
}

/* One block of the oscillator, decimated from 8 samples to 4. */
DM_INLINE void dv_osc(struct dv *v, float *o, u32 blk) {
    float w[8], xe, xo, y = v->decy, px = v->decx;
    struct dv_shape s;
    int i, same = dv_incs(v, w, blk);
    u32 ph = v->ph, inc = dm_turns(w[0]);
    dv_shape_for(&s, v->d.wave, w[0]);
    for (i = 0; i < 8; i += 2) {
        if (!same && i && w[i] != w[i - 1]) { inc = dm_turns(w[i]); dv_shape_for(&s, v->d.wave, w[i]); }
        xe = dv_wave(&s, ph);
        ph += inc;
        if (!same && w[i + 1] != w[i]) { inc = dm_turns(w[i + 1]); dv_shape_for(&s, v->d.wave, w[i + 1]); }
        xo = dv_wave(&s, ph);
        ph += inc;
        y = DV_DEC_A * (xe + px) + xo + xe + (DV_DEC_A * DV_DEC_A) * y;
        px = xo;
        o[i >> 1] = y;
    }
    v->ph = ph;
    v->decx = px;
    v->decy = y;
}

DM_INLINE float dv_shaper(const struct dv_drv *d, float x) {
    float c, k = d->sh_k, m;
    if (d->sh_d == 0.0f) return x;
    c = dm_clamp(x - 0.3333333433f, -k, k);
    m = dm_abs(c) - c * c;
    if (d->sh_d < 1.0f) return (m * d->sh_d + 1.0f) * c - d->sh_dc;
    return (m + 1.0f) * c + 0.407407403f;
}

/* Adds nb blocks to out[0..4 nb), times gain; blk: the first block's number since power-on; mt: the sound's metal, or 0;
   ps: the partials that go through this voice's shaper and EQ, or 0. */
static void dv_render(struct dv *v, struct mt *mt, struct ps *ps, float *out, int nb, u32 blk, float gain) {
    const struct dv_drv *d = &v->d;
    float oe[4], ne[4], os[4], me[32], *mp = me, s, u, w, g;
    int i, k, noise, osc, reset, metal;
    if (mt && !mt->st) mt = 0;
    if (!dv_active(v) && !mt && !ps) return;
    metal = mt || ps;
    if (mt) mt_render(mt, me, nb);               /* 8 blocks at most */
    else if (ps) for (i = 0; i < 4 * nb; i++) me[i] = 0.0f;
    if (ps) ps_render(ps, me, nb, 1.0f);
    for (; nb > 0; nb--, blk++, out += 4, mp += 4) {
        osc = v->ost != DVS_OFF;
        reset = 0;
        if (osc) { reset = dv_osc_env(v, oe); dv_osc(v, os, blk); if (reset) dv_reset_osc(v); }
        noise = v->nst != DVS_OFF;
        if (noise) { dv_noise_env(v, ne); noise = v->g[DVG_NOISE] > 0.0f || d->g[DVG_NOISE] > 0.0f; }
        if (v->smooth) {
            for (i = k = 0; i < DVG_N; i++) {
                s = d->g[i] - v->g[i];
                if (dm_abs(s) > 1e-5f) { v->g[i] += s * DV_SMOOTH; k = 1; }
                else v->g[i] = d->g[i];
            }
            v->smooth = (unsigned char)k;
        }
        if (!osc && !noise && v->nst == DVS_OFF && !metal) {
            if (dm_abs(v->es1) + dm_abs(v->es2) < 1e-5f || v->g[DVG_EQ] == 0.0f) {
                v->es1 = v->es2 = 0.0f;
                v->tail = 0;
                return;
            }
        }
        g = v->g[DVG_OUT] * gain;
        for (k = 0; k < 4; k++) {
            s = osc ? os[k] * oe[k] * v->g[DVG_OSC] : 0.0f;
            if (noise) {
                u = dm_noise(&v->seed) * d->ngain;
                v->ns1 += d->nf.p6 * v->ns2;
                w = d->nf.p0 * u - v->ns1 - d->nf.p7 * v->ns2;
                v->ns2 += d->nf.p6 * w;
                s += (d->nf.c1 * v->ns1 + d->nf.c2 * v->ns2 + d->nf.cv * w) * ne[k] * v->g[DVG_NOISE];
            }
            if (metal) s += mp[k];
            s = dv_shaper(d, s * v->g[DVG_DRIVE]);
            if (v->g[DVG_EQ] != 0.0f) {
                v->es1 += d->eq.p6 * v->es2;
                w = d->eq.p0 * s - v->es1 - d->eq.p7 * v->es2;
                v->es2 += d->eq.p6 * w;
                s += v->g[DVG_EQ] * (d->eq.c2 * v->es2 + d->eq.cv * w);
            }
            out[k] += s * g;
        }
        v->tail = v->g[DVG_EQ] != 0.0f;
    }
}

#endif
