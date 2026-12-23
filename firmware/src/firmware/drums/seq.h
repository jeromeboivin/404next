/* 404Next drums: the sequencer and its 16 effects, playing four voices. Runs in the audio interrupt for the drums
   you hear, and over a buffer for a resample (drums.c) and the tests: everything it changes is in its struct de,
   and the sounds and patterns it reads are in a struct dr_bank.

   Sixteen sounds share four voices, one for each column of the keys: sound n plays on lane n & 3, and cuts whatever
   that lane was playing. A pattern is 16 steps; a step holds, for each lane, which of its four sounds plays, how
   many times (1, 2, 3, 4, 6 or 8 in the step), and that hit's own pitch and morph where they are locked.

   Time is 48 ticks a step. Events fall on the voices' 4-sample blocks (0.09 ms). */
#ifndef DRUM_SEQ_H
#define DRUM_SEQ_H
#include "voice.h"

typedef unsigned short u16;
typedef unsigned char u8;

#define DR_SOUNDS   16
#define DR_PATTERNS 16
#define DR_STEPS    16
#define DR_LANES    4
#define DR_CHAIN    64
#define DR_TICKS    48                           /* a step */
#define DR_BEAT     (4 * DR_TICKS)
#define DR_BAR      (DR_STEPS * DR_TICKS)
#define DR_MAGIC    0x44525531u                  /* "DRU1": the saved file, a struct dr_bank */

#define DR_TIMES    0x0F                         /* a trigger byte: how many times, 0 none */
#define DR_GROUP(t) (((t) >> 4) & 3)
#define DR_ACCENT   0x80

struct dr_sound { u16 side[2][DV_N]; };          /* morph fully left and fully right, 0..65535 */

struct dr_pattern {
    struct { u8 trig[DR_STEPS]; u8 pm[DR_STEPS][2]; } lane[DR_LANES];     /* pm: pitch (128 = none), morph */
    u8 fx[DR_STEPS];                             /* 0 none; else the effect (low four bits, 16 as 0) and, in the
                                                    high four, the step it began in: DR_FX, dr_fx */
    u8 accent[2];                                /* a bit for each step, low byte first: carried by the transfer; what
                                                    sounds is the hit's own accent */
    u16 lock[2][DR_LANES];                       /* a bit for each step whose pitch [0], morph [1] is its own */
};

/* The effect bytes are the PO-32's, as two backups of real ones show them (docs/plans/drums-milestone.md): steps in a
   row keep the step their effect began in, so a sweep is in the same place whenever the pattern comes round. The 16th
   effect has 0 in the low bits; begun on step 1 it would read as none, and is written as begun a step before. */
#define DR_FX(b) ((b) ? ((b) & 15 ? (b) & 15 : 16) : 0)
static inline u8 dr_fx(int fx, int from) {
    if (!fx) return 0;
    if (fx == 16) return (u8)((from ? from : 15) << 4);
    return (u8)(from << 4 | fx);
}

struct dr_bank {
    u32 magic;
    struct dr_sound sound[DR_SOUNDS];
    struct dr_pattern pat[DR_PATTERNS];
    u8 knob[DR_SOUNDS][2];                       /* each sound's pitch and morph, as the knobs left them */
    u8 bpm, swing, level, follow;                /* swing: twelfths of a step the off steps come late, 0..11 */
    u8 nchain, extra[2], spare;                  /* extra: a bit for each sound, 16 first, that plays as its struct dx_sound */
    u8 chain[DR_CHAIN];
};

struct de_lane {
    struct dv v;
    u8 snd, pitch, morph, locked;                /* what it plays; locked: bit 0 pitch, bit 1 morph */
    u8 fresh, dirty, vel;                        /* fresh: v.d is this sound, plain, as the bank has it */
    u8 left, grain;                              /* hits still to come: of the step's multiple, of an effect's */
    u8 side;                                     /* the morph's nearer side when it was hit: whose partials play */
    u16 every, wait, gwait;                      /* ticks between the first, to the next; blocks to the next grain */
    float lev, atk;                              /* what the effect adds to the level and the attacks of this hit */
};

