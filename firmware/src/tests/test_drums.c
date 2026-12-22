/* Host tests of the drums' sequencer, effects and audio transfer (src/firmware/drums). The voice itself is compared
   with pythonic by test_drums_voice.py, the transfer by test_drums_modem.py: both need a pythonic checkout. */
#include <math.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#pragma GCC diagnostic ignored "-Wunused-function"
#pragma GCC diagnostic ignored "-Wmaybe-uninitialized"

struct de; struct de_lane;
static void log_hit(struct de *e, struct de_lane *l);
#define DE_HIT(e, l) log_hit(e, l)
#include "../firmware/drums/modem.h"

static int fails, checks;
#define CHECK(c, ...) do { checks++; if (!(c)) { fails++; printf("%s:%d: ", __FILE__, __LINE__); printf(__VA_ARGS__); printf("\n"); } } while (0)

static struct { int tick, bar, snd, vel, pitch; float lev; } hits[4000];
static int nhit;
static void log_hit(struct de *e, struct de_lane *l) {
    if (nhit < 4000) {
        hits[nhit].tick = e->tick; hits[nhit].bar = e->bar; hits[nhit].snd = l->snd; hits[nhit].vel = l->vel;
        hits[nhit].pitch = l->pitch; hits[nhit++].lev = l->lev;
    }
}

static struct dr_bank bank, got;
static struct de eng;
static float out[32];
static int records;
static void md_record(struct md_rx *r, int tag, const u8 *d, int n) { (void)r; records++; CHECK(md_apply(&got, tag, d, n), "record %04x", tag); }

static void reset(void) {
    int i, j, k;
    memset(&bank, 0, sizeof bank);
    bank.magic = DR_MAGIC;
    for (i = 0; i < 16; i++) {
        bank.knob[i][0] = 128; bank.knob[i][1] = 1;
        for (j = 0; j < 2; j++) for (k = 0; k < DV_N; k++) bank.sound[i].side[j][k] = 0x6000;
        for (j = 0; j < 2; j++) bank.sound[i].side[j][DV_DCY] = 0x3000;
    }
    bank.bpm = 120;
    de_init(&eng, &bank);
    nhit = 0;
}
static void trig(int pat, int step, int snd, int times, int acc) {
    bank.pat[pat].lane[snd & 3].trig[step] = (u8)((snd >> 2) << 4 | times | (acc ? 0x80 : 0));
}
/* Runs until `bars` patterns have gone by, and forgets the hits after them; returns the 4-sample blocks it took. */
static int run(int bars) {
    int n = 0;
    while (eng.bar < bars) { de_render(&eng, out, 1, 1.0f, -1); n++; }
    while (nhit && hits[nhit - 1].bar == bars) nhit--;        /* the next bar's first tick */
    return n;
}
#define EXPECT_TICKS(...) do { static const int w[] = { __VA_ARGS__ }; int i_, n_ = (int)(sizeof w / sizeof *w), k_ = 0; \
    for (i_ = 0; i_ < nhit && !hits[i_].bar; i_++, k_++) \
        if (k_ < n_) CHECK(hits[i_].tick == w[k_], "hit %d at tick %d, not %d", k_, hits[i_].tick, w[k_]); \
    CHECK(k_ == n_, "%d hits in the bar, not %d", k_, n_); } while (0)

