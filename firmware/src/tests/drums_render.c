/* The drums as the plugin plays them, made on the host: for the emulator's tests to compare with (crates/
   four0four-next-machine/tests/drums.rs). Writes 16-bit little-endian mono samples to the standard output.
     drums_render play <pattern 1..16> <frames>     the first bank's pattern from its start, as added to the bus
     drums_render bounce <pattern 1..16> <bars>     the same pattern's bounce, as written to the card
     drums_render hit <2 x sound + side, from 0> <hits>             that sound alone, a second for each hit, at 8000
     drums_render receive                           standard input: 16-bit mono at 44.1 kHz, a transfer; output: the bank
                                                    it holds (struct dr_bank, big-endian as on the card), exit 1 if bad
   BASS=<file>: play and bounce with the bass of that BASS.BIN; ALONE=1: without the drums. BPM=<n>: at that tempo. */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include "drums/modem.h"
#include "drums/kit.h"
#include "drums/extra_kit.h"
#include "drums/bass_kit.h"

static struct dr_bank B;
static struct bl_bank BB;
static struct de E;
static void md_record(struct md_rx *r, int tag, const u8 *d, int n) { (void)r; md_apply(&B, tag, d, n); }

/* What drums.c's make_loops makes. */
static struct dx_mem mem[DR_SOUNDS][2];
static void make_loops(void) {
    static struct px p;
    void *room = malloc(8192 * 8);
    int i;
    for (i = 0; i < 2 * DR_SOUNDS; i++) {
        const struct ps_sound *s = dx_kit[i >> 1][i & 1].ps;
        struct ps_ready *r;
        if (!s) continue;
        r = calloc(1, PX_SIZE(s));
        px_begin(&p, s, room, r, DX_SEED(i >> 1, i & 1));
        while (!px_step(&p)) ;
        mem[i >> 1][i & 1] = (struct dx_mem){ r, (short *)(r + 1) };
    }
    free(room);
    E.dx = dx_kit; E.mem = mem;
}

static void out(float x) {
    int v = (int)x;
    short s = (short)(v > 32767 ? 32767 : v < -32768 ? -32768 : v);
    putchar(s & 255); putchar(s >> 8 & 255);
}
/* As drums.c does for a render: rounded off near the top when the bass is in it. */
static float bend(float x) {
    float a = dm_abs(x), k = 24000.0f, r = 32767.0f - k;
    if (!E.bass.b || a <= k) return x;
    a = dm_min((a - k) * (0.5f / r), 1.0f);
    a = k + r * a * (2.0f - a);
    return x < 0.0f ? -a : a;
}
static void bass(float gain) {
    FILE *f = getenv("BASS") ? fopen(getenv("BASS"), "rb") : 0;
    if (!f) return;
    if (fread(&BB, 1, sizeof BB, f) != sizeof BB) exit(3);
    fclose(f);
    bl_init(&E.bass, &BB, bv_kit);
    E.bass.gain = gain;
    if (getenv("ALONE")) E.mute = 15;
}
static void be(const u16 *w, int n) { while (n-- > 0) { putchar(*w >> 8); putchar(*w++ & 255); } }

int main(int argc, char **argv) {
    static float buf[32];
    int n = argc > 3 ? atoi(argv[3]) : 0, i, bar = 0, on = 0;
    B = dr_kit;
    if (argc > 1 && !strcmp(argv[1], "receive")) {
        static struct md_rx rx;
        int lo, hi, k;
        md_rx_start(&rx);
        while ((lo = getchar()) != EOF && (hi = getchar()) != EOF) md_rx_sample(&rx, (float)(short)(hi << 8 | lo) / 32768.0f);
        if (rx.state != MDR_DONE) { fprintf(stderr, "state %d after %d records\n", rx.state, rx.nrec); return 1; }
        md_unlock(&B);
        for (i = 0; i < DR_SOUNDS; i++) be(B.sound[i].side[0], 2 * DV_N);
        for (k = 0; k < DR_PATTERNS; k++) {
            fwrite(B.pat[k].lane, 1, sizeof B.pat[k].lane, stdout);
            fwrite(B.pat[k].fx, 1, sizeof B.pat[k].fx + sizeof B.pat[k].accent, stdout);
            be(B.pat[k].lock[0], 8);
        }
        fwrite(B.knob, 1, sizeof B.knob, stdout);
        return 0;
    }
    if (argc < 4) return 2;
    if (getenv("BPM")) B.bpm = (u8)atoi(getenv("BPM"));
    de_init(&E, &B);
    if (!getenv("CLASSIC")) make_loops();
    if (!strcmp(argv[1], "hit")) {                                     /* <2 x sound + side> <hits, a second each> */
        for (i = atoi(argv[2]); n > 0; n--) {
            int k;
            B.knob[i >> 1][1] = i & 1 ? 255 : 0;
            de_sound(&E, i >> 1, 127, 0, 0);
            de_hit(&E, &E.lane[i >> 1 & 3]);
            for (bar = 0; bar < 44100; bar += 32) {
                memset(buf, 0, sizeof buf);
                de_render(&E, buf, 8, 8000.0f, -1);
                for (k = 0; k < 32; k++) out(buf[k]);
            }
            while (de_active(&E)) de_render(&E, buf, 8, 0.0f, -1);     /* the next one from silence */
        }
        return 0;
    }
    E.pat = (u8)(atoi(argv[2]) - 1);
    B.nchain = 1; B.chain[0] = E.pat;
    bass(!strcmp(argv[1], "play") ? 64.0f : 64.0f * 1024.0f / 127.0f);
    if (!strcmp(argv[1], "play")) de_render(&E, buf, 8, 0.0f, -1);     /* the block that chose the pattern */
    de_start(&E);
    if (strcmp(argv[1], "play")) E.bass.round = E.bass.last = (u32)n;
    if (!strcmp(argv[1], "play"))
        for (; n > 0; n -= 32) {
            memset(buf, 0, sizeof buf);
            de_render(&E, buf, 8, (float)B.level * 64.0f, -1);
            for (i = 0; i < 32 && i < n; i++) out(buf[i]);
        }
    else
        for (;;) {
            memset(buf, 0, sizeof buf);
            bar = E.bar;
            de_render(&E, buf, 1, (float)B.level * (64.0f * 1024.0f / 127.0f), -1);
            if (E.bar != bar) { if (on && !--n) return 0; on = 1; }
            if (on) for (i = 0; i < 4; i++) out(bend(buf[i]));
        }
    return 0;
}
