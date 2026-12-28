/* 404Next generator: new sounds and patterns for the drums, made on the sampler by two small models (model.h). A plugin
   (../plugin.h) that [MARK] opens from the drums' page.

   A key makes a new drum there. PATTERN SELECT makes 12 patterns for the drums there are; with SHIFT, 8 drums and their
   patterns. PATTERN SELECT held with a pad chooses the pattern heard; MARK redoes that one, in the style of the others. SUB PAD
   plays. REC keeps what was made; CANCEL goes back to the drums, as they were at the last REC. DEL undoes that REC.

   The knobs. CTRL 1: what the last key pressed makes the next time. CTRL 2: how far from the usual the next draws go. CTRL 3:
   how many hits, of the set there is too. All three stay as they are until the power goes off, as the knobs themselves do.

   Trying. What is made goes into T, a copy of the drums' bank that they play from while the page is on. Their own is not
   touched until REC, so nothing of it can be saved by accident.

   Keeping. REC first writes the drums' bank into a file, p_undo, then gives them T: patterns 1 to 12 and their chain if a set
   was made, the drums made. DEL gives them that file's back, but for patterns 13 to 16, the tempo and the level, which are
   theirs; and deletes it. A REC of nothing but another pattern chosen moves the chain alone, and leaves the file.

   Tasks. The UI task only notes what is asked (want); the tick makes it, in the background, and puts it into T. The
   models, 0.7 MB, are in 1.07's heap while the page is on: the tick loads and frees them.

   Floating point. As in the drums, only with interrupts off, and keeping what the FPU held (../drums/drums.c): gn_fp. A
   set takes the processor a sixth of a second, so the models' code lets the interrupts in every 12 microseconds or so
   (GN_PAUSE), its own registers put away and the others' back. */
#include "../plugin.h"
extern void gn_pause(void);
#define GN_PAUSE() gn_pause()
#include "tracks.h"
#include "../drums/api.h"

#define BTN_FX1    25            /* FX 1..5 and MFX: 25..30, left to 1.07 */
#define BTN_MARK   36
#define LED_MARK   18
#define R_PLAYEV   ((evfn)0x0C0C5384)           /* 1.07's own Play page event */
#define REST       10            /* ms between two steps, for the display and the panel: the tick comes before them */
#define SET        DR_SOUNDS     /* want: a set of patterns; before it, a drum for each key */
#define REDO       (SET + 1)     /* and one pattern of the set again */
#define CHUNK      0x4000        /* of a file, between two turns of the others at the card */

static const char p_undo[] = "/404NEXT/GENUNDO.BIN";
static const char p_drums[] = "/404NEXT/GENDRUMS.MDL", p_patterns[] = "/404NEXT/GENPATS.MDL";
static const char t_lod[] = "LOD", t_gen[] = "GEN", t_err[] = "ERR", t_ful[] = "FUL", t_ejc[] = "EJC", t_don[] = "DON",
                  t_und[] = "UND", t_set[] = "SET";
static const char t_type[GT_TYPES][4] = { "BD ", "SD ", "CLP", "CH ", "OH ", "CY ", "TOM", "PER", "BEL", "SHA", "BAS", "SYN", "BLP",
                                          "ZAP", "EFF", "FUZ", "REU" };

static const struct host *H;
static const struct drums_api *D;

static struct dr_bank T;         /* what the drums play while the page is on */
static struct gn_drums md;
static struct gn_patterns mp;
static struct gn_job job;
static float e[GN_LATENT], cond[GN_COND];        /* the set's latents, and what it was made for */

static struct {
    void *drums, *patterns;      /* the files, in the heap */
    float *work;
    struct gn_set *set, *again;  /* again: all of it with one pattern redone, of which only that one is taken */
    volatile int ready;          /* the models are there */
    const char *volatile error;
    volatile u8 want[REDO + 1];
    volatile int making;         /* 1 + what is being made */
    int more;                    /* gn_step's answer */
    unsigned seed, dice[GN_SLOTS];
    volatile u8 slot;            /* the pattern to redo */
    volatile u8 thin;            /* the density changed */
    u8 has;                      /* a set was made */
    volatile u8 fresh;           /* not kept yet: 1 the pattern chosen, 2 sounds or patterns */
    volatile u8 undo;            /* there is a REC to undo */
    volatile u8 keep;            /* asked: 1 REC, 2 DEL */
    const char *volatile note;   /* for the display */
} g;

