/* 404Next drums: a drum synth and sequencer after the PO-32's, a plugin (../plugin.h). See
   docs/plans/drums-milestone.md for the gestures and why, and voice.h, seq.h and modem.h for the sound, the sequencer
   and the audio transfer, which the host tests run too.

   The keys. The PO-32 has 16 in four columns; here BANK A..D stand for the fourth row: pads 1..12 are keys 1..12 and
   BANK A..D keys 13..16. A column is still a voice. CTRL 1 and CTRL 2 are its two knobs, CTRL 3 the drums' level.

   The bass is the page's other side: bpage.h. MIDI plays both: mpage.h.

   Tasks. The sound is made in the audio interrupt: dr_hook runs 1.07's mixer (or the hook after ours), then dr_mix adds
   the drums to the first stereo bus, where a pad's sound goes: the effects and a resample hear them. The UI task never
   touches the engine E while it may be running but for single bytes: it queues commands (cmd), and changes the bank B in
   place. The tick loads, saves and bounces.

   Floating point. 1.07 hardly uses the FPU and its tasks don't expect others to: whatever runs C with floats does it
   through dr_fp, which masks interrupts, keeps the FPU's registers, and runs on a stack of its own. Everything outside
   the functions given to dr_fp is integers only.

   Memory. The interrupt's code, the engine E and that stack are in the CPU's own RAM: drums.ld, fast_load. */
#include "../plugin.h"
#include "modem.h"
#include "kit.h"
#include "bass_kit.h"
#include "extra_kit.h"
#include "api.h"
#include "midi.h"

#define BTN_FX1    25            /* FX 1..5 and MFX: 25..30, left to 1.07 */
#define BTN_RESAMPLE 33
#define BTN_MARK   36            /* opens the generator, if its file is there */
#define BTN_BPM    40
#define BTN_TAP    44
#define BTN_ACC    19            /* BANK E/J */
#define LED_RESAMPLE 17
#define LED_BPM    21
#define LED_ACC    4
#define LED_EXT    61
#define LED_TAP    66
#define R_PLAYEV   ((evfn)0x0C0C5384)           /* 1.07's own Play page event */
#define IN         ((volatile unsigned char *)0x0C179330)      /* the stream object of the input: as OUT, and its
                                                                  blocks counted at word 3 */

typedef int (*bytefn)(void *ctx, int c);
#define MIDI_BYTE  ((bytefn volatile *)0x0C130B0C)     /* 1.07's MIDI input: what each byte is given to */

#define FRAMES     32            /* a block of the mixer's */
#define DR_QUIET   500           /* ms after the last change before the file is written */
#define UNIT       64.0f         /* level 0..127 to the bus, where a pad at 127 is 4064 at full scale: twice that */
#define WAV_BUF    4096

static const char dr_path[] = "/404NEXT/DRUMS.BIN";
static const char wav_path[] = "/404NEXT/BOUNCE.WAV";
static const char t_ful[] = "FUL", t_prt[] = "PRT", t_ejc[] = "EJC", t_rep[] = "REP", t_snd[] = "SND", t_rdy[] = "RDY",
                  t_ok[] = "DON", t_err[] = "ERR", t_cpu[] = "CPU", t_end[] = "END", t_clr[] = "CLR", t_cpy[] = "CPY", t_fol[] = "SYN",
                  t_own[] = "INT", t_bnc[] = "BNC";
/* The display has no K, V, W or X, and one letter for M and N. */
static const char fx_name[16][4] = { "LO ", "DST", "LNG", "DLY", "LFO", "EQ ", "PHR", "UP ", "NOI", "6-8", "TRI", "RPT",
                                     "FN ", "FLA", "SFT", "BAL" };
static const u8 times[6] = { 1, 2, 3, 4, 6, 8 };

static const struct host *H;
static struct mixhook dr_link;

static struct dr_bank B;         /* the sounds and patterns that play */
static struct dr_bank N;         /* those being received */
static struct bl_bank BB;        /* the bass: its sounds' settings, a line for each pattern */
static struct de E, E2;          /* what is heard; a bounce's */
static struct dx_mem mem[DR_SOUNDS][2];                 /* the partials and loops made for them: make_loops */
static struct md_tx tx;
static struct md_rx rx;
static u8 frame[MD_FRAME];
static float buf[FRAMES];
unsigned dr_stack[768] __attribute__((aligned(8)));     /* 3 KB: dr_render needs under 1 */

enum { C_PLAY = 1, C_STOP, C_HIT, C_PUNCH, C_TOUCH, C_PATTERN, C_BASS, C_BPUNCH, C_BTOUCH, C_UNBEND };
static struct { volatile u8 rd, wr; volatile u8 q[32][4]; } cmd;

/* Shared with the interrupt: bytes and words set by one side only. */
static struct {
    volatile unsigned clock;     /* frames since the page first opened */
    volatile int sending, receiving;    /* 1 while the modem has the output, or the input */
    volatile u8 fxrec;           /* 1: steps going by take the effect held, or lose theirs with none */
    volatile u8 knobrec;         /* bit 0 pitch, 1 morph: steps of the sound `sel` going by take the knob's place */
    volatile u8 sel;             /* the sound chosen, 0..15 */
    volatile u8 changed, bassed; /* the interrupt wrote into the bank; into the bass's */
    volatile u8 made;            /* a section became ready */
    unsigned seqt, inn;          /* 1.07's sequencer tick, and the input's block count, last seen */
    int idle, locked;            /* blocks since that tick moved; the drums run on it */
    int step;                    /* the last step seen */
    int starved;                 /* blocks in which the panel waited to be scanned */
    volatile u8 shed;            /* 1: something was silenced for it, not shown yet */
} a;

/* ------------------------------------------------------------------ the audio interrupt */

extern void dr_fp(void (*fn)(int x, int y), int x, int y);
__asm__(
    "    .text\n    .align 2\n"
    "dr_fp:\n"
    "    mov.l   r8,@-r15\n    sts.l   pr,@-r15\n    sts.l   mach,@-r15\n    sts.l   macl,@-r15\n"
    "    stc     sr,r0\n    mov.l   r0,@-r15\n    or      #0xF0,r0\n    ldc     r0,sr\n"
    "    sts.l   fpul,@-r15\n    sts.l   fpscr,@-r15\n"
    "    mov.l   2f,r0\n    lds     r0,fpscr\n"          /* PR set, as the compiler expects on entry; round to nearest */
    "    fmov.s  fr0,@-r15\n    fmov.s  fr1,@-r15\n    fmov.s  fr2,@-r15\n    fmov.s  fr3,@-r15\n"
    "    fmov.s  fr4,@-r15\n    fmov.s  fr5,@-r15\n    fmov.s  fr6,@-r15\n    fmov.s  fr7,@-r15\n"
    "    fmov.s  fr8,@-r15\n    fmov.s  fr9,@-r15\n    fmov.s  fr10,@-r15\n    fmov.s  fr11,@-r15\n"
    "    fmov.s  fr12,@-r15\n    fmov.s  fr13,@-r15\n    fmov.s  fr14,@-r15\n    fmov.s  fr15,@-r15\n"
    "    mov     r15,r8\n    mov.l   3f,r15\n    mov     r4,r0\n    mov     r5,r4\n    jsr     @r0\n    mov     r6,r5\n"
    "    mov     r8,r15\n"
    "    fmov.s  @r15+,fr15\n    fmov.s  @r15+,fr14\n    fmov.s  @r15+,fr13\n    fmov.s  @r15+,fr12\n"
    "    fmov.s  @r15+,fr11\n    fmov.s  @r15+,fr10\n    fmov.s  @r15+,fr9\n    fmov.s  @r15+,fr8\n"
    "    fmov.s  @r15+,fr7\n    fmov.s  @r15+,fr6\n    fmov.s  @r15+,fr5\n    fmov.s  @r15+,fr4\n"
    "    fmov.s  @r15+,fr3\n    fmov.s  @r15+,fr2\n    fmov.s  @r15+,fr1\n    fmov.s  @r15+,fr0\n"
    "    lds.l   @r15+,fpscr\n    lds.l   @r15+,fpul\n    mov.l   @r15+,r0\n    ldc     r0,sr\n"
    "    lds.l   @r15+,macl\n    lds.l   @r15+,mach\n    lds.l   @r15+,pr\n    rts\n    mov.l   @r15+,r8\n"
    "    .align 2\n2:  .long   0x000C0000\n3:  .long   dr_stack+3072\n");

