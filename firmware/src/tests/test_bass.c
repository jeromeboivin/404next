/* Host tests of the drums' bass (src/firmware/drums: bass.h the voice, bline.h the line). That the SP-404's processor
   makes the same sound is tested in the emulator (crates/four0four-next-machine/tests/bass.rs). */
#include <math.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#pragma GCC diagnostic ignored "-Wunused-function"
#include "../firmware/drums/bline.h"
#include "../firmware/drums/bass_kit.h"

static int fails, checks;
#define CHECK(c, ...) do { checks++; if (!(c)) { fails++; printf("%s:%d: ", __FILE__, __LINE__); printf(__VA_ARGS__); printf("\n"); } } while (0)

#define SEC 11025                                /* blocks of 4 samples in a second */
static struct bl_bank bank;
static struct bl line;
static float out[44100 * 2 + 4];

static void reset(void) {
    int i;
    memset(&bank, 0, sizeof bank);
    bank.magic = BL_MAGIC;
    for (i = 0; i < BL_SOUNDS; i++) bank.set[i] = bv_kit[i].set;
    bank.level = 127;
    bl_init(&line, &bank, bv_kit);
    line.gain = 1.0f / 127.0f;
}
static void put(int pat, int s, int note, int len, int flags, int chance) {
    struct bl_step *x = &bank.line[pat].step[s];
    x->note = (u8)note; x->len = (u8)len; x->flags = (u8)flags; x->chance = (u8)chance;
}
/* n blocks into out, from silence there. */
static void sound(int n) { memset(out, 0, sizeof out); bl_render(&line, out, n); }
static double rms(const float *x, int n) { double s = 0; int i; for (i = 0; i < n; i++) s += x[i] * x[i]; return sqrt(s / n); }

/* Ticks of `bars` bars, with ten blocks to each (120 BPM is 57); what starts and ends, when. */
static struct { int on, note, bar, tick; } ev[4000];
static int nev;
static void play(int from, int bars, int pat, int swing) {
    float x[40];
    int bar, t, was = line.now;
    for (bar = from; bar < from + bars; bar++)
        for (t = 0; t < DR_BAR; t++) {
            unsigned st = line.v.st;
            bl_tick(&line, pat, bar, t, swing, 0);
            if (line.now != was || line.v.st == BS_FADE && st != BS_FADE || line.v.st == BS_ATTACK && st != BS_ATTACK) {
                if (nev < 4000) { ev[nev].on = line.now != 0; ev[nev].note = line.now; ev[nev].bar = bar; ev[nev++].tick = t; }
                was = line.now;
            }
            bl_render(&line, x, 10);
        }
}

static void test_steps(void) {
    int i;
    CHECK(sizeof(struct bl_bank) == 1288 && sizeof(struct bl_line) == 68, "the file's layout: %d", (int)sizeof(struct bl_bank));
    reset();
    put(0, 0, 33, 1, 0, 100); put(0, 3, 36, 2, 0, 100); put(0, 9, 40, 7, 0, 100);
    nev = 0;
    play(0, 1, 0, 0);
    CHECK(nev == 6, "%d events", nev);
    for (i = 0; i < 6; i++) {
        static const int at[] = { 0, 48, 144, 240, 432, 768 }, note[] = { 33, 0, 36, 0, 40, 0 };
        int cut = i & 1 ? bv_kit[0].cut : 0;     /* a note ends a little before its last step does */
        CHECK(ev[i].tick == at[i] - cut && ev[i].note == note[i], "event %d: note %d at %d", i, ev[i].note, ev[i].tick);
    }
    /* Swing: the off steps late, and the ends that fall on them. */
    nev = 0;
    play(1, 1, 0, 12);
    CHECK(ev[1].tick == 60 - bv_kit[0].cut && ev[2].tick == 156 && ev[3].tick == 252 - bv_kit[0].cut, "swung: %d %d %d", ev[1].tick, ev[2].tick, ev[3].tick);
    /* Muted: nothing, and what sounds ends. */
    nev = 0;
    line.mute = 1;
    play(2, 1, 0, 0);
    CHECK(nev == 0, "%d events, muted", nev);
}

static void test_chance(void) {
    static u8 heard[4000][3];
    int i, k, n[3] = { 0, 0, 0 }, both = 0;
    reset();
    put(0, 0, 33, 1, 0, 0); put(0, 4, 36, 1, 0, 25); put(0, 8, 40, 1, 0, 80);
    for (i = 0; i < 4000; i++) {
        nev = 0;
        play(i, 1, 0, 0);
        for (k = 0; k < nev; k++) if (ev[k].on) heard[i][ev[k].note == 33 ? 0 : ev[k].note == 36 ? 1 : 2] = 1;
        for (k = 0; k < 3; k++) n[k] += heard[i][k];
        both += heard[i][1] && heard[i][2];
    }
    CHECK(n[0] == 0, "never: %d", n[0]);
    CHECK(abs(n[1] - 1000) < 100 && abs(n[2] - 3200) < 100, "25 %%: %d, 80 %%: %d of 4000", n[1], n[2]);
    CHECK(abs(both - 800) < 100, "not one by one: %d both", both);
    /* A step left out ends the note before it. */
    reset();
    put(0, 0, 33, 8, 0, 100); put(0, 4, 36, 1, 0, 0);
    nev = 0;
    play(0, 1, 0, 0);
    CHECK(nev == 2 && ev[1].tick == 192 && !ev[1].on, "%d events, the last at %d", nev, ev[nev - 1].tick);
}

