/* 404Next drums: what the generator (../generator) may ask of them, through struct plg_hdr's api. UI task or tick; integers only. */
#ifndef DRUM_API_H
#define DRUM_API_H
#include "bank.h"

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
};
#endif