static void md_record(struct md_rx *r, int tag, const u8 *d, int n) { (void)r; md_apply(&N, tag, d, n); }

/* What MIDI is at (mpage.h). */
enum { ARM_START = 1, ARM_ON, ARM_PAD };         /* they start with the next clock: from the top, from where they stopped, for SUB PAD */
static struct {
    struct mi_parse in;
    struct mi_clock clock;
    bytefn next;                                 /* 1.07's own reading, and what it is called with */
    void *ctx;
    int ticks;                                   /* this block's, by the clock; -1: at the drums' own tempo */
    u16 at;                                      /* the tick they go on from */
    volatile u8 page, arm;                       /* the drums' page is on; ARM_, 0 none */
    volatile u8 n, wstep;                        /* the notes held, in order; the step the last one was written on + 1, */
    u8 held[8], wpat, wbar;                      /* its pattern, and E.bar then */
} mi;
static struct { volatile u8 rd, wr; volatile u8 q[64][4]; } mq;        /* what came, for mi_run */
static void mi_run(void);
static void dr_go(void);
static void dr_halt(void);

/* A hit played by hand goes into the pattern, on the nearest step. */
static __attribute__((noinline)) void dr_punch(int snd, int hot) {
    struct dr_pattern *p = &B.pat[E.pat];
    int l = snd & 3, now, s, i;
    if (!E.playing || E.tick < 0) return;
    now = E.tick / DR_TICKS;
    s = (E.tick + DR_TICKS / 2) / DR_TICKS & 15;
    if (s != now) E.skip[l] = (u8)(s + 1);                             /* it has just sounded */
    p->lane[l].trig[s] = (u8)((snd >> 2) << 4 | 1 | (hot ? DR_ACCENT : 0));
    for (i = 0; i < 2; i++) p->lock[i][l] &= (u16)~(1u << s);
    if (hot) p->accent[s >> 3] |= (u8)(1u << (s & 7)); else p->accent[s >> 3] &= (u8)~(1u << (s & 7));
    a.changed = 1;
}

/* A bass note played by hand goes into the line, on the nearest step, a new one: which. */
static __attribute__((noinline)) int dr_bass_punch(int note, int hot) {
    struct bl_step *x;
    int now, s;
    if (!E.playing || E.tick < 0) return -1;
    now = E.tick / DR_TICKS;
    s = (E.tick + DR_TICKS / 2) / DR_TICKS & 15;
    if (s != now || E.tick - now * DR_TICKS < (now & 1 ? B.swing * 4 : 0)) E.bass.skip = (u8)(s + 1);     /* it sounds already */
    x = &BB.line[E.pat & 15].step[s];
    x->note = (u8)note; x->len = 1; x->flags = hot ? BL_ACCENT : 0; x->chance = 100;
    a.bassed = 1;
    return s;
}

static __attribute__((noinline)) void dr_hit(int snd, int vel) { de_sound(&E, snd, vel, 0, 0); de_hit(&E, &E.lane[snd & 3]); }
/* The chain changed: from its start at the next bar; until then pattern `until` - 1, 0 the one there is. */
static __attribute__((noinline)) void dr_rechain(int until) {
    E.chainpos = 255;
    if (!E.playing) { E.chainpos = 0; E.pat = E.b->chain[0] & 15; }
    else if (until) E.pat = (u8)(until - 1);
}

static __attribute__((noinline)) void dr_command(const volatile u8 *c) {
    switch (c[0]) {
    case C_PLAY: dr_go(); break;
    case C_STOP: dr_halt(); break;
    case C_PUNCH: dr_punch(c[1], c[2] == 127);   /* and is heard */
    case C_HIT: dr_hit(c[1], c[2]); break;
    case C_TOUCH: de_touch(&E, c[1] == 255 ? -1 : c[1]); break;
    case C_PATTERN: dr_rechain(c[1]); break;
    case C_BPUNCH: dr_bass_punch(c[1], c[2]);    /* and is heard */
    case C_BASS: if (!E.playing) E.bass.line = E.pat; bl_hand(&E.bass, c[1], c[2], 0); break;
    case C_BTOUCH: E.bass.dirty = 1; break;
    case C_UNBEND: E.bass.v.bendw = 0.0f; break;
    }
}

/* The ticks of this block when 1.07's sequencer leads, -1 for the drums' own tempo. It counts 24 a step. */
static int dr_follow(void) {
    unsigned t = SEQ_TICK, d = t - a.seqt;
    int x;
    a.seqt = t;
    if (!B.follow) { a.locked = 0; return -1; }
    if (!d) {
        if (!a.locked) return -1;
        if (++a.idle > 160) { a.locked = 0; de_stop(&E); }             /* 116 ms still: it stopped */
        return 0;
    }
    a.idle = 0;
    if (a.locked && d < 24) return (int)d * 2;
    if (!E.playing) { E.bass.mute &= 3; de_start(&E); }                /* it started, or jumped */
    a.locked = 1;
    x = (int)(t * 2 % DR_BAR);
    if (x > 12) { E.tick = x - 1; return 1; }
    E.tick = -1;                                                       /* just begun: the first step too */
    return x + 1;
}

/* What the steps going by record: the effect as a step begins; the knobs just before one does. */
static void dr_record(void) {
    struct dr_pattern *p = &B.pat[E.pat];
    int s = E.tick / DR_TICKS, l = a.sel & 3, t, i;
    if (!E.playing || E.tick < 0) { a.step = -1; return; }
    if (s != a.step) {
        if (a.fxrec) {
            t = E.hold ? dr_fx(E.hold, E.fx == E.hold ? E.fxfrom : s) : 0;
            if (p->fx[s] != t) { p->fx[s] = (u8)t; a.changed = 1; }
        }
        a.step = s;
    }
    if (a.knobrec && E.tick - s * DR_TICKS >= DR_TICKS - 6) {
        s = (s + 1) & 15;
        t = p->lane[l].trig[s];
        if ((t & DR_TIMES) && DR_GROUP(t) == a.sel >> 2)
            for (i = 0; i < 2; i++)
                if (a.knobrec >> i & 1) {
                    p->lane[l].pm[s][i] = B.knob[a.sel][i];
                    p->lock[i][l] |= (u16)(1u << s);
                    a.changed = 1;
                }
    }
}

/* The modem's part of a block: apart, for it to stay out of the on-chip RAM. */
static __attribute__((noinline)) void modem_send(int n) {
    int i;
    for (i = 0; i < n; i++) buf[i] = md_tx_sample(&tx) * 3454.0f;                 /* 0.85 of full scale once out */
    if (tx.done) a.sending = 0;
}
static __attribute__((noinline)) void modem_receive(void) {
    const short *in;
    int i;
    if (*(volatile unsigned *)(IN + 12) == a.inn) return;              /* a new block of the input: channels 0 and 1 */
    a.inn = *(volatile unsigned *)(IN + 12);
    in = (const short *)(*(volatile unsigned *)(IN + 4) + ((unsigned)IN[0] << 10));
    for (i = 0; i < 32; i++) md_rx_sample(&rx, (float)(in[i] + in[i + 32]) * (1.0f / 65536.0f));
    if (rx.state == MDR_DONE || rx.state == MDR_BAD) a.receiving = 0;
}

