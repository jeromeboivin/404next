/* Host test: chop mode (chop.c). extra.c is compiled for the PC against a model of the Roland parts chop mode leans
   on: the PAD_INFO table and the pointer table Roland reaches it through, the per-pad head buffers (file handles,
   the pad they are filled from, Roland's load / fill / close, and the PAD_INFO entry reset the close does by pad
   number), the MARK command (posted by the tick, handled in the "sample task"), Roland's delete / copy / exchange
   workers and its PAD_INFO save, and a small card. The model is what the firmware does as traced in
   docs/DEV_NOTES.md; it is not the hardware. */
#include "mock_card.h"
#include "mock_erase.h"
/* ---- a POL bank's cache (chromatic poly): piece k of the source's card pieces (file bytes from the head's end +
   24576 x k) on the bank's pad k / 3, skipping the source, at +4 / +24580 / +65548 of its head buffer */
static int cache_ok(int b, int src, int n) {
  static const int off[3] = { 4, 24580, 65548 };
  unsigned base = *(unsigned *)(heads[src] + 90144) + 24576u * pol_c[b].first;   /* (reverse source: its last pieces) */
  if (pol_c[b].n != n) return 0;
  for (int k = 0; k < n; k++) {
    int j = k / 3, q = j + (j >= src % 12); unsigned char *a = heads[b * 12 + q] + off[k % 3];
    if (pol_piece(b, k) != a) return 0;
    for (int i = 0; i < 24576; i++) if (a[i] != fbyte(src, base + 24576u * k + i)) return 0;
  }
  return 1;
}
/* Roland's fields in the other pads' buffers (all but the two handles, which the unload closes) and the whole of the
   source's buffer are as in the snapshot */
static int fields_kept(int b, int src, unsigned char (*hs)[90684]) {
  for (int p = b * 12; p < b * 12 + 12; p++) {
    const unsigned char *h = heads[p], *s = hs[p - b * 12];
    if (p == src ? memcmp(h, s, 90684) : memcmp(h, s, 4) || memcmp(h + 65540, s + 65540, 8) || memcmp(h + 90124, s + 90124, 28) || memcmp(h + 90160, s + 90160, 90684 - 90160)) return 0;
  }
  return 1;
}
static unsigned char hsnap[12][90684];
static void pol_cache_tests(void);
static void pol_serve_tests(void);
static void pol_reverse_tests(void);
/* bank C chromatic with source pad src (its fingerprint, else chromatic mode's tick turns it off), mode (8: POL) */
static void chrb(int src, int mode) { chr_tab.b[2].src = src + 1; chr_tab.b[2].ch = 5; chr_tab.b[2].mode = mode; chr_tab.b[2].fp = pad_fp(src); chr_st.dirty = 1; }

