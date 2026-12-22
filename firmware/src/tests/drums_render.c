/* The drums as the plugin plays them, made on the host: for the emulator's tests to compare with (crates/
   four0four-next-machine/tests/drums.rs). Writes 16-bit little-endian mono samples to the standard output.
     drums_render play <pattern 1..16> <frames>     the first bank's pattern from its start, as added to the bus
     drums_render bounce <pattern 1..16> <bars>     the same pattern's bounce, as written to the card
     drums_render receive                           standard input: 16-bit mono at 44.1 kHz, a transfer; output: the bank
                                                    it holds (struct dr_bank, big-endian as on the card), exit 1 if bad */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include "drums/modem.h"
#include "drums/kit.h"

static struct dr_bank B;
static struct de E;
static void md_record(struct md_rx *r, int tag, const u8 *d, int n) { (void)r; md_apply(&B, tag, d, n); }

static void out(float x) {
    int v = (int)x;
    short s = (short)(v > 32767 ? 32767 : v < -32768 ? -32768 : v);
    putchar(s & 255); putchar(s >> 8 & 255);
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
    de_init(&E, &B);
    E.pat = (u8)(atoi(argv[2]) - 1);
    if (!strcmp(argv[1], "play")) de_render(&E, buf, 8, 0.0f, -1);     /* the block that chose the pattern */
    de_start(&E);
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
            if (on) for (i = 0; i < 4; i++) out(buf[i]);
        }
    return 0;
}
