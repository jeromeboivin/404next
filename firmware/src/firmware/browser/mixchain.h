/* 404Next: the audio interrupt's mixer pointer (MIXP), shared by the extension's hooks: the preview (browser.c)
   and the sidechain (sidechain.c). Each hook's stub calls the one after it (`next`), the last one 1.07's mixer, so
   a hook can come and go in any order without silencing the others. 1.07 writes the pointer only at power-on
   (a start-up function, then the mixer from about 2.8 s), never while sampling or resampling.
   Needs MIXER and MIXP. */
#ifndef MIXCHAIN_H
#define MIXCHAIN_H

typedef void (*mixfn)(void *voices, int n);
struct mixhook { mixfn stub; mixfn volatile next; };

void pv_stub(void *voices, int n);
void sc_stub(void *voices, int n);
static struct mixhook mix_hooks[2] = { { pv_stub, (mixfn)MIXER }, { sc_stub, (mixfn)MIXER } };
#define PV_HOOK (&mix_hooks[0])
#define SC_HOOK (&mix_hooks[1])

/* The word that calls h: MIXP, or another hook's next; 0 if h isn't in the chain. */
static volatile unsigned *mix_caller(struct mixhook *h) {
    int i;
    if (*MIXP == (unsigned)h->stub) return MIXP;
    for (i = 0; i < 2; i++)
        if (mix_hooks[i].next == h->stub) return (volatile unsigned *)&mix_hooks[i].next;
    return 0;
}

/* At the head of the chain: h runs first, then what MIXP called. Its next is set before MIXP points at it. */
static void mix_link(struct mixhook *h) {
    if (mix_caller(h)) return;
    h->next = (mixfn)*MIXP;
    *MIXP = (unsigned)h->stub;
}

/* Out of the chain, wherever it is: its caller calls its next instead. */
static void mix_unlink(struct mixhook *h) {
    volatile unsigned *w = mix_caller(h);
    if (w) *w = (unsigned)h->next;
}

#endif
