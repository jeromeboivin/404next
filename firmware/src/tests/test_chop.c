/* Host test: chop mode (chop.c). vari.c is compiled for the PC against a model of the Roland parts chop mode leans
   on: the PAD_INFO table and the pointer table Roland reaches it through, the per-pad head buffers (file handles,
   the pad they are filled from, Roland's load / fill / close, and the PAD_INFO entry reset the close does by pad
   number), the MARK command (posted by the tick, handled in the "sample task"), Roland's delete / copy / exchange
   workers and its PAD_INFO save, and a small card. The model is what the firmware does as traced in
   docs/DEV_NOTES.md; it is not the hardware. */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
static int prm[64], patt = 1200; static char shbuf[8]; static int shows;
static int mock_cur = 26, mock_bank = 2;
static int g(int id, int pad) { if (id == 52) return mock_cur; if (id == 53) return mock_bank; return prm[id]; }
static int dv(int a, int b) { return a / b; }
static int pt(void) { return patt * 10; }
static void sn(int n) {}
static void ss(const char *s, int f) { shows++; if ((unsigned long)s >= 0x0C080000 && (unsigned long)s < 0x0C140000) strcpy(shbuf, "OFF"); else strncpy(shbuf, s, 7); }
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
/* ---- Roland's PAD_INFO table and its pointers */
static unsigned char padinfo[120 * 32] __attribute__((aligned(8)));
static unsigned char *padptr[120];
#define PADINFO ((const unsigned char *)padinfo)
#define PADPTR  padptr
#define PAD_E(pad) ((const unsigned char *)padptr[pad])
static void reset_entry(int pad) {                      /* Roland's 0x0C089BFC: the entry of an empty pad */
  unsigned *w = (unsigned *)(padinfo + pad * 32); unsigned char *e = padinfo + pad * 32;
  memset(e, 0, 32); w[0] = w[1] = w[2] = w[3] = 512; e[16] = 127; e[19] = 1; e[21] = 1; e[22] = 2;
}
static int resets[120];                                  /* entry resets that reached Roland's table */
static void orig_reset(int pad) { resets[pad]++; reset_entry(pad); }
/* ---- the card: our settings files, and the sample files (named after their pad) */
static char fname[8][40]; static unsigned char fdata[8][1600]; static int flen[8], fpos[8], fwrites, fw[8], fseq[8];
static int slot_of(const char *p) { for (int i = 0; i < 8; i++) if (!strcmp(fname[i], p)) return i; for (int i = 0; i < 8; i++) if (!fname[i][0]) { strcpy(fname[i], p); return i; } abort(); }
static void lk(int n) {}
static int cr(const char *p) { int s = slot_of(p); flen[s] = 0; fpos[s] = 0; return s; }
static int op(const char *p, int m) { for (int i = 0; i < 8; i++) if (!strcmp(fname[i], p) && flen[i]) { fpos[i] = 0; return i; } return -1; }
static int rd(int f, void *b, int n) { int k = flen[f] - fpos[f]; if (k > n) k = n; if (k < 0) k = 0; memcpy(b, fdata[f] + fpos[f], k); fpos[f] += k; return k; }
static int wr(int f, const void *b, int n) { if (fpos[f] + n > 1600) abort(); memcpy(fdata[f] + fpos[f], b, n); fpos[f] += n; if (fpos[f] > flen[f]) flen[f] = fpos[f]; fwrites++; fw[f]++; fseq[f] = fwrites; return n; }
static int cardok(void) { return 1; }
static unsigned char smp[120];                           /* a sample file exists for this pad number */
static int opens[120], bad_close;                        /* handles open on each pad's file (2 per loaded buffer) */
#define H(pad) (1000 + (pad))                            /* a handle on the file of `pad` */
static void cl(int f) { if (f >= 1000) { if (f >= 1120 || opens[f - 1000] <= 0) bad_close++; else opens[f - 1000]--; } else if (f < 0 || f >= 8) bad_close++; }
#define R_LOCK lk
#define R_UNLOCK lk
#define R_CREATE cr
#define R_OPEN op
#define R_READ rd
#define R_WRITE wr
#define R_CLOSE cl
#define R_CARDOK cardok
/* ---- Roland's head buffers. Filled from the points of the pad in the buffer (through the pointer table); a region
   shorter than a block, or a failed read, closes the buffer, and the close resets that pad's PAD_INFO entry. */
static unsigned char heads[120][90684] __attribute__((aligned(8)));
#define HEADBUF(p) (heads[p])
struct ld { int file; unsigned start, end; };            /* what a buffer holds: whose file, from where to where */
static struct ld held[120];
static int loads[120], fills[120], load_calls;
static void chop_reset(int pad, void (*orig)(int));
static int bufno(unsigned char *buf) { return (int)((buf - heads[0]) / 90684); }
static void r_close(unsigned char *buf) {                /* Roland's 0x0C08A880 */
  int *h = (int *)(buf + 90152);
  cl(h[0]); h[0] = -1; cl(h[1]); h[1] = -1;
  held[bufno(buf)].file = -1;
  chop_reset(buf[90168], orig_reset);                    /* its reset literal -> reset_stub -> chop_reset */
}
static void r_fillhead(unsigned char *buf) {             /* Roland's 0x0C08A8CC */
  const unsigned char *e = padptr[buf[90168]]; const unsigned *w = (const unsigned *)e;
  int *h = (int *)(buf + 90152), b = bufno(buf);
  if (h[0] < 1000) abort();                              /* Roland would seek / read on a closed handle */
  fills[b]++;
  if (w[3] - w[2] < (e[22] == 2 ? 4096u : 2048u) || w[2] == w[3]) { r_close(buf); return; }
  held[b].file = h[0] - 1000; held[b].start = w[2]; held[b].end = w[3];
}
static int path_opens[120], refused;                     /* opens by path, and those the file system refused */
static unsigned dend[120];                               /* a pad file's exact data end (0: smp x 100000) */
/* the FAT driver's open (0x0C0D6B74) asks its open-file table for the file (0x0C0DB59C: 0 found, -1 not) through
   its own literal -> isopen_stub -> chop_isopen; anything but -1 and the open fails with -5 */
static int chop_isopen(void *vol, unsigned cl, void *out, int (*orig)(void *, unsigned, void *));
static int mock_lookup(void *vol, unsigned cl, void *out) { return opens[cl] ? 0 : -1; }
static int r_loadpad(unsigned char *buf, int pad) {      /* Roland's 0x0C08AAEC: the file named after `pad` */
  int *h = (int *)(buf + 90152), b = bufno(buf);
  load_calls++; loads[b]++;
  if (h[0] >= 0) abort();                                /* Roland doesn't close what the buffer had open */
  buf[90168] = (unsigned char)pad;
  if (!smp[pad]) { h[1] = -1; return 0; }
  path_opens[pad]++;
  if (chop_isopen(0, (unsigned)pad, 0, mock_lookup) != -1) { refused++; h[1] = -5; return 0; }   /* open already */
  h[1] = H(pad); opens[pad]++;
  h[0] = H(pad); opens[pad]++;
  if (*(const unsigned *)(padptr[pad] + 4) != (dend[pad] ? dend[pad] : smp[pad] * 100000u)) { r_close(buf); return 0; }   /* "header check" */
  r_fillhead(buf);
  return 1;
}
#define R_LOADPAD  r_loadpad
#define R_FILLHEAD r_fillhead
static int posts, queued;                                /* the MARK command, posted with our argument */
static void postmark(int unused, int arg) { posts++; if (arg == 0x4348) queued++; }
#define R_POSTMARK postmark
#include "mock_chr.h"
static unsigned char playing[120]; static int stopped[120];
static int multi_playing(int pad) { return pad >= 0 && pad < 120 && playing[pad]; }
static void multi_stop(int pad, int how) { if (pad >= 0 && pad < 120) { playing[pad] = 0; stopped[pad]++; } }
static int mock_ui = 1;                                  /* the first page has been shown */
#undef CURPAGE
#define CURPAGE (mock_ui ? (const void *)mock_page : (const void *)0)
#undef R_PLAYING
#undef R_STOPPAD
#define R_PLAYING multi_playing
#define R_STOPPAD multi_stop
#include "vari.c"
#include "ratio.c"
static unsigned mock_ratio_now(int pad) { return chr_ratio(pad, pad_ratio(pad)); }