/* A section's partials and its loops of noise, as px_step makes them. ready is set last: until then the sound plays
   as the bank has it. */
struct dx_mem { const struct ps_ready *ready; const short *loops; };
struct de {
    const struct dr_bank *b;
    struct de_lane lane[DR_LANES];
    u32 blk;                                     /* 4-sample blocks since power-on */
    u32 frac;                                    /* of a tick, 2^20 = 1 */
    int tick;                                    /* in the pattern, 0..767; -1 before the first */
    int fxt, fxstep;                             /* ticks since the effect began, the step it repeats */
    int bnext;                                   /* the bouncing ball's next hit, in ticks since it began */
    u8 bcount, playing, pat, chainpos;
    u8 fx, fxfrom, hold, held;                   /* the effect playing, the step it began in; the one held (0 none) */
    u8 mute;                                     /* a bit for each lane */
    u8 bar;                                      /* counts pattern starts */
    u8 last;                                     /* the last step that played something */
    u8 skip[DR_LANES];                           /* a step (1..16) that lane leaves out once: it was just played by hand */
    const struct dx_sound (*dx)[2];              /* metal and partials (extra.h): each sound's two sides; 0: none here */
    const struct dx_mem (*mem)[2];               /* what is worked out for them */
    struct mt mt[DR_LANES];                      /* and what plays, beside each lane's voice, or in its place */
    struct ps ps[DR_LANES];
};

static void de_init(struct de *e, const struct dr_bank *b) {
    int i;
    unsigned char *p = (unsigned char *)e;
    for (i = 0; i < (int)sizeof *e; i++) p[i] = 0;
    e->b = b;
    e->tick = -1;
    mt_table();
    for (i = 0; i < DR_LANES; i++) {
        dv_init(&e->lane[i].v, 0x1234567u + 0x9E3779B9u * (u32)i);
        e->lane[i].snd = 255;
        e->mt[i].seed = 0x2345671u + 0x9E3779B9u * (u32)i;
        e->ps[i].seed = 0x3456712u + 0x9E3779B9u * (u32)i;
        e->ps[i].lenwant = e->ps[i].nlenwant = 1.0f;
    }
}

/* The metal or the partials of what lane l plays, 0 for a classic sound: of the side morph was nearer at the hit. As in
   pythonic, two metals blend (de_prepare), and partials don't: they are each side's up to the middle. */
DM_INLINE const struct dx_sound *de_extra(const struct de *e, const struct de_lane *l) {
    const struct dx_sound *d;
    if (!e->dx || l->snd >= DR_SOUNDS || !((e->b->extra[0] << 8 | e->b->extra[1]) >> l->snd & 1)) return 0;
    d = &e->dx[l->snd][l->side];
    return d->mt || (d->ps && e->mem && e->mem[l->snd][l->side].ready) ? d : 0;
}
DM_INLINE int de_sounds(const struct de *e, int i) { return dv_active(&e->lane[i].v) || e->mt[i].st || e->ps[i].st; }

/* ------------------------------------------------------------------ a sound with its knobs and its effect */

#define DE_OCTAVE 0.1003433319f

/* After the 21, for the metal and the partials: what pitch and the effects add to all their frequencies, to their
   decays, to their noise's. */
enum { DE_TUNE = DV_N, DE_LEN, DE_NLEN, DE_NUM };

/* Pitch moves everything that has a frequency, and the times and the modulation with it. */
DM_INLINE void de_pitch(float *n, float off) {
    float q = off * 0.25f;
    n[DE_TUNE] += off;
    n[DV_FREQ] += off; n[DV_FFREQ] += off; n[DV_EQFREQ] += off;
    if (n[DV_ATK] > 0.0f) n[DV_ATK] -= q;
    if (n[DV_NATK] > 0.0f) n[DV_NATK] -= q;
    n[DV_DCY] -= q; n[DV_NDCY] -= q;
    n[DV_MRATE] += off * 0.5f;
}

