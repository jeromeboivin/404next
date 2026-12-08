/* SP-404SX/A EXTRAfirmware: chop mode (equal slices), included at the end of vari.c.
   SHIFT + MARK on the play page opens the mute group menu for the last pad played; in it CTRL 2 chooses OFF / EqL
   (equal slices) and CTRL 3 the number of slices, C 2 .. C12. REC blinks, and confirms: the pad's sample, between
   its start and end points, is cut into that many equal slices on pads 1..n of its bank (MARK closes the menu
   without confirming). SHIFT + MARK + CANCEL turns it off.

   Nothing of the bank is changed on the card or in Roland's PAD_INFO table. Roland reaches every pad's settings
   through a pointer (PADPTR[pad] -> the pad's PAD_INFO entry); for the slices those pointers go to entries of our
   own (a slot's sh: the source's entry with the slice's start / end points, LOOP off), and each slice's
   head buffer is loaded from the source's file with those points. So Roland plays, edits and streams a slice as a
   pad of its own (polyphony, START/END/LEVEL, varispeed, patterns, MIDI), while PAD_INFO.BIN, written from Roland's
   table, keeps the bank's real pads. The pads above the last slice keep their samples but don't play from the pads
   or MIDI (as in a chromatic bank). Up to CHOP_SLOTS banks at once, one chopped sample each.
   Chromatic mode works on top of it as on any bank: the bank's keys then play its chromatic source, which may be a
   slice.

   The slots (chop_tab, about 1.4 KB) live in RAM taken from the bottom of Roland's heap (build.py raises the heap's
   start; Roland's allocator hands out its heap from the top), not in the image: they hold garbage at power-on, so
   nothing reads them before the first tick clears them (chop_st.init), and chop_st, in the image, says which are
   in use.

   Speed, mute group and pan live in our tables by pad number: while a bank is chopped its slices' pads hold the
   slices' values (the source's when the bank is chopped) and the pads' own values wait in its slot's real.

   Tasks. The menu runs in the UI task and only leaves a request. Roland's sample task owns the pads (it plays them
   and loads their head buffers), so everything that touches them runs there: the 100 ms tick posts Roland's MARK
   command with a magic argument, and the command's handler (cmd_stub -> chop_cmd) does one step per command: apply
   the request, then one head buffer per step, so playing voices keep being served in between.

   Roland code that would destroy the hidden pads is kept off them: a pad's entry reset by its number (Roland's
   answer to a bad file or a too-short region, from the head buffer code), delete (it erases the file named after
   the pad), copy and exchange. Sampling can't target a slice: Roland only offers empty pads, and a slice never
   looks empty. */

#ifndef CHOP
#define CHOP(n) __attribute__((noinline, section(".text.chop" #n)))   /* the factory test pages' vtable area (link.ld) */
#endif
#ifndef CHOP_FULL
#define CHOP_FULL 1               /* 0: test build A, the menu only (no pad is touched, nothing is saved) */
#endif
#ifndef HEADBUF                   /* (PADPTR, Roland's pad -> PAD_INFO entry pointers: vari.c) */
#define HEADBUF(p) ((unsigned char *)0x0C18B32C + (p) * 90684)          /* Roland: the pad's head buffer          */
#define R_LOADPAD  ((int  (*)(unsigned char *buf, int pad))0x0C08AAEC)  /* open the pad's file, fill the buffer   */
#define R_FILLHEAD ((void (*)(unsigned char *buf))0x0C08A8CC)           /* fill it again from the pad's points    */
#define R_POSTMARK ((void (*)(int unused, int arg))0x0C0960C4)          /* post the MARK command (arg: 1 / 0)     */
#endif
#define HB_FILE  90152            /* head buffer: two file handles (< 0: nothing loaded) */
#define HB_PAD   90168            /* head buffer: the pad whose PAD_INFO entry it is filled from */
#define CHOP_MAGIC 0x43485031u    /* "CHP1" */
#define CHOP_ARG   0x4348         /* our MARK command argument; Roland's are 1 (pressed) and 0 (released) */
#define CHOP_MIN   2048           /* shortest slice, in 4-byte units (46 ms stereo, 93 ms mono) */

/* One chopped bank (on = 0: a free slot): the bank, the source pad and its sample's fingerprint, the number of
   slices; the slices' pads' own speed / mute group / pan, the slices' ones, and the slices' entries. */