/* The knobs. */
static struct { volatile u8 type[DR_SOUNDS], daring, density; } kn;          /* 0..100: 50 as the models learnt */

static struct {
    volatile int on;
    reqfn req;
    int nticks;
    int sel, used, shift;        /* PATTERN SELECT is held; a pad was pressed meanwhile; SHIFT was held */
    u8 heard;
    u8 key;                      /* the last pressed, whose type the knob sets */
    u8 typed;                    /* its type is on the display */
    u8 led[68];                  /* each LED as last set, + 1 */
    u8 made[2];                  /* a bit for each key with a new drum */
    const char *note;
    char txt[4], say[4];
} u;

/* ------------------------------------------------------------------ the FPU, in a task */

/* gn_fp calls fn(x, y) with interrupts off, on the task's own stack. fp_theirs: what the FPU held, FPSCR, FPUL, and the
   task's SR. gn_pause, called from inside: ours away (the four a call keeps), theirs back, interrupts on for a moment,
   and the reverse. */
extern void gn_fp(void (*fn)(int x, int y), int x, int y);
unsigned fp_theirs[19];
#define FP_SAVE \
    "    sts.l   fpscr,@-r1\n    mov.l   8f,r0\n    lds     r0,fpscr\n    sts.l   fpul,@-r1\n" \
    "    fmov.s  fr15,@-r1\n    fmov.s  fr14,@-r1\n    fmov.s  fr13,@-r1\n    fmov.s  fr12,@-r1\n" \
    "    fmov.s  fr11,@-r1\n    fmov.s  fr10,@-r1\n    fmov.s  fr9,@-r1\n    fmov.s  fr8,@-r1\n" \
    "    fmov.s  fr7,@-r1\n    fmov.s  fr6,@-r1\n    fmov.s  fr5,@-r1\n    fmov.s  fr4,@-r1\n" \
    "    fmov.s  fr3,@-r1\n    fmov.s  fr2,@-r1\n    fmov.s  fr1,@-r1\n    fmov.s  fr0,@-r1\n"
#define FP_BACK \
    "    fmov.s  @r1+,fr0\n    fmov.s  @r1+,fr1\n    fmov.s  @r1+,fr2\n    fmov.s  @r1+,fr3\n" \
    "    fmov.s  @r1+,fr4\n    fmov.s  @r1+,fr5\n    fmov.s  @r1+,fr6\n    fmov.s  @r1+,fr7\n" \
    "    fmov.s  @r1+,fr8\n    fmov.s  @r1+,fr9\n    fmov.s  @r1+,fr10\n    fmov.s  @r1+,fr11\n" \
    "    fmov.s  @r1+,fr12\n    fmov.s  @r1+,fr13\n    fmov.s  @r1+,fr14\n    fmov.s  @r1+,fr15\n" \
    "    lds.l   @r1+,fpul\n    lds.l   @r1+,fpscr\n    mov.l   @r1,r0\n    ldc     r0,sr\n"
__asm__(
    "    .text\n    .align 2\n"
    "gn_fp:\n"
    "    sts.l   pr,@-r15\n"
    "    mov.l   9f,r1\n    stc     sr,r0\n    mov.l   r0,@r1\n    or      #0xF0,r0\n    ldc     r0,sr\n    nop\n"
    FP_SAVE
    "    mov     r4,r0\n    mov     r5,r4\n    jsr     @r0\n    mov     r6,r5\n"
    "    mov.l   7f,r1\n"
    FP_BACK
    "    lds.l   @r15+,pr\n    rts\n    nop\n"
    "    .align 2\n"
    "gn_pause:\n"
    "    fmov.s  fr12,@-r15\n    fmov.s  fr13,@-r15\n    fmov.s  fr14,@-r15\n    fmov.s  fr15,@-r15\n"
    "    mov.l   7f,r1\n"
    FP_BACK
    "    nop\n    nop\n    nop\n    nop\n"
    "    or      #0xF0,r0\n    ldc     r0,sr\n    nop\n"
    FP_SAVE
    "    fmov.s  @r15+,fr15\n    fmov.s  @r15+,fr14\n    fmov.s  @r15+,fr13\n    rts\n    fmov.s  @r15+,fr12\n"
    "    .align 2\n7:  .long   fp_theirs\n8:  .long   0x000C0000\n9:  .long   fp_theirs+72\n");