#include "capture.h"

/* Adds n frames to the first bus of the block 1.07's mixer just wrote. Through dr_fp. */
static void dr_mix(int block, int n) {
    short *out = (short *)block;
    float g = (float)(int)B.level * UNIT;
    int i, v, t;
    mi_run();
    if (cap.on) { cap_mix(out, n); return; }
    if (a.made) { a.made = 0; de_touch(&E, -1); }
    while (cmd.rd != cmd.wr) { dr_command(cmd.q[cmd.rd & 31]); cmd.rd++; }
    for (i = 0; i < n; i++) buf[i] = 0.0f;
    if (a.sending) modem_send(n);
    else {
        t = dr_follow();
        if (t < 0) t = mi.ticks;
        de_render(&E, buf, n >> 2, g, t);
        dr_record();
    }
    for (i = 0; i < n; i++) {
        t = (int)buf[i];
        v = out[i] + t;
        out[i] = (short)(v > 32767 ? 32767 : v < -32768 ? -32768 : v);
        v = out[i + 32] + t;
        out[i + 32] = (short)(v > 32767 ? 32767 : v < -32768 ? -32768 : v);
    }
    if (a.receiving) modem_receive();
}

static int dr_busy(void) {
    return cmd.rd != cmd.wr || mq.rd != mq.wr || mi.arm || cap.on || E.playing || a.sending || a.receiving || E.fx || E.hold || B.follow || de_active(&E) || bv_active(&E.bass.v);
}

/* Pads read from the card, drums and a bass can take all the time between them: the panel's task gets next to none, and the buttons
   take seconds to answer (12 pads and the heaviest patterns, on the SP-404A). The priority of the task each block interrupts tells:
   the timer's is 8, the panel's 10, and 11 is nobody. The timer's may be the one that holds the panel up: the flag that has the panel
   scanned every 10 ms then waits. After a second and more with hardly a scan the bass goes silent until the next start; if that
   isn't enough, the drums stop. */
#define TASK_NOW   (*(const volatile u8 *)0x0CDB06E8)
#define W(a)       (*(const volatile unsigned *)(a))
#define PANEL_FLAG (W(0x0CDB0898u + 4 * W(0x0C138E2Cu + 24 * W(0x0CDB24D4u + 40) + 8)) + 4)      /* 1.07's own way there, 0x0C0EE4F4 */
#define SCAN_DUE   4u
static void dr_guard(void) {
    if (TASK_NOW >= 10 || (TASK_NOW >= 8 && !(W(PANEL_FLAG) & SCAN_DUE))) { a.starved = a.starved > 8 ? a.starved - 8 : 0; return; }
    if (++a.starved < 1378) return;
    a.starved = 0;
    if (!E.playing) return;
    a.shed = 1;
    if (E.b == &B && E.bass.b && !E.bass.mute) E.bass.mute |= 4;
    else { de_stop(&E); a.locked = 0; }
}
#ifdef DRUMS_MEASURE             /* a test build, with a stopwatch: ../drumtest */
#define ME(x) x
static struct mixhook dr_link;
#include "measure.h"
#else
#define ME(x)
__attribute__((used, noinline)) static void dr_hook(void *voices, int n) {
    dr_link.next(voices, n);
    a.clock += (unsigned)n;
    dr_guard();
    if (dr_busy()) dr_fp(dr_mix, (int)(*(volatile unsigned *)(OUT + 4) + ((unsigned)OUT[0] << 10)), n);
}
#endif
ROM_STUB(dr_stub, dr_hook);
static struct mixhook dr_link = { (mixfn)dr_stub, (mixfn)MIXER };

/* ------------------------------------------------------------------ small things */

/* What the compiler calls for large copies. */
void *memcpy(void *d, const void *s, unsigned n) {
    char *p = d; const char *q = s;
    while (n--) *p++ = *q++;
    return d;
}
void *memset(void *d, int c, unsigned n) { char *p = d; while (n--) *p++ = (char)c; return d; }

static void copy(void *d, const void *s, int n) {                      /* whole words: banks and sounds, not patterns */
    unsigned *p = d; const unsigned *q = s;
    for (n >>= 2; n > 0; n--) *p++ = *q++;
}
static unsigned udiv(unsigned x, unsigned y) {
    unsigned q = 0, r = 0;
    int i;
    for (i = 31; i >= 0; i--) { r = r << 1 | (x >> i & 1); if (r >= y) { r -= y; q |= 1u << i; } }
    return q;
}

/* ------------------------------------------------------------------ the page (UI task) */

/* Nothing here is in a hurry: for size. */
#pragma GCC push_options
#pragma GCC optimize ("Os")

static struct {
    reqfn req;
    int write;                   /* write mode: the keys are steps */
    int step, used;              /* the step key held (-1 none), and whether something used it */
    int recused, bpmused, ptnkeys;   /* REC held did something; BPM; pattern keys pressed in this hold */
    int fxkey, mutekey, solokey; /* the keys held that hold an effect, a mute, a solo; -1 none */
    int bn, bsound, bars;        /* a bounce: 0 no, 1 choosing the pad, 2 replace?, 3 the tick renders, 4 rendered,
                                    5 being imported; the pattern (0), a sound alone, the bass line alone (2); times round */
    int dbank, dpad;
    volatile int err;            /* the bounce's: 0 fine */
    unsigned taps[4]; int ntap;
    int xfer;                    /* what the transfer shows: 0 none, 1 sending, 2 receiving */
    volatile int dirty;          /* ms since a change not saved yet, 0 none */
    const char *note; int nticks;
    u8 led[68];                  /* each LED as last set, + 1 */
    char txt[5];
    int hooked;
} u;

static void put(int op, int x, int y) {
    volatile u8 *c = cmd.q[cmd.wr & 31];
    if ((u8)(cmd.wr - cmd.rd) >= 32) return;
    c[0] = (u8)op; c[1] = (u8)x; c[2] = (u8)y;
    cmd.wr++;
}
static void say(const char *t) { u.note = t; u.nticks = 8; }
/* A letter and a number, -99..999. */
static const char *num(int c, int n) {
    int neg = n < 0, h = 0, t = 0;
    if (neg) n = -n;
    while (n >= 100) { n -= 100; h++; }
    while (n >= 10) { n -= 10; t++; }
    u.txt[0] = (char)(h ? '0' + h : c); u.txt[1] = (char)(h || t ? '0' + t : neg ? '-' : ' '); u.txt[2] = (char)('0' + n);
    if (neg && t) u.txt[0] = '-';
    u.txt[3] = 0;
    return u.txt;
}
static void changed(void) { u.dirty = 1; }
static struct dr_pattern *cur(void) { return &B.pat[E.pat & 15]; }

static void led(int id, int v) {                 /* a blink set again starts over */
    if (v == 2 && u.led[id] == 3) return;
    u.led[id] = (u8)(v + 1);
    R_LED(id, v);
}
static int key_led(int k) { return k < 12 ? LED_PAD + k : LED_BANK + k - 12; }

static int dr_request(void *q, int kind, int pad, int vel) {           /* the pads are keys; MIDI and patterns play */
    if (kind == K_PANEL || u.bn >= 3) return 0;
    return u.req(q, kind, pad, vel);
}

static void hit(int k, int vel) { put(C_HIT, k, vel); }

