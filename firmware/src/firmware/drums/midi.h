/* 404Next drums: what comes in by MIDI, read a byte at a time beside 1.07's own reading, and the MIDI clock's time. What
   each message does is in mpage.h; the host tests run this too.

   1.07 hands each byte of its MIDI input to a routine whose address is in its RAM: drums.c puts mi_in before it. A
   channel's message is gathered whole, then goes either to the drums or on to 1.07, its first byte always with it: the
   sender may leave that out ("running status"), and 1.07 would miss it after a message it never saw. All else goes on
   as it comes, and what the drums need of it is also theirs. */
#ifndef DRUM_MIDI_H
#define DRUM_MIDI_H
#include "bank.h"

enum { MI_OFF = 0x80, MI_ON = 0x90, MI_CC = 0xB0, MI_PROGRAM = 0xC0, MI_BEND = 0xE0, MI_PLACE = 0xF2, MI_CLOCK = 0xF8, MI_START = 0xFA,
       MI_CONTINUE = 0xFB, MI_STOP = 0xFC };

/* The channels, 0..15, are in a byte of the bank (0 in the files made before): each one's difference from these. */
#define MI_DRUMS(b)  (((b) >> 4 ^ 9) & 15)       /* 10 at first */
#define MI_BASS(b)   (((b) ^ 10) & 15)           /* 11 */
#define MI_CHANNELS(d, b) ((u8)(((d) ^ 9) << 4 | ((b) ^ 10)))

#pragma GCC push_options
#pragma GCC optimize ("Os")                      /* nothing here takes long */

struct mi_parse { u8 st, n, d[2]; };             /* the message under way: its first byte (0 none), what follows it */

/* From the includer. mi_pass: a byte goes on to 1.07. mi_take: a whole message, `st` with its channel; not 0: 1.07
   doesn't get it. mi_time: MI_PLACE and what comes after, which 1.07 gets anyway. */
static void mi_pass(int c);
static int mi_take(int st, int x, int y);
static void mi_time(int st, int x, int y);

static void mi_byte(struct mi_parse *m, int c) {
    int n, i;
    if (c >= 0xF8) {                             /* may come in the middle of a message */
        if (c == MI_CLOCK || (c >= MI_START && c <= MI_STOP)) mi_time(c, 0, 0);
        mi_pass(c);
        return;
    }
    if (c & 0x80) {
        m->st = (u8)(c < 0xF0 || c == MI_PLACE ? c : 0);
        m->n = 0;
        if (c >= 0xF0) mi_pass(c);
        return;
    }
    if (!m->st) { mi_pass(c); return; }          /* a SysEx's, or none we know */
    if (m->st == MI_PLACE) mi_pass(c);
    m->d[m->n++] = (u8)c;
    n = (m->st & 0xE0) == 0xC0 ? 1 : 2;
    if (m->n < n) return;
    m->n = 0;
    if (m->st == MI_PLACE) { m->st = 0; mi_time(MI_PLACE, m->d[0], m->d[1]); return; }
    if (mi_take(m->st, m->d[0], n > 1 ? m->d[1] : 0)) return;
    mi_pass(m->st);
    for (i = 0; i < n; i++) mi_pass(m->d[i]);
}

/* ------------------------------------------------------------------ the clock: 24 a beat, 8 of the sequencer's ticks each */

#define MI_TICKS 8
#define MI_LOST  13230                           /* frames without one, 0.3 s: it is gone */
#define MI_BEAT  24
struct mi_clock {
    unsigned at[MI_BEAT], last;                  /* when the last ones came, in frames */
    float rate;                                  /* ticks a frame, over the last beat */
    u8 i, n;                                     /* the next in at; how many of the times between them are known */
    u8 on;
};

DM_INLINE int mi_alive(const struct mi_clock *c, unsigned now) { return c->on && now - c->last < MI_LOST; }

/* One came. bpm: the tempo to go by until a second one says. */
static void mi_tick(struct mi_clock *c, unsigned now, int bpm) {
    int k;
    if (!mi_alive(c, now)) { c->on = 1; c->n = c->i = 0; }
    else if (c->n < MI_BEAT) c->n++;
    k = c->i - c->n;
    if (k < 0) k += MI_BEAT;
    c->rate = c->n ? (float)(int)(MI_TICKS * c->n) / (float)(int)(now - c->at[k] + !(now - c->at[k])) : (float)bpm * (MI_TICKS * MI_BEAT / (60.0f * 44100.0f));
    c->at[c->i] = c->last = now;
    if (++c->i == MI_BEAT) c->i = 0;
}
/* Its tempo, or `was` while that is as good: the clock's times are a block apart at best. */
static int mi_bpm(const struct mi_clock *c, int was) {
    float x = c->rate * (60.0f * 44100.0f / (MI_TICKS * MI_BEAT));
    if (c->n < MI_BEAT || dm_abs(x - (float)was) < 0.8f) return was;
    was = (int)(x + 0.5f);
    return was < 60 ? 60 : was > 240 ? 240 : was;
}
/* How many ticks from the sequencer's tick p to where it should be. As a clock comes that is a whole number of clocks:
   the steps, 6 clocks each, sound right with theirs. led: the sequencer went by the clock already; else it only falls
   in with it. */
DM_INLINE int mi_onto(int p, int led) { return led ? MI_TICKS - (p & 7) : -p & 7; }
/* Between two of them, by the tempo: never up to the next. */
DM_INLINE int mi_between(const struct mi_clock *c, unsigned now, int p) {
    int t = (int)((float)(int)(now - c->last) * c->rate);
    if (t > MI_TICKS - 1) t = MI_TICKS - 1;
    t -= p & 7;
    return t > 0 ? t : 0;
}

#pragma GCC pop_options
#endif
