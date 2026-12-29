/* Roland's erase of a pattern's notes while recording (DEV_NOTES "Erasing chromatic notes and slices from a pattern"),
   as traced in the official image; include after extra.c. The page (0x0C0B9B08) turns a held pad into a channel and a
   note through the literal we hook and posts it; the sequencer keeps one channel for all and up to 13 notes
   (0x0C0B972C); while erasing, an event of the pass that matches (0x0C0B8ADC: that channel and one of the notes, or
   everything under HOLD) is not written again. er_stock 1: Roland's converter (mock_chr.h) as it is, without ours. */
static int er_stock;
static int er_mode, er_ch, er_n[13];                         /* 0x0C13B296, 0x0C13B298, 0x0C13B299.. (128: free) */
static struct { int note, ch, there; } er_tr[256]; static int er_len;   /* the pattern: its notes, still there or not */
static void er_conv(int bank, int idx, int *ch, int *note) {
  unsigned char c = 77, n = 77;
  if (er_stock) er_padnote(bank, idx, &c, &n); else chr_ptnera(bank, idx, &c, &n);
  *ch = c; *note = n;
}
static void er_start(void) { int i; er_mode = er_ch = 0; for (i = 0; i < 13; i++) er_n[i] = 128; }
static void er_press(int bank, int idx) {
  int i, c, n; er_conv(bank, idx, &c, &n);
  for (i = 0; i < 13; i++) if (er_n[i] == 128) { if (er_mode != 2) er_mode = 1; er_ch = c; er_n[i] = n; return; }
}
static void er_release(int bank, int idx) {
  int i, c, n, left = 0; er_conv(bank, idx, &c, &n);
  for (i = 0; i < 13; i++) { if (er_n[i] == n) er_n[i] = 128; if (er_n[i] != 128) left = 1; }
  er_mode = left;
}
static void er_hold(int on) { int i, left = 0; for (i = 0; i < 13; i++) left |= er_n[i] != 128; er_mode = on ? 2 : left; }
static int er_match(int note, int ch) {
  int i;
  if (er_mode != 1) return er_mode == 2;
  for (i = 0; i < 13; i++) if (ch == er_ch && er_n[i] == note) return 1;
  return 0;
}
static void er_clear(void) { er_len = 0; er_start(); }
static void er_add(int note, int ch) { er_tr[er_len].note = note; er_tr[er_len].ch = ch & 63; er_tr[er_len++].there = 1; }
static void er_pass(void) { int i; for (i = 0; i < er_len; i++) if (er_match(er_tr[i].note, er_tr[i].ch)) er_tr[i].there = 0; }
static int er_left(void) { int i, n = 0; for (i = 0; i < er_len; i++) n += er_tr[i].there; return n; }
/* a pad recorded as the unit does: Roland's note of it, through our recorder hook */
static int er_recorig(unsigned char *ev) { er_add(ev[1], ev[2]); return 1; }
static void er_rec(int bank, int idx) {
  unsigned char ev[8] = { 0, 0, 0, 0, 100, 64, 0, 0 };
  er_padnote(bank, idx, &ev[2], &ev[1]); ev[2] |= 0x40;
  chr_ptnrec(ev, er_recorig);
}
/* hold a pad for one pass, then let go */
static void er_erase(int bank, int idx) { er_start(); er_press(bank, idx); er_pass(); er_release(bank, idx); }