#define CHOP_SLOTS 3
struct chop {
    unsigned char on, bank, src, n;
    unsigned char fp, r[3];
    s8 real[3][12], cur[3][12];
    unsigned char sh[12][32];
};
/* Saved verbatim as CHOP.BIN, with a checksum behind it. */
struct chopf {
    u32 magic;
    struct chop s[CHOP_SLOTS];
};
struct chopf chop_tab SECT(".chopram");
/* Not saved (in the image: all 0 at power-on). The menu: the knob last turned (0 the mute group, 1 CTRL 2, 2
   CTRL 3), what CTRL 2 / CTRL 3 are set to, and whether either was turned since it opened. The request (go: 1 =
   r_mode / r_n / r_src from the menu, 2 = the table read from the card). ready: the slots whose slices' entries are in
   place (bit s). posted: ticks since the command was posted (0: none on its way). guard: a slice's head buffer is
   being loaded. init: chop_tab cleared. todo: pads whose head buffers are still to load (bit p & 31 of todo[p >> 5]).
   early: a bank was just chopped (CHOP.BIN goes to the card before the other files). */
struct chops {
    unsigned char mk, m_mode, m_n, go, r_mode, r_n, r_src, ready, posted, guard, init, turned;
    unsigned char need, early;          /* need: Roland (re)loaded PAD_INFO, CHOP.BIN is to be read */
    unsigned char cfrom, cto;           /* a slice being copied: its pad + 1 (0: none), its source's pad */
    u32 todo[4], sum;
    volatile int dirty;
};
struct chops chop_st SECT(".chopdata");
#define TODO(p) chop_st.todo[(p) >> 5]
#define TBIT(p) (1u << ((p) & 31))
static const char chop_path[] SECT(".rodata.chop") = "/ROLAND/SP-404SX/SMPL/CHOP.BIN";
static const char chop_eq_s[] SECT(".rodata.chr") = "EqL";      /* (with chromatic mode's texts: chrg) */
static const char chop_none_s[] SECT(".rodata.chr") = "C--";    /* CTRL 3: too short for 2 slices */

/* ---- the menu (UI task) */
/* Slices may be in place. Not once Roland has reloaded PAD_INFO (load_stub), which puts every pad back on its own
   entry and file: the next tick then starts over from CHOP.BIN. */
#if CHOP_FULL
CHOP(live)                                          /* the filename helper, after reval_stub (link.ld) */
#else
CHOP(liveA)                                         /* build A: the helper holds pad_fp, this goes to vt */
#endif
static int chop_live(void) {
    return chop_st.ready && !vari_need_load && !chop_st.need;
}
static int chop_find(int b);
/* The slot of the pad's bank if its slices are in place, else -1. */
CHOP(at) int chop_at(int pad) {
    int s = chop_find(chr_bankof(pad));
    return s >= 0 && (chop_st.ready >> s & 1) && chop_live() ? s : -1;
}
/* The slice on this pad, or -1. */
CHOP(slot) static int chop_slot(int pad) {
    int s = chop_at(pad);
    unsigned i;
    if (s < 0) return -1;
    i = (unsigned)(pad - chop_tab.s[s].bank * 12);
    return i < chop_tab.s[s].n ? (int)i : -1;
}
/* CTRL 3 position -> slices: 11 zones, 2 fully left .. 12 fully right, but no more than the menu's pad's sample has
   room for between its start and end points (in a chopped bank its source's, which a re-chop cuts): each slice at
   least CHOP_MIN 4-byte units, as chop_plan asks (floor(u / n) >= CHOP_MIN exactly when u >> 11 >= n). The knob
   stops there, every count keeping its place; below 2 (C--): it can't be chopped. Roland's own table: the pads' own
   samples (an empty pad: start = end). */
CHOP(count) static int chop_count(int v) {
    int s = chop_at(mute_st.pad), n = 2 + (((v < 0 ? 0 : v) * 11) >> 7);
    const u32 *e = (const u32 *)(PADINFO + (s >= 0 ? chop_tab.s[s].src : mute_st.pad) * 32);
    u32 m = e[3] > e[2] ? (e[3] - e[2]) >> 13 : 0;
    return (u32)n < m ? n : (int)m;
}
/* The slot of chopped bank b (slices in place or still to be), or with b = -1 a free slot; -1: none. Build A has
   no slots in use and a free one. */