/* The hit of the sound chosen at step s: its trigger byte, or 0. */
static u8 *here(int s) {
    u8 *t = &cur()->lane[a.sel & 3].trig[s];
    return (*t & DR_TIMES) && DR_GROUP(*t) == a.sel >> 2 ? t : 0;
}
static void set_accent(int s, u8 *t, int on) {
    *t = (u8)(on ? *t | DR_ACCENT : *t & ~DR_ACCENT);
    if (on) cur()->accent[s >> 3] |= (u8)(1u << (s & 7)); else cur()->accent[s >> 3] &= (u8)~(1u << (s & 7));
}
static void clear_pattern(struct dr_pattern *p) {
    int i;
    for (i = 0; i < (int)sizeof *p; i++) ((u8 *)p)[i] = 0;
    changed();
}

#include "bpage.h"

/* CTRL 1 and 2, as a sound's pitch, 15 semitones each way, and morph keep them. */
static u8 pitch_of(int v) {
    static const u8 semi[31] = { 0, 9, 17, 26, 34, 43, 51, 60, 68, 77, 85, 94, 102, 111, 119, 128, 137, 145, 154, 162, 171,
                                 179, 188, 196, 205, 213, 222, 230, 239, 247, 255 };
    return semi[(v * 31) >> 7];
}
static u8 morph_of(int v) { return (u8)(v * 2 + (v >> 6)); }

#define BUSY (u.bn >= 3 || u.xfer)               /* the patterns are being made into a pad, or sent: nothing changes them */
#include "mpage.h"

static void key_down(int k) {
    struct dr_pattern *p = cur();
    int l = a.sel & 3, i;
    u8 *t;
    if (R_HELD(BTN_PTN)) {
        if (R_HELD(BTN_REC)) { memcpy(&B.pat[k], p, sizeof *p); copy(&BB.line[k], b_line(), sizeof BB.line[k]); b_changed(); u.recused = 1; say(t_cpy); }
        else {
            if (!u.ptnkeys || B.nchain >= DR_CHAIN) B.nchain = 0;
            B.chain[B.nchain] = (u8)k;
            B.nchain++;
            put(C_PATTERN, 0, 0);
            say(num(B.nchain > 1 ? 'C' : 'P', B.nchain > 1 ? B.nchain : k + 1));
        }
        u.ptnkeys++;
        changed();
    } else if (R_HELD(BTN_HOLD)) {
        u.fxkey = k;
        E.hold = (u8)(k + 1);
        say(fx_name[k]);
    } else if (R_HELD(BTN_BPM)) {
        u.bpmused = 1;
        if (bp.side) { BB.level = (u8)(k * 8 + 7); b_changed(); }
        else { B.level = (u8)(k * 8 + 7); changed(); }
        say(num('L', k + 1));
    } else if (b_here()) b_down(k);
    else if (R_HELD(BTN_EXT)) {
        if (R_HELD(BTN_DEL)) {
            copy(&B.sound[k], &dr_kit.sound[k], sizeof B.sound[k]);
            B.extra[k < 8] |= dr_kit.extra[k < 8] & 1 << (k & 7);
            put(C_TOUCH, k, 0); changed(); say(t_clr);
        }
        a.sel = (u8)k;
        if (E.playing && !u.write) { u.solokey = k; E.mute = (u8)(31 & ~(1 << (k & 3))); }
        else hit(k, 64);
    } else if (R_HELD(BTN_FUNC) || (R_HELD(BTN_REC) && !(u.write && !E.playing))) {    /* the sound, whatever the mode */
        put(E.playing && (u.write || R_HELD(BTN_REC)) ? C_PUNCH : C_HIT, k, R_HELD(BTN_ACC) ? 127 : 64);
        a.sel = (u8)k;
        u.recused = 1;
    } else if (R_HELD(BTN_DEL)) {
        if (u.write) for (i = 0; i < DR_LANES; i++) p->lane[i].trig[k] = 0;            /* a step, of every sound */
        else for (i = 0; i < DR_STEPS; i++)                                            /* a sound, in every step */
            if ((p->lane[k & 3].trig[i] & DR_TIMES) && DR_GROUP(p->lane[k & 3].trig[i]) == k >> 2) p->lane[k & 3].trig[i] = 0;
        changed(); say(t_clr);
    } else if (u.write) {
        t = here(k);
        if (R_HELD(BTN_ACC)) { if (t) { set_accent(k, t, !(*t & DR_ACCENT)); changed(); } return; }
        u.step = k;
        u.used = !t;
        if (!t) {
            t = &p->lane[l].trig[k];
            *t = (u8)((a.sel >> 2) << 4 | 1);
            for (i = 0; i < 2; i++) p->lock[i][l] &= (u16)~(1u << k);
            set_accent(k, t, 0);
            if (!E.playing) hit(a.sel, 64);
            changed();
        }
    } else if (E.playing) {
        u.mutekey = k;
        E.mute |= (u8)(1 << (k & 3));
    } else {
        a.sel = (u8)k;
        hit(k, R_HELD(BTN_ACC) ? 127 : 64);
    }
}

static void key_up(int k) {
    b_up(k);
    if (k == u.fxkey) { u.fxkey = -1; E.hold = 0; }
    if (k == u.solokey) { u.solokey = -1; E.mute = 0; }
    if (k == u.mutekey) { u.mutekey = -1; E.mute = 0; }
    if (k == u.step) {
        u.step = -1;
        if (!u.used && here(k)) { cur()->lane[a.sel & 3].trig[k] = 0; changed(); }
    }
}

static void set_bpm(int n) {
    if (mi_leads()) { say(num(' ', B.bpm)); return; }                  /* it is the MIDI clock's */
    B.bpm = (u8)(n < 60 ? 60 : n > 240 ? 240 : n);
    changed();
    say(num(' ', B.bpm));
}

/* TAP TEMPO: the time over the last four taps, none more than a second and a bit apart. */
static void tap(void) {
    unsigned now = a.clock;
    int i;
    if (u.ntap && now - u.taps[u.ntap - 1] > 50000) u.ntap = 0;
    if (u.ntap == 4) { for (i = 0; i < 3; i++) u.taps[i] = u.taps[i + 1]; u.ntap = 3; }
    u.taps[u.ntap++] = now;
    if (u.ntap > 1 && now != u.taps[0]) set_bpm((int)udiv(44100u * 60 * (unsigned)(u.ntap - 1) + ((now - u.taps[0]) >> 1), now - u.taps[0]));
}

/* CTRL 1 and 2: a sound's pitch, in semitones, 15 each way, and morph; or a step's own. */
static void knob(int which, int v) {
    int s = (v * 31) >> 7, x = which ? morph_of(v) : pitch_of(v);
    struct dr_pattern *p = cur();
    if (u.write && u.step >= 0 && here(u.step)) {
        p->lane[a.sel & 3].pm[u.step][which] = (u8)x;
        p->lock[which][a.sel & 3] |= (u16)(1u << u.step);
        u.used = 1;
    } else {
        B.knob[a.sel][which] = (u8)x;
        put(C_TOUCH, a.sel, 0);
        if (R_HELD(BTN_REC) && E.playing) { a.knobrec |= (u8)(1 << which); u.recused = 1; }
    }
    changed();
    say(which ? num('B', (v * 100 + 63) >> 7) : num(' ', s - 15));
}

/* ---- the transfer */
static void xfer_send(void) {
    put(C_STOP, 0, 0);
    a.receiving = 0;
    md_tx_start(&tx, frame, md_build(frame, &B, 0xFFFF, 0xFFFF));
    a.sending = 1;
    u.xfer = 1;
}
static void xfer_receive(void) {
    put(C_STOP, 0, 0);
    a.sending = 0; a.receiving = 0;
    copy(&N, &B, sizeof N);
    md_rx_start(&rx);
    a.receiving = 1;
    u.xfer = 2;
}
static void xfer_stop(void) { a.sending = 0; a.receiving = 0; u.xfer = 0; }

