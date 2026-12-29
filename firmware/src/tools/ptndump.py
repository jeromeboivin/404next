#!/usr/bin/env python3
"""List the notes of a pattern file, with what EXTRAfirmware stores in them (docs/DEV_NOTES.md, "Chromatic notes in
patterns"): plain pads, chromatic notes (semitones from the source's own pitch) and chop slices.

usage: python3 src/tools/ptndump.py PTN00001.BIN        (/ROLAND/SP-404SX/PTN on the card; 00001 = bank A pad 1)

Read only. The last lines are the file's footer, not notes. Only tried on made-up data until checked on a real file.
"""
import struct
import sys


def name(note, ch):
    ch &= 63
    if note == 128:
        return 'rest'
    if ch in (0, 1, 12, 13) and 47 <= note <= 106:
        pad = note - 47 + 60 * (ch % 12)
        return ('slice ' if ch > 11 else 'pad   ') + 'ABCDEFGHIJ'[pad // 12] + str(pad % 12 + 1)
    if 2 <= ch <= 11 and note < 128:
        return 'chrom %s %+d' % ('ABCDEFGHIJ'[ch - 2], note - 60)
    return '?'


def lines(d):
    for i in range(0, len(d) - 7, 8):
        delay, note, ch, _, vel, _, length = struct.unpack('>BBBBBBH', d[i:i + 8])
        yield '%5d  delay %3d  %-12s vel %3d  len %5d   (note %d, channel %d)' % (
            i, delay, name(note, ch), vel, length, note, ch)


if __name__ == '__main__':
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    with open(sys.argv[1], 'rb') as f:
        print('\n'.join(lines(f.read())))
