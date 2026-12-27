/* 404Next conversion: from the drums' patterns (../drums/bank.h) to a pattern of the SP-404's (../steps/steps.h) and the
   samples it plays. Integers only; the host tests run it too (src/tests/test_convert.c).

   The pads. Sounds 1 to 8 are always on pads 1 to 8, so patterns converted one after the other into the same bank share
   their samples. The others only when the pattern plays them: 9 to 12 on their own pads, 13 to 16 on pads left. Then, while
   there are pads left from 9 to 12, the hits with a pitch or a morph of their own; past that, they play the plain sound.

   The hits. A step is 24 ticks here, 48 there. As in the drums, a column's next hit cuts off the repeats still to come. */
#ifndef CONVERT_TRACKS_H
#define CONVERT_TRACKS_H
#include "../drums/bank.h"
#include "../steps/steps.h"

#define CV_PADS  12
#define CV_NONE  255
#define CV_STEP  24

/* A pad: the sound (CV_NONE: nothing), its knobs; and the volume of its plain hits, an accent's being 127. */
struct cv_pad { u8 key, pitch, morph, vol; u8 accent; };

/* The chain, or the one pattern heard. */
static int cv_bars(const struct dr_bank *b) { return b->nchain > 1 ? b->nchain : 1; }
static const struct dr_pattern *cv_bar(const struct dr_bank *b, int heard, int i) {
    return &b->pat[(b->nchain > 1 ? b->chain[i] : heard) & 15];
}

/* The hit of lane l at step s: 0, or its times, with its sound, pitch and morph. */
static int cv_hit(const struct dr_bank *b, const struct dr_pattern *p, int l, int s, struct cv_pad *h) {
    int t = p->lane[l].trig[s], k = l + 4 * DR_GROUP(t);
    if (!(t & DR_TIMES)) return 0;
    h->key = (u8)k;
    h->pitch = p->lock[0][l] >> s & 1 ? p->lane[l].pm[s][0] : b->knob[k][0];
    h->morph = p->lock[1][l] >> s & 1 ? p->lane[l].pm[s][1] : b->knob[k][1];
    h->accent = (t & DR_ACCENT) != 0;
    return (t & DR_TIMES) > 8 ? 1 : t & DR_TIMES;
}

/* The pad that plays h as it is, or -1. */
static int cv_same(const struct cv_pad *pad, const struct cv_pad *h) {
    int i;
    for (i = 0; i < CV_PADS; i++)
        if (pad[i].key == h->key && pad[i].pitch == h->pitch && pad[i].morph == h->morph) return i;
    return -1;
}
/* Or its sound at least. */
static int cv_find(const struct cv_pad *pad, const struct cv_pad *h) {
    int i = cv_same(pad, h);
    if (i < 0) for (i = CV_PADS - 1; i >= 0 && pad[i].key != h->key; i--) ;
    return i;
}
static void cv_set(struct cv_pad *p, int key, int pitch, int morph) {
    p->key = (u8)key; p->pitch = (u8)pitch; p->morph = (u8)morph; p->vol = 127; p->accent = 0;
}
static int cv_left(const struct cv_pad *pad, int from) {
    int i;
    for (i = from; i < CV_PADS; i++) if (pad[i].key == CV_NONE) return i;
    return -1;
}

/* What goes on each pad. How many hits there are; -1 when the pattern plays more sounds than there are pads. */
static int cv_plan(const struct dr_bank *b, int heard, struct cv_pad *pad) {
    struct cv_pad h;
    unsigned used = 0;
    int i, l, s, n = 0;
    for (i = 0; i < CV_PADS; i++) pad[i].key = CV_NONE;
    for (i = 0; i < cv_bars(b); i++)
        for (l = 0; l < DR_LANES; l++)
            for (s = 0; s < DR_STEPS; s++)
                if (cv_hit(b, cv_bar(b, heard, i), l, s, &h)) { used |= 1u << h.key; n++; }
    for (i = 0; i < CV_PADS; i++) if (used >> i & 1) cv_set(&pad[i], i, b->knob[i][0], b->knob[i][1]);
    for (i = CV_PADS; i < DR_SOUNDS; i++) {
        if (!(used >> i & 1)) continue;
        l = cv_left(pad, 8);
        if (l < 0) l = cv_left(pad, 0);
        if (l < 0) return -1;
        cv_set(&pad[l], i, b->knob[i][0], b->knob[i][1]);
    }
    for (i = 0; i < 8; i++) if (pad[i].key == CV_NONE) cv_set(&pad[i], i, b->knob[i][0], b->knob[i][1]);
    for (i = 0; i < cv_bars(b); i++)
        for (l = 0; l < DR_LANES; l++)
            for (s = 0; s < DR_STEPS; s++) {
                int at;
                if (!cv_hit(b, cv_bar(b, heard, i), l, s, &h)) continue;
                if (cv_same(pad, &h) < 0 && (at = cv_left(pad, 8)) >= 0) cv_set(&pad[at], h.key, h.pitch, h.morph);
                if (h.accent) pad[cv_find(pad, &h)].accent = 1;
            }
    return n;
}

/* Halves of ticks between a step's hits, by how many it has: seq.h's de_every. */
static const u8 cv_every[9] = { 0, 48, 24, 16, 12, 9, 8, 6, 6 };

/* The pattern's hits, on the pads from `first` (0..119) on. 0, or -1 when the list is full. */
static int cv_hits(const struct dr_bank *b, int heard, const struct cv_pad *pad, int first, struct se *to) {
    int bars = cv_bars(b), steps = bars * DR_STEPS, end = bars * SE_BAR, l, i, j, k, n, p, t, at, until, off;
    struct cv_pad h, x;
    to->n = 0;
    to->bars = bars;
    for (l = 0; l < DR_LANES; l++)
        for (i = 0; i < steps; i++) {
            n = cv_hit(b, cv_bar(b, heard, i >> 4), l, i & 15, &h);
            if (!n) continue;
            p = cv_find(pad, &h);
            off = i & 1 ? b->swing * 2 : 0;
            at = i * CV_STEP + off;
            until = at + end;
            for (j = i + 1; n > 1 && j < i + 3; j++) {                       /* its repeats last two steps at most */
                k = j >= steps ? j - steps : j;
                if (!cv_hit(b, cv_bar(b, heard, k >> 4), l, k & 15, &x)) continue;
                until = j * CV_STEP + (j & 1 ? b->swing * 2 : 0);
                break;
            }
            if (p < 0) continue;                                             /* its sound is silent */
            for (k = 0; k < n; k++) {
                t = at + (k * cv_every[n] >> 1);
                if (t >= until) break;
                if (t >= end) t -= end;
                j = se_add(to, (unsigned)t, first + p, n == 1 ? CV_STEP - off : cv_every[n] >> 1);
                if (j < 0) return -1;
                to->h[j].v = h.accent ? 127 : pad[p].vol;
            }
        }
    return 0;
}
#endif
