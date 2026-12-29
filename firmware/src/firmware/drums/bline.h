/* 404Next drums: the bass's lines, as they are kept on the card, and what plays them on the voice of bass.h. The drums'
   sequencer (seq.h) is the only clock: it calls bl_tick at each of its ticks, 48 a step, with the pattern, so swing,
   chains and following are its business. Runs where the voice does. */
#ifndef BASS_LINE_H
#define BASS_LINE_H
#include "bass.h"
#include "bank.h"

#define BL_MAGIC  0x42535331u                    /* "BSS1": the saved file, a struct bl_bank */
#define BL_SOUNDS 16
#define BL_LOW    12                             /* the lowest note, C0, and the highest, D#4: 60 is C4 */
#define BL_HIGH   63
enum { BL_ACCENT = 1, BL_SLIDE = 2 };

/* A step: its note (0 none), how many steps it lasts, and how often it plays, 0..100. */
struct bl_step { u8 note, len, flags, chance; };
struct bl_line { struct bl_step step[DR_STEPS]; u8 sound, spare[3]; };
struct bl_bank {
    u32 magic;
    struct bv_set set[BL_SOUNDS];
    struct bl_line line[DR_PATTERNS];            /* one for each pattern of the drums */
    u8 level, spare[3];
};

struct bl {
    struct bv v;
    const struct bl_bank *b;                     /* 0: no bass */
    const struct bv_kit *kit;
    float gain;                                  /* of its level at 127 */
    u32 seed, round, last;                       /* the chances' draws; how many times round; after `last`, round 1 */
    int left;                                    /* ticks to the note's end; 0: none to come */
    u8 sound, dirty;                             /* what v is set for; its settings changed */
    u8 mute, hand, slide, skip;                  /* hand: the note is a held key's; slide: it goes on into the next;
                                                    skip: a step (1..16) left out once, as it was just played by hand */
    u8 now;                                      /* the note that sounds, for the lights; 0 none */
    u8 bar, line;                                /* the sequencer's count of bars, last seen; the pattern whose line it plays */
};

DM_INLINE int bl_on(const struct bl *l) { return l->b != 0; }

static void bl_init(struct bl *l, const struct bl_bank *b, const struct bv_kit *kit) {
    bv_init(&l->v);
    l->b = b;
    l->kit = kit;
    l->gain = 0.0f;
    l->seed = 0x2F6E2B1u;
    l->round = 0;
    l->last = 0xFFFFFFFFu;
    l->left = 0;
    l->sound = 255;
    l->dirty = 0;
    l->mute = l->hand = l->slide = l->skip = l->now = 0;
    l->bar = l->line = 0;
}

/* The voice set for the line's sound as its settings are now. */
DM_INLINE void bl_prepare(struct bl *l) {
    u8 s = l->b->line[l->line].sound & 15;
    if (s == l->sound && !l->dirty) return;
    l->sound = s;
    l->dirty = 0;
    bv_derive(&l->v, &l->b->set[s], &l->kit[s]);
}

/* Whether step s plays in this round: drawn from its place alone, so a render knows its last round's from the start. */
static int bl_plays(const struct bl *l, int s, int chance) {
    u32 x = l->seed + (l->round * 16u + (u32)s) * 0x9E3779B9u;
    x = (x ^ x >> 15) * 0x2C1B3C6Du;
    x = (x ^ x >> 12) * 0x297A2D39u;
    x ^= x >> 15;
    return (int)((x >> 16) * 100u >> 16) < chance;
}

/* A key: note 0 lets it go. slide: from the one held before, without a new attack. */
static void bl_hand(struct bl *l, int note, int hot, int slide) {
    if (!note) { if (l->hand) { l->hand = l->now = 0; bv_off(&l->v); } return; }
    slide = slide && l->hand;
    l->hand = 1;
    l->left = 0;
    l->slide = 0;
    bl_prepare(l);
    bv_on(&l->v, note, hot, slide);
    l->now = (u8)note;
}

static __attribute__((noinline)) void bl_rest(struct bl *l) { l->left = 0; l->slide = 0; if (!l->hand) { l->now = 0; bv_off(&l->v); } }

/* A line that starts out of silence starts as a render does: nothing is left in the filter from what played before. */
static void bl_start(struct bl *l) {
    l->round = 0; l->bar = 0; l->skip = 0;
    bl_rest(l);
    if (!bv_active(&l->v)) {
        float bend = l->v.bendw, open = l->v.openw;
        bv_init(&l->v);
        l->v.bend = l->v.bendw = bend;
        l->v.open = l->v.openw = open;
        l->dirty = 1;
    }
}

/* Tick `tick` of pattern pat, the bar-th since the start. swing: how many ticks late the off steps are; off: another
   column is heard alone. */
static __attribute__((noinline)) void bl_tick(struct bl *l, int pat, int bar, int tick, int swing, int off) {
    const struct bl_line *p;
    const struct bl_step *x;
    int s = tick / DR_TICKS, t = tick - s * DR_TICKS, i;
    if (!l->b) return;
    if (l->bar != (u8)bar) { l->bar = (u8)bar; l->round = l->round >= l->last ? 1 : l->round + 1; }
    l->line = (u8)pat;
    if (l->mute || off) { bl_rest(l); return; }
    p = &l->b->line[pat];
    if (l->left && --l->left == 0) bl_rest(l);
    if (tick == 0 && l->slide) {                 /* into the next pattern, if it has a note */
        for (i = 0; i < DR_STEPS && !p->step[i].note; i++) ;
        if (i == DR_STEPS) bl_rest(l);
    }
    if (t != (s & 1 ? swing : 0)) return;
    x = &p->step[s];
    if (!x->note) return;
    if (l->skip == s + 1) { l->skip = 0; return; }
    if (!bl_plays(l, s, x->chance)) { bl_rest(l); return; }      /* left out, and what came before ends here */
    bl_prepare(l);
    bv_on(&l->v, x->note, x->flags & BL_ACCENT, l->slide && !l->hand);
    l->hand = 0;
    l->now = x->note;
    l->slide = (x->flags & BL_SLIDE) != 0;
    i = s + x->len;
    l->left = l->slide ? 0 : i * DR_TICKS + (i & 1 ? swing : 0) - tick - l->kit[l->sound].cut;
}

/* Adds nb blocks to out. */
static __attribute__((noinline)) void bl_render(struct bl *l, float *out, int nb) {
    if (!l->b || !bv_active(&l->v)) return;
    if (l->dirty) bl_prepare(l);
    bv_render(&l->v, out, nb, l->gain * (float)(int)l->b->level);
}

#endif
