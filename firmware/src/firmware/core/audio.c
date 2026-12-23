/* SP-404SX/A EXTRAfirmware: the audio path (one translation unit: included by extra.c) */
/* The audio path (every voice's fill, each block): built with GCC's plain -Os, as hardware-tested; everything else
   with build.py's size flags (SIZE_FLAGS), which only change how the code is laid out. */
#pragma GCC push_options
#pragma GCC optimize ("optimize-sibling-calls", "move-loop-invariants", "tree-ch", "code-hoisting", "if-conversion")
/* ------------------------------------------------------------------ audio */
typedef int (*fillfn)(void *obj, s16 *L, s16 *R, int *flag, int *frames);


static inline s16 lerp(int a, int b, u32 ph) {        /* ph: Q16 fraction < 1 */
    return (s16)(a + (((b - a) * (int)(ph >> 1)) >> 15));
}

/* Produce m outputs into oL/oR from source frames sL/sR (consumed in order).
   lim = source frames that are real audio (the rest is silence after the sample end).
   *bad = first output index that needed a frame beyond lim (unchanged if none).
   Returns frames consumed. Safe in place for the layouts used below: every source frame is
   read before the output slot at the same address is written. */
static int run(struct vstate *s, s16 *oL, s16 *oR, const s16 *sL, const s16 *sR,
               int m, u32 r, int lim, int *bad) {
    int k = 0;
    u32 ph = s->ph;
    int aL = s->aL, aR = s->aR, bL = s->bL, bR = s->bR;
    for (int j = 0; j < m; j++) {
        while (ph >= UNITY) {
            ph -= UNITY;
            aL = bL; aR = bR;
            bL = sL[k]; bR = sR[k];
            k++;
        }
        if (k > lim && *bad < 0) *bad = j;
        oL[j] = lerp(aL, bL, ph);
        oR[j] = lerp(aR, bR, ph);
        ph += r;
    }
    s->ph = ph; s->aL = aL; s->aR = aR; s->bL = bL; s->bR = bR;
    return k;
}

static int frames_needed(u32 ph, int m, u32 r) {        /* floor(ph + (m-1)*r): frames consumed by m outputs */
    return (int)((ph + (u32)(m - 1) * r) >> 16);
}

/* Card streaming. A long sample plays from its RAM head, then from two 24 KB card buffers in turn; Roland's fill
   ends the voice when the buffer it needs isn't loaded, and flags a finished buffer in *flag (one bit per call).
   Its caller refills that buffer after the call: directly during playback, but during the 4-5 blocks a voice start
   renders at once only through the sample task's queue, run after the start, as is the second buffer's first load.
   Faster than ~1.4x (stereo) a start runs out of data and the note stops after its head (issue #1); faster than
   1.5x a block can also finish two buffers. So a faster voice refills a finished buffer itself, right after the
   fill call, with the call Roland's playback service makes there (nothing is left in *flag for the caller), and
   loads the second buffer at the note's start. Normal speed and slower: Roland's own handling, as before. */
/* The start renders at most 5 blocks of 4096 frames from the RAM head (64 KB) and buffer 0 (24 KB): 45,056 frames mono,
   22,528 stereo. Only a note fast enough to get past them in its start loads buffer 1 itself at its first fill;
   slower ones leave that load to Roland's queue, run right after the start, as for a pad at normal speed (each card
   read inside a start delays the next note: chords of a long sample flammed). With 8 frames to spare. */
#define EARLY_MN ((u32)((45056 - 8) * 65536ULL / 20480))
#define EARLY_ST ((u32)((22528 - 8) * 65536ULL / 20480))
/* After a fill call: refill the buffer it finished. No flag: a faster note starts, and can reach the second buffer
   before Roland's queued load of it runs; load it now with a refill instead, as Roland does for pads it streams
   synchronously (cleared, the start doesn't queue the load). */
__attribute__((noinline)) static void stream_refill(void *obj, int *flag) {
    if (flag) {
        if (!*flag) return;
        *flag = 0;
    } else {
        if (!OBJ_I(obj, O_LOAD1)) return;
        OBJ_I(obj, O_LOAD1) = 0;
    }
    R_REFILL(obj);
}

/* Fetch n source frames into sL/sR: from Roland's fill until the sample ends, silence after. */
static inline __attribute__((always_inline)) void fetch(void *obj, s16 *sL, s16 *sR, int n, int *flag, fillfn orig,
                                                        u32 r, int *ended, int *real) {
    *real = n;
    if (n <= 0) return;
    if (!*ended) {
        int c = n;
        if (orig(obj, sL, sR, flag, &c) == 0) { *ended = 1; *real = c; }
        if (r > UNITY) stream_refill(obj, flag);
    } else *real = 0;
    for (int i = *real; i < n; i++) { sL[i] = 0; sR[i] = 0; }
}

