/* SP-404SX/A EXTRAfirmware: chromatic mode (one translation unit: included by extra.c) */
/* ------------------------------------------------------------------ chromatic mode */
#ifndef R_PLAYNS
extern int playns_stub(int kind, int pad, int vel);                    /* play_pad without its stop (stubs.S)      */
#define R_PLAYNS  playns_stub
#endif

/* Bank of a pad 0..119 (no division: not on the allow-list). */
NOINLINE static int chr_bankof(int pad) {
    int b = 0;
    while (pad >= 12) { pad -= 12; b++; }
    return b;
}
/* Bank whose chromatic keys include this pad, while keys are usable, else -1. Usable: on the pages chr_page allows,
   and on the pattern record page (what is recorded is what is heard). */
NOINLINE static int chr_keyof(int pad) {
    const u32 *pg = CURPAGE;
    int b;
    if (pad < 0 || pad >= 120 || !(chr_ok() || (pg && pg[0] == VT_PTNREC))) return -1;
    b = chr_bankof(pad);
    return chr_tab.b[b].src ? b : -1;
}
/* chr_keyof of pad n (0..11) of the bank shown. */
NOINLINE static int chr_bankkey(int n) { return chr_keyof(12 * R_GET(P_BANK, -1) + n); }
/* Bank this pad is the chromatic source of, else -1. */
NOINLINE static int chr_srcbank(int pad) {
    int b;
    if (pad < 0 || pad >= 120) return -1;
    b = chr_bankof(pad);
    return chr_tab.b[b].src == pad + 1 ? b : -1;
}
/* Channels taken: the SP-404SX's own two and the other chromatic banks'. */
NOINLINE static int chr_used(int ch, int self) {
    int b, own = R_GET(P_MIDICH, -1);
    if (own >= 0 && (ch == own || ch == own + 1)) return 1;
    for (b = 0; b < 10; b++)
        if (b != self && chr_tab.b[b].src && chr_tab.b[b].ch == ch) return 1;
    return 0;
}
/* The n-th free channel (n >= 0, -1 if none), or for n < 0 the number of free channels. */
NOINLINE static int chr_free(int self, int n) {
    int ch, k = 0;
    for (ch = 0; ch < 16; ch++)
        if (!chr_used(ch, self)) { if (k == n) return ch; k++; }
    return n < 0 ? k : -1;
}

/* ---- the chromatic menu: mode 9 of the TIME/BPM page. SHIFT + TIME/BPM opens it for the current pad (the last
   pad played) and turns that pad's bank chromatic with it as the source (lowest free MIDI channel, mono, octave
   0) unless it already is. CTRL 1: free MIDI channels, CTRL 2: OFF / MON / POL, CTRL 3: octave -2..+2.
   The TIME/BPM button blinks (LED patch) and leaves the menu (Roland leaves the page in modes other than 5..7). */
NOINLINE static void chr_open(struct page *p) {
    int pad = R_GET(P_CURPAD, -1), b, ch;
    chr_st.want = 0;
    if (pad < 0 || pad >= 120) return;
    b = chr_bankof(pad);
    if (chr_tab.b[b].src != pad + 1) {
        ch = chr_free(b, 0);
        if (ch < 0) return;
        chr_tab.b[b].src = (unsigned char)(pad + 1);
        chr_tab.b[b].ch = (unsigned char)ch;
        chr_tab.b[b].mode = 2;                  /* octave 0, mono */
        chr_tab.b[b].fp = pad_fp(pad);
        chr_st.cur[b] = 0;
        chr_st.dirty = 1;
    }
    chr_st.mb = (unsigned char)b;
    chr_st.mpad = (unsigned char)pad;
    chr_st.mk = 0;
    chr_st.menu = 1;
    p->mode = MODE_CHR;
}
/* The pad lights of a chromatic bank: the key of each note sounding, at the octave shown, not the source's pad (a
   note outside the 12 keys: no pad). chr_ledwant: bank b's keys to light (bit k: pad 12 b + k): of each voice of its
   source playing (Roland's slots), the key of its note (POL: the voice's tag; MON: the bank's note). Two ways Roland
   lights pads, both covered: the pages redraw them from the pads that have voices (chr_ledmask), and play_pad / the
   voice stop switch one pad (chr_padled; chr_ledsync switches the keys that changed). */
NOINLINE static unsigned chr_ledwant(int b) {
    const struct cbank *c = &chr_tab.b[b];
    const unsigned char *s = SLOTS, *e = s + 32 * MAXV;
    unsigned want = 0;
    int k, p;
    if (KEYS(b))
        for (; s < e; s += 32) {
            if (s[15] != 3 || *(const s16 *)(s + 12) != c->src - 1) continue;
            p = chr_st.cur[b];
            if (c->mode & 8) p = chr_pv[s[23] & 15].pad == c->src ? chr_pv[s[23] & 15].pitch : 0;
            k = (p ? p - S0 : 0) - 12 * ((c->mode & 7) - 2);
            if ((unsigned)k < 12) want |= 1u << k;
        }
    return want;
}
/* The pads with a voice playing in the bank shown, as the pages ask it to draw the pad lights (their own literal to
   Roland's 0x0C085220: ledmask_stub): for a chromatic bank the notes' keys in place of the source's pad. */
