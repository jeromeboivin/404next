/* SP-404SX/A EXTRAfirmware: pan's menu (one translation unit: included by extra.c) */
/* ------------------------------------------------------------------ pan: menu */
/* SHIFT + START/END/LEVEL (from the main screen, or anywhere on the TIME/BPM page, the chromatic menu included; not in
   FWD mode, where it is Roland's BWD) opens a pan menu for the current pad (the last pad played): mode 10 of the
   TIME/BPM page. CTRL 3 sets the pad's pan: fully left L50, centre detent C (knob 62..65, as varispeed's), fully
   right R50; the display shows L50 .. L 1, C, R 1 .. R50, and only changes when CTRL 3 is turned. CTRL 1 / 2 do
   nothing. START/END/LEVEL blinks, TIME/BPM is off. START/END/LEVEL closes it for the main screen; the pad it edits,
   or a key of a chromatic bank, plays and keeps it; another pad closes it and Roland leaves the page for that pad;
   SHIFT + TIME/BPM switches to the chromatic menu; entering the play page closes it (chr_page_enter). */
/* Knob 0..127 -> pan -50..+50: 62 positions each side of the detent; (n * 50 + 61) / 62 as a multiply and shift
   (exact for n = 1..62), so both ends are 50 and every value is reached. */
NOINLINE static int pan_pos(int v) {
    int n = v <= 61 ? 62 - (v < 0 ? 0 : v) : v >= 66 ? v - 65 : 0;
    if (!n) return 0;
    n = ((n * 50 + 61) * 1057) >> 16;
    return v <= 61 ? -n : n;
}
NOINLINE static void pan_show(void) {
    int v = pan_tab.v[chr_st.mpad];
    char *t = v < 0 ? show_num('L', -v) : show_num('R', v);   /* L50 .. L 1, R 1 .. R50 */
    if (!v) { t[0] = 'C'; t[1] = 0; }
    R_SHOWS(t, 1);
}
NOINLINE static void pan_open(struct page *p) {
    int pad = R_GET(P_CURPAD, -1);
    chr_st.want = 0;
    if (pad < 0 || pad >= 120) return;
    chr_st.mpad = (unsigned char)pad;
    chr_st.menu = 2;
    p->mode = MODE_PAN;
}
/* TIME/BPM page event hook (ev_stub): SHIFT + START/END/LEVEL opens the pan menu (in it too: it stays); in the pan
   menu everything but SHIFT + TIME/BPM is the menu's (1 = taken, 0 = Roland's; CANCEL is taken and does nothing);
   everything else to vari_ev. */
NOINLINE int pan_event(struct page *p, struct event *e) {
    int id = e->id, pad;
    if (e->type == 0 && e->val && R_HELD(BTN_SHIFT) && !FWDMODE) {
        if (id == BTN_SEL) { pan_open(p); return 1; }
        if (id == BTN_BPM) return vari_ev(p, e);
    }
    if (p->mode != MODE_PAN) return vari_ev(p, e);
    if (e->type != 0) {
        if (e->type == 1 && id == 2) {
            s8 v = (s8)pan_pos(e->val), *pp = &pan_tab.v[chr_st.mpad];
            if (*pp != v) { *pp = v; pan_tab.dirty = 1; }
            pan_show();
        }
        return 1;                                   /* CTRL 1 / 2: nothing */
    }
    if (!e->val || id == BTN_SHIFT) return 0;       /* releases and SHIFT: Roland's */
    if (id == BTN_SEL) { chr_st.menu = 0; R_SETPAGE(0, 1); return 1; }
    if (id == BTN_CANCEL) return 1;                 /* nothing (Roland's would open its START/END/LEVEL view), as CANCEL
                                                       alone in the chromatic menu; with SHIFT too */
    if (id >= 1 && id <= 12) {
        pad = R_GET(P_BANK, -1) * 12 + id - 1;
        if (pad == chr_st.mpad) return 0;           /* plays; Roland keeps the page for its own pad */
        if (chr_keyof(pad) >= 0) return 1;          /* a chromatic key: plays, the page stays */
    }
    chr_st.menu = 0;                                /* another pad or button: the menu closes, then Roland's */
    return 0;
}
/* TIME/BPM page enter and refresh (pan_enter_stub / pan_refresh_stub): Roland's, which draws the display (our menus)
   and then the TIME/BPM / START/END/LEVEL LEDs from the mode; in the pan menu START/END/LEVEL blinks instead. */
NOINLINE int pan_led(struct page *p, pgfn orig) {
    int r = orig(p);
    if (p->mode == MODE_PAN && chr_st.menu == 2) { R_LED(LED_BPM, 0); R_LED(LED_SEL, 2); }
    return r;
}