int vari_fill(void *obj, s16 *L, s16 *R, int *flag, int *frames, fillfn orig) {
    int vi = OBJ_I(obj, O_VOICE), pad = OBJ_I(obj, O_PAD), F = *frames;
    if (vi < 0 || vi >= MAXV || pad < 0 || pad >= 120 || F <= 0)
        return orig(obj, L, R, flag, frames);
    struct vstate *s = &vari_vs[vi];
    u32 r = DIAG_VRET(chr_vratio(pad, vi, pad_ratio(pad)), vi);
    if (r == UNITY) {                                    /* normal speed: exactly stock */
        s->nxt = 0;
        return orig(obj, L, R, flag, frames);
    }
    if (OBJ_I(obj, O_CURSOR) + 1 != s->nxt) {          /* new note, loop restart, or speed just enabled */
        s->aL = s->aR = s->bL = s->bR = 0;
        s->ph = 2 * UNITY;                               /* consume 2 frames before the first output */
        if (r > (PAD_E(pad)[22] == 2 ? EARLY_ST : EARLY_MN) && OBJ_I(obj, O_CHUNKS) > 2)
            stream_refill(obj, 0);                       /* fast enough to reach it in the start: buffer 1, now */
    }
    int o = 0, ended = 0, bad = -1;
    s16 tL[8], tR[8];
    while (o < F) {
        int left = F - o, m = 0, n = 0, place = 0;
        if (r < UNITY) {                                 /* slower: source at the tail, one pass */
            m = left; n = frames_needed(s->ph, m, r); place = F - n;
            if (n > left) m = 0;
        } else {                                         /* faster: source one frame ahead, several passes */
            int cap = left - 1;
            if (cap >= 4 && (u32)cap * UNITY >= s->ph) {
                m = R_DIV((int)((u32)cap * UNITY - s->ph), (int)r) + 1;
                if (m > left) m = left;
                n = frames_needed(s->ph, m, r);
                while (m > 0 && n > cap) { m--; n = frames_needed(s->ph, m, r); }
                place = o + 1;
            }
        }
        int real, b = -1;
        if (m <= 0) {                                    /* last few outputs: one at a time via tL/tR */
            n = (int)(s->ph >> 16);
            if (n > 8) n = 8;                            /* ph < UNITY + r before an output: <= 8 for r < 8x */
            fetch(obj, tL, tR, n, flag, orig, r, &ended, &real);
            run(s, L + o, R + o, tL, tR, 1, r, real, &b);
            m = 1;
        } else {
            fetch(obj, L + place, R + place, n, flag, orig, r, &ended, &real);
            run(s, L + o, R + o, L + place, R + place, m, r, real, &b);
        }
        if (ended && bad < 0 && b >= 0) bad = o + b;
        o += m;
    }
    s->nxt = OBJ_I(obj, O_CURSOR) + 1;
    if (ended) { *frames = bad < 0 ? F : bad; return 0; }
    return 1;
}

/* ------------------------------------------------------------------ pan: sound */
/* Every voice's fill (fill_fwd / fill_rev, in place of vari_fill): vari_fill as before, then the pad's pan on the frames
   it made: balance law. Panned left, the right channel goes down linearly to silence at L50 and the left one stays as
   it is; panned right, the mirror. No boost anywhere. Centre: nothing touched (stock, bit for bit, as vari_fill
   leaves it). The pad in the feeder is a chromatic key's source, so keys use the source's pan. Q15 gain
   (50 - |pan|) * 655: 0.98 at L 1, 0 at L50.
   A mono pad plays one channel; one panned when it starts is started as two (pan_channels, vstart_stub) and its right
   channel is made here from the left one (Roland's mono copy fills only L): the near side at MONO_TRIM, the far side
   at MONO_TRIM x the gain. A voice keeps its channel count while it plays (a pad panned from C while it plays is panned
   from its next start).
   The pan is read once per fill, Roland's 4096-frame block: applied as it was, a pan moved while a voice plays stepped
   at every block boundary, ~10 times a second, and each step clicked. Now each voice's two levels glide, frame by
   frame across the block, from where they were to where the pad's pan is now (pan_gl, a step of 1/PAN_GLIDE of the
   way per frame: the whole way over a whole block; a block cut short by the sample's end stops part way); a new note
   starts on its pad's pan. */
