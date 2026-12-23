/* Host test: the settings files, byte for byte (N2). One session on the model card (mock_card.h): loads, changes,
   copy / exchange, a changed or moved sample, invalid files, a card not ready, a failing create, a chopped bank,
   PAD_INFO reloaded. Every file written is logged when it is closed (tick, name, length, a 64-bit hash of its bytes),
   and after each step the saved part of every table in RAM. run_tests.sh compares the log with store_expected.txt,
   which today's code wrote (N1): the settings code may change, the files and the moments they are written may not. */
#include "mock_card.h"
static FILE *logf;
static unsigned long long fnv(const void *p, int n) {
  const unsigned char *b = p; unsigned long long h = 1469598103934665603ull;
  while (n-- > 0) { h ^= *b++; h *= 1099511628211ull; }
  return h;
}
static int closes[8];                                   /* files written, per card slot, since the last step */
static void logged(int f) {                              /* mock_card.h: a file written to was closed */
  const char *n = strrchr(fname[f], '/') + 1;
  closes[f]++;
  fprintf(logf, "t=%d %s %d %016llx\n", ticks_run, n, flen[f], fnv(fdata[f], flen[f]));
}
static void ram(void) {                                  /* the part of each table its file saves */
  fprintf(logf, "  ram VARISPD %016llx CHROMA %016llx MUTEGRP %016llx PAN %016llx CHOP %016llx\n",
          fnv(&vari_tab, sizeof vari_tab), fnv(&chr_tab, sizeof chr_tab), fnv(&mute_st, 124), fnv(&pan_tab, 124),
          fnv(&chop_tab, sizeof chop_tab));
}
static void step(const char *what) { fprintf(logf, "# %s\n", what); memset(closes, 0, sizeof closes); }
static int writes_of(const char *name) {                 /* the file `name` written since the last step */
  for (int i = 0; i < 8; i++) if (fname[i][0] && !strcmp(strrchr(fname[i], '/') + 1, name)) return closes[i];
  return 0;
}
static int file_slot(const char *name) {
  for (int i = 0; i < 8; i++) if (fname[i][0] && !strcmp(strrchr(fname[i], '/') + 1, name)) return i;
  return -1;
}
static int job_exch(void) {                              /* Roland's exchange worker: the two pads' entries and files */
  int a = prm[60], b = prm[61]; unsigned char t[32], s;
  memcpy(t, padinfo + a * 32, 32); memcpy(padinfo + a * 32, padinfo + b * 32, 32); memcpy(padinfo + b * 32, t, 32);
  s = smp[a]; smp[a] = smp[b]; smp[b] = s;
  return 0;
}
static int job_fail(void) { return 1; }
static void speed(int p, int v) { vari_tab.e[p].pos = (s8)v; vari_dirty_ms = 1; }
static void group(int p, int v) { mute_st.g[p] = (unsigned char)v; mute_st.dirty = 1; }
static void pan(int p, int v) { pan_tab.v[p] = (s8)v; pan_tab.dirty = 1; }
static void bank(int b, int src, int ch, int mode) {
  chr_tab.b[b].src = (unsigned char)(src + 1); chr_tab.b[b].ch = (unsigned char)ch; chr_tab.b[b].mode = (unsigned char)mode;
  chr_tab.b[b].fp = pad_fp(src); chr_st.dirty = 1;
}
int main(int argc, char **argv) {
  logf = argc > 1 ? fopen(argv[1], "w") : stdout;
  if (!logf) return 2;
  on_close = logged;

  step("a card with samples and no settings files: loaded, nothing written");
  new_card(); work(15); ram();
  CHECK(!writes_of("VARISPD.BIN") && !writes_of("CHROMA.BIN") && !writes_of("MUTEGRP.BIN") && !writes_of("PAN.BIN"),
        "no settings file: the load writes nothing");

  step("a speed changed: VARISPD.BIN 1 s later");
  speed(2, 5); work(15); ram();
  CHECK(writes_of("VARISPD.BIN") == 1, "a speed change: one VARISPD.BIN write");

  step("a group and a pan changed in one tick");
  group(2, 3); pan(50, -20); work(15); ram();
  CHECK(writes_of("MUTEGRP.BIN") == 1 && writes_of("PAN.BIN") == 1, "group and pan: one write each");

  step("a chromatic bank (POL, octave +2)");
  bank(0, 2, 1, 4 | 8); work(15); ram();
  CHECK(writes_of("CHROMA.BIN") == 1, "a chromatic bank: one CHROMA.BIN write");

  step("all four changed in one tick: written in one tick, in their order");
  speed(50, -12); bank(4, 50, 2, 2); group(55, 10); pan(55, 50); work(15); ram();

  step("a speed changed twice, 0.5 s apart: one write, 1 s after the second");
  speed(2, 6); work(5); speed(2, 7); work(15); ram();
  CHECK(writes_of("VARISPD.BIN") == 1, "two changes close together: one write");

  step("copy pad 2 (speed, group) onto empty pad 3");
  prm[60] = 2; prm[61] = 3; CHECK(!chop_xop(job_copy_roland, 0), "copy done"); work(15); ram();

  step("exchange pads 2 and 50");
  prm[60] = 2; prm[61] = 50; CHECK(!chop_xop(job_exch, 1), "exchange done"); work(15); ram();

  step("a copy that fails: nothing moves, nothing written");
  prm[60] = 50; prm[61] = 84; CHECK(chop_xop(job_fail, 0) == 1, "copy failed"); work(15); ram();

  step("pad 50 recorded over (another sample length)");
  sample(50, 13, 0, 0, 2); work(15); ram();

  step("pad 55's sample moved to pad 60 (speed follows by fingerprint; group and pan reset)");
  speed(55, 9); work(15);
  memcpy(padinfo + 60 * 32, padinfo + 55 * 32, 32); smp[60] = smp[55]; reset_entry(55); smp[55] = 0; work(15); ram();

  step("PAD_INFO reloaded: every file read again, nothing written");
  roland_load(); work(15); ram();

  step("VARISPD: a speed out of range and one on an empty pad load as stored; MUTEGRP: a group on an empty pad loads as 0");
  fdata[file_slot("VARISPD.BIN")][4 + 2 * 2] = 100;
  fdata[file_slot("VARISPD.BIN")][4 + 100 * 2] = 5;
  fdata[file_slot("MUTEGRP.BIN")][4 + 100] = 5;
  roland_load(); work(15); ram();
  CHECK(vari_tab.e[2].pos == 100 && vari_tab.e[100].pos == 5 && !mute_st.g[100], "speeds load unchecked, an empty pad's group as 0");
  step("invalid files: VARISPD short, CHROMA another magic, MUTEGRP a group out of range, PAN another fingerprint");
  flen[file_slot("VARISPD.BIN")] = 100;
  fdata[file_slot("CHROMA.BIN")][0] ^= 1;
  fdata[file_slot("MUTEGRP.BIN")][4 + 3] = 99;
  fdata[file_slot("PAN.BIN")][124 + 2] ^= 0x40;
  roland_load(); work(15); ram();
  step("then a change of each: written as loaded");
  speed(84, 1); bank(7, 84, 3, 1); group(84, 1); pan(84, 1); work(15); ram();

  step("no settings files at all, PAD_INFO reloaded: defaults");
  for (int i = 0; i < 8; i++) if (fname[i][0] && strstr(fname[i], ".BIN") && !strstr(fname[i], "CHOP")) flen[i] = 0;
  roland_load(); work(15); ram();
  speed(2, 3); work(15); ram();

  step("card not ready for 2 s: written when it is");
  speed(2, 4); card_busy = 1; work(20); card_busy = 0; work(5); ram();

  step("PAN.BIN can't be created: not retried until the next change");
  cr_fail = "/ROLAND/SP-404SX/SMPL/PAN.BIN"; pan(3, 10); work(15); cr_fail = 0; work(15);
  pan(3, 11); work(15); ram();

  step("bank C chopped into 4 slices of pad 26 (CHOP.BIN first), then a slice's speed");
  speed(26, 2); group(26, 4); pan(26, -5); work(15);
  chop(26, 4); work(25); ram();
  speed(25, 8); work(15); ram();

  step("PAD_INFO reloaded with bank C chopped");
  roland_load(); work(30); ram();

  step("chop mode off on bank C: the pads' own values back");
  open_menu(26); knob(1, 0); confirm(); work(25); ram();

  fprintf(logf, "# end\n");
  if (logf != stdout) fclose(logf);
  printf("%d failures\n", fails);
  return fails != 0;
}
