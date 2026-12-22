"""Writes src/firmware/drums/kit.h, the drums' first bank: 16 sounds, each with two sides for the morph knob, and
patterns. The sounds are drums of pythonic's factory kits, by the names below, and a few made here; pythonic turns them
into the 21 numbers the transfer carries.

    <pythonic>/venv/bin/python src/tools/make_kit.py <pythonic>

Needs a pythonic checkout, which is not part of this repository; its output, kit.h, is."""
import glob, json, os, sys
ROOT = os.path.abspath(sys.argv[1])
sys.path.insert(0, ROOT)
from pythonic import po32_codec as C
from pythonic.app import po32

OUT = os.path.join(os.path.dirname(os.path.abspath(__file__)), '..', 'firmware', 'drums', 'kit.h')

drums = {}
def walk(o):
    if isinstance(o, dict):
        if 'osc_frequency' in o and 'name' in o: drums.setdefault(o['name'], o)
        for v in o.values(): walk(v)
    elif isinstance(o, list):
        for v in o: walk(v)
for p in sorted(glob.glob(os.path.join(ROOT, 'pythonic', 'factory', '**', '*.json'), recursive=True)): walk(json.load(open(p)))

# sections of pythonic's voice that the transfer doesn't carry: a drum that needs them would not sound as it does there
EXTRA = ('metal_band1_level', 'metal_band2_level', 'osc2_balance', 'tail_level', 'click_level', 'partials')
def plain(d):
    held = d['pitch_mod_hold'] > 8 and d['pitch_mod_mode'] == 0 and d['osc_noise_mix'] > .3 and abs(d['pitch_mod_amount']) > 1
    return not any(d.get(k) for k in EXTRA) and not held

def drum(*kinds):
    """The first drum of the first kind that our voice plays whole."""
    for k in kinds:
        for n in sorted(drums):
            if n.rsplit(' ', 1)[0] == k and plain(drums[n]): print(f'{k}: {n}'); return drums[n]
    raise SystemExit(f'no plain {kinds}')

def make(wave=0, freq=440, atk=0, dcy=300, mod=0, rate=100, amt=0, filt=0, ffreq=1000, q=.7, env=0, natk=0, ndcy=100, mix=1.0,
         dist=0, eqf=1000, eqg=0, level=-3, vel=.25):
    return dict(osc_waveform=wave, osc_frequency=freq, osc_attack=atk, osc_decay=dcy, pitch_mod_mode=mod, pitch_mod_rate=rate,
                pitch_mod_amount=amt, noise_filter_mode=filt, noise_filter_freq=ffreq, noise_filter_q=q, noise_envelope_mode=env,
                noise_attack=natk, noise_decay=ndcy, osc_noise_mix=mix, distortion=dist, eq_frequency=eqf, eq_gain_db=eqg,
                level_db=level, osc_vel_sensitivity=vel, noise_vel_sensitivity=vel, mod_vel_sensitivity=0.0)

SOUNDS = [
    ('kick 1', drum('808 Kick'), drum('909 Kick')),
    ('snare 1', drum('808 Snare'), drum('909 Snare')),
    ('shaker', drum('808 Shaker'), drum('LM2 Shaker')),
    ('wobble, zap', make(1, 220, 5, 900, 1, 6, 12, dist=.2, level=-9), make(2, 300, 0, 500, 0, 120, 40, dist=.1, level=-9)),
    ('kick 2', drum('LM2 Kick'), drum('606 Kick')),
    ('snare 2', drum('LM2 Snare'), drum('606 Snare')),
    ('closed hat, open hat', drum('808 Closed Hat'), drum('808 Open Hat', '606 Open Hat', '909 Open Hat')),
    ('clave, cowbell', make(0, 2500, 0, 45, 0, 300, 0, mix=1.0, eqf=2500, eqg=4, level=-6), make(2, 545, 0, 260, 1, 1100, 3, 1, 800, 2, 0, 0, 60, .9, .3, 850, 12, -9)),
    ('low tom', drum('808 Low Tom', '606 Low Tom', 'LM2 Low Tom'), drum('909 Low Tom', '606 Low Tom', 'LM2 Low Tom')),
    ('rim', drum('808 Rim', '707 Rim', 'LM2 Rim'), drum('909 Rim', '707 Rim', 'DMX Rim', 'TR-8 Rim', 'LM2 Rim')),
    ('tambourine, crash', drum('707 Tambourine', 'DMX Tambourine', 'LM2 Tambourine'), drum('909 Crash', '606 Crash', '707 Crash', 'DMX Crash')),
    ('clap', drum('909 Clap'), drum('808 Clap', '707 Clap', 'DMX Clap', 'LM2 Clap')),
    ('bass', make(2, 65.4, 1, 260, 0, 60, 5, dist=.15, eqf=200, eqg=6, level=-6), make(2, 65.4, 1, 700, 0, 200, 0, dist=.7, eqf=900, eqg=9, level=-10)),
    ('metal snare', make(0, 330, 0, 180, 1, 620, 24, 2, 3000, .8, 0, 0, 160, .55, .2, level=-6),
                    make(0, 180, 0, 320, 1, 1340, 36, 1, 5200, .8, 1, 0, 300, .45, .3, level=-7)),
    ('ride, cymbal', drum('909 Ride', '808 Ride', '707 Ride'), drum('808 Cymbal', '606 Cymbal', '808 Crash', '707 Crash', 'DMX Crash', '606 Crash')),
    ('high tom', drum('808 High Tom', '606 High Tom', 'LM2 High Tom'), drum('909 High Tom', '606 High Tom', 'LM2 High Tom')),
]