/* The pitch knob: 0..255, 128 in the middle, 15 semitones each way. */
#define DE_PITCH(k) ((float)((k) - 128) * (1.0f / 1024.0f))

/* The effects that change the sound, on its 21 numbers: t ticks into the effect (after the developer of the synth's
   own account of the PO-32's 16 effects, see docs/plans/drums-milestone.md). */
static void de_effect(const struct de *e, const struct de_lane *l, float *n) {
    int t = e->fxt, b = t;
    float p;
    while (b >= DR_BAR) b -= DR_BAR;
    p = (float)b * (1.0f / DR_BAR);              /* of a bar */
    switch (e->fx) {
    case 1: de_pitch(n, -DE_OCTAVE); break;
    case 2: n[DV_DIST] = 1.0f; n[DV_LEVEL] -= 0.125f; break;
    case 3: n[DV_DCY] += 0.25f; n[DV_NDCY] += 0.25f; n[DE_LEN] = n[DE_NLEN] = 0.25f; n[DV_LEVEL] -= 0.0625f; break;
    case 4:
        n[DV_DCY] += 0.0625f; n[DV_NDCY] += 0.0625f; n[DE_LEN] = n[DE_NLEN] = 0.0625f;
        n[DV_ATK] += l->atk; n[DV_NATK] += l->atk;
        break;
    case 5:
        b = t % (2 * DR_TICKS);
        p = (float)b * (4.0f / (2 * DR_TICKS));  /* 0..4: up, down through, up */
        de_pitch(n, 0.125f * (p < 1.0f ? p : p < 3.0f ? 2.0f - p : p - 4.0f));
        break;
    case 6: n[DV_EQFREQ] = p; n[DV_EQGAIN] = 0.5f + dm_min(p, 0.5f); break;
    case 7: de_pitch(n, 0.25f * p - 0.125f); break;                          /* its morph: de_prepare */
    case 8: de_pitch(n, 2.0f * DE_OCTAVE * dm_min((float)t * (1.0f / (2 * DR_TICKS)), 1.0f)); break;
    case 9:
        n[DV_MIX] += 0.25f; n[DV_NATK] -= 0.25f; n[DV_NDCY] -= 0.25f; n[DV_DCY] += 0.125f;
        n[DE_LEN] = 0.125f; n[DE_NLEN] = -0.25f;
        break;
    case 13:
        n[DV_MMODE] = 0.5f; n[DV_MAMT] = 1.0f; n[DV_MRATE] = 0.75f;
        n[DV_ATK] += 0.0625f; n[DV_NATK] += 0.0625f; n[DV_LEVEL] -= 0.0625f;
        break;
    case 14: n[DV_LEVEL] -= 0.0625f; break;
    case 15: n[DV_NENV] = 0.0f; n[DV_ATK] += 0.5f; n[DV_NATK] += 0.5f; break;
    }
    n[DV_LEVEL] += l->lev;
}

/* Effects whose sound changes as they go on: worked out again every 128 samples. */
#define DE_MOVING ((1u << 5) | (1u << 6) | (1u << 7) | (1u << 8))
/* Effects for which partials go through their lane's voice: its shaper, its EQ. */
#define DE_THRU(fx) ((fx) == 2 || (fx) == 6)

/* Where morph is, 0..1: the knob's or the step's, or swept by effect 7. */
DM_INLINE float de_morph(const struct de *e, const struct de_lane *l) {
    return e->fx == 7 ? (float)(e->fxt % DR_BAR) * (1.0f / DR_BAR) : (float)l->morph * (1.0f / 255.0f);
}