typedef unsigned (*maskfn)(void);
NOINLINE unsigned chr_ledmask(maskfn orig) {
    unsigned m = orig();
    int b = R_GET(P_BANK, -1);
    if ((unsigned)b < 10 && KEYS(b)) m = (m & ~(1u << (chr_tab.b[b].src - 1 - 12 * b))) | chr_ledwant(b);
    return m;
}
NOINLINE static void chr_ledsync(int b) {
    unsigned want = chr_ledwant(b), ch = want ^ chr_lit[b];
    int k;
    chr_lit[b] = (unsigned short)want;
    for (k = 0; ch; k++, ch >>= 1)
        if (ch & 1) R_PADLED(12 * b + k, (int)(want >> k & 1));
}
/* POL's stop of one voice of bank b's source (chr_vstop), then the lights: with the pad's last voice chr_vstop turns
   the source's own pad dark itself, so that pad is then taken as dark. */
NOINLINE static void chr_vstopk(int b, int src, int v, int how) {
    chr_vstop(src, v, how);
    if (!R_PLAYING(src)) chr_lit[b] &= (unsigned short)~(1u << (src - 12 * b));
    chr_ledsync(b);
}
/* Every 100 ms (st_tick): a voice Roland ended without a pad light call (stolen for another note) leaves its key
   lit; any bank with keys on or lit is brought in line. */
NOINLINE static void chr_ledtick(void) {
    int b;
    for (b = 0; b < 10; b++)
        if (chr_lit[b] || KEYS(b)) chr_ledsync(b);
}
/* Roland's two calls of its pad light (padled_stub): on at a voice's start (play_pad), off when a pad's voices were
   stopped. For a chromatic source they light the keys instead. Off still goes to Roland for the source's pad (it also
   ends MARK's pad); if that pad is a lit key, the sync lights it again. */
typedef void (*ledfn)(int pad, int on);
NOINLINE void chr_padled(int pad, int on, ledfn orig) {
    int b = chr_srcbank(pad);
    if (b < 0) { orig(pad, on); return; }
    if (!on || !KEYS(b)) {
        orig(pad, on);
        if (!on) chr_lit[b] &= (unsigned short)~(1u << (pad - 12 * b));
    }
    chr_ledsync(b);
}
/* Bank off (CTRL 1 fully left, CANCEL): release the note sounding first; HOLD may have latched it on a key, whose
   release no longer reaches the source once the bank is off. */
NOINLINE static void chr_off(struct cbank *c) {
    int s = c->src;
    c->src = 0;
    if (s) R_RELPAD(s - 1);
}
NOINLINE static void chr_knob(int id, int v) {
    struct cbank *c = &chr_tab.b[chr_st.mb];
    u32 old = *(u32 *)c;
    if (v < 0) v = 0;
    int n, b = chr_st.mb;
    if (id == 0) {                                  /* the bank's channel, among the free ones; on / off stays */
        if ((n = chr_free(b, -1)) != 0) c->ch = (unsigned char)chr_free(b, (v * n) >> 7);
    } else if (id == 1) {                           /* OFF in the left third (as chop mode's CTRL 2), MON, POL */
        n = (c->mode & 7) | (v >= 85 && chop_find(b) < 0 ? 8 : 0);   /* POL: bit 3; a chopped bank: MON */
        if (c->src && ((v < 43 ? 0 : n) ^ c->mode) & 8) chr_stop(c->src - 1);   /* MON <-> POL, POL off */
        c->mode = (unsigned char)n;
        if (v < 43) chr_off(c);
        else if (!c->src && (n = chr_used(c->ch, b) ? chr_free(b, 0) : c->ch) >= 0) {
            c->ch = (unsigned char)n;               /* on again: CTRL 1's channel, or the first free one if taken */
            c->src = (unsigned char)(chr_st.mpad + 1);
            c->fp = pad_fp(chr_st.mpad);
        }
    } else c->mode = (unsigned char)((c->mode & 8) | ((v * 5) >> 7));                   /* 5 zones: -2..+2 */
    chr_st.mk = (unsigned char)id;
    if (*(u32 *)c != old) { chr_st.dirty = 1; chr_ledsync(b); }   /* (the octave, on / off: the keys lit follow) */
}
static char *show_num(int c, int n);
NOINLINE static void chr_show(void) {
    const struct cbank *c = &chr_tab.b[chr_st.mb];
    const char *s;
    char *t;
    int n;
    if (chr_st.mk == 1) s = !c->src ? STR_OFF : c->mode & 8 ? chr_pol_s : chr_mon_s;
    else if (chr_st.mk == 2) {                      /* o-2 .. o 2 */
        n = (c->mode & 7) - 2;
        s = t = show_num('o', n < 0 ? -n : n);
        if (n < 0) t[1] = '-';
    } else s = show_num('C', c->ch + 1);            /* C 1 .. C16, on or off */
    R_SHOWS(s, 1);
}
/* Display hook of the TIME/BPM page: open the menu if SHIFT + TIME/BPM asked for it, then draw it. A mode 9 left
   over from an earlier visit (menu closed) falls back to the CTRL 1 view. */
