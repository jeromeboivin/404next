/* The trim's detector on sounds made here: a drum pattern whose tempo drifts, and a hit between noises. How it does on
   music is trim_measure.py's to say. */
#include <math.h>
#include <stdio.h>
#include <stdlib.h>
#include "trim/detect.h"

static int fails;
#define CHECK(c, ...) do { if (!(c)) { printf("line %d: ", __LINE__); printf(__VA_ARGS__); printf("\n"); fails++; } } while (0)

enum { SECS = 80, N = SECS * TD_RATE, MAX = N / TD_HOP + 8 };
static short x[N];
static unsigned char m[4 * MAX], colour[TD_COLOURS * TD_PITCHES];
static int work[TD_ACF], beat[1024];
static struct td t;
static unsigned seed = 1;
static double noise(void) { seed = seed * 1664525u + 1013904223u; return (int)seed / 2147483648.0; }

static void add(int at, double freq, double len, double level) {
    int i;
    for (i = 0; i < (int)(len * 5 * TD_RATE) && at + i < N; i++) {
        double v = (freq > 0 ? sin(6.28318530718 * freq * i / TD_RATE) : noise()) * level * exp(-i / (len * TD_RATE)) * 32767 + x[at + i];
        x[at + i] = (short)(v > 32767 ? 32767 : v < -32768 ? -32768 : v);
    }
}
static void clear(double level) { int i; for (i = 0; i < N; i++) x[i] = (short)(noise() * level * 32767); }
static void load(int n) { int i; td_begin(&t, m, m + MAX, m + 2 * MAX, m + 3 * MAX, colour, MAX); for (i = 0; i < n; i += 1000) td_feed(&t, x + i, n - i < 1000 ? n - i : 1000); }

/* Beats from `at` s, `bpm` drifting by `drift` in all; bars of `bar`: a kick and a new bass note on the first, a snare, hats */
static double truth[1024];
static int drums(double at, double bpm, double drift, int bar) {
    int n = 0;
    clear(0.0003);
    while (at < SECS - 1) {
        double b = 60 / (bpm + drift * at / SECS);
        int i = (int)(at * TD_RATE), k = n % bar;
        truth[n++] = at;
        if (k == 0) { add(i, 55, .12, .5); add(i, 82.4 * (1 + n / bar % 3 * .25), b * .8, .15); }
        else add(i, k & 1 ? 0 : 62, .05, .3);
        add(i, 0, .01, .1); add(i + (int)(b / 2 * TD_RATE), 0, .01, .07);
        at += b;
    }
    return n;
}

static void loops(double bpm, double drift, int bar) {
    int n = drums(.7, bpm, drift, bar), p, k, got, first, near;
    load(N);
    p = td_tempo(&t, 0, 0, work);
    near = (int)(60.0 / bpm * TD_RATE / TD_HOP * 16);
    CHECK(abs(p - near) < near / 20 || abs(p - 2 * near) < near / 10 || abs(2 * p - near) < near / 10, "%g BPM: a beat of %d/16 frames, not %d", bpm, p, near);
    p = td_tempo(&t, 0, near, work);                                         /* as after a tap */
    CHECK(abs(p - near) < near / 20, "%g BPM, tapped: %d, not %d", bpm, p, near);
    got = td_follow(&t, (int)(.7 * TD_RATE / TD_HOP) - 5, 11, p, beat, 1024, work);
    CHECK(got >= n - 2 && got <= n + 3, "%g BPM: %d beats of %d", bpm, got, n);
    for (k = 0; k < got && k < n - 1; k++) CHECK(fabs((double)beat[k] * TD_HOP / TD_RATE - truth[k]) < .02, "%g BPM: beat %d at %.3f, not %.3f", bpm, k, (double)beat[k] * TD_HOP / TD_RATE, truth[k]);
    first = td_first(&t, beat + 1, got - 1, bar, work);
    CHECK(first == bar - 1, "%g BPM: the bars start on beat %d, not %d", bpm, first + 1, bar);
    CHECK(td_follow(&t, 0, 0, p, beat, 7, work) == 7, "room for 7 beats");
}

int main(void) {
    int last, level, a, i, db;
    CHECK(td_div(-7, 2) == -3 && td_div(1000000007, 13) == 1000000007 / 13 && td_div(5, 9) == 0, "td_div");
    for (i = 1; i < 1 << 30; i += i / 5 + 1) CHECK(fabs(td_lg((unsigned)i) - 64 * log2(i)) < 4, "log of %d: %d", i, td_lg((unsigned)i));
    loops(92, 0, 4); loops(120, 6, 4); loops(174, -5, 4); loops(100, 3, 3);
    /* a hit at 1 s, in digital silence and in noise; two clicks before it */
    for (db = -90; db <= -50; db += 20) {
        clear(db == -90 ? 0 : pow(10, db / 20.0));
        x[9000] = x[15000] = 9000;
        add(TD_RATE, 200, .06, .8);
        load(3 * TD_RATE);
        a = td_sound(&t, 0, &last, &level, work);
        i = a * TD_HOP + td_reach(x + a * TD_HOP, TD_HOP, level);
        CHECK(i >= TD_RATE && i < TD_RATE + 40, "%d dB: the hit starts at %d", db, i);
        CHECK(last * TD_HOP > TD_RATE * 1.12 && last * TD_HOP < TD_RATE * 1.6, "%d dB: it ends at %d", db, last * TD_HOP);
    }
    clear(0); load(TD_RATE);
    CHECK(!td_tempo(&t, 0, 0, work), "a tempo in silence");
    a = td_sound(&t, 0, &last, &level, work);
    CHECK(a >= 0 && last >= a && last <= t.peaks, "silence: %d to %d", a, last);
    load(500);                                                               /* 23 ms */
    CHECK(!td_tempo(&t, 0, 0, work), "a tempo in 23 ms");
    if (!fails) printf("beats, bars, taps and silence ok\n");
    return fails != 0;
}