/* Partials at a level, dry, or through the voice while an effect needs it; n is the sound with the effect. */
static void de_section(struct de *e, struct de_lane *l, struct ps *ps, float *n) {
    float b = n[DV_LEVEL], was = ps->level;
    /* as dv_derive's level, dv_hz, and the decays */
    ps->level = b <= 0.0666667f ? 0.0f : de_exp10((60.0f * b - 49.0f - 1.0f / b) * 0.05f) * (0.5f * 0.75f);
    ps->want = n[DE_TUNE] == 0.0f ? 1.0f : de_exp2(n[DE_TUNE] * 9.965784285f);
    ps_lengthen(ps, de_exp10(3.0f * n[DE_LEN]), de_exp10(3.0f * n[DE_NLEN]));
    if (!DE_THRU(e->fx) && !(ps->st && ps->thru)) return;
    if (e->fx != 2) n[DV_DIST] = 0.0f;           /* only what the effect does: the sound's own is in the partials */
    if (e->fx != 6) n[DV_EQGAIN] = 0.5f;
    dv_derive(&l->v.d, n);
    if (!ps->st) return;                         /* de_hit does the rest */
    if (!ps->thru && !dv_active(&l->v)) {        /* from how it sounds now, */
        l->v.g[DVG_DRIVE] = 1.0f;
        l->v.g[DVG_EQ] = 0.0f;
        l->v.g[DVG_OUT] = was;
    }
    ps->thru = 1;
    dv_undrive(&l->v);
    l->v.smooth = 1;                             /* gliding there */
}

/* The lane's sound at its knobs, with the effect, into its voice. */
static void de_prepare(struct de *e, struct de_lane *l) {
    const u16 *s = e->b->sound[l->snd].side[0], *t = e->b->sound[l->snd].side[1];
    const struct dx_sound *x;
    struct mt_sound mix;
    float n[DE_NUM], m, a, b;
    int i;
    if (l->fresh && !l->dirty && !e->fx) return;
    if (!(l->locked & 1)) l->pitch = e->b->knob[l->snd][0];
    if (!(l->locked & 2)) l->morph = e->b->knob[l->snd][1];
    m = de_morph(e, l);
    x = de_extra(e, l);
    if (x) {
        s = t = x->n;
        if (x->mt) {
            const struct dx_sound *y = e->dx[l->snd];
            if (y[0].mt && y[1].mt) { s = y[0].n; t = y[1].n; mt_blend(&mix, y[0].mt, y[1].mt, m); }
            else mix = *x->mt;
        }
    }
    for (i = 0; i < DV_N; i++) {
        a = (float)(int)s[i];
        b = (float)(int)t[i];
        n[i] = (a + (b - a) * m) * (1.0f / 65536.0f);
    }
    n[DE_TUNE] = n[DE_LEN] = n[DE_NLEN] = 0.0f;
    if (l->pitch != 128) de_pitch(n, DE_PITCH(l->pitch));
    if (e->fx) de_effect(e, l, n);
    for (i = 0; i < DV_N; i++) n[i] = dm_clamp(n[i], 0.0f, 1.0f);
    l->fresh = e->fx == 0;
    l->dirty = 0;
    if (x && x->ps) { de_section(e, l, &e->ps[l - e->lane], n); return; }
    dv_derive(&l->v.d, n);
    dv_changed(&l->v, n);
    if (x) mt_derive(&e->mt[l - e->lane], &mix, n[DE_TUNE] == 0.0f ? 1.0f : de_exp2(n[DE_TUNE] * 9.965784285f), de_exp10(3.0f * n[DE_LEN]));
}

/* The bank's sound n changed (its numbers or its knobs), or all of them (n < 0): heard at once. */
static void de_touch(struct de *e, int n) {
    int i;
    for (i = 0; i < DR_LANES; i++) if (n < 0 || e->lane[i].snd == n) e->lane[i].dirty = 1;
}

/* ------------------------------------------------------------------ hits */