NOINLINE static int chr_menu(struct page *p) {
    if (chr_st.want) { if (chr_st.want == 2) pan_open(p); else chr_open(p); }
    if (p->mode == MODE_PAN) {                      /* the pan menu; a mode 10 left over: START/END/LEVEL view */
        if (chr_st.menu != 2) { p->mode = 1; return 0; }
        pan_show();
        return 1;
    }
    if (p->mode != MODE_CHR) return 0;
    if (chr_st.menu != 1) { p->mode = 7; return 0; }
    chr_show();
    return 1;
}
/* Hold SHIFT + TIME/BPM (the menu opens), then press CANCEL: the bank turns off as with CTRL 1 fully left, and the
   menu closes for the main screen, as TIME/BPM does (issue #2). Any other CANCEL goes to Roland. */
NOINLINE static int chr_cancel(struct event *e) {
    if (!e->val || !R_HELD(BTN_SHIFT) || !R_HELD(BTN_BPM)) return 0;
    chr_knob(1, 0);                                 /* CTRL 2 fully left: OFF */
    chr_st.menu = 0;
    R_SETPAGE(0, 1);
    return 1;
}
/* Events in the menu: knobs set the bank; TIME/BPM leaves for the main screen (SHIFT + TIME/BPM is caught by
   vari_ev first and turns the bank on again; it only gets here in FWD mode, where it leaves too). Pads: while the
   bank is chromatic they only play (the page stays); with CTRL 1 at OFF they go to Roland, which leaves the page
   for another pad, as on the TIME/BPM page itself. */
NOINLINE static int chr_menu_ev(struct event *e) {
    if (e->type == 1 && e->id <= 2) { chr_knob(e->id, e->val); chr_show(); return 1; }
    if (e->type != 0) return 0;
    if (e->id >= 1 && e->id <= 12) return chr_tab.b[chr_st.mb].src != 0;
    if (e->id == BTN_BPM && e->val) { chr_st.menu = 0; R_SETPAGE(0, 1); return 1; }
    return 0;
}
/* TIME/BPM page outside the menu (TIME/BPM and START/END/LEVEL views): a pad of a chromatic bank is a key, so
   pressing it keeps the page (Roland would leave it for another pad). */
NOINLINE static int chr_padkey(struct event *e) {
    int n = e->id - 1;
    return e->type == 0 && e->val && (unsigned)n < 12 && chr_bankkey(n) >= 0;
}
/* HOLD (replaces Roland's pointers to R_GET in its hold check 0x0C0F1D50 and its release-all 0x0C0F1E94, which ask
   whether a pad has GATE on): a key of a chromatic bank answers with its source's setting, so HOLD latches every key
   and release-all keeps it. */
typedef int (*getfn)(int id, int pad);
NOINLINE int chr_holdget(int id, int pad, getfn orig) {
    int b = chr_keyof(pad);
    if (b >= 0) pad = chr_tab.b[b].src - 1;
    return orig(id, pad);
}
/* Patterns (DEV_NOTES "Chromatic notes in patterns"). A pattern's note is a note number and a channel: channel 0 / 1
   with notes 47..106 are the pads; anything else is no pad to Roland, which drops it wherever it reads a note as a pad.
   A chromatic note is stored as (60 + its semitones from the source's own pitch, channel 2 + bank).
   chr_ptnrec (ptnrec_stub: the recorder's input, with its own copy of the event: [1] note, [2] channel with bit 6
   (panel) / 7 (MIDI), [4] 255 at a note off): a key of a chromatic bank becomes its note; a MIDI note on a chromatic
   bank's channel (stored less the SP's) keeps its number; a MIDI note on any other foreign channel is not recorded (as
   stock: but its channel value could be a bank's). A chop slice's pad keeps its note and gets channel 12 / 13 (its
   0 / 1 + 12): played only while that pad is a slice (chr_note), as a chromatic note only while its bank is on. */
typedef int (*recfn)(unsigned char *ev);
NOINLINE int chr_ptnrec(unsigned char *ev, recfn orig) {
    int ch = ev[2] & 63, note = ev[1], b = -1, pad;
    if (note < 128) {
        if (ch < 2) {
            pad = note - 47 + 60 * ch;
            if ((unsigned)(note - 47) < 60 && (b = chr_keyof(pad)) >= 0)
                note = pad - 12 * b + 12 * ((chr_tab.b[b].mode & 7) - 2) + 60;
            else if (chop_slot(pad) >= 0) ev[2] += 12;
        } else {
            for (ch += R_GET(P_MIDICH, -1), b = 9; b >= 0; b--)
                if (chr_tab.b[b].src && chr_tab.b[b].ch == ch) break;
            if (b < 0) return 0;
        }
        if (b >= 0) { ev[1] = (unsigned char)note; ev[2] = (unsigned char)((ev[2] & 0xC0) | (2 + b)); }
    }
    return orig(ev);
}
/* The recorder's filter maps a note to its pad first (its own literal to Roland's map, ptnmap_stub; no pad: not
   recorded): a chromatic note counts as its bank's source, a slice's note as its pad. */
