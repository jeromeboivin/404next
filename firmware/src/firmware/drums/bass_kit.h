/* 404Next drums: the bass's 16 sounds as they come, a row for each style (bass.h). The settings: wave 1, wave 2, spread,
   sub, cutoff, resonance, envelope depth, decay, glide, accent, drive. */
#ifndef BASS_KIT_H
#define BASS_KIT_H
#include "bass.h"

static const struct bv_kit bv_kit[16] = {
    /* hip-hop */
    { { { BW_SINE,   0,             64, 44,  70,  0,   0, 60, 55, 64,  8 } }, "SUB", BF_LADDER,  4,   0,  0,  7.0f, 0.00f, 0.60f, 0.0f, 0.80f, 0.030f, 0.030f, 0.37f },
    { { { BW_SINE,   0,             64,  0,  80,  0,   0, 60, 66, 64, 50 } }, "808", BF_LADDER,  4,   0, 14,  7.0f, 0.00f, 0.70f, 0.0f, 0.00f, 0.120f, 0.030f, 0.39f },
    { { { BW_SAW,    BW_SAW + 1,    64, 84,  60, 20,  25, 40, 60, 64, 40 } }, "FAT", BF_LADDER,  6,   0,  0, 11.0f, 0.80f, 0.30f, 0.0f, 0.60f, 0.040f, 0.030f, 0.38f },
    { { { BW_SINE,   BW_TRI + 1,    64,  0,  84,  0,   0, 40, 58, 64, 68 } }, "BOO", BF_LADDER,  6,   0, 19,  0.0f, 0.30f, 0.19f, 0.0f, 0.00f, 0.050f, 0.028f, 0.50f },
    /* house */
    { { { BW_SAW,    BW_SQUARE + 1, 64, 50,  46, 40,  70, 24, 52, 64, 24 } }, "PLC", BF_LADDER, 12,   0,  0,  6.0f, 0.50f, 0.02f, 1.8f, 0.00f, 0.020f, 0.030f, 0.83f },
    { { { BW_SQUARE, BW_SQUARE + 1, 64, 84,  72, 10,  20, 14, 52, 64, 16 } }, "ORG", BF_LADDER, 10,  12,  0,  0.0f, 0.55f, 0.10f, 0.0f, 0.30f, 0.018f, 0.030f, 0.40f },
    { { { BW_TRI,    BW_SQUARE + 1, 64, 60,  52, 50,  44, 32, 62, 64, 30 } }, "RUB", BF_LADDER,  8,   0,  3,  4.0f, 0.35f, 0.14f, 0.0f, 0.10f, 0.025f, 0.020f, 0.68f },
    { { { BW_TRI,    BW_SINE + 1,   64, 60,  62, 14,  14, 30, 56, 64, 18 } }, "DEP", BF_LADDER,  8, -12,  0,  0.0f, 0.60f, 0.20f, 0.0f, 0.50f, 0.035f, 0.030f, 0.38f },
    /* techno */
    { { { BW_SAW,    BW_SQUARE + 1, 64, 70,  50, 46,  50, 22, 52, 64, 90 } }, "TEC", BF_LADDER, 12,   0,  0,  9.0f, 0.60f, 0.09f, 0.0f, 0.10f, 0.018f, 0.030f, 0.59f },
    { { { BW_SINE,   BW_SAW + 1,    64, 70,  42, 16,  10, 46, 56, 64, 84 } }, "RBL", BF_LADDER,  4,   0,  0,  0.0f, 0.12f, 0.30f, 0.0f, 0.60f, 0.060f, 0.030f, 0.35f },
    { { { BW_SAW,    BW_SAW + 1,    64, 50,  54, 46,  14, 60, 70, 64, 50 } }, "DRO", BF_LADDER,  2, -12,  0, 14.0f, 0.90f, 0.60f, 0.0f, 0.90f, 0.090f, 0.030f, 0.36f },
    { { { BW_SQUARE, BW_SAW + 1,    64, 60,  62, 40,  44, 18, 50, 64, 96 } }, "HRD", BF_LADDER, 14,   7,  0,  8.0f, 0.60f, 0.08f, 0.0f, 0.00f, 0.015f, 0.030f, 0.60f },
    /* electro */
    { { { BW_SQUARE, BW_SQUARE + 1, 64, 60,  66, 24,  32, 24, 54, 64, 28 } }, "SQR", BF_LADDER,  8,   0,  0,  7.0f, 0.50f, 0.11f, 0.0f, 0.20f, 0.018f, 0.030f, 0.48f },
    { { { BW_SAW,    BW_SAW + 1,    64, 84,  60, 44,  50, 26, 56, 64, 40 } }, "ELC", BF_LADDER,  8,  12,  0,  5.0f, 0.40f, 0.12f, 0.0f, 0.15f, 0.022f, 0.030f, 0.62f },
    { { { BW_SAW,    0,             64,  0,  58, 92,  56, 46, 60, 64, 30 } }, "ACD", BF_DIODE,  20,   0,  0,  7.0f, 0.00f, 1.20f, 0.0f, 0.00f, 0.008f, 0.030f, 0.57f },
    { { { BW_SQUARE, BW_SINE + 1,   64, 60,  72, 30,  24, 20, 54, 64, 40 } }, "2AP", BF_LADDER, 10,   0, 24,  0.0f, 0.50f, 0.10f, 0.0f, 0.00f, 0.018f, 0.020f, 0.59f },
};

#endif