/* ---- patterns (chr_ptnrec / chr_ptnmap / chr_note): Roland's recorder, map 0x0C0F1610 and note handler */
static unsigned char prec_ev[8]; static int prec_calls; static int prec_orig(unsigned char *ev) { prec_calls++; memcpy(prec_ev, ev, 8); return 5; }
static void prec(int n, int ch, int v) { unsigned char ev[8] = { 0, (unsigned char)n, (unsigned char)ch, 0, (unsigned char)v, 64, 0, 0 }; prec_calls = 0; chr_ptnrec(ev, prec_orig); }
static int pmap_orig(int ch, int n) { return ch == 0 && n >= 47 && n < 107 ? n - 47 : ch == 1 && n >= 47 && n < 107 ? n + 13 : -1; }
static int pnotes; static unsigned char pnote_ev[4], pnote_x, pnote_step; static int pnote_orig(unsigned char *ev) { pnotes++; pnote_step = chr_step; memcpy(pnote_ev, ev, 4); return 7; }
static int pplay(int ch, int n, int vel) { unsigned char ev[8] = { (unsigned char)n, 2, (unsigned char)ch, (unsigned char)vel, pnote_x }; pnotes = 0; return chr_note(ev, pnote_orig); }
static void ptn_tests(void) {
  new_card(); chop(26, 3); work(20);
  CHECK(sliced(26, 3), "(patterns: bank C chopped, 3 slices)");
  prec(47 + 25, 0x40, 100); CHECK(prec_calls == 1 && prec_ev[1] == 47 + 25 && prec_ev[2] == (0x40 | 12), "recording a slice's pad: its note, channel 12 (a slice, not the pad)");
  prec(47 + 25, 0x40, 255); CHECK(prec_ev[1] == 47 + 25 && prec_ev[2] == (0x40 | 12) && prec_ev[4] == 255, "  its note off: the same");
  prec(47 + 24, 0x80, 100); CHECK(prec_ev[2] == (0x80 | 12), "  by a MIDI note on the SP's own channel: the same");
  prec(47 + 27, 0x40, 100); CHECK(prec_calls == 1 && prec_ev[1] == 47 + 27 && prec_ev[2] == 0x40, "  a pad of the bank above its slices: untouched (it doesn't play)");
  prec(47 + 50, 0x40, 100); CHECK(prec_ev[1] == 47 + 50 && prec_ev[2] == 0x40, "  a pad of a normal bank: untouched");
  prec(47 + 3, 0x41, 100); CHECK(prec_ev[1] == 50 && prec_ev[2] == 0x41, "  and one of banks F..J");
  CHECK(chr_ptnmap(12, 47 + 25, pmap_orig) == 25 && chr_ptnmap(13, 47 + 3, pmap_orig) == 63, "recorder's filter: a slice's note counts as its pad");
  CHECK(chr_ptnmap(12, 20, pmap_orig) == -1 && chr_ptnmap(14, 47 + 25, pmap_orig) == -1, "  no pad there, or another channel: none");
  { int r = pplay(12, 47 + 25, 100); CHECK(r == 7 && pnotes == 1 && pnote_ev[0] == 47 + 25 && pnote_ev[1] == 2 && pnote_ev[2] == 0 && pnote_ev[3] == 100, "a pattern's slice note, the bank chopped: Roland plays the pad"); }
  pnote_x = 116 + 7; pplay(12, 47 + 25, 100); CHECK(pnotes == 1 && pnote_step == STEP + S0 + 7 && !chr_step, "  with a step's pitch: the slice at that pitch, and nothing left after it");
  pnote_x = 0; pplay(12, 47 + 25, 100); CHECK(!pnote_step, "  without: none");
  pplay(12, 47 + 25, 255); CHECK(pnotes == 1 && pnote_ev[2] == 0 && pnote_ev[3] == 255, "  its note off: Roland's too");
  pplay(12, 47 + 27, 100); CHECK(!pnotes, "  a slice note for a pad that is no slice now (re-chopped to fewer): not played");
  pplay(0, 47 + 25, 100); CHECK(pnotes == 1 && pnote_ev[2] == 0, "  an old pattern's pad note: Roland's, as before");
  pplay(13, 47 + 3, 100); CHECK(!pnotes, "  a slice note for a bank that isn't chopped: not played");
  open_menu(24); knob(1, 0); confirm(); work(16);
  CHECK(own(24) && own(25), "(chop mode off)");
  pplay(12, 47 + 25, 100); CHECK(!pnotes, "chop mode off: the pattern's slice notes don't play");
  pplay(12, 47 + 25, 255); CHECK(!pnotes, "  nor their note offs reach Roland");
  prec(47 + 25, 0x40, 100); CHECK(prec_ev[2] == 0x40, "  and the pad is recorded as a pad again");
  chop(26, 6); work(20); CHECK(sliced(26, 6), "(chopped again, 6 slices)");
  pplay(12, 47 + 25, 100); CHECK(pnotes == 1 && pnote_ev[2] == 0, "chopped again: the slice notes play the new slices");
  chr_tab.b[3].src = 41; chr_tab.b[3].ch = 6; chr_tab.b[3].mode = 2; mock_page[0] = VT_PLAY; prec(47 + 40, 0x40, 100); CHECK(prec_ev[2] == (0x40 | 5), "(a chromatic bank's key: its own channel, not a slice's)"); chr_tab.b[3].src = 0;
}

