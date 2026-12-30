/* The trim's detector (trim/detect.h) and the page's logic (trim/bars.h) on sounds made here: a drum pattern whose tempo
   drifts, and a hit between noises. How they do on music is trim_measure.py's to say. */
#include <math.h>
#include <stdio.h>
#include <stdlib.h>
#include "trim/bars.h"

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
    int n = drums(.7, bpm, drift, bar), p, k, o, got, first, near;
    load(N);
    p = td_tempo(&t, 0, 0, work);
    near = (int)(60.0 / bpm * TD_RATE / TD_HOP * 16);
    CHECK(abs(p - near) < near / 20 || abs(p - 2 * near) < near / 10 || abs(2 * p - near) < near / 10, "%g BPM: a beat of %d/16 frames, not %d", bpm, p, near);
    p = td_tempo(&t, 0, near, work);                                         /* as after a tap */
    CHECK(abs(p - near) < near / 20, "%g BPM, tapped: %d, not %d", bpm, p, near);
    got = td_follow(&t, 0, (int)(.7 * TD_RATE / TD_HOP) - 5, 11, p, beat, 1024, work);
    for (o = 0; o < got && beat[o] < .69 * TD_RATE / TD_HOP; o++) ;           /* it may have one before the music */
    CHECK(o < 3 && got - o >= n - 2 && got - o <= n + 3, "%g BPM: %d beats of %d", bpm, got - o, n);
    for (k = 0; k < got - o && k < n - 1; k++) CHECK(fabs((double)beat[o + k] * TD_HOP / TD_RATE - truth[k]) < .02, "%g BPM: beat %d at %.3f, not %.3f", bpm, k, (double)beat[o + k] * TD_HOP / TD_RATE, truth[k]);
    first = td_first(&t, beat + o + 1, got - o - 1, bar, work);
    CHECK(first == bar - 1, "%g BPM: the bars start on beat %d, not %d", bpm, first + 1, bar);
    CHECK(td_follow(&t, 0, 0, 0, p, beat, 7, work) == 7, "room for 7 beats");
}

/* ---- the page's logic */
static struct tr r;
static unsigned char det[4 * (MAX + 8) + TD_COLOURS * TD_PITCHES];
/* The first n samples of x from `from`, read as the page does: in pieces, looked at after each */
static void sample(int from, int n, int hint, int len) {
    static const short none[1024];
    int i, was = 0, v;
    tr_begin(&r, det, n / TD_HOP + 16, n / TD_HOP, hint, len);
    for (i = 0; i < n; i += 2048) {
        td_feed(&r.d, x + from + i, n - i < 2048 ? n - i : 2048);
        tr_look(&r, 0);
        v = tr_percent(&r);
        CHECK(v >= 0 && v <= 99 && (r.p || v >= was), "%d %% after %d %%", v, was);
        was = v;
    }
    td_feed(&r.d, none, 1024);
    tr_look(&r, 1);
}
/* Whether the points are `beats` beats of the truth from beat k, `off` seconds late, in a sample cut at `from` s */
static int span(int k, int beats, double off, double from, const char *what) {
    int a = 0, b = 0, ok = tr_points(&r, &a, &b);
    double s = (double)(a + TD_LEAD) * TD_HOP / TD_RATE + from, e = (double)(b - a) * TD_HOP / TD_RATE;
    ok = ok && fabs(s - truth[k] - off) < .025 && fabs(e - (truth[k + beats] - truth[k])) < .025;
    CHECK(ok, "%s: %d points, from %.3f for %.3f s, not %.3f for %.3f", what, tr_points(&r, &a, &b), s, e, truth[k] + off, truth[k + beats] - truth[k]);
    return ok;
}
static int fr(double s) { return (int)(s * TD_RATE / TD_HOP + .5); }