typedef int (*mapfn)(int ch, int note);
NOINLINE int chr_ptnmap(int ch, int note, mapfn orig) {
    int r = orig(ch, note);
    if (r < 0 && (unsigned)(ch - 2) < 10 && chr_tab.b[ch - 2].src) r = chr_tab.b[ch - 2].src - 1;
    if ((unsigned)(ch - 12) < 2) r = orig(ch - 12, note);
    return r;
}
/* Erasing (DEL + a held pad while recording): the record page turns the pad into the channel and note to erase
   through its own literal to Roland's 0x0C0F1658 (ptnera_stub). It is Roland's note of the pad, then what the recorder's
   input would make of it (chr_ptnrec, with nothing behind it): a key or slice asks for the note it would record. The
   sequencer keeps one channel for all pads held, so a key's plain pad notes (an old pattern's) can't go with it: HOLD, or
   the mode off, erases those. A step's pitch (byte 3) is no part of the match: such a hit goes with its pad. UI task. */
NOINLINE static int chr_nop(unsigned char *ev) { return 0; }
NOINLINE void chr_ptnera(int bank, int idx, unsigned char *ch, unsigned char *note) {
    unsigned char ev[4], *p = ev;
    R_PADNOTE(bank, idx, ev + 2, ev + 1);
    chr_ptnrec(p, chr_nop);
    __asm__("" : "+r"(p));                          /* (for size: its address again, not kept over the calls) */
    *ch = p[2];
    *note = p[1];
}
/* The pattern record page (UI task; its fields: [10] the view, [11] the state, 0 before a pattern's pad is chosen and
   once left). SHIFT + TIME/BPM shows the octave of the bank shown, if it is chromatic (TIME/BPM blinks), and CTRL 3 sets
   it, as in the chromatic menu; the page works on underneath, in its normal view. TIME/BPM or a bank that isn't
   chromatic closes it. (404Next: upstream's code cut into smaller functions, for the pieces of room left here.)
   chr_octshow: draws it while it is open.
   Not in diagnostics builds: no room beside the recorder. */
typedef int (*evfn)(void *page, struct event *e);
#if !DIAG
#define REC_OCT 3                 /* chr_st.menu */
#define JUMPS __attribute__((optimize("optimize-sibling-calls")))     /* (for size: Roland's method by a jump) */
NOINLINE static void chr_octshow(int *page) {
    unsigned char *m = &chr_st.mb;                  /* (for size: one address for the three: mb, mk, menu) */
    int b = chr_bankkey(0);
    __asm__("" : "+r"(m));
#define ST(f) m[__builtin_offsetof(struct chr, f) - __builtin_offsetof(struct chr, mb)]
    if (b < 0 || ST(menu) != REC_OCT || !page[11]) { ST(menu) = 0; return; }
    ST(mb) = (unsigned char)b;
    ST(mk) = 2;
#undef ST
    chr_show();
    page[10] = 0;
    R_LED(LED_BPM, 2);
}
/* CTRL 3 while it is open, for bank b. While a key is held or latched the octave stays: its release has to give the note
   its press gave, in the recording and in the list of notes to erase. */
NOINLINE static void chr_octknob(int b, struct event *e) {
    int k;
    for (k = 12; k; k--) if (R_HELD(k) | HOLDST[12 * b + k - 1]) return;
    chr_knob(2, e->val);
}
/* An event of the page: ours (1), or Roland's method's. Ours only with a chromatic bank shown.
   - DEL with pads held to erase: Roland's sequencer goes on counting them as held. In a chromatic bank, whose octave may
     change before they are pressed again, they are let go first, as at a change of bank (none held: nothing). */
NOINLINE static int chr_octev(int *page, struct event *e, evfn orig) {
    int b = chr_bankkey(0), k;
    if (b >= 0 && page[11]) {
        if (e->type == 1) {
            if (e->id == 2 && chr_st.menu == REC_OCT) { chr_octknob(b, e); return 1; }
        } else if (e->val) {
            if (e->id == BTN_BPM) {
                k = R_HELD(BTN_SHIFT);
                if (k) k = REC_OCT;
                if (k | chr_st.menu) { chr_st.menu = (unsigned char)k; return 1; }
            } else if (e->id == BTN_DEL) R_ERAREL(page, b);
        }
    }
    return orig(page, e);
}
/* The page's events (rec_stub) and its refresh every 100 ms (recref_stub), then what is open drawn over it. A changed
   setting is saved about 1 s after the page is left, not while recording: the refresh holds the timer back. */