static void test_sequencer(void) {
    int n, i;
    reset();
    trig(0, 0, 0, 1, 0); trig(0, 5, 9, 3, 1);
    de_start(&eng);
    n = run(1);
    CHECK(abs(n - 22050) <= 1, "a bar at 120 took %d blocks, not 22050", n);          /* 2 s */
    EXPECT_TICKS(0, 240, 256, 272);
    CHECK(hits[0].vel == 64 && hits[1].vel == 127 && hits[3].snd == 9, "velocity, sound");

    reset();                                     /* swing, and a lane muted */
    bank.swing = 6;
    trig(0, 0, 0, 1, 0); trig(0, 1, 0, 1, 0); trig(0, 2, 0, 1, 0); trig(0, 3, 1, 1, 0);
    eng.mute = 2;
    de_start(&eng); run(1);
    EXPECT_TICKS(0, 72, 96);

    reset();                                     /* locks: a step's own pitch, the others follow the knob */
    trig(0, 0, 4, 1, 0); trig(0, 8, 4, 1, 0);
    bank.pat[0].lane[0].pm[8][0] = 200; bank.pat[0].lock[0][0] = 1 << 8;
    bank.knob[4][0] = 100;
    de_start(&eng); run(1);
    CHECK(nhit == 2 && hits[0].pitch == 100 && hits[1].pitch == 200, "pitch locks: %d %d", hits[0].pitch, hits[1].pitch);

    reset();                                     /* a chain */
    trig(0, 0, 0, 1, 0); trig(3, 0, 1, 1, 0); trig(7, 0, 2, 1, 0);
    bank.nchain = 3; bank.chain[0] = 3; bank.chain[1] = 3; bank.chain[2] = 7;
    de_start(&eng); run(4);
    CHECK(hits[0].snd == 1 && hits[1].snd == 1 && hits[2].snd == 2 && nhit == 4 && hits[3].snd == 1, "chain");

    for (i = 60; i <= 240; i += 60) {            /* the clock keeps time over a minute */
        double want = 16.0 * 4 * 60 / i * 44100 / 4;
        reset(); bank.bpm = (u8)i; de_start(&eng); n = run(16);
        CHECK(fabs(n - want) < 0.0001 * want, "%d BPM: %d blocks, not %.0f", i, n, want);
    }
}

static void fx_all(int fx, int from) { int s; for (s = 0; s < 16; s++) bank.pat[0].fx[s] = dr_fx(fx, from); }

static void test_effects(void) {
    int i, k, n;
    for (i = 1; i <= 16; i++) CHECK(DR_FX(dr_fx(i, 5)) == i && DR_FX(dr_fx(i, 0)) == i, "effect byte %d", i);
    CHECK(!DR_FX(dr_fx(0, 3)), "no effect");
#define FOUR() do { trig(0, 0, 0, 1, 0); trig(0, 1, 1, 1, 0); trig(0, 2, 2, 1, 0); trig(0, 3, 3, 1, 0); } while (0)
    reset(); FOUR(); fx_all(1, 0); de_start(&eng); run(1);           /* half rate */
    EXPECT_TICKS(0, 96, 192, 288);
    reset(); FOUR(); fx_all(10, 0); de_start(&eng); run(1);          /* 6/8: three of four */
    EXPECT_TICKS(0, 64, 128);
    CHECK(hits[2].snd == 2, "6/8 plays the third step");
    reset(); trig(0, 0, 0, 1, 0); trig(0, 3, 3, 1, 0); fx_all(10, 0); de_start(&eng); run(1);
    CHECK(nhit == 2 && hits[1].tick == 128 && hits[1].snd == 3, "6/8 plays the fourth step when the third is empty");
    reset(); trig(0, 0, 0, 1, 0); fx_all(11, 0); de_start(&eng); run(1);
    CHECK(nhit == 24 && hits[1].tick == 32, "a repeat every 24th: %d", nhit);
    reset(); trig(0, 0, 0, 1, 0); fx_all(12, 0); de_start(&eng); run(1);
    CHECK(nhit == 32 && hits[1].tick == 24, "a repeat every 32nd: %d", nhit);
    reset(); trig(0, 0, 0, 1, 0); fx_all(4, 0); de_start(&eng); run(1);
    EXPECT_TICKS(0, 96, 192, 288, 384, 480, 576, 672);
    CHECK(hits[4].lev == -0.5f && hits[0].lev == 0.0f && hits[7].lev == -0.125f, "the echo fades and comes back");
    reset(); trig(0, 0, 0, 1, 0); fx_all(14, 0); de_start(&eng); run(1);
    CHECK(nhit == 8, "eight grains: %d", nhit);
    reset(); trig(0, 0, 0, 1, 0); fx_all(16, 0); de_start(&eng); run(1);
    for (k = 1, n = 0; k < nhit; k++) n += hits[k].tick - hits[k - 1].tick < 20;
    CHECK(nhit > 12 && n > 2 && hits[nhit / 2].vel < 60, "the ball bounces: %d hits, %d quick", nhit, n);
    /* an effect on two steps only, begun on the first of them: the step repeats, then the pattern goes on */
    reset(); trig(0, 4, 0, 1, 0); trig(0, 6, 1, 1, 0);
    bank.pat[0].fx[4] = bank.pat[0].fx[5] = dr_fx(11, 4);
    de_start(&eng); run(1);
    EXPECT_TICKS(192, 224, 256, 288);
    CHECK(hits[3].snd == 1, "back in the pattern");
    /* held by hand: from the step it was pressed in */
    reset(); trig(0, 0, 0, 1, 0); de_start(&eng);
    while (eng.tick < 100) de_render(&eng, out, 1, 1.0f, -1);
    eng.hold = 12;
    while (eng.tick < 145) de_render(&eng, out, 1, 1.0f, -1);
    eng.hold = 0; run(1);
    EXPECT_TICKS(0, 120, 144);
    for (i = 1; i <= 16; i++) {                  /* nothing blows up, whatever the effect */
        double pk = 0;
        reset(); FOUR(); trig(0, 9, 6, 8, 1); fx_all(i, 0); de_start(&eng);
        for (k = 0; k < 3000; k++) {
            memset(out, 0, sizeof out); de_render(&eng, out, 8, 1.0f, -1);
            for (n = 0; n < 32; n++) { CHECK(isfinite(out[n]), "effect %d: not a number", i); if (fabs(out[n]) > pk) pk = fabs(out[n]); }
        }
        CHECK(pk > 0.0001 && pk < 16, "effect %d: peak %g", i, pk);
    }
}

