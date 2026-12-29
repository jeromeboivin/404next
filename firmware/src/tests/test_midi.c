/* Host tests of the drums' MIDI (src/firmware/drums/midi.h): what goes to the drums and what to 1.07, byte by byte, and
   the sequencer on a MIDI clock. What each message does is tested in the emulator (crates/four0four-next-machine/tests/
   drums_midi.rs). */
#include <math.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#pragma GCC diagnostic ignored "-Wunused-function"
#include "../firmware/drums/dmath.h"
#include "../firmware/drums/midi.h"

static int fails, checks;
#define CHECK(c, ...) do { checks++; if (!(c)) { fails++; printf("%s:%d: ", __FILE__, __LINE__); printf(__VA_ARGS__); printf("\n"); } } while (0)

/* ---- the bytes: channels 10 and 11 are taken while `page` */
static char passed[400], taken[400];
static int page = 1;
static void mi_pass(int c) { sprintf(passed + strlen(passed), "%02X ", c); }
static int mi_take(int st, int x, int y) {
    int ch = st & 15;
    if (!page || (ch != 9 && ch != 10)) return 0;
    sprintf(taken + strlen(taken), "%02X.%02X.%02X ", st, x, y);
    return 1;
}
static void mi_time(int st, int x, int y) { sprintf(taken + strlen(taken), "t%02X.%02X.%02X ", st, x, y); }

static struct mi_parse m;
static void feed(const char *hex) { int c, n; while (sscanf(hex, "%x%n", &c, &n) == 1) { mi_byte(&m, c); hex += n; } }
static void bytes(const char *in, const char *p, const char *t) {
    passed[0] = taken[0] = 0;
    feed(in);
    CHECK(!strcmp(passed, p), "%s: 1.07 gets %s, not %s", in, passed, p);
    CHECK(!strcmp(taken, t), "%s: the drums get %s, not %s", in, taken, t);
}
static void test_bytes(void) {
    bytes("90 30 64 80 30 00", "90 30 64 80 30 00 ", "");
    bytes("99 24 64 9A 21 50", "", "99.24.64 9A.21.50 ");
    /* running status: each its own; 1.07 gets the first byte it never saw */
    bytes("99 24 64 24 00 26 7F", "", "99.24.64 99.24.00 99.26.7F ");
    page = 0;
    bytes("28 64", "99 28 64 ", "");
    page = 1;
    bytes("28 00", "", "99.28.00 ");
    bytes("90 30 64 31 64 99 24 64 90 32 64", "90 30 64 90 31 64 90 32 64 ", "99.24.64 ");
    /* the clock breaks into messages, a program change has one byte, a song position goes to both */
    bytes("99 F8 24 F8 64 C9 05 06", "F8 F8 ", "tF8.00.00 tF8.00.00 99.24.64 C9.05.00 C9.06.00 ");
    bytes("F2 10 01 FB FA FC FE", "F2 10 01 FB FA FC FE ", "tF2.10.01 tFB.00.00 tFA.00.00 tFC.00.00 ");
    bytes("EA 00 40 DA 33 34", "", "EA.00.40 DA.33.00 DA.34.00 ");
    /* a SysEx, a song select, and their bytes that look like notes; a message broken off */
    bytes("99 24 64 F0 24 64 F7 24 64 F3 24 25", "F0 24 64 F7 24 64 F3 24 25 ", "99.24.64 ");
    bytes("99 24 9A 21 64", "", "9A.21.64 ");
    CHECK(MI_DRUMS(0) == 9 && MI_BASS(0) == 10, "an old file's channels: %d %d", MI_DRUMS(0) + 1, MI_BASS(0) + 1);
    {
        int d, b;
        for (d = 0; d < 16; d++) for (b = 0; b < 16; b++)
            CHECK(MI_DRUMS(MI_CHANNELS(d, b)) == d && MI_BASS(MI_CHANNELS(d, b)) == b, "channels %d %d", d, b);
    }
}

