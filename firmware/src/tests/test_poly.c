/* Host test: chromatic POL banks (test build B: polyphony from the panel pads). extra.c is compiled for the PC against
   a model of Roland's voice slots as traced in docs/DEV_NOTES.md ("Chromatic poly"): 12 hardware channels in 32-byte
   slots kept in lists (0 free, 3 playing, 7 stopping, 8 waiting for the hardware), a stereo pad taking two, play_pad
   (stop the pad's voices, a loop pad pressed again only stops, then allocate, stealing when full, and start), its
   tail without the stop (playns_stub), the voice start rendering the first block through vari_fill's speed and
   calling vstart_stub's hook, Roland's stop / release by pad, the pad LEDs and the play mask. The model is what the
   firmware does as traced; it is not the hardware. */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <math.h>
static int prm[64], patt = 1200; static const char *shs = 0; static char shbuf[8];
static int mock_cur = 26, mock_bank = 2, mock_midich = 0;
static int g(int id, int pad) { if (id == 52) return mock_cur; if (id == 53) return mock_bank; if (id == 2) return mock_midich; return prm[id]; }
static int dv(int a, int b) { return a / b; }
static int pt(void) { return patt * 10; }
static void sn(int n) { shs = 0; }
static void ss(const char *s, int f) { shs = s; strncpy(shbuf, (unsigned long)s >= 0x0C080000 && (unsigned long)s < 0x0C140000 ? "(rol)" : s, 7); }
#define R_GET g
#define R_DIV dv
#define R_SHOWN sn
#define R_SHOWS ss
static short knobs[3];
#define KNOBPOS knobs
#define R_TEMPO pt
#define DEV
#define SECT(x)
#define CAVE
#define PERSIST
#define section(x) unused
static unsigned char padinfo[120 * 32];
#define PADINFO ((const unsigned char *)padinfo)
static void lk(int n) {}
static int cr(const char *p) { return -1; }
static int op(const char *p, int m) { return -1; }
static int rd(int f, void *b, int n) { return 0; }
static int wr(int f, const void *b, int n) { return n; }
static void cl(int f) {} static int cardok(void) { return 1; }
#define R_LOCK lk
#define R_UNLOCK lk
#define R_CREATE cr
#define R_OPEN op
#define R_READ rd
#define R_WRITE wr
#define R_CLOSE cl
#define R_CARDOK cardok
static short mock_q[2];                                  /* Roland's block queue: write index, read index */
#define BLKQ mock_q
#define MOCK_VOICES                                      /* this file models Roland's voices itself */
#include "mock_chr.h"

/* ---- Roland's voice slots (0x0CCB7B14) */
static unsigned char slots[12][32];
static unsigned char voiceobj[12][24];                   /* voice objects (0x0CCAE0C8): only their addresses matter */
static signed char curv = -1;                            /* "current voice" byte 0x0CCB7AAA */
static int seq, fills_ok = 1;
#define S_PAD(s) (*(short *)((s) + 12))
#define S_SEQ(s) (*(short *)((s) + 28))
static int feeder[12][32];                               /* +24 voice index, +28 pad */
static unsigned attack[12];                              /* speed of each voice's first block */
static int vstops[12], led[120], ledoffs[120], refused;
/* Roland's player objects (voice object +8): +1 voice index, +12 the sample ended, +120 rendered blocks not yet played,
   +125 the block the next queued fill renders, +82116 blocks in the ring (4; 5 while sampling). The voice start
   0x0C0963AC renders blocks 1..2, puts the voice on, then renders 3..4 (5) unless the sample ended; it counts a block in
   +120 before it asks for it, all but the first. The queued fill 0x0C096F2C renders block +125 and counts it after.
   Each block 4096 frames, made by the fill wrapper (step_fill -> pol_fill -> pan_fill -> vari_fill) from a feeder whose
   source is a counter. */
static unsigned char players[12][82128];
#define P_I(v, o) (*(int *)(players[v] + (o)))
static int nblocks = 4, srclen = 1 << 22, bq[4096], nbq, blkcur[12][8];
static short blk[12][8][4096], blkR[4096];
int step_fill(void *obj, short *L, short *R, int *flag, int *frames, int (*orig)(void *, short *, short *, int *, int *));
static char steps[64];                                   /* a start's steps: 1..5 a block made, o the voice on, r the second card buffer loaded, q a block queued */
static void m_step(char c) { int n = strlen(steps); if (n < 62) { steps[n] = c; steps[n + 1] = 0; } }
static int m_src(void *o, short *L, short *R, int *flag, int *frames) {   /* Roland's fill: the next frames of the source */
  int *f = o, n = *frames, i;
  for (i = 0; i < n && f[16 / 4] < srclen; i++) { L[i] = R[i] = (short)(f[16 / 4] * 7 + 3); f[16 / 4]++; }
  if (i < n) { *frames = i; return 0; }
  return 1;
}
static void m_block(int v, int b) {                      /* render block b of voice v */
  int fl = 0, fr = 4096;
  int at = feeder[v][16 / 4];
  if (!step_fill(feeder[v], blk[v][b], blkR, &fl, &fr, m_src)) P_I(v, 12) = 1;   /* the fill stubs' */
  if (feeder[v][16 / 4] != at) m_step((char)('1' + b));
  blkcur[v][b] = feeder[v][16 / 4];
}
static void m_start(int v) {                             /* 0x0C0963AC */
  P_I(v, 12) = 0; P_I(v, 120) = 0; players[v][125] = 0; P_I(v, 82116) = nblocks; players[v][1] = (unsigned char)v;
  feeder[v][16 / 4] = 0; memset(blk[v], 0, sizeof blk[v]);
  P_I(v, 84) = 0; steps[0] = 0;
  for (int b = 0; b < nblocks; b++) {
    if (b == 2) { P_I(v, 84) = 1; m_step('o'); }         /* the voice is on */
    if (b && P_I(v, 12) == 1) { if (b < 2) continue; break; }   /* the next ones only while the sample goes on */
    if (b) P_I(v, 120)++;
    m_block(v, b);
  }
  players[v][125] = 0;
}
static void m_bqueue(int v) { bq[nbq++] = v; m_step('q'); }           /* 0x0C094B3C: a block fill for the voice, event 2048 */
static void m_runq(void);
static void m_mkblock(void *pl) {                        /* 0x0C096F2C */
  int v = (int)(((unsigned char (*)[82128])pl) - players), b = players[v][125];
  if (P_I(v, 12) == 1) return;
  m_block(v, b); P_I(v, 120)++; players[v][125] = (unsigned char)((b + 1) % P_I(v, 82116));
}
static void m_runq(void) {                               /* the sample task's next pass: 0x0C094DF4 -> 0x0C096F2C */
  for (int i = 0; i < nbq; i++) m_mkblock(players[bq[i]]);
  nbq = 0;
}
static int refills; static int m_refill(void *f) { refills++; m_step('r'); return 1; }
#define R_REFILL  m_refill
#define R_MKBLOCK m_mkblock
#define R_QBLOCK  m_bqueue
int step_start(int ch, int pad, void *fd, unsigned ret);
static unsigned chr_vratio(int pad, int v, unsigned r);
unsigned pad_ratio(int pad);
static void m_lmove(void *s, int list) { ((unsigned char *)s)[15] = (unsigned char)list; }
static void m_sreset(void *s) { unsigned char *t = s; S_PAD(t) = -1; t[20] = 0; t[22] = 0; S_SEQ(t) = -1; }
static void m_vstop(void *vo, int pad, int how) { vstops[((unsigned char (*)[24])vo) - voiceobj]++; }
static void m_vfree(int n) { for (int i = 0; i < 12; i++) if (slots[i][15] == 7) { slots[i][15] = 8; slots[i][17] = 4; } }
static void m_vfree2(void) { for (int i = 0; i < 12; i++) if (slots[i][15] == 8) { slots[i][15] = 0; slots[i][17] = 0; } }
static void m_led(int pad, int on) { led[pad] = on; if (!on) ledoffs[pad]++; }   /* Roland's pad LED 0x0C095348 */
void chr_padled(int pad, int on, void (*orig)(int, int));   /* its two callers reach it through our hook (padled_stub) */
static int m_playing(int pad) { for (int i = 0; i < 12; i++) if (slots[i][15] == 3 && S_PAD(slots[i]) == pad) return 1; return 0; }
static void m_stopvoice(int v, int how) {                /* every slot of voice v: Roland's per-slot stop steps */
  for (int i = 0; i < 12; i++) { unsigned char *s = slots[i];
    if (s[15] == 3 && s[23] == v) { if (!s[22]) m_vstop(voiceobj[v], S_PAD(s), how); m_lmove(s, 7); m_sreset(s); if (curv == s[14]) curv = -1; } }
}
static void m_stop(int pad, int how) {                   /* Roland's stop 0x0C084400: every voice of the pad, then its LED */
  if (!m_playing(pad)) return;
  for (int i = 0; i < 12; i++) if (slots[i][15] == 3 && S_PAD(slots[i]) == pad) m_stopvoice(slots[i][23], how);
  chr_padled(pad, 0, m_led);
}
static int nfree(void) { int n = 0; for (int i = 0; i < 12; i++) if (slots[i][15] == 0 || slots[i][15] == 8) n++; return n; }
static int steal(int n) {                                /* 0x0C0846E0: the oldest voice of the softest band, never the newest */
  int active = 0, newest = -1;
  for (int i = 0; i < 12; i++) if (slots[i][15] == 3) { active++; if (S_SEQ(slots[i]) > newest) newest = S_SEQ(slots[i]); }
  if (n > active) return 0;
  while (n > 0) { int pick = -1;
    for (int i = 0; i < 12; i++) { unsigned char *s = slots[i];
      if (s[15] != 3 || s[22] || S_SEQ(s) == newest) continue;
      if (pick < 0 || (s[20] & 0x60) < (slots[pick][20] & 0x60) || ((s[20] & 0x60) == (slots[pick][20] & 0x60) && S_SEQ(s) < S_SEQ(slots[pick]))) pick = i; }
    if (pick < 0) return 0;
    int v = slots[pick][23], k = 0; for (int i = 0; i < 12; i++) if (slots[i][15] == 3 && slots[i][23] == v) k++;
    m_stopvoice(v, 1); n -= k; }
  return 1;
}
static int chunks[120];                                  /* each pad's card pieces after its head (feeder +8); above 2 the second
                                                            card buffer is still to load at a start (+48) */
