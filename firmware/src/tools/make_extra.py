"""Writes src/firmware/drums/extra_kit.h: the metal and the partials (../firmware/drums/extra.h) of the first bank's
sounds, from pythonic's factory drums.

    <pythonic>/venv/bin/python src/tools/make_extra.py <pythonic>

Needs a pythonic checkout, which is not part of this repository; its output, extra_kit.h, is. The 32 noise bands of a
section become four loops: their power over time, as pythonic's filters give it from a hit, is factored into four mixes
of the bands times four levels over time."""
import json, math, os, sys
import numpy as np
from scipy.signal import sosfilt
ROOT = os.path.abspath(sys.argv[1])
sys.path.insert(0, ROOT)
from pythonic import po32_codec as C, voice as V
from pythonic.app import po32

HERE = os.path.dirname(os.path.abspath(__file__))
OUT = os.path.join(HERE, '..', 'firmware', 'drums', 'extra_kit.h')
SR = 44100.0
AT = np.array([0, 1, 2, 3, 4, 6, 8, 11, 16, 23, 33, 47, 68, 98, 141, 203, 292, 420, 605, 871, 1255, 1807, 2602, 3747, 5396, 7770, 11189, 16112])
LOOPS, UNIT = 4, 5000.0
END = 10 ** (-70 / 20)          # a partial this far under the loudest is over

# (sound of the bank, side): the drum. The bank's own 21 numbers are its classic version, for a transfer.
SOUNDS = {(3, 0): '808 Shaker 02', (3, 1): '808 Shaker 05', (7, 0): '606 Closed Hat 01', (7, 1): '606 Open Hat 01',
          (8, 0): '808 Clave 01', (8, 1): '808 Cowbell 01', (11, 0): '707 Tambourine 01', (11, 1): '707 Crash 01',
          (15, 0): '808 Ride 03', (15, 1): '808 Cymbal 02'}

def drums():
    out = {}
    def walk(o):
        if isinstance(o, dict):
            if 'osc_frequency' in o and 'name' in o: out.setdefault(o['name'], o)
            else:
                for v in o.values(): walk(v)
        elif isinstance(o, list):
            for v in o: walk(v)
    walk(json.load(open(os.path.join(ROOT, 'pythonic', 'factory', 'drum_patches.json'))))
    return out

_rise = {}
def rise(slope):
    """Each band's noise power after a hit, its filters starting empty: 32 x len(AT), and at last."""
    if slope not in _rise:
        n = 1 << 16
        x = np.zeros(n); x[0] = 1.0
        c = V.partial_band_filters(SR, 1.0, slope).reshape(32, -1, 5)
        P, E = np.zeros((32, len(AT))), np.zeros(32)
        for b in range(32):
            if not c[b].any(): continue
            h = sosfilt(np.insert(c[b], 3, 1.0, axis=1), x)
            s = np.concatenate([[0.0], np.cumsum(h * h)])
            P[b], E[b] = s[np.minimum(4 * AT + 1, n)], s[-1]
        _rise[slope] = P, E
    return _rise[slope]

def factor(P, m, rounds=1500):
    """P (bands x times) as H @ E, both positive, by the error in dB of what is less than 50 dB under the whole."""
    top = P.sum(0).max()
    W = 1.0 / (P + 1e-5 * top) ** 2
    best = None
    for seed in range(6):
        r = np.random.default_rng(seed)
        cut = np.quantile(np.arange(P.shape[1]), np.linspace(0, 1, m + 2)[1:-1])
        E = np.exp(-((np.arange(P.shape[1])[None] - cut[:, None]) / (3 + 3 * r.random())) ** 2) + 0.02 * r.random((m, P.shape[1])) + 1e-3
        H = P[:, np.clip(cut.astype(int), 0, None)] + 1e-6 * top
        for _ in range(rounds):
            H *= ((W * P) @ E.T) / np.maximum((W * (H @ E)) @ E.T, 1e-300)
            E *= (H.T @ (W * P)) / np.maximum(H.T @ (W * (H @ E)), 1e-300)
        F, vis = H @ E, P > 1e-5 * top
        e = np.abs(10 * np.log10((F + 1e-7 * top) / (P + 1e-7 * top)))[vis]
        s = float(np.sqrt((e ** 2).mean()))
        if best is None or s < best[0]: best = s, H, E, float(np.quantile(e, .98))
    return best