CHOP(mine) static int chop_find(int b) {
    int s;
    if (!CHOP_FULL) return b < 0 ? 0 : -1;
    if (chop_st.init)
        for (s = 0; s < CHOP_SLOTS; s++)
            if (b < 0 ? !chop_tab.s[s].on : chop_tab.s[s].on && chop_tab.s[s].bank == b) return s;
    return -1;
}
/* The menu opens: on a slice CTRL 2 / CTRL 3 start at EqL and the number of slices; on any other pad at OFF and
   where CTRL 3 is. */
CHOP(open) static void chop_open(void) {
    int s = chop_at(mute_st.pad);
    chop_st.mk = 0;
    chop_st.turned = 0;
    chop_st.m_mode = chop_slot(mute_st.pad) >= 0;
    chop_st.m_n = chop_st.m_mode ? chop_tab.s[s].n : (unsigned char)chop_count(KNOBPOS[2]);
}
/* CTRL 2: OFF in the left third, then equal slices (the right third is kept for a later mode). CTRL 3: slices. */
CHOP(knob) static void chop_knob(int id, int v) {
    chop_st.turned |= (unsigned char)id;            /* bit 0: CTRL 2 turned, bit 1: CTRL 3 */
    if (id == 1) chop_st.m_mode = v >= 43;
    else chop_st.m_n = (unsigned char)chop_count(v);
}
/* There is something for REC to confirm (REC blinks): CTRL 2 or CTRL 3 was turned in the menu, and what they show
   would change something. On a slice: OFF turns the bank's chop mode off; once CTRL 3 has been touched, EqL chops
   its source again into the number shown, the same number too (every slice anew: a way back from edited slices);
   CTRL 2 alone, back on EqL at the same number: nothing. On a pad of a bank that isn't chopped: EqL chops that pad,
   if a slot is free; on a chopped bank's other pads nothing (one chopped sample per bank: off first). OFF on a pad
   that isn't a slice does nothing. */
#if CHOP_FULL
CHOP(pend)                                          /* chopy (link.ld) */
#else
CHOP(pendA)                                         /* build A: 8 B bigger, to vt */
#endif
static int chop_pend(void) {
    int s = chop_find(chr_bankof(mute_st.pad)), sl = chop_slot(mute_st.pad) >= 0;
    if (!chop_st.turned) return 0;
    if (!chop_st.m_mode) return sl;
    if (chop_st.m_n < 2) return 0;                  /* (C--: too short to chop) */
    if (sl) return (chop_st.turned & 2) || chop_tab.s[s].n != chop_st.m_n;
    return s < 0 && chop_find(-1) >= 0;
}
/* REC confirms what chop_pend found. off: SHIFT + MARK + CANCEL, on any pad of a chopped bank: its chop mode off.
   The request names the bank by its source (a slice: the bank's source). */
CHOP(confirm) static void chop_confirm(int off) {
    int s = chop_find(chr_bankof(mute_st.pad));
    if (off ? s < 0 : !chop_pend()) return;
    chop_st.r_src = s >= 0 ? chop_tab.s[s].src : mute_st.pad;
    chop_st.r_n = chop_st.m_n;
    chop_st.r_mode = !off && chop_st.m_mode;
#if CHOP_FULL
    chop_st.go = 1;
#endif
}
/* The menu's display (MARK blinking, REC too while there is something to confirm): the knob last turned. */
CHOP(show) static void mute_show(void) {
    int g = mute_st.g[mute_st.pad];
    const char *s = g ? show_num('M', g) : STR_OFF;
    if (chop_st.mk == 1) s = chop_st.m_mode ? chop_eq_s : STR_OFF;
    if (chop_st.mk == 2) s = chop_st.m_n < 2 ? chop_none_s : show_num('C', chop_st.m_n);
    R_SHOWS(s, 1);
    R_LED(LED_MARK, 2);
    R_LED(LED_REC, chop_pend() ? 2 : 0);
}
/* Play page event hook (pev_stub), before chromatic mode's and Roland's. SHIFT + MARK opens the menu for the
   current pad; the MARK press that opens or closes it and its release are taken (Roland would start or end setting
   the pad's start / end points with them). In the menu: knobs are its own (CTRL 1: mute group OFF, then 1..10;
   CTRL 2 / CTRL 3: chop mode); MARK closes it (the chop setting not confirmed); REC, while it blinks, confirms the
   chop setting and closes it, press and release taken (Roland would open the sampling page); CANCEL while SHIFT and
   MARK are still held from opening it turns chop mode off and closes it (as SHIFT + TIME/BPM + CANCEL does for
   chromatic mode); the edited pad plays as usual, and so do the other pads of its bank while it is chopped (as a
   chromatic bank's keys in its menu): a slice pressed becomes the edited pad, with a slice count that was dialled kept
   (else the menu starts over for it: EqL, its count; so does an OFF dialled or left from a pad above the slices); any other pad or button (REC
   too when it doesn't blink) closes it first; releases and SHIFT: Roland's. mute_st.eat: the releases still owed to the menu (EAT_MARK, EAT_REC). */