/* A render: the round before the first draws as the last does, and the voice ends where it began. */
static void test_render(void) {
    static struct { int tick, note; } pre[64], end[64];
    struct bv a;
    int seed, s, i, np = 0, ne = 0;
    for (seed = 1; seed < 40; seed++) {
        reset();
        bank.line[0].sound = 14;
        for (s = 0; s < 16; s++) put(0, s, 30 + s * 5 % 19, 1 + s % 3, s % 5 == 1 ? BL_SLIDE : s % 4 == 2 ? BL_ACCENT : 0, 50);
        line.seed = (u32)seed * 0x9E3779B1u;
        bl_start(&line);
        line.round = line.last = 4;
        nev = 0;
        play(0, 1, 0, 0);
        for (i = np = 0; i < nev && np < 64; i++, np++) { pre[np].tick = ev[i].tick; pre[np].note = ev[i].note; }
        a = line.v;
        play(1, 3, 0, 0);
        nev = 0;
        play(4, 1, 0, 0);
        for (i = ne = 0; i < nev && ne < 64; i++, ne++) { end[ne].tick = ev[i].tick; end[ne].note = ev[i].note; }
        CHECK(line.round == 4, "round %u", line.round);
        for (i = 0; i < np && np == ne && pre[i].tick == end[i].tick && pre[i].note == end[i].note; i++) ;
        CHECK(np == ne ? i == np : abs(np - ne) == 1, "seed %d: the last round isn't the one before the first (%d, %d)", seed, np, ne);
        CHECK(fabsf(a.lev - line.v.lev) < 0.01f && fabsf(a.pitch - line.v.pitch) < 0.001f && fabsf(a.cut - line.v.cut) < 0.01f,
              "seed %d: it ends elsewhere: level %f, %f", seed, a.lev, line.v.lev);
    }
}

static void test_slide(void) {
    int i, t;
    float p;
    /* The note slid into doesn't start again, and glides; one that isn't does. */
    for (i = 0; i < 2; i++) {
        float x[4 * 57];
        reset();
        bank.line[0].sound = 14;
        put(0, 0, 33, 1, i ? BL_SLIDE : 0, 100); put(0, 1, 45, 1, 0, 100);
        for (t = 0; t < 48; t++) { bl_tick(&line, 0, 0, t, 0, 0); bl_render(&line, x, 57); }
        CHECK((line.now != 0) == i, "slide %d: note %d at the next step", i, line.now);
        p = line.v.pitch;
        bl_tick(&line, 0, 0, 48, 0, 0);
        CHECK((line.v.st == BS_DECAY) == i, "slide %d: state %d", i, line.v.st);
        bl_render(&line, x, 10);
        if (i) CHECK(line.v.pitch > p && line.v.pitch < BV_NOTE(45) - 0.3f, "it jumps: %f to %f", p, line.v.pitch);
        for (t = 0; t < 200; t++) bl_render(&line, x, 10);
        CHECK(fabsf(line.v.pitch - BV_NOTE(45)) < 0.01f, "slide %d: it gets to %f", i, line.v.pitch);
    }
    /* From the last step into the next bar's first note; not into a pattern without notes. */
    for (i = 0; i < 2; i++) {
        reset();
        put(0, 15, 33, 1, BL_SLIDE, 100); put(0, 4, 45, 1, 0, 100);
        play(0, 1, 0, 0);
        nev = 0;
        play(1, 1, i, 0);
        CHECK(i ? nev == 1 && !ev[0].on && ev[0].tick == 0 : ev[0].on && ev[0].tick == 192, "pattern %d: event at %d", i, ev[0].tick);
    }
}

/* Keys: the last one wins, a note of the line takes over, and letting go is silence. */
static void test_hand(void) {
    reset();
    bl_hand(&line, 40, 0, 0);
    CHECK(line.now == 40, "%d", line.now);
    sound(2000);
    CHECK(rms(out, 8000) > 0.02, "no sound");
    bl_hand(&line, 0, 0, 0);
    CHECK(!line.now, "%d", line.now);
    sound(SEC);
    CHECK(!bv_active(&line.v), "it never ends");
}

/* The pitch, by the zero crossings of a sine: every note. */
static void test_tuning(void) {
    static struct bv_set s = { { BW_SINE, 0, 64, 0, 127, 0, 0, 127, 0, 0, 0 } };
    struct bv v;
    int n, i, first, last, count;
    for (n = BL_LOW; n <= BL_HIGH; n++) {
        double hz = 440.0 * pow(2.0, (n - 69) / 12.0), got;
        bv_init(&v);
        bv_derive(&v, &s, &bv_kit[4]);
        bv_on(&v, n, 0, 0);
        memset(out, 0, sizeof out);
        bv_render(&v, out, SEC, 1.0f);
        for (i = 4000, first = last = count = 0; i < 44099; i++)
            if (out[i] <= 0.0f && out[i + 1] > 0.0f) { if (!first) first = i; else count++; last = i; }
        got = count * 44100.0 / (last - first);
        CHECK(fabs(1200.0 * log2(got / hz)) < 3.0, "note %d: %.2f Hz, not %.2f", n, got, hz);
    }
}