half = lambda x: int(np.clip(round(-2 * x), 0, 254))
def section(o):
    P = V.parse_partials(o.get('partials') or '')
    B = V.parse_bands(o.get('partial_bands') or '')
    tune, scale = 2 ** (o.get('partials_tune', 0) / 12), min(max(o.get('partials_decay', 1.0), .05), 8.0)
    cut = (o.get('partials_cut_ms') or 0) / 1000 * SR
    slope = float(V.band_order(o.get('partials_slope', 24)) * 6)
    d = dict(slope=slope, cut=cut / 4, fade=max(o.get('partials_fade_ms', 5.0), 1) / 1000 * SR / 4, rise=(o.get('partials_rise_ms') or 0) / 1000 * SR / 4,
             vel=o.get('partials_vel', 0.0), gain=10 ** (o.get('partials_level_db', 0.0) / 20), partials=[], loops=0, lg=12, ngain=0.0)
    rows = []
    peak = max(P[:, 1].max(initial=0), B[:, 0].max(initial=0), B[:, 2].max(initial=0))
    for f, a, tau, ph in P:
        f, tau = f * tune, max(tau * scale, 1e-4) * SR
        life = math.log(max(a / (END * peak), 1.0)) * tau
        if not 0 < f < .45 * SR or life <= 0: continue
        rows.append((life, round(math.log2(max(f, 20) / 20) * 6000), round(math.log2(tau / 4) * 3000), round(20 * math.log10(a) * 256),
                     round(ph / (2 * math.pi) * 65536) + 32768 & 65535))
    rows.sort(reverse=True)
    d['partials'] = [(f, t, a, ph - 32768, min(65535, math.ceil(l / 64))) for l, f, t, a, ph in rows[:96]]
    d['error'] = (0, 0)
    if len(B):
        Pr, var = rise(slope)
        t = 4 * AT / SR
        g = B[:, 0:1] * np.exp(-t / np.maximum(B[:, 1:2] * scale, 1e-4)) + B[:, 2:3] * np.exp(-t / np.maximum(B[:, 3:4] * scale, 1e-4))
        T = np.zeros((32, len(AT))); T[:len(B)] = g ** 2 * Pr[:len(B)]
        n = len(AT) if not cut else min(len(AT), int(np.searchsorted(AT, (cut / 4 + d['fade']))) + 2)
        s, H, E, q = factor(T[:, 1:n], LOOPS)
        d['error'] = s, q
        H = np.where(var[:, None] > 0, H, 0.0)
        p = H.sum(0); amp = np.sqrt(E * p[:, None])  # a loop is at 1 rms: its level is all in amp
        w = np.sqrt(H / np.where(var > 0, var, 1.0)[:, None]); w /= w.max(0)
        d['ngain'], d['loops'] = amp.max() / UNIT, LOOPS
        lv = 20 * np.log10(np.maximum(amp / amp.max(), 1e-6))
        lv = np.concatenate([lv[:, :1] - 6, lv, np.repeat(lv[:, -1:], len(AT) - 1 - lv.shape[1], 1)], 1)     # at the hit: 6 dB under the first block's end
        d['env'] = [[half(x) for x in r] for r in lv]
        d['mix'] = [[half(20 * math.log10(w[b, k])) if w[b, k] > 1e-5 else 255 for b in range(32)] for k in range(LOOPS)]
        d['lg'] = 11 if cut and cut + 4 * d['fade'] < 2048 else 12 if cut and cut < 0.35 * SR else 13
    return d