NOINLINE int chr_rec(int *page, struct event *e, evfn orig) {
    int r = chr_octev(page, e, orig);
    chr_octshow(page);
    return r;
}
typedef int (*reffn)(void *page);
NOINLINE int chr_recref(int *page, reffn orig) {
    int r;
    if (chr_st.dirty) chr_st.dirty = 1;
    r = orig(page);
    chr_octshow(page);
    return r;
}
/* The page's messages (recmsg_stub): 5, sent at each step of the sequencer, only draws the page (the step's number), so
   it is left out while the octave is shown; the refresh keeps the page's lights. */
typedef int (*recmsgfn)(void *page, int msg);
NOINLINE JUMPS int chr_rec_msg(int *page, int msg, recmsgfn orig) {
    return msg == 5 && chr_st.menu == REC_OCT ? 0 : orig(page, msg);
}
#endif
/* The stop of the pads of one kind (sample task command 8; a pattern's stop posts it with kind 2): Roland's
   0x0C083F3C, through its only literal 0x0C088D70 (kstop_stub), stops each such slot's whole pad. A POL source's
   notes are voices of their own, so of a POL source only the voices of that kind stop first (with their key
   lights); its keys' and MIDI notes play on, as a pad played by hand does on stock. Then Roland's for the rest. */
typedef void (*kstopfn)(int kind);
NOINLINE void chr_kstop(int kind, kstopfn orig) {
    unsigned char *s = SLOTS, *e = s + 32 * MAXV;
    int pad, b;
    for (; s < e; s += 32) {
        pad = *(s16 *)(s + 12);
        if (s[15] == 3 && s[16] == kind && (b = chr_srcbank(pad)) >= 0 && POL(b)) chr_vstopk(b, pad, s[23], 1);
    }
    orig(kind);
}
/* Play page event hook (after the mute group menu's, mute_page_event): SHIFT + TIME/BPM / SHIFT + START/END/LEVEL ask
   the TIME/BPM page that Roland is about to open for the chromatic (1) / pan (2) menu; any other press: neither. A
   bank button (25..30, Roland's button -> LED table) asks for the new bank's C.ON / X.ON on the next refresh. */
NOINLINE int chr_page_event(void *page, struct event *e, evfn orig) {
    if (e->type == 0 && e->val) {
        chr_st.want = !R_HELD(BTN_SHIFT) || FWDMODE ? 0 : e->id == BTN_BPM ? 1 : e->id == BTN_SEL ? 2 : 0;
        if ((unsigned)(e->id - 25) < 6) chr_st.show = 1;
    }
    return orig(page, e);
}
/* Play page enter and refresh hooks (UI task): C.ON when the bank shown is chromatic, drawn on the first refresh
   after entering the page and after each chromatic note; Roland's own texts still appear in between. X.ON the same
   way when the bank is chopped and not chromatic (chop.c; chop_shut asks for it after each pad of the bank). */
typedef int (*pgfn)(void *page);
NOINLINE int chr_page_enter(void *page, pgfn orig) {
    int r;
    if (chr_st.rsp) {                               /* resampling with patterns ends (resmp.c): pattern mode off as
                                                       resampling left it; the play page's enter sets its own. 404Next:
                                                       the pattern plays on (ADR 0008), where upstream stops it here */
        DIAG_TRACE(8, 0);
        R_PTNMODE(0);
    }
    r = orig(page);
    chr_st.rsp = 0;
    chr_st.show = 1;
    chr_st.menu = 0;
    mute_st.open = 0;
    mute_st.eat = 0;                                /* a MARK / REC release owed to the mute menu went elsewhere */
    return r;
}
NOINLINE int chr_page_refresh(void *page, pgfn orig) {
    int r = orig(page), b;
    if (chr_st.show) {
        b = R_GET(P_BANK, -1);
        if (b >= 0 && b < 10) {
            const char *m = chr_tab.b[b].src ? chr_on_s : chop_at(b * 12) >= 0 ? chop_on_s : 0;
            if (m) R_MSG(m);
        }
    }
    chr_st.show = 0;
    return r;
}

/* ---- playing. A key press (panel, or MIDI on the SP-404SX's own channels) requests the bank's source instead,
   before Roland's check that the pressed pad has a sample, so empty keys work. */