static int lastpad = -1;                                 /* Roland's last pad 0x0C131B4C: play_pad's panel starts */
/* While the sampler runs its mode word 0x0CC1CB6C is non-zero: play_pad (0x0C084A20) reads it through its literal
   0x0C084A44 (Roland's getter 0x0C08F4F4, hooked: smpmode_stub -> chr_smpmode) and then refuses a pad that has a
   slot in state 1 / 2 (0x0C08464C). */
static int smp_mode, smp_gets;
static int m_smpget(void *o) { smp_gets++; return *(int *)o; }
int chr_smpmode(void *obj, int (*orig)(void *));
static int pad_busy(int pad) { for (int i = 0; i < 12; i++) if (S_PAD(slots[i]) == pad && (slots[i][17] == 1 || slots[i][17] == 2) && slots[i][15] == 3) return 1; return 0; }
static int headvel[120];                                 /* the velocity byte in each pad's head buffer (+1): the voice start
                                                            writes it (0x0C094010), Roland's mixer scales every voice of the
                                                            pad by it, linearly (0x0C092A88, 0x0C093000) */
static int m_tail(int kind, int pad, int vel) {          /* play_pad from 0x0C0849E2 on */
  const unsigned char *e = padinfo + pad * 32; int ch = e[22], lack, v = -1;
  if (chr_smpmode(&smp_mode, m_smpget) && pad_busy(pad)) { refused++; return 0; }
  lack = ch - nfree();
  if (lack > 0 && !steal(lack)) { refused++; return 0; }
  m_vfree(7); m_vfree2(); seq++;
  for (int c = 0; c < ch; c++) for (int i = 0; i < 12; i++) if (slots[i][15] == 0) { unsigned char *s = slots[i];
      if (v < 0) v = i; s[14] = (unsigned char)i; s[15] = 3; s[16] = (unsigned char)kind; s[17] = 2; S_PAD(s) = (short)pad; s[20] = (unsigned char)vel; s[22] = (unsigned char)c; s[23] = (unsigned char)v; S_SEQ(s) = (short)seq; break; }
  feeder[v][24 / 4] = v; feeder[v][28 / 4] = pad; curv = (signed char)v; headvel[pad] = vel;
  feeder[v][8 / 4] = chunks[pad]; feeder[v][48 / 4] = chunks[pad] > 2;
  step_start(ch, pad, feeder[v], 0x0C094050u);           /* voice start: vstart_stub's hook, then the first blocks */
  m_start(v);
  attack[v] = chr_vratio(pad, v, pad_ratio(pad));
  chr_padled(pad, 1, m_led);
  if (kind == 6) lastpad = pad;
  return 1;
}
static int m_playpad(int kind, int pad, int vel) {       /* play_pad 0x0C084974 */
  const unsigned char *e = padinfo + pad * 32;
  if (pad < 0 || pad >= 120 || *(const unsigned *)e == *(const unsigned *)(e + 4)) return 0;
  if (m_playing(pad)) { m_stop(pad, 0); m_vfree(7); m_vfree2(); if (!e[19] && e[18] == 1) return 1; }
  return m_tail(kind, pad, vel);
}
static int m_playns(int kind, int pad, int vel) { return m_tail(kind, pad, vel); }    /* playns_stub */
static int relpad = -2;                                   /* the pad last released (Roland's) */
static void m_relpad(int pad) { relpad = pad; if (padinfo[pad * 32 + 19]) { m_stop(pad, 1); m_vfree(7); m_vfree2(); } }   /* 0x0C084B48 */
static int kstops;                                       /* Roland's stop of the pads of one kind 0x0C083F3C (sample task
                                                            command 8; a pattern's stop posts it with kind 2): each slot
                                                            with a pad and that kind stops its whole pad (0x0C084B74 =
                                                            0x0C084400(pad, 1)), then the stopping lists' upkeep */
static void m_kstop(int kind) {
  kstops++;
  for (int i = 0; i < 12; i++) if (S_PAD(slots[i]) != -1 && slots[i][16] == kind) m_stop(S_PAD(slots[i]), 1);
  m_vfree(7); m_vfree2();
}
static unsigned m_pmask(int b) { unsigned m = 0; for (int i = 0; i < 12; i++) { int p = S_PAD(slots[i]); if (slots[i][15] == 3 && p >= 12 * b && p < 12 * b + 12) m |= 1u << (p - 12 * b); } return m; }
static void m_restart(int v, unsigned ret) {             /* a loop restart (0x0C094130 / 0x0C0941F4): the same voice starts again */
  int pad = feeder[v][28 / 4]; step_start(padinfo[pad * 32 + 22], pad, feeder[v], ret); attack[v] = chr_vratio(pad, v, pad_ratio(pad)); }
static int seeks, seek_h, seek_off, fcur[100];          /* the card: each handle's file position */
static int m_seek(int h, int off, int a, int w) { seeks++; seek_h = h; seek_off = off; fcur[h] = off; return 0; }
#undef R_PLAYPAD
#undef R_PLAYING
#undef R_STOPPAD
#undef R_VFREE
#undef R_VFREE2
#undef R_RELPAD
#undef R_PMASK
#define R_PLAYPAD m_playpad
#define R_PLAYNS  m_playns
#define R_PLAYING m_playing
#define R_STOPPAD m_stop
#define R_VFREE   m_vfree
#define R_VFREE2  m_vfree2
#define R_RELPAD  m_relpad
#define R_PMASK   m_pmask
#define R_VSTOP   m_vstop
#define R_LMOVE   m_lmove
#define R_SRESET  m_sreset
#define R_PADLED  m_led
#define R_SEEK    m_seek
#define SLOTS     ((unsigned char *)slots)
static int evsets, evtask, evbits;                       /* Roland's event set 0x0C0EE780(task, bits) */
static void m_evset(int task, int bits) { evsets++; evtask = task; evbits = bits; }
#define R_EVSET   m_evset
#define VOICES    ((unsigned char *)voiceobj)
#define CURV      (&curv)
#include "extra.c"
#include "ratio.c"
static unsigned mock_ratio_now(int pad) { return chr_ratio(pad, pad_ratio(pad)); }

static int fails = 0;
#define CHECK(c, what) do { int ok_ = (c); printf("%s: %s\n", ok_ ? "ok  " : "FAIL", what); if (!ok_) fails++; } while (0)
static int near(unsigned r, double semis) { return r && fabs(1200 * log2(r / (65536 * pow(2, semis / 12.0)))) < 0.1; }
static struct page tp;
static int edit_ev(int type, int id, int val) { struct event e = { type, (unsigned char)id, (signed char)val }; mock_page[0] = VT_EDIT; return vari_ev(&tp, &e); }
static int pev_orig(void *page, struct event *e) { return 0; }
static void play_btn(int id, int val) { struct event e = { 0, (unsigned char)id, (signed char)val }; mock_page[0] = VT_PLAY; chr_page_event(0, &e, pev_orig); }
static void open_menu(int curpad) { mock_cur = curpad; mock_shift = 1; play_btn(40, 1); mock_shift = 0; tp.mode = 5; mock_page[0] = VT_EDIT; vari_display(&tp); }
static void menu_done(void) { edit_ev(0, 40, 1); mock_page[0] = VT_PLAY; }
static void sample(int pad, int ch, int gate, int loop) {
  unsigned char *e = padinfo + pad * 32; unsigned *w = (unsigned *)e;
  w[0] = 512; w[1] = 40000 + pad; e[18] = (unsigned char)loop; e[19] = (unsigned char)gate; e[22] = (unsigned char)ch; mock_loaded[pad] = 1; }
/* ---- the panel, through Roland's HOLD layer (0x0C0F1818): press, release; HOLD latches keys with GATE on */
static int hold_on;
static int hg(int id, int pad) { return id == 38 ? padinfo[pad * 32 + 19] : g(id, pad); }   /* R_GET(38 = GATE) */
static void pressv(int pad, int vel) {
  m_runq();                                              /* the sample task's next pass: queued block fills first */
  if (mock_holdst[pad] == 3) { mock_holdst[pad] = 0; chr_release(pad); return; }   /* a latched pad pressed: its release */
  if (chr_holdget(38, pad, hg) == 1) mock_holdst[pad] = hold_on ? 2 : 1;
  chr_request(REQOBJ, K_PANEL, pad, vel); }
static void press(int pad) { pressv(pad, 100); }
static void release(int pad) { if (mock_holdst[pad] == 2) { mock_holdst[pad] = 3; return; } mock_holdst[pad] = 0; chr_release(pad); }
static void release_all(void) {                          /* 0x0C0F1E94: latched pads with no voice let go, GATE off ones too */
  for (int b = 0; b < 10; b++) { unsigned m = chr_playmask(b);
    for (int n = 0; n < 12; n++) { int p = 12 * b + n; if (mock_holdst[p] < 2) continue;
      if (!(m >> n & 1) || chr_holdget(38, p, hg) != 1) { mock_holdst[p] = 0; chr_release(p); } } } }
static int nvoices(int pad) { int n = 0; for (int i = 0; i < 12; i++) if (slots[i][15] == 3 && S_PAD(slots[i]) == pad && !slots[i][22]) n++; return n; }
static int voice_at(int pad, double semis) { for (int v = 0; v < 12; v++) if (slots[v][15] == 3 && S_PAD(slots[v]) == pad && !slots[v][22] && near(chr_vratio(pad, v, pad_ratio(pad)), semis)) return v; return -1; }
static int sounding(int pad, double semis) { return voice_at(pad, semis) >= 0; }
static int kind_of(int pad, double semis) { int v = voice_at(pad, semis); return v < 0 ? -1 : slots[v][16]; }   /* who started it */
static int orig_notes; static int orig_note(unsigned char *ev) {   /* Roland's note handler 0x0C089330 */
  orig_notes++;
  if (ev[1] == 6 && ev[0] == 45 && lastpad >= 0) {     /* SUB PAD: the last pad again (0x0C0892AC), its release */
    if (ev[3] == 255) chr_release(lastpad); else chr_request(REQOBJ, K_PANEL, lastpad, ev[3]); }
  if (ev[1] == K_PTN && ev[2] < 2 && ev[0] >= 47 && ev[0] < 107) {   /* a pattern's pad: played, or let go */
    int pad = ev[0] - 47 + 60 * ev[2];
    if (ev[3] == 255) chr_release(pad); else chr_request(REQOBJ, K_PTN, pad, ev[3]); }
  return 0; }
