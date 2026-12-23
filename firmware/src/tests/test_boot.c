/* Host test: power-on with the settings tables in Roland's heap RAM (test build A0 of chromatic poly).
   vari_tab, vari_vs, vari_snap, vari_dirty_ms, pan_tab and pan_gl live in RAM Roland never clears: at power-on they
   hold garbage. Until the first page is shown (the card updater has had its chance) our tick does nothing at all;
   the first tick past that clears the RAM, then loads VARISPD.BIN, CHROMA.BIN, MUTEGRP.BIN and PAN.BIN as before.
   Until then no pad starts (chr_play refuses), so no voice ever reads the garbage. Built for chop stages A and B. */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
static int prm[64], patt = 1200; static char shbuf[8]; static int shows;
static int mock_cur = 5, mock_bank = 0;
static int g(int id, int pad) { if (id == 52) return mock_cur; if (id == 53) return mock_bank; return prm[id]; }
static int dv(int a, int b) { return a / b; }
static int pt(void) { return patt * 10; }
static void sn(int n) {}
static void ss(const char *s, int f) { shows++; strncpy(shbuf, (unsigned long)s >= 0x0C080000 && (unsigned long)s < 0x0C140000 ? "(rol)" : s, 7); }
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
/* the card: our settings files */
static char fname[6][40]; static unsigned char fdata[6][1600]; static int flen[6], fpos[6], fwrites, reads;
static int slot_of(const char *p) { for (int i = 0; i < 6; i++) if (!strcmp(fname[i], p)) return i; for (int i = 0; i < 6; i++) if (!fname[i][0]) { strcpy(fname[i], p); return i; } abort(); }
static void lk(int n) {}
static int cr(const char *p) { int s = slot_of(p); flen[s] = 0; fpos[s] = 0; return s; }
static int op(const char *p, int m) { reads++; for (int i = 0; i < 6; i++) if (!strcmp(fname[i], p) && flen[i]) { fpos[i] = 0; return i; } return -1; }
static int rd(int f, void *b, int n) { int k = flen[f] - fpos[f]; if (k > n) k = n; if (k < 0) k = 0; memcpy(b, fdata[f] + fpos[f], k); fpos[f] += k; return k; }
static int wr(int f, const void *b, int n) { if (fpos[f] + n > 1600) abort(); memcpy(fdata[f] + fpos[f], b, n); fpos[f] += n; if (fpos[f] > flen[f]) flen[f] = fpos[f]; fwrites++; return n; }
static void cl(int f) {} static int cardok(void) { return 1; }
#define R_LOCK lk
#define R_UNLOCK lk
#define R_CREATE cr
#define R_OPEN op
#define R_READ rd
#define R_WRITE wr
#define R_CLOSE cl
#define R_CARDOK cardok
#include "mock_chr.h"
static int mock_ui = 1;                                  /* the first page has been shown */
#undef CURPAGE
#define CURPAGE (mock_ui ? (const void *)mock_page : (const void *)0)
static int starts;
static int count_playpad(int kind, int pad, int vel) { starts++; return 1; }
#undef R_PLAYPAD
#define R_PLAYPAD count_playpad
#include "extra.c"
#include "ratio.c"
static unsigned mock_ratio_now(int pad) { return chr_ratio(pad, pad_ratio(pad)); }

static int fails = 0;
#define CHECK(c, what) do { int ok_ = (c); printf("%s: %s\n", ok_ ? "ok  " : "FAIL", what); if (!ok_) fails++; } while (0)
/* the tick as tick_stub calls it */
#define TICK() chop_tick(0, 100)
static void ticks(int n) { while (n--) TICK(); }
static void setfp(int pad, unsigned end) { *(unsigned *)(padinfo + pad * 32 + 4) = end; }
/* the RAM Roland never clears, as it is at power-on */
static void garbage(unsigned char v) {
  memset(&vari_tab, v, sizeof vari_tab); memset(vari_vs, v, sizeof vari_vs); memset(vari_snap, v, sizeof vari_snap);
  memset((void *)&vari_dirty_ms, v, sizeof vari_dirty_ms); memset(&pan_tab, v, sizeof pan_tab); memset(pan_gl, v, sizeof pan_gl);
}
static int all(const void *p, int n, unsigned char v) { const unsigned char *b = p; while (n--) if (*b++ != v) return 0; return 1; }
static int ram_is(unsigned char v) {
  return all(&vari_tab, sizeof vari_tab, v) && all(vari_vs, sizeof vari_vs, v) && all(vari_snap, sizeof vari_snap, v) &&
         all((const void *)&vari_dirty_ms, sizeof vari_dirty_ms, v) && all(&pan_tab, sizeof pan_tab, v) && all(pan_gl, sizeof pan_gl, v);
}
/* the image's data at power-on: what is in the file, which for our state is all 0, except vari_need_load (1) */
static void power_on(void) {
  memset(&chr_st, 0, sizeof chr_st); memset(&mute_st, 0, sizeof mute_st); memset(&chop_st, 0, sizeof chop_st);
  memset(&chr_tab, 0, sizeof chr_tab); vari_need_load = 1; garbage(0xA5); mock_ui = 0;
}
static int play(int kind, int pad) { int s = starts; mock_loaded[pad] = 1; chr_request(REQOBJ, kind, pad, 100); return starts > s; }

