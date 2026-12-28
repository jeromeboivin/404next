/* 404Next generator: from what the models make to the drums' sounds and patterns (../drums/bank.h). Integers only.

   The model has 8 parts, each a track of its own; the drums have 4, a sound n playing on track n & 3. So two parts share
   a track, and where both have a hit the pad from 1 to 4 wins. */
#ifndef GENERATOR_TRACKS_H
#define GENERATOR_TRACKS_H
#include "../drums/bank.h"
#include "model.h"

/* Pads 1 to 8: main kick, main snare, clap, second kick, second snare, closed hat, open hat, percussion. */
static const unsigned char gt_part[GN_PARTS] = { 0, 4, 3, 1, 5, 6, 7, 2 };                 /* the model's part, from 0 */
/* And keys 9 to 16, that no generated pattern plays: tom, cowbell, cymbal, shaker, bass, synth, blip, zap. */
static const unsigned char gt_type[DR_SOUNDS] = { GN_BD, GN_SD, GN_CLAP, GN_BD, GN_SD, GN_CH, GN_OH, GN_PERC,
                                                  15, 5, 6, 13, 0, 14, 2, 16 };

/* What the knob gives a key, from left to right: kick, snare, clap, closed and open hat, cymbal, tom, percussion, cowbell,
   shaker, bass, synth, blip, zap, effect, fuzz, reverse. The model's 18th, `other`, is left out. */
#define GT_TYPES 17
static const unsigned char gt_order[GT_TYPES] = { 1, 12, 4, 3, 9, 6, 15, 10, 5, 13, 0, 14, 2, 16, 8, 7, 11 };

/* The density, 0..100, as the probability a hit needs: at 50 one half, 31 hits a pattern or so; from 14 to 50. */
static int gt_least(int density) { return density <= 50 ? 250 - (density * 625 >> 8) : 128 - ((density - 50) * 573 >> 8); }

/* How much softer a plain hit (velocity 64) than an accent (127): the model learnt from sounds where it can be all the way to
   silence, and one new sound in eight was heard on its accents alone. Here 19 dB at most; the accents stay as they were. */
#define GT_SOFTER 26214                          /* 0.4 */
static void gt_plain(unsigned short *sound) {
    int i;
    for (i = 18; i <= 19; i++) if (sound[i] > GT_SOFTER) sound[i] = GT_SOFTER;       /* ../drums/voice.h: DV_OVEL, DV_NVEL */
}

/* One slot of a set as a pattern: a hit where its probability is at least `least` (128: one half). Accents and fills are
   drawn from theirs, the same way each time for the same dice, so that another `least` only adds or takes hits. */
static void gt_pattern(const struct gn_set *set, int slot, int least, u32 dice, struct dr_pattern *to) {
    struct dr_pattern p;
    unsigned char *b = (unsigned char *)&p;
    int i, pad, s, at;
    for (i = 0; i < (int)sizeof p; i++) b[i] = 0;
    dice += (u32)slot * 0x9E3779B9u;
    for (pad = GN_PARTS - 1; pad >= 0; pad--)                                /* 1 to 4 come last, and win */
        for (s = at = 0; s < DR_STEPS; s++, at++) {
            u32 r = gn_random(&dice);
            const unsigned char *q;
            if (at == set->length[slot]) at = 0;                             /* a shorter one starts again */
            q = set->p[slot][gt_part[pad]][at];
            if (q[GN_HIT] < least || !q[GN_HIT]) continue;
            p.lane[pad & 3].trig[s] = (unsigned char)((pad >> 2) << 4 | ((r >> 24) < q[GN_ACCENT] ? DR_ACCENT : 0) |
                                                      ((r >> 16 & 255) < q[GN_FILL] ? 4 : 1));
        }
    for (i = 0; i < DR_LANES; i++)
        for (s = 0; s < DR_STEPS; s++)
            if (p.lane[i].trig[s] & DR_ACCENT) p.accent[s >> 3] |= (unsigned char)(1 << (s & 7));
    for (i = 0; i < (int)sizeof p; i++) ((unsigned char *)to)[i] = b[i];
}

/* The patterns that follow each other with this one among them, as a chain that begins with it; how many. */
static int gt_chain(const struct gn_set *set, int slot, unsigned char *chain) {
    int first = slot, last = slot, n = 0, i;
    while (first > 0 && set->chain >> (first - 1) & 1) first--;
    while (last < GN_SLOTS - 1 && set->chain >> last & 1) last++;
    for (i = slot; i <= last; i++) chain[n++] = (unsigned char)i;
    for (i = first; i < slot; i++) chain[n++] = (unsigned char)i;
    return n;
}
#endif
