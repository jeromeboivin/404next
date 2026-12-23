/* SP-404SX/A EXTRAfirmware: patterns while resampling (one translation unit: included by extra.c; DEV_NOTES "Patterns
   while resampling"). With resampling armed (RDY) or recording (REC), PATTERN SELECT opens Roland's pattern select
   page; a pattern chosen there starts, and an armed recording starts with it. PATTERN SELECT goes back to the
   resampling page, where REC ends the recording, as stock; the pattern plays on (404Next, ADR 0008: upstream stops it;
   our final REC also records at once, so RDY is not waited in: build.py LIVE_RESAMPLE). Roland's own code does the rest:
   the sampler doesn't depend on the page shown, and the resampling page's enter keeps an armed or running recording.
   chr_st.rsp: the pattern page was opened from resampling; set here, cleared when the play page is entered (every end
   of resampling goes there: chr_page_enter). All of it runs in the UI task but rsp_idle (Roland's MIDI sync start / continue). */
typedef int (*pmsgfn)(void *page, int msg);
typedef int (*pmidifn)(void *page, const unsigned char *m);
typedef int (*idlefn)(void);
/* Resampling page event (rsmev_stub, its vtable slot): PATTERN SELECT at RDY / REC (page states 3..5: Roland arms at
   3 and records at 5; 4 is never set) opens the pattern page, in pattern mode as stock enters it: the effect buttons
   act on the pattern in that mode (effect on 0x0C0D14CC), on the current pad otherwise (on the resampling page the
   destination: empty), and the resampling page's set-up left it off. A pad played turns it off again (play_pad), as
   on stock. */
NOINLINE int rsp_rsmev(void *page, struct event *e, evfn orig) {
    unsigned st = ((const u32 *)page)[2] - 3;
    if (e->type == 0 && e->id == BTN_PTNSEL && e->val && st < 3) {
        DIAG_TRACE(1, e->id);
        chr_st.rsp = 1;
        R_PTNMODE(1);
        R_SETPAGE(0, PG_PTNSEL);
        return 1;
    }
#if DIAG                                            /* a press here after the pattern page was opened: before / after */
    if (chr_st.rsp && e->type == 0 && e->val) {
        int r;
        DIAG_TRACE(6, e->id); r = orig(page, e); DIAG_TRACE(7, e->id);
        return r;
    }
#endif
    return orig(page, e);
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
#if DIAG                                            /* a pad, bank or effect press: before / after Roland's handler */
    if (RSP_KEEP(id) && e->val) {
        int r;
        DIAG_TRACE(2, id); r = orig(page, e); DIAG_TRACE(3, id);
        return r;
    }
    if (e->val && id != BTN_PTNSEL) DIAG_TRACE(4, id);
#endif
    if (RSP_KEEP(id)) return orig(page, e);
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
   sequencer, idleseq_stub): yes while resampling. The UI's start first starts an armed recording, so it begins with
   the pattern (Roland's own kick: it does nothing unless armed). */
NOINLINE int rsp_start(idlefn orig) {
    if (!chr_st.rsp) return orig();
    R_SMPKICK();
    return 1;
}
NOINLINE int rsp_idle(idlefn orig) {
    return chr_st.rsp ? 1 : orig();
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
