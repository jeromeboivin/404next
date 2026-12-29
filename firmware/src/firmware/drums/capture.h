/* 404Next drums: a render through the sampler's effect that is on (docs/plans/bass-milestone.md, "Through an effect").
   Part of drums.c. The effect is the WSP's: what it makes of the drums only exists as they play, so this one takes as long
   as it lasts, and is heard. The drums play to the effect's bus, and what the WSP plays comes back as when 1.07 resamples.

   It comes back some frames late. How many is measured each time, so nothing depends on a number that only the emulator
   gave: a click of one frame on the bus that has no effect, as quiet as still stands out of what is there, and the frame
   at which it returns. All is counted in frames of the audio interrupt, which takes one block in and gives one out.

   What is played was made before, by the tick, half a second ahead: the heaviest pieces of drums and bass, with the effect's
   way back beside them, take longer than a block has, but not all of them together (one was lost on the SP-404A).

   The interrupt: cap_mix, in place of the drums that are heard. The tick: capture(), in drums.c. */
#ifndef CAPTURE_H
#define CAPTURE_H

#define R_FXGET ((int (*)(int what))0x0C0A9E5C)            /* 1.07's effects task: 1, whether an effect is on */
#define R_STOPPAD ((void (*)(int pad))0x0C084B74)          /* a pad, whatever its GATE */
#define R_FXSET ((void (*)(int what, int v))0x0C0AAED4)    /* 4, what comes back: 0 the input, 2 what is played */

#define CAP_RING 32768           /* frames: 0.7 s, for a card that is busy. A power of 2 */
#define CAP_DRY  32768           /* frames made ahead, one channel. A power of 2 */
#define CAP_SEEK 4096            /* frames a click may take to return */

enum { BE_FULL = 1, BE_LOST, BE_QUIT };                      /* a bounce that failed: FUL, ERR, END */
enum { CAP_OFF, CAP_HEAR, CAP_CLICK, CAP_WAIT, CAP_PLAY };
static struct {
    volatile int on;
    volatile int quit;           /* CANCEL */
    volatile int peak, at;       /* the loudest frame heard since the tick put 0 there, and when */
    volatile unsigned clock;     /* the first frame of the block being made */
    volatile unsigned got;       /* frames of the render that are in the ring, ever */
    volatile unsigned took;      /* those the tick is done with */
    volatile unsigned made, used;    /* frames of the drums made, and played, ever */
    volatile int lost;           /* a block didn't come, the ring was full, or nothing was made yet */
    unsigned first, total;       /* the clock at the render's first frame, once back; the frames wanted */
    int click;                   /* its level on the bus */
    short *ring;                 /* left, right */
    short *dry;                  /* a quarter of what bounce_block makes: loud drums go over full scale here */
} cap;

/* Rounded off near the top: drums and bass together can go over it where neither does alone. */
#define LOUD (UNIT * 1024.0f / 127.0f)
#define KNEE 24000.0f
DM_INLINE float bend(float x) {
    float a = dm_abs(x), r = 32767.0f - KNEE;
    if (a <= KNEE) return x;
    a = dm_min((a - KNEE) * (0.5f / r), 1.0f);
    a = KNEE + r * a * (2.0f - a);
    return x < 0.0f ? -a : a;
}

/* What came back in this block: n frames. */
static __attribute__((noinline)) void cap_take(int n) {
    unsigned came = *(volatile unsigned *)(IN + 12), k = cap.clock - cap.first;
    const short *in = (const short *)(*(volatile unsigned *)(IN + 4) + ((unsigned)IN[0] << 10));
    short *to;
    int i, v;
    if (came - a.inn != 1 && cap.on == CAP_PLAY) cap.lost = 1;
    a.inn = came;
    if (cap.on != CAP_PLAY) {
        for (i = 0; i < n; i++) {
            v = in[i] < 0 ? -in[i] : in[i];
            if (v > cap.peak) { cap.peak = v; cap.at = (int)(cap.clock + (unsigned)i); }
        }
        return;
    }
    for (i = 0; i < n; i++, k++) {
        if (k >= cap.total) continue;            /* before the first, as after the last */
        if (k - cap.took >= CAP_RING) { cap.lost = 1; return; }
        to = cap.ring + (k & (CAP_RING - 1)) * 2;
        to[0] = in[i];
        to[1] = in[i + 32];
        cap.got = k + 1;
    }
}

/* 4 frames more of what is to be played. The tick, through dr_fp. */
static void cap_make(int x, int y) {
    short *to = cap.dry + (cap.made & (CAP_DRY - 1));
    int i, v;
    (void)x; (void)y;
    for (i = 0; i < 4; i++) buf[i] = 0.0f;
    de_render(&E2, buf, 1, (float)(int)B.level * LOUD, -1);
    for (i = 0; i < 4; i++) {
        v = (int)((E2.bass.b ? bend(buf[i]) : buf[i]) * 0.25f);
        to[i] = (short)(v > 32767 ? 32767 : v < -32768 ? -32768 : v);
    }
    cap.made += 4;
}
static void cap_fill(int n) {                    /* n times that, or until there is no more room */
    while (n-- > 0 && cap.made - cap.used < CAP_DRY) dr_fp(cap_make, 0, 0);
}

/* In place of the drums' block. Through dr_fp. */
static __attribute__((noinline)) void cap_mix(short *out, int n) {
    int i, c, v, t;
    cap_take(n);
    if (cap.on == CAP_CLICK) {
        cap.first = cap.clock;
        cap.peak = 0;
        out[64] = out[96] = (short)cap.click;    /* channels 2 and 3 */
        cap.on = CAP_WAIT;
    } else if (cap.on == CAP_PLAY) {
        if ((int)(cap.made - cap.used) < n) cap.lost = 1;
        else for (i = 0; i < n; i++, cap.used++) {
            t = cap.dry[cap.used & (CAP_DRY - 1)] * 127 / 256;
            for (c = 0; c < 64; c += 32) {
                v = out[i + c] + t;
                out[i + c] = (short)(v > 32767 ? 32767 : v < -32768 ? -32768 : v);
            }
        }
    }
    cap.clock += (unsigned)n;
}

#endif
