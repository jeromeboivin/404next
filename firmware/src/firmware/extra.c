/* SP-404SX/A EXTRAfirmware: per-pad tape-style varispeed for the Roland SP-404SX / SP-404A (system 1.07).
   - TIME/BPM page, CTRL 3: per-pad speed (fully left OFF, -12 .. +7 semitones, fully right PTN = follow the
     pattern tempo, 0.25x .. 4x). The display shows the tempo you hear; CTRL 1 / CTRL 2 show their value x speed.
   - Audio: a wrapper around every sample feeder's fill() asks Roland's fill for floor(phase + F*ratio) source
     frames and resamples them (linear interpolation) in place into the F-frame block. Normal speed calls
     Roland's fill directly (bit-identical to stock).
   - Saving: speeds are kept in VARISPD.BIN on the card and follow the sample (copy / exchange / delete).
   - Chromatic mode, per bank: SHIFT + TIME/BPM opens a chromatic menu (TIME/BPM blinks) for the last pad played
     and makes it its bank's source: the bank's 12 pads play it at 0..+11 semitones + 12 x octave, MIDI notes on
     the bank's own channel play it with note 60 = its own pitch (silent above B6). Menu: CTRL 1 MIDI channel
     (free ones only), CTRL 2 OFF / MON (one note at a time) / POL (every key and MIDI note its own voice: chords; a
     note is its pitch, owned by its latest trigger), CTRL 3 octave -2..+2. Any number of banks at once. Keys work on the play
     page, the TIME/BPM page and while resampling (RDY / REC); elsewhere the pads play as stock. Saved in
     CHROMA.BIN; a bank turns off when its source sample changes.
   - Mute groups (SHIFT + MARK menu, CTRL 1), pan (SHIFT + START/END/LEVEL menu, CTRL 3), and chop mode (the
     SHIFT + MARK menu's CTRL 2 / CTRL 3: equal slices of a sample over its bank's pads; feat/chop.c).
   Placement (src/tools/build.py: AREAS and PLACEMENT, which make link.ld): the free 1 KB above the vector table,
   Roland's hidden PAD_INFO debug dump, two unreferenced Roland routines, and methods and vtables of the disabled
   factory test pages.
   Every Roland function called from here is named by its address in the official 1.07 image, in roland.h. */

#include "roland.h"                 /* Roland's addresses, ids and page structures */

#define NOINLINE __attribute__((noinline))   /* where a function goes: build.py's placement table */
#ifndef SECT
#define SECT(x) __attribute__((section(x)))
#endif

#include "feat/vari.h"
#include "feat/chroma.h"
#include "feat/mute.h"
#include "feat/pan.h"
#include "feat/chop.h"
#include "feat/diag.h"
#include "core/ui.c"
#include "core/pages.c"
#include "feat/vari.c"
#include "feat/chroma.c"
#include "feat/mute.c"
#include "feat/pan.c"
#include "core/audio.c"
#include "core/voice.c"
#include "core/late.c"
#include "core/store.c"
#include "feat/chop.c"
#include "feat/poly.c"
#include "feat/diag.c"
#include "core/tick.c"
#include "feat/backup.c"
#include "feat/resmp.c"
#include "ext.c"
