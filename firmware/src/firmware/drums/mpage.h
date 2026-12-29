/* 404Next drums: what MIDI does (midi.h). Part of drums.c. Notes, knobs and the pattern's number work while the drums'
   page is on; what plays goes by the clock and stops with it on any page. 1.07's own setting MIDI SYNC says whether the
   clock is followed, and START and STOP with it.

   mi_in runs in the serial port's interrupt, mi_run in the audio's, before each block: they are of one level, so neither
   breaks into the other. Everything that comes waits in mq for mi_run. */
#ifndef MIDI_PAGE_H
#define MIDI_PAGE_H

#define BTN_CHANNEL BTN_QTZ
#define MI_KEY     36            /* the first key's note */
#define MI_HARD    100           /* from this velocity on, a note is accented */
#define MI_PITCH   16            /* CC 16..31: the sounds' pitch */
#define MI_MORPH   102           /* CC 102..117: their morph */
#define MI_OPEN    4.0f          /* octaves the modulation, all the way up, opens the bass's filter */
#define MI_RANGE   (2.0f / 12.0f)                /* octaves the pitch bend goes, each way */

static __attribute__((noinline)) void mi_queue(int st, int x, int y) {
    volatile u8 *c = mq.q[mq.wr & 63];
    if ((u8)(mq.wr - mq.rd) >= 64) return;
    c[0] = (u8)st; c[1] = (u8)x; c[2] = (u8)y;
    mq.wr++;
}

/* 1 the drums', 2 the bass's, 0 neither's. With one channel for both, the side shown has it. */
static __attribute__((noinline)) int mi_whose(int ch) {
    int d = ch == MI_DRUMS(B.midi), b = ch == MI_BASS(B.midi);
    return d && b ? 1 + bp.side : d ? 1 : b ? 2 : 0;
}

static void mi_pass(int c) { mi.next(mi.ctx, c); }
static void mi_time(int st, int x, int y) { mi_queue(st, x, y); }
static int mi_take(int st, int x, int y) {
    int kind = st & 0xF0, off = kind == MI_OFF || (kind == MI_ON && !y);
    if (!mi.page || !mi_whose(st & 15)) return 0;
    mi_queue(off ? MI_OFF | (st & 15) : st, x, off ? 0 : y);
    return !off && !(kind == MI_CC && x >= 120); /* a pad 1.07 started before the page opened: let go all the same */
}
__attribute__((used, noinline)) static int mi_in(void *ctx, int c) { mi.ctx = ctx; mi_byte(&mi.in, c); return 0; }
ROM_STUB(mi_stub, mi_in);

static void mi_hook(void) {
    mi.next = *MIDI_BYTE;
    *MIDI_BYTE = (bytefn)mi_stub;
}

