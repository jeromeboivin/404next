/* SP-404SX/A EXTRAfirmware: patterns while resampling (one translation unit: included by extra.c; DEV_NOTES "Patterns
   while resampling"). Once the destination of a resample is chosen, and while it records, PATTERN SELECT opens Roland's
   pattern select page. Pressed before the recording runs, a pattern starts from its top with it; PATTERN SELECT goes
   back to the resampling page, where REC starts or ends the recording, as stock; the pattern plays on (404Next, ADR
   0008: upstream stops it, and starts the recording from RDY, which our final REC doesn't wait in: build.py
   LIVE_RESAMPLE). Roland's own code does the rest: the sampler doesn't depend on the page shown, and the resampling
   page's enter keeps an armed or running recording.
   chr_st.rsp: bit 0: the pattern page was opened from resampling; bit 1: pattern mode was set on the resampling page.
   Cleared when the play page is entered (every end of resampling goes there: chr_page_enter). All of it runs in the UI
   task but rsp_idle (Roland's MIDI sync start / continue) and rsp_extok (the panel's input task). */
typedef int (*pmsgfn)(void *page, int msg);
typedef int (*pmidifn)(void *page, const unsigned char *m);
typedef int (*idlefn)(void);
/* An effect button (25..29) or MFX (30) while resampling. Roland's effect on (0x0C0D0B10) acts on the pad chosen last or,
   in pattern mode, on the input alone (system setting 11); either way it takes the effect from every other pad
   (0x0C0D0710). Choosing the destination makes that empty pad the one chosen last: on 1.07 the effect goes to nothing,
   and a pattern's pads lose theirs. So the destination's choice sets pattern mode, and an effect turned on in it goes to
   what is heard: the input and every pad, but the destination (its new sound has the effect in it). A pad played turns
   pattern mode off (play_pad), and the effect button is that pad's, as on stock. */
NOINLINE int rsp_fx(void *page, struct event *e, evfn orig) {
    int r = orig(page, e);
    if (e->type == 0 && (unsigned)(e->id - BTN_FX) < 6 && e->val && R_SYS(11) && R_SYS(1)) {
        R_SETN(P_FXPAD, 1, 120, 0);
        R_SETN(P_FXPAD + R_GET(P_RSMDST, -1), 0, 1, 0);
    }
    return r;
}
/* Resampling page event (rsmev_stub, its vtable slot): PATTERN SELECT once the destination is chosen (page states 2..5;
   4 is never set) opens the pattern page. Pattern mode is on from that choice, before any pad can be heard (rsp_fx). */
NOINLINE int rsp_rsmev(void *page, struct event *e, evfn orig) {
    const u32 *st = (const u32 *)page + 2;
    int r;
    if (e->type == 0 && e->id == BTN_PTNSEL && e->val && *st - 2 < 4) {
        DIAG_TRACE(1, e->id);
        chr_st.rsp = 1;
        R_PTNMODE(1);
        R_SETPAGE(0, PG_PTNSEL);
        return 1;
    }
#if DIAG                                            /* a press here after the pattern page was opened: before / after */
    int tr = chr_st.rsp && e->type == 0 && e->val;
    if (tr) DIAG_TRACE(6, e->id);
#endif
    r = rsp_fx(page, e, orig);
#if DIAG
    if (tr) DIAG_TRACE(7, e->id);
#endif
    if (*st == 2) {
        chr_st.rsp |= 2;
        R_PTNMODE(1);
    }
    return r;
}
/* A pattern pressed before the recording runs starts from its top, one already playing or not (Roland's pattern page
   would queue it, or stop it if it is the one playing), and the recording with it. An empty pattern: nothing.
   The one playing stops first (at once, not at the sequencer's next clock: choosing a pattern after the stop does that),
   and has 20 ms to fade out: 1.07 takes 18, which the recording would begin with. The sequencer plays its first note 6
   to 8 ms after it is asked to start, and that note starts the recording as on stock (SMPFIRST: nothing else can play by
   then), so the new pad begins as after 1.07's own start. A pattern that begins with a rest: the resampling page's own
   final REC starts the recording at that moment (it does nothing more to one that runs, and gives the page its state). */