/* ---- a bounce's pad, as the browser asks for it */
static int bounce_event(int id) {
    int pad = u.dbank * 12 + u.dpad;
    if (u.bn == 3 && id == BTN_CANCEL) cap.quit = 1;
    if (u.bn >= 3) return 0;
    if (id == BTN_CANCEL) { u.bn--; return 0; }
    if (id >= BTN_BANK && id < BTN_BANK + 5) {
        id -= BTN_BANK;
        u.dbank = u.dbank == id ? id + 5 : id;
        u.dpad = -1; u.bn = 1;
    } else if (id >= 1 && id <= 12) {
        if (R_PGET(P_PROTECT + u.dbank, -1)) { say(t_prt); return 0; }
        u.dpad = id - 1; u.bn = 1;
    } else if ((id == BTN_REC || id == BTN_RESAMPLE) && u.dpad >= 0) {
        if (u.bn == 1 && R_HAS(pad)) u.bn = 2;
        else { put(C_STOP, 0, 0); u.bn = 3; }
    }
    return 0;
}

#ifdef DRUMS_MEASURE
#include "measure_page.h"
#endif

static void leave(void) {
    static const u8 ids[] = { LED_REC, LED_SUBPAD, LED_EXT, LED_PTN, LED_BPM, LED_HOLD, LED_RESAMPLE, LED_ACC, LED_LOFI };
    int i;
    xfer_stop();
    mi_leave();
    b_silence();
    a.fxrec = a.knobrec = 0;
    E.hold = 0; E.mute = 0;
    for (i = 0; i < 16; i++) R_LED(key_led(i), 0);
    for (i = 0; i < (int)sizeof ids; i++) R_LED(ids[i], 0);
    *REQ_PTR = u.req;
}

static int dr_event(void *page, struct event *e) {
    int id = e->id, v = e->val, k;
    ME(if (e->type || id != BTN_CANCEL || !v) return 0; me_close();)
    if (e->type == 1) {
        if (v < 0) v = 0;
        if (u.bn) { if (u.bsound != 1 && u.bn < 3 && id == KNOB_CTRL1) { u.bars = 1 << (v >> 5); say(num('N', u.bars)); } return 0; }
        if (u.xfer) return 0;
        if (R_HELD(BTN_CHANNEL)) { if (id == KNOB_CTRL3) mi_channel(v); return 0; }
        if (b_here() && !(R_HELD(BTN_BPM) && id != KNOB_CTRL3)) b_knob(id, v);
        else if (id == KNOB_CTRL3) { B.level = (u8)v; changed(); say(num('L', (v * 100 + 63) >> 7)); }
        else if (R_HELD(BTN_BPM)) {
            u.bpmused = 1;
            if (id == KNOB_CTRL2) set_bpm(60 + ((v * 181) >> 7));
            else { B.swing = (u8)((v * 12) >> 7); changed(); say(num('S', B.swing)); }
        } else if (id <= KNOB_CTRL2) knob(id, v);
        return 0;
    }
    if (id >= BTN_FX1 && id < BTN_FX1 + 6) return R_PLAYEV(page, e);
    if (v) u.nticks = 0;
    if (v && id == BTN_SUBPAD && R_HELD(BTN_FUNC) && u.bn < 3) { leave(); H->menu(); return 0; }
    if (u.bn) return v ? bounce_event(id) : 0;
    if (u.xfer) {
        if (v && (id == BTN_CANCEL || id == BTN_SUBPAD)) { xfer_stop(); say(t_end); }
        return 0;
    }
    k = id >= 1 && id <= 12 ? id - 1 : id >= BTN_BANK && id < BTN_BANK + 4 ? id - BTN_BANK + 12 : -1;
    if (k >= 0) { if (v) key_down(k); else key_up(k); return 0; }
    if (!v) {
        if (id == BTN_REC) { a.knobrec = 0; if (!u.recused) { u.write ^= 1; u.step = bp.step = -1; } }
        else if (id == BTN_LOFI && !bp.lofi) { bp.side ^= 1; u.step = bp.step = -1; }
        else if (id == BTN_BPM && !u.bpmused) set_bpm(B.bpm < 120 ? 120 : B.bpm < 140 ? 140 : 80);
        else if (id == BTN_HOLD && u.fxkey >= 0) { u.fxkey = -1; E.hold = 0; }
        return 0;
    }
    switch (id) {
    case BTN_SUBPAD:
        if (R_HELD(BTN_LOFI)) { bp.lofi = 1; E.bass.mute ^= 1; say(E.bass.mute & 1 ? t_off : t_on); break; }
        put(E.playing ? C_STOP : C_PLAY, 0, 0);
        break;
    case BTN_REC: u.recused = 0; break;
    case BTN_LOFI: bp.lofi = 0; break;
    case BTN_PTN:
        u.ptnkeys = 0;
        if (R_HELD(BTN_DEL) || R_HELD(BTN_ACC)) {
            if (bp.side) { for (k = 0; k < DR_STEPS; k++) b_line()->step[k].note = 0; b_changed(); }
            else clear_pattern(cur());
            say(t_clr);
        }
        break;
    case BTN_HOLD:
        if (R_HELD(BTN_DEL)) { for (k = 0; k < DR_STEPS; k++) cur()->fx[k] = 0; changed(); say(t_clr); }
        break;
    case BTN_BPM:
        u.bpmused = bp.step >= 0;                 /* nothing on a bass step */
        if (u.write && u.step >= 0 && here(u.step)) {                  /* how many times in the step */
            u8 *t = here(u.step);
            for (k = 0; k < 6 && times[k] != (*t & DR_TIMES); k++) ;
            k = k >= 5 ? 0 : k + 1;
            *t = (u8)((*t & ~DR_TIMES) | times[k]);
            u.used = u.bpmused = 1; changed(); say(num('N', times[k]));
        } else if (R_HELD(BTN_ACC)) { B.follow ^= 1; u.bpmused = 1; changed(); say(B.follow ? t_fol : t_own); }
        break;
    case BTN_EXT:
        if (b_here()) break;                     /* a PO-32 has no bass */
        if (R_HELD(BTN_REC)) { u.recused = 1; xfer_send(); }
        else if (R_HELD(BTN_ACC)) xfer_receive();
        break;
    case BTN_TAP: tap(); break;
    case BTN_CHANNEL: mi_channel(-1); break;
    case BTN_MARK:
        if (H->plugin(PG_GENERATE)) { leave(); H->go(PG_GENERATE); }
        break;
    case BTN_RESAMPLE:
        if (R_HELD(BTN_FUNC)) { if (H->plugin(PG_CONVERT)) { leave(); H->go(PG_CONVERT); } break; }
        u.bn = 1; u.bsound = R_HELD(BTN_EXT) ? 1 + bp.side : 0; b_silence(); u.bars = 1; u.dpad = -1; u.dbank = R_PGET(P_BANK, 0);
        say(u.bsound == 1 ? num('S', a.sel + 1) : u.bsound ? num('B', E.pat + 1) : t_bnc);
        break;
    case BTN_CANCEL:
        if (bp.side) { bp.side = 0; u.write = 0; bp.step = -1; b_silence(); break; }
        leave();
        H->menu();
        break;
    }
    return 0;
}