/* What isn't a harmonic: the highest note, the brightest filter. */
static void test_aliases(void) {
    static struct bv_set s = { { 0, 0, 64, 0, 127, 0, 0, 127, 0, 0, 0 } };
    struct bv v;
    int w, i, h, n = 44100;
    for (w = BW_SAW; w <= BW_SQUARE; w++) {
        double all = 0, harm = 0, hz = 440.0 * pow(2.0, (BL_HIGH - 69) / 12.0);
        s.v[BV_W1] = (u8)w;
        bv_init(&v);
        bv_derive(&v, &s, &bv_kit[4]);
        bv_on(&v, BL_HIGH, 0, 0);
        memset(out, 0, sizeof out);
        bv_render(&v, out, 2 * SEC, 1.0f);
        for (i = 0; i < n; i++) { out[i] = out[i + 22050] * (float)(0.5 - 0.5 * cos(2 * M_PI * i / n)); all += out[i] * out[i]; }
        for (h = 1; h * hz < 22050; h++) {
            int b, c = (int)(h * hz + 0.5);
            for (b = c - 4; b <= c + 4 && b < 22050; b++) {
                double re = 0, im = 0, a = 2 * M_PI * b / n, cr = cos(a), ci = sin(a), x = 1, y = 0, t;
                for (i = 0; i < n; i++) { re += out[i] * x; im += out[i] * y; t = x * cr - y * ci; y = x * ci + y * cr; x = t; }
                harm += 2 * (re * re + im * im) / n;
            }
        }
        CHECK(all > 0 && 10 * log10(fabs(all - harm) / all) < -45, "wave %d: %.1f dB is not harmonics", w, 10 * log10(fabs(all - harm) / all));
    }
}

/* No setting makes it run away, and it always ends. */
static void test_extremes(void) {
    static const u8 end[3] = { 0, 64, 127 };
    int k, i, j, m;
    float top = 0;
    srand(1);
    for (k = 0; k < BL_SOUNDS; k++)
        for (m = 0; m < 60; m++) {
            struct bv_set s = bv_kit[k].set;
            struct bv v;
            for (j = 2; j < BV_NSET; j++) s.v[j] = m < 50 ? end[rand() % 3] : (u8)(rand() % 128);
            s.v[BV_W1] = (u8)(rand() % BW_N); s.v[BV_W2] = (u8)(rand() % 5);
            if (m > 40) s.v[BV_RES] = 127;
            bv_init(&v);
            bv_derive(&v, &s, &bv_kit[k]);
            memset(out, 0, sizeof out);
            for (i = 0; i < 16; i++) {
                bv_on(&v, m & 1 ? BL_LOW + rand() % 52 : i & 1 ? BL_HIGH : BL_LOW, i & 1, i % 3 == 0);
                bv_render(&v, out + i * 2000, 500, 1.0f);
                if (i % 4 == 3) { for (j = 2; j < BV_NSET; j++) s.v[j] ^= 127; bv_derive(&v, &s, &bv_kit[k]); }     /* knobs */
            }
            for (i = 0; i < 32000; i++) {
                if (!(fabsf(out[i]) < 4.0f)) { CHECK(0, "sound %d, try %d: %f", k, m, out[i]); break; }
                if (fabsf(out[i]) > top) top = fabsf(out[i]);
            }
            bv_off(&v);
            for (i = 0; i < 30 && bv_active(&v); i++) bv_render(&v, out, SEC / 4, 1.0f);
            CHECK(!bv_active(&v), "sound %d, try %d: it never ends", k, m);
        }
    printf("the loudest: %.2f\n", top);
}

/* The sounds as they come: about as loud as each other, none over the top. */
static void test_kit(void) {
    int k, i;
    double least = 1e9, most = 0;
    for (k = 0; k < BL_SOUNDS; k++) {
        double r;
        float p = 0;
        reset();
        bank.line[0].sound = (u8)k;
        bl_hand(&line, 33, 1, 0);
        sound(SEC / 4);
        for (i = 0; i < SEC; i++) if (fabsf(out[i]) > p) p = fabsf(out[i]);
        r = rms(out, SEC / 2);
        if (r < least) least = r;
        if (r > most) most = r;
        CHECK(p < 1.0f, "sound %d peaks at %.2f", k, p);
        CHECK(strlen(bv_kit[k].name) >= 1 && strlen(bv_kit[k].name) <= 3, "its name");
    }
    CHECK(most / least < 4.0, "%.3f to %.3f", least, most);
}

int main(void) {
    test_steps(); test_chance(); test_render(); test_slide(); test_hand(); test_tuning(); test_aliases(); test_extremes(); test_kit();
    printf("%d checks, %d failures\n", checks, fails);
    return fails != 0;
}