/* ---- the bass: the last key's note; overlapping ones slide */
static int mi_fold(int n) {
    while (n < BL_LOW) n += 12;
    while (n > BL_HIGH) n -= 12;
    return n;
}
/* The note written last lasts until now, to the nearest step, or to the next note. */
static __attribute__((noinline)) void mi_written(void) {
    struct bl_line *l = &BB.line[mi.wpat];
    int s = mi.wstep - 1, e = E.bar != mi.wbar || !E.playing ? DR_STEPS : (E.tick + DR_TICKS / 2) / DR_TICKS, i;
    mi.wstep = 0;
    if (s < 0) return;
    for (i = s + 1; i < e && i < DR_STEPS && !l->step[i].note; i++) ;
    l->step[s].len = (u8)(i - s);
    a.bassed = 1;
}
static void mi_bass(int n, int vel) {
    int i, k = 0, hot = vel >= MI_HARD, last = mi.n && mi.held[mi.n - 1] == n;
    for (i = 0; i < mi.n; i++) if (mi.held[i] != n) mi.held[k++] = mi.held[i];
    if (!vel) {
        mi.n = (u8)k;
        if (!last) return;
        mi_written();
        bl_hand(&E.bass, k ? mi_fold(mi.held[k - 1]) : 0, 0, 1);
        return;
    }
    if (k == (int)sizeof mi.held) for (i = 1; i < k--; i++) mi.held[i - 1] = mi.held[i];
    mi.held[k] = (u8)n;
    mi.n = (u8)(k + 1);
    n = mi_fold(n);
    if (!E.playing) E.bass.line = E.pat;
    if (u.write && E.playing && E.tick >= 0) {
        int from = mi.wstep - 1, pat = mi.wpat;
        mi_written();
        i = dr_bass_punch(n, hot);
        if (k && from >= 0 && pat == (E.pat & 15) && from != i) BB.line[pat].step[from].flags |= BL_SLIDE;
        mi.wstep = (u8)(i + 1); mi.wpat = E.pat & 15;
        mi.wbar = (u8)(E.bar + (E.tick >= DR_BAR - DR_TICKS / 2));     /* written on the first step, just before it */
    }
    bl_hand(&E.bass, n, hot, k > 0);
}
static void mi_silence(void) { mi.n = mi.wstep = 0; bl_hand(&E.bass, 0, 0, 0); }

/* ---- the knobs */
static void mi_drum_cc(int c, int v) {
    if (c == 7) B.level = (u8)v;
    else if (c >= MI_PITCH && c < MI_PITCH + DR_SOUNDS) { c -= MI_PITCH; B.knob[c][0] = pitch_of(v); de_touch(&E, c); }
    else if (c >= MI_MORPH && c < MI_MORPH + DR_SOUNDS) { c -= MI_MORPH; B.knob[c][1] = morph_of(v); de_touch(&E, c); }
    else return;
    a.changed = 1;
}
static void mi_bass_cc(int c, int v) {
    static const u8 what[][2] = { { 74, BV_CUT }, { 71, BV_RES }, { 75, BV_DEC }, { 76, BV_ENV }, { 77, BV_DRIVE }, { 78, BV_ACC },
                                  { 79, BV_SUB }, { 5, BV_GLIDE } };
    int i;
    if (c == 1) { E.bass.v.openw = (float)v * (MI_OPEN / 127.0f); return; }
    if (c == 7) { BB.level = (u8)v; a.bassed = 1; return; }
    for (i = 0; i < (int)(sizeof what / sizeof *what); i++)
        if (what[i][0] == c) { b_set()->v[what[i][1]] = (u8)v; E.bass.dirty = 1; a.bassed = 1; }
}

/* ---- the transport */
static int mi_sync(void) { return *(volatile unsigned short *)(SEQ_BLOCK + 52); }      /* 1.07's MIDI SYNC: 0 AUt, 1 tMP, 2 oFF */
static __attribute__((noinline)) int mi_leads(void) { return !B.follow && mi_sync() != 2 && mi_alive(&mi.clock, a.clock); }

static __attribute__((noinline)) void dr_start(void) {
    int i;
    E.bass.mute &= 3;
    for (i = 0; i < DR_LANES; i++) E.skip[i] = 0;
    a.step = -1;
    mi.arm = 0;
    de_start(&E);
}
static __attribute__((noinline)) void dr_halt(void) {
    E.bass.mute &= 3;
    if (E.playing && E.tick >= 0) mi.at = (u16)((E.tick & ~7) + MI_TICKS);              /* the next clock's place */
    mi.arm = 0;
    de_stop(&E);
    a.locked = 0;
}
/* On from where they stopped. */
static void dr_resume(void) {
    int pat = E.pat, pos = E.chainpos;
    dr_start();
    E.pat = (u8)pat; E.chainpos = (u8)pos;
    E.tick = mi.at - 1;
}
/* SUB PAD: with the clock's next, if there is one. */
static void dr_go(void) { if (mi_leads()) mi.arm = ARM_PAD; else dr_start(); }

