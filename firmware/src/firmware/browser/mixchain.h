/* 404Next: the audio interrupt's mixer pointer (MIXP), shared by the hooks of the browser's preview and of the
   plugins. Each hook's stub calls the one after it (`next`), the last one 1.07's mixer, so a hook can come and go in
   any order without silencing the others. The host knows every hook that was ever linked: the code and the hook stay
   where they are until power-off, so an interrupt halfway through one is never caught out.

   1.07 writes the pointer (a start-up function, then its mixer) at power-on, and again each time it has stopped its
   audio: a Backup Load does, and leaves every hook out. So the chain starts at mix_head, what the pointer is to be, and
   mix_keep, from the host's tick, puts it back once 1.07's mixer is there. */
#ifndef MIXCHAIN_H
#define MIXCHAIN_H

#define MIX_MAX 8
static struct mixhook *mix_hooks[MIX_MAX];
static volatile unsigned mix_head = MIXER;

/* MIXP as it is to be: not while 1.07's start-up function is there. */
static void mix_keep(void) {
    unsigned is = *MIXP;
    int i;
    for (i = 0; i < MIX_MAX; i++) if (mix_hooks[i] && is == (unsigned)mix_hooks[i]->stub) is = MIXER;
    if (is == MIXER) *MIXP = mix_head;
}

/* The word that calls h: mix_head, or another hook's next; 0 if h isn't in the chain. A hook that is out keeps its next:
   it isn't in the chain itself, so it can't be h's caller. */
static volatile unsigned *mix_caller(struct mixhook *h) {
    volatile unsigned *w = &mix_head;
    int i, n;
    for (n = 0; n <= MIX_MAX; n++) {
        if (*w == (unsigned)h->stub) return w;
        for (i = 0; i < MIX_MAX; i++) if (mix_hooks[i] && *w == (unsigned)mix_hooks[i]->stub) break;
        if (i == MIX_MAX) return 0;                                    /* 1.07's mixer: the end */
        w = (volatile unsigned *)&mix_hooks[i]->next;
    }
    return 0;
}

/* At the head of the chain: h runs first, then what the head was. Its next is set before MIXP points at it. */
static void mix_link(struct mixhook *h) {
    int i;
    for (i = 0; i < MIX_MAX && mix_hooks[i] != h; i++) if (!mix_hooks[i]) { mix_hooks[i] = h; break; }
    if (i == MIX_MAX || mix_caller(h)) return;
    h->next = (mixfn)mix_head;
    mix_head = (unsigned)h->stub;
    mix_keep();
}

/* Out of the chain, wherever it is: its caller calls its next instead. */
static void mix_unlink(struct mixhook *h) {
    volatile unsigned *w = mix_caller(h);
    if (w) *w = (unsigned)h->next;
    mix_keep();
}

#endif