static u32 rnd = 1;
static int r8(void) { rnd = rnd * 1103515245u + 12345u; return (int)(rnd >> 16) & 255; }

/* The bank sent, changed on its way, received. speed: the receiver's clock against the sender's. */
static int transfer(double speed, double level, double noise, double dc, int cut) {
    static struct md_tx tx;
    static struct md_rx rx;
    static u8 frame[MD_FRAME];
    int n = md_build(frame, &bank, 0xFFFF, 0xFFFF), i;
    double at = 0, a, b, x;
    long c = 0;
    CHECK(n <= MD_FRAME, "a frame of %d bytes, more than %d", n, MD_FRAME);
    memset(&got, 0, sizeof got);
    records = 0;
    md_tx_start(&tx, frame, n);
    md_rx_start(&rx);
    for (i = 0; i < 3000; i++) md_rx_sample(&rx, (float)(dc + noise * (r8() / 128.0 - 1)));
    a = md_tx_sample(&tx); b = md_tx_sample(&tx);
    while (!tx.done) {
        while (at >= 1.0) { at -= 1.0; a = b; b = md_tx_sample(&tx); c++; }
        x = a + (b - a) * at;
        at += speed;
        if (cut && c == cut) x = -x;             /* one click */
        md_rx_sample(&rx, (float)(dc + level * x + noise * (r8() / 128.0 - 1)));
        if (rx.state == MDR_BAD) break;
    }
    return rx.state;
}

