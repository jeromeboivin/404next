/* Host test: backups (feat/backup.c). Roland's backup name filter (0x0C08104C, DEV_NOTES "Backups" b) modelled in C,
   with its strcmp through bk_name as the filter's literal is on the unit (bk_stub); and bk_job, which Backup Save and
   Load run first (bks_stub / bkl_stub), on the model card (mock_card.h): every change not yet written is written
   before Roland's job (in one tick's order: the settings files, then CHOP.BIN). Roland's packing, its folder deletion and the backup page are not modelled. */
#include "ext.h"
static struct ext_hdr ext_mem;                         /* where the extension goes */
#undef EXT_BASE
#define EXT_BASE ((unsigned long)&ext_mem)
#include "mock_card.h"
typedef int (*cmpf)(const char *, const char *);
static int filter(const char *n, cmpf cmp) {            /* Roland's 0x0C08104C, as traced: 1 = into the backup */
  size_t len = strlen(n);
  if (!cmp(n, "PAD_INFO.BIN") || !cmp(n, "STPINFO.BIN")) return 1;
  if (len != 12) return 0;
  if (!strncmp(n, "PTN", 3) && (!strncmp(n + 8, ".BIN", 4) || !strncmp(n + 8, ".bin", 4))) return 1;
  if ((unsigned char)(n[0] - 'A') >= 10) return 0;
  return !strncmp(n + 8, ".WAV", 4) || !strncmp(n + 8, ".wav", 4) || !strncmp(n + 8, ".AIF", 4) || !strncmp(n + 8, ".aif", 4);
}
static int cmps;                                        /* Roland's strcmp, as bk_name's orig */
static int rstrcmp(const char *a, const char *b) { cmps++; return strcmp(a, b); }
static int hooked(const char *a, const char *b) { return bk_name(a, b, rstrcmp); }
static int stock(const char *a, const char *b) { return strcmp(a, b); }
/* Roland's Save / Load job, as bk_job's orig: what the card holds when it starts */
static int jobs, job_a, job_b, seen_writes; static unsigned char seen_vari[244];
static int job(int a, int b) {
  int s = file_of("/ROLAND/SP-404SX/SMPL/VARISPD.BIN");
  jobs++; job_a = a; job_b = b; seen_writes = fwrites;
  if (s >= 0) memcpy(seen_vari, fdata[s], 244);
  return 7;
}
static int order[8], norder;
static void closed(int f) { if (norder < 8) order[norder++] = f; }
/* the extension's own entry, which runs the job: what the card holds when it is asked to */
static int asked;
static int backup(int a, int b, int (*j)(int, int)) { asked = fwrites + 1; return j(a, b) + 1; }
int main(void) {
  /* ---- the filter */
  static const char *ours[] = { "VARISPD.BIN", "CHROMA.BIN", "MUTEGRP.BIN", "PAN.BIN", "CHOP.BIN" };
  static const char *names[] = { "PAD_INFO.BIN", "STPINFO.BIN", "PTN00001.BIN", "PTN00001.bin", "A0000001.WAV",
    "J0000012.aif", "K0000001.WAV", "DIAG.BIN", "VARISPD.BI", "VARISPD.BIN2", "varispd.bin", "PAN.BI", "CHOP.BIN ",
    "XPAN.BIN", "CHROMA.BIN.BAK", "", "A000001.WAV" };
  int ok = 1;
  for (int i = 0; i < 5; i++) ok &= filter(ours[i], hooked) == 1 && filter(ours[i], stock) == 0;
  CHECK(ok, "our five settings files pass the filter (stock: none of them)");
  ok = 1;
  for (int i = 0; i < (int)(sizeof names / sizeof *names); i++) ok &= filter(names[i], hooked) == filter(names[i], stock);
  CHECK(ok, "every other name as stock: Roland's files pass, DIAG.BIN and near misses don't");
  cmps = 0; filter("A0000001.WAV", hooked);
  CHECK(cmps == 12, "a name not ours: Roland's strcmp as before, after ours (5 + 1 per call)");
  CHECK(bk_name("PAD_INFO.BIN", "PAD_INFO.BIN", rstrcmp) == 0 && bk_name("A", "B", rstrcmp) < 0 &&
        bk_name("B", "A", rstrcmp) > 0, "Roland's answer kept for its own names (equal, less, greater)");

  /* ---- Save / Load: what is due, written first */
  new_card(); work(15);
  on_close = closed;
  norder = 0; fwrites = 0;
  CHECK(bk_job(3, 5, job) == 7 && jobs == 1 && job_a == 3 && job_b == 5 && !seen_writes && !norder,
        "nothing changed: nothing written, Roland's job with its arguments, its result back");
  vari_tab.e[2].pos = 9; vari_dirty_ms = 1; mute_st.g[2] = 4; mute_st.dirty = 1; work(3);   /* 0.3 s: not yet due */
  CHECK(!fwrites, "(a change 0.3 s old: not written yet by the tick)");
  bk_job(1, 0, job);
  CHECK(seen_writes == fwrites && seen_vari[4 + 2 * 2] == 9 && norder == 2 && !strcmp(fname[order[0]] + 22, "VARISPD.BIN") &&
        !strcmp(fname[order[1]] + 22, "MUTEGRP.BIN"), "a change not yet written: on the card before Roland's job");
  fwrites = 0; work(15);
  CHECK(!fwrites, "  and not written again by the tick after");
  chop(26, 4); work(4);                                  /* chopped: CHOP.BIN and the slices' values due, not written */
  norder = 0; fwrites = 0; bk_job(0, 0, job);
  CHECK(norder == 4 && seen_writes == fwrites && !strcmp(fname[order[3]] + 22, "CHOP.BIN"),
        "a bank just chopped: the slices' values and CHOP.BIN, all before Roland's job");
  roland_load();                                         /* PAD_INFO reloaded, our load not run yet */
  norder = 0; fwrites = 0; vari_dirty_ms = 1; bk_job(0, 0, job);
  CHECK(!fwrites && !norder, "a load pending: the files read, nothing written (the tables are the card's)");

  /* ---- 404Next: the extension runs the job, when it is there */
  new_card(); work(15); jobs = 0; made[0] = 0;
  CHECK(!ext_load() && bk_job(3, 5, job) == 7 && jobs == 1 && !made[0], "no extension: Roland's job, no folder made");
  ext_mem.backup = backup; ext_st.state = 1;
  vari_tab.e[2].pos = 11; vari_dirty_ms = 1; fwrites = 0;
  CHECK(bk_job(3, 5, job) == 8 && jobs == 2 && job_a == 3 && job_b == 5 && asked == 2 && !made[0],
        "loaded: it is given the job and its arguments once the settings are written, its result back");
  CHECK(ext_st.state == 1, "  and it isn't opened by that");
  printf("%d failures\n", fails);
  return fails != 0;
}
