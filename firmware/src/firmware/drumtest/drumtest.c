/* The drums' test for a real SP-404 (docs/plans/hardware-test-drums.md): loaded by 404Next 3.00, as it is installed, in
   place of the browser. 3.00 keeps 16 KB for this file and the drums need 77, so they go into Roland's heap: the test
   build of DRUMS.PLG is linked for DT_BASE, in the middle of what is free there, and a block that has it inside is
   taken until power-off. From then on this only passes the page's calls on. Never released; make.py builds both. */
#include "../plugin.h"
#include "../browser/mixchain.h"

#define DT_MAGIC 0x53505801u     /* ../ext.h at version 1, 3.00's: "SPX" and 1 */
#define DT_BLOCK 0x90000u

static struct { struct plg_hdr *p; const char *err; unsigned block; int closing; } dt;

static void dt_menu(void) { dt.closing = 1; }          /* there is none here: back to 1.07's page */
static int no_import(const char *path, int pad, int keep) { (void)path; (void)pad; (void)keep; return -1; }
static int not_importing(void) { return 0; }
static const struct host dt_host = { dt_menu, mix_link, mix_unlink, no_import, not_importing };

/* From the tick: card access allowed. */
static const char *dt_load(void) {
    struct plg_hdr *p = (struct plg_hdr *)DT_BASE;
    unsigned char *c;
    int fd, n = 0;
    dt.block = (unsigned)R_MALLOC(DT_BLOCK);
    if (!dt.block || dt.block > DT_BASE || dt.block + DT_BLOCK < DT_BASE + DT_ROOM) return "E 1";
    R_LOCK(14);
    fd = R_OPEN("/404NEXT/DRTEST.PLG", 1);
    if (fd >= 0) { n = R_READ(fd, p, DT_ROOM); R_CLOSE(fd); }
    R_UNLOCK(14);
    if (n < (int)sizeof *p || p->magic != PLG_MAGIC || p->base != DT_BASE || p->size != (unsigned)n ||
        p->end > DT_BASE + DT_ROOM) return "E 2";
    for (c = (unsigned char *)p + n; c < (unsigned char *)p->end; c++) *c = 0;
    R_OPURGE(DT_BASE, DT_ROOM);
    if (p->init(&dt_host)) return "E 3";
    dt.p = p;
    return 0;
}

static void dt_open(void) {
    if (!dt.p && !dt.err) dt.err = dt_load();
    if (dt.p) dt.p->open();
}
static int dt_event(void *page, struct event *e) {
    int r;
    if (dt.p) {
        r = dt.p->event(page, e);
        if (!dt.closing) return r;
        dt.closing = 0;
    } else if (e->type || e->id != BTN_CANCEL || !e->val) return 0;
    R_SETPAGE(0, 1);
    return -1;
}
static int dt_refresh(void *page) {
    if (dt.p) return dt.p->refresh(page);
    R_SHOWS(dt.err ? dt.err : "---", 1);
    return 0;
}
static void dt_tick(int ms) { if (dt.p) dt.p->tick(ms); }

struct ext_hdr {
    unsigned magic, size, sum;
    void (*open)(void); int (*event)(void *, struct event *); int (*refresh)(void *); void (*tick)(int);
};
__attribute__((section(".ext.header"), used)) const struct ext_hdr ext_header = {
    DT_MAGIC, 0, 0, dt_open, dt_event, dt_refresh, dt_tick };
