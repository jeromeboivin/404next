/* 404Next: the extension loader (one translation unit: included at the end of extra.c).
   SHIFT + SUB PAD on the Play page loads /404NEXT/BROWSER.BIN into reserved RAM, the first time only, and
   opens it. The loader sits in front of three hooks of the fork: the Play page event (pev_stub), the Play page
   refresh (pref_stub) and the 100 ms tick (tick_stub). Nothing here loads or runs the extension at power-on, so
   Roland's card updater always runs first: a bad extension file can't stop a card update. See ext.h.
   Room: build.py's packer places these functions, but for ext_tick: the tick runs from power-on, so it is pinned
   (EARLY) in an area EXTRAfirmware already runs its own tick from on hardware. The heap RAM is cleared by chop_tick. */
#include "ext.h"

#define BTN_SUBPAD 0                 /* SUB PAD's event id (pads are 1 to 12) */
#define EXT_HDR ((struct ext_hdr *)EXT_BASE)
#define R_OPURGE ((void (*)(unsigned a, unsigned n))0x0C080828)  /* operand cache purge over a range */

/* want: SHIFT + SUB PAD asked for the extension; state: 0 = not loaded, 1 = loaded, 2 = open. In the image (zeros),
   not in the heap RAM: the tick reads them before that is cleared. */
struct ext { volatile unsigned char want, state; };
struct ext ext_st SECT(".chopdata");
static const char ext_path[] SECT(".rodata.ext") = "/404NEXT/BROWSER.BIN";

/* Play page event (pev_stub): the extension while it is open; SHIFT + SUB PAD asks for it; anything else goes on to
   the fork's chain (mute menu, chromatic mode, Roland). */
NOINLINE int ext_pev(void *page, struct event *e, evfn orig) {
    if (ext_st.state == 2) {
        if (EXT_HDR->event(page, e) < 0) ext_st.state = 1;
        return 0;
    }
    if (e->type == 0 && e->id == BTN_SUBPAD && e->val && R_HELD(BTN_SHIFT)) { ext_st.want = 1; return 0; }
    return mute_page_event(page, e, orig);
}

/* Play page refresh (pref_stub): the extension alone while it is open (it owns the display), else the fork's. */
NOINLINE int ext_pref(void *page, pgfn orig) {
    if (ext_st.state == 2) return EXT_HDR->refresh(page);
    return mute_page_refresh(page, orig);
}

/* Reads the extension, the first time only; 0 when it isn't there (a missing or bad file: nothing changes). */
NOINLINE int ext_load(void) {
    int n = 0, fd;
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
    return ext_st.state;
}

/* 100 ms tick (tick_stub): the fork's tick, then the card work: loading and opening on request (the extension shows
   its own errors once open), the extension's own tick while it is open. */
NOINLINE int ext_tick(int ret, int ms) {
    ret = chop_tick(ret, ms);
    if (ext_st.want) {
        ext_st.want = 0;
        if (ext_load() == 1) { EXT_HDR->open(); ext_st.state = 2; }
    }
    if (ext_st.state == 2) EXT_HDR->tick(ms);
    return ret;
}