def metal(o):
    r = 2 ** (o['metal_tune'] / 12)
    T = lambda ms: max(min(max(ms, 10.), 10000.) / 1000 * SR, 1)
    q = lambda v: min(max(v, .1), 50.)
    c = lambda v: min(max(v, 0.), 1.)
    return [[o[f'metal_freq{i}'] * r for i in range(1, 7)], o['metal_band1_freq'], T(o['metal_band1_decay_ms']), c(o['metal_band1_level']), q(o['metal_band1_q']),
            o['metal_band2_freq'], T(o['metal_band2_decay_ms']), c(o['metal_band2_level']), q(o['metal_band2_q']), c(o['metal_curve']), c(o['metal_drive']),
            o['metal_hp_freq'], o['metal_vel'], c(o.get('metal_split') or 0.)]

F = lambda x: f'{float(x):.8g}' + ('' if any(ch in f'{float(x):.8g}' for ch in '.en') else '.0') + 'f'
row = lambda v: ', '.join(map(str, v))
def numbers(o): return row(min(65535, max(0, round(po32.sound_to_normalized(o)[k] * 65536))) for k in C.PARAM_NAMES)
def text(sounds, every):
    """The C of these sounds: {(sound, side): drum}."""
    t, table = '', {}
    for key, o in sounds.items():
        n = f'{key[0]}{"ab"[key[1]]}'
        if o.get('partials') or o.get('partial_bands'):
            d = section(o)
            if every: print(f"{o['name']:22s} {len(d['partials']):3d} partials, bands as {d['loops']} loops of {1 << d['lg']}: {d['error'][0]:.2f} dB rms, 98 % within {d['error'][1]:.1f}")
            if d['partials']:
                t += f"static const struct ps_partial ps_p{n}[] = {{    /* {o['name']} */\n"
                P = d['partials']
                for i in range(0, len(P), 4): t += '    ' + ' '.join('{ %d, %d, %d, %d, %d },' % p for p in P[i:i + 4]) + '\n'
                t += '};\n'
            t += (f"static const struct ps_sound ps_{n} = {{ {'ps_p' + n if d['partials'] else 0}, {len(d['partials'])}, {d['loops']}, {d['lg']}, {int(d['slope'] < 36)}, {F(d['gain'])}, {F(d['ngain'])}, {F(d['vel'])},\n"
                  f"    {F(d['rise'])}, {F(d['cut'])}, {F(d['fade'])}")
            if d['loops']:
                t += ',\n    { ' + ',\n      '.join('{ ' + row(r) + ' }' for r in d['env']) + ' },\n    { ' + ',\n      '.join('{ ' + row(r) + ' }' for r in d['mix']) + ' }'
            t += ' };\n'
            table[key] = f'{{ 0, &ps_{n}, {{ {numbers(o)} }} }}'
        elif (o.get('metal_band1_level') or 0) > 0 or (o.get('metal_band2_level') or 0) > 0:
            m = metal(o)
            if every: print(f"{o['name']:22s} metal")
            t += f"static const struct mt_sound mt_{n} = {{ {{ {', '.join(map(F, m[0]))} }}, {', '.join(map(F, m[1:]))} }};    /* {o['name']} */\n"
            table[key] = f'{{ &mt_{n}, 0, {{ {numbers(o)} }} }}'
        else: raise SystemExit(f"{o['name']} is a classic sound")
    return t, table

if __name__ == '__main__':
    L = drums()
    t, table = text({k: L[n] for k, n in SOUNDS.items()}, True)
    with open(sys.argv[2] if len(sys.argv) > 2 else OUT, 'w') as f:
        f.write('/* 404Next drums: the first bank\'s metal and partials. Made by src/tools/make_extra.py: change them there. */\n'
                '#ifndef DRUM_EXTRA_KIT_H\n#define DRUM_EXTRA_KIT_H\n#include "extra.h"\n\n' + t +
                '\nstatic const struct dx_sound dx_kit[16][2] = {\n' +
                ''.join(f'    [{k[0] - 1}][{k[1]}] = {v},\n' for k, v in table.items()) + '};\n\n#endif\n')
    print('sounds of the bank:', ', '.join(f'{k[0]}{"AB"[k[1]]}' for k in table))