/* ---- the display and the LEDs, every 100 ms */
static void leds(void) {
    const u8 *t;
    int i, v, on, pos = E.playing && E.tick >= 0 ? E.tick / DR_TICKS : -1, open;
    if (u.bn) {
        open = u.bn == 1 && u.dpad < 0 && !R_PGET(P_PROTECT + u.dbank, -1);
        for (i = 0; i < 12; i++) led(LED_PAD + i, i == u.dpad ? (u.bn >= 3 ? 2 : 1) : open && !R_HAS(u.dbank * 12 + i) ? 2 : 0);
        for (i = 0; i < 5; i++) led(LED_BANK + i, u.dbank == i ? 1 : u.dbank == i + 5 ? 2 : 0);
        led(LED_REC, u.bn >= 3 ? 0 : u.dpad >= 0 ? 2 : 1);
        led(LED_RESAMPLE, 1);
        return;
    }
    for (i = 0; i < 16; i++) {
        v = 0;
        if (u.xfer) ;
        else if (R_HELD(BTN_PTN)) {
            for (on = 0; on < B.nchain; on++) if (B.chain[on] == i) v = 1;
            if (E.pat == i) v = E.playing ? 2 : 1;
        } else if (R_HELD(BTN_HOLD)) v = E.hold == i + 1 || (u.write && DR_FX(cur()->fx[i]));
        else if (R_HELD(BTN_BPM)) v = (bp.side ? BB.level : B.level) >= i * 8 + 7;
        else if (b_here()) v = b_light(i, pos);
        else if (R_HELD(BTN_EXT)) v = i == a.sel;
        else if (u.write) {
            t = here(i);
            v = t && (!R_HELD(BTN_ACC) || *t & DR_ACCENT);
            if (i == pos) v = !v;
        } else if (E.playing) v = E.lane[i & 3].snd == i && de_sounds(&E, i & 3);
        else v = i == a.sel;
        led(key_led(i), v);
    }
    led(LED_ACC, 0);
    led(LED_REC, u.write);
    led(LED_SUBPAD, E.playing);
    led(LED_EXT, u.xfer ? 2 : 0);
    led(LED_PTN, B.nchain > 1);
    led(LED_BPM, B.follow ? 1 : mi_leads() ? 2 : 0);
    led(LED_HOLD, E.fx != 0);
    led(LED_RESAMPLE, 0);
    led(LED_LOFI, bp.side);
}

static int dr_refresh(void *page) {
    const char *t;
    int r;
    (void)page;
    if (a.changed) { a.changed = 0; changed(); }
    if (a.bassed) { a.bassed = 0; b_changed(); }
    if (a.shed) { a.shed = 0; say(t_cpu); }
    b_refresh();
    a.fxrec = (u8)(u.write && E.playing && R_HELD(BTN_HOLD));
    if (u.xfer == 1 && !a.sending) { u.xfer = 0; say(t_ok); }
    if (u.xfer == 2 && !a.receiving) {
        u.xfer = 0;
        if (rx.state == MDR_DONE) {                                    /* all of it is in, and right: it takes over */
            N.level = B.level; N.follow = B.follow;
            copy(&B, &N, sizeof B);
            md_unlock(&B);
            put(C_TOUCH, 255, 0);
            put(C_PATTERN, 0, 0);
            changed();
            say(t_ok);
        } else say(t_err);
    }
    if (u.bn == 4) {
        if (u.err || H->import(wav_path, u.dbank * 12 + u.dpad, 0)) { u.bn = 0; say(u.err == BE_LOST ? t_err : u.err == BE_QUIT ? t_end : t_ful); }
        else u.bn = 5;
    } else if (u.bn == 5 && (r = H->importing()) != 1) {
        u.bn = 0;
        say(!r ? t_ok : r == IMP_NOCARD ? t_ejc : r == IMP_PROTECTED ? t_prt : t_ful);
    }
    leds();
    if (u.nticks) { u.nticks--; t = u.note; }
    else if (u.bn >= 3) t = t_bnc;
    else if (u.bn == 2) t = t_rep;
    else if (u.bn) {
        if (u.dpad >= 0) t = num('A' + u.dbank, u.dpad + 1);
        else { u.txt[0] = (char)('A' + u.dbank); u.txt[1] = u.txt[2] = '-'; u.txt[3] = 0; t = u.txt; }
    } else if (u.xfer == 1) t = tx.pre ? t_snd : num('S', (int)udiv((unsigned)tx.at * 100, (unsigned)tx.bits + 1));
    else if (u.xfer == 2) t = rx.state == MDR_DATA ? num('R', rx.nrec) : t_rdy;
    else if (b_here()) t = b_shows();
    else t = u.write ? num('S', a.sel + 1) : num('P', E.pat + 1);
    ME(me_run(); t = me_show();)
    R_SHOWS(t, 1);
    return 0;
}

static void dr_open(void) {
    int i;
    if (!u.hooked) { H->mix_link(&dr_link); mi_hook(); u.hooked = 1; }
    for (i = 0; i < (int)sizeof u.led; i++) u.led[i] = 0;
    u.req = *REQ_PTR;
    *REQ_PTR = dr_request;
    u.write = 0; u.step = u.fxkey = u.mutekey = u.solokey = -1;
    u.recused = 1; u.bpmused = 1;                /* their releases, if they are held now, do nothing */
    u.bn = 0; u.xfer = 0; u.nticks = 0;
    bp.side = 0; bp.step = -1; bp.n = bp.hear = 0;
    bp.lofi = 1;
    if (!bp.note) { bp.note = 36; bp.base = 36; }  /* C2 */
    mi.page = 1;
    ME(me_open();)
}

#pragma GCC pop_options

/* ------------------------------------------------------------------ the card (background task) */

static void load(void) {
    int fd, n = 0, i;
    R_LOCK(14);
    fd = R_OPEN(dr_path, 1);
    if (fd >= 0) { n = R_READ(fd, &B, sizeof B); R_CLOSE(fd); }
    R_UNLOCK(14);
    if (n != (int)sizeof B || B.magic != DR_MAGIC || B.bpm < 60 || B.bpm > 240 || B.nchain > DR_CHAIN) copy(&B, &dr_kit, sizeof B);
    if (!B.nchain) { B.nchain = 1; B.chain[0] = 0; }
    if (B.swing > 11) B.swing = 0;
    if (B.level > 127) B.level = 127;
    for (i = 0; i < B.nchain; i++) B.chain[i] &= 15;
}

static void save(void) {
    int fd;
    R_LOCK(14);
    fd = R_CREATE(dr_path);
    if (fd >= 0) { R_WRITE(fd, &B, sizeof B); R_CLOSE(fd); }
    R_UNLOCK(14);
}

/* A bounce: the pattern (or the chain) as it plays, from its first step to its last, `bars` times round; it was already
   round once, so what still sounds at the end is in at the start, and it loops without a seam. A sound alone: until it
   is silent. As loud from a pad at level 127 as it is here. Through dr_fp, 32 frames at a time. */
#define SHORTEST 8192            /* frames, with silence after: 1.07's import refuses a sample of a few hundredths of a second */
static struct { short *w; int n, left, pre, at; u8 bar; struct dr_take *one; } bo;     /* one: the sound alone, or 0; at: its
                                                                                          frames so far */