static void test_modem(void) {
    static const double way[][4] = { { 1, 1, 0, 0 }, { 1, 0.02, 0, 0.1 }, { 1.01, 0.5, 0.05, 0 }, { 0.99, 0.5, 0.05, -0.2 },
                                     { 1.0003, 0.1, 0.01, 0 } };
    unsigned i;
    int j, k, s;
    reset();
    for (i = 0; i < 16; i++) {
        for (j = 0; j < 2; j++) { for (k = 0; k < DV_N; k++) bank.sound[i].side[j][k] = (u16)(r8() << 8 | r8()); bank.knob[i][j] = (u8)r8(); }
    }
    for (i = 0; i < 16; i++) {
        for (j = 0; j < 4; j++) for (s = 0; s < 16; s++) {
            struct dr_pattern *p = &bank.pat[i];
            if (r8() & 1) { p->lane[j].pm[s][0] = 0x80; p->lane[j].pm[s][1] = 1; continue; }
            p->lane[j].trig[s] = (u8)((r8() & 0xB0) | 1);
            for (k = 0; k < 2; k++) {
                u8 own = bank.knob[j + 4 * DR_GROUP(p->lane[j].trig[s])][k];
                if (r8() & 1) { p->lane[j].pm[s][k] = (u8)(own ^ 0x55); p->lock[k][j] |= (u16)(1u << s); }
                else p->lane[j].pm[s][k] = (u8)(k ? 0x01 : 0x80);          /* the knob's own */
            }
        }
        for (s = 0; s < 16; s++) bank.pat[i].fx[s] = (u8)r8();
        bank.pat[i].accent[0] = (u8)r8();
    }
    bank.bpm = 133; bank.swing = 3; bank.nchain = 64;
    for (j = 0; j < 64; j++) bank.chain[j] = (u8)(r8() & 15);
    for (i = 0; i < sizeof way / sizeof *way; i++) {
        s = transfer(way[i][0], way[i][1], way[i][2], way[i][3], 0);
        CHECK(s == MDR_DONE && records == 49, "way %u: state %d, %d records", i, s, records);
        md_unlock(&got);
        got.magic = bank.magic;
        for (j = 0; j < (int)sizeof bank && ((u8 *)&got)[j] == ((u8 *)&bank)[j]; j++) ;
        CHECK(j == (int)sizeof bank, "way %u: byte %d of the bank is not what was sent", i, j);
    }
    {   /* sounds received over a bank: those that are new play as their numbers say, without metal or partials */
        u8 d[43] = { 0 };
        got = bank;
        got.extra[0] = got.extra[1] = 0xFF;
        for (i = 0; i < 3; i++) {
            static const u8 which[3] = { 2, 9, 14 };
            const u16 *w = bank.sound[which[i]].side[1];
            d[0] = (u8)(0x20 | which[i]);
            for (k = 0; k < DV_N; k++) { d[1 + 2 * k] = (u8)w[k]; d[2 + 2 * k] = (u8)(w[k] >> 8); }
            if (i) d[5] ^= 1;                    /* the first is the same sound again */
            CHECK(md_apply(&got, MD_PATCH, d, 43) == 1, "sound %d not taken", which[i]);
        }
        CHECK(got.extra[0] == 0xBD && got.extra[1] == 0xFF, "extra sounds %02x%02x after a transfer", got.extra[0], got.extra[1]);
    }
    s = transfer(1, 0.5, 0, 0, 400000);
    CHECK(s == MDR_BAD || s == MDR_DONE, "a click ends in state %d", s);
    /* a wrong byte anywhere is found */
    for (i = 0; i < 40; i++) {
        static struct md_rx rx;
        static u8 frame[MD_FRAME];
        int n = md_build(frame, &bank, 1, 1), at = 4 + (r8() << 8 | r8()) % (n - 4);
        frame[at] ^= (u8)(1 << (r8() & 7));
        md_rx_start(&rx);
        for (j = 0; j < n && rx.state != MDR_BAD; j++) md_rx_byte(&rx, frame[j]);
        CHECK(rx.state != MDR_DONE, "a wrong byte at %d of %d went unnoticed", at, n);
    }
}

int main(void) {
    test_sequencer();
    test_effects();
    test_modem();
    printf("test_drums       %d checks, %d failed\n", checks, fails);
    return fails != 0;
}