static void subpad(int on) { unsigned char ev[4] = { 45, 6, 0, (unsigned char)(on ? 100 : 255) }; m_runq(); chr_note(ev, orig_note); }
static void midi(int ch, int n, int vel) { unsigned char ev[4] = { (unsigned char)n, 3, (unsigned char)ch, (unsigned char)vel }; m_runq(); chr_note(ev, orig_note); }
/* A pattern's note on pad, its record's byte 3 (x) in the event's byte 4 (the patch at 0x0C0BBC54). */
static int at0(int v) { return v < 0 ? 0 : v; }
static void ptn(int pad, int vel, int x) { unsigned char ev[16] = { (unsigned char)(47 + pad % 60), K_PTN, (unsigned char)(pad / 60), (unsigned char)vel, (unsigned char)x }; m_runq(); chr_note(ev, orig_note); }
/* The semitones byte 3 stands for (.scratch/step-pitch: 104..128, 230..241, 242..253); 99: no pitch. */
static int semis_of(int x) { return x >= 104 && x <= 128 ? x - 116 : x >= 230 && x <= 241 ? x - 254 : x >= 242 && x <= 253 ? x - 229 : 99; }
static int byte_of(int k) { return k < -12 ? k + 254 : k > 12 ? k + 229 : k + 116; }
static void step_pitch_tests(void);
static unsigned lit_keys(void) { unsigned m = 0; for (int k = 0; k < 12; k++) if (led[24 + k]) m |= 1u << k; return m; }   /* bank C's */
static unsigned want_keys(void) {                        /* of each voice of the source playing: its note's key, if one of the 12 shown */
  unsigned m = 0;
  for (int i = 0; i < 12; i++) { unsigned char *sl = slots[i]; int p, k;
    if (sl[15] != 3 || S_PAD(sl) != 26) continue;
    p = POL(2) ? (chr_pv[sl[23]].pad == 27 ? chr_pv[sl[23]].pitch : 0) : chr_st.cur[2];
    k = (p ? p - S0 : 0) - 12 * ((chr_tab.b[2].mode & 7) - 2);
    if (k >= 0 && k < 12) m |= 1u << k; }
  return m;
}
static unsigned m_shown(void) { return m_pmask(mock_bank); }   /* Roland's 0x0C085220: the bank shown */
static void silence(void) { for (int i = 0; i < 12; i++) { slots[i][15] = 0; slots[i][17] = 0; S_PAD(slots[i]) = -1; } memset(mock_holdst, 0, sizeof mock_holdst); memset(led, 0, sizeof led); }
static void set_mode(int mon_pol) { open_menu(26); edit_ev(1, 1, mon_pol); menu_done(); }   /* CTRL 2: 64 MON, 127 POL */
static void set_oct(int knob) { open_menu(26); edit_ev(1, 2, knob); menu_done(); }

