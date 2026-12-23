#!/usr/bin/env python3
"""Decode DIAG.BIN, the diagnostics build's recorder file (/ROLAND/SP-404SX/DIAG.BIN; docs/DEV_NOTES.md "Diagnostics").

usage: python3 src/tools/diag.py DIAG.BIN          plain-text report (paste it into a hardware report)
       python3 src/tools/diag.py DIAG.BIN --csv    the intervals as CSV

The layout is src/firmware/feat/diag.h's struct diag_file, formats 1 to 3 (2 adds the slots hanging on Roland's
stopping / waiting lists, lone channels and a snapshot of the voice slots; 3 a trace of the button presses while
resampling with patterns). The writer's byte order is told by the mark
at offset 4 (0x0102): the unit writes big-endian, the host tests little-endian. Other formats are refused.
"""
import struct, sys

FORMATS = (1, 2, 3)
RING = 16
# struct diag_iv: ticks, blocks, passes, passes with more than 1 / 4 / 16 waiting, speed x channels max (16.16),
# queue max, voices max, then format 1: spare; format 2: slots on lists 7 / 8 at most, the longest there (ms), lone ticks
IV = {1: 'IIIIIIIHBB', 2: 'IIIIIIIHBBHH', 3: 'IIIIIIIHBBHH'}
IV_FIELDS = {1: ('ticks', 'blocks', 'passes', 'p1', 'p4', 'p16', 'smax', 'qmax', 'vmax', 'spare'),
             2: ('ticks', 'blocks', 'passes', 'p1', 'p4', 'p16', 'smax', 'qmax', 'vmax', 'hang_n', 'hang_ms', 'lone')}
IV_FIELDS[3] = IV_FIELDS[2]
# format 3: struct diag_tr (22 of them, then how many were taken and where the next goes): seq, where, id, mode,
# system settings 1 / 11 / 23, parameters 52 / 53 / 54, the word 0x0CDAFDCC (low bytes, signed), sampler state << 4 |
# resampling page state, pick bits, 3 state bytes
TR, NTR = 'BBBBbbbbbbbBB3B', 22
TR_FIELDS = ('seq', 'where', 'id', 'mode', 'sys1', 'sys11', 'sys23', 'p52', 'p53', 'p54', 'bankw', 'sr', 'pick',
             'st0', 'st1', 'st2')
WHERE = {1: 'resampling page: PATTERN SELECT taken', 2: 'pattern page: before Roland', 3: 'pattern page: after Roland',
         4: 'pattern page: swallowed', 5: 'pattern page: PATTERN SELECT back', 6: 'resampling page: before Roland',
         7: 'resampling page: after Roland', 8: 'play page entered (the end)'}
BUTTONS = {22: 'PATTERN SELECT', 30: 'MFX', 32: 'REC', 34: 'CANCEL', 35: 'REMAIN'}


def button(i):
    return f'pad {i}' if 1 <= i <= 12 else f'bank {"ABCDE"[i - 15]}' if 15 <= i <= 19 else \
        f'effect {i - 24}' if 25 <= i <= 29 else BUTTONS.get(i, f'button {i}') if i else '-'
SNAP = 'IB3x384s48s'                                   # format 2: struct diag_snap (tick, why, 12 raw slots, tags)
LISTS = {0: 'free', 1: 'allocating', 3: 'playing', 7: 'stopping', 8: 'waiting for the hardware'}
WHY = {1: 'a slot stayed on the stopping / waiting list for a second', 2: 'a channel played alone for a second'}
# the counters, in feat/diag.h's order (DC_...)
COUNTERS = (('brk', 'a note gave up its turn (drain break)'),
            ('pol_restart', 'POL note restarted at its own pitch'),
            ('rd_short', 'forward card read short or failed (rd hook)'),
            ('rv_short', 'reverse card read short or failed (rvio hook)'),
            ('cache_short', 'POL cache piece read short'),
            ('save_ok', 'settings saves done'),
            ('save_fail', 'settings saves failed'),
            ('load', 'settings loads (after PAD_INFO)'),
            ('bad_vari', 'VARISPD.BIN missing or invalid at a load'),
            ('bad_chroma', 'CHROMA.BIN missing or invalid at a load'),
            ('diag_fail', 'DIAG.BIN writes failed'))
SETTINGS = ('save_ok', 'save_fail', 'load', 'bad_vari', 'bad_chroma')   # format 2: off unless DIAG_SETTINGS=1


