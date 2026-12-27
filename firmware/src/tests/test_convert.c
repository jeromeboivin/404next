/* Host test: the conversion's pads and hits (convert/tracks.h): each pattern's hits against the drums' own sequencer
   (drums/seq.h), which plays it step by step; the pads' rules; the limits. */
#include <math.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
/* The sequencer's hits, as it makes them. A repeat due as the column's next hit comes is struck out by it at once. */
static struct { int t, key, vel, pitch, morph; } log_[4096];
static int nlog, now;
#define DE_HIT(e, l) logged((l)->snd, (l)->vel, (l)->pitch, (l)->morph)
static void logged(int key, int vel, int pitch, int morph) {
    int i;
    for (i = nlog - 1; i >= 0 && log_[i].t == now && (log_[i].key & 3) != (key & 3); i--) ;
    if (i < 0 || log_[i].t != now) i = nlog++;
    log_[i].t = now; log_[i].key = key; log_[i].vel = vel; log_[i].pitch = pitch; log_[i].morph = morph;
}
#include "drums/seq.h"
#include "convert/tracks.h"

static int fails, checks;
#define CHECK(c, ...) do { checks++; if (!(c)) { fails++; printf("FAIL line %d: ", __LINE__); printf(__VA_ARGS__); putchar('\n'); } } while (0)

static struct dr_bank b;
static struct se_hit hits[4096];
static struct se s = { hits, 0, 4096, 0 };
static struct cv_pad pad[CV_PADS];
static unsigned seed = 1;
static int dice(int n) { seed = seed * 1664525u + 1013904223u; return (int)((seed >> 8) % (unsigned)n); }

/* A bank with `n` patterns in its chain, sounds below `keys`, a hit in `odds` of 8 places; locks and repeats at will. */
static void make(int n, int keys, int odds, int locks) {
    static const int times[] = { 1, 1, 1, 2, 3, 4, 6, 8, 5, 7 };
    int p, l, i, k;
    memset(&b, 0, sizeof b);
    b.bpm = 120; b.swing = (u8)dice(12); b.nchain = (u8)n;
    for (i = 0; i < n; i++) b.chain[i] = (u8)dice(16);
    for (i = 0; i < DR_SOUNDS; i++) { b.knob[i][0] = (u8)dice(256); b.knob[i][1] = (u8)dice(256); }
    for (p = 0; p < DR_PATTERNS; p++)
        for (l = 0; l < DR_LANES; l++)
            for (i = 0; i < DR_STEPS; i++) {
                if (dice(8) >= odds) continue;
                k = dice(keys / 4);
                b.pat[p].lane[l].trig[i] = (u8)(k << 4 | times[dice(10)] | (dice(4) ? 0 : DR_ACCENT));
                b.pat[p].lane[l].pm[i][0] = (u8)dice(256); b.pat[p].lane[l].pm[i][1] = (u8)dice(256);
                if (locks && !dice(8)) b.pat[p].lock[dice(2)][l] |= (u16)(1u << i);
            }
}

/* The hits against two rounds of the sequencer, of which the second counts. */
static void against(int heard) {
    static struct de e;
    static unsigned char seen[4096];
    int bars = cv_bars(&b), i, j, n = 0, t;
    memset(seen, 0, sizeof seen);
    de_init(&e, &b);
    de_start(&e);
    if (b.nchain <= 1) { b.nchain = 1; b.chain[0] = (u8)heard; e.pat = (u8)heard; }
    nlog = 0;
    for (now = 0; now < 2 * bars * DR_BAR; now++) { if (now == bars * DR_BAR) nlog = 0; de_tick(&e); }
    CHECK(s.n == nlog, "%d hits, not %d", s.n, nlog);
    for (i = 0; i < nlog; i++) {
        struct cv_pad h;
        h.key = (u8)log_[i].key; h.pitch = (u8)log_[i].pitch; h.morph = (u8)log_[i].morph;
        t = (log_[i].t - bars * DR_BAR) >> 1;
        for (j = 0; j < s.n; j++)
            if (!seen[j] && s.h[j].t == t && se_pad(&s.h[j]) == 60 + cv_find(pad, &h) && s.h[j].v == (log_[i].vel == 127 ? 127 : 50)) break;
        if (j < s.n) seen[j] = 1, n++;
    }
    CHECK(n == nlog, "%d of %d hits where the drums play them", n, nlog);
}

int main(void) {
    int i, r, k, n;
    for (r = 0; r < 400; r++) {
        int keys = 4 + 4 * dice(3), heard = dice(16);
        make(dice(3) ? 1 : 1 + dice(8), keys, 1 + dice(7), r & 1);
        n = cv_plan(&b, heard, pad);
        for (i = 0; i < 8; i++) CHECK(pad[i].key == i && pad[i].pitch == b.knob[i][0] && pad[i].morph == b.knob[i][1], "pad %d", i + 1);
        for (i = 0; i < CV_PADS; i++) if (pad[i].key != CV_NONE) pad[i].vol = 50;
        CHECK(cv_hits(&b, heard, pad, 60, &s) == 0 && s.n >= n, "the hits");
        for (i = 1; i < s.n; i++) CHECK(s.h[i - 1].t <= s.h[i].t, "out of order");
        against(heard);
    }
    /* Sounds 13 to 16 go to pads left, from 9 on; more than twelve sounds don't. */
    memset(&b, 0, sizeof b);
    b.nchain = 1;
    for (k = 12; k < 16; k++) b.pat[3].lane[k & 3].trig[0] = 0x31;
    CHECK(cv_plan(&b, 3, pad) == 4, "four hits");
    for (k = 12; k < 16; k++) CHECK(pad[k - 4].key == k, "sound %d", k + 1);
    b.pat[3].lane[0].trig[1] = 0x21;                       /* sound 9 is on its pad: another's, from 1 on */
    CHECK(cv_plan(&b, 3, pad) == 5 && pad[8].key == 8 && pad[0].key == 15, "sound 16 on pad 1");
    for (k = 0; k < 16; k++) b.pat[3].lane[k & 3].trig[k >> 2] = (u8)((k >> 2) << 4 | 1);
    CHECK(cv_plan(&b, 3, pad) == -1, "sixteen sounds");
    CHECK(cv_plan(&b, 4, pad) == 0, "an empty pattern");
    /* A silent sound's hits are left out; a full list says so. */
    memset(&b, 0, sizeof b);
    b.pat[0].lane[0].trig[0] = 1; b.pat[0].lane[1].trig[0] = 1;
    cv_plan(&b, 0, pad);
    pad[1].key = CV_NONE;
    CHECK(!cv_hits(&b, 0, pad, 0, &s) && s.n == 1 && s.h[0].note == SE_NOTE, "one hit left");
    s.max = 0;
    CHECK(cv_hits(&b, 0, pad, 0, &s) == -1, "a full list");
    if (fails) { printf("%d of %d checks failed\n", fails, checks); return 1; }
    printf("%d checks passed\n", checks);
    return 0;
}