/* ---- erasing a pattern's slice notes (DEL + a held pad; mock_erase.h) */
static void erase_slices(int b) {
  int src = 12 * b + 2, hi = b > 4, k, j, bad = 0; char what[160];
  new_card(); sample(src, 20, 0, 0, 2); roland_load(); work(3); memcpy(snap, padinfo, sizeof snap);
  mock_page[0] = VT_PLAY; chop(src, 8); work(30); mock_page[0] = VT_PTNREC;
  sprintf(what, "(erase: bank %c chopped, 8 slices)", 'A' + b); CHECK(sliced(src, 8), what);
  for (k = 0; k < 8; k++) {
    er_clear();
    for (j = 0; j < 8; j++) er_rec(b, j);
    for (j = 0; j < 12; j++) er_add(47 + (12 * b) % 60 + j, 12 + !hi);          /* the same notes in the other half's banks */
    er_erase(b, k);
    for (j = 0; j < er_len; j++) if (er_tr[j].there != (j != k)) bad++;
    if (er_tr[k].ch != 12 + hi || er_mode) bad++;
  }
  sprintf(what, "erase, bank %c, 8 slices: a held pad's slice notes go, the others and the other half's stay", 'A' + b); CHECK(!bad, what);
  er_clear(); er_rec(b, 0); er_rec(b, 5); er_rec(b, 7); er_press(b, 0); er_press(b, 7); er_pass();
  CHECK(!er_tr[0].there && er_tr[1].there && !er_tr[2].there, "  two slices held: both go");
  er_clear(); er_rec(b, 9); er_erase(b, 9); CHECK(er_left() == 0 && er_tr[0].ch == hi, "  a pad above the last slice: its plain notes, as on stock");
  er_clear(); er_rec(b, 6); er_add(47 + (12 * b) % 60 + 6, hi);
  mock_page[0] = VT_PLAY; chop(src, 4); work(30); mock_page[0] = VT_PTNREC; CHECK(sliced(src, 4), "  (chopped again, 4 slices)");
  er_erase(b, 6); CHECK(er_tr[0].there && !er_tr[1].there, "  chopped again to fewer slices: the pad above erases plain notes; the silent slice note stays");
  er_hold(1); er_pass(); er_hold(0); CHECK(er_left() == 0, "  HOLD takes the silent one");
  er_clear(); er_rec(b, 3); er_add(47 + (12 * b) % 60 + 3, hi); er_erase(b, 3);
  CHECK(!er_tr[0].there && er_tr[1].there, "  an old pattern's plain pad note under a slice: stays while the bank is chopped");
  mock_page[0] = VT_PLAY;
}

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
    memset(&chop_tab, 0xA5, sizeof chop_tab); memset(&chop_st, 0, sizeof chop_st); queued = 0; chr_st.ram = 0;
    /* chop_st as the image has it; the tables' RAM (taken from Roland's heap, never cleared by Roland) holds garbage */
    vari_need_load = 1; mock_ui = 0;
    work(25);
    CHECK(!chop_st.go && !chop_st.need && !queued && fwrites == w0 && vari_need_load == 1, "power-on, UI not up yet: nothing of ours runs (the other tables' start-up load waits too), nothing is written");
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
  ptn_tests();
  erase_slices(1); erase_slices(6);
  pol_cache_tests();
  pol_serve_tests();
  pol_reverse_tests();
  printf("%d failures\n", fails);
  return fails != 0;
}