/* What the compiler calls for copies and clears. */
void *memcpy(void *d, const void *s, unsigned n) {
    char *p = d; const char *q = s;
    while (n--) *p++ = *q++;
    return d;
}
void *memset(void *d, int c, unsigned n) { char *p = d; while (n--) *p++ = (char)c; return d; }

/* ------------------------------------------------------------------ making (the tick) */

/* A file into memory of the heap, with `more` bytes after it. 0: the reason is in g.error. */
static void *get(const char *path, unsigned more, unsigned *size) {
    unsigned st[5], at = 0;
    char *p = 0;
    int fd, n;
    R_LOCK(14);
    fd = R_STAT(path, st) >= 0 ? R_OPEN(path, 1) : -1;
    R_UNLOCK(14);
    if (fd < 0) { g.error = R_CARDOK() ? t_err : t_ejc; return 0; }
    *size = st[1];
    if (!(p = R_MALLOC(st[1] + more))) g.error = t_ful;
    while (p && at < st[1] && u.on) {
        n = st[1] - at > CHUNK ? CHUNK : (int)(st[1] - at);
        R_LOCK(14);
        n = R_READ(fd, p + at, n);
        R_UNLOCK(14);
        if (n <= 0) { g.error = t_err; break; }
        at += (unsigned)n;
    }
    R_LOCK(14);
    R_CLOSE(fd);
    R_UNLOCK(14);
    if (p && at < st[1]) { R_FREE(p); p = 0; }
    return p;
}
static void drop(void) {
    g.ready = 0;
    if (g.drums) R_FREE(g.drums);
    if (g.patterns) R_FREE(g.patterns);
    g.drums = g.patterns = 0;
    g.has = 0;
}
#define ROOM (44 * 1024)         /* of work, past the patterns' file: the two sets, then the floats */
static void load(void) {
    unsigned size, st[5];
    R_DELAY(2 * REST);
    R_LOCK(14);
    g.undo = R_STAT(p_undo, st) >= 0 && st[1] == sizeof(struct dr_bank);
    R_UNLOCK(14);
    if (!(g.drums = get(p_drums, 0, &size))) return;
    if (gn_open_drums(&md, g.drums, size)) { g.error = t_err; return; }
    if (!(g.patterns = get(p_patterns, ROOM, &size))) return;
    if (gn_open_patterns(&mp, g.patterns, size)) { g.error = t_err; return; }
    g.set = (struct gn_set *)((char *)g.patterns + size);
    g.again = g.set + 1;
    g.work = (float *)(g.set + 2);
    if ((unsigned)(gn_work(&mp) + GN_DRUM_WORK(&md)) * 4 + 2 * sizeof *g.set > ROOM) { g.error = t_err; return; }
    g.ready = 1;
}

/* The spread of the draws: 0.3 at 0, 1 at 50, 1.6 at 100. Past that one drum in forty can't be heard. With the FPU. */
static float daring(void) {
    int n = kn.daring;
    return n <= 50 ? 0.3f + 0.014f * (float)n : 1.0f + 0.012f * (float)(n - 50);
}

/* Side B is a close variation: the same latents, moved by `VARY` of a new draw. */
#define VARY 0.3f
#define KEEP 0.9539392014f                       /* sqrt(1 - VARY^2): as spread as any draw */
static void fp_drum(int key, int side) {
    float *z = g.work, *w = z + 2 * GN_Z;
    int i;
    if (!side) gn_normals(z, GN_Z, daring(), &g.seed);
    else {
        gn_normals(z + GN_Z, GN_Z, VARY * daring(), &g.seed);
        for (i = 0; i < GN_Z; i++) z[i] = KEEP * z[i] + z[GN_Z + i];
    }
    gn_drum(&md, kn.type[key], z, w, T.sound[key].side[side]);
    gt_plain(T.sound[key].side[side]);
}
static void make_drum(int key) {
    T.extra[key < 8] &= (u8)~(1 << (key & 7));                               /* no longer the kit's metal or partials */
    gn_fp(fp_drum, key, 0);
    gn_fp(fp_drum, key, 1);
    R_DELAY(REST);
    T.knob[key][0] = 128;
    T.knob[key][1] = 0;
    u.made[key >> 3] |= (u8)(1 << (key & 7));
    g.fresh = 2;
    D->touch(key);
}

