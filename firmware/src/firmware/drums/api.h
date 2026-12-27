/* 404Next drums: what the generator (../generator) and the conversion (../convert) may ask of them, through struct
   plg_hdr's api. UI task or tick; integers only. */
#ifndef DRUM_API_H
#define DRUM_API_H
#include "bank.h"

/* A hit alone, as a sample: the sound, its knobs and how hard it is hit (64 plain, 127 accented). What came of it: its
   frames, how loud it is in all, and its highest point, past 32767 when it is cut there. */
struct dr_take { u8 key, pitch, morph, vel; unsigned frames, loud; int peak; };

struct drums_api {
    const struct dr_bank *bank;                  /* the drums, as they are saved */
    void (*use)(const struct dr_bank *b);        /* from now on they play these instead; 0: theirs again. Not saved */
    void (*play)(int on);
    void (*hit)(int key);
    void (*touch)(int key);                      /* this sound changed; -1: all */
    void (*rechain)(int pat);                    /* the chain changed: from its start at the next bar, `pat` until then */
    int (*playing)(void);
    int (*pattern)(void);                        /* the one heard */
    int (*sounds)(int key);                      /* 1 while it sounds */
    unsigned (*clock)(void);                     /* frames since the drums first opened */
    void (*keep)(const struct dr_bank *b, int chain);      /* these become theirs, and are saved; 0: but for the chain */
    int (*sample)(struct dr_take *t, const char **file);   /* the tick only. Makes one, and writes it into a file unless
                                                    `file` is 0, then with the frames a first time found. 0; 1: not
                                                    yet, ask again; -1: the card */
};
#endif