/* Key pad `pad` of chromatic bank b pressed: remember it, set the pitch to start, return the source pad. */
NOINLINE static int chr_keydown(int b, int pad) {
    chr_st.key[b] = (unsigned char)(pad + 1);
    chr_st.mkey[b] = 0;
    chr_st.pend = chr_lastp[b] = (unsigned char)(pad - 12 * b + 12 * ((chr_tab.b[b].mode & 7) - 2) + S0);
    chr_st.show = 1;
    return chr_tab.b[b].src - 1;
}
int chop_shut(int pad);                             /* chop.c: a pad of a chopped bank above its slices */
NOINLINE int chr_request(void *q, int kind, int pad, int vel) {
    int b = -1, r;
    if (kind == K_PANEL || kind == K_MIDI) {
        b = chr_keyof(pad);
        if (b < 0 && chop_shut(pad)) return 0;      /* chop mode: only the slices play, as only a chromatic bank's keys */
    }
    if (b >= 0) {
        /* SUB PAD: Roland plays its last pad again, which for a chromatic key is the source: the pitch last played from
           the bank's pads instead, as SUB PAD's own note (MON: the key's, so its release releases it) */
        if (chr_st.sub && chr_tab.b[b].src == pad + 1 && chr_lastp[b]) {
            chr_st.pend = chr_lastp[b];
            chr_st.key[b] = POL(b) ? KEY_SUB : (unsigned char)(pad + 1);
            chr_st.mkey[b] = 0;
            chr_st.show = 1;
        } else {
            /* a pad let go before its note's turn came (the sample task is behind): nothing to play. With GATE on, where
               HOLDST follows the panel at once; not SUB PAD's note. (Step entry's pads: st_request) */
            if (kind == K_PANEL && !HOLDST[pad] && !chr_st.sub && PAD_E(chr_tab.b[b].src - 1)[19]) return 0;
            pad = chr_keydown(b, pad);
        }
    }
    r = R_PLAYREQ(q, kind, pad, vel);
    chr_st.pend = 0;
    return r;
}
/* MIDI note handler hook: notes on a chromatic bank's channel play its source, note 60 = own pitch, silent above
   B6; note off releases it if that note is the one sounding. Everything else goes to Roland. Like Roland's handler,
   every event first lets an armed sampler start (a note starts the resample at RDY). */
typedef int (*notefn)(unsigned char *ev);
/* A pattern's note that is no chromatic one: a pad's, or a chop slice's (channel 12 / 13), which plays while its pad is a
   slice. With its step's pitch: byte 3 of its record, in byte 4 of the event (build.py, STEP_EV; 255 there on stock,
   and at a note off). 104..128: -12..+12 semitones, 230..241: -24..-13, 242..253: +13..+24; anything else (0: a plain
   hit; step entry's probabilities, steps.h): none. */
NOINLINE static int chr_ptnpad(unsigned char *ev, notefn orig) {
    int c = ev[2] - 12, x = ev[4];
    if ((unsigned)c < 2) {
        if (chop_slot(ev[0] - 47 + 60 * c) < 0) return 0;
        ev[2] = (unsigned char)c;
    }
    x -= x < 230 ? 116 : x < 242 ? 254 : 229;
    if ((unsigned)(ev[4] - 104) <= 24 || (unsigned)(ev[4] - 230) < 24) chr_step = (unsigned char)(STEP + S0 + x);
    x = orig(ev);
    chr_step = 0;
    return x;
}
NOINLINE int chr_note(unsigned char *ev, notefn orig) {
    int b, note = ev[0], kind = ev[1], vel = ev[3], src, v, k, ch = ev[2];
    if (kind == K_PANEL && note == BTN_SUBNOTE) {   /* SUB PAD (and its release): Roland's; chr_request / chr_release
                                                       know it is SUB PAD */
        chr_st.sub = 1; k = orig(ev); chr_st.sub = 0;
        return k;
    }
    if (note > 127) return orig(ev);
    if (kind == K_PTN) {                            /* a pattern's chromatic note (chr_ptnrec): channel 2 + bank; its
                                                       pad notes are Roland's (chr_ptnpad) */
        b = ch - 2;
        if ((unsigned)b >= 10 || !chr_tab.b[b].src) return chr_ptnpad(ev, orig);
        if (vel != 0 && vel != 255 && !R_KINDOK(K_PTN)) return 0;   /* as Roland's handler asks before a note on */
    } else {
        if (kind != K_MIDI) return orig(ev);
        /* MIDI EXT SOURCE while resampling: Roland's MIDI path has switched the input itself; its note handler would
           only kick an armed sampler (the recording must not start from EXT SOURCE: v2.40 test build G) */
        if (note == EXT_NOTE && ch == R_GET(P_MIDICH, -1) && (chr_page() == 2 || chr_st.rsp)) return 0;
        for (b = 0; b < 10; b++)
            if (chr_tab.b[b].src && chr_tab.b[b].ch == ch) break;
        if (b == 10) return orig(ev);
    }
    R_SMPKICK();
    src = chr_tab.b[b].src - 1;
    v = POL(b) ? chr_vfind(src, note - 60 + S0, 0) : -1;   /* POL: the note sounding at this pitch */
    k = v >= 0 ? chr_pv[v].key : 0;
    if (vel == 0 || vel == 255) {
        if (POL(b)) {                               /* its own note, if MIDI still owns it; GATE on, as a release */
            if (k == KEY_MIDI && PAD_E(src)[19]) chr_vstopk(b, src, v, 1);
        } else if (chr_st.mkey[b] == note + 1) { chr_st.mkey[b] = 0; R_RELPAD(src); }
        return 0;
    }
    if (note - 60 > S_MAX) return 0;
    if (k && k < KEY_MIDI && HOLDST[k - 1] == 3) HOLDST[k - 1] = 0;   /* it takes a latched key's note: the latch goes */
    chr_st.mkey[b] = (unsigned char)(note + 1);
    chr_st.key[b] = KEY_MIDI;
    chr_st.pend = (unsigned char)(note - 60 + S0);
    chr_st.show = 1;
    R_PLAYREQ(REQOBJ, kind, src, vel);              /* its own kind: a pattern's (2) stops with the pattern */
    chr_st.pend = 0;
    return 0;
}
/* MIDI note gates. Roland drops every MIDI note while sampling / resampling, both where they arrive (the MIDI
   receiver's pointer to 0x0C08FD70, with the event) and again in the note handlers (their pointer to it, MIDI
   events only). While resampling with the destination chosen (RDY / REC) MIDI notes get through like pad presses:
   they play, and the first one starts the recording. Everywhere else Roland's answer stands. */