/* One piece of 4 frames a call: the audio interrupt waits no longer than that, or a pad that plays would lose blocks. */
static void bounce_block(int x, int y) {
    float g = (float)(int)B.level * LOUD;
    int i, v;
    (void)x; (void)y;
    for (i = 0; i < 4; i++) buf[i] = 0.0f;
    bo.bar = E2.bar;
    de_render(&E2, buf, 1, g, -1);
    if (bo.one) { bo.at += 4; if (!de_active(&E2) && bo.at >= SHORTEST) bo.left = 0; }
    else if (E2.bar != bo.bar) {                                       /* this piece begins a bar */
        if (bo.pre) bo.pre = 0;
        else if (!--bo.left) return;
    }
    if (bo.pre) return;
    for (i = 0; i < 4; i++) {
        if (E2.bass.b) buf[i] = bend(buf[i]);
        v = (int)buf[i];
        if (bo.one && (v < 0 ? -v : v) > bo.one->peak) bo.one->peak = v < 0 ? -v : v;
        v = v > 32767 ? 32767 : v < -32768 ? -32768 : v;
        bo.w[bo.n++] = (short)v;
        if (bo.one) bo.one->loud += (unsigned)(v < 0 ? -v : v) >> 4;   /* as loud as the file is */
    }
}
/* Whether the bass is in the bounce: a note somewhere in the chain, and it isn't muted, or it is asked for alone. */
static int b_heard(void) {
    int i, k;
    if (u.bsound == 2) return 1;
    if (E.bass.mute & 1) return 0;
    for (i = 0; i < B.nchain; i++)
        for (k = 0; k < DR_STEPS; k++) if (BB.line[B.chain[i]].step[k].note) return 1;
    return 0;
}
/* pre: how many bars go by before the first that is kept. */
static void bounce_start(int pre, int y) {
    int n, last = B.nchain * u.bars;
    (void)y;
    de_init(&E2, &B);
    E2.dx = dx_kit; E2.mem = mem;
    E2.pat = E.pat;
    if (bo.one) {
        u8 pm[2];
        pm[0] = bo.one->pitch; pm[1] = bo.one->morph;
        bo.one->loud = 0; bo.one->peak = 0;
        de_sound(&E2, bo.one->key, bo.one->vel, pm, 3);
        de_hit(&E2, &E2.lane[bo.one->key & 3]);
        bo.pre = bo.at = 0; bo.left = 1;
        return;
    }
    if (b_heard()) {
        bl_init(&E2.bass, &BB, bv_kit);
        E2.bass.gain = LOUD;
        E2.bass.seed = a.clock * 0x9E3779B1u;    /* other chances each time */
        if (u.bsound == 2) E2.mute = 15;
    }
    de_start(&E2);
    for (n = last - pre; n < 0; ) n += last;     /* they are the end's: its patterns, and its chances */
    E2.bass.round = (u32)(n + 1); E2.bass.last = (u32)last;
    while (n >= B.nchain) n -= B.nchain;
    if (B.nchain > 1) { E2.chainpos = (u8)n; E2.pat = B.chain[n]; }
    bo.pre = 1; bo.left = last;
}

/* The 4-sample blocks of n bars after the first `pre`, as de_render counts them. */
static unsigned bars_blocks(int pre, int n) {
    unsigned frac = 1u << 20, inc = DE_INC(B.bpm), blocks = 0;
    int ticks = -1, from = DR_BAR * pre, to = from + DR_BAR * n;             /* tick 0 comes with the first block */
    for (;;) {
        frac += inc;
        ticks += (int)(frac >> 20);
        frac &= 0xFFFFF;
        if (ticks >= to) return blocks;
        if (ticks >= from) blocks++;
    }
}

#ifdef DRUMS_MEASURE             /* how long a piece of a bounce keeps interrupts out, over two bars */
static void me_bounce(void) {
    static short w[FRAMES];
    unsigned t;
    unsigned short from;
    E.pat = 1; B.nchain = 1; B.chain[0] = 1; bo.one = 0; u.bars = 1;
    dr_fp(bounce_start, 1, 0);
    for (bo.w = w; bo.left; ) {
        bo.n = 0;
        from = ME_NOW();
        dr_fp(bounce_block, 0, 0);
        t = (unsigned short)(ME_NOW() - from);
        if (t > me.bounce) me.bounce = t;
    }
}
#endif

static void put32le(u8 *p, unsigned v) { p[0] = (u8)v; p[1] = (u8)(v >> 8); p[2] = (u8)(v >> 16); p[3] = (u8)(v >> 24); }
static const u8 wav_head[44] = { 'R','I','F','F', 0,0,0,0, 'W','A','V','E', 'f','m','t',' ', 16,0,0,0, 1,0, 1,0,
                                   0x44,0xAC,0,0, 0x88,0x58,1,0, 2,0, 16,0, 'd','a','t','a', 0,0,0,0 };
/* Of the pattern (one 0) or a sound; without writing it, only what one says of it. 0, or -1. */
static int bounce(struct dr_take *one, int write) {
    static short w[WAV_BUF / 2];
    static u8 hd[44];
    unsigned total = 0;
    int fd, i, pass;
    bo.one = one;
    /* The length goes in the header, and 1.07's file calls have no way back to it: a pattern's is counted from the tempo,
       a sound alone is made twice, the first time only to see how long it is. */
    total = one ? one->frames * 2 : bars_blocks(1, B.nchain * u.bars) * 8;
    for (pass = total ? 1 : 0; pass < 1 + write; pass++) {
        if (pass) {
            copy(hd, wav_head, 44);
            put32le(hd + 4, 36 + total); put32le(hd + 40, total);
            R_LOCK(14);
            fd = R_CREATE(wav_path);
            if (fd < 0) { R_UNLOCK(14); return -1; }
            i = R_WRITE(fd, hd, 44);
            R_UNLOCK(14);
            if (i != 44) { R_CLOSE(fd); return -1; }
        } else fd = -1;
        bo.w = w; bo.n = 0;
        dr_fp(bounce_start, 1, 0);
        while (bo.left) {
            dr_fp(bounce_block, 0, 0);
            if (bo.n > WAV_BUF / 2 - FRAMES || !bo.left) {
                if (!pass) total += (unsigned)bo.n * 2;
                else {
                    for (i = 0; i < bo.n; i++) w[i] = (short)((unsigned)(unsigned short)w[i] >> 8 | (unsigned)(unsigned short)w[i] << 8);
                    R_LOCK(14);
                    i = R_WRITE(fd, w, bo.n * 2);
                    R_UNLOCK(14);
                    if (i != bo.n * 2) { R_CLOSE(fd); return -1; }
                }
                bo.n = 0;
            }
        }
    }
    if (one) one->frames = total >> 1;
    if (!write) return 0;
    R_LOCK(14);
    R_CLOSE(fd);
    R_UNLOCK(14);
    return 0;
}