/* ---- chromatic poly, test build E1: a POL bank's source cached in the bank's other 11 head buffers */
static void pol_cache_tests(void) {
  const int B = 2, S = 26;                               /* bank C, source pad 3: 2,000,000 bytes, 61 card pieces */
  new_card(); creads = 0; queued = 0;
  for (int p = 24; p < 36; p++) {
    unsigned char *h = heads[p];
    if (p == S) { memset(h + 4, 0x33, 65536); memset(h + 65548, 0x33, 24576); }
    else { memset(h, 0x77, 4); memset(h + 65540, 0x77, 8); memset(h + 90124, 0x77, 8); }
    memcpy(hsnap[p - 24], h, 90684);
  }
  { int ok = 1; for (int k = 0; k < 33; k++) if (((k * 43) >> 7) != k / 3) ok = 0;
    CHECK(ok, "POL cache: (k * 43) >> 7 = k / 3 for every piece 0..32 (no division)"); }
  playing[29] = 1;
  chrb(S, 10);
  { int p0 = posts; tick(); CHECK(posts == p0 + 1 && queued == 1, "a POL bank: the next tick posts the step command"); }
  { int c0 = creads; run_cmds();
    CHECK(pol_c[B].taken && !playing[29] && hf(24) < 0 && hf(27) < 0 && hf(29) < 0 && hf(31) < 0 && hf(S) == S && !todo_left() && creads == c0,
          "first step: the bank's other 11 pads are stopped and unloaded, not queued for loading; the source stays; no card read");
    CHECK(no_resets() && handles_ok() && table_same(), "  no entry reset, their files closed, Roland's table untouched"); }
  { int ok = 1; for (int i = 0; i < 11; i++) { int c0 = creads; tick(); run_cmds(); if (creads - c0 != 3 || pol_c[B].n != 3 * (i + 1)) ok = 0; }
    CHECK(ok && pol_c[B].n == 33 && pol_c[B].lim == 33, "then one pad's 3 pieces per step: 33 pieces in 11 steps (the source has 61)"); }
  CHECK(cache_ok(B, S, 33), "every piece holds the source's file bytes from its head end + 24576 x k, on pad k / 3 (the source skipped), at +4 / +24580 / +65548");
  CHECK(fields_kept(B, S, hsnap), "  Roland's fields in the 11 buffers are untouched; the source's buffer is untouched");
  { int p0 = posts; work(5); CHECK(posts == p0, "nothing more is posted once the cache is full"); }
  CHECK(table_same() && no_resets() && handles_ok(), "  Roland's table untouched, no handle open or closed twice");

  /* Roland kept off the 11 pads */
  chop_reset(27, orig_reset); chop_reset(35, orig_reset); CHECK(no_resets(), "an entry reset by number for one of the 11 pads doesn't reach Roland's table");
  chop_reset(36, orig_reset); CHECK(resets[36] == 1, "  for a pad of another bank it does"); memcpy(padinfo, snap, sizeof snap); resets[36] = 0;
  chop_erase(29, orig_erase); CHECK(erased == 29 && pol_c[B].n == 33, "delete on one of the 11 pads: Roland's (it never writes the buffer's data); the cache stays"); erased = -1;
  { int j0 = job_calls;
    prm[60] = 50; prm[61] = 60; CHECK(chop_xop(job_ok, 1) == 0 && job_calls == j0 + 1 && pol_c[B].n == 33, "exchange between other banks' pads: Roland's, the cache stays");
    prm[60] = 27; prm[61] = 60; CHECK(chop_xop(job_ok, 0) == 0 && job_calls == j0 + 2 && pol_c[B].n == 0, "copy of one of the 11: Roland's; the bank's cache is emptied first");
    work(12); CHECK(cache_ok(B, S, 33), "  and filled again");
    prm[60] = 60; prm[61] = 35; CHECK(chop_xop(job_ok, 1) == 0 && job_calls == j0 + 3 && pol_c[B].n == 0, "exchange with one of them (either side): the same");
    work(12); CHECK(cache_ok(B, S, 33), "  (filled again)"); }
  open_menu(S); knob(1, 100); CHECK(!mock_led[LED_REC], "the chop menu on a POL bank: EqL dialled, REC doesn't blink");
  confirm(); CHECK(!chop_st.go, "  REC chops nothing"); btn(BTN_REC, 0);

  /* the source changes: start over */
  ((unsigned *)padinfo)[S * 8 + 2] += 8192; memcpy(snap, padinfo, sizeof snap); r_fillhead(heads[S]);
  tick(); run_cmds(); CHECK(pol_c[B].n == 3, "the source's start point edited: the cache starts over from its new head end");
  work(12); CHECK(cache_ok(B, S, 33), "  and is full again, from the new points");
  sample(25, 2, 0, 0, 1); memcpy(snap, padinfo, sizeof snap); r_loadpad(heads[25], 25);
  CHECK(hf(25) == 25, "(Roland loads a new sample on empty pad 2 of the bank: sampling)");
  tick(); run_cmds();
  CHECK(hf(25) < 0 && pol_c[B].taken && pol_c[B].n == 0 && !todo_left() && handles_ok() && no_resets(), "  the next step takes the pad back: unloaded again, the cache starts over");
  work(12); CHECK(cache_ok(B, S, 33), "  and fills again");
  work(15);                                              /* (CHROMA.BIN saved) */
  roland_load(); work(20);
  CHECK(pol_c[B].taken && cache_ok(B, S, 33) && hf(24) < 0 && hf(25) < 0 && handles_ok() && no_resets() && table_same(), "Roland reloads every pad (another card): the 11 are taken back, the cache refilled");
  memset(pol_c, 0xA5, sizeof pol_c); chop_st.init = 0; chr_st.ram = 0; roland_load(); work(20);
  CHECK(pol_c[B].taken && cache_ok(B, S, 33) && hf(24) < 0 && handles_ok() && no_resets(), "power-on (heap RAM garbage, cleared by the first tick): the cache is built");
  { int ok = 1; for (int b = 0; b < 10; b++) if (b != B && (pol_c[b].taken || pol_c[b].n)) ok = 0; CHECK(ok, "  for the POL bank only"); }

  /* giving the pads back */
  chr_tab.b[B].mode = 2; chr_st.dirty = 1; work(15);
  CHECK(!pol_c[B].taken && own(24) && own(25) && own(27) && own(29) && own(31) && own(35) && own(S), "POL off (MON): the 11 pads are loaded again from their own files");
  CHECK(table_same() && no_resets() && handles_ok(), "  their entries untouched, every file open once per buffer");
  chop_erase(29, orig_erase); CHECK(erased == 29, "  delete on them is Roland's again"); erased = -1;
  chr_tab.b[B].mode = 10; chr_st.dirty = 1; work(15); CHECK(cache_ok(B, S, 33), "POL again: cached again");
  chr_tab.b[B].src = 0; work(15);
  CHECK(!pol_c[B].taken && own(24) && own(29) && own(S) && handles_ok(), "the bank's chromatic mode off (CTRL 2 OFF): the pads are given back too");

  /* a short source, a read error */
  chrb(24, 10); work(15);
  CHECK(cache_ok(B, 24, 8) && hf(S) < 0 && hf(24) == 24, "a source with 8 card pieces (pad 1): 8 pieces cached; the other 11 pads (pad 3 too) unloaded");
  { int p0 = posts; work(5); CHECK(posts == p0, "  nothing more to do"); }
  rd_fail = 2; ((unsigned *)padinfo)[24 * 8 + 2] += 4096; memcpy(snap, padinfo, sizeof snap); r_fillhead(heads[24]); work(5);
  CHECK(pol_c[B].n == 1 && pol_c[B].lim == 1, "a card read failing: the cache stops at the pieces read (1)");
  { int p0 = posts; work(5); CHECK(posts == p0, "  and isn't retried until the source changes"); }
  chr_tab.b[B].src = 0; work(15);
  CHECK(!pol_c[B].taken && own(24) && own(S) && table_same() && handles_ok(), "(off)");

  /* chop mode and POL exclude each other */
  chop(S, 4); work(14); CHECK(sliced(S, 4), "(bank C chopped into 4)");
  chrb(S, 2); chr_st.mb = B; chr_st.mpad = S; chr_knob(1, 110);
  CHECK(!(chr_tab.b[B].mode & 8), "CTRL 2 to POL on a chopped bank: it stays MON");
  chr_tab.b[B].mode = 10; work(5);
  CHECK(!pol_c[B].taken && sliced(S, 4) && handles_ok(), "a chopped bank set to POL anyway (an older CHROMA.BIN): no cache, the slices stay");
  chr_tab.b[B].mode = 2; open_menu(24); knob(1, 0); confirm(); work(16); CHECK(!cb(B) && own(24), "(chop off)");
  chr_knob(1, 110); CHECK(chr_tab.b[B].mode & 8, "  then CTRL 2 to POL: POL");
  work(15); CHECK(cache_ok(B, S, 33) && table_same() && no_resets() && handles_ok(), "  and cached");
  chr_tab.b[B].src = 0; work(15); CHECK(own(24) && own(S) && handles_ok(), "(off)");
}