# A pattern: the hits of each sound it plays (. none, x a hit, X accented, 2-8 that many times in the step), then its
# effects as (first step, last step, effect). Sounds n, n + 4, n + 8 and n + 12 share a lane: one of them a step.
PATTERNS = [
    ({1: 'X.....x.X.......', 2: '....X.......X...', 7: 'x.x.x.x.x.x.x.xx', 8: '...x..x....x....'}, []),
    ({1: 'X..x..x.X.x.....', 2: '....X..x.x..X...', 7: 'xxx.xxx.xxx.xx2x', 12: '............X...', 13: '.......x...x..x.'}, []),
    ({5: 'X...X...X...X...', 6: '................', 12: '....X.......X...', 7: '..X...X...X...X.', 3: 'xx.xxx.xxx.xxx.x'}, []),
    ({5: 'X...X...X...X..x', 12: '....X.......X..2', 7: '..X...X...X...X.', 3: 'xx.xxx.xxx.xxx.x', 13: '..x..x....x..x..'}, [(12, 15, 12)]),
    ({1: 'X.x....x..X.....', 6: '....X..2....X..x', 7: 'x3x.x.x3x.x.x32x', 10: '..x...x..x......'}, []),
    ({1: 'X..X..X.........', 9: '..........x.x...', 2: '....X.......X...', 16: '...x..x.......xx', 15: 'x.x.x.x.x.x.x.x.'}, []),
    ({1: 'X.......X.X.....', 14: '....X.......X..4', 7: 'x.xxx.xxx.xxx.xx', 13: '...x..x......x..'}, []),
    ({1: 'X...x...X...x...', 2: '....x.x.x2x2x4x8', 7: 'x.x.x.x.x.x.x.x.'}, [(8, 15, 8)]),
]

def side(d): return [min(65535, max(0, round(po32.sound_to_normalized(d)[k] * 65536))) for k in C.PARAM_NAMES]

def pattern(hits, fx):
    trig = [[0] * 16 for _ in range(4)]
    acc = 0
    for snd, line in hits.items():
        assert len(line) == 16, line
        for s, ch in enumerate(line):
            if ch == '.': continue
            assert not trig[(snd - 1) & 3][s], (snd, s)
            trig[(snd - 1) & 3][s] = ((snd - 1) >> 2) << 4 | (0x80 if ch == 'X' else 0) | (1 if ch in 'xX' else int(ch))
            if ch == 'X': acc |= 1 << s
    e = [0] * 16
    for a, b, n in fx:
        for s in range(a, b + 1): e[s] = a << 4 | (n & 15)
    return trig, e, acc

# .extra: the sounds that play as make_extra.py's, with metal or partials (3, 7, 8, 11, 15). The numbers here are what is
# sent in a transfer, and what plays without them.
row = lambda v: ', '.join(map(str, v))
with open(OUT, 'w') as f:
    f.write('/* 404Next drums: the first bank. Made by src/tools/make_kit.py: change it there. */\n'
            '#ifndef DRUM_KIT_H\n#define DRUM_KIT_H\n#include "seq.h"\n\n'
            '#define KP { 128, 1 }\n#define KL { KP, KP, KP, KP, KP, KP, KP, KP, KP, KP, KP, KP, KP, KP, KP, KP }\n'
            'static const struct dr_bank dr_kit = {\n    .magic = DR_MAGIC,\n    .sound = {\n')
    for name, a, b in SOUNDS:
        f.write(f'        {{ {{ {{ {row(side(a))} }},     /* {name} */\n            {{ {row(side(b))} }} }} }},\n')
    f.write('    },\n    .pat = {\n')
    for i in range(16):
        t, e, acc = pattern(*PATTERNS[i]) if i < len(PATTERNS) else ([[0] * 16] * 4, [0] * 16, 0)
        if not any(map(any, t)):
            f.write('        { .lane = { { { 0 }, KL }, { { 0 }, KL }, { { 0 }, KL }, { { 0 }, KL } } },\n')
            continue
        f.write('        { .lane = {\n')
        for l in t: f.write(f'            {{ {{ {row(l)} }}, KL }},\n')
        f.write(f'          }}, .fx = {{ {row(e)} }}, .accent = {{ {acc & 255}, {acc >> 8} }} }},\n')
    f.write('    },\n    .knob = { ' + ', '.join(['{ 128, 0 }'] * 16) + ' },\n    .bpm = 120, .level = 100, .extra = { 0x44, 0xC4 },\n};\n\n#endif\n')
print(f'wrote {os.path.normpath(OUT)}')