#define RSP_FADE 20
#define RSP_TOP  8
NOINLINE int rsp_first(int id) {
    int n = R_GET(P_PTNBANK, -1) * 12 + id - 1;
    if (R_PTNGET(4, n) > 0) {
        int plays = R_PTNGET(0, 0);
        if (plays) R_PTNSTOP();
        R_PTNSET(2, n, 0);
        if (plays) R_UIWAIT(RSP_FADE);
        SMPFIRST = 1;
        R_PTNGO();
        R_UIWAIT(RSP_TOP);
        R_RSMBTN(RSMPAGE, BTN_REC, 1);
    }
    return 0;
}
/* Pattern page event (ptnev_stub): while resampling, only what plays patterns is Roland's: the pads (choose, start,
   stop, queue), the bank buttons (15..19: Roland's bank select takes the pattern bank on this page), the effect
   buttons (25..29), MFX (30: held, Roland's MFX select page, class 3 like this one, so the pattern plays on; released,
   back here) and the knobs. PATTERN SELECT goes back to the resampling page, at REC if the recording started
   meanwhile (its own message was taken here: rsp_ptnmsg); pattern mode stays as it is. Everything else is ignored:
   those buttons leave for pages that neither end the recording nor come back here (SHIFT + a pad: the settings
   pages). (A recording that ends by itself while MFX is held: its message goes to the MFX page, as from the
   resampling page on stock.) */
#define RSP_KEEP(id) ((unsigned)((id) - 1) < 12 || (unsigned)((id) - BTN_BANK) < 5 || (unsigned)((id) - BTN_FX) < 6)
NOINLINE int rsp_ptnev(void *page, struct event *e, evfn orig) {
    int id = e->id;
    if (!chr_st.rsp || e->type == 1) return orig(page, e);
    if (e->type != 0 || R_HELD(BTN_SHIFT)) return 0;
    if ((unsigned)(id - 1) < 12 && e->val && SMPSTATE == 1) return rsp_first(id);
#if DIAG                                            /* a pad, bank or effect press: before / after Roland's handler */
    if (RSP_KEEP(id) && e->val) {
        int r;
        DIAG_TRACE(2, id); r = rsp_fx(page, e, orig); DIAG_TRACE(3, id);
        return r;
    }
    if (e->val && id != BTN_PTNSEL) DIAG_TRACE(4, id);
#endif
    if (RSP_KEEP(id)) return rsp_fx(page, e, orig);
    if (id == BTN_PTNSEL && e->val) {
        DIAG_TRACE(5, id);
        if (SMPSTATE == 3) RSMPAGE[2] = 5;
        R_SETPAGE(0, PG_RESMP);
    }
    return 0;
}
/* Pattern page's sampler messages (ptnmsg_stub): while resampling, message 0 is the sampler's (Roland posts it to the
   page shown). Recording: nothing to draw here (rsp_ptnev sets REC on the way back). Idle again (the time limit, a
   full card): the resampling page's own method ends it, as on its own page, and goes to the play page. */
NOINLINE int rsp_ptnmsg(void *page, int msg, pmsgfn orig) {
    if (!chr_st.rsp || msg != 0) return orig(page, msg);
    if (!SMPSTATE) R_RSMMSG(RSMPAGE, 0);
    return 0;
}
/* Pattern page's MIDI start / stop method (ptnmidi_stub): Roland's leaves for the play page, which would strand the
   recording; while resampling the page stays (the sequencer still acts on the message itself). */
NOINLINE int rsp_ptnmidi(void *page, const unsigned char *m, pmidifn orig) {
    return chr_st.rsp ? 0 : orig(page, m);
}
/* Roland's "sampler idle" check before a pattern starts (0x0C08FD50; on the UI's start, idleui_stub, and in the
   sequencer, idleseq_stub): yes while resampling with the pattern page opened. */
NOINLINE int rsp_idle(idlefn orig) {
    return chr_st.rsp & 1 ? 1 : orig();
}
/* May the panel switch EXT SOURCE on? Roland's EXT SOURCE handler asks as for a pad (0x0C0BDD28, its literal
   0x0C0F1AC0: this function itself), and the resampling page keeps pads silent until the recording runs. Yes once the
   destination is chosen; otherwise Roland's answer. */
NOINLINE int rsp_extok(int kind) {
    const u32 *p = CURPAGE;
    if (p == RSMPAGE && p[2] == 2) return 1;
    return R_KINDSEL(kind);
}
/* The resampling page's refresh (rsmref_stub, its vtable slot; Roland's UI loop calls the page shown's refresh every
   other pass, 0x0C0D1A4E): Roland's, then the EXT SOURCE light from the input state, as the play, pattern and MFX
   pages draw it (0x0C0D1098: lit when 0x0C0F1A58 answers 1). Stock never needs it there: resampling turned the input
   off and refused EXT SOURCE (test build F lets it through). */
typedef int (*refrfn)(void *page);
NOINLINE int rsp_refresh(void *page, refrfn orig) {
    int r = orig(page);
    R_LED(LED_EXT, R_INPUTON() == 1);
    return r;
}