/* The chain begins with the pattern heard, and goes round those the model tied to it. */
static void hear(int slot) {
    u.heard = (u8)slot;
    if (g.has) T.nchain = (u8)gt_chain(g.set, slot, T.chain);
    else { T.nchain = 1; T.chain[0] = (u8)slot; }
    D->rechain(slot);
}
static void fp_draw(int slot, int y) {           /* a set; or that slot of it again */
    static const unsigned short *sound[GN_PARTS];
    int i;
    (void)y;
    for (i = 0; i < GN_PARTS; i++) sound[gt_part[i]] = T.sound[i].side[0];
    /* The swing: a twelfth of a step here, 0.4 of two steps at 1 there. */
    gn_kit(sound, (float)(int)T.bpm, (float)(int)T.swing * (1.0f / 9.6f), cond);
    if (slot < 0) gn_draw(&mp, daring(), &g.seed, e, g.work);
    else gn_redraw(&mp, slot, daring(), &g.seed, e, g.work);
    gn_begin(&job, &mp, cond, e, g.work, slot < 0 ? g.set : g.again);
}
static void fp_step(int x, int y) { (void)x; (void)y; g.more = gn_step(&job); }
static int draw(int slot) {                      /* 0: the page was left meanwhile */
    gn_fp(fp_draw, slot, 0);
    do { R_DELAY(REST); gn_fp(fp_step, 0, 0); } while (g.more && u.on);
    return !g.more;
}
static void track(int slot) { gt_pattern(g.set, slot, gt_least(kn.density), g.dice[slot], &T.pat[slot]); }
static void make_set(void) {
    int i;
    if (!draw(-1)) return;
    for (i = 0; i < GN_SLOTS; i++) { g.dice[i] = gn_random(&g.seed); track(i); }
    g.has = 1;
    g.fresh = 2;
    hear(u.heard);
}
static void redo(int slot) {
    if (!g.has || slot >= GN_SLOTS || !draw(slot)) return;
    memcpy(g.set->p[slot], g.again->p[slot], sizeof g.set->p[slot]);
    g.set->length[slot] = g.again->length[slot];
    g.dice[slot] = gn_random(&g.seed);
    track(slot);
    g.fresh = 2;
}
static void thin(void) {
    int i;
    if (!g.has) return;
    for (i = 0; i < GN_SLOTS; i++) track(i);
    g.fresh = 2;
}

/* The bank as it is now into p_undo, then T into the drums. */
static void keep(void) {
    int fd, n = 0;
    if (!g.fresh) return;
    if (g.fresh == 2) {
        R_LOCK(14);
        fd = R_CREATE(p_undo);
        if (fd >= 0) { n = R_WRITE(fd, D->bank, sizeof T); R_CLOSE(fd); }
        if (n != (int)sizeof T) R_DELETE(p_undo);
        R_UNLOCK(14);
        g.undo = n == (int)sizeof T;
        if (!g.undo) { g.note = R_CARDOK() ? t_ful : t_ejc; return; }
    }
    D->keep(&T, g.has);
    g.fresh = 0;
    g.note = t_don;
}
/* And back. Read in place of T, which the drums play meanwhile. */
static void undo(void) {
    const struct dr_bank *b = D->bank;
    int fd, n = 0, i;
    if (!g.undo) return;
    R_LOCK(14);
    fd = R_OPEN(p_undo, 1);
    if (fd >= 0) { n = R_READ(fd, &T, sizeof T); R_CLOSE(fd); }
    R_UNLOCK(14);
    if (n != (int)sizeof T || T.magic != DR_MAGIC) {
        memcpy(&T, b, sizeof T);
        g.note = R_CARDOK() ? t_err : t_ejc;
    } else {
        memcpy(&T.pat[GN_SLOTS], &b->pat[GN_SLOTS], (DR_PATTERNS - GN_SLOTS) * sizeof T.pat[0]);
        T.bpm = b->bpm; T.swing = b->swing; T.level = b->level; T.follow = b->follow;
        D->keep(&T, 1);
        R_LOCK(14);
        R_DELETE(p_undo);
        R_UNLOCK(14);
        g.undo = 0;
        g.note = t_und;
    }
    g.has = g.fresh = 0;
    for (i = 0; i < 2; i++) u.made[i] = 0;
    D->touch(-1);
    u.heard = T.chain[0] < GN_SLOTS ? T.chain[0] : 0;
    D->rechain(T.chain[0]);
}