#ifndef DE_HIT
#define DE_HIT(e, l)                             /* the tests' log */
#endif
static void de_hit(struct de *e, struct de_lane *l) {
    const struct dx_sound *x;
    const struct dx_mem *m;
    int i = (int)(l - e->lane), k;
    float vel = (float)(int)l->vel;
    if (!(l->locked & 2)) l->morph = e->b->knob[l->snd][1];
    k = e->fx == 7 ? e->fxt % DR_BAR >= DR_BAR / 2 : l->morph >> 7;
    if (k != l->side) { l->side = (u8)k; l->fresh = 0; }
    de_prepare(e, l);
    DE_HIT(e, l);
    x = de_extra(e, l);
    if (!x || !x->mt) mt_release(&e->mt[i]);
    if (x && x->ps) {
        if (l->v.ost < DVS_RELEASE || l->v.nst < DVS_RELEASE) dv_choke(&l->v);
        m = &e->mem[l->snd][l->side];
        ps_start(&e->ps[i], x->ps, m->ready, m->loops, vel);
        e->ps[i].thru = DE_THRU(e->fx);
        if (e->ps[i].thru) { for (k = 0; k < DVG_N; k++) l->v.g[k] = l->v.d.g[k]; l->v.smooth = 0; }
        return;
    }
    ps_release(&e->ps[i]);
    dv_trigger(&l->v, vel);
    if (x) mt_start(&e->mt[i], vel);
}

/* Sound snd on its lane; pm: the step's own pitch and morph where locked says so (0 when played by hand). */
static void de_sound(struct de *e, int snd, int vel, const u8 *pm, int locked) {
    struct de_lane *l = &e->lane[snd & 3];
    u8 pi = locked & 1 ? pm[0] : e->b->knob[snd][0], mo = locked & 2 ? pm[1] : e->b->knob[snd][1];
    if (l->snd != snd || l->pitch != pi || l->morph != mo) l->fresh = 0;
    l->snd = (u8)snd;
    l->pitch = pi;
    l->morph = mo;
    l->locked = (u8)locked;
    l->vel = (u8)vel;
    l->left = l->grain = 0;
    l->lev = l->atk = 0.0f;
    if (e->fx == 14) { l->grain = 7; l->gwait = 121; }        /* 11 ms */
}

DM_INLINE int de_any(const struct dr_pattern *p, int s) {
    return ((p->lane[0].trig[s] | p->lane[1].trig[s] | p->lane[2].trig[s] | p->lane[3].trig[s]) & DR_TIMES) != 0;
}

/* Ticks between a multiple's hits, over two steps. */
static const u8 de_every[9] = { 0, 96, 48, 32, 24, 19, 16, 13, 12 };

/* Every hit of step s. slow: 1, or 2 at half rate; lev, atk: the effect's; soft: 0..32 thirty-seconds off. */
static void de_step(struct de *e, int s, int slow, float lev, float atk, int soft) {
    const struct dr_pattern *p = &e->b->pat[e->pat];
    int i, t, m, vel, lk;
    struct de_lane *l;
    if (de_any(p, s)) e->last = (u8)s;
    for (i = 0; i < DR_LANES; i++) {
        t = p->lane[i].trig[s];
        m = t & DR_TIMES;
        if (e->skip[i] == s + 1) { e->skip[i] = 0; continue; }
        if (!m || e->mute >> i & 1) continue;
        vel = t & DR_ACCENT ? 127 : 64;
        vel -= (vel * soft) >> 5;
        lk = (p->lock[0][i] >> s & 1) | (p->lock[1][i] >> s & 1) << 1;
        de_sound(e, i + 4 * DR_GROUP(t), vel < 1 ? 1 : vel, p->lane[i].pm[s], lk);
        l = &e->lane[i];
        l->lev = lev;
        l->atk = atk;
        if (m > 1 && m <= 8) { l->left = (u8)(m - 1); l->every = l->wait = (u16)(de_every[m] >> (2 - slow)); }
        de_hit(e, l);
    }
}