int main(void) {
  chr_st.ram = 1;
  for (int i = 0; i < 12; i++) { slots[i][14] = (unsigned char)i; S_PAD(slots[i]) = -1; *(unsigned char **)(voiceobj[i] + 8) = players[i]; }
  sample(26, 1, 1, 0); sample(50, 2, 1, 0); sample(70, 2, 1, 0); sample(13, 1, 1, 0);
  /* bank C, source C3 (pad 26, mono, GATE on): POL */
  open_menu(26); edit_ev(1, 1, 127); menu_done();
  CHECK(chr_tab.b[2].src == 27 && (chr_tab.b[2].mode & 8), "(bank C chromatic, POL, source C3)");
  /* ---- chords */
  press(24); press(28); press(31);
  CHECK(nvoices(26) == 3 && sounding(26, 0) && sounding(26, 4) && sounding(26, 7), "a chord from three keys: three voices of the source, each at its own pitch");
  { int v0 = voice_at(26, 0), v4 = voice_at(26, 4), v7 = voice_at(26, 7);
    CHECK(near(attack[v0], 0) && near(attack[v4], 4) && near(attack[v7], 7), "  each note's first block already at its pitch (tagged before the start renders)"); }
  CHECK(led[24] == 1 && led[28] == 1 && led[31] == 1 && !led[26], "  each note's own key lit, not the source");
  release(28);
  CHECK(nvoices(26) == 2 && sounding(26, 0) && sounding(26, 7) && !sounding(26, 4), "release (GATE on): only that key's note stops");
  CHECK(!led[28] && led[24] == 1 && led[31] == 1, "  its key goes dark, the others stay lit");
  release(24); release(31);
  CHECK(nvoices(26) == 0 && !led[24] && !led[31] && !led[26], "the last notes released: every key dark");
  /* ---- the pad lights (pattern notes, build B): the key of each sounding note, at the octave shown */
  press(24); set_oct(100);                                 /* octave +1: the note sounding is below the 12 keys now */
  CHECK(nvoices(26) == 1 && !led[24] && !led[26], "the octave changed under a note: no key of it to light");
  set_oct(64); CHECK(led[24] == 1, "  back: its key lit again");
  release(24);
  midi(chr_tab.b[2].ch, 60 + 24, 100); CHECK(nvoices(26) == 1 && lit_keys() == 0 && !led[26], "a MIDI note two octaves up: sounds, no pad lit (outside the octave shown)");
  midi(chr_tab.b[2].ch, 60 + 24, 0);
  midi(chr_tab.b[2].ch, 65, 100); CHECK(lit_keys() == 1u << 5, "a MIDI note inside it: its key lit"); midi(chr_tab.b[2].ch, 65, 0); CHECK(lit_keys() == 0, "  and dark at its note off");
  { unsigned char on[8] = { 67, 2, 4, 100 }, off[4] = { 67, 2, 4, 255 };
    chr_note(on, orig_note); CHECK(lit_keys() == 1u << 7, "a pattern's chromatic note: its key lit");
    chr_note(off, orig_note); CHECK(lit_keys() == 0, "  dark at its note off");
    press(24); press(28); m_stop(26, 0); CHECK(nvoices(26) == 0 && lit_keys() == 0, "Roland stops the source (all its voices): every key dark");
    press(24); open_menu(26); edit_ev(1, 1, 0); menu_done();
    CHECK(!KEYS(2) && lit_keys() == 0, "the bank turned off under a lit key: dark");
    { int n0 = orig_notes; chr_note(on, orig_note); CHECK(nvoices(26) == 0 && orig_notes == n0 + 1, "off: a pattern's chromatic note is Roland's (dropped): chromatic mode must be on"); }
    open_menu(26); edit_ev(1, 1, 127); menu_done(); CHECK(KEYS(2), "(on again)"); }
  /* the pads Roland draws lit for the bank shown (0x0C085220, through the pages' own literal: ledmask_stub) */
  mock_bank = 2; press(24); press(28);
  CHECK(m_pmask(2) == 1u << 2 && chr_ledmask(m_shown) == ((1u << 0) | (1u << 4)), "Roland's lit pads for a chromatic bank: the notes' keys, not the source's pad");
  release(24); CHECK(chr_ledmask(m_shown) == 1u << 4, "  a key released: its bit gone");
  release(28); CHECK(chr_ledmask(m_shown) == 0, "  nothing sounding: none");
  midi(chr_tab.b[2].ch, 60 + 24, 100); CHECK(m_pmask(2) == 1u << 2 && chr_ledmask(m_shown) == 0, "  a note outside the octave shown: no pad");
  midi(chr_tab.b[2].ch, 60 + 24, 0);
  press(26); CHECK(chr_ledmask(m_shown) == 1u << 2, "  the source's own pad as a key: its bit");
  release(26);
  chr_request(REQOBJ, K_PANEL, 50, 100); mock_bank = 4; CHECK(chr_ledmask(m_shown) == m_pmask(4) && m_pmask(4), "another bank shown: Roland's mask"); mock_bank = 2;
  silence();
  set_mode(64); press(28); CHECK(lit_keys() == 1u << 4, "MON: the key of the note");
  press(24); CHECK(lit_keys() == 1u << 0, "  the next note: its key, the other dark");
  release(24); CHECK(lit_keys() == 0, "  released: dark");
  set_mode(127);
  /* ---- the page changes under a held key (404Next): its release still ends its note (PATTERN SELECT, say) */
  set_mode(127); press(24); press(31);
  { mock_page[0] = 0x0C12EFE0u;                             /* (the pattern page) */
    relpad = -2; release(31);
    CHECK(nvoices(26) == 1 && sounding(26, 0) && relpad == -2, "another page: a held key's release stops its note");
    relpad = -2; release(29); CHECK(nvoices(26) == 1 && relpad == 29, "  a pad without a note: Roland's release");
    release(24); CHECK(nvoices(26) == 0, "  the last one too");
    set_mode(64); press(28); mock_page[0] = 0x0C12EFE0u;
    relpad = -2; release(28); CHECK(relpad == 26, "  MON: the source released");
    relpad = -2; release(28); CHECK(relpad == 28, "  once: then the pad is a pad there");
    silence(); set_mode(127); }
  /* ---- Roland restarts the source under its notes (MARK, 404Next): one voice, which ends with a key still down */
  press(24); press(28); chr_play(K_PANEL, 26, 100);
  CHECK(nvoices(26) == 1 && sounding(26, 4), "restarted by Roland: one voice, at the newest note's pitch");
  release(24); CHECK(nvoices(26) == 1, "  an older key's release: nothing");
  release(28); CHECK(nvoices(26) == 0, "  the newest key's release ends it");
  press(24); press(28); release(28); chr_play(K_PANEL, 26, 100);
  CHECK(nvoices(26) == 1 && sounding(26, 0), "  the newest note over: at the pitch of the one that sounds");
  release(24); CHECK(nvoices(26) == 0, "  which its key ends"); silence();
  /* every key x octave x source speed: each note's attack within 0.1 cent, earlier notes untouched */
  { int ok = 1;
    for (int o = 0; o < 5 && ok; o++) { set_oct(o * 26 + 5);
      for (int sp = 0; sp < 3 && ok; sp++) { vari_tab.e[26].pos = (signed char)(sp == 0 ? 0 : sp == 1 ? -20 : -8); silence();
        double spd = 12 * log2(pad_ratio(26) / 65536.0);
        for (int k = 0; k < 12; k++) { press(24 + k);
          int v = voice_at(26, k + 12 * (o - 2) + spd); if (v < 0 || !near(attack[v], k + 12 * (o - 2) + spd)) ok = 0; }
        for (int k = 0; k < 12; k++) if (!sounding(26, k + 12 * (o - 2) + spd)) ok = 0;
        for (int k = 0; k < 12; k++) release(24 + k); } }
    CHECK(ok, "all 12 keys held at every octave and three source speeds: 12 notes, each at its pitch, none moved"); }
  vari_tab.e[26].pos = 0; set_oct(64); silence();
  /* ---- same key again */
  press(24); press(28); { int v = voice_at(26, 4); int st = vstops[v];
    press(28); CHECK(nvoices(26) == 2 && sounding(26, 4) && sounding(26, 0) && vstops[v] == st + 1, "same key again: that note restarts, the other keeps playing"); }
  release(24); release(28);
  sample(26, 1, 0, 1);                                   /* loop source: GATE off, LOOP on */
  press(24); press(28); press(28);
  CHECK(nvoices(26) == 1 && sounding(26, 0) && !sounding(26, 4), "loop source: the same key again stops only its note");
  press(28); CHECK(nvoices(26) == 2, "  and once more starts it again");
  release(24); release(28); CHECK(nvoices(26) == 2, "GATE off: releases stop nothing");
  silence(); sample(26, 1, 1, 0);
  /* ---- octave changed while a key's note sounds: the same key is a new note at the new pitch (HOLD aside) */
  press(29); set_oct(90); press(29);
  CHECK(sounding(26, 5) && sounding(26, 17), "CTRL 3 moved, the same key again: a new note at the new pitch, the old one keeps playing");
  release(29); CHECK(sounding(26, 5) && !sounding(26, 17), "  its release stops the newer note (the key's own)");
  set_oct(64); silence();
  /* ---- HOLD: every key latches on its own */
  hold_on = 1;
  press(24); release(24); press(27); release(27); press(31); release(31);
  CHECK(nvoices(26) == 3 && mock_holdst[24] == 3 && mock_holdst[27] == 3 && mock_holdst[31] == 3, "HOLD: three keys latched, three notes");
  release_all(); CHECK(nvoices(26) == 3 && mock_holdst[27] == 3, "  release-all (another page's pass) keeps sounding latched keys");
  press(27); CHECK(nvoices(26) == 2 && !sounding(26, 3) && mock_holdst[27] == 0, "  a latched key pressed: its note released, the others stay latched");
  { int v = voice_at(26, 7); m_stopvoice(v, 1); m_vfree(7); m_vfree2(); }   /* a note that ends on its own */
  release_all(); CHECK(mock_holdst[31] == 0 && mock_holdst[24] == 3 && nvoices(26) == 1, "  a latched key whose note ended: let go by release-all, the sounding one kept");
  press(24); hold_on = 0; silence();
  /* ---- voices: a full house, stereo, reuse, restarts */
  for (int k = 0; k < 12; k++) press(24 + k);
  CHECK(nvoices(26) == 12, "12 mono notes: all 12 channels");
  refused = 0; chr_request(REQOBJ, K_PANEL, 50, 100);
  CHECK(nvoices(50) == 1 && nvoices(26) == 10 && !sounding(26, 0) && !sounding(26, 1) && refused == 0, "  a stereo pad on top: Roland steals the two oldest notes (its rule)");
  silence();
  sample(26, 2, 1, 0);                                   /* a stereo source */
  for (int k = 0; k < 7; k++) press(24 + k);
  CHECK(nvoices(26) == 6 && !sounding(26, 0) && sounding(26, 6), "stereo source: 6 notes at most, the 7th takes the oldest");
  silence(); sample(26, 1, 1, 0);
  press(24); press(28); { int v = voice_at(26, 4); m_restart(v, 0x0C0941DAu);
    CHECK(near(attack[v], 4) && sounding(26, 4), "a loop restart (not a fresh start): the voice keeps its pitch"); }
  { int v = voice_at(26, 4); m_stopvoice(v, 1); m_vfree(7); m_vfree2();
    chr_request(REQOBJ, K_PANEL, 70, 100);
    int w = -1; for (int i = 0; i < 12; i++) if (slots[i][15] == 3 && S_PAD(slots[i]) == 70 && !slots[i][22]) w = slots[i][23];
    CHECK(w >= 0 && attack[w] == pad_ratio(70) && chr_vratio(70, w, UNITY) == UNITY, "a voice taken by another pad plays at that pad's own speed"); }
  silence();
  /* ---- other ways the source starts */
  press(24); press(28);
  chr_play(2, 26, 100);
  CHECK(nvoices(26) == 1 && sounding(26, 0) && attack[voice_at(26, 0)] == UNITY, "pattern playback of the source: as stock (stops the notes, its own pitch)");
  silence(); press(24); press(31);
  chr_play(K_PANEL, 26, 100);
  CHECK(nvoices(26) == 1 && sounding(26, 7), "Roland restarting the source (MARK): one note, at the newest note's pitch");
  silence();
  /* ---- the bank changes mode / goes off: all its notes stop */
  press(24); press(28); set_mode(64);
  CHECK(nvoices(26) == 0 && !(chr_tab.b[2].mode & 8), "POL -> MON: the bank's notes stop");
  press(24); press(28); CHECK(nvoices(26) == 1 && sounding(26, 4), "  MON: one note at a time, as v2.30");
  set_mode(127); CHECK(nvoices(26) == 0, "MON -> POL: the note stops");
  press(24); press(28); open_menu(26); edit_ev(1, 1, 0); menu_done();
  CHECK(nvoices(26) == 0 && !chr_tab.b[2].src, "POL -> OFF: all notes stop");
  open_menu(26); edit_ev(1, 1, 127); menu_done(); press(24); press(28);
  open_menu(26); mock_shift = 1; mock_held = 1; { struct event e = { 0, BTN_CANCEL, 1 }; mock_page[0] = VT_EDIT; vari_ev(&tp, &e); } mock_shift = 0; mock_held = 0;
  CHECK(nvoices(26) == 0 && !chr_tab.b[2].src && chr_playmask(2) == 0, "SHIFT + TIME/BPM + CANCEL: all notes stop, no key counts as sounding");
  open_menu(26); edit_ev(1, 1, 127); menu_done();
  /* ---- two POL banks, a POL and a MON bank */
  open_menu(13); edit_ev(1, 1, 127); menu_done();
  mock_bank = 2; press(24); press(28); mock_bank = 1; press(12); press(16);
  CHECK(nvoices(26) == 2 && nvoices(13) == 2 && sounding(13, 0) && sounding(13, 4) && sounding(26, 4), "two POL banks: chords on both");
  open_menu(13); edit_ev(1, 1, 64); menu_done(); press(12); press(19);
  CHECK(nvoices(13) == 1 && sounding(13, 7) && nvoices(26) == 2, "a MON bank next to a POL bank: MON one note, POL keeps its chord");
  silence(); mock_bank = 2;
  /* ---- mute groups */
  mute_st.g[26] = 3; mute_st.g[50] = 3;
  press(24); press(28); CHECK(nvoices(26) == 2, "a source in a mute group: its notes never choke each other");
  chr_request(REQOBJ, K_PANEL, 50, 100); CHECK(nvoices(26) == 0 && nvoices(50) == 1, "another pad of the group: chokes all of them");
  press(24); CHECK(nvoices(50) == 0 && nvoices(26) == 1, "a note starting: chokes the group's other pads");
  mute_st.g[26] = mute_st.g[50] = 0; silence();
  /* ---- MIDI in a POL bank (build C): every note its own voice; a note is its pitch, the latest trigger owns it */
  chr_tab.b[2].ch = 5; silence(); set_mode(127); set_oct(64);
  midi(5, 60, 100); midi(5, 64, 90); midi(5, 67, 80);
  CHECK(nvoices(26) == 3 && sounding(26, 0) && sounding(26, 4) && sounding(26, 7), "a MIDI chord: three voices, each at its pitch");
  { int v = voice_at(26, 4); CHECK(v >= 0 && near(attack[v], 4) && chr_pv[v].vel == 90 && slots[v][20] == 127,
        "  each from its first block, at its own velocity (its tag; Roland's slot and the pad's byte say 127)"); }
  midi(5, 64, 0); CHECK(nvoices(26) == 2 && !sounding(26, 4) && sounding(26, 0) && sounding(26, 7), "note-off (GATE on): only that note stops");
  midi(5, 67, 0); midi(5, 60, 0); CHECK(nvoices(26) == 0 && lit_keys() == 0, "note-offs in another order: each its own; every key dark with the last");
  midi(5, 64, 0); CHECK(nvoices(26) == 0, "a note-off for a note already gone: nothing");
  midi(5, 72, 100); midi(5, 60, 100); { int v = voice_at(26, 12); m_stopvoice(v, 1); m_vfree(7); m_vfree2(); }
  midi(5, 72, 0); CHECK(nvoices(26) == 1 && sounding(26, 0), "  (its voice ended on its own meanwhile: nothing else stops)");
  midi(5, 60, 0);
  midi(5, 62, 100); { int v = voice_at(26, 2), st = vstops[v]; midi(5, 62, 100);
    CHECK(nvoices(26) == 1 && sounding(26, 2) && vstops[v] == st + 1, "the same MIDI note again: it restarts"); }
  midi(5, 62, 0);
  sample(26, 1, 0, 1); silence();                        /* loop source: GATE off, LOOP on */
  midi(5, 60, 100); midi(5, 64, 100); midi(5, 64, 100);
  CHECK(nvoices(26) == 1 && sounding(26, 0), "loop source: the same MIDI note again stops only its note");
  midi(5, 60, 0); CHECK(nvoices(26) == 1, "GATE off: note-offs stop nothing");
  sample(26, 1, 1, 0); silence();
  /* pads and MIDI on the same pitch: the latest trigger owns the note */
  press(28); midi(5, 64, 100);
  CHECK(nvoices(26) == 1 && sounding(26, 4), "a key's note, then MIDI at its pitch: one note, restarted");
  release(28); CHECK(sounding(26, 4), "  the key's release: nothing (MIDI owns it now)");
  midi(5, 64, 0); CHECK(!sounding(26, 4), "  the note-off stops it");
  midi(5, 64, 100); press(28);
  CHECK(nvoices(26) == 1 && sounding(26, 4), "a MIDI note, then the key at its pitch: one note, restarted");
  midi(5, 64, 0); CHECK(sounding(26, 4), "  the note-off: nothing (the key owns it now)");
  release(28); CHECK(!sounding(26, 4), "  the key's release stops it");
  press(24); midi(5, 67, 100); press(33); midi(5, 72, 100);
  CHECK(nvoices(26) == 4 && sounding(26, 0) && sounding(26, 7) && sounding(26, 9) && sounding(26, 12), "pads and MIDI together: a chord of both");
  release(24); midi(5, 72, 0);
  CHECK(nvoices(26) == 2 && sounding(26, 7) && sounding(26, 9), "  each release / note-off stops its own note only");
  release(33); midi(5, 67, 0); CHECK(nvoices(26) == 0, "  and the rest theirs"); silence();
  /* HOLD: MIDI ignores it; a MIDI note on a latched key's note takes it and the latch goes */
  hold_on = 1; press(28); release(28); press(31); release(31);
  CHECK(mock_holdst[28] == 3 && mock_holdst[31] == 3 && nvoices(26) == 2, "(keys 28, 31 latched)");
  midi(5, 64, 100);
  CHECK(mock_holdst[28] == 0 && mock_holdst[31] == 3 && nvoices(26) == 2 && sounding(26, 4), "a MIDI note on a latched key's note: restarted, that latch released");
  press(28); CHECK(nvoices(26) == 2 && mock_holdst[28] == 2, "  the key's next press: its own note again (not taken as its release)");
  release(28); midi(5, 76, 100); midi(5, 76, 0);
  CHECK(!sounding(26, 16), "MIDI notes don't latch (note-off stops them with HOLD on)");
  release_all(); CHECK(mock_holdst[28] == 3 && mock_holdst[31] == 3, "  release-all keeps the latched keys whose notes sound");
  hold_on = 0; silence();
  /* range, channels, full house, MON */
  midi(5, 96, 100); CHECK(nvoices(26) == 0, "above B6: silent, as before");
  midi(5, 95, 100); CHECK(sounding(26, 35), "  B6: +35"); midi(5, 95, 0);
  { int o = orig_notes; midi(6, 60, 100); CHECK(orig_notes == o + 1 && nvoices(26) == 0, "another channel: Roland's"); }
  for (int k = 0; k < 12; k++) midi(5, 48 + k, 100);
  CHECK(nvoices(26) == 12, "12 MIDI notes: all 12 channels");
  midi(5, 72, 100); CHECK(nvoices(26) == 12 && sounding(26, 12) && !sounding(26, -12), "  a 13th: Roland steals the oldest");
  silence(); set_mode(64);
  midi(5, 60, 100); midi(5, 64, 100);
  CHECK(nvoices(26) == 1 && sounding(26, 4), "a MON bank's MIDI: one note at a time, as v2.30");
  midi(5, 60, 0); CHECK(sounding(26, 4), "  a note-off of another note: nothing"); midi(5, 64, 0); CHECK(nvoices(26) == 0, "  its own: released");
  silence(); set_mode(127);
  /* ---- card reads of a POL source seek first */
  { int fd[32] = { 0 }; fd[28 / 4] = 26; fd[60 / 4] = 77; fd[68 / 4] = 65536; fd[12 / 4] = 3; seeks = 0;
    chr_rseek(fd); CHECK(seeks == 1 && seek_h == 77 && seek_off == 65536 + 3 * 24576, "a POL source's feeder: seek to its own next chunk before each read");
    set_mode(64); seeks = 0; chr_rseek(fd); CHECK(seeks == 0, "  a MON source's: no seek (stock)");
    fd[28 / 4] = 70; chr_rseek(fd); CHECK(seeks == 0, "  any other pad's: no seek"); }
  /* ---- SUB PAD (test build D): the exact pitch last played from the pads; MIDI doesn't count */
  silence(); set_mode(127); set_oct(64); chr_tab.b[2].ch = 5; memset(chr_lastp, 0, sizeof chr_lastp);
  lastpad = 26;                                          /* (the source: Roland's last pad after any key) */
  subpad(1); CHECK(sounding(26, 2) && nvoices(26) == 1, "SUB PAD before any key: the source as stock (its own key's pitch)");
  subpad(0); silence();
  press(28); release(28); subpad(1);
  CHECK(nvoices(26) == 1 && sounding(26, 4), "SUB PAD in a POL bank: the last key's pitch (+4)");
  subpad(0); CHECK(nvoices(26) == 0, "  its release (GATE on) stops it");
  press(29); release(29); set_oct(90); subpad(1);
  CHECK(sounding(26, 5) && !sounding(26, 17), "  after CTRL 3 moved: still the pitch played (+5), not the key's new one");
  subpad(0); set_oct(64);
  press(31); release(31); midi(5, 64, 100); midi(5, 64, 0); subpad(1);
  CHECK(nvoices(26) == 1 && sounding(26, 7), "  a MIDI note since: SUB PAD still the last pad's pitch (+7)");
  press(31); subpad(0); CHECK(sounding(26, 7), "  the key took the note over: SUB PAD's release does nothing");
  release(31); CHECK(nvoices(26) == 0, "  the key's release stops it");
  press(24); subpad(1); CHECK(nvoices(26) == 1 && sounding(26, 0), "  SUB PAD on the key's note: one note (restarted)");
  release(24); CHECK(sounding(26, 0), "  now SUB PAD's: the key's release does nothing");
  subpad(0); CHECK(nvoices(26) == 0, "  SUB PAD's release stops it");
  press(33); press(28); release(28); subpad(1);
  CHECK(nvoices(26) == 2 && sounding(26, 4) && sounding(26, 9), "  with a key held (+9): a chord with the last key's pitch (+4)");
  subpad(0); release(33); silence();
  sample(26, 1, 0, 0); press(28); release(28); subpad(1); subpad(0);
  CHECK(sounding(26, 4), "  GATE off: SUB PAD's release stops nothing"); sample(26, 1, 1, 0); silence();
  set_mode(64); press(28); release(28); subpad(1);
  CHECK(nvoices(26) == 1 && sounding(26, 4), "SUB PAD in a MON bank: the last key's pitch");
  subpad(0); CHECK(nvoices(26) == 0, "  its release releases it (GATE on)");
  silence(); chr_request(REQOBJ, K_PANEL, 70, 100); subpad(0); silence(); subpad(1);
  { int w = -1; for (int i = 0; i < 12; i++) if (slots[i][15] == 3 && S_PAD(slots[i]) == 70 && !slots[i][22]) w = slots[i][23];
    CHECK(w >= 0 && attack[w] == pad_ratio(70) && nvoices(26) == 0, "SUB PAD after a pad of a normal bank: that pad, as stock"); }
  subpad(0); silence(); set_mode(127);

  /* ---- every start renders its blocks itself (Roland's start, as stock); only a POL key's start carries its key */
  silence(); set_mode(127); set_oct(64); nbq = 0; press(28);
  { int v = voice_at(26, 4);
    CHECK(v >= 0 && P_I(v, 120) == 3 && nbq == 0 && chr_pv[v].key == 29, "a POL key's start: its 4 blocks inside it, nothing queued, its key on the voice");
    short keep[4][4096]; memcpy(keep, blk[v], sizeof keep); int kc = feeder[v][16 / 4];
    silence(); set_mode(64); press(28); int w = voice_at(26, 4);
    int same = w >= 0 && feeder[w][16 / 4] == kc;
    for (int b = 0; same && b < 4; b++) for (int n = 0; n < 4096; n++) same &= keep[b][n] == (short)((blk[w][b][n] * (100 * 258)) >> 15);
    CHECK(same, "  the same 4 blocks as a MON bank's note x 100 / 127, sample for sample (the POL note's own velocity; Roland's\n"
                "        mixer applies 127 to it, 100 to the MON note: the same loudness)"); }
  silence(); set_mode(127); press(24); chr_play(2, 26, 100);
  { int v = voice_at(26, 0); CHECK(v >= 0 && P_I(v, 120) == 3 && !chr_pv[v].key, "pattern playback of a POL source: no key on its voice"); }
  silence(); press(24); press(31); chr_play(K_PANEL, 26, 100);
  { int v = voice_at(26, 7); CHECK(v >= 0 && P_I(v, 120) == 3 && chr_pv[v].key == 32 && !chr_pv[v].vel, "Roland's restart (MARK): the newest note's key on its voice"); }
  silence(); set_mode(64);

  /* ---- two notes of one long sample share the pad's file handle (Roland's forward feeder methods, as traced: init
     0x0C0913A0 seeks to the card part and reads chunk 0, buffer 1's load 0x0C091464 and the refills 0x0C0912C8 read on
     from the handle's position, the refill wrapping to the start; other voices' fills can run between them). */
  { enum { H = 7, START = 65536, N = 9 };
    int fa[32] = { 0 }, fb[32] = { 0 }, *f[2] = { fa, fb }, got[2][40], ng[2], bad[2];
    for (int hook = 0; hook < 2; hook++) {
      set_mode(127);                                     /* bank C POL, source 26 */
      for (int i = 0; i < 2; i++) { memset(f[i], 0, 128); f[i][28 / 4] = 26; f[i][8 / 4] = N; f[i][60 / 4] = H; f[i][68 / 4] = START; ng[i] = 0; bad[i] = 0; }
#define RD(i) do { if (hook) chr_rseek(f[i]); got[i][ng[i]++] = (fcur[H] - START) / 24576; fcur[H] += 24576; f[i][12 / 4]++; } while (0)
#define INIT(i) do { m_seek(H, START, 0, 0); f[i][12 / 4] = 0; RD(i); } while (0)
#define REFILL(i) do { if (f[i][12 / 4] >= N) { m_seek(H, START, 0, 0); f[i][12 / 4] = 0; } RD(i); } while (0)
      INIT(0); RD(0); REFILL(0);                         /* note A: chunks 0, 1, 2 */
      INIT(1); RD(1);                                    /* note B starts: 0, 1 */
      for (int k = 0; k < 14; k++) { REFILL(0); if (k & 1) REFILL(1); }   /* both stream, A twice as fast */
      for (int i = 0; i < 2; i++) for (int k = 0; k < ng[i]; k++) if (got[i][k] != k % N) bad[i] = 1;
      if (hook) CHECK(!bad[0] && !bad[1], "two notes of one long sample: with the seek each reads its own chunks in order (wrap included)");
      else CHECK(bad[0], "  (without it, the second note's start throws the first one's chunks off: the bug it fixes)");
    }
    set_mode(64); }
  /* ---- random chords: presses, releases, octaves, HOLD, other pads, mode switches; the bookkeeping stays right */
  { int ok = 1, maxv = 0; srand(11); set_mode(127);
    int stale = 0;
    for (int i = 0; i < 20000 && ok; i++) {
      int r = rand() % 100, pad = 24 + rand() % 12;
      if (r < 40) press(pad); else if (r < 75) release(pad);
      else if (r < 80) set_oct(rand() % 128);
      else if (r < 83) hold_on = !hold_on;
      else if (r < 86) release_all();
      else if (r < 89) chr_request(REQOBJ, K_PANEL, rand() & 1 ? 50 : 70, 100);
      else if (r < 91) set_mode(rand() & 1 ? 64 : 127);
      else if (r < 93) { int v = rand() % 12; if (slots[v][15] == 3 && !slots[v][22]) { m_stopvoice(v, 1); m_vfree(7); m_vfree2(); } }
      else if (r < 95) vari_tab.e[26].pos = (signed char)(rand() % 80 - 60);
      else { int v = rand() % 12; if (slots[v][15] == 3 && !slots[v][22]) m_restart(v, 0x0C0941DAu); }
      int n = 0, pol = chr_tab.b[2].mode & 8; unsigned keys = 0;
      for (int v = 0; v < 12; v++) { unsigned char *sl = slots[v];
        if (sl[15] != 3 || sl[22]) continue;
        if (S_PAD(sl) == 26) { n++;
          unsigned want = chr_vratio(26, v, pad_ratio(26));
          if (want == 0 || want > V_MAX) ok = 0;
          if (pol && chr_pv[v].pad != 27) ok = 0;         /* every note of a POL source carries its tag */
          if (pol && chr_pv[v].key) keys |= 1u << (chr_pv[v].key - 25); } }
      if (n > maxv) maxv = n;
      if (!pol && n > 1) ok = 0;                           /* MON: one note */
      if (KEYS(2) && lit_keys() != want_keys()) stale++;   /* (a voice stolen for another note: no light call) */
      chr_ledtick();                                       /* the 100 ms tick */
      if (KEYS(2) && lit_keys() != want_keys()) ok = 0;    /* the keys lit: those of the notes sounding (by the next tick
                                                              at the latest after a stolen voice) */
      if (pol && chr_playmask(2) != (n ? keys : 0)) ok = 0;
      if (!ok) printf("  (step %d, r %d)\n", i, r);
    }
    CHECK(ok && maxv >= 6, "20000 random steps: tags, LED, play mask and MON's one note always right, speeds safe"); }

  /* ---- test build F: the sample task's block fills give notes a turn after each POL note's block. pan_fill flags a
     block of a voice with a key (a POL key, MIDI or SUB PAD note); chr_fillbrk (fill_stub, after each block the drain
     0x0C094DF4 makes) clears the flag and breaks out, with event 2048 raised again, only for the main loop's drain
     (its return address 0x0C095238) */
  silence(); hold_on = 0; vari_tab.e[26].pos = 0; sample(26, 1, 1, 0); set_mode(127); set_oct(64); nbq = 0; chr_pblk = 0;
  press(24); { int v = voice_at(26, 0); chr_pblk = 0; m_block(v, 1);
    CHECK(chr_pblk == 1, "F: a POL key's block: flagged"); }
  release(24); m_runq(); silence(); chr_pblk = 0;
  midi(5, 62, 100); { int v = voice_at(26, 2); chr_pblk = 0; m_block(v, 1); CHECK(chr_pblk == 1, "  a MIDI note's: flagged"); }
  midi(5, 62, 0); m_runq(); silence(); chr_pblk = 0;
  press(28); release(28); subpad(1); { int v = voice_at(26, 4); chr_pblk = 0; if (v >= 0) m_block(v, 1); CHECK(v >= 0 && chr_pblk == 1, "  a SUB PAD note's: flagged"); }
  subpad(0); m_runq(); silence(); chr_pblk = 0;
  { chr_request(REQOBJ, 2, 26, 100); int v = voice_at(26, 0); chr_pblk = 0; m_block(v, 1); CHECK(v >= 0 && !chr_pblk, "  pattern playback of the source: not flagged"); }
  silence(); set_mode(64); press(24); { int v = voice_at(26, 0); chr_pblk = 0; m_block(v, 1); CHECK(v >= 0 && !chr_pblk, "  a MON note: not flagged"); }
  release(24); silence(); set_mode(127);
  { chr_request(REQOBJ, K_PANEL, 70, 100); int v = -1; for (int i = 0; i < 12; i++) if (slots[i][15] == 3 && S_PAD(slots[i]) == 70 && !slots[i][22]) v = slots[i][23];
    chr_pblk = 0; m_block(v, 1); CHECK(v >= 0 && !chr_pblk, "  another pad: not flagged"); }
  silence();
  evsets = 0; chr_pblk = 1; CHECK(chr_fillbrk(0x0C095238u) == 1 && evsets == 1 && evtask == 1 && evbits == 2048 && !chr_pblk, "chr_fillbrk: flag set, the main loop's drain: break, event 2048 raised for task 1, flag cleared");
  CHECK(chr_fillbrk(0x0C095238u) == 0 && evsets == 1, "  no flag: no break, no event");
  /* the drains inside a card read (0x0C094E78) and a voice's start (0x0C094E84): modelled with n blocks waiting on entry
     and `more` new ones coming in while each is made. Roland's loop ends only when the queue is empty */
  { static const unsigned at[2] = { 0x0C094E7Eu, 0x0C094E8Au };
    for (int k = 0; k < 2; k++) for (int start = 0; start < 256; start += 51) for (int n = 1; n < 40; n += 6) for (int more = 0; more < 3; more++) {
      int made = 0, brk = 0, want = n + more;            /* what waits once the first block is made, and that block */
      mock_q[1] = (short)start; mock_q[0] = (short)((start + n) & 255); evsets = 0;
      while (mock_q[0] != mock_q[1] && made < 200) {
        mock_q[1] = (short)((mock_q[1] + 1) & 255); mock_q[0] = (short)((mock_q[0] + more) & 255); made++; chr_pblk = 1;
        if (chr_fillbrk(at[k])) { brk = 1; break; } }
      if (made != want && more) { printf("  (n %d, more %d: %d made)\n", n, more, made); CHECK(0, "a nested drain's end"); }
      if (!more && (made != n || evsets)) CHECK(0, "a nested drain with nothing new: every block, no event");
      if (more && (!brk || evsets != 1)) CHECK(0, "a nested drain left with blocks queued raises event 2048");
      if (chr_blim || chr_pblk) CHECK(0, "a nested drain leaves no limit behind"); }
    CHECK(1, "  the drains inside a card read or a voice's start: every block that waited is made, then they end, however fast new ones come"); }
  mock_q[0] = mock_q[1] = 0;
  /* a key let go before the sample task came to its press: its note doesn't start (GATE on); MIDI and GATE off as before */
  silence(); set_oct(64);
  chr_request(REQOBJ, K_PANEL, 24, 100); CHECK(nvoices(26) == 0, "a key already up when its note's turn comes: no note");
  press(24); CHECK(nvoices(26) == 1 && sounding(26, 0), "  held: its note"); release(24); m_runq(); silence();
  sample(26, 1, 0, 0); chr_request(REQOBJ, K_PANEL, 24, 100); CHECK(nvoices(26) == 1, "  GATE off: the whole note, key up or not"); silence();
  sample(26, 1, 1, 0); midi(5, 62, 100); CHECK(nvoices(26) == 1, "  a MIDI note has no pad: plays"); midi(5, 62, 0); m_runq(); silence();
  chr_request(REQOBJ, K_MIDI, 24, 100); CHECK(nvoices(26) == 1 && sounding(26, 0), "  MIDI on the key's own pad (the SP-404SX's channels): plays"); silence();
  /* the task loop, modelled: per pass the drain (with the break) then the notes; 6 POL notes at +24 .. +29 with
     queued blocks, a release waiting */
  { int made[12] = { 0 }, order_ok = 1, passes = 0, rel_pass = -1, blocks_before = 0, pol_before = 0;
    set_oct(127); press(24); press(25); press(26); press(27); press(28); press(29);
    int vs[6]; for (int i = 0; i < 6; i++) vs[i] = voice_at(26, 24 + i);
    int q[60], nq = 0; for (int r = 0; r < 4; r++) for (int i = 0; i < 6; i++) q[nq++] = vs[i];
    q[nq++] = 70;                                       /* (a block of no voice of ours: marker, never flagged) */
    int head = 0, want_rel = 1, rel_done = 0;
    while (head < nq && passes < 100) {
      passes++; evsets = 0;
      while (head < nq) {                                /* 0x0C094DF4, its loop */
        int v = q[head++];
        chr_pblk = 0;
        if (v == 70) { blocks_before++; } else { int b = players[v][125]; m_block(v, b); P_I(v, 120)++; players[v][125] = (unsigned char)((b + 1) % P_I(v, 82116)); made[v]++; if (!rel_done) { blocks_before++; pol_before++; } }
        if (chr_fillbrk(0x0C095238u)) break;
      }
      if (head < nq && !evsets) order_ok = 0;            /* left with blocks queued: the event must be raised */
      if (want_rel && !rel_done) { rel_done = 1; rel_pass = passes; for (int i = 0; i < 6; i++) release(24 + i); }
    }
    int all = 1; for (int i = 0; i < 6; i++) if (made[vs[i]] != 4) all = 0;
    CHECK(rel_pass == 1 && pol_before == 1, "F: 6 POL notes at octave +2 with 24 blocks queued: the release is handled after one POL block, not after all 24");
    CHECK(all && order_ok && head == nq, "  every queued block is still made, once, in queue order; the event is raised whenever blocks are left");
    CHECK(nvoices(26) == 0, "  and the 6 notes are stopped (GATE on)"); }
  silence(); set_oct(64);
  { int head = 0, nq = 8, brk = 0; chr_request(REQOBJ, K_PANEL, 70, 100); int v = -1;
    for (int i = 0; i < 12; i++) if (slots[i][15] == 3 && S_PAD(slots[i]) == 70 && !slots[i][22]) v = slots[i][23];
    while (head < nq) { chr_pblk = 0; m_block(v, head & 3); head++; if (chr_fillbrk(0x0C095238u)) { brk = 1; break; } }
    CHECK(!brk && head == nq, "  no POL note playing: the drain makes every block before the notes, as stock"); }
  silence();
  /* ---- while sampling (v2.40 hardware test): Roland's play_pad refuses a pad that has a voice playing while the
     sampler's mode word is set; a POL chord's notes are all voices of the source */
  smp_mode = 1; set_oct(64); refused = 0;
  press(24); press(28); press(31);
  CHECK(nvoices(26) == 3 && sounding(26, 0) && sounding(26, 4) && sounding(26, 7) && !refused,
        "sampling: a POL chord from three keys plays all three notes (Roland's busy-pad refusal not applied to POL notes)");
  midi(chr_tab.b[2].ch, 62, 100);
  CHECK(nvoices(26) == 4 && sounding(26, 2) && !refused, "  a MIDI note on top: a fourth voice");
  { unsigned char on[8] = { 65, 2, 4, 100 }; chr_note(on, orig_note);
    CHECK(nvoices(26) == 5 && sounding(26, 5) && !refused, "  a pattern's chromatic note on top: a fifth voice"); }
  CHECK(!chr_st.polst, "  the flag is only up during a POL start");
  smp_gets = 0;
  CHECK(chr_smpmode(&smp_mode, m_smpget) == 1 && smp_gets == 1, "  outside a POL start: Roland's answer (the sampler mode word)");
  silence(); release_all();
  chr_request(REQOBJ, K_PANEL, 50, 100);
  { int before = refused; chr_request(REQOBJ, K_PANEL, 70, 100);
    CHECK(nvoices(50) == 1 && nvoices(70) == 1 && refused == before, "  normal pads of other banks: each starts (different pads), as stock"); }
  silence();
  set_mode(64); refused = 0;
  press(24); press(28);
  CHECK(nvoices(26) == 1 && sounding(26, 4) && !refused, "  MON: the next key replaces the note (Roland stops the source first), as before");
  silence(); set_mode(127); smp_mode = 0;

  /* ---- each POL note its own velocity (v2.40 hardware test): Roland keeps one velocity per pad, which its mixer reads
     for every voice of the pad, so POL notes start at 127 and pan_fill scales each by its own (x vel * 258 >> 15) */
  { int v40, v100, v127, ok = 1;
    set_oct(64); silence();
    pressv(24, 40); pressv(28, 100); pressv(31, 127);             /* C3 at its own pitch: 40; +4: 100; +7: 127 */
    v40 = voice_at(26, 0); v100 = voice_at(26, 4); v127 = voice_at(26, 7);
    CHECK(v40 >= 0 && v100 >= 0 && v127 >= 0 && headvel[26] == 127,
          "POL chord at velocities 40 / 100 / 127: Roland's velocity byte of the source stays 127 (its mixer scales none)");
    CHECK(chr_pv[v40].vel == 40 && chr_pv[v100].vel == 100 && chr_pv[v127].vel == 127, "  each voice carries its note's velocity");
    for (int n = 0; n < 4096; n++) ok &= blk[v40][0][n] == (short)(((n * 7 + 3) * (40 * 258)) >> 15);
    CHECK(ok, "  the own-pitch note's frames: the source x 40 / 127 (Q15 40 x 258), frame by frame");
    feeder[v40][16 / 4] = 0; m_block(v40, 1); ok = 1;
    for (int n = 0; n < 4096; n++) ok &= blk[v40][1][n] == blk[v40][0][n];
    CHECK(ok, "  a later block of the first note, after the louder notes started: still at 40");
    { long a = 0, b = 0; for (int n = 0; n < 4096; n++) { a += blk[v100][0][n]; b += blk[v127][0][n]; }
      CHECK(a > 0 && b > 0, "  (the other notes sound)"); }
    pressv(24, 40); release(24);
    set_oct(100); pressv(24, 90);                                 /* the same key an octave up: a new note */
    { int vold = voice_at(26, 0), vnew = voice_at(26, 12);
      CHECK(vnew >= 0 && chr_pv[vnew].vel == 90 && headvel[26] == 127, "  the same key after an octave change: its own velocity, the source's byte 127");
      if (vold >= 0) { feeder[vold][16 / 4] = 0; m_block(vold, 2); ok = 1;
        for (int n = 0; n < 4096; n++) ok &= blk[vold][2][n] == (short)(((n * 7 + 3) * (40 * 258)) >> 15);
        CHECK(ok, "  the earlier note of that key (its key moved to the new note) keeps its velocity"); } }
    set_oct(64); silence();
    midi(chr_tab.b[2].ch, 60, 50);
    { int vm = voice_at(26, 0); ok = vm >= 0 && chr_pv[vm].vel == 50 && headvel[26] == 127;
      for (int n = 0; ok && n < 4096; n++) ok &= blk[vm][0][n] == (short)(((n * 7 + 3) * (50 * 258)) >> 15);
      CHECK(ok, "  a MIDI note at 50: scaled by its own velocity"); }
    midi(chr_tab.b[2].ch, 60, 0); silence();
    pressv(24, 127);
    { int vf = voice_at(26, 0); ok = vf >= 0;
      for (int n = 0; ok && n < 4096; n++) ok &= blk[vf][0][n] == (short)(n * 7 + 3);
      CHECK(ok, "  a note at 127: the source bit for bit, as before"); }
    silence();
    set_mode(64); pressv(24, 40);
    { int vmon = voice_at(26, 0); ok = vmon >= 0 && headvel[26] == 40 && !chr_pv[vmon].vel;
      for (int n = 0; ok && n < 4096; n++) ok &= blk[vmon][0][n] == (short)(n * 7 + 3);
      CHECK(ok, "  MON: Roland's velocity (the pad's byte 40), our stage untouched"); }
    silence(); set_mode(127);
    chr_request(REQOBJ, K_PANEL, 50, 60);
    { int vn = -1; for (int i = 0; i < 12; i++) if (slots[i][15] == 3 && S_PAD(slots[i]) == 50 && !slots[i][22]) vn = slots[i][23];
      ok = vn >= 0 && headvel[50] == 60 && !chr_pv[vn].vel;
      for (int n = 0; ok && n < 4096; n++) ok &= blk[vn][0][n] == (short)(n * 7 + 3);
      CHECK(ok, "  a normal pad: Roland's velocity, untouched"); }
    silence();
    pan_tab.v[26] = -20; pressv(24, 64);                          /* a panned mono source: two channels, pan and velocity */
    { int vp = voice_at(26, 0); ok = vp >= 0;
      if (ok) { P_I(vp, 4) = 2; pan_gl[vp][2] = 0; feeder[vp][16 / 4] = 0; m_block(vp, 0); }   /* started as two channels
                                                                                                (pan_channels, on the unit) */
      for (int n = 0; ok && n < 4096; n++) { int s0 = n * 7 + 3, g = 64 * 258;
        int l = (s0 * ((((32768 << 12) >> 12) * g) >> 15)) >> 15, r = (s0 * (((((30 * 655) << 12) >> 12) * g) >> 15)) >> 15;
        ok &= abs(blk[vp][0][n] - l) <= 1 && abs(blkR[n] - r) <= 1; }
      CHECK(ok, "  a panned POL note (L20, mono source as two channels): both sides x its velocity, the far side x the pan"); }
    pan_tab.v[26] = 0; silence(); }
  /* ---- a pattern's stop (v2.41): Roland posts command 8 with kind 2 to the sample task, which stops the pads a pattern
     started (0x0C083F3C, through its only literal 0x0C088D70: chr_kstop). A one-shot note ends only there. */
  set_mode(127); set_oct(64); silence(); sample(26, 1, 0, 0);    /* the source one-shot: GATE off, LOOP off */
  { unsigned char on0[8] = { 60, 2, 4, 100 }, on7[8] = { 67, 2, 4, 100 }, off7[8] = { 67, 2, 4, 255 };
    int ch = chr_tab.b[2].ch;
    chr_note(on7, orig_note); press(24); midi(ch, 65, 100); release(24);
    chr_play(K_PTN, 50, 100); chr_play(K_PANEL, 70, 100);       /* a pattern's plain pad, a pad played by hand */
    CHECK(kind_of(26, 7) == K_PTN && kind_of(26, 0) == K_PANEL && kind_of(26, 5) == K_MIDI,
          "POL, one-shot: a pattern's note, a key and a MIDI note are voices of their own kinds (2, 6, 3)");
    chr_note(off7, orig_note); CHECK(nvoices(26) == 3, "  GATE off: the pattern's note off doesn't end its note");
    kstops = 0; chr_kstop(K_PTN, m_kstop);
    CHECK(kstops == 1 && nvoices(26) == 2 && !sounding(26, 7) && sounding(26, 0) && sounding(26, 5),
          "  the pattern stops: its note stops; the key's and the MIDI note play on");
    CHECK(led[24] == 1 && led[29] == 1 && !led[31], "  the stopped note's key dark, the others lit");
    CHECK(nvoices(50) == 0 && nvoices(70) == 1, "  a pattern's plain pad stops (Roland's), a pad played by hand plays on");
    silence();
    chr_note(on0, orig_note); chr_note(on7, orig_note); press(24); release(24);
    CHECK(nvoices(26) == 2 && kind_of(26, 0) == K_PANEL && kind_of(26, 7) == K_PTN, "  a pattern's note played again by hand: the hand's now");
    chr_kstop(K_PTN, m_kstop); CHECK(nvoices(26) == 1 && sounding(26, 0), "  the pattern stops: the hand's note plays on");
    silence();
    chr_note(on7, orig_note); chr_kstop(K_MIDI, m_kstop); CHECK(nvoices(26) == 1, "  a stop of another kind: the pattern's note plays on");
    silence();
    /* MON: one voice, so Roland's stop of the source is the note's (as a pad on stock) */
    set_mode(64);
    chr_note(on7, orig_note); CHECK(nvoices(26) == 1 && kind_of(26, 7) == K_PTN, "MON, one-shot: a pattern's note is the pattern's (kind 2)");
    chr_kstop(K_PTN, m_kstop); CHECK(nvoices(26) == 0, "  the pattern stops: the note stops");
    chr_note(on7, orig_note); press(28); release(28);
    CHECK(nvoices(26) == 1 && kind_of(26, 4) == K_PANEL, "  a key played over it: the hand's note now");
    chr_kstop(K_PTN, m_kstop); CHECK(nvoices(26) == 1 && sounding(26, 4), "  the pattern stops: the hand's note plays on");
    silence(); set_mode(127); sample(26, 1, 1, 0); }
  step_pitch_tests();
  printf("%d failures\n", fails);
  return fails != 0;
}
/* ---- core/late.c: a pattern's hit that would wait for the card before it sounds is put on after its first block */
static short whole[8][4096];
static int start_of(int pad, double semis, const char *want, int ready) {   /* the start's steps, and the blocks counted */
  int v = voice_at(pad, semis);
  if (v < 0 || strcmp(steps, want) || P_I(v, 120) != ready || P_I(v, 12) || chr_late.fd || chr_late.go) {
    printf("  (voice %d, steps %s, %d ready, ended %d)\n", v, steps, v < 0 ? -1 : P_I(v, 120), v < 0 ? -1 : P_I(v, 12)); return 0; }
  return 1;
}
static void high_start_tests(void) {
  int v, ok;
  for (int n = 4; n <= 5; n++) {
    nblocks = n; silence(); m_runq(); chunks[50] = 0;
    ptn(50, 100, byte_of(24)); v = voice_at(50, 24); ok = start_of(50, 24, n == 4 ? "12o34" : "12o345", n - 1);
    memcpy(whole, blk[v], sizeof whole); silence(); m_runq(); chunks[50] = 9;
    ptn(50, 100, byte_of(24)); v = voice_at(50, 24);
    ok &= start_of(50, 24, n == 4 ? "1or23q" : "1or23qq", 2) && P_I(v, 84) == 1 && !feeder[v][48 / 4];
    m_runq(); ok &= P_I(v, 120) == n - 1 && players[v][125] == 0 && !memcmp(whole, blk[v], sizeof whole[0] * n);
    CHECK(ok, n == 4 ? "a high hit of a long sample: on after one block, then the card; the four blocks as ever, and counted as ever"
                     : "  five blocks, while it samples: the same");
  }
  nblocks = 4;
  silence(); ptn(50, 100, 0); ok = start_of(50, 0, "12o34", 3); silence(); ptn(50, 100, byte_of(-12)); ok &= start_of(50, -12, "12o34", 3);
  CHECK(ok, "  at its own pitch or lower: Roland's start");
  chunks[40] = 9; silence(); ptn(40, 100, byte_of(12)); ok = start_of(40, 12, "12o34", 3); silence(); ptn(40, 100, byte_of(14)); ok &= start_of(40, 14, "1or23q", 2);
  CHECK(ok, "  mono: from a bit more than an octave up"); m_runq();
  vari_tab.e[50].pos = 20; { double own = 12 * log2(pad_ratio(50) / 65536.0); refills = 0;
    silence(); ptn(50, 100, 0); ok = start_of(50, own, "1or23q", 2) && refills == 1; m_runq();
    CHECK(ok, "  a plain hit of a pad made faster: too"); refills = 0;
    silence(); chr_request(REQOBJ, K_PANEL, 50, 100); ok = start_of(50, own, "r12o34", 3);
    CHECK(ok, "  that pad played by hand: Roland's start, with vari_fill's early load"); }
  vari_tab.e[50].pos = 0;
  silence(); smp_mode = 0; chr_late.n = 2; mock_loaded[50] = 0; { int q = nbq; ptn(50, 100, byte_of(24)); CHECK(nbq == q && !chr_late.fd, "  a hit on a pad without a sample: nothing made"); } mock_loaded[50] = 1;
  srclen = 9000; silence(); ptn(50, 100, byte_of(24)); v = at0(voice_at(50, 24)); ok = P_I(v, 12) == 1 && !strcmp(steps, "1o") && !chr_late.fd; srclen = 1 << 22;
  CHECK(ok, "  a sample that ends in its first block: ended");
  silence(); m_runq(); chunks[50] = chunks[40] = 0;
}
/* ---- step pitch: a pattern's hit at a pitch of its own, on an ordinary pad and on a chromatic bank's source */
static void step_pitch_tests(void) {
  int ok = 1, seen = 0, v;
  sample(26, 1, 1, 0); sample(50, 2, 1, 0); sample(70, 2, 1, 0); sample(40, 1, 1, 1);
  silence(); m_runq();
  CHECK(chr_srcbank(50) < 0 && chr_srcbank(70) < 0 && chr_srcbank(40) < 0, "(pads 40, 50, 70 are ordinary pads)");
  for (int x = 0; x < 256; x++) { int k = semis_of(x);
    ptn(50, 100, x); ok &= nvoices(50) == 1 && sounding(50, k == 99 ? 0 : k); if (k != 99) seen |= 1 << (k & 7), ok &= byte_of(k) == x;
    ptn(50, 255, 255); ok &= nvoices(50) == 0; }
  CHECK(ok && seen == 255, "step pitch: every value of a hit's byte 3: -24..+24 semitones, any other value the pad's own pitch");
  ptn(50, 100, byte_of(0)); v = voice_at(50, 0);
  CHECK(v >= 0 && chr_vratio(50, v, pad_ratio(50)) == UNITY, "  pitch 0: exactly normal speed (stock's path)");
  ptn(50, 60, byte_of(7)); v = voice_at(50, 7); ok = v >= 0 && nvoices(50) == 1 && headvel[50] == 60;
  CHECK(ok, "  a later hit of the pad cuts the last one; Roland's velocity");
  CHECK(ok && attack[at0(v)] == chr_vratio(50, v, UNITY) && near(attack[v], 7), "  its first blocks are at its pitch");
  ptn(70, 100, byte_of(-12)); CHECK(sounding(50, 7) && sounding(70, -12), "  two pads, each at its own");
  chr_request(REQOBJ, K_PANEL, 50, 100); CHECK(sounding(50, 0) && nvoices(50) == 1 && sounding(70, -12), "  the pad played by hand after it: its own pitch");
  ptn(50, 100, byte_of(5)); ptn(50, 100, 0); CHECK(sounding(50, 0), "  a hit without a pitch after one with: the pad's own");
  { int e = mock_loaded[50]; mock_loaded[50] = 0; ptn(50, 100, byte_of(9)); mock_loaded[50] = e;
    chr_request(REQOBJ, K_PANEL, 50, 100); CHECK(sounding(50, 0), "  a hit on a pad without a sample: its pitch is not left for the next start"); }
  silence(); smp_mode = 1; ptn(50, 100, 0); ptn(70, 100, 0);
  slots[0][17] = 2; refused = 0; { unsigned char keep[12][32]; memcpy(keep, slots, sizeof keep);
    for (int i = 0; i < 12; i++) if (slots[i][15] == 0) { slots[i][15] = 3; slots[i][22] = 1; S_PAD(slots[i]) = 99; }
    for (int i = 0; i < 12; i++) slots[i][22] = 1;                /* nothing to steal: Roland refuses the start */
    ptn(40, 100, byte_of(9)); ok = refused == 1; memcpy(slots, keep, sizeof keep); }
  smp_mode = 0; chr_request(REQOBJ, K_PANEL, 40, 100);
  CHECK(ok && sounding(40, 0), "  a start Roland refuses: its pitch is not left for the next one either");
  silence(); ptn(40, 100, byte_of(-24)); v = at0(voice_at(40, -24)); m_restart(v, 0x0C094130u);
  CHECK(near(attack[v], -24), "  LOOP: each turn keeps the pitch");
  silence(); pan_tab.v[40] = 10; vari_tab.e[40].pos = 20;
  { double own = 12 * log2(pad_ratio(40) / 65536.0); ptn(40, 100, byte_of(24)); ptn(50, 100, byte_of(24));
    v = voice_at(40, own + 24); CHECK(v >= 0 && own > 0.5 && sounding(50, 24), "  varispeed: multiplied"); }
  pan_tab.v[40] = 0; vari_tab.e[40].pos = 0;
  { unsigned m = chr_vratio(50, voice_at(50, 24), 0x3FFFFu); CHECK(m == V_MAX, "  at most just under 8x"); }
  silence(); ptn(50, 100, byte_of(12)); v = at0(voice_at(50, 12)); ok = sounding(50, 12);
  P_I(v, 4) = 2; feeder[v][16 / 4] = 0; vari_vs[v].nxt = 0; chr_pblk = 0; m_block(v, 0);
  CHECK(!chr_pblk, "  not a POL note's block (chr_fillbrk)");
  for (int n = 8; n < 64; n++) ok &= abs(blk[v][0][n] - (2 * n * 7 + 3)) <= 14;
  CHECK(ok, "  an octave up: every other frame of the source, at the source's level");
  high_start_tests();
  /* an ordinary pad that becomes a POL bank's source while it sounds */
  set_mode(127); silence(); press(31); release(31); chr_tab.b[2].src = 0; silence();      /* (a key's pitch was the last tag) */
  chr_request(REQOBJ, K_PANEL, 26, 100); v = at0(voice_at(26, 0)); ok = sounding(26, 0); chr_tab.b[2].src = 27;
  CHECK(ok && chr_vratio(26, v, UNITY) == UNITY, "  a pad made a POL source while it sounds: still its own pitch");
  chr_tab.b[2].src = 0; silence(); ptn(26, 100, byte_of(5)); v = at0(voice_at(26, 5)); ok = sounding(26, 5); chr_tab.b[2].src = 27;
  CHECK(ok && near(chr_vratio(26, v, UNITY), 5), "    or its step's");
  /* a chromatic bank's source, by its pad note in a pattern */
  for (int pol = 0; pol < 2; pol++) {
    set_mode(pol ? 127 : 64); set_oct(100); silence();
    ptn(26, 100, byte_of(-5)); ok = nvoices(26) == 1 && sounding(26, -5);
    ptn(26, 100, byte_of(3)); ok &= nvoices(26) == 1 && sounding(26, 3);
    CHECK(ok, pol ? "  the source of a POL bank: from the sample's own pitch, one voice" : "  the source of a MON bank: from the sample's own pitch, not the octave's; one voice");
    ptn(26, 100, 0); CHECK(nvoices(26) == 1 && sounding(26, 0), "    without a pitch: its own");
    press(24); CHECK(sounding(26, 12), "    a key by hand: the key's"); release(24);
    silence(); ptn(26, 100, byte_of(3)); v = voice_at(26, 3); chr_tab.b[2].src = 0;
    CHECK(near(chr_vratio(26, v, UNITY), 3), "    the bank turned off meanwhile: the step's pitch stays");
    chr_tab.b[2].src = 27; silence(); set_mode(pol ? 127 : 64); press(28); v = voice_at(26, 16); chr_tab.b[2].src = 0;
    CHECK(v >= 0 && chr_vratio(26, v, UNITY) == UNITY, "    turned off under a key's note: the pad's own pitch, as before");
    chr_tab.b[2].src = 27; release(28); }
  silence();
}
