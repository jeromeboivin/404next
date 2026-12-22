/* 404Next: the audio interrupt's mixer pointer (MIXP), shared by the hooks of the browser's preview and of the
   plugins. Each hook's stub calls the one after it (`next`), the last one 1.07's mixer, so a hook can come and go in
   any order without silencing the others. 1.07 writes the pointer only at power-on (a start-up function, then the
   mixer from about 2.8 s), never while sampling or resampling. The host knows every hook that was ever linked: the
   code and the hook stay where they are until power-off, so an interrupt halfway through one is never caught out. */
#ifndef MIXCHAIN_H
#define MIXCHAIN_H

#define MIX_MAX 8
static struct mixhook *mix_hooks[MIX_MAX];

/* The word that calls h: MIXP, or another hook's next; 0 if h isn't in the chain. A hook that is out keeps its next:
   it isn't in the chain itself, so it can't be h's caller. */
static volatile unsigned *mix_caller(struct mixhook *h) {
    volatile unsigned *w = MIXP;
    int i, n;
    for (n = 0; n <= MIX_MAX; n++) {
        if (*w == (unsigned)h->stub) return w;
        for (i = 0; i < MIX_MAX; i++) if (mix_hooks[i] && *w == (unsigned)mix_hooks[i]->stub) break;
        if (i == MIX_MAX) return 0;                                    /* 1.07's mixer: the end */
        w = (volatile unsigned *)&mix_hooks[i]->next;
    }
    return 0;
}

/* At the head of the chain: h runs first, then what MIXP called. Its next is set before MIXP points at it. */
static void mix_link(struct mixhook *h) {
    int i;
    for (i = 0; i < MIX_MAX && mix_hooks[i] != h; i++) if (!mix_hooks[i]) { mix_hooks[i] = h; break; }
    if (i == MIX_MAX || mix_caller(h)) return;
    h->next = (mixfn)*MIXP;
    *MIXP = (unsigned)h->stub;
}

/* Out of the chain, wherever it is: its caller calls its next instead. */
static void mix_unlink(struct mixhook *h) {
    volatile unsigned *w = mix_caller(h);
    if (w) *w = (unsigned)h->next;
}

#endif