static void g_tick(int ms) {
    int i, any;
    (void)ms;
    if (!u.on) { drop(); return; }
    if (!g.ready && !g.error) load();
    if (g.error || !u.on) return;
    do                                           /* the drums first: the patterns are made for them */
        for (any = i = 0; i <= REDO && u.on; i++) {
            if (!g.want[i]) continue;
            g.want[i] = 0;
            g.making = i + 1;
            if (!any) R_DELAY(REST);
            if (i == SET) make_set();
            else if (i == REDO) redo(g.slot);
            else { make_drum(i); if (!D->playing() && !g.want[SET]) D->hit(i); }
            g.making = 0;
            any = 1;
        }
    while (any && u.on);
    if (g.thin) { g.thin = 0; thin(); }
    i = g.keep;
    g.keep = 0;
    if (i && u.on) { if (i == 1) keep(); else undo(); }
}

/* ------------------------------------------------------------------ the page (UI task) */

static void led(int id, int v) {                 /* a blink set again starts over */
    if (v == 2 && u.led[id] == 3) return;
    u.led[id] = (u8)(v + 1);
    R_LED(id, v);
}
static int key_led(int k) { return k < 12 ? LED_PAD + k : LED_BANK + k - 12; }

static int g_request(void *q, int kind, int pad, int vel) {            /* the pads are keys; MIDI and patterns play */
    return kind == K_PANEL ? 0 : u.req(q, kind, pad, vel);
}
static void want(int what) {
    g.seed ^= D->clock() * 0x9E3779B1u;          /* when a key is pressed is chance enough */
    g.want[what] = 1;
}

static void leave(void) {
    int i;
    u.on = 0;                                    /* the tick stops what it makes, and frees the models */
    D->use(0);
    D->rechain(D->pattern());
    for (i = 0; i < 16; i++) R_LED(key_led(i), 0);
    R_LED(LED_SUBPAD, 0); R_LED(LED_PTN, 0); R_LED(LED_MARK, 0); R_LED(LED_REC, 0); R_LED(LED_DEL, 0);
    *REQ_PTR = u.req;
}

static void say(const char *s, int typed) { u.note = s; u.nticks = 8; u.typed = (u8)typed; }
static void say_n(int c, int n) {                /* 0..100 */
    int t = 0;
    u.say[0] = (char)(n > 99 ? '1' : c);
    if (n > 99) n -= 100;
    for (; n > 9; n -= 10) t++;
    u.say[1] = (char)(t || u.say[0] == '1' ? '0' + t : ' ');
    u.say[2] = (char)('0' + n);
    say(u.say, 0);
}
static void knob(int id, int v) {
    int n = v < 0 ? 0 : v * 101 >> 7;
    if (id == KNOB_CTRL1) {
        n = v < 0 ? 0 : v * GT_TYPES >> 7;
        kn.type[u.key] = gt_order[n];
        say(t_type[n], 1);
    } else if (id == KNOB_CTRL2) {
        kn.daring = (u8)n;
        say_n('D', n);
    } else if (id == KNOB_CTRL3) {
        if (n != kn.density) { kn.density = (u8)n; g.thin = 1; }
        say_n('H', n);
    }
}

