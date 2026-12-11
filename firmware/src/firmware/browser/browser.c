/* SP-404SX Plus: the sample browser, loaded from the card by the loader (../ext.c) the first time SHIFT + SUB PAD
   is pressed on the Play page. See docs/plans/sample-browser-milestone.md.
   First increment (B2): opens, shows F 1, and CANCEL closes it. Every other event is taken while it is open. */
#include "../ext.h"

typedef signed char s8;
struct event { int type; unsigned char id; s8 val; };

#define R_SHOWS   ((void (*)(const char *s, int f))0x0C0CFF84)        /* display text                     */
#define R_SETPAGE ((void (*)(void *mgr, int slot))0x0C0BE884)          /* show page `slot` (1 = play page) */
#define BTN_CANCEL 34

static const char t_page[] = "F 1";     /* idle: folder page 1 */

static void b_open(void) { }

static int b_event(void *page, struct event *e) {
    (void)page;
    if (e->type == 0 && e->id == BTN_CANCEL && e->val) { R_SETPAGE(0, 1); return -1; }
    return 0;
}

static int b_refresh(void *page) { (void)page; R_SHOWS(t_page, 1); return 0; }

static void b_tick(int ms) { (void)ms; }

/* size and sum are filled in by src/tools/build.py */
__attribute__((section(".ext.header"), used)) const struct ext_hdr ext_header = {
    EXT_MAGIC, 0, 0, b_open, b_event, b_refresh, b_tick,
};
