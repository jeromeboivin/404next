/* SP-404SX/A EXTRAfirmware: varispeed: speed and the TIME/BPM page UI (one translation unit: included by extra.c) */
/* ------------------------------------------------------------------ speed + UI */
#define PTN_POS  (125 - 64)         /* knob 125..127: PTN, follow the pattern tempo */
#define R_MIN    0x4000u            /* PTN range: 0.25x (-24 semitones) */
#define R_MAX    0x3FFFFu           /* .. just under 4x (+24 st) */
#define V_MAX    0x7FFFFu           /* the resampler supports any ratio < 8 (chromatic notes up to +35 st) */


/* Stock Time Modify rate in 1/1000 (0x0C09611C): target * 1000 / orig, folded by octaves into 500..1300. */
__attribute__((noinline)) static int tm_rate(int target10, int orig10) {
    int r;
    if (target10 <= 0 || target10 > 30000) return 1000;            /* not a real tempo: no stretch */
    r = R_DIV(target10 * 1000, orig10);
    while (r > 1300) r /= 2;
    while (r > 0 && r < 500) r *= 2;
    return r;
}
/* Tempo x10 the pad plays at with Time Modify applied (before varispeed), as stock playback computes it. */
__attribute__((noinline)) static int base_bpm(int pad) {
    int orig = R_GET(P_ORIG, pad);
    if (orig > 0 && orig <= 30000 && R_GET(P_NOTM, pad) != 1) {
        int sync = R_GET(P_SYNC, pad);
        if (sync == 2) return R_DIV(orig * tm_rate(R_GET(P_MOD, pad), orig), 1000);
        if (sync == 1) return R_DIV(orig * tm_rate(R_DIV(R_TEMPO(), 10), orig), 1000);
    }
    return orig;
}
/* Speed ratio for a pad in Q16 (0x10000 = normal). Any stored byte gives a ratio in [0.25, 4). */
__attribute__((noinline)) u32 pad_ratio(int pad) {
    int pos = vari_pos_of(pad);
    if (pos < PTN_POS) return ((u32)vari_ratio_u8[(pos + 64) & 127] + 128) << 8;
    if (R_GET(P_NOTM, pad) != 1 && R_GET(P_SYNC, pad) == 1) return UNITY;   /* Time Modify already follows */
    int base = base_bpm(pad), t = R_TEMPO();
    if (base <= 0 || base > 30000 || t <= 0 || t > 30000) return UNITY;
    u32 r = (u32)R_DIV(t << 16, base * 10);
    if (r < R_MIN) r = R_MIN;
    if (r > R_MAX) r = R_MAX;
    return r;
}
__attribute__((noinline)) static void show_bpm(int x10, u32 r) {
    R_SHOWN(R_DIV((int)(((u32)x10 * r) >> 16) + 5, 10));
}
__attribute__((noinline)) static void vari_show(void) {
    int pad = cur_pad();
    const char *txt = STR_DASH;
    if (pad >= 0) {
        int pos = vari_pos_of(pad);
        txt = STR_OFF;
        if (pos >= PTN_POS) txt = STR_PTN;
        else if (pos > 2 - 64) { show_bpm(base_bpm(pad), pad_ratio(pad)); return; }
    }
    R_SHOWS(txt, 1);
}
s16 vari_snap[2] SECT(".vbss");        /* CTRL 1 / CTRL 2 positions when CTRL 3 was last turned */

/* CTRL 3 turned: store the speed, remember where CTRL 1 / CTRL 2 are, show the CTRL 3 view. */
__attribute__((noinline)) static void ctrl3(struct page *p, int v, int pad) {
    if (pad >= 0) {
        if (v < 0) v = 0;
        if (vari_pos_of(pad) != (s8)(v - 64)) { vari_pos_of(pad) = (s8)(v - 64); vari_dirty_ms = 1; }
    }
    vari_snap[0] = KNOBPOS[0];
    vari_snap[1] = KNOBPOS[1];
    p->mode = MODE_VARI;
    vari_show();
}
/* Event hook (all events of the TIME/BPM page).
   CTRL 3: our speed; the page shows the CTRL 3 view (mode 8) until CTRL 1 / CTRL 2 is really turned or the
   TIME/BPM button is pressed. Every other event is passed to Roland with mode 8 left alone: Roland's handlers
   behave the same for modes 7 and 8 except for CTRL 1 / CTRL 2 and that button, which get mode 7 first.
   CTRL 1 / CTRL 2 moving by 2 steps or less from where they were while CTRL 3 was turned counts as knob noise.
   CTRL 2 (original BPM) also resets the speed, as Roland's CTRL 2 resets Time Modify. */
int vari_event(struct page *p, struct event *e) {
    int m = p->mode;
    if (e->type == 1 && m >= 5 && m <= MODE_VARI) {
        int pad = cur_pad(), id = e->id;
        if (id == 2) { ctrl3(p, e->val, pad); return 1; }
        if (id <= 1) {
            if (m == MODE_VARI) {
                int d = e->val - vari_snap[id];
                if (d >= -2 && d <= 2) return 1;              /* noise: keep showing CTRL 3 */
                p->mode = 7;
            }
            if (id == 1 && pad >= 0 && p->f12 == 0 && vari_pos_of(pad) != 0) {
                vari_pos_of(pad) = 0;
                vari_dirty_ms = 1;
            }
        }
        return 0;
    }
    if (m == MODE_VARI && e->type == 0 && e->id == BTN_BPM) p->mode = 7;
    return 0;
}