static void mi_place(int step) {                 /* a sixteenth of the song: which pattern of the chain, and where in it */
    int bar = step >> 4;
    if (E.playing) return;
    while (bar >= B.nchain) bar -= B.nchain;
    E.chainpos = (u8)bar;
    E.pat = B.chain[bar] & 15;
    mi.at = (u16)((step & 15) * DR_TICKS);
}

/* ---- all but the clock */
static void mi_do(int st, int x, int y) {
    int who;
    if (st >= 0xF0) {
        if (B.follow || mi_sync() != 0) return;
        if (st == MI_STOP) dr_halt();
        else if (!mi.page || BUSY) ;
        else if (st == MI_START) mi.arm = ARM_START;
        else if (st == MI_CONTINUE) { if (!E.playing) mi.arm = ARM_ON; }
        else mi_place(x | y << 7);
        return;
    }
    if (!mi.page || BUSY) return;
    who = mi_whose(st & 15);
    switch (st & 0xF0) {
    case MI_ON:
        if (who == 2) mi_bass(x, y);
        else if (x >= MI_KEY && x < MI_KEY + DR_SOUNDS) {
            if (u.write) dr_punch(x - MI_KEY, y >= MI_HARD);
            dr_hit(x - MI_KEY, y);
        }
        break;
    case MI_OFF: if (who == 2) mi_bass(x, 0); break;
    case MI_CC:
        if (x == 121) { if (who == 2) E.bass.v.bendw = E.bass.v.openw = 0.0f; }
        else if (x == 120 || x == 123) { if (who == 2) mi_silence(); }
        else if (who == 2) mi_bass_cc(x, y);
        else mi_drum_cc(x, y);
        break;
    case MI_BEND: if (who == 2) E.bass.v.bendw = (float)((x | y << 7) - 8192) * (MI_RANGE / 8192.0f); break;
    case MI_PROGRAM:
        if (x >= DR_PATTERNS) break;
        B.chain[0] = (u8)x; B.nchain = 1;
        dr_rechain(0);
        a.changed = 1;
        break;
    }
}

/* Before each block: what came since the last one. Leaves in mi.ticks how far the sequencer goes in this one, -1 at its
   own tempo. */
static __attribute__((noinline)) void mi_run(void) {
    int t = 0, led = mi_leads();
    while (mq.rd != mq.wr) {
        const volatile u8 *c = mq.q[mq.rd & 63];
        if (c[0] != MI_CLOCK) mi_do(c[0], c[1], c[2]);
        else {
            mi_tick(&mi.clock, a.clock, B.bpm);
            if (mi_leads()) {
                if (!BUSY) B.bpm = (u8)mi_bpm(&mi.clock, B.bpm);
                if (mi.arm) { if (mi.arm == ARM_ON) dr_resume(); else dr_start(); t = 1; }
                else if (E.playing) t += mi_onto(E.tick + t, led);
                led = 1;
            }
        }
        mq.rd++;
    }
    led = mi_leads();
    if (mi.arm == ARM_PAD && !led) dr_start();   /* it is gone */
    if (led && !t && E.playing && E.tick >= 0) t = mi_between(&mi.clock, a.clock, E.tick);
    mi.ticks = led ? t : -1;
}

/* ---- the page's part (UI task) */
static void mi_leave(void) { mi.page = 0; mi.n = mi.wstep = 0; put(C_UNBEND, 0, 0); }   /* nobody would hear it let go */

/* The channel of the side shown; v < 0: only says which. */
static void mi_channel(int v) {
    int d = MI_DRUMS(B.midi), b = MI_BASS(B.midi);
    if (v >= 0) {
        if (bp.side) b = v >> 3; else d = v >> 3;
        b_silence();
        mi.n = mi.wstep = 0;
        B.midi = MI_CHANNELS(d, b);
        changed();
    }
    say(num('C', (bp.side ? b : d) + 1));
}
#endif