#define EAT_MARK 1
#define EAT_REC  2
CHOP(ev) int mute_page_event(void *page, struct event *e, evfn orig) {
    int id = e->id, pad, bit = id == BTN_MARK ? EAT_MARK : id == BTN_REC ? EAT_REC : 0;
    if (e->type == 0 && (mute_st.eat & bit)) {
        mute_st.eat &= (unsigned char)~bit;
        if (!e->val) return 0;                      /* a new press instead: the release went to another page */
    }
    if (mute_st.open) {
        if (e->type != 0) {
            if (e->type == 1 && id <= 2) {
                int v = e->val < 0 ? 0 : e->val;
                if (id == 0) {
                    unsigned char *gp = &mute_st.g[mute_st.pad], g = (unsigned char)((v * 11) >> 7);
                    if (*gp != g) { *gp = g; mute_st.dirty = 1; }
                } else chop_knob(id, v);
                chop_st.mk = (unsigned char)id;
                mute_show();
            }
            return 0;
        }
        if (e->val && id != BTN_SHIFT) {
            int off = id == BTN_CANCEL && R_HELD(BTN_SHIFT) && R_HELD(BTN_MARK);
            if (id == BTN_MARK || off || (id == BTN_REC && chop_pend())) {
                if (id != BTN_MARK) chop_confirm(off);
                mute_close();
                mute_st.eat |= (unsigned char)bit;  /* off: MARK is still down, and its release is owed already */
                return 0;
            }
            pad = id >= 1 && id <= 12 ? R_GET(P_BANK, -1) * 12 + id - 1 : -1;
            if (pad != mute_st.pad) {
                int s = pad < 0 ? -1 : chop_at(pad);
                if (s < 0 || s != chop_at(mute_st.pad)) mute_close();
                else if (chop_slot(pad) >= 0) {
                    mute_st.pad = (unsigned char)pad;
                    if (!chop_st.turned || !chop_st.m_mode) chop_open();
                }
            }
        }
    } else if (e->type == 0 && e->id == BTN_MARK && e->val) {
        if (R_HELD(BTN_SHIFT) && (pad = cur_pad()) >= 0) {
            mute_st.pad = (unsigned char)pad;
            mute_st.open = 1;
            mute_st.eat |= EAT_MARK;
            chop_open();
            mute_show();
            return 0;
        }
    }
    return chr_page_event(page, e, orig);
}

#if CHOP_FULL
/* Note handler's play request (chr_request, sample task), a pad press or a MIDI note on the SP's own channel: a pad
   of a chopped bank above its slices doesn't play, as in a chromatic bank only its keys play (pattern playback
   isn't asked). 1: drop it, as Roland's request drops a pad with no sample. */
CHOP(shut) int chop_shut(int pad) {
    int s = chop_at(pad);
    if (s < 0) return 0;
    chr_st.show = 1;                                /* a pad of a chopped bank: X.ON again (chr_page_refresh) */
    pad -= chop_tab.s[s].bank * 12 + chop_tab.s[s].n;
    return (unsigned)pad < (unsigned)(12 - chop_tab.s[s].n);
}