def decode(data):
    if len(data) < 40 or data[:4] != b'DIAG':
        raise ValueError('not a DIAG.BIN file')
    e = '>' if struct.unpack_from('>H', data, 4)[0] == 0x0102 else '<'
    if struct.unpack_from(e + 'H', data, 4)[0] != 0x0102:
        raise ValueError('byte order mark not found')
    version, size, ncnt = struct.unpack_from(e + 'HHH', data, 6)
    if version not in FORMATS:
        raise ValueError(f'format {version}: this reader knows formats {", ".join(map(str, FORMATS))}')
    ivf = e + IV[version]
    ivs = struct.calcsize(ivf)
    want = 40 + ivs + 4 * ncnt + RING * ivs + (struct.calcsize(e + SNAP) if version >= 2 else 0) + \
        (NTR * struct.calcsize(e + TR) + 4 if version >= 3 else 0)
    if size != want or len(data) < size:
        raise ValueError(f'size {size} (file {len(data)} B), format {version} with {ncnt} counters is {want} B')
    d = dict(format=version, order='big-endian' if e == '>' else 'little-endian', size=size,
             id=data[12:28].split(b'\0')[0].decode('ascii', 'replace'))
    d['ticks'], d['writes'], d['closed'] = struct.unpack_from(e + 'III', data, 28)
    iv = lambda o: dict(zip(IV_FIELDS[version], struct.unpack_from(ivf, data, o)))
    d['total'] = iv(40)
    o = 40 + ivs
    d['counters'] = list(struct.unpack_from(e + f'{ncnt}I', data, o))
    o += 4 * ncnt
    n = min(d['closed'], RING)
    d['intervals'] = [(k, iv(o + ((k - 1) % RING) * ivs)) for k in range(d['closed'] - n + 1, d['closed'] + 1)]
    o += RING * ivs
    d['snap'] = None
    if version >= 2:
        f = struct.unpack_from(e + SNAP, data, o)
        if f[1]:
            raw = f[2]                                  # Roland's 32-byte slots, as they were
            slots = [dict(pad=struct.unpack_from(e + 'h', raw, 32 * i + 12)[0], chan=raw[32 * i + 14], list=raw[32 * i + 15],
                          state=raw[32 * i + 17], vel=raw[32 * i + 20], ch=raw[32 * i + 22], voice=raw[32 * i + 23],
                          note=struct.unpack_from(e + 'h', raw, 32 * i + 28)[0]) for i in range(12)]
            pv = [tuple(f[3][4 * i:4 * i + 4]) for i in range(12)]
            d['snap'] = dict(tick=f[0], why=f[1], slots=slots, pv=pv)
        o += struct.calcsize(e + SNAP)
    d['trace'], d['ntr'] = None, 0
    if version >= 3:
        trs = struct.calcsize(e + TR)
        d['ntr'], pos = struct.unpack_from(e + 'HH', data, o + NTR * trs)
        n = min(d['ntr'], NTR)                          # the last n, oldest first: they end just before pos
        d['trace'] = [(d['ntr'] - n + i, dict(zip(TR_FIELDS, struct.unpack_from(e + TR, data, o + ((pos - n + i) % NTR) * trs))))
                      for i in range(n)]
    return d


def sx(v):                                      # speed x channels, 16.16 -> 2 decimals
    return f'{v / 65536:.2f}'


def hang(v):                                    # format 2's columns
    return f"  stuck slots {v['hang_n']:2} longest {v['hang_ms']:5} ms  lone {v['lone'] / 10:5.1f} s" if 'lone' in v else ''


def tag(t):                                     # our POL tag of a voice: (pad + 1, pitch, key, -)
    pad, pitch, key, _ = t
    if not pad: return 'no tag'
    k = 'MIDI' if key == 0x80 else 'SUB PAD' if key == 0x81 else f'key pad {key - 1}' if key else 'no key'
    return f'pad {pad - 1}, {pitch - 64:+d} semitones, {k}'


