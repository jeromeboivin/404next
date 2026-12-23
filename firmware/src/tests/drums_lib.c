/* The drum engine as a shared library, for the tests that compare it with pythonic (test_drums_voice.py). */
#pragma GCC diagnostic ignored "-Wunused-function"
#pragma GCC diagnostic ignored "-Wmaybe-uninitialized"
#include "../firmware/drums/voice.h"

/* A sound's norm[21] hit at velocities vel[i] on blocks at[i]; nb blocks to out, seed: the noise's. */
void drum_render(const float *norm, const float *vel, const int *at, int hits, int nb, u32 seed, float *out) {
    struct dv v;
    int i, b;
    dv_init(&v, seed);
    dv_derive(&v.d, norm);
    dv_changed(&v, norm);
    for (i = 0; i < nb * 4; i++) out[i] = 0.0f;
    for (b = 0, i = 0; b < nb; b++) {
        while (i < hits && at[i] == b) dv_trigger(&v, vel[i++]);
        dv_render(&v, 0, 0, out + b * 4, 1, (u32)b, 1.0f);
    }
}

/* ---- the modem and the sequencer, for test_drums_modem.py and by hand */
#include <string.h>
static struct dr_bank *rx_bank;
static int rx_log[64], rx_n;
#include "../firmware/drums/modem.h"
static void md_record(struct md_rx *r, int tag, const u8 *d, int n) {
    (void)r;
    if (rx_n < 64) rx_log[rx_n++] = tag;
    md_apply(rx_bank, tag, d, n);
}
int bank_size(void) { return (int)sizeof(struct dr_bank); }
int frame_build(u8 *buf, const struct dr_bank *b, u32 sounds, u32 patterns) { return md_build(buf, b, sounds, patterns); }
int modem_send(const u8 *f, int n, float *out, int max) {
    struct md_tx t;
    int i;
    md_tx_start(&t, f, n);
    for (i = 0; i < max && !t.done; i++) out[i] = md_tx_sample(&t);
    return i;
}
/* Returns md_rx.state; info: records, bytes, preamble runs. */
int modem_receive(const float *x, int n, struct dr_bank *b, int *info, int *log) {
    static struct md_rx r;
    int i;
    rx_bank = b;
    rx_n = 0;
    md_rx_start(&r);
    for (i = 0; i < n; i++) md_rx_sample(&r, x[i]);
    info[0] = rx_n; info[1] = r.pos; info[2] = r.pre;
    memcpy(log, rx_log, sizeof rx_log);
    if (r.state == MDR_DONE) md_unlock(b);
    return r.state;
}
void bank_play(const struct dr_bank *b, int pat, float *out, int nb) {
    static struct de e;
    de_init(&e, b);
    e.pat = (u8)pat;
    de_start(&e);
    if (!b->nchain) e.pat = (u8)pat;
    for (; nb >= 8; nb -= 8, out += 32) de_render(&e, out, 8, 1.0f, -1);
}