static void page(void) {
    int n = drums(.7, 120, 6, 4), k, a, b, i;
    double half = (truth[21] - truth[20]) / 2, from;
    sample(0, N, -1, -1);
    CHECK(tr_list[r.sel] == 4 && r.bar == 4 && !r.touched, "%d bars proposed for a long sample", tr_list[r.sel]);
    CHECK(tr_points(&r, &a, &b), "no points");
    tr_mark(&r, fr(truth[8] + .04)); span(8, 16, 0, 0, "MARK, a little late");
    tr_bars(&r, 1); span(8, 4, 0, 0, "1 bar");
    tr_bars(&r, 8); span(8, 64, 0, 0, "16 bars");
    tr_bars(&r, TR_LIST - 1); CHECK(tr_list[r.sel] == 32, "%d bars of the %d beats left", tr_list[r.sel], n - 8);
    tr_bars(&r, 4); tr_move(&r, 4); span(12, 16, 0, 0, "the start 4 beats on");
    tr_move(&r, -3); span(9, 16, 0, 0, "and 3 back");
    tr_adjust(&r, 2); span(9, 18, 0, 0, "the end 2 beats on");
    tr_adjust(&r, -40); span(9, 1, 0, 0, "the end as close as it gets");
    tr_bars(&r, 3); span(9, 12, 0, 0, "3 bars");
    CHECK(abs(tr_bpm(&r) - (int)(6000 * 12 / (truth[21] - truth[9]) / 10 * 1)) < 12, "%d BPM x 10", tr_bpm(&r));
    tr_beatsabar(&r, 3); CHECK(r.touched, "touched"); span(9, 9, 0, 0, "3 bars of 3");
    tr_beatsabar(&r, 4);
    tr_mark(&r, fr(truth[20] + half + .02)); tr_bars(&r, 1); span(20, 4, half, 0, "MARK between two beats, 1 bar");
    tr_bars(&r, 6); span(20, 32, half, 0, "and 8");
    tr_move(&r, -999); CHECK(r.start >= 0 && tr_points(&r, &a, &b), "the start as early as it gets: %d", r.start);
    tr_move(&r, 9999); CHECK(tr_points(&r, &a, &b) && b <= r.total, "as late as it gets: %d of %d", b, r.total);
    /* the tempo by hand */
    tr_mark(&r, fr(truth[8])); tr_bars(&r, 4); k = r.p;
    tr_twice(&r, 1); CHECK(abs(r.p * 2 - k) < 3 && r.own, "twice as fast: %d of %d", r.p, k); span(8, 8, 0, 0, "4 bars at twice the tempo");
    tr_twice(&r, 0); span(8, 16, 0, 0, "and back");
    tr_twice(&r, 1);                                                          /* wrong, and put right by tapping, unevenly */
    for (i = 0; i < 6; i++) tr_tap(&r, 90000 + fr(truth[i] - truth[0]) + (i & 1) * 5, fr(truth[i]));
    CHECK(abs(r.p - k) < k / 10, "tapped: %d, not %d", r.p, k); span(8, 16, 0, 0, "4 bars at the tapped tempo");
    tr_tap(&r, 1000, 0); CHECK(r.taps == 1, "a tap long after starts over");
    /* tapped before there is enough read to find a beat in, a little too slowly: as exact once there is */
    for (k = TD_RATE; k <= 14 * TD_RATE; k += TD_RATE) {
        tr_begin(&r, det, N / TD_HOP + 16, N / TD_HOP, -1, -1);
        td_feed(&r.d, x, k); tr_look(&r, 0);
        for (i = 0; i < 6; i++) tr_tap(&r, 5000 + fr((truth[i] - truth[0]) * 1.02), fr(truth[i]));
        for (i = k; i < N; i += 2048) { td_feed(&r.d, x + i, N - i < 2048 ? N - i : 2048); tr_look(&r, 0); }
        td_feed(&r.d, x, 1024); tr_look(&r, 1);
        CHECK(!r.even, "%d s read, then tapped: even beats", k / TD_RATE);
        tr_mark(&r, fr(truth[8])); tr_bars(&r, 6); span(8, 32, 0, 0, "tapped early, 8 bars");
    }
    /* a sample cut to its loop: all of it, and again when it is opened with those points */
    from = truth[8] - .01;
    for (i = 1; i < 11; i++) {
        k = tr_list[i] * 4;
        if (8 + k >= n) break;
        sample((int)(from * TD_RATE), (int)((truth[8 + k] - truth[8]) * TD_RATE), 0, fr(truth[8 + k] - truth[8]));
        CHECK(r.p && tr_points(&r, &a, &b) && a <= 2 && b >= r.total - 4, "%d bars cut out: %d bars, %d to %d of %d", tr_list[i], tr_list[r.sel], a, b, r.total);
        if (i > 4) CHECK(tr_list[r.sel] * 4 == k, "%d bars cut out come back as %d", tr_list[i], tr_list[r.sel]);
        else if (i > 1) CHECK(tr_list[r.sel] * 4 == k || tr_list[r.sel] * 8 == k || tr_list[r.sel] * 2 == k, "%d bars cut out: %d", tr_list[i], tr_list[r.sel]);
    }
    /* snares louder than the kicks: at half the tempo the beats stay on the kicks, by hand and by tapping at every second one */
    clear(.0005);
    for (i = 0; i < n; i++) { add((int)(truth[i] * TD_RATE), i & 1 ? 0 : 55, .05, i & 1 ? .8 : .3); add((int)((truth[i] + half) * TD_RATE), 0, .01, .1); }
    sample(0, N, -1, -1); tr_mark(&r, fr(truth[8])); k = r.p;
    tr_twice(&r, 0); tr_bars(&r, 6); span(8, 64, 0, 0, "8 bars at half the tempo");
    tr_move(&r, 1); span(10, 64, 0, 0, "the start a slow beat on");
    tr_twice(&r, 1); tr_bars(&r, 4); span(10, 16, 0, 0, "and at the tempo again");
    for (i = 0; i < 5; i++) tr_tap(&r, 90000 + fr(truth[2 * i] - truth[0]) * 103 / 100, fr(truth[2 * i]));
    CHECK(abs(r.p - 2 * k) < k / 5, "tapped at half the tempo: %d, not %d", r.p, 2 * k); tr_bars(&r, 6); span(10, 64, 0, 0, "8 bars tapped at half the tempo");
    /* the pad's own points in a long one */
    sample(0, N, fr(truth[12]), fr(truth[12 + 32] - truth[12])); span(12, 32, 0, 0, "the pad's own 8 bars");
    /* no beat: a hit, and noise. The silence can still go */
    clear(.0002); add(TD_RATE, 200, .06, .8); sample(0, 3 * TD_RATE, -1, -1);
    CHECK(!r.sel && tr_points(&r, &a, &b) && abs(a - fr(1)) < 3 && b < fr(1.7), "a hit: %d bars, %d to %d", tr_list[r.sel], a, b);
    i = b; tr_adjust(&r, 20); CHECK(tr_points(&r, &a, &b) && b < i - 5, "less of its tail: to %d, not %d", b, i);
    clear(.1); sample(0, 40 * TD_RATE, -1, -1);
    CHECK(!r.p && !r.sel && !tr_bpm(&r), "a beat of %d in noise, %d", r.p, r.d.sure);
    tr_mark(&r, 100); tr_move(&r, 3); tr_twice(&r, 1); tr_bars(&r, 5); CHECK(!r.sel, "bars of noise");
    for (i = 0; i < 5; i++) tr_tap(&r, 1000 + 100 * i, 200 + 100 * i);
    tr_bars(&r, 2); CHECK(r.p && tr_points(&r, &a, &b) && abs(b - a - 800) < 40, "tapped, 2 bars of noise: %d", b - a);
    /* tapped where there is no beat: the tempo is the taps', and the beats are even */
    for (k = 0; k < 6; k++) {
        clear(.1); sample(0, 26 * TD_RATE, -1, -1);
        for (i = 0; i < 6; i++) tr_tap(&r, 5000 + fr(i * 60 / 74.), 300 + fr(i * 60 / 74.));
        tr_bars(&r, 4); i = tr_points(&r, &a, &b);
        CHECK(i && fabs((double)(b - a) * TD_HOP / TD_RATE - 16 * 60 / 74.) < .05, "4 bars of noise tapped at 74 BPM: %.3f s, not %.3f", (double)(b - a) * TD_HOP / TD_RATE, 16 * 60 / 74.);
        CHECK(abs(tr_bpm(&r) - 740) < 4, "noise tapped at 74 BPM: %d x 10", tr_bpm(&r));
        for (i = 1; i < r.n; i++) CHECK(abs((r.beat[i] - r.beat[i - 1]) * 16 - r.p) <= 16, "noise: beat %d is %d long, not %d/16", i, r.beat[i] - r.beat[i - 1], r.p);
    }
    k = b - a; tr_move(&r, 3); tr_mark(&r, r.start + 400); CHECK(tr_points(&r, &a, &b) && abs(b - a - k) < 2, "noise, the start moved: %d long, not %d", b - a, k);
    tr_twice(&r, 1); tr_bars(&r, 6); CHECK(tr_points(&r, &a, &b) && abs(b - a - k) < 2, "noise at twice the tempo, 8 bars: %d long, not %d", b - a, k);
    for (i = 0; i < 4; i++) tr_tap(&r, 9000 + fr(i * 60 / 45.), 300 + fr(i * 60 / 45.));
    tr_bars(&r, 3); CHECK(tr_points(&r, &a, &b) && abs(b - a - fr(12 * 60 / 45.)) < 8, "3 bars of noise tapped at 45 BPM: %d long, not %d", b - a, fr(12 * 60 / 45.));
    /* almost nothing */
    clear(0); sample(0, 2 * TD_HOP, -1, -1); CHECK(!r.sel, "bars of nothing"); (void)tr_points(&r, &a, &b);
    tr_mark(&r, 0); tr_move(&r, 1); tr_adjust(&r, 1); tr_bars(&r, 3); CHECK(!r.sel, "bars of nothing, asked for");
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
    page();
    if (!fails) printf("beats, bars, taps and silence ok\n");
    return fails != 0;
}