/* ---- chromatic poly, test build E2: the forward feeders' card reads (rd_stub -> chr_rread) served from the cache.
   A feeder as the read sees it: +28 pad, +12 pieces read, +60 handle, +68 head end in the file. */
static int fdr[32];
static unsigned char got[24576];
static int fread_k(int pad, int k, unsigned base, int fd) {
  fdr[28 / 4] = pad; fdr[12 / 4] = k; fdr[60 / 4] = fd; fdr[68 / 4] = (int)base;
  return chr_rread(fd, got, 24576, fdr);
}
static int got_is(int file, unsigned off) { for (int i = 0; i < 24576; i++) if (got[i] != fbyte(file, off + i)) return 0; return 1; }
static int hnd(int p) { return *(int *)(heads[p] + 90152); }
static void pol_serve_tests(void) {
  const int B = 2, S = 26;
  new_card(); queued = 0; chrb(S, 10); work(15);
  unsigned base = *(unsigned *)(heads[S] + 90144);
  CHECK(cache_ok(B, S, 33), "(E2: bank C POL, its cache full)");
  { int ok = 1, c0 = creads;
    for (int k = 0; k < 33; k++) if (fread_k(S, k, base, hnd(S)) != 24576 || !got_is(S, base + 24576u * k)) ok = 0;
    CHECK(ok && creads == c0, "a POL source's note: pieces 0..32 from RAM, the file's bytes, no card read"); }
  { int ok = 1, c0 = creads;
    for (int k = 33; k < 61; k++) if (fread_k(S, k, base, hnd(S)) != 24576 || !got_is(S, base + 24576u * k)) ok = 0;
    CHECK(ok && creads == c0 + 28, "  pieces 33..60 from the card, each from its own offset (seek first)"); }
  { int c0 = creads; CHECK(fread_k(S, 2, base + 4096, hnd(S)) == 24576 && got_is(S, base + 4096 + 2 * 24576) && creads == c0 + 1,
          "a note started from other points (another head end): the card"); }
  { int c0 = creads; CHECK(fread_k(S, 2, base, hnd(50)) == 24576 && got_is(50, base + 2 * 24576) && creads == c0 + 1,
          "  another file handle: the card"); }
  chr_tab.b[B].mode = 2; hpos[S] = 1234;
  { int c0 = creads; CHECK(fread_k(S, 2, base, hnd(S)) == 24576 && got_is(S, 1234) && creads == c0 + 1, "a MON source's note: Roland's read as stock (no seek: where the file is)"); }
  chr_tab.b[B].mode = 10; hpos[50] = 777;
  { int c0 = creads; CHECK(fread_k(50, 2, base, hnd(50)) == 24576 && got_is(50, 777) && creads == c0 + 1, "  any other pad's: the same"); }
  /* the source's start point edited: a note started before keeps its data, one started after gets the new */
  ((unsigned *)padinfo)[S * 8 + 2] += 8192; memcpy(snap, padinfo, sizeof snap); r_fillhead(heads[S]);
  { unsigned nb = *(unsigned *)(heads[S] + 90144); int c0 = creads;
    CHECK(fread_k(S, 5, base, hnd(S)) == 24576 && got_is(S, base + 5 * 24576) && creads == c0, "start point edited: a note started before it still reads its pieces from RAM (the old points' data)");
    CHECK(fread_k(S, 5, nb, hnd(S)) == 24576 && got_is(S, nb + 5 * 24576) && creads == c0 + 1, "  a note started after it: the card");
    tick(); run_cmds(); c0 = creads;
    CHECK(pol_c[B].n == 3 && fread_k(S, 5, base, hnd(S)) == 24576 && got_is(S, base + 5 * 24576) && creads == c0 + 1, "  once the cache starts over: the old note from the card");
    c0 = creads;
    CHECK(fread_k(S, 2, nb, hnd(S)) == 24576 && got_is(S, nb + 2 * 24576) && creads == c0, "  the new one: pieces filled from RAM");
    CHECK(fread_k(S, 3, nb, hnd(S)) == 24576 && got_is(S, nb + 3 * 24576) && creads == c0 + 1, "  pieces not filled yet from the card");
    work(12); base = nb; }
  CHECK(cache_ok(B, S, 33), "(filled again)");
  /* Roland loads a sample into an empty pad of the bank (pad 2: pieces 3..5): those from the card at once */
  sample(25, 2, 0, 0, 1); memcpy(snap, padinfo, sizeof snap); r_loadpad(heads[25], 25);
  { int c0 = creads, ok = 1;
    for (int k = 3; k < 6; k++) if (fread_k(S, k, base, hnd(S)) != 24576 || !got_is(S, base + 24576u * k)) ok = 0;
    CHECK(ok && creads == c0 + 3, "a pad of the bank loaded by Roland (sampling): its pieces from the card at once");
    c0 = creads; CHECK(fread_k(S, 2, base, hnd(S)) == 24576 && fread_k(S, 6, base, hnd(S)) == 24576 && got_is(S, base + 6 * 24576) && creads == c0, "  the other pads' from RAM"); }
  work(15);
  { int c0 = creads, ok = 1;
    for (int k = 0; k < 33; k++) if (fread_k(S, k, base, hnd(S)) != 24576 || !got_is(S, base + 24576u * k)) ok = 0;
    CHECK(ok && creads == c0 && hf(25) < 0, "  then the pad is taken back and the cache refilled: all from RAM"); }
  /* delete, copy onto one of the 11 */
  chop_erase(31, orig_erase); CHECK(erased == 31, "delete on one of the 11: Roland's"); erased = -1;
  { int c0 = creads; CHECK(fread_k(S, 20, base, hnd(S)) == 24576 && got_is(S, base + 20 * 24576) && creads == c0, "  the cache still serves"); }
  prm[60] = 50; prm[61] = 27;
  CHECK(chop_xop(job_copy_roland, 0) == 0 && smp[27] == smp[50] && hf(27) == 27 && !resets[27], "copy of another bank's sample onto one of the 11: Roland's, which loads it there (no entry reset for it)");
  resets[50] = 0;                                        /* (Roland's close of the copied pad's buffer, as stock) */
  { int c0 = creads; CHECK(pol_c[B].n == 0 && fread_k(S, 0, base, hnd(S)) == 24576 && got_is(S, base) && creads == c0 + 1, "  the bank's cache emptied first: from the card"); }
  work(15); memcpy(snap, padinfo, sizeof snap);
  { int c0 = creads, ok = 1;
    for (int k = 0; k < 33; k++) if (fread_k(S, k, base, hnd(S)) != 24576 || !got_is(S, base + 24576u * k)) ok = 0;
    CHECK(ok && creads == c0 && hf(27) < 0 && handles_ok() && no_resets(), "  then pad 4 is taken back, the cache refilled: all from RAM"); }
  chr_tab.b[B].mode = 2; chr_st.dirty = 1; work(15);
  CHECK(own(27) && own(25) && own(24) && table_same() && handles_ok() && no_resets(), "POL off: pad 4 plays the copied sample, pad 2 the sampled one, the others their own");
}

