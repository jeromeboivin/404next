/* The drums' bass voice as a shared library, for test_bass_voice.py (ctypes). */
#include "drums/bass.h"
#include "drums/bass_kit.h"

static struct bv V;
static struct bv_set S;
static int K;

int bl_nset(void) { return BV_NSET; }
const char *bl_name(int k) { return bv_kit[k].name; }
int bl_cut(int k) { return bv_kit[k].cut; }
void bl_kit(int k, unsigned char *set) { int i; for (i = 0; i < BV_NSET; i++) set[i] = bv_kit[k].set.v[i]; }
/* Sound k with these settings, from silence. */
void bl_begin(int k, const unsigned char *set) {
    int i;
    K = k;
    bv_init(&V);
    for (i = 0; i < BV_NSET; i++) S.v[i] = set[i];
    bv_derive(&V, &S, &bv_kit[k]);
}
void bl_set(int i, int x) { S.v[i] = (unsigned char)x; bv_derive(&V, &S, &bv_kit[K]); }
void bl_on(int note, int hot, int slide) { bv_on(&V, note, hot, slide); }
void bl_off(void) { bv_off(&V); }
int bl_active(void) { return bv_active(&V); }
float bl_pitch(void) { return V.pitch; }
/* 4 nb samples into out. */
void bl_render(float *out, int nb) {
    int i;
    for (i = 0; i < 4 * nb; i++) out[i] = 0.0f;
    bv_render(&V, out, nb, 1.0f);
}