/* ---- the clock: as mi_run goes about it, a block of 32 frames at a time */
static struct mi_clock c;
static double got[4000];                         /* when each tick fell, in frames */
static int nticks, shown, moved;                 /* the tempo shown, and how many times it changed */
/* n clocks at `bpm`, each up to `jitter` frames off; ticks from the first one on. */
static void run(double bpm, int n, double jitter, int start) {
    static double at[4000];
    unsigned now, t0 = c.last ? c.last : 1000;
    int k = 0, p = start, i, j, t;
    double every = 60 * 44100 / (24 * bpm);
    for (i = 0; i < n; i++) at[i] = t0 + every * (i + 1) + jitter * (2.0 * rand() / RAND_MAX - 1);
    nticks = 0;
    for (now = t0; k < n; now += 32) {
        for (t = 0; k < n && at[k] <= now; k++) { mi_tick(&c, now, 120); t += mi_onto(p + t, 1); i = mi_bpm(&c, shown); moved += i != shown; shown = i; }
        if (!t && p >= 0 && mi_alive(&c, now)) t = mi_between(&c, now, p);
        for (j = 0; j < t && nticks < 4000; j++) { p++; got[nticks++] = now; }
        for (i = 0; t && k && p % 8 == 0 && i < 1; i++) CHECK(now - at[k - 1] < 33 || now - at[k - 1] > every - 33, "tick %d %f after its clock", p, now - at[k - 1]);
    }
}
static void test_clock(void) {
    static const double bpms[] = { 40, 61.5, 90, 120, 128, 174, 240, 300 };
    int i, k, was;
    for (k = 0; k < 8; k++) {
        double e = 60 * 44100 / (24 * bpms[k]) / 8, worst = 0;
        memset(&c, 0, sizeof c);
        run(bpms[k], 193, 0, -1);                /* the first is the first step's */
        CHECK(nticks == 1 + 192 * 8, "%.1f: %d ticks", bpms[k], nticks);
        for (i = 200; i < nticks; i++) { double d = fabs(got[i] - got[0] - i * e); if (d > worst) worst = d; }
        CHECK(worst < 70, "%.1f: a tick %.0f frames off", bpms[k], worst);
        for (was = 100, i = 0; i < 3; i++) was = mi_bpm(&c, was);
        i = (int)(bpms[k] + 0.5); i = i < 60 ? 60 : i > 240 ? 240 : i;
        CHECK(fabs(was - fmin(240, fmax(60, bpms[k]))) < 0.8, "%.1f is shown as %d", bpms[k], was);
    }
    /* a sender that shakes by 1.5 ms: no tick lost, none too many, and the tempo doesn't flicker */
    memset(&c, 0, sizeof c);
    shown = 120; moved = 0;
    run(120, 193, 66, -1);
    CHECK(nticks == 1 + 192 * 8, "shaking: %d ticks", nticks);
    CHECK(!moved, "shaking: the tempo moves %d times", moved);
    /* a new tempo is the tempo a beat later */
    run(150, 26, 0, 0);
    CHECK(mi_bpm(&c, 120) == 150, "a new tempo: %d", mi_bpm(&c, 120));
    /* gone, and back: what was before doesn't count */
    CHECK(!mi_alive(&c, c.last + MI_LOST), "it is gone");
    mi_tick(&c, c.last + 100000, 90);
    CHECK(c.n == 0 && fabs(c.rate - 90 * 192 / (60 * 44100.0)) < 1e-6, "from the start again");
    /* falling in with a clock that comes while they play: forward, less than a clock, onto it */
    for (i = 0; i < 48; i++) { k = mi_onto(i, 0); CHECK(k >= 0 && k < 8 && (i + k) % 8 == 0, "from %d by %d", i, k); }
    CHECK(mi_onto(-1, 1) == 1 && mi_onto(-1, 0) == 1, "the first step");
}
int main(void) {
    test_bytes();
    test_clock();
    printf("%d checks, %d failed\n", checks, fails);
    return fails != 0;
}