def report(d):
    t = d['total']
    out = [f"DIAG.BIN format {d['format']}, build {d['id']}, {d['size']} B ({d['order']})",
           f"since power-on: {d['ticks']} ticks ({d['ticks'] / 10:.1f} s), written {d['writes']} times, "
           f"{d['closed']} intervals (last {len(d['intervals'])} kept)",
           f"totals: blocks {t['blocks']}, drain passes {t['passes']}, passes with >1 waiting {t['p1']}, >4 {t['p4']}, "
           f">16 {t['p16']}; queue max {t['qmax']}; voices max {t['vmax']}; speed x channels max {sx(t['smax'])}; "
           f"sounding {t['ticks'] / 10:.1f} s" + (f"; slots stuck at once {t['hang_n']}, longest {t['hang_ms']} ms, "
                                                    f"lone channel {t['lone'] / 10:.1f} s" if 'lone' in t else ''),
           'intervals (oldest first):']
    for k, v in d['intervals']:
        out.append(f"  #{k:<4} {v['ticks'] / 10:6.1f} s  blocks {v['blocks']:6}  passes {v['passes']:5}  "
                   f">1 {v['p1']:5}  >4 {v['p4']:5}  >16 {v['p16']:5}  queue max {v['qmax']:3}  voices {v['vmax']:2}  "
                   f"speed x ch {sx(v['smax']):>6}" + hang(v))
    out.append('counters:')
    for i, v in enumerate(d['counters']):
        name, text = COUNTERS[i] if i < len(COUNTERS) else (f'counter{i}', '(not known to this reader)')
        if d['format'] >= 2 and name in SETTINGS and not v:
            v = '- (counted only in builds with DIAG_SETTINGS=1)'
        out.append(f'  {text:<46} {v}')
    if d['format'] >= 2:
        s = d['snap']
        if not s:
            out.append('snapshot: none (nothing hung for a second)')
        else:
            out.append(f"snapshot at tick {s['tick']} ({s['tick'] / 10:.1f} s): {WHY.get(s['why'], s['why'])}")
            for i, x in enumerate(s['slots']):
                out.append(f"  slot {i:2}: {LISTS.get(x['list'], 'list ' + str(x['list'])):<24} state {x['state']}  "
                           f"pad {x['pad']:4}  channel {x['ch']}  voice {x['voice']:2}  vel {x['vel']:3}  note {x['note']:5}  "
                           f"({tag(s['pv'][x['voice'] & 15])})")
            out.append('  our POL tags by voice: ' + '; '.join(f'{v}: {tag(p)}' for v, p in enumerate(s['pv']) if p[0]))
    if d['format'] >= 3:
        if not d['trace']:
            out.append('trace: none (no button pressed while resampling with patterns)')
        else:
            out.append(f"trace: {d['ntr']} button presses while resampling with patterns (last {len(d['trace'])} kept); "
                       'mode = pattern mode word, sys = system settings 1 / 11 / 23, pad / bank / ptn bank = parameters '
                       '52 / 53 / 54, w = word 0x0CDAFDCC (low bytes), smp = sampler (1 armed, 3 recording), page = resampling page state, '
                       'pick = words 0x0CDAF944 / 48 not zero, st = bank switch state bytes')
            for k, t in d['trace']:
                out.append(f"  #{k:<3} {WHERE.get(t['where'], t['where']):<38} {button(t['id']):<15} mode {t['mode']}  "
                           f"sys {t['sys1']:3} {t['sys11']:3} {t['sys23']:3}  pad {t['p52']:4}  bank {t['p53']:2}  "
                           f"ptn bank {t['p54']:2}  w {t['bankw']:3}  smp {t['sr'] >> 4}  page {t['sr'] & 15}  pick {t['pick']}  "
                           f"st {t['st0']:02x} {t['st1']:02x} {t['st2']:02x}")
    return '\n'.join(out) + '\n'


def csv(d):
    v2 = d['format'] >= 2
    rows = ['interval,seconds,blocks,passes,over1,over4,over16,queue_max,voices_max,speed_x_channels_max' +
            (',stuck_slots_max,stuck_ms_max,lone_seconds' if v2 else '')]
    for k, v in d['intervals']:
        rows.append(f"{k},{v['ticks'] / 10:.1f},{v['blocks']},{v['passes']},{v['p1']},{v['p4']},{v['p16']},"
                    f"{v['qmax']},{v['vmax']},{sx(v['smax'])}" + (f",{v['hang_n']},{v['hang_ms']},{v['lone'] / 10:.1f}" if v2 else ''))
    return '\n'.join(rows) + '\n'


if __name__ == '__main__':
    args = [a for a in sys.argv[1:] if not a.startswith('--')]
    if len(args) != 1:
        sys.exit(__doc__)
    try:
        d = decode(open(args[0], 'rb').read())
    except ValueError as err:
        sys.exit(f'{args[0]}: {err}')
    sys.stdout.write(csv(d) if '--csv' in sys.argv else report(d))
