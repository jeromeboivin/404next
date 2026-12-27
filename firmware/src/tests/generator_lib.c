/* The generator's models as a shared library, for test_generator_py.py, which compares them with pythonic's. */
#pragma GCC diagnostic ignored "-Wunused-function"
#include "../firmware/generator/model.h"

static struct gn_drums drums;
static struct gn_patterns patterns;

int open_drums(void *file, u32 size) { return gn_open_drums(&drums, file, size); }
int open_patterns(void *file, u32 size) { return gn_open_patterns(&patterns, file, size); }
int work_size(void) { int n = gn_work(&patterns); return n > GN_DRUM_WORK(&drums) ? n : GN_DRUM_WORK(&drums); }
int set_size(void) { return (int)sizeof(struct gn_set); }

void drum(int type, const float *z, float *work, unsigned short *to) { gn_drum(&drums, type, z, work, to); }
void normals(float *x, int n, float daring, u32 seed) { gn_normals(x, n, daring, &seed); }
void spread(const float *normal, float *e) { gn_spread(&patterns, normal, e); }
void respread(int slot, const float *normal, float *e) { float work[GN_LATENT]; gn_respread(&patterns, slot, normal, e, work); }
void kit(const unsigned short *sounds, float bpm, float swing, float *cond) {
    const unsigned short *s[GN_PARTS];
    int i;
    for (i = 0; i < GN_PARTS; i++) s[i] = sounds + i * GN_NUMBERS;
    gn_kit(s, bpm, swing, cond);
}
void make(const float *cond, const float *e, float *work, struct gn_set *set) {
    struct gn_job j;
    gn_begin(&j, &patterns, cond, e, work, set);
    while (gn_step(&j)) ;
}