/* the file a pad's buffer plays (-1: nothing loaded) */
static int hf(int p) { return ((int *)(heads[p] + 90152))[0] >= 0 ? held[p].file : -1; }
static int fails = 0;
#define CHECK(c, what) do { int ok_ = (c); printf("%s: %s\n", ok_ ? "ok  " : "FAIL", what); if (!ok_) fails++; } while (0)
static const char *CPATH = "/ROLAND/SP-404SX/SMPL/CHOP.BIN";
static int file_of(const char *p) { for (int i = 0; i < 8; i++) if (!strcmp(fname[i], p) && flen[i]) return i; return -1; }
/* ---- the play page */
static int pevs; static struct event last; static int pev_orig(void *page, struct event *e) { pevs++; last = *e; return 0; }
static int ev(int type, int id, int val) { struct event e = { type, (unsigned char)id, (signed char)val }; int n = pevs; mock_page[0] = VT_PLAY; mute_page_event(0, &e, pev_orig); return pevs > n; }
static int btn(int id, int val) { if (id == BTN_MARK) mock_mark = val; return ev(0, id, val); }
static int knob(int id, int val) { return ev(1, id, val); }
static void open_menu(int pad) { mock_cur = pad; mock_bank = pad / 12; mock_shift = 1; btn(BTN_MARK, 1); mock_shift = 0; btn(BTN_MARK, 0); }
static void confirm(void) { btn(BTN_REC, 1); btn(BTN_REC, 0); }
static int pg_none(void *page) { return 0; }
static void refresh(void) { mute_page_refresh(0, pg_none); }
/* the note handler's play request for a pad (kind 6 panel, 3 MIDI, 2 pattern): 1 if it reached Roland's request */
static int req(int kind, int pad) { int n = mock_reqs; chr_request(0, kind, pad, 100); return mock_reqs > n; }
/* ---- the sample task: Roland's MARK command handler, and one background tick */
static int marks; static int orig_mark(unsigned char *e) { marks++; return 7; }
static int cmds;
static void run_cmds(void) { while (queued) { unsigned char e[16] = { 0xA4, 6, 0, 13, 0, 0, 0x43, 0x48 }; queued--; cmds++; chop_cmd(e, orig_mark); } }
static void tick(void) { chop_tick(0, 100); }
static void work(int n) { while (n--) { tick(); run_cmds(); } }             /* n ticks, each followed by its command */
/* ---- a card with samples: pad p of length len * 100000 bytes (+ header), stereo WAV, its own points */
static unsigned char snap[120 * 32];
static void sample(int pad, int len, unsigned start, unsigned end, int ch) {
  unsigned *w = (unsigned *)(padinfo + pad * 32); unsigned char *e = padinfo + pad * 32;
  reset_entry(pad); smp[pad] = (unsigned char)len;
  w[1] = len * 100000u; w[2] = start ? start : 512; w[3] = end ? end : w[1]; e[22] = (unsigned char)ch; e[18] = 1; e[19] = 0; e[16] = 100;
  ((unsigned *)e)[6] = 1200 + pad;
}
/* Roland's PAD_INFO load (command 18): every pointer back on the table, every buffer loaded from its own file */
static void roland_load(void) {                         /* (the card (re)mounted: every handle is gone first) */
  for (int p = 0; p < 120; p++) {
    int *h = (int *)(heads[p] + 90152);
    padptr[p] = padinfo + p * 32;
    if (h[0] >= 0) { cl(h[0]); cl(h[1]); } h[0] = h[1] = -1; held[p].file = -1;
  }
  for (int p = 0; p < 120; p++) if (!r_loadpad(heads[p], p)) reset_entry(p);
  vari_need_load = 2;                                    /* load_stub */
}
static void new_card(void) {
  memset(fname, 0, sizeof fname); memset(flen, 0, sizeof flen); memset(smp, 0, sizeof smp); memset(opens, 0, sizeof opens);
  memset(heads, 0, sizeof heads);
  for (int p = 0; p < 120; p++) { reset_entry(p); padptr[p] = padinfo + p * 32; ((int *)(heads[p] + 90152))[0] = ((int *)(heads[p] + 90152))[1] = -1; held[p].file = -1; }
  /* bank C (pads 24..35): 24, 26, 27, 29, 31 hold samples; 26 is the source in most cases */
  sample(24, 3, 0, 0, 2); sample(26, 20, 4096 + 512, 1600512, 2); sample(27, 5, 0, 0, 1); sample(29, 7, 0, 0, 2); sample(31, 9, 0, 0, 2);
  sample(2, 4, 0, 0, 2); sample(50, 12, 0, 0, 2); sample(55, 6, 0, 0, 2); sample(84, 5, 0, 0, 2);
  roland_load(); work(3);
  memcpy(snap, padinfo, sizeof snap);
  memset(resets, 0, sizeof resets); memset(stopped, 0, sizeof stopped); bad_close = 0;
}
static int table_same(void) { return !memcmp(snap, padinfo, sizeof snap); }
static int no_resets(void) { for (int p = 0; p < 120; p++) if (resets[p]) return 0; return 1; }
/* every handle is one a loaded buffer holds: 2 per buffer, on the file the buffer plays */
static int handles_ok(void) {
  int want[120] = { 0 };
  for (int p = 0; p < 120; p++) { int *h = (int *)(heads[p] + 90152); if (h[0] >= 0) { if (h[0] != h[1] || hf(p) != h[0] - 1000) return 0; want[h[0] - 1000] += 2; } }
  return !memcmp(want, opens, sizeof want) && !bad_close;
}
static int own(int p) {                                  /* pad p is its own pad again: pointer, buffer */
  const unsigned *w = (const unsigned *)(padinfo + p * 32);
  if (padptr[p] != padinfo + p * 32) return 0;
  if (!smp[p]) return hf(p) < 0;
  return hf(p) == p && held[p].start == w[2] && held[p].end == w[3] && heads[p][90168] == p;
}
/* the slot of a chopped bank, in our table or in a copy of CHOP.BIN (0: not chopped) */
static struct chop *slot_in(struct chopf *f, int bank) { for (int s = 0; s < CHOP_SLOTS; s++) if (f->s[s].on && f->s[s].bank == bank) return &f->s[s]; return 0; }
static struct chop *cb(int bank) { return slot_in(&chop_tab, bank); }
static int nchopped(void) { int k = 0; for (int s = 0; s < CHOP_SLOTS; s++) k += chop_tab.s[s].on != 0; return k; }
static int todo_left(void) { return (chop_st.todo[0] | chop_st.todo[1] | chop_st.todo[2] | chop_st.todo[3]) != 0; }
static struct chopf cfile;
static struct chopf *card_chop(void) { memcpy(&cfile, fdata[file_of(CPATH)], sizeof cfile); return &cfile; }
/* pads first..first+n-1 are the n equal slices of src's region; the pads above are their own */
static int sliced(int src, int n) {
  const unsigned *sw = (const unsigned *)(snap + src * 32); const unsigned char *se = snap + src * 32;
  int first = src / 12 * 12; unsigned a = sw[2], len = (sw[3] - sw[2]) / n; struct chop *t = cb(src / 12);
  if (!t || !(chop_st.ready >> (t - chop_tab.s) & 1) || t->src != src || t->n != n) return 0;
  for (int i = 0; i < n; i++) {
    int p = first + i; const unsigned char *e = padptr[p]; const unsigned *w = (const unsigned *)e;
    if (e != t->sh[i]) return 0;
    if (w[0] != sw[0] || w[1] != sw[1] || w[2] != a || (i == n - 1 ? w[3] != sw[3] : (w[3] - a > len + 4 || w[3] - a + 4 < len)) || (w[2] - sw[2]) % 4) return 0;
    if (e[16] != se[16] || e[17] != se[17] || e[18] != 0 || e[19] != se[19] || e[20] != se[20] || e[21] != se[21] || e[22] != se[22] || e[23] != se[23] || w[6] != sw[6] || w[7] != sw[7]) return 0;
    if (hf(p) != src || held[p].start != w[2] || held[p].end != w[3] || heads[p][90168] != p) return 0;
    a = w[3];
  }
  for (int p = first + n; p < first + 12; p++) if (!own(p)) return 0;
  return 1;
}
static void chop(int pad, int n) { open_menu(pad); knob(1, 64); knob(2, (n - 2) * 127 / 10); confirm(); }
static void copy_roland_save(void) {                     /* Roland's PAD_INFO save: its table check, then the write */
  for (int p = 0; p < 120; p++) padptr[p] = padinfo + p * 32;   /* 0x0C089C44 */
  chop_repoint();                                              /* reval_stub */
}
static int job_calls; static int job_ok(void) { job_calls++; return 0; }
/* Roland's copy worker (0x0C087A64), as traced: the pads from params 60 / 61; the file names from the pad numbers
   (0x0C0953FC, through the worker's own literal -> path_stub -> chop_cpath); the source's entry read through the
   pointer table; both head buffers closed (each close resets its pad's entry by number); both entries = the
   source's; the source's file opened by name (refused while anything has it open), copied; PAD_INFO saved; both
   pads loaded again. 0 = done. */