/* ---- the slices (sample task) */
/* Speed (0), mute group (1) and pan (2) of n pads from `first`: read into v, or written from it. */
CHOP(tabs) static void chop_tabs(int put, s8 (*v)[12], int first, int n) {
    int i;
    for (i = 0; i < n; i++) {
        int p = first + i;
        if (put) {
            vari_tab.e[p].pos = v[0][i]; mute_st.g[p] = (unsigned char)v[1][i]; pan_tab.v[p] = v[2][i];
        } else {
            v[0][i] = vari_tab.e[p].pos; v[1][i] = (s8)mute_st.g[p]; v[2][i] = pan_tab.v[p];
        }
    }
    if (put) { vari_dirty_ms = 1; mute_st.dirty = 1; pan_tab.dirty = 1; }
}
/* Cut the source's sample, between its start and end points, into n equal slices: sh[i] = its entry with the
   slice's points (multiples of 4 bytes from the start point, the last one ending on the end point), LOOP off, GATE
   and the rest as the source's. The source's entry is read from Roland's table itself, which always holds the pad's
   own sample. Returns 0
   if the pad is empty or a slice would be shorter than CHOP_MIN; sh = 0 only asks. */
CHOP(plan) static int chop_plan(int src, int n, unsigned char (*sh)[32]) {
    const u32 *e = (const u32 *)(PADINFO + src * 32);
    u32 s = e[2], t = e[3], u, base, rem, a, b;
    int i, k;
    if (e[1] <= 512 || t <= s) return 0;
    u = (t - s) >> 2;
    base = (u32)R_DIV((int)u, n);
    rem = u - base * (u32)n;
    if (base < CHOP_MIN) return 0;
    if (!sh) return 1;
    for (i = 0, a = s; i < n; i++, a = b) {
        u32 *d = (u32 *)sh[i];
        b = i + 1 < n ? s + ((base * (u32)(i + 1) + (u32)R_DIV((int)(rem * (u32)(i + 1)), n)) << 2) : t;
        for (k = 0; k < 8; k++) d[k] = e[k];
        d[2] = a; d[3] = b;
        sh[i][18] = 0;                              /* LOOP off; GATE (19) as the source's */
    }
    return 1;
}
/* A pad's head buffer: stop the pad if it plays (as the mute groups do), close its file as Roland's own close
   does, but leave the pad's PAD_INFO entry alone (Roland's close resets it), and queue it for loading again. An
   unloaded pad doesn't play. */
CHOP(unload) static void chop_unload(int pad) {
    int *h = (int *)(HEADBUF(pad) + HB_FILE);
    if (R_PLAYING(pad)) chr_stop(pad);
    if (h[0] >= 0) { R_CLOSE(h[0]); R_CLOSE(h[1]); }
    h[0] = h[1] = -1;
    TODO(pad) |= TBIT(pad);
}
/* on: slot s is complete (bank, source, slices, entries, cur), the slices take their pads: Roland's pointers to our
   entries, the slices' speed / group / pan. 0: its bank goes back to its own pads: Roland's pointers to its own
   table, the pads' own speed / group / pan. Either way the pads' head buffers are loaded in the next steps. */
CHOP(place) static void chop_set(int s, int on) {
    struct chop *t = &chop_tab.s[s];
    int i, p;
    for (i = 0; i < t->n; i++) {
        p = t->bank * 12 + i;
        chop_unload(p);
        PADPTR[p] = on ? t->sh[i] : (unsigned char *)PADINFO + p * 32;
    }
    if (on) chop_st.ready |= (unsigned char)(1u << s);
    else chop_st.ready &= (unsigned char)~(1u << s);
    t->on = (unsigned char)on;
    chop_tabs(1, on ? t->cur : t->real, t->bank * 12, t->n);
}
/* Roland's pointers for the slices' pads, to our entries, after Roland's PAD_INFO save, which points every pad back
   at its own table (reval_stub). */
CHOP(point) void chop_repoint(void) {
    int s, i;
    if (!chop_live()) return;
    for (s = 0; s < CHOP_SLOTS; s++)
        if (chop_st.ready >> s & 1) {
            struct chop *t = &chop_tab.s[s];
            for (i = 0; i < t->n; i++) PADPTR[t->bank * 12 + i] = t->sh[i];
        }
}
/* One step of a request (chop_st.go). Slots read from the card are placed first, one per step. Then the menu's
   request for the source's bank: its slot (if chopped) goes back, and with r_mode a slot (its own, else a free one)
   is chopped anew. */