/* ---- chromatic poly, test build E3: reverse notes. A reverse feeder as Roland's reverse classes use it (+24 voice,
   +28 pad, +60 handle, +68 head end, +80 tail = head end + 24 KB x pieces, +8 pieces, +12 pieces read, +16 cursor),
   its two 24 KB buffers; the calls go through the hook (rvio_stub -> chr_rvio; a seek as n = 0) */
#define chr_rvseek(fd, off, f) chr_rvio(fd, (void *)(long)(off), 0, f)
#define chr_rvread chr_rvio
static int rf[2][32];
static unsigned char rb[2][2][24576];
static void rv_new(int v, int pad) {
  memset(rf[v], 0, sizeof rf[v]);
  rf[v][24 / 4] = v + 3; rf[v][28 / 4] = pad; rf[v][60 / 4] = hnd(pad);
  rf[v][68 / 4] = *(int *)(heads[pad] + 90144); rf[v][8 / 4] = *(int *)(heads[pad] + 90164);
  rf[v][80 / 4] = rf[v][68 / 4] + 24576 * rf[v][8 / 4];
}
static void rv_piece(int v, unsigned char *b) {          /* the seek to the tail and its first piece, 512 + 24064 */
  chr_rvread(rf[v][15], b + 24064, 512, rf[v]); chr_rvread(rf[v][15], b, 24064, rf[v]); }