/* ------------------------------------------------------------------ time */

/* Starts effect fx (0: none), begun in step from: time counts from there, and the effects that repeat a step repeat
   that one (or the last one that played something). */
static void de_setfx(struct de *e, int fx, int from) {
    e->fx = (u8)fx;
    e->fxfrom = (u8)from;
    e->fxt = e->tick < 0 ? 0 : (e->tick - from * DR_TICKS + DR_BAR) % DR_BAR;
    e->fxstep = de_any(&e->b->pat[e->pat], from) ? from : e->last;
    e->bnext = 0;
    e->bcount = 0;
    de_touch(e, -1);
}

/* The hits of this tick. */
static void de_play(struct de *e) {
    const struct dr_pattern *p = &e->b->pat[e->pat];
    int t = e->tick, f = e->fxt, s, k, n;
    switch (e->fx) {
    case 1:                                      /* at half the speed: a step every two */
        if (f & 1) return;
        t = (e->tick - f + (f >> 1)) % DR_BAR;   /* from the step it began in; the pattern went round since */
        if (t < 0) t += DR_BAR;
        s = t / DR_TICKS;
        if (t == s * DR_TICKS) de_step(e, s, 2, 0.0f, 0.0f, 0);
        return;
    case 4:                                      /* the step again every eighth, fading out and back */
        if (f % (2 * DR_TICKS)) return;
        k = f / (2 * DR_TICKS) & 7;
        if (k > 4) k = 8 - k;
        de_step(e, e->fxstep, 1, (float)k * -0.125f, (float)k * (1.0f / 128.0f), 0);
        return;
    case 10:                                     /* three of a beat's four steps, evenly: 6/8 */
        n = t % DR_BEAT;
        if (n % (DR_BEAT / 3)) return;
        s = t / DR_BEAT * 4 + n / (DR_BEAT / 3);
        if (n == DR_BEAT / 3 * 2 && !de_any(p, s)) s++;
        de_step(e, s, 1, 0.0f, 0.0f, 0);
        return;
    case 11: if (f % (DR_BAR / 24) == 0) de_step(e, e->fxstep, 1, 0.0f, 0.0f, 0); return;
    case 12: if (f % (DR_BAR / 32) == 0) de_step(e, e->fxstep, 1, 0.0f, 0.0f, 0); return;
    case 16:                                     /* a bouncing ball: quicker and softer for half a bar, then back */
        f %= DR_BAR;
        if (f == 0) { e->bnext = 0; e->bcount = 0; }
        if (f < e->bnext) return;
        k = f < DR_BAR / 2 ? DR_BAR / 2 - f : f - DR_BAR / 2;
        e->bnext = f + 12 + (84 * k) / (DR_BAR / 2);
        if (f < DR_BAR / 2) { n = e->bcount; if (e->bcount < 24) e->bcount++; }
        else n = e->bcount * (DR_BAR - f) / (DR_BAR / 2);
        de_step(e, e->fxstep, 1, 0.0f, 0.0f, n);
        return;
    }
    s = t / DR_TICKS;
    t -= s * DR_TICKS;
    if (t == (s & 1 ? e->b->swing * 4 : 0)) de_step(e, s, 1, 0.0f, 0.0f, 0);
}

