/* SP-404SX/A EXTRAfirmware: backups carry the settings (one translation unit: included by extra.c) */
/* ------------------------------------------------------------------ backups */
/* Roland's Backup Save packs the files of SMPL and PTN that its name filter (0x0C08104C) passes into the backup's
   containers, each with its path; Backup Load deletes SMPL and PTN whole and writes every packed file back to its path
   (DEV_NOTES "Backups"). The filter compares a name with PAD_INFO.BIN and STPINFO.BIN through its own literal (bk_stub):
   our settings files compare equal there, so they are packed and come back like PAD_INFO.BIN. Their names are the
   settings table's files and CHOP.BIN, after "/ROLAND/SP-404SX/SMPL/" (22 characters): a later row's file is in backups
   by itself. A backup without them (stock, v2.30, older) loads as no settings: Load deletes ours with the folder. */
typedef int (*cmpfn)(const char *a, const char *b);
NOINLINE int bk_name(const char *name, const char *ref, cmpfn orig) {
    int k;
    for (k = 0; k <= ST_ROWS; k++)
        if (!orig(name, (k < ST_ROWS ? st_rows[k].path : chop_path) + 22)) return 0;
    return orig(name, ref);
}
/* Backup Save and Load (bks_stub / bkl_stub, the backup page, UI task), with Roland's tick loop off: one tick of ours
   first, with the 1 s wait counted as over, so every change not yet written is on the card before Save packs it, and
   nothing is left for the tick to write into the folder Load restores. (All due at once, the files go in the tick's
   order: the settings, then CHOP.BIN; the tick writes CHOP.BIN first after a chop only by its earlier timer.)
   404Next: then the job is the extension's to run (browser/host.c), read from the card here if it wasn't yet: it adds
   the sidechain's and the drums' files. Without it, a backup may still hold /404NEXT/DRUMS.BIN, and 1.07's Load gives
   up at a file whose folder is missing: so the folder is made. */
#include "../ext.h"
typedef int (*jobfn)(int a, int b);
int ext_load(void);
static const char bk_dir[] SECT(".rodata.ext") = "/404NEXT";
#define R_BKLOAD ((jobfn)0x0C0821DC)
NOINLINE int bk_job(int a, int b, jobfn orig) {
    chop_tick(0, 1000);
    if (ext_load()) return ((struct ext_hdr *)EXT_BASE)->backup(a, b, orig);
    if (orig == R_BKLOAD) R_MKDIR(bk_dir);
    return orig(a, b);
}