typedef int (*gatefn)(void);
NOINLINE int chr_gate(const unsigned char *ev, gatefn orig) {
    if (ev[1] == K_MIDI && chr_page() == 2) return 1;
    return orig();
}
NOINLINE int chr_gate2(gatefn orig) {
    return chr_page() == 2 ? 1 : orig();
}
/* Every pad start (replaces the pointer to Roland's 0x0C084974). The voice's first audio blocks are made inside
   Roland's start, so the source's pitch is set before it: the pending note, or its own pitch for any other start
   (pattern playback, other pages); Roland restarting it (MARK) keeps the current note.
   Roland stops a playing pad when it is pressed again, and for a loop pad (gate off) that press only stops it;
   another note must play, so the source is stopped here first with Roland's own stop sequence. */
NOINLINE static void chr_stop(int pad) {
    R_STOPPAD(pad, 0);
    R_VFREE(7);
    R_VFREE2();
}
/* HOLD release-all 0x0C0F1E94 (replaces its pointer to R_PMASK): it lets go of every latched (or held) pad that has
   no voice playing. A key never has a voice of its own (the source plays it, and is all that plays in a chromatic
   bank), so while the bank plays, its pads all count as playing; the only key still latched is the one sounding
   (chr_holdclr). */
/* HOLD release-all 0x0C0F1E94 (replaces its pointer to R_PMASK): it lets go of every latched (or held) pad that has
   no voice playing. MON: a key never has a voice of its own (the source plays it, and is all that plays in a
   chromatic bank), so while the bank plays, its pads all count as playing; the only key still latched is the one
   sounding (chr_holdclr). POL: a key counts while a note it started sounds. */
NOINLINE unsigned chr_playmask(int b) {
    unsigned m = R_PMASK(b);
    int src = chr_tab.b[b].src - 1, k;
    if (m && src >= 0) {
        m = 0xFFF;
        if (POL(b)) for (m = 0, k = 0; k < 12; k++) if (chr_vfind(src, 0, 12 * b + k + 1) >= 0) m |= 1u << k;
    }
    return m;
}
/* HOLD keeps a state per pressed pad, but a chromatic bank has one voice: when a key or MIDI note takes it, keys of
   the bank latched earlier no longer sound, so their latch goes (else their next press would only be taken as their
   release). Keys held down (states 1, 2) keep theirs. */
NOINLINE static void chr_holdclr(int b) {
    volatile int *h = HOLDST + 12 * b, *e = h + 12;
    do if (*h == 3) *h = 0; while (++h < e);
}
/* Roland restarts a POL bank's source under its notes, which it has stopped by now: one voice in place of them all, which
   must end with a key still down (HOLDST: not 0 while a pad with GATE is held or latched). That key: the newest note's, else
   another one down, whose pitch cur is then, else the newest note's if it isn't a pad's (MIDI). 0: none, or a MON bank. */
NOINLINE static int chr_owner(int b) {
    const volatile int *held = HOLDST - 1;          /* by key pad + 1 */
    int k = chr_st.key[b], n;
    if (!POL(b)) return 0;
    if (k && k < KEY_MIDI && held[k]) return k;
    for (n = 11; n >= 0; n--)
        if (held[12 * b + 1 + n]) {
            chr_st.cur[b] = (unsigned char)(n + 12 * ((chr_tab.b[b].mode & 7) - 2) + S0);
            return 12 * b + 1 + n;
        }
    return k < KEY_MIDI ? 0 : k;
}
/* A key or a MIDI note of a POL bank gets a voice of its own, the bank's other notes keep playing:
   Roland's play_pad without its stop of the pad's voices (playns_stub). The note already sounding (same pitch)
   restarts, or on a loop source (GATE off, LOOP on) only stops, as a pad pressed twice. Every start of a source leaves
   the tag for its voice (chr_vstart): the note's pitch (cur: in a POL bank the newest note), the key. So does every
   other pad's: its step's pitch, or none (always: a start Roland refuses must not leave its pitch to the pad's next). */