int main(void) {
  for (int p = 0; p < 120; p++) setfp(p, 0);
  setfp(5, 500000); setfp(7, 700000); setfp(30, 300000);
  /* ---- a session as before: values set, saved to the card */
  chr_st.ram = 1;
  ticks(1);
  vari_tab.e[5].pos = -30; vari_tab.e[5].fp = pad_fp(5); vari_dirty_ms = 1;
  mute_st.g[7] = 3; mute_st.dirty = 1;
  pan_tab.v[30] = -20; pan_tab.dirty = 1;
  chr_tab.b[0].src = 6; chr_tab.b[0].ch = 4; chr_tab.b[0].mode = 2; chr_tab.b[0].fp = pad_fp(5); chr_st.dirty = 1;
  ticks(15);
  int w0 = fwrites;
  CHECK(w0 >= 4, "(a session: the four files written)");

  /* ---- power off and on: the image's state, garbage in the heap RAM, the UI not up (the card updater runs first) */
  power_on(); reads = 0;
  ticks(30);
  CHECK(fwrites == w0 && reads == 0, "UI not up: no file read or written");
  CHECK(vari_need_load == 1 && !chr_st.ram, "  the start-up load is still pending, the RAM not cleared");
  CHECK(ram_is(0xA5) && !chr_tab.b[0].src, "  nothing of ours touched (RAM still as it came, chromatic table as in the image)");
  CHECK(!play(K_PANEL, 5) && !play(K_MIDI, 5), "  a pad or MIDI note doesn't start: no voice reads the RAM");
  mute_st.g[5] = 2; mute_st.g[9] = 2; mock_playing = 9;  /* pad 9, same group, playing */
  { int s = mock_stops; CHECK(!play(K_PANEL, 5) && mock_stops == s, "  and its mute group chokes nothing"); }
  mute_st.g[5] = mute_st.g[9] = 0; mock_playing = -1;
  vari_need_load = 2;                                    /* Roland's PAD_INFO load meanwhile (load_stub) */
  ticks(5);
  CHECK(fwrites == w0 && reads == 0 && vari_need_load == 2 && ram_is(0xA5), "Roland's PAD_INFO load before the UI is up: still nothing");
  CHECK(chop_st.need, "  (chop mode remembers it, as before)");

  /* ---- the first page is shown */
  mock_ui = 1; ticks(1);
  CHECK(chr_st.ram && !vari_need_load, "UI up: the first tick clears the RAM and loads");
  CHECK(vari_tab.e[5].pos == -30 && mute_st.g[7] == 3 && pan_tab.v[30] == -20, "  speed, mute group and pan back from the card");
  CHECK(chr_tab.b[0].src == 6 && chr_tab.b[0].ch == 4, "  the chromatic bank back from the card");
  { int junk = 0;
    for (int p = 0; p < 120; p++) if ((p != 5 && vari_tab.e[p].pos) || (p != 30 && pan_tab.v[p])) junk = 1;
    for (int v = 0; v < MAXV; v++) if (vari_vs[v].nxt || vari_vs[v].ph || pan_gl[v][0] || pan_gl[v][2]) junk = 1;
    CHECK(!junk && !vari_snap[0] && !vari_snap[1], "  no garbage left anywhere (other pads, voices, glide state, knob snapshot)"); }
  CHECK(fwrites == w0, "  loading writes nothing");
  CHECK(play(K_PANEL, 5) && play(K_MIDI, 7), "  pads and MIDI notes start again");
  ticks(20);
  CHECK(fwrites == w0, "nothing changed: nothing written afterwards");
  vari_tab.e[30].pos = 10; vari_dirty_ms = 1; ticks(5);
  CHECK(fwrites == w0, "a speed changed: not written within a second");
  ticks(10);
  CHECK(fwrites == w0 + 1, "  then written once, as before");
  { int keep = vari_tab.e[30].pos; ticks(3); CHECK(vari_tab.e[30].pos == keep && chr_st.ram, "later ticks never clear the RAM again"); }

  /* ---- power-on with an empty card: every table starts fresh, no garbage */
  for (int i = 0; i < 6; i++) { fname[i][0] = 0; flen[i] = 0; }
  power_on(); ticks(10); mock_ui = 1; ticks(1);
  { int junk = 0;
    for (int p = 0; p < 120; p++) if (vari_tab.e[p].pos || pan_tab.v[p] || mute_st.g[p]) junk = 1;
    CHECK(!junk && vari_tab.magic == 0x56535031 && pan_tab.magic == PAN_MAGIC && !chr_tab.b[0].src, "empty card: every table fresh, no garbage"); }

  /* ---- the UI up before the card (no card at power-on, then one inserted): the tick runs only once it is ready */
  power_on(); mock_ui = 1;
  CHECK(!play(K_PANEL, 5) && ram_is(0xA5), "UI up, no tick yet (card not ready): pads don't start, RAM untouched");
  ticks(1);
  CHECK(chr_st.ram && play(K_PANEL, 5), "  the first tick: cleared, pads play");

  printf("%d failures\n", fails);
  return fails != 0;
}
