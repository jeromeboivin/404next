/* SP-404SX/A EXTRAfirmware: the hooked Roland pages: which page is shown, the TIME/BPM page's display and event entries
   (one translation unit: included by extra.c) */
/* (defined in feat/vari.c and feat/chroma.c) */
u32 pad_ratio(int pad);
static void show_bpm(int x10, u32 r);
static void vari_show(void);
int vari_event(struct page *p, struct event *e);
static void chr_open(struct page *p);
static int chr_cancel(struct event *e);
static int chr_menu_ev(struct event *e);

/* The page shown now: 1 = play page or TIME/BPM page, 2 = resampling with the destination chosen (RDY / REC),
   3 = resampling while choosing the destination, 0 = anything else (pattern mode and pattern recording have
   their own pages, so they are 0). Chromatic keys play on 1 and 2. */
NOINLINE static int chr_page(void) {
    const u32 *pg = CURPAGE;
    u32 vt;
    if (!pg) return 0;
    vt = pg[0];
    if (vt == VT_PLAY || vt == VT_EDIT) return 1;
    if (vt == VT_RESMP) return (int)pg[2] >= 3 ? 2 : 3;
    return 0;
}
#define chr_ok() ((unsigned)(chr_page() - 1) < 2u)

/* Display hook. Mode 8: CTRL 3. Modes 6 (CTRL 2) and 7 (CTRL 1): when the pad has a speed, show the
   tempo you hear (the stock value x speed); otherwise, and for stock texts, Roland's display runs. */
int vari_display(struct page *p) {
    int m = p->mode, pad, v;
    u32 r;
    if (chr_menu(p)) return 1;
    if (m == MODE_VARI) { vari_show(); return 1; }
    if (m != 6 && m != 7) return 0;
    pad = cur_pad();
    if (pad < 0) return 0;
    r = pad_ratio(pad);
    if (r == UNITY) return 0;
    if (m == 6) {
        if (p->f12 == 1) return 0;            /* stock shows the pattern tempo here */
        v = R_GET(P_ORIG, pad);
    } else {
        if (R_GET(P_NOTM, pad) == 1 || R_GET(P_SYNC, pad) != 2) return 0;   /* "---", OFF, PTN */
        v = R_GET(P_MOD, pad);
    }
    show_bpm(v, r);
    return 1;
}

/* TIME/BPM page event hook (ev_stub): SHIFT + TIME/BPM (in the menu too: turns the bank on again, as from the
   play page), the chromatic menu, keys; everything else to vari_event. */
int vari_ev(struct page *p, struct event *e) {
    if (e->type == 0 && e->id == BTN_BPM && e->val && R_HELD(BTN_SHIFT) && !FWDMODE) { chr_open(p); return 1; }
    if (p->mode == MODE_CHR) return e->id == BTN_CANCEL ? chr_cancel(e) : chr_menu_ev(e);
    if (chr_padkey(e)) return 1;
    return vari_event(p, e);
}