/* The pattern through the effect that is on: capture.h. The bounce's error, 0 fine. */
static int cap_quiet(void) {                     /* until all is quiet, 4 s at most; how loud it is still */
    int i, m, was = 0x7FFFFFFF;
    for (i = 0; i < 40; i++) {
        cap.peak = 0;
        R_DELAY(100);
        m = cap.peak;
        if (m < 32 || (i > 20 && m >= was)) break;                     /* an effect that hisses stays as it is */
        was = m;
    }
    return m;
}
static int cap_delay(void) {                     /* in frames, -1 if it can't be told */
    int noise = cap_quiet(), late;
    for (cap.click = 64; cap.click <= 4096; cap.click <<= 2) {         /* 8 times that, played */
        cap.on = CAP_CLICK;
        R_DELAY(120);
        late = cap.at - (int)cap.first;
        if (cap.on == CAP_WAIT && cap.peak > 4 * noise + 128 && late >= 0 && late < CAP_SEEK) return late;
    }
    return -1;
}
static int capture(void) {
    static u8 hd[44];
    int fd, i, n, late, pre, err = BE_LOST;
    short *w;
    if (!(cap.ring = R_MALLOC(CAP_RING * 4 + CAP_DRY * 2))) return BE_FULL;
    cap.dry = cap.ring + CAP_RING * 2;
    for (i = 0; i < 150 && (de_active(&E) || bv_active(&E.bass.v)); i++) R_DELAY(20);
    for (i = 0; i < 120; i++) R_STOPPAD(i);
    cap.quit = cap.lost = 0;
    cap.clock = cap.got = cap.took = cap.made = cap.used = 0;
    R_FXSET(4, 2);
    cap.on = CAP_HEAR;
    R_DELAY(100);
    late = cap_delay();
    if (late < 0) goto out;
    for (pre = 0, i = B.bpm; i > 0; i -= 60) pre++;                    /* 4 s before it: the effect's own tail is in */
    late += (int)bars_blocks(0, pre) * 4;
    cap.total = bars_blocks(pre, B.nchain * u.bars) * 4;
    copy(hd, wav_head, 44);
    hd[22] = 2; hd[32] = 4;                      /* stereo */
    put32le(hd + 28, 44100 * 4);
    put32le(hd + 4, 36 + cap.total * 4); put32le(hd + 40, cap.total * 4);
    err = BE_FULL;
    R_LOCK(14);
    fd = R_CREATE(wav_path);
    n = fd < 0 ? 0 : R_WRITE(fd, hd, 44);
    R_UNLOCK(14);
    if (fd < 0) goto out;
    if (n != 44) goto end;
    bo.one = 0;
    dr_fp(bounce_start, pre, 0);
    cap_fill(CAP_DRY / 4);
    cap.on = CAP_HEAR;
    n = (int)cap.clock;
    while ((int)cap.clock == n) ;                /* a block just went by: there is time to say when it starts */
    cap.first = cap.clock + (unsigned)late;
    cap.on = CAP_PLAY;
    while (cap.took < cap.total) {
        err = cap.lost ? BE_LOST : BE_QUIT;
        if (cap.lost || cap.quit) goto end;
        cap_fill(256);
        n = (int)(cap.got - cap.took);
        if (n < 4096 && cap.got < cap.total) {
            if (cap.made - cap.used >= CAP_DRY / 2) R_DELAY(10);       /* enough ahead for CANCEL to be read */
            continue;
        }
        i = (int)(cap.took & (CAP_RING - 1));
        if (n > 4096) n = 4096;
        if (n > CAP_RING - i) n = CAP_RING - i;
        w = cap.ring + i * 2;
        for (i = 0; i < n * 2; i++) w[i] = (short)((unsigned)(unsigned short)w[i] >> 8 | (unsigned)(unsigned short)w[i] << 8);
        R_LOCK(14);
        i = R_WRITE(fd, w, n * 4);
        R_UNLOCK(14);
        err = BE_FULL;
        if (i != n * 4) goto end;
        cap.took += (unsigned)n;
    }
    err = 0;
end:
    R_LOCK(14);
    R_CLOSE(fd);
    R_UNLOCK(14);
out:
    cap.on = CAP_OFF;
    R_FXSET(4, 0);
    R_FREE(cap.ring);
    return err;
}

/* What the page asked for. */
static void bounce_page(void) {
    struct dr_take t;
    t.key = a.sel; t.pitch = B.knob[a.sel][0]; t.morph = B.knob[a.sel][1]; t.vel = 64; t.frames = 0;
    u.err = u.bsound != 1 && R_FXGET(1) ? capture() : bounce(u.bsound == 1 ? &t : 0, 1);
}

/* The sections' loops of noise, once the page was opened: about 40 ms of each 100 ms tick until all are made, each call a
   few microseconds with interrupts out. The memory is 1.07's heap's, kept: a sound that gets none plays as the bank has
   it. */
static struct { struct px p; void *room; struct ps_ready *r; int next, busy, done; } mk;
static void mk_begin(int s, int side) { px_begin(&mk.p, dx_kit[s][side].ps, mk.room, mk.r, DX_SEED(s, side)); }
static void mk_step(int x, int y) {
    (void)x; (void)y;
    if (!mk.busy) { mk_begin(mk.next >> 1, mk.next & 1); mk.busy = 1; }
    else if (px_step(&mk.p)) mk.busy = 2;
}
static void make_loops(void) {
    const struct ps_sound *s;
    int n;
    if (mk.done || !u.hooked || a.sending || a.receiving) return;
    if (!mk.room && !(mk.room = R_MALLOC(8192 * 8))) { mk.done = 1; return; }
    for (n = 0; n < 1000; n++) {
        while (!mk.busy) {
            if (mk.next == DR_SOUNDS * 2) { R_FREE(mk.room); mk.done = 1; return; }
            s = dx_kit[mk.next >> 1][mk.next & 1].ps;
            if (s && (mk.r = R_MALLOC(PX_SIZE(s)))) break;
            mk.next++;
        }
        dr_fp(mk_step, 0, 0);
        if (mk.busy == 2) {
            struct dx_mem *m = &mem[mk.next >> 1][mk.next & 1];
            m->loops = (const short *)(mk.r + 1);
            *(const struct ps_ready *volatile *)&m->ready = mk.r;
            a.made = 1;
            mk.busy = 0;
            mk.next++;
        }
    }
}

static void dr_tick(int ms) {
    make_loops();
    ME(me_save(); return;)
    if (u.bn == 3) { bounce_page(); u.bn = 4; }
    if (u.dirty && (u.dirty += ms) > DR_QUIET && R_CARDOK()) {
        u.dirty = 0;                             /* a change made while writing is written next time */
        save();
    }
    if (bp.dirty && (bp.dirty += ms) > DR_QUIET && R_CARDOK()) { bp.dirty = 0; b_save(); }
}

static void init_fp(int x, int y) { (void)x; (void)y; de_init(&E, &B); E.dx = dx_kit; E.mem = mem; E.pat = B.chain[0]; bl_init(&E.bass, &BB, bv_kit); E.bass.gain = UNIT; }

/* What drums.ld puts in the on-chip RAM: the code and constants from the end of the file, the rest cleared. The CPU
   doesn't cache that RAM: nothing to purge. */
extern unsigned fast_image[], fast_start[], fast_end[], fast_bss[], fast_bss_end[];
static void fast_load(void) {
    volatile unsigned *d = fast_start;
    const unsigned *s = fast_image;
    while (d < fast_end) *d++ = *s++;
    for (d = fast_bss; d < fast_bss_end; ) *d++ = 0;
}

static int dr_init(const struct host *h) {
    if (u.hooked) H->mix_unlink(&dr_link);       /* after a Backup Load: silent meanwhile */
    mi.clock.on = mi.arm = 0;
    mi.at = 0;
    fast_load();                                 /* first: the FPU's stack is there too */
    H = h;
    load();
    b_load();
    dr_fp(init_fp, 0, 0);
    a.step = -1;
    if (u.hooked) H->mix_link(&dr_link);
    ME(me_init();)
    return 0;
}

/* ------------------------------------------------------------------ for the generator and the conversion (api.h) */

static void api_use(const struct dr_bank *b) { *(const struct dr_bank *volatile *)&E.b = b ? b : &B; E.bass.mute = (u8)((E.bass.mute & 1) | (b ? 2 : 0)); put(C_TOUCH, 255, 0); }
static void api_play(int on) { put(on ? C_PLAY : C_STOP, 0, 0); }
static void api_hit(int k) { hit(k, 64); }
static void api_touch(int k) { put(C_TOUCH, k < 0 ? 255 : k, 0); }
static void api_rechain(int pat) { put(C_PATTERN, pat + 1, 0); }
static int api_playing(void) { return E.playing; }
static int api_pattern(void) { return E.pat & 15; }
static int api_sounds(int k) { return E.lane[k & 3].snd == k && de_sounds(&E, k & 3); }
static unsigned api_clock(void) { return a.clock; }
static void api_keep(const struct dr_bank *b, int chain) {
    u8 n = B.nchain, ch = B.midi;
    copy(&B, b, chain ? (int)sizeof B : (int)sizeof B - DR_CHAIN);
    if (!chain) B.nchain = n;
    B.midi = ch;
    put(C_TOUCH, 255, 0);
    changed();
}
static int api_sample(struct dr_take *t, const char **file) {
    if (!mk.done) return 1;                      /* some would play without their partials */
    if (file) *file = wav_path;
    else t->frames = 0;
    return bounce(t, file != 0);
}
static const struct drums_api api = { &B, api_use, api_play, api_hit, api_touch, api_rechain, api_playing, api_pattern,
                                      api_sounds, api_clock, api_keep, api_sample };

PLUGIN_API(dr_init, dr_open, dr_event, dr_refresh, dr_tick, &api);
