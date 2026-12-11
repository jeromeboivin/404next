/* SP-404SX Plus: the extension loader (included at the end of vari.c; in the free area above the vector table).
   SHIFT + SUB PAD on the Play page loads /SP404PLUS/BROWSER.BIN into reserved RAM, the first time only, and
   opens it. The loader sits in front of three hooks of the fork: the Play page event (pev_stub), the Play page
   refresh (pref_stub) and the 100 ms tick (tick_stub). Nothing here runs at power-on, so Roland's card updater
   always runs first: a bad extension file can't stop a card update. See ext.h.
   Room: the fork's RAM (.vbss) moved from this area to the heap RAM (link.ld), which holds garbage at power-on:
   the loader's first tick clears it, as the image used to (only the resampler state relies on that). */
#include "ext.h"

#define BTN_SUBPAD 0                 /* SUB PAD's event id (pads are 1 to 12) */
#define EXT_HDR ((struct ext_hdr *)EXT_BASE)
#define R_OPURGE ((void (*)(unsigned a, unsigned n))0x0C080828)  /* operand cache purge over a range */
#define R_MEMSET ((void (*)(void *d, int c, unsigned n))0x0C0F3F90)

/* want: SHIFT + SUB PAD asked for the extension; state: 0 = not loaded, 1 = loaded, 2 = open; up: the first tick
   has cleared the fork's RAM. In the image (zeros), not garbage RAM. */
struct ext { volatile unsigned char want, state, up; };
struct ext ext_st SECT(".cavedata");
static const char ext_path[] SECT(".rodata.cave") = "/SP404PLUS/BROWSER.BIN";
extern unsigned vbss_start[], vbss_end[];                       /* link.ld */

/* Play page event (pev_stub): the extension while it is open; SHIFT + SUB PAD asks for it; anything else goes on to
   the fork's chain (mute menu, chromatic mode, Roland). */
CAVE int ext_pev(void *page, struct event *e, evfn orig) {
    if (ext_st.state == 2) {
        if (EXT_HDR->event(page, e) < 0) ext_st.state = 1;
        return 0;
    }
    if (e->type == 0 && e->id == BTN_SUBPAD && e->val && R_HELD(BTN_SHIFT)) { ext_st.want = 1; return 0; }
    return mute_page_event(page, e, orig);
}

/* Play page refresh (pref_stub): the extension alone while it is open (it owns the display), else the fork's. */
CAVE int ext_pref(void *page, pgfn orig) {
    if (ext_st.state == 2) return EXT_HDR->refresh(page);
    return mute_page_refresh(page, orig);
}

/* 100 ms tick (tick_stub): the fork's tick, then the card work: loading and opening on request (a missing or bad
   file does nothing; the extension shows its own errors once open), the extension's own tick while it is open. */
CAVE int ext_tick(int ret, int ms) {
    int n = 0, fd;
    if (!ext_st.up) { R_MEMSET(vbss_start, 0, (unsigned)(vbss_end - vbss_start) * 4); ext_st.up = 1; }
#if CHOP_FULL
    ret = chop_tick(ret, ms);
#else
    ret = mute_tick(ret, ms);
#endif
    if (ext_st.want) {
        ext_st.want = 0;
        if (!ext_st.state) {
            R_LOCK(14);
            fd = R_OPEN(ext_path, 1);
            if (fd >= 0) { n = R_READ(fd, (void *)EXT_BASE, EXT_MAX); R_CLOSE(fd); }
            R_UNLOCK(14);
            if (n >= (int)sizeof(struct ext_hdr) && EXT_HDR->magic == EXT_MAGIC && EXT_HDR->size == (unsigned)n) {
                R_OPURGE(EXT_BASE, n);
                ext_st.state = 1;
            }
        }
        if (ext_st.state == 1) { EXT_HDR->open(); ext_st.state = 2; }
    }
    if (ext_st.state == 2) EXT_HDR->tick(ms);
    return ret;
}