static int mock_pathfn(char *buf, int pad) { *(int *)buf = pad; return 0; }
static void roland_close(int pad) { if (hf(pad) >= 0 || ((int *)(heads[pad] + 90152))[0] >= 0) r_close(heads[pad]); else chop_reset(heads[pad][90168], orig_reset); }
static int job_copy_roland(void);
static int probe_pad = -1, probe_seen = 7;                /* the driver's answer for a file open already, mid-copy */
static int job_probe(void) { probe_seen = chop_isopen(0, (unsigned)probe_pad, 0, mock_lookup); return job_copy_roland(); }
static int job_copy_roland(void) {
  int a = prm[60], b = prm[61], fa; char pa[8]; unsigned char ea[32];
  chop_cpath(pa, a, mock_pathfn); fa = *(int *)pa;
  memcpy(ea, padptr[a], 32);
  heads[a][90168] = (unsigned char)a; heads[b][90168] = (unsigned char)b;
  roland_close(a); roland_close(b);
  memcpy(padptr[a], ea, 32); memcpy(padptr[b], ea, 32);
  if (!smp[fa] || opens[fa]) return 1;
  smp[b] = smp[fa];
  copy_roland_save();
  r_loadpad(heads[a], a); r_loadpad(heads[b], b);
  return 0;
}
static int erased = -1; static void orig_erase(int pad) { erased = pad; }