#ifndef MONO_TRIM
#define MONO_TRIM 32768           /* a panned mono pad's near side, Q15: 32768 = unity, 23170 = -3 dB */
#endif
#define PAN_GLIDE 4096            /* Roland's block: a glide's frames (a power of 2: the step is a shift by 12) */
/* A voice's two levels (left, right) as Q15 << 12 (32768 << 12: as made), and its feeder's cursor after its last fill
   + 1 (as vari_fill's nxt: 0 never matches; a fill that doesn't start there is a new note, or a loop's restart: on its
   pan at once). In the RAM taken from Roland's heap, after chop mode's slots (link.ld: .panram), cleared with the
   other tables there (chop_tick). */
int pan_gl[MAXV][3] SECT(".panram");
NOINLINE int pan_fill(void *obj, s16 *L, s16 *R, int *flag, int *frames, fillfn orig) {
    int c = OBJ_I(obj, O_CURSOR), r = vari_fill(obj, L, R, flag, frames, orig), pad = OBJ_I(obj, O_PAD),
        vi = OBJ_I(obj, O_VOICE), v, n, t0, t1, a0, a1, d0, d1, *a;
    s16 *x;
    if ((unsigned)pad >= 120 || (unsigned)vi >= MAXV) return r;
    if (chr_pv[vi].pad && chr_pv[vi].key) chr_pblk = 1;     /* a POL note's block (chr_fillbrk; a fresh start of
                                                                another pad clears pad, not key) */
    x = R;                                                   /* where the right channel is made from */
    if (PAD_E(pad)[22] != 2) {                               /* mono: only a voice started as two channels */
        if (*(const int *)(*(const char *const *)(VOICES + 24 * vi + 8) + 4) != 2) return r;
        x = L;
    }
    a = pan_gl[vi];
    v = pan_tab.v[pad];
    t0 = t1 = 32768 << 12;                                   /* the levels this pan asks for */
    if (v > 0) t0 = (50 - v) * (655 << 12);
    if (v < 0) t1 = (50 + v) * (655 << 12);
    if (x == L && MONO_TRIM < 32768) { t0 = ((t0 >> 12) * MONO_TRIM) >> 3; t1 = ((t1 >> 12) * MONO_TRIM) >> 3; }
    if (c + 1 != a[2]) { a[0] = t0; a[1] = t1; }            /* a new note (or a loop's restart): on its pan */
    a[2] = OBJ_I(obj, O_CURSOR) + 1;
    a0 = a[0]; a1 = a[1];
    d0 = (t0 - a0) >> 12; d1 = (t1 - a1) >> 12;              /* from where the levels are, over the block */
    a[0] = t0; a[1] = t1;                                    /* there (to within a step after a whole block) */
    if (x == R && t0 == t1 && !(d0 | d1)) return r;          /* stereo at centre, settled: untouched */
    for (n = 0; n < *frames; n++) {
        int l = L[n], m = x[n];                              /* (mono: x is L, read before it is written) */
        a0 += d0; a1 += d1;
        L[n] = (s16)((l * (a0 >> 12)) >> 15);
        R[n] = (s16)((m * (a1 >> 12)) >> 15);
    }
    return r;
}
/* Every voice's fill (fill_fwd / fill_rev, in place of pan_fill since v2.40's test build H): pan_fill as before, then a
   POL note's own velocity on the frames it made (chr_pv[v].vel, 1..126; 127 and the voices of other pads: nothing, bit
   for bit). Roland keeps one velocity per pad and its mixer applies it to every voice of the pad (linearly: sample x
   level x velocity, 0x0C093000), so POL notes start at 127 (chr_play) and each is scaled here, vel / 127 as vel x 258
   in Q15: L for a one-channel voice, L and R for two (a stereo pad, a panned mono one). */
NOINLINE int pol_fill(void *obj, s16 *L, s16 *R, int *flag, int *frames, fillfn orig) {
    int r = pan_fill(obj, L, R, flag, frames, orig), pad = OBJ_I(obj, O_PAD), vi = OBJ_I(obj, O_VOICE), g, n, two;
    if ((unsigned)pad >= 120 || (unsigned)vi >= MAXV) return r;
    g = chr_pv[vi].vel;
    if (!g || g >= 127) return r;
    g *= 258;
    two = PAD_E(pad)[22] == 2 || *(const int *)(*(const char *const *)(VOICES + 24 * vi + 8) + 4) == 2;
    for (n = 0; n < *frames; n++) {
        L[n] = (s16)((L[n] * g) >> 15);
        if (two) R[n] = (s16)((R[n] * g) >> 15);
    }
    return r;
}

#pragma GCC pop_options