/* One tick later. */
static void de_tick(struct de *e) {
    struct de_lane *l;
    int i, fx, from, s;
    if (++e->tick >= DR_BAR) {
        e->tick = 0;
        e->bar++;
        if (e->b->nchain) {
            if (++e->chainpos >= e->b->nchain) e->chainpos = 0;
            e->pat = e->b->chain[e->chainpos] & 15;
        }
    }
    e->fxt++;
    s = e->tick / DR_TICKS;
    if (e->hold) { fx = e->hold; from = fx == e->fx && e->held ? e->fxfrom : s; }
    else { fx = e->b->pat[e->pat].fx[s]; from = fx >> 4; fx = DR_FX(fx); }
    e->held = e->hold != 0;
    if (fx != e->fx || (fx && from != e->fxfrom)) de_setfx(e, fx, from);
    for (i = 0; i < DR_LANES; i++) {
        l = &e->lane[i];
        if (l->left && --l->wait == 0) { l->left--; l->wait = l->every; de_hit(e, l); }
    }
    de_play(e);
}

/* From the first step, of the chain's first pattern. */
static void de_start(struct de *e) {
    e->chainpos = 0;
    if (e->b->nchain) e->pat = e->b->chain[0] & 15;
    e->tick = -1;
    e->frac = 1u << 20;                          /* the first tick comes with the first block */
    e->last = 0;
    e->bar = 0;
    e->playing = 1;
}

static void de_stop(struct de *e) {
    int i;
    e->playing = 0;
    e->tick = -1;
    for (i = 0; i < DR_LANES; i++) e->lane[i].left = e->lane[i].grain = 0;
    if (e->fx != e->hold) de_setfx(e, e->hold, 0);
}

/* ------------------------------------------------------------------ sound */

/* The voices' blocks from..to; returns to. */
static int de_voices(struct de *e, float *out, int from, int to, float gain) {
    int i;
    if (to > from)
        for (i = 0; i < DR_LANES; i++) {
            struct ps *p = &e->ps[i];
            int thru = p->st && p->thru;
            dv_render(&e->lane[i].v, &e->mt[i], thru ? p : 0, out + 4 * from, to - from, e->blk + (u32)from, gain);
            if (p->st && !thru) ps_render(p, out + 4 * from, to - from, gain);
        }
    return to;
}

/* Ticks a block, 2^20 = 1: bpm x 48 x 4 / 60 x 4 / 44100. */
#define DE_INC(bpm) ((u32)(bpm) * 304u + ((u32)(bpm) * 90u >> 8))

/* Adds nb blocks to out. ticks < 0: at the bank's tempo; else this many ticks, all at the first block (following
   another clock). */
static void de_render(struct de *e, float *out, int nb, float gain, int ticks) {
    int b, i, from = 0, hit;
    u32 inc = DE_INC(e->b->bpm);
    struct de_lane *l;
    for (b = 0; b < nb; b++) {
        hit = 0;
        if (e->playing) {
            if (ticks < 0) { e->frac += inc; hit = (int)(e->frac >> 20); e->frac &= 0xFFFFF; }
            else if (b == 0) hit = ticks;
        } else if (e->fx != e->hold) de_setfx(e, e->hold, 0);
        else if (e->fx) {                        /* stopped, an effect held: it still moves */
            e->frac += inc;
            if (e->frac >> 20) { e->frac &= 0xFFFFF; e->fxt++; }
        }
        if (hit) from = de_voices(e, out, from, b, gain);
        while (hit-- > 0) de_tick(e);
        for (i = 0; i < DR_LANES; i++) {
            l = &e->lane[i];
            if (l->grain && --l->gwait == 0) {
                from = de_voices(e, out, from, b, gain);
                l->grain--;
                l->gwait = 121;
                de_hit(e, l);
            }
            if (!((e->blk + (u32)b) & 31) && l->snd < DR_SOUNDS && de_sounds(e, i) &&
                (l->dirty || (DE_MOVING >> e->fx & 1))) {
                from = de_voices(e, out, from, b, gain);
                l->dirty = 1;
                de_prepare(e, l);
            }
        }
    }
    de_voices(e, out, from, nb, gain);
    e->blk += (u32)nb;
}

DM_INLINE int de_active(const struct de *e) {
    return de_sounds(e, 0) || de_sounds(e, 1) || de_sounds(e, 2) || de_sounds(e, 3);
}

#endif
