/* 404Next drums: their sounds and patterns, as they are in memory, on the card, and for the generator (../generator). */
#ifndef DRUM_BANK_H
#define DRUM_BANK_H

#include "dmath.h"                               /* u32 */

#define DR_NUMBERS  21                           /* of a sound: voice.h's DV_N */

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

struct dr_sound { u16 side[2][DR_NUMBERS]; };          /* morph fully left and fully right, 0..65535 */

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
    u8 nchain, extra[2], midi;                   /* extra: a bit for each sound, 16 first, that plays as its struct dx_sound;
                                                    midi: the channels (midi.h) */
    u8 chain[DR_CHAIN];
};

#endif