static int g_event(void *page, struct event *ev) {
    int id = ev->id, v = ev->val, k, i;
    if (ev->type == 1) { knob(id, v); return 0; }
    if (id >= BTN_FX1 && id < BTN_FX1 + 6) return R_PLAYEV(page, ev);
    k = id >= 1 && id <= 12 ? id - 1 : id >= BTN_BANK && id < BTN_BANK + 4 ? id - BTN_BANK + 12 : -1;
    if (!v) {
        if (id == BTN_PTN && u.sel) {
            u.sel = 0;
            if (!u.used) { if (u.shift) for (i = 0; i < GN_PARTS; i++) want(i); want(SET); }
        }
        return 0;
    }
    if (k >= 0) {
        if (!u.sel) { u.key = (u8)k; want(k); }
        else { u.used = 1; if (k < GN_SLOTS) { hear(k); if (g.has && !g.fresh) g.fresh = 1; } }
        return 0;
    }
    switch (id) {
    case BTN_PTN: u.sel = 1; u.used = 0; u.shift = R_HELD(BTN_FUNC); break;
    case BTN_SUBPAD:
        if (R_HELD(BTN_FUNC)) { leave(); H->menu(); }
        else D->play(!D->playing());
        break;
    case BTN_MARK:
        if (!g.has && !g.want[SET] && g.making != SET + 1) { say(t_set, 0); break; }               /* a set first */
        g.slot = (u8)D->pattern();
        want(REDO);
        break;
    case BTN_REC: g.keep = 1; break;
    case BTN_DEL: g.keep = 2; break;
    case BTN_CANCEL: leave(); H->go(PG_DRUMS); break;
    }
    return 0;
}

static int g_refresh(void *page) {
    int i, v, n = 0;
    const char *s;
    (void)page;
    for (i = 0; i < 16; i++) {
        if (u.sel) {                             /* the patterns: the one heard, and those that follow it */
            for (v = n = 0; n < T.nchain; n++) if (T.chain[n] == i) v = 1;
            if (i == D->pattern()) v = 2;
        } else if (g.want[i] || g.making == i + 1) v = 2;
        else if (D->playing()) v = D->sounds(i);
        else v = u.made[i >> 3] >> (i & 7) & 1;
        if (u.nticks && u.typed && !u.sel && i == u.key) v = 2;
        led(key_led(i), v);
    }
    n = g.want[REDO] || g.making == REDO + 1;
    led(LED_MARK, n ? 2 : 1);
    v = g.want[SET] || g.making == SET + 1;
    led(LED_PTN, v ? 2 : g.has);
    v |= n;
    led(LED_SUBPAD, D->playing());
    led(LED_REC, g.fresh ? 2 : 0);
    led(LED_DEL, g.undo);
    if (g.note) { say(g.note, 0); g.note = 0; }
    if (g.error) s = g.error;
    else if (!g.ready) s = t_lod;
    else if (v) s = t_gen;
    else if (u.nticks) { u.nticks--; s = u.note; }
    else {
        n = D->pattern() + 1;
        u.txt[0] = 'P'; u.txt[1] = n > 9 ? '1' : ' '; u.txt[2] = (char)('0' + (n > 9 ? n - 10 : n)); u.txt[3] = 0;
        s = u.txt;
    }
    R_SHOWS(s, 1);
    return 0;
}

static void g_open(void) {
    int i;
    D = H->plugin(PG_DRUMS)->api;
    for (i = 0; i < (int)(sizeof T / 4); i++) ((volatile u32 *)&T)[i] = ((const volatile u32 *)D->bank)[i];
    D->use(&T);
    for (i = 0; i <= REDO; i++) g.want[i] = 0;
    for (i = 0; i < (int)sizeof u.led; i++) u.led[i] = 0;
    u.made[0] = u.made[1] = 0;
    u.sel = 0;
    u.heard = (u8)(D->pattern() < GN_SLOTS ? D->pattern() : 0);
    g.error = 0;
    g.has = g.fresh = g.undo = g.keep = g.thin = 0;
    u.key = 0;
    g.note = 0;
    u.nticks = 0;
    u.req = *REQ_PTR;
    *REQ_PTR = g_request;
    u.on = 1;
}
static int g_init(const struct host *h) {
    int i;
    H = h;
    for (i = 0; i < DR_SOUNDS; i++) kn.type[i] = gt_type[i];
    kn.daring = kn.density = 50;
    return 0;
}

PLUGIN(g_init, g_open, g_event, g_refresh, g_tick);