int main(void) {
  /* ---- the menu */
  new_card();
  open_menu(26);
  CHECK(mute_st.open && !strcmp(shbuf, "OFF") && mock_led[LED_MARK] == 2, "SHIFT + MARK: the menu opens on the mute group (OFF), MARK blinks");
  { int ok = 1, prev = 0; for (int v = 0; v < 128; v++) { int r = knob(1, v); if (r || chop_st.m_mode < prev || strcmp(shbuf, chop_st.m_mode ? "EqL" : "OFF") || chop_st.m_mode != (v >= 43)) ok = 0; prev = chop_st.m_mode; }
    CHECK(ok, "CTRL 2: OFF in the left third, EqL from there on; taken by the menu"); }
  { int ok = 1, prev = 2, lo[13], hi[13]; for (int i = 0; i < 13; i++) { lo[i] = 999; hi[i] = -1; }
    for (int v = 0; v < 128; v++) { char t[8]; int n; knob(2, v); n = chop_st.m_n; sprintf(t, "C%2d", n); if (n < prev || n < 2 || n > 12 || strcmp(shbuf, t)) ok = 0; prev = n; if (n <= 12) { if (v < lo[n]) lo[n] = v; if (v > hi[n]) hi[n] = v; } }
    for (int n = 2; n <= 12; n++) if (hi[n] - lo[n] + 1 < 10) ok = 0;
    CHECK(ok && lo[2] == 0 && hi[12] == 127, "CTRL 3: C 2 fully left .. C12 fully right, every count, zones of at least 10 positions"); }
  knob(0, 127); CHECK(!strcmp(shbuf, "M10") && mute_st.g[26] == 10, "CTRL 1 is still the mute group");
  mute_st.g[26] = 0; mute_st.dirty = 0;
  CHECK(!chop_st.go && table_same(), "turning the knobs changes nothing yet");
  CHECK(mock_led[LED_REC] == 2, "  (CTRL 2 left at EqL: REC blinks)");
  knob(1, 0); CHECK(!mock_led[LED_REC], "  CTRL 2 back to OFF on a normal bank: REC doesn't blink, nothing to confirm");
  { int r = btn(BTN_REC, 1);
    CHECK(r && last.id == BTN_REC && !mute_st.open && !chop_st.go && !mock_led[LED_MARK], "REC with nothing to confirm: the menu closes, Roland gets REC (sampling)"); }
  CHECK(btn(BTN_REC, 0), "  and its release");
  open_menu(26); CHECK(chop_st.m_mode == 0, "the menu opens with chop mode at OFF whatever CTRL 2 was left at");
  knobs[2] = 127; btn(BTN_BPM, 1); open_menu(26); CHECK(chop_st.m_n == 12, "  and the slices where CTRL 3 is");
  knob(1, 100); btn(1, 1);
  CHECK(!mute_st.open && !chop_st.go && !mock_led[LED_REC], "another pad: the menu closes, nothing confirmed, REC stops blinking");
  open_menu(26); confirm(); CHECK(!chop_st.go, "CTRL 2 not turned: REC only closes");
  /* REC confirms; it blinks while there is something to confirm; MARK closes without confirming */
  open_menu(26); knob(2, 0); CHECK(!mock_led[LED_REC], "CTRL 3 turned, CTRL 2 still OFF: REC doesn't blink");
  knob(1, 100); CHECK(mock_led[LED_REC] == 2 && mock_led[LED_MARK] == 2, "CTRL 2 to EqL: REC blinks (MARK too: the menu is open)");
  mock_led[LED_REC] = 0; refresh(); CHECK(mock_led[LED_REC] == 2, "  the play page refresh keeps REC blinking");
  { int r = btn(BTN_MARK, 1); CHECK(!r && !mute_st.open && !chop_st.go && !mock_led[LED_REC] && !mock_led[LED_MARK], "MARK: the menu closes, nothing confirmed, not passed to Roland (no start / end point set)"); }
  CHECK(!btn(BTN_MARK, 0) && btn(BTN_MARK, 1) && btn(BTN_MARK, 0), "  its release is taken; the next MARK is Roland's");
  open_menu(26); knob(1, 100);
  { int r = btn(BTN_REC, 1); CHECK(!r && !mute_st.open && chop_st.go == 1 && chop_st.r_src == 26 && chop_st.r_n == 12 && !mock_led[LED_REC], "REC while it blinks: the chop is requested, the menu closes, Roland doesn't get REC (no sampling page)"); }
  CHECK(!btn(BTN_REC, 0), "  its release is taken too");
  CHECK(btn(BTN_REC, 1) && btn(BTN_REC, 0), "  after that REC is Roland's again");
  chop_st.go = 0;
  open_menu(26); knob(1, 100); btn(BTN_REC, 1); btn(BTN_BPM, 1); chop_st.go = 0;
  CHECK(btn(BTN_REC, 1) && btn(BTN_REC, 0), "REC's release lost to another page: the next REC press and release are Roland's");

  /* ---- chopping: 20 * 100000-byte sample on pad 26 (bank C pad 3), region 4608 .. 1600512, into 8 */
  vari_tab.e[26].pos = 7; mute_st.g[26] = 3; pan_tab.v[26] = -20; vari_tab.e[24].pos = -5; mute_st.g[27] = 9; pan_tab.v[29] = 33;
  playing[24] = playing[26] = playing[33] = playing[50] = 1;
  int po26 = path_opens[26];
  chop(26, 8);
  CHECK(chop_st.go == 1 && chop_st.r_src == 26 && chop_st.r_n == 8 && !chop_st.ready && own(24) && own(26), "REC with EqL / C 8: a request, nothing touched in the UI task");
  CHECK(req(K_PANEL, 33) && req(K_PANEL, 24), "  until the slices are in place, every pad of the bank still plays");
  { int p0 = posts; tick(); CHECK(posts == p0 + 1 && queued == 1, "the next tick posts the MARK command with our argument"); tick(); tick(); CHECK(posts == p0 + 1, "  once, while it is on its way"); }
  { int l0 = load_calls; run_cmds();
    CHECK(chop_st.ready && cb(2) && padptr[24] == cb(2)->sh[0] && padptr[31] == cb(2)->sh[7] && padptr[32] == padinfo + 32 * 32 && load_calls == l0,
          "first command: the 8 slices' entries are in place, pads 9..12 keep theirs; no card access yet");
    CHECK(!playing[24] && !playing[26] && playing[33] && playing[50] && hf(24) < 0 && hf(31) < 0 && own(32), "  the slices' pads are stopped and unloaded; other pads play on"); }
  { int ok = 1; for (int i = 0; i < 8; i++) { int l0 = load_calls; tick(); run_cmds(); if (load_calls - l0 != 1 || hf(24 + i) != 26) ok = 0; if (i < 7 && hf(25 + i) >= 0) ok = 0; }
    CHECK(ok, "then one head buffer per tick, each from the source's file"); }
  { int p0 = posts; work(5); CHECK(posts == p0 && !todo_left(), "nothing more is posted when all are loaded"); }
  CHECK(sliced(26, 8), "pads 1..8: 8 equal slices of the region, in order, 4-byte steps, LOOP off, GATE and the rest as the source's");
  CHECK(padinfo[26 * 32 + 18] == 1 && padinfo[26 * 32 + 19] == 0 && padptr[25][18] == 0 && padptr[25][19] == 0,
        "  (the source: LOOP on, GATE off; a slice: LOOP off, GATE off as the source)");
  CHECK(table_same() && no_resets(), "Roland's PAD_INFO table is untouched");
  CHECK(handles_ok() && opens[26] == 16 && !opens[24] && !opens[27], "file handles: the source's file 8 times, the hidden pads' files closed");
  CHECK(!refused && path_opens[26] == po26 + 8 && !chop_st.guard, "  each slice opened the source's file itself: the FAT driver's 'open already' check is answered 'no' while a slice loads");
  CHECK(chop_isopen(0, 26, 0, mock_lookup) == 0 && chop_isopen(0, 119, 0, mock_lookup) == -1, "  at any other time the driver's own answer stands (an open file: found; another: not)");
  { int ok = 1; for (int i = 0; i < 8; i++) if (vari_tab.e[24 + i].pos != 7 || mute_st.g[24 + i] != 3 || pan_tab.v[24 + i] != -20) ok = 0;
    CHECK(ok && cb(2)->real[0][0] == -5 && cb(2)->real[1][3] == 9 && cb(2)->real[2][5] == 33 && cb(2)->real[0][2] == 7, "the slices have the source's speed, mute group and pan; the pads' own are kept aside"); }
  /* what can be triggered in the chopped bank (as in a chromatic bank): pads and MIDI play the slices only */
  CHECK(req(K_PANEL, 24) && req(K_PANEL, 31) && req(K_MIDI, 28), "a slice's pad plays (panel, MIDI)");
  { int r0 = mock_reqs; int r = chr_request(0, K_PANEL, 32, 100);
    CHECK(!r && mock_reqs == r0, "a pad above the slices (pad 9): its press doesn't reach Roland's request"); }
  CHECK(!req(K_PANEL, 35) && !req(K_MIDI, 33), "  pad 12, and MIDI on the SP's own channel to a pad above the slices: the same");
  CHECK(req(2, 33), "  pattern playback still plays it (as in a chromatic bank: patterns use normal pads)");
  CHECK(req(K_PANEL, 36) && req(K_PANEL, 23) && req(K_MIDI, 2), "pads of other banks play as usual");
  /* X.ON on the main screen, as C.ON for a chromatic bank: on entering the page and after a pad of the bank */
  mock_bank = 2; chr_page_enter(0, pg_none); mock_msg = 0; refresh();
  CHECK(mock_msg && !strcmp(mock_msg, "X.ON"), "main screen entered on the chopped bank: X.ON");
  { int m0 = mock_msgs; refresh(); CHECK(mock_msgs == m0, "  once: later refreshes draw nothing"); }
  mock_msg = 0; req(K_PANEL, 25); refresh(); CHECK(mock_msg && !strcmp(mock_msg, "X.ON"), "  again after a slice is played");
  mock_msg = 0; req(K_PANEL, 33); refresh(); CHECK(mock_msg && !strcmp(mock_msg, "X.ON"), "  and after a (silent) pad above the slices");
  mock_bank = 0; chr_page_enter(0, pg_none); mock_msg = 0; refresh(); req(K_PANEL, 2); refresh();
  CHECK(!mock_msg, "a bank that isn't chopped: no X.ON");
  mock_bank = 2; chr_tab.b[2].src = 28; chr_page_enter(0, pg_none); mock_msg = 0; refresh();
  CHECK(mock_msg && !strcmp(mock_msg, "C.ON"), "a bank both chromatic and chopped: C.ON");
  chr_tab.b[2].src = 0; chr_st.show = 0;
  /* a bank button on the main screen: the text of the bank now shown, without a pad being pressed */
  mock_bank = 0; chr_page_enter(0, pg_none); refresh();
  mock_bank = 2; mock_msg = 0; { int r = btn(27, 1); refresh(); CHECK(r && mock_msg && !strcmp(mock_msg, "X.ON"), "bank button to the chopped bank: Roland's, then X.ON at once"); }
  btn(27, 0); mock_msg = 0; refresh(); CHECK(!mock_msg, "  (its release draws nothing more)");
  mock_bank = 0; mock_msg = 0; btn(25, 1); refresh(); CHECK(!mock_msg, "bank button to a bank that isn't chopped or chromatic: nothing");
  chr_tab.b[3].src = 40; mock_bank = 3; mock_msg = 0; btn(28, 1); refresh();
  CHECK(mock_msg && !strcmp(mock_msg, "C.ON"), "bank button to a chromatic bank: C.ON at once");
  chr_tab.b[3].src = 0; mock_bank = 2; mock_msg = 0; btn(BTN_BPM, 1); refresh(); CHECK(!mock_msg, "another button: no text of ours");
  chr_st.show = 0; chr_st.want = 0;
  CHECK(PAD_E(25)[22] == 2 && pad_fp(25) == 0 && pad_fp(26) == cb(2)->fp, "pan's channel lookup sees the slice; fingerprints see the pads' own samples");
  work(12); CHECK(file_of(CPATH) >= 0 && flen[file_of(CPATH)] == (int)sizeof chop_tab + 4 && sizeof chop_tab == 4 + CHOP_SLOTS * sizeof(struct chop), "CHOP.BIN is written about a second later (table + checksum)");
  { int w0 = fwrites; work(30); CHECK(fwrites == w0, "  once"); }

  /* ---- copying a slice to another pad with Roland's COPY: a pad of its own, with the source's file and the slice */
  { unsigned char e27[32]; char pa[8]; int r0 = refused; memcpy(e27, padptr[27], 32);
    chop_cpath(pa, 27, mock_pathfn); CHECK(*(int *)pa == 27, "(outside a copy, the copy worker's file names are the pads' own)");
    prm[60] = 27; prm[61] = 40;
    CHECK(chop_xop(job_copy_roland, 0) == 0 && smp[40] == smp[26] && !memcmp(padinfo + 40 * 32, e27, 32),
          "copy of a slice (pad 4) to an empty pad: Roland copies the source's file; the new pad has the slice's entry (points, GATE, LOOP)");
    CHECK(own(40) && vari_tab.e[40].pos == 7 && mute_st.g[40] == 3 && pan_tab.v[40] == -20 && no_resets() && !chop_st.guard,
          "  it is a pad of its own, loaded from its own file, with the slice's speed / group / pan; no entry reset");
    CHECK(hf(24) < 0 && hf(27) < 0 && hf(31) < 0, "  the bank's slices were closed for it (Roland opens the source's file by name)");
    work(12); memcpy(snap + 40 * 32, padinfo + 40 * 32, 32);
    CHECK(sliced(26, 8) && table_same() && handles_ok() && refused == r0, "  and are loaded again afterwards; nothing else has changed");
    prm[60] = 27; prm[61] = 41; smp[26] = 0;
    CHECK(chop_xop(job_copy_roland, 0) != 0 && !chop_st.guard, "a copy that fails (Roland's error): passed on"); smp[26] = 20;
    work(12); memcpy(padinfo + 41 * 32, snap + 41 * 32, 32);
    CHECK(sliced(26, 8) && handles_ok(), "  the slices are loaded again all the same");
    /* during a copy, a file that is open stays "open" for the FAT driver (only a slice's load is let through) */
    prm[60] = 27; prm[61] = 43; probe_pad = 2;
    CHECK(chop_xop(job_probe, 0) == 0 && probe_seen == 0, "during a slice's copy, a file open already is still found open (the driver's refusal stands)");
    work(12); memcpy(snap + 43 * 32, padinfo + 43 * 32, 32);
    /* a slice's speed changed just before a copy (no tick in between) stays */
    vari_tab.e[27].pos = 12; prm[60] = 27; prm[61] = 44;
    CHECK(chop_xop(job_copy_roland, 0) == 0 && vari_tab.e[27].pos == 12 && vari_tab.e[44].pos == 12,
          "a slice's speed changed just before a copy: it stays, and the new pad gets it");
    work(12); memcpy(snap + 44 * 32, padinfo + 44 * 32, 32); vari_tab.e[27].pos = 7;
    work(30); }

  /* ---- the menu on a chopped bank */
  open_menu(28);
  CHECK(chop_st.m_mode == 1 && chop_st.m_n == 8 && !mock_led[LED_REC], "menu on a slice: chop mode shows EqL and 8, REC doesn't blink");
  knob(2, 0); CHECK(mock_led[LED_REC] == 2, "  another count: REC blinks");
  knob(2, 127 * 6 / 10); CHECK(mock_led[LED_REC] == 2, "  back on 8: REC still blinks (CTRL 3 touched: a re-chop at the same count)");
  knob(1, 0); CHECK(mock_led[LED_REC] == 2, "  CTRL 2 to OFF: REC blinks (it would turn chop mode off)");
  knob(1, 100); CHECK(mock_led[LED_REC] == 2, "  back to EqL / 8: REC blinks (CTRL 3 was touched)");
  btn(BTN_MARK, 1); btn(BTN_MARK, 0); CHECK(!mute_st.open && !chop_st.go, "  MARK: closes, nothing confirmed");
  open_menu(28); knob(1, 0); knob(1, 100);
  CHECK(!mock_led[LED_REC], "only CTRL 2 turned (OFF and back to EqL), CTRL 3 not touched: nothing to confirm");
  confirm(); CHECK(!chop_st.go, "  REC without a change: the slices stay as they are");
  knobs[2] = 60; open_menu(33);
  CHECK(chop_st.m_mode == 0 && chop_st.m_n == 7, "menu on a pad of the bank that isn't a slice (pad 10): OFF, slices where CTRL 3 is (the bank's source's limit)");
  knob(2, 0); confirm(); CHECK(!chop_st.go, "  CTRL 3 turned there, CTRL 2 not: REC does nothing of ours");
  open_menu(33); knob(1, 100); knob(1, 0); confirm(); CHECK(!chop_st.go, "  CTRL 2 to EqL and back to OFF there: REC does nothing of ours (the bank stays chopped)");
  /* in the menu, the pads of the chopped bank play and keep it open (as a chromatic bank's keys in its menu); a
     slice pressed becomes the pad the menu edits */
  open_menu(28);
  { int r = btn(1, 1); CHECK(r && mute_st.open && mute_st.pad == 24 && mock_led[LED_MARK] == 2, "menu on a slice, another slice pressed: it plays (Roland's), the menu stays open and edits that pad"); }
  btn(1, 0); knob(0, 127); CHECK(mute_st.g[24] == 10 && mute_st.g[28] == 3, "  CTRL 1 now sets that slice's mute group");
  mute_st.g[24] = 3;
  { int r = btn(10, 1); CHECK(r && mute_st.open && mute_st.pad == 24, "  a pad above the slices: the menu stays open, still on the slice"); }
  knob(2, 0); CHECK(mock_led[LED_REC] == 2, "  (C 2 dialled: REC blinks)");
  btn(3, 1); CHECK(mute_st.open && mute_st.pad == 26 && mock_led[LED_REC] == 2 && chop_st.m_n == 2, "  another slice pressed meanwhile: what was dialled stays, REC still blinks");
  btn(BTN_BPM, 1); CHECK(!mute_st.open && !chop_st.go, "  any other button closes it, nothing confirmed");
  open_menu(33); knob(2, 0); btn(2, 1);
  CHECK(mute_st.open && mute_st.pad == 25 && !mock_led[LED_REC] && chop_st.m_mode == 1 && chop_st.m_n == 8, "menu opened on a pad above the slices, a slice pressed: the menu is the slice's (EqL, 8), nothing to confirm");
  btn(BTN_BPM, 1);
  open_menu(33); knob(1, 100); CHECK(!mock_led[LED_REC], "  CTRL 2 to EqL there: REC doesn't blink (one chopped sample per bank)");
  confirm(); CHECK(!chop_st.go && cb(2)->src == 26, "  and REC doesn't chop pad 10 in its place");
  knobs[2] = 127;
  /* a slice edited with Roland's tools (through its pointer), its speed changed */
  ((unsigned *)padptr[25])[2] += 4000; padptr[25][16] = 50; r_fillhead(heads[25]); vari_tab.e[25].pos = -9;
  open_menu(25); knob(2, 127 * 6 / 10); CHECK(chop_st.m_n == 8 && mock_led[LED_REC] == 2, "  CTRL 3 touched on the slice, back on 8: REC blinks");
  btn(BTN_MARK, 1); btn(BTN_MARK, 0); CHECK(!chop_st.go, "  MARK instead: the edited slices stay");
  work(15);
  { struct chop *f = slot_in(card_chop(), 2);
    CHECK(f && ((unsigned *)f->sh[1])[2] == ((unsigned *)cb(2)->sh[1])[2] && f->sh[1][16] == 50 && f->cur[0][1] == -9 && f->real[0][1] == 0 && table_same(), "the edit and the slice's speed are saved in CHOP.BIN, not in PAD_INFO"); }

  /* ---- Roland's own work around a chopped bank */
  copy_roland_save();
  CHECK(padptr[24] == cb(2)->sh[0] && padptr[31] == cb(2)->sh[7] && padptr[32] == padinfo + 32 * 32, "Roland's PAD_INFO save points every pad at its table; the slices are put back right after");
  chop_reset(27, orig_reset); chop_reset(26, orig_reset); CHECK(no_resets(), "an entry reset by number for a slice's pad doesn't reach Roland's table");
  chop_reset(33, orig_reset); CHECK(resets[33] == 1, "  for any other pad it does"); memcpy(padinfo, snap, sizeof snap); resets[33] = 0;
  ((unsigned *)padptr[30])[3] = ((unsigned *)padptr[30])[2] + 100; r_fillhead(heads[30]);
  CHECK(hf(30) < 0 && no_resets() && table_same() && handles_ok(), "a slice cut too short: Roland closes its buffer, the hidden pad's entry survives");
  chop_erase(27, orig_erase); CHECK(erased == -1, "delete on a slice's pad: not passed on (it would erase the hidden pad's file)");
  chop_erase(26, orig_erase); CHECK(erased == -1, "delete on the source's pad: not passed on");
  chop_erase(33, orig_erase); CHECK(erased == 33, "delete on another pad: Roland's"); erased = -1;
  chop_erase(2, orig_erase); CHECK(erased == 2, "  in another bank: Roland's"); erased = -1;
  prm[60] = 50; prm[61] = 28; CHECK(chop_xop(job_ok, 0) == 1 && !job_calls, "copy onto a slice's pad: refused");
  prm[60] = 28; prm[61] = 60; CHECK(chop_xop(job_ok, 1) == 1 && !job_calls, "exchange with a slice's pad: refused");
  prm[60] = 60; prm[61] = 26; CHECK(chop_xop(job_ok, 1) == 1 && !job_calls, "  (either way round)");
  prm[60] = 50; prm[61] = 34; CHECK(chop_xop(job_ok, 1) == 0 && job_calls == 1, "exchange between pads that aren't slices: Roland's");
  prm[60] = 50; prm[61] = 60; CHECK(chop_xop(job_ok, 0) == 0 && job_calls == 2, "copy elsewhere: Roland's");
  { unsigned char e[16] = { 0xA4, 6, 0, 13, 0, 0, 0, 1 }; CHECK(chop_cmd(e, orig_mark) == 7 && marks == 1, "Roland's own MARK command (pressed): to Roland");
    e[7] = 0; CHECK(chop_cmd(e, orig_mark) == 7 && marks == 2, "  (released): to Roland"); }

  /* ---- power off and on: PAD_INFO loaded, every pad on its own entry and file, then CHOP.BIN */
  work(15);                                              /* (the too-short slice is saved too) */
  roland_load();
  CHECK(own(24) && own(26) && own(31), "(after Roland's load every pad is its own)");
  tick();
  CHECK(chop_st.go == 2 && !chop_st.ready, "first tick: CHOP.BIN read and found good, the sample task is asked");
  work(12);
  CHECK(chop_st.ready && padptr[25] == cb(2)->sh[1] && ((unsigned *)padptr[25])[2] == ((unsigned *)snap)[26 * 8 + 2] + (1600512 - 4608) / 8 / 4 * 4 + 4000 && padptr[25][16] == 50,
        "the bank is chopped again, with the edited slice");
  CHECK(hf(25) == 26 && held[25].start == ((unsigned *)padptr[25])[2] && hf(30) < 0 && hf(31) == 26 && table_same() && no_resets() && handles_ok(), "  buffers from the source's file; the too-short slice stays silent");
  CHECK(vari_tab.e[25].pos == -9 && vari_tab.e[24].pos == 7 && mute_st.g[27] == 3 && pan_tab.v[29] == -20, "  the slices' speed / group / pan are back");
  { int f = file_of(CPATH), w0 = fw[f]; work(30); CHECK(fw[f] == w0, "  CHOP.BIN isn't written after loading"); }

  /* ---- re-chop at the same count: CTRL 3 touched (back on the same count), REC: every slice as chopped anew */
  { unsigned a25 = ((unsigned *)padptr[25])[2];
    open_menu(25); knob(2, 0); knob(2, 127 * 6 / 10);
    CHECK(chop_st.m_n == 8 && mock_led[LED_REC] == 2, "re-chop at the same count: CTRL 3 turned and back on C 8, REC blinks");
    confirm(); CHECK(chop_st.go == 1 && chop_st.r_mode && chop_st.r_src == 26 && chop_st.r_n == 8, "  REC: a request to chop the source into 8 again");
    work(14);
    CHECK(sliced(26, 8) && ((unsigned *)padptr[25])[2] != a25 && padptr[25][16] == padinfo[26 * 32 + 16] && hf(30) == 26,
          "  every slice back to the even split, the source's level and GATE, LOOP off (the edited slice too, and the one cut too short plays again)");
    CHECK(vari_tab.e[25].pos == 7 && vari_tab.e[24].pos == 7 && mute_st.g[27] == 3 && pan_tab.v[29] == -20 && cb(2)->real[0][0] == -5,
          "  the slices' speed / group / pan the source's again; the pads' own still kept aside");
    CHECK(table_same() && no_resets() && handles_ok() && nchopped() == 1, "  Roland's table untouched, nothing else changed"); }

  /* ---- fewer slices: confirmed with REC, edits go, pads 5..8 are their own again */
  playing[25] = 1;
  chop(25, 4);
  CHECK(chop_st.go == 1 && chop_st.r_src == 26 && chop_st.r_n == 4, "menu on a slice, C 4, REC: a request for the bank's source");
  work(14);
  CHECK(sliced(26, 4) && !playing[25] && table_same() && no_resets() && handles_ok(), "4 slices on pads 1..4; pads 5..12 are their own again, loaded from their own files");
  CHECK(vari_tab.e[28].pos == 0 && mute_st.g[27] == 3 && pan_tab.v[29] == 33 && vari_tab.e[24].pos == 7 && cb(2)->real[0][0] == -5, "  their own speed / group / pan too");
  /* one chopped sample per bank: pad 8 (above the slices) can't be chopped in place of pad 3's sample */
  chop(31, 2); CHECK(!chop_st.go, "another source in the chopped bank (pad 8): refused, the bank stays chopped");
  open_menu(24); knob(1, 0); confirm(); work(16);
  CHECK(!cb(2) && own(31) && req(K_PANEL, 33), "  off first (CTRL 2 OFF + REC on a slice): pads above play again");
  { int po31 = path_opens[31]; chop(31, 2); work(20);
    CHECK(path_opens[31] == po31 + 2 && !refused, "a source above its slices: its own buffer has the file open, both slices open it too"); }
  CHECK(sliced(31, 2) && own(26) && own(27) && own(31) && vari_tab.e[24].pos == 0 && vari_tab.e[26].pos == 7 && table_same() && handles_ok(), "another source in the same bank (pad 8, 2 slices): pads 1..2 slices of it, pad 8 itself untouched");
  CHECK(opens[31] == 6 && mute_st.g[24] == 0 && pan_tab.v[24] == 0, "  (its file: own buffer + 2 slices; the slices have its speed / group / pan)");
  CHECK(req(K_PANEL, 25) && !req(K_PANEL, 26) && !req(K_PANEL, 27) && !req(K_PANEL, 31), "  pads above the 2 slices are silent even with samples of their own, the source's pad too");
  chop_erase(31, orig_erase); CHECK(erased == -1, "  delete on that source: not passed on");
  prm[60] = 31; prm[61] = 50; CHECK(chop_xop(job_ok, 1) == 1, "  exchange with it: refused");
  prm[60] = 31; prm[61] = 42;
  CHECK(chop_xop(job_copy_roland, 0) == 0 && smp[42] == smp[31] && !memcmp(padinfo + 42 * 32, padinfo + 31 * 32, 32) && own(42) && no_resets(),
        "  copy of it: Roland's copy, with the slices closed meanwhile; the new pad is the whole sample");
  work(8); memcpy(snap + 42 * 32, padinfo + 42 * 32, 32);
  CHECK(sliced(31, 2) && own(31) && table_same() && handles_ok(), "  the slices and the source's own pad are loaded again");
  { int s31 = smp[31], j0 = job_calls;
    prm[60] = 50; prm[61] = 31; CHECK(chop_xop(job_ok, 0) == 1 && job_calls == j0, "copy onto the source's pad (above its slices): refused (it would overwrite the file the slices play)");
    prm[60] = 24; prm[61] = 31; CHECK(chop_xop(job_copy_roland, 0) == 1 && smp[31] == s31 && table_same() && sliced(31, 2) && own(31),
          "  a slice copied onto it: refused too; the source's file, entry and slices untouched"); }

  /* ---- several banks at once (CHOP_SLOTS = 3), each with its own slices; the others untouched */
  chop(50, 12); work(30);
  CHECK(sliced(50, 12) && sliced(31, 2) && nchopped() == 2 && table_same() && no_resets() && handles_ok() && opens[50] == 24, "another bank (E, 12 slices): chopped too, bank C keeps its 2 slices");
  CHECK(!req(K_PANEL, 26) && req(K_PANEL, 59) && req(K_PANEL, 25), "  each bank plays its own slices only");
  chop(2, 3); work(20);
  CHECK(sliced(2, 3) && sliced(50, 12) && sliced(31, 2) && nchopped() == 3 && table_same() && handles_ok(), "a third bank (A, 3 slices): three banks chopped");
  open_menu(84); knob(1, 100); CHECK(!mock_led[LED_REC], "a fourth bank: REC doesn't blink (3 at most)");
  confirm(); work(10); CHECK(!chop_st.go && !cb(7) && own(84) && nchopped() == 3, "  and REC doesn't chop it");
  work(12); { struct chopf *f = card_chop(); CHECK(slot_in(f, 0) && slot_in(f, 2) && slot_in(f, 4) && slot_in(f, 4)->n == 12, "CHOP.BIN holds all three"); }
  copy_roland_save();
  CHECK(padptr[0] == cb(0)->sh[0] && padptr[24] == cb(2)->sh[0] && padptr[59] == cb(4)->sh[11] && padptr[3] == padinfo + 3 * 32, "Roland's PAD_INFO save: every bank's slices are put back");
  roland_load(); work(40);
  CHECK(sliced(2, 3) && sliced(50, 12) && sliced(31, 2) && table_same() && no_resets() && handles_ok(), "power off and on: the three banks are chopped again");
  open_menu(52); knob(1, 0); confirm(); work(16);
  CHECK(!cb(4) && own(48) && own(50) && own(55) && own(59) && opens[50] == 2 && sliced(2, 3) && sliced(31, 2) && table_same() && handles_ok(), "CTRL 2 OFF + REC on bank E: its pads are their own again, banks A and C stay chopped");
  work(12); CHECK(!slot_in(card_chop(), 4) && slot_in(card_chop(), 2), "  and CHOP.BIN says so");
  chop(84, 2); work(12); CHECK(sliced(84, 2) && nchopped() == 3, "a slot free again: bank H can be chopped");
  work(12); sample(84, 6, 0, 0, 2); memcpy(snap, padinfo, sizeof snap); roland_load(); work(40);
  CHECK(!cb(7) && own(84) && sliced(2, 3) && sliced(31, 2) && table_same() && handles_ok(), "one bank's source replaced while away: that bank isn't chopped, the others are");
  open_menu(1); knob(1, 0); confirm(); work(10);
  open_menu(24); knob(1, 0); confirm(); work(16);
  CHECK(!nchopped() && !chop_st.ready && own(0) && own(2) && own(24) && own(31) && table_same() && handles_ok(), "(all off)");
  /* a source among the slices that is above them after a re-slice: its own buffer can't open its file while the
     slices have it open; it takes their handles too */
  chop(29, 8); work(20); chop(24, 4); work(20);
  CHECK(sliced(29, 4) && own(29) && !refused && no_resets() && table_same() && handles_ok(), "pad 6 chopped into 8, then 4: pad 6 is its own again, its file shared with the slices, its entry intact");
  open_menu(24); knob(1, 0); confirm(); work(16);
  CHECK(!cb(2) && own(24) && own(29) && !refused && table_same() && handles_ok(), "  (off)");

  /* ---- off: SHIFT + MARK + CANCEL (CTRL 2 to OFF + REC: above) */
  chop(26, 6); work(20); CHECK(sliced(26, 6), "(chopped again: bank C, 6)");
  mock_cur = 29; mock_bank = 2; mock_shift = 1; btn(BTN_MARK, 1);
  CHECK(mute_st.open, "SHIFT + MARK held: the menu opens");
  { int r = btn(BTN_CANCEL, 1); CHECK(!r && !mute_st.open && chop_st.go == 1 && !chop_st.r_mode, "  + CANCEL: chop mode off for that bank, the menu closes, Roland doesn't get CANCEL"); }
  mock_shift = 0; CHECK(!btn(BTN_MARK, 0) && btn(BTN_MARK, 1) && btn(BTN_MARK, 0), "  MARK's release is taken; the next MARK is Roland's");
  work(16); CHECK(!chop_st.ready && own(24) && own(29) && vari_tab.e[24].pos == -5 && pan_tab.v[29] == 33 && mute_st.g[27] == 9 && table_same() && handles_ok(), "  the bank is back, with its speed / group / pan");
  CHECK(req(K_PANEL, 33) && req(K_PANEL, 35), "  and every pad of it plays again");
  open_menu(26); { int r = btn(BTN_CANCEL, 1); CHECK(r && !mute_st.open && !chop_st.go, "CANCEL alone in the menu: closes it, Roland's CANCEL"); }
  mock_cur = 2; mock_bank = 0; mock_shift = 1; btn(BTN_MARK, 1); btn(BTN_CANCEL, 1); mock_shift = 0; btn(BTN_MARK, 0);
  CHECK(!chop_st.go, "SHIFT + MARK + CANCEL on a bank that isn't chopped: nothing");

  /* ---- what can't be chopped */
  chop(25, 4); work(5); CHECK(!cb(2) && !chop_st.go && own(24), "an empty pad: nothing happens");
  sample(60, 1, 512, 512 + 4 * 2048 * 3 - 4, 2); padptr[60] = padinfo + 60 * 32; memcpy(snap, padinfo, sizeof snap);
  /* CTRL 3 stops at the most slices the region has room for (each at least CHOP_MIN): what it shows can be chopped */
  open_menu(60); knob(1, 64); knob(2, 127);
  CHECK(chop_st.m_n == 2 && !strcmp(shbuf, "C 2") && mock_led[LED_REC] == 2, "a region with room for 2 slices only: CTRL 3 fully right stops at C 2, REC blinks");
  knob(2, 127 * 2 / 10); CHECK(chop_st.m_n == 2 && !strcmp(shbuf, "C 2"), "  (where C 4 would be: still C 2)");
  confirm(); work(8); CHECK(sliced(60, 2), "  REC: 2 slices");
  open_menu(61); knob(2, 127); CHECK(chop_st.m_n == 2 && !strcmp(shbuf, "C 2") && mock_led[LED_REC] == 2, "  on a slice, the source's limit: C 2 (REC blinks: a re-chop at the same count)");
  btn(BTN_MARK, 1); btn(BTN_MARK, 0);
  chop(60, 5); work(8); CHECK(sliced(60, 2), "  asking for 5 on a slice: C 2, re-chopped into 2");
  sample(96, 1, 512, 512 + 4 * 2048 * 10 + 100, 2); padptr[96] = padinfo + 96 * 32; memcpy(snap, padinfo, sizeof snap);
  open_menu(96); knob(1, 64); knob(2, 127);
  CHECK(chop_st.m_n == 10 && !strcmp(shbuf, "C10") && mock_led[LED_REC] == 2, "a region with room for 10: CTRL 3 fully right stops at C10");
  knob(2, 127 * 9 / 10); CHECK(chop_st.m_n == 10, "  (where C11 would be: C10)");
  knob(2, 127 * 7 / 10); CHECK(chop_st.m_n == 9 && !strcmp(shbuf, "C 9"), "  below the limit, every count where it always is (C 9)");
  knob(2, 127); confirm(); work(16); CHECK(sliced(96, 10) && table_same() && handles_ok(), "  REC at C10: 10 slices");
  sample(108, 1, 512, 512 + 4 * 2048 * 4 + 8, 2); sample(110, 1, 512, 512 + 4 * 2048 * 2 - 4, 2);
  padptr[108] = padinfo + 108 * 32; padptr[110] = padinfo + 110 * 32; memcpy(snap, padinfo, sizeof snap);
  knobs[2] = 127; open_menu(108);
  CHECK(chop_st.m_n == 4, "the menu opened with CTRL 3 past the limit (room for 4): it shows C 4");
  btn(BTN_MARK, 1); btn(BTN_MARK, 0);
  open_menu(110); knob(1, 64); knob(2, 127);
  CHECK(!strcmp(shbuf, "C--") && !mock_led[LED_REC], "a region too short for 2 slices: CTRL 3 shows C--, REC doesn't blink");
  knob(2, 0); CHECK(!strcmp(shbuf, "C--"), "  anywhere on the knob");
  confirm(); work(5); CHECK(!cb(9) && !chop_st.go && table_same(), "  REC: nothing (Roland's REC: sampling)");
  btn(BTN_REC, 0);
  /* the slices' GATE follows the source's; LOOP always starts off */
  padinfo[108 * 32 + 19] = 1; memcpy(snap, padinfo, sizeof snap);
  chop(108, 4); work(10);
  CHECK(sliced(108, 4) && padptr[108][19] == 1 && padptr[111][19] == 1 && padptr[109][18] == 0,
        "a source with GATE on (and LOOP on): slices with GATE on, LOOP off");
  padptr[109][19] = 0; padptr[109][18] = 1;                 /* a slice's GATE off and LOOP on, with Roland's tools */
  open_menu(109); knob(2, 0); knob(2, 127); confirm(); work(10);
  CHECK(sliced(108, 4) && padptr[109][19] == 1 && padptr[109][18] == 0, "  a re-chop applies the same rule again: GATE as the source, LOOP off");

  /* ---- equal slices for many regions and counts: exact cover, in order, each within 4 bytes of the others */
  { int ok = 1; unsigned seed = 12345;
    for (int it = 0; it < 20000 && ok; it++) {
      unsigned char sh[12][32]; unsigned *w = (unsigned *)(padinfo + 100 * 32);
      seed = seed * 1103515245u + 12345u; unsigned a = 512 + (seed >> 8) % 100000 * 2;
      seed = seed * 1103515245u + 12345u; unsigned len = (seed >> 6) % (it % 3 ? 4000000u : 0x7FF00000u - a);
      int n = 2 + it % 11, r;
      w[0] = 512; w[1] = 0x7FFFFFFC; w[2] = a; w[3] = (a + len) & ~3u; if (w[3] < a) w[3] = a;
      r = chop_plan(100, n, sh);
      if (r != ((w[3] - a) / 4 / n >= 2048)) ok = 0;
      if (r) { unsigned p = a, mn = ~0u, mx = 0; for (int i = 0; i < n; i++) { unsigned *d = (unsigned *)sh[i]; unsigned l = d[3] - d[2]; if (d[2] != p || d[3] <= d[2] || (d[2] - a) % 4) ok = 0; p = d[3]; if (i < n - 1) { if (l < mn) mn = l; if (l > mx) mx = l; } }
               if (p != w[3] || mx - mn > 4) ok = 0; }
    }
    reset_entry(100);
    CHECK(ok, "20000 regions x 2..12 slices: slices cover the region exactly, start on 4-byte steps, lengths within 4 bytes; refused below the shortest length"); }

  /* ---- the card's files against the card's pads */
  new_card(); vari_tab.e[24].pos = -5; pan_tab.v[25] = 11; vari_dirty_ms = 1; pan_tab.dirty = 1; work(15);
  { const char *VP = "/ROLAND/SP-404SX/SMPL/VARISPD.BIN"; int vf = file_of(VP), cf;
    chop(26, 8); work(40); cf = file_of(CPATH);
    CHECK(cf >= 0 && fseq[vf] > fseq[cf], "chopping: CHOP.BIN (with the pads' own speed / group / pan) is on the card before the other files take the slices' values");
    open_menu(24); knob(1, 0); confirm(); work(40);
    CHECK(fseq[cf] > fseq[vf], "turning it off: the other files get the pads' own values back first, then CHOP.BIN says off");
    chop(26, 8); work(40); }
  CHECK(sliced(26, 8) && file_of(CPATH) >= 0, "(chopped and saved)");
  { int f = file_of(CPATH); unsigned char keep[1600]; int kl = flen[f]; memcpy(keep, fdata[f], kl);
    /* the source's sample replaced while the card was away */
    sample(26, 21, 0, 0, 2); memcpy(snap, padinfo, sizeof snap); roland_load(); work(15);
    CHECK(!cb(2) && !chop_st.ready && own(24) && own(26) && table_same(), "source sample changed while away: not chopped");
    CHECK(vari_tab.e[24].pos == -5 && pan_tab.v[25] == 11, "  the pads' own speed / pan are put back (the other files held the slices' ones)");
    { CHECK(!slot_in(card_chop(), 2), "  and CHOP.BIN is written off on the card, so that isn't done again later"); }
    sample(26, 20, 4096 + 512, 1600512, 2); memcpy(snap, padinfo, sizeof snap);
    memcpy(fdata[f], keep, kl); flen[f] = kl; fdata[f][200] ^= 1; roland_load(); work(15);
    CHECK(!nchopped() && own(24) && table_same(), "a damaged CHOP.BIN (checksum): not chopped");
    memcpy(fdata[f], keep, kl); flen[f] = kl - 4; roland_load(); work(15);
    CHECK(!nchopped() && own(24), "a short CHOP.BIN: not chopped");
    flen[f] = 0; roland_load(); work(15);
    CHECK(!nchopped() && own(24) && !chop_st.go, "no CHOP.BIN: not chopped");
    memcpy(fdata[f], keep, kl); flen[f] = kl; roland_load(); work(15);
    CHECK(sliced(26, 8) && table_same() && no_resets() && handles_ok(), "the good file again: chopped");
    /* the source replaced while away by a shorter sample whose 1-byte fingerprint happens to be the same */
    { unsigned *w = (unsigned *)(padinfo + 26 * 32), fp0 = pad_fp(26), v;
      for (v = 1600000; v > 600000; v -= 4) { w[1] = v; if (pad_fp(26) == fp0) break; }
      CHECK(v > 600000 && v < 1600512, "(a shorter data end with the same fingerprint)");
      w[2] = 512; w[3] = v; dend[26] = v; memcpy(snap, padinfo, sizeof snap);
      memcpy(fdata[f], keep, kl); flen[f] = kl; vari_tab.e[24].pos = 0; roland_load(); work(15);
      CHECK(!cb(2) && !chop_st.ready && own(24) && own(26) && table_same() && no_resets() && handles_ok(),
            "  same fingerprint, but the slices would end past the new sample's data: not chopped");
      CHECK(vari_tab.e[24].pos == -5 && !slot_in(card_chop(), 2), "  the pads' own values put back, CHOP.BIN written off");
      dend[26] = 0; }
    sample(26, 20, 4096 + 512, 1600512, 2); memcpy(snap, padinfo, sizeof snap);
    memcpy(fdata[f], keep, kl); flen[f] = kl; roland_load(); work(15);
    CHECK(sliced(26, 8) && table_same() && handles_ok(), "  (the first sample and the good file back: chopped)"); }
  /* ---- power-on order. The tick task runs before Roland has loaded PAD_INFO (the start-up load of the other
     tables, against an empty table), and before the UI is up (the card updater runs first) */
  work(15);
  { int cf = file_of(CPATH), w0 = fwrites; unsigned char keep[sizeof padinfo]; memcpy(keep, padinfo, sizeof keep);
    for (int p = 0; p < 120; p++) { int *h = (int *)(heads[p] + 90152); padptr[p] = padinfo + p * 32; if (h[0] >= 0) { cl(h[0]); cl(h[1]); } h[0] = h[1] = -1; reset_entry(p); }
    memset(&chop_tab, 0xA5, sizeof chop_tab); memset(&chop_st, 0, sizeof chop_st); queued = 0;
    /* chop_st as the image has it; the tables' RAM (taken from Roland's heap, never cleared by Roland) holds garbage */
    vari_need_load = 1; mock_ui = 0;
    work(25);
    CHECK(!chop_st.go && !chop_st.need && !queued && fwrites == w0 && !vari_need_load, "power-on, UI not up yet: the other tables' tick runs, chop mode does nothing, nothing is written");
    mock_ui = 1; work(25);
    CHECK(!chop_st.go && !nchopped() && fwrites == w0, "UI up, PAD_INFO not loaded yet: CHOP.BIN isn't read against the empty table, nothing is written");
    memcpy(padinfo, keep, sizeof keep); mock_ui = 0; roland_load(); work(5);
    CHECK(chop_st.need && !chop_st.go && !chop_st.ready && own(24), "PAD_INFO loaded while the UI isn't up: remembered, not acted on");
    copy_roland_save(); CHECK(padptr[24] == padinfo + 24 * 32, "  (nothing of an old state is live meanwhile)");
    mock_ui = 1; work(15);
    CHECK(sliced(26, 8) && fw[cf] == 0 + fw[cf] && table_same() && no_resets() && handles_ok(), "UI up: CHOP.BIN is read and the bank is chopped"); }
  /* the source's sample changes under a chopped bank (it can't by delete / copy / exchange; e.g. another card) */
  sample(26, 22, 0, 0, 2); tick();
  CHECK(chop_st.go == 1 && !chop_st.r_mode, "source sample changed at runtime: chop mode is turned off");
  smp[26] = 20; memcpy(padinfo, snap, sizeof snap); work(16);
  CHECK(!chop_st.ready && own(24) && own(31), "  the pads are their own again");

  /* ---- a command that never arrives is posted again; a card pulled mid-way */
  chop(26, 3); tick(); queued = 0;
  { int p0 = posts; for (int i = 0; i < 29; i++) tick(); CHECK(posts == p0, "a lost command: not posted again for 3 s"); tick(); tick(); CHECK(posts == p0 + 1 && queued == 1, "  then it is"); }
  run_cmds(); tick(); run_cmds();
  CHECK(chop_st.ready && todo_left(), "(slices in place, buffers still loading)");
  tick(); roland_load();
  CHECK(queued == 1, "(PAD_INFO reloaded mid-way, a command still on its way)");
  copy_roland_save(); chop_erase(24, orig_erase);
  CHECK(padptr[24] == padinfo + 24 * 32 && erased == 24, "  until the next tick nothing of the old slices is acted on (a save, a delete)"); erased = -1;
  run_cmds(); tick();
  CHECK(chop_st.go != 1 && !todo_left() && own(24) && own(25) && own(26) && table_same() && no_resets() && handles_ok(), "  the command does nothing, the unfinished work is dropped, every pad its own");
  work(15); CHECK(!cb(2) || sliced(26, 3), "  then CHOP.BIN decides");
  CHECK(table_same() && no_resets() && handles_ok() && !refused, "at the end: Roland's table untouched, no entry reset, no handle left open or closed twice, no file open refused");
  printf("%d failures\n", fails);
  return fails != 0;
}