static void rv_start(int v) {                            /* 0x0C092074, state 0: pieces 0 and 1 */
  chr_rvseek(rf[v][15], rf[v][20] - 512, rf[v]); rv_piece(v, rb[v][0]); chr_rvread(rf[v][15], rb[v][1], 24576, rf[v]);
  rf[v][12 / 4] += 2; }
static int rv_refill(int v, int buf) {                   /* 0x0C091F48: the next piece, or the wrap to piece 0 */
  if (rf[v][12 / 4] >= rf[v][8 / 4]) { chr_rvseek(rf[v][15], rf[v][20] - 512, rf[v]); rv_piece(v, rb[v][buf]); rf[v][12 / 4] = 1; return 0; }
  chr_rvread(rf[v][15], rb[v][buf], 24576, rf[v]); return rf[v][12 / 4]++; }
static void rv_load(int v, int m) {                      /* 0x0C092600 after the seek to a point: pieces m, m + 1 */
  rf[v][16 / 4] = rf[v][20] - 24576 * m; rf[v][12 / 4] = m;
  chr_rvseek(rf[v][15], rf[v][16 / 4] - 512, rf[v]); rv_piece(v, rb[v][0]); chr_rvread(rf[v][15], rb[v][1], 24576, rf[v]);
  rf[v][12 / 4] += 2; }
static int rv_is(int v, int buf, int k) {                /* buffer holds reverse piece k: the 24 KB before tail - 24 KB k */
  unsigned a = (unsigned)rf[v][20] - 24576u * (k + 1);
  for (int i = 0; i < 24576; i++) if (rb[v][buf][i] != fbyte(rf[v][28 / 4], a + i)) return 0;
  return 1; }
