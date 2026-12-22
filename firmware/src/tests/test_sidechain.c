/* Host test: the sidechain's detector and gain (firmware/sidechain/duck.h), against floating point: the logarithm and
   its inverse, the threshold, the ratio, the release's time constant, the makeup gain, and unity exactly (so that a
   target comes back bit for bit once the key has faded). */
#include <stdio.h>
#include <stdlib.h>
#include <math.h>
#include "sidechain/duck.h"

static int fails;
#define CHECK(c, ...) do { if (!(c)) { fails++; printf("FAIL %s:%d: ", __FILE__, __LINE__); printf(__VA_ARGS__); printf("\n"); } } while (0)

static double db_of_gain(unsigned g) { return 20 * log10(g / 16384.0); }

/* The peak a pad at level 127 gives in the mix for a sample of `dbfs` (0 = full scale). */
static unsigned mixed(double dbfs) { return (unsigned)(32767 * pow(10, dbfs / 20) * 127 * 128 / 131072.0 + 0.5); }

static void logs(void) {
    unsigned x;
    double worst = 0, e;
    for (x = 1; x < 0x40000000u; x += x / 7 + 1) {
        e = fabs(duck_log2(x) / 65536.0 - log2(x)) * 6.0206;
        if (e > worst) worst = e;
    }
    CHECK(worst < 0.01, "log2 off by %.4f dB", worst);
    CHECK(duck_log2(0) == 0, "log2(0)");
    worst = 0;
    for (int y = -14 * 65536; y <= 65536; y += 97) {
        e = fabs(db_of_gain(duck_exp2(y)) - y / 65536.0 * 6.0206);
        if (duck_exp2(y) > 1024 && e > worst) worst = e;      /* below, the Q14 result's own steps */
    }
    CHECK(worst < 0.01, "exp2 off by %.4f dB", worst);
    CHECK(duck_exp2(0) == DUCK_ONE, "unity is exact: %u", duck_exp2(0));
    CHECK(duck_exp2(65536) == 2 * DUCK_ONE, "+6.02 dB: %u", duck_exp2(65536));
    CHECK(duck_exp2(-15 * 65536) == 0, "silence below -84 dB");
    for (int y = -14 * 65536; y < 65536; y += 13)
        CHECK(duck_exp2(y + 13) >= duck_exp2(y), "exp2 not monotonic at %d", y);
    CHECK(duck_level(128, DUCK_ONE) == 128 && duck_level(127, DUCK_ONE) == 127, "level at unity");
    CHECK(duck_level(128, DUCK_ONE / 2) == 64, "level at half");
    CHECK(duck_level(128, 2 * DUCK_ONE) == 256, "level at +6 dB");
}

static struct duck d;
static void set(int thr, int ratio, int rel, int gain) {
    struct duck_set s = { (unsigned char)thr, (unsigned char)ratio, (unsigned char)rel, (unsigned char)gain };
    duck_config(&d, &s);
    d.red = 0;
}

static void threshold_and_ratio(void) {
    unsigned g;
    /* below the threshold (-32 dB): unity, exactly */
    set(128, 100, 0, 0);
    g = duck_block(&d, mixed(-33));
    CHECK(g == DUCK_ONE, "below the threshold: %u", g);
    CHECK(duck_block(&d, 0) == DUCK_ONE, "silence");
    /* 12 dB over at ratio 64: 12 dB down */
    set(128, 64, 0, 0);
    g = duck_block(&d, mixed(-20));
    CHECK(fabs(db_of_gain(g) + 12) < 0.2, "12 dB over, ratio 64: %.2f dB", db_of_gain(g));
    /* ratio 128: twice as far down */
    set(128, 128, 0, 0);
    g = duck_block(&d, mixed(-20));
    CHECK(fabs(db_of_gain(g) + 24) < 0.3, "12 dB over, ratio 128: %.2f dB", db_of_gain(g));
    /* ratio 0: nothing */
    set(128, 0, 0, 0);
    CHECK(duck_block(&d, mixed(0)) == DUCK_ONE, "ratio 0");
    /* ratio 255: silence */
    set(128, 255, 0, 0);
    CHECK(duck_block(&d, mixed(-31)) == 0, "ratio 255");
    /* threshold 0 (0 dB): a full-scale key at level 127 is at the threshold, not over */
    set(0, 255, 0, 0);
    CHECK(duck_block(&d, mixed(-0.1)) == DUCK_ONE, "threshold 0");
    /* threshold 255: -63.75 dB (a -60 dB key mixes to 4: a coarse level) */
    set(255, 64, 0, 0);
    g = duck_block(&d, mixed(-60));
    CHECK(fabs(db_of_gain(g) + 3.75) < 0.5, "threshold 255, -60 dB key: %.2f dB", db_of_gain(g));
}

static void release(void) {
    int rel, n, k;
    for (rel = 0; rel <= 255; rel += 51) {
        double tau = 10 * pow(2, rel / 32.0), want, got;
        set(128, 64, rel, 0);
        duck_block(&d, mixed(-8));                     /* 24 dB down */
        int start = d.red;
        n = (int)(tau / (32 / 44.1) + 0.5);           /* blocks in one time constant */
        for (k = 0; k < n; k++) duck_block(&d, 0);
        want = start / M_E, got = d.red;
        CHECK(fabs(got - want) / start < 0.05, "release %d: %.3f of the way after tau, want %.3f", rel, got / start, 1 / M_E);
        for (k = 0; k < 200000 && d.red; k++) duck_block(&d, 0);
        CHECK(d.red == 0 && duck_block(&d, 0) == DUCK_ONE, "release %d: back to unity exactly", rel);
    }
    /* the attack: at once */
    set(128, 64, 255, 0);
    duck_block(&d, 0);
    CHECK(fabs(db_of_gain(duck_block(&d, mixed(-20))) + 12) < 0.2, "attack within a block");
}

static void makeup(void) {
    unsigned g;
    set(128, 64, 0, 60);
    g = duck_block(&d, 0);
    CHECK(fabs(db_of_gain(g) - 6.0) < 0.05, "makeup 6.0 dB: %.3f", db_of_gain(g));
    set(128, 64, 0, 15);
    g = duck_block(&d, 0);
    CHECK(fabs(db_of_gain(g) - 1.5) < 0.05, "makeup 1.5 dB: %.3f", db_of_gain(g));
    set(128, 64, 0, 30);
    g = duck_block(&d, mixed(-20));
    CHECK(fabs(db_of_gain(g) - (3 - 12)) < 0.2, "makeup 3 dB, 12 dB down: %.3f", db_of_gain(g));
}

static void display(void) {
    set(128, 64, 0, 0);
    duck_block(&d, mixed(-20));
    CHECK(duck_db(&d) == 12 || duck_db(&d) == 11, "12 dB shown as %d", duck_db(&d));
    set(128, 64, 0, 0);
    CHECK(duck_db(&d) == 0, "none shown as %d", duck_db(&d));
}

int main(void) {
    logs();
    threshold_and_ratio();
    release();
    makeup();
    display();
    if (fails) { printf("%d failed\n", fails); return 1; }
    printf("ok\n");
    return 0;
}