CHOP(apply) static void chop_apply(void) {
    struct chop *t;
    int src = chop_st.r_src, n = chop_st.r_n, b = chr_bankof(src), s, i;
    for (s = 0; s < CHOP_SLOTS; s++)
        if (chop_tab.s[s].on && !(chop_st.ready >> s & 1)) { chop_set(s, 1); return; }
    if (chop_st.go != 1) { chop_st.go = 0; return; }
    chop_st.go = 0;
    if (chop_st.r_mode && !chop_plan(src, n, 0)) return;            /* can't: as it was */
    s = chop_find(b);
    if (s >= 0) chop_set(s, 0);
    if (!chop_st.r_mode || (s < 0 && (s = chop_find(-1)) < 0)) return;
    t = &chop_tab.s[s];
    t->bank = (unsigned char)b; t->src = (unsigned char)src; t->n = (unsigned char)n;
    t->fp = pad_fp(src);
    chop_plan(src, n, t->sh);
    chop_tabs(0, t->real, b * 12, n);
    for (i = 0; i < n; i++) {                   /* the slices start with the source's speed, group and pan */
        t->cur[0][i] = vari_tab.e[src].pos; t->cur[1][i] = (s8)mute_st.g[src]; t->cur[2][i] = pan_tab.v[src];
    }
    chop_st.early = 1;
    chop_set(s, 1);
}
/* Roland's FAT driver refuses to open a file that is open already: its open (0x0C0D6B74) looks the file up in its
   open-file table (0x0C0DB59C: 0 = found, -1 = not) and fails with -5 unless it gets -1. That lookup is called
   through the open's own literal (isopen_stub): while a slice or its source loads, the answer is "not open", so each
   slice's buffer gets an open of its own on the source's file (its own table slot and cluster map; the name record
   is counted). At any other time, and for every other caller of the lookup, Roland's answer stands. (The driver's
   handle duplicate 0x0C0D3028 is no way round: only from a file's first handle, 8 per open.) */
typedef int (*lkfn)(void *vol, u32 cl, void *out);
CHOP(isopen) int chop_isopen(void *vol, u32 cl, void *out, lkfn orig) {
    int r = orig(vol, cl, out);
    return chop_st.guard && !chop_st.cfrom ? -1 : r;   /* a slice's load; not a copy (its guard) */
}
/* One pad's head buffer. A slice: Roland's load of the source pad opens the source's file in this buffer and
   checks it; then the buffer is given the slice's pad and filled again, from the slice's points. The source pad's
   own buffer, above the slices after a re-slice to fewer: the same (the slices have its file open). Any other pad:
   Roland's load, if the pad has a sample. While a slice or the source loads (guard), the file may be open already
   (chop_isopen) and a failure must not make Roland reset a PAD_INFO entry (chop_reset). */
static int chop_kept(int pad, int src);
CHOP(load) static void chop_load_pad(int pad) {
    unsigned char *buf = HEADBUF(pad);
    if (chop_kept(pad, 1)) {                        /* a slice, or its bank's source */
        chop_st.guard = 1;
        if (R_LOADPAD(buf, chop_tab.s[chop_at(pad)].src) && *(int *)(buf + HB_FILE) >= 0) {
            buf[HB_PAD] = (unsigned char)pad;
            R_FILLHEAD(buf);
        }
        buf[HB_PAD] = (unsigned char)pad;
        chop_st.guard = 0;
    } else {
        const unsigned char *e = PADPTR[pad];       /* Roland's own "has a sample" test (0x0C0903D4) */
        if (e && *(const u32 *)(e + 4) > 512) R_LOADPAD(buf, pad);
    }
}
/* Roland's MARK command handler (cmd_stub): our argument = one step of our work, anything else is Roland's. */
typedef int (*cmdfn)(unsigned char *ev);
CHOP(cmd) int chop_cmd(unsigned char *ev, cmdfn orig) {
    int p;
    if (ev[6] != (CHOP_ARG >> 8) || ev[7] != (CHOP_ARG & 0xFF)) return orig(ev);
    chop_st.posted = 0;
    if (vari_need_load || chop_st.need) return 0;   /* PAD_INFO was reloaded: the tick starts over first */
    if (chop_st.go) { chop_apply(); return 0; }
    for (p = 0; p < 120; p++)
        if (TODO(p) & TBIT(p)) {
            TODO(p) &= ~TBIT(p);
            chop_load_pad(p);
            break;
        }
    return 0;
}

/* ---- keeping Roland off the hidden pads (sample task) */
/* Roland resets a pad's PAD_INFO entry, in its own table, by the pad's number (reset_stub: the two calls in the
   head buffer's close, taken after a bad file header, a region shorter than a block or a read error). For a
   slice's pad that entry is the hidden pad's: not reset. The slice just stays unloaded. */