static void pol_reverse_tests(void) {
  const int B = 2, S = 26;
  { int ok = 1; for (unsigned x = 0; x < 99; x++) if (((x * 171) >> 9) != x / 3) ok = 0;
    for (unsigned r = 0; r < 24576u * 33; r += 512) if ((((r >> 13) * 171) >> 9) != r / 24576) ok = 0;
    CHECK(ok, "E3: piece of a cache offset: ((r >> 13) * 171) >> 9 = r / 24576 for every 512-byte step of 33 pieces"); }
  new_card(); queued = 0; chrb(S, 10); work(15);
  CHECK(cache_ok(B, S, 33), "(bank C POL, cache full: forward pieces 0..32 of 61)");
  rv_new(0, S);
  { int c0 = creads; rv_start(0);
    CHECK(rv_is(0, 0, 0) && rv_is(0, 1, 1) && creads == c0 + 3, "a reverse note's start: pieces 0 and 1 before the tail, from the card (not cached)"); }
  { int ok = 1, c0 = creads, k;
    for (int i = 0; i < 59; i++) { k = rv_refill(0, i & 1); if (!rv_is(0, i & 1, k)) ok = 0; }
    CHECK(ok && creads == c0 + 26, "  refills: pieces 2..60, each the right 24 KB; 2..27 from the card, 28..60 (= forward pieces 32..0) from RAM"); }
  { int c0 = creads; rv_refill(0, 0); CHECK(rv_is(0, 0, 0) && creads == c0 + 2, "  the wrap (LOOP): piece 0 again, from the card"); }
  { int c0 = creads; rv_load(0, 40); CHECK(rv_is(0, 0, 40) && rv_is(0, 1, 41) && creads == c0, "  a seek to a point (pieces 40, 41): from RAM"); }
  /* two reverse notes interleaved, a forward note's reads and the cache's own fill between */
  { int ok = 1; rv_new(0, S); rv_new(1, S); rv_start(0); fread_k(S, 2, *(unsigned *)(heads[S] + 90144), hnd(S)); rv_start(1);
    if (!rv_is(0, 0, 0) || !rv_is(1, 1, 1)) ok = 0;
    for (int i = 0; i < 40; i++) { int k0 = rv_refill(0, i & 1); fread_k(S, 40, *(unsigned *)(heads[S] + 90144), hnd(S));
      int k1 = rv_refill(1, i & 1); if (!rv_is(0, i & 1, k0) || !rv_is(1, i & 1, k1)) ok = 0; }
    CHECK(ok, "two reverse notes of the source interleaved, a forward note reading between: each gets its own pieces"); }
  ((unsigned *)padinfo)[S * 8 + 2] += 8192; memcpy(snap, padinfo, sizeof snap); r_fillhead(heads[S]);
  { int ok = 1; rv_new(0, S); rv_start(0);
    for (int i = 0; i < 30; i++) { int k = rv_refill(0, i & 1); tick(); run_cmds(); if (!rv_is(0, i & 1, k)) ok = 0; }
    CHECK(ok && pol_c[B].n > 0, "a reverse note while the cache fills (the fill reads the shared handle): its own pieces throughout"); }
  work(15);
  /* MON: Roland's calls as stock (one position for the file) */
  chr_tab.b[B].mode = 2;
  { rv_new(0, S); int c0 = creads; rv_start(0); int ok = rv_is(0, 0, 0) && rv_is(0, 1, 1);
    for (int i = 0; i < 10; i++) { int k = rv_refill(0, i & 1); if (!rv_is(0, i & 1, k)) ok = 0; }
    CHECK(ok && creads == c0 + 13, "a MON source's reverse note: Roland's seek and reads, all from the card, right"); }
  { rv_new(0, S); rv_new(1, S); rv_start(0); rv_refill(0, 0); rv_refill(0, 1); rv_start(1); int k = rv_refill(0, 0);
    CHECK(!rv_is(0, 0, k), "  (two of them interleaved get each other's pieces: stock, as POL did before E3)"); }
  chr_tab.b[B].mode = 10;
  { rv_new(0, 50); int c0 = creads; rv_start(0); int ok = rv_is(0, 0, 0) && rv_is(0, 1, 1);
    for (int i = 0; i < 5; i++) { int k = rv_refill(0, i & 1); if (!rv_is(0, i & 1, k)) ok = 0; }
    CHECK(ok && creads == c0 + 8, "another pad's reverse note: Roland's calls as stock"); }

  /* ---- test build E3b: a reverse source caches its last 33 pieces (what its reverse notes play first) */
  new_card(); queued = 0; padinfo[S * 32 + 20] = 1; memcpy(snap, padinfo, sizeof snap); chrb(S, 10); work(30);
  CHECK(pol_c[B].first == 28 && cache_ok(B, S, 33), "E3b: REVERSE on the source: the cache holds forward pieces 28..60 (the 33 before the tail)");
  rv_new(0, S);
  { int c0 = creads, ok; rv_start(0); ok = rv_is(0, 0, 0) && rv_is(0, 1, 1);
    for (int i = 0; i < 31; i++) { int k = rv_refill(0, i & 1); if (!rv_is(0, i & 1, k)) ok = 0; }
    CHECK(ok && creads == c0, "  a reverse note: pieces 0..32 all from RAM, byte for byte, no card read");
    c0 = creads; ok = 1;
    for (int i = 0; i < 28; i++) { int k = rv_refill(0, i & 1); if (!rv_is(0, i & 1, k)) ok = 0; }
    CHECK(ok && creads == c0 + 28, "  pieces 33..60 (forward 27..0) from the card, right"); }
  { unsigned base = *(unsigned *)(heads[S] + 90144); int c0 = creads;
    CHECK(fread_k(S, 0, base, hnd(S)) == 24576 && got_is(S, base) && creads == c0 + 1, "  a forward note of it: its first pieces from the card");
    c0 = creads; CHECK(fread_k(S, 40, base, hnd(S)) == 24576 && got_is(S, base + 40 * 24576) && creads == c0, "  (piece 40, in the cached end: from RAM)"); }
  padinfo[S * 32 + 20] = 0; memcpy(snap, padinfo, sizeof snap);
  tick(); run_cmds();
  CHECK(pol_c[B].first == 0 && pol_c[B].n == 3, "REVERSE turned off: the cache starts over from the head end");
  work(12); CHECK(cache_ok(B, S, 33), "  and holds pieces 0..32 again");
  padinfo[24 * 32 + 20] = 1; memcpy(snap, padinfo, sizeof snap); chrb(24, 10); work(30);
  CHECK(pol_c[B].first == 0 && cache_ok(B, 24, 8), "a reverse source with 8 pieces: all 8 cached (first 0)");
  padinfo[24 * 32 + 20] = 0; memcpy(snap, padinfo, sizeof snap);
}