NOINLINE int chr_play(int kind, int pad, int vel) {
    int b, p, v, pol = 0, key = 0;
    if (!chr_st.ram) return 0;                      /* before the first tick past the UI guard: no voice starts */
    b = chr_srcbank(pad);
    if (b >= 0) {
        if ((p = chr_st.pend) != 0) {
            if (POL(b)) {                           /* a key or a MIDI note of a POL bank */
                pol = 1; key = chr_st.key[b];
                if ((v = chr_vfind(pad, p, 0)) >= 0) {
                    DIAG_N(DC_POL_RESTART);
                    chr_vstopk(b, pad, v, 0);
                    if (!PAD_E(pad)[19] && PAD_E(pad)[18] == 1) return 1;
                }
            } else {
                chr_holdclr(b);
                if (p != chr_st.cur[b] && R_PLAYING(pad)) chr_stop(pad);
            }
            chr_st.cur[b] = (unsigned char)p;
        } else if (kind != K_PANEL || !chr_ok()) chr_st.cur[b] = chr_step & (STEP - 1);   /* pattern, other pages: its
                                                                                   own pitch, or its step's */
        else key = chr_owner(b);
        /* (a panel-kind start with no key on a chromatic page: Roland restarting the source itself (e.g. MARK
           replays it from the new mark), so it keeps the note it is playing (POL: the newest one, chr_owner)) */
    }
    chr_st.tpitch = b >= 0 ? chr_st.cur[b] : chr_step & (STEP - 1);   /* (an ordinary pad's: read if it becomes a source) */
    chr_st.tpad = (unsigned char)(pad + 1); chr_st.tkey = (unsigned char)key;
    chr_tvel = (unsigned char)(pol ? (vel > 127 ? 127 : vel) : chr_step);   /* a POL note's own velocity (pol_fill) */
    mute_choke(pad);
    if (!pol) return step_go(kind, pad, vel);
    chr_st.polst = 1;
    v = R_PLAYNS(kind, pad, 127);                   /* Roland's one velocity per pad stays 127: its mixer scales every
                                                       voice of the source by it; each note's own is applied in pol_fill */
    chr_st.polst = 0;
    return v;
}
/* play_pad's sampler check (smpmode_stub on its literal 0x0C084A44: Roland's getter 0x0C08F4F4 of the sampler mode
   word 0x0CC1CB6C): while the sampler runs, play_pad refuses a pad that has a voice playing (0x0C08464C). A POL note
   is one more voice of its source by design, so while chr_play starts one (chr_st.polst) the answer is "not
   sampling". The literal's other load (0x0C08492C, after the start) only reads. */
typedef int (*smpgetfn)(void *obj);
NOINLINE int chr_smpmode(void *obj, smpgetfn orig) {
    return chr_st.polst ? 0 : orig(obj);
}
/* Every pad release (replaces the pointer to Roland's 0x0C084B48). Releasing the key that sounds releases the
   source (Roland's gate handling); releasing any other key of a chromatic bank does nothing. The key's note is looked
   for whatever the page: it may have changed since the press (PATTERN SELECT with a key held, or a release the sample
   task comes to late), and a note whose release goes to the pad instead never ends. */
NOINLINE void chr_release(int pad) {
    int on = chr_keyof(pad), b = 0, src = -1, v;
    if ((unsigned)pad < 120) { b = chr_bankof(pad); src = chr_tab.b[b].src - 1; }
    if (src >= 0) {
        if (POL(b)) {                               /* the key's own note, as Roland's release: only with GATE on */
            if ((v = chr_vfind(src, 0, chr_st.sub ? KEY_SUB : pad + 1)) >= 0) {
                if (PAD_E(src)[19]) chr_vstopk(b, src, v, 1);
                return;
            }
        } else if (chr_st.key[b] == pad + 1) { chr_st.key[b] = 0; on = -1; pad = src; }   /* MON: once */
    }
    if (on < 0) R_RELPAD(pad);
}
/* Audio: speed of a pad's voice v = the pad's speed x 2^(semitones/12) (octaves as exact shifts), at most just under
   8x; exactly r for its own pitch. A chromatic source, MON: the bank's note; POL: voice v's own (a voice not tagged for
   this pad: its own pitch). Any other pad: its step's pitch, if voice v has one. Any stored byte gives a safe speed. */
#define chr_ratio(pad, r) chr_vratio(pad, -1, r)
NOINLINE static u32 chr_vratio(int pad, int v, u32 r) {
    int b = chr_srcbank(pad), k = 0, o = 0;
    if (b >= 0 && !POL(b)) k = chr_st.cur[b];
    else if ((unsigned)v < MAXV && chr_pv[v].pad == pad + 1) {
        k = chr_pv[v].pitch;
        if (b < 0) k = chr_pv[v].vel - STEP;
    }
    if (k <= 0 || k > S0 + S_MAX) return r;
    k -= S0;                                                    /* semitones: -64..+35 */
    while (k < 0) { k += 12; o--; }
    while (k >= 12) { k -= 12; o++; }
    if (k) r = ((r >> 2) * ((chr_semi[k] + UNITY) >> 1)) >> 13; /* r < 2^18, factor < 2^17 */
    r = o < 0 ? r >> -o : r << o;
    return r > V_MAX ? V_MAX : r;
}