typedef void (*padfn)(int pad);
CHOP(reset) void chop_reset(int pad, padfn orig) {
    if (chop_st.guard || chop_slot(pad) >= 0) return;
    orig(pad);
}
/* A slice's pad, or with src the source's pad of a chopped bank. */
CHOP(kept) static int chop_kept(int pad, int src) {
    int s = chop_at(pad);
    return s >= 0 && (chop_slot(pad) >= 0 || (src && pad == chop_tab.s[s].src));
}
/* Roland's delete (erase_stub: both delete commands) erases the file named after the pad: not for a slice's pad
   (the hidden pad's file) nor the source's (the slices play it). */
CHOP(erase) void chop_erase(int pad, padfn orig) {
    if (chop_kept(pad, 1)) return;
    orig(pad);
}
/* Roland's copy worker names its files after the pads (0x0C0953FC, called through the worker's own literal:
   path_stub). While a slice is copied (chop_xop: cfrom, cto), the slice's pad names its source's file. */
typedef int (*pathfn)(char *buf, int pad);
CHOP(cpath) int chop_cpath(char *buf, int pad, pathfn orig) {
    if (pad + 1 == chop_st.cfrom) pad = chop_st.cto;
    return orig(buf, pad);
}
/* Roland's copy and exchange workers (xcopy_stub / xexch_stub, pads in params 60 / 61) move the files named after
   the pads. Refused (1 = failed): exchange with a slice's pad or the source's, copy onto either (onto the source's
   pad above its slices, Roland would write the file the slices play).
   Copy of a slice: Roland's copy with the slice's pad naming the source's file (chop_cpath); it reads the entry to
   copy through the pointer table, so the new pad gets the source's whole file and the slice's entry (points, level,
   GATE, LOOP), and vari_xop gives it the slice's speed / group / pan: a pad of its own. Roland opens the source's
   file by name, which the driver refuses while anything has it open, so the bank's slices and the source's own
   buffer are closed first (as Roland closes the source pad's) and loaded again in the next steps (chop_set places
   the slices anew: the same pointers and values); again afterwards, as Roland has then loaded the slice's pad from
   the file of its own name. Copy of the source's own pad: the same. guard: no entry is reset by number meanwhile
   (Roland's closes), so the tick never sees the source's entry empty. The slices' speed / group / pan are read back
   first (the tick does that only every 100 ms), so chop_set doesn't undo a change made since. */
CHOP(xop) int chop_xop(int (*fn)(void), int exch) {
    int a = R_GET(60, -1), b = R_GET(61, -1), s, k, r = 1;
    if (chop_kept(b, 1) || (exch && chop_kept(a, 1))) return 1;
    if (!chop_kept(a, 1)) return vari_xop(fn, exch);
    s = chop_at(a);
    chop_tabs(0, chop_tab.s[s].cur, chop_tab.s[s].bank * 12, chop_tab.s[s].n);
    chop_st.cto = chop_tab.s[s].src;
    for (k = 0; k < 2; k++) {
        chop_set(s, 1);
        chop_unload(chop_st.cto);
        if (!k) {
            chop_st.cfrom = (unsigned char)(a + 1); chop_st.guard = 1;
            r = vari_xop(fn, 0);
            chop_st.guard = 0; chop_st.cfrom = 0;
        }
    }
    return r;
}

/* ---- saving (100 ms tick) */
CHOP(sum) static u32 chop_sum(void) {
    const u32 *w = (const u32 *)&chop_tab;
    u32 s = 0;
    int i;
    for (i = 0; i < (int)(sizeof chop_tab / 4); i++) s = ((s << 1) | (s >> 31)) ^ w[i];
    return s;
}
/* The table read from the card (n bytes, its checksum behind it), slot by slot. A file we didn't write (missing,
   short, damaged): no slot. A chopped bank whose source no longer holds the sample it was made with (another
   fingerprint, or the same 1-byte one by chance but a sample its last slice would end past): its pads' own
   speed / group / pan back (the other files hold the slices' values for them), and the card must say so too.
   Every other chopped bank fits the card's pads (its entries were made from that sample, so their points are inside
   it): the sample task is asked to place it. */
/* The slot's last slice ends inside its source's sample data (its end point, at most the data end; byte n * 32 - 20
   of sh is the last slice's word 3). */
CHOP(fits) static int chop_fits(const struct chop *t) {
    return *(const u32 *)((const unsigned char *)t->sh + t->n * 32 - 20) <= *(const u32 *)(PADINFO + t->src * 32 + 4);
}
CHOP(valid) static void chop_valid(int n, u32 sum) {
    int ok = n == (int)sizeof chop_tab + 4 && chop_tab.magic == CHOP_MAGIC && sum == chop_sum(), s;
    for (s = 0; s < CHOP_SLOTS; s++) {
        struct chop *t = &chop_tab.s[s];
        if (!ok || t->on != 1) t->on = 0;           /* (the checksum: a table this code wrote) */
        else if (pad_fp(t->src) != t->fp || !t->fp || !chop_fits(t)) {
            chop_tabs(1, t->real, t->bank * 12, t->n);
            t->on = 0;
            chop_st.dirty = 1;
        } else chop_st.go = 2;
    }
    chop_tab.magic = CHOP_MAGIC;
}
/* Every 100 ms (tick_stub), around the other tables' tick. After Roland (re)loaded PAD_INFO it has every pad on
   its own entry again: read CHOP.BIN and ask the sample task for its banks. Then: pass on what is to do, notice a
   source whose sample changed, and write the file about 1 s after the table last changed (slices edited with
   Roland's START/END/LEVEL, their speed / group / pan).
   Two guards. Until the first page is shown this is the other tables' tick and nothing else: the tick task runs
   from power-on, but the task that starts the UI first runs the card updater (0x0C0F127C), so every bit of chop
   mode, here and in the sample and UI tasks, only ever runs after the unit had its chance to take an update file.
   And CHOP.BIN waits for Roland's own PAD_INFO load (load_stub stores 2), not the first tick's start-up load: read
   against an empty table it would look like a bank whose source is gone.
   The first tick past the first guard clears chop_tab (RAM outside the image: garbage at power-on). */
CHOP(tick) int chop_tick(int ret, int ms) {
    int load, s;
    u32 sum;
    if (vari_need_load == 2) chop_st.need = 1;
    if (!CURPAGE) return mute_tick(ret, ms);
    if (!chop_st.init) {
        u32 *w = (u32 *)&chop_tab;
        for (s = 0; s < (int)(sizeof chop_tab / 4); s++) w[s] = 0;
        chop_st.init = 1;
    }
    load = chop_st.need;
    if (load) {
        chop_st.go = 0; chop_st.ready = 0;
        chop_st.todo[0] = chop_st.todo[1] = chop_st.todo[2] = chop_st.todo[3] = 0;
    }
    ret = mute_tick(ret, ms);
    if (load) {
        int n = file_io(chop_path, 0, &chop_tab, sizeof chop_tab, &sum, 4);
        chop_st.need = 0;
        chop_st.dirty = 0;
        chop_valid(n, sum);
        chop_st.sum = chop_sum();
        return ret;
    }
    for (s = 0; s < CHOP_SLOTS; s++)
        if ((chop_st.ready >> s & 1) && !chop_st.go) {
            struct chop *t = &chop_tab.s[s];
            chop_tabs(0, t->cur, t->bank * 12, t->n);
            if (pad_fp(t->src) != t->fp) { chop_st.r_src = t->src; chop_st.r_mode = 0; chop_st.go = 1; }
        }
    if (chop_st.posted && ++chop_st.posted > 30) chop_st.posted = 0;      /* 3 s: lost, post again */
    if ((chop_st.go | chop_st.todo[0] | chop_st.todo[1] | chop_st.todo[2] | chop_st.todo[3]) && !chop_st.posted) {
        chop_st.posted = 1;
        R_POSTMARK(0, CHOP_ARG);
    }
    /* A bank just chopped: CHOP.BIN goes to the card before the other files, which then hold the slices' speed /
       group / pan in place of the pads' own (kept in CHOP.BIN). Turned off: after them. */
    sum = chop_sum();
    if (sum != chop_st.sum) { chop_st.sum = sum; chop_st.dirty = chop_st.early ? 250 : 1; }
    if (due(&chop_st.dirty, ms)) { chop_st.early = 0; file_io(chop_path, 1, &chop_tab, sizeof chop_tab, &chop_st.sum, 4); }
    return ret;
}
#endif
