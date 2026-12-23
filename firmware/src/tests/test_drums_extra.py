"""Compares the drums' metal and partials (src/firmware/drums/extra.h) with pythonic's, over all its factory drums.

    <pythonic>/venv/bin/python test_drums_extra.py <pythonic> [every nth drum] [-v]

Metal and partials: sample by sample, and two metals halfway in between as pythonic's morph has them; longer decays, as
the effects ask for, against pythonic's own. The bands of noise: their power in each band and stretch of time, over 24 hits.
Then the first bank's own, through the sequencer's engine, against pythonic's whole voice: power again.
Needs a pythonic checkout, which is not part of this repository: run by hand, not by run_tests.sh."""
import ctypes, math, os, subprocess, sys, tempfile
import numpy as np
from concurrent.futures import ProcessPoolExecutor
os.environ.setdefault('NUMBA_DISABLE_JIT', '0')
HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, '..', 'tools'))
import make_extra as M
from pythonic import voice as V, voice_kernel as K
from pythonic.morph_manager import MorphManager

NAMES = {f.name for f in __import__('dataclasses').fields(V.VoiceParams)}
def params(o, **kw):
    p = {k: v for k, v in o.items() if k in NAMES and (k.startswith('partial') or k.startswith('metal'))}
    return V.VoiceParams(**{**p, 'level_db': 0.0, 'mono': True, **kw})
LONG = 10 ** .75                    # what effect 3 does to the decays
def longer(o):
    return {**o, 'partials_decay': (o.get('partials_decay') or 1.0) * LONG, 'partials_cut_ms': (o.get('partials_cut_ms') or 0.0) * LONG,
            'partials_fade_ms': (o.get('partials_fade_ms') or 5.0) * LONG}
SCALE = 0.375                       # pythonic's output for a section at level 0

def pythonic_section(o, nb, what, seed=0):
    p = params(o, **({} if what & 1 else {'partials': ''}), **({} if what & 2 else {'partial_bands': ''}))
    v = V.DrumVoice(44100, seed=seed); v.set_params(p); v.trigger(127.0)
    return v.process(nb * 4)[:, 0] / SCALE

EDGES = V.partial_band_edges()
def spectrum_power(x, spans, bands):
    """Power of hits x (hits x samples) in each group of bands and span of time."""
    out = []
    for a, b in spans:
        n = b - a
        F = np.abs(np.fft.rfft(x[:, a:b] * 1.0, 4 * n)) ** 2
        f = np.fft.rfftfreq(4 * n, 1 / 44100)
        out.append([F[:, (f >= lo) & (f < hi)].sum(1).mean() for lo, hi in bands])
    return np.array(out)

def one(job):
    i, name, o, so, j, other = job
    lib = ctypes.CDLL(so)
    ptr = lambda a: a.ctypes.data_as(ctypes.c_void_p)
    call = lambda k, what, seed, long=1: (lambda out: (lib.section_render(i, ctypes.c_float(127), ctypes.c_float(1), ctypes.c_float(long), what, k, ctypes.c_uint(seed), ptr(out)), out)[1])(np.zeros(k * 4, np.float32))
    db = lambda e, r: 10 * math.log10(max(e, 1e-24) / max(r, 1e-18))
    if o.get('partials') or o.get('partial_bands'):
        nb = 4096 if (o.get('partials_cut_ms') or 9e9) < 300 else 8192
        res = {}
        if o.get('partials'):
            # the table's own rounding (0.1 cent, 0.02 %) given to pythonic too: phases drift apart over a second
            d = M.section({**o, 'partial_bands': ''})
            q = [(20 * 2 ** (f / 6000), a / 256, 4000 / 44100 * 2 ** (t / 3000), ph * 2 * math.pi / 65536) for f, t, a, ph, _ in d['partials']]
            r = {**o, 'partials': ', '.join(' '.join(map(repr, x)) for x in q), 'partials_tune': 0.0, 'partials_decay': 1.0}
            ref, out = pythonic_section(r, nb, 1), call(nb, 1, 5)
            res['partials'] = db(((out - ref) ** 2).mean(), (ref ** 2).mean())
            # an octave down: the same partials at half their pitch from the first 128 samples on, by their power
            low = np.zeros(nb * 4, np.float32); lib.section_render(i, ctypes.c_float(127), ctypes.c_float(.5), ctypes.c_float(1), 1, nb, ctypes.c_uint(5), ptr(low))
            half = pythonic_section({**r, 'partials_tune': -12.0}, nb, 1)
            res['tuned'] = 10 * math.log10((low[128:] ** 2).sum() / max((half[128:] ** 2).sum(), 1e-18))
            # effect 3: 5.6 times as long
            out, ref = call(nb, 1, 5, LONG), pythonic_section(longer(r), nb, 1)
            res['long'] = 10 * math.log10((out[128:] ** 2).sum() / max((ref[128:] ** 2).sum(), 1e-18))
        if o.get('partial_bands'):
          for long in (LONG, 1):
            hits = 24
            ref = np.stack([pythonic_section(longer(o) if long > 1 else o, nb, 2, 100 + h) for h in range(hits)])
            out = np.stack([call(nb, 2, (h << 16) + 12345 + h * 7919, long) for h in range(hits)])
            spans = [(0, 128), (128, 512), (512, 1536), (1536, 4096), (4096, 12288)]
            bands = [(EDGES[k], EDGES[k + 4]) for k in range(8, 32, 4)]      # from 385 Hz, two thirds of an octave each
            A, B = spectrum_power(ref, spans, bands), spectrum_power(out, spans, bands)
            dens = np.array([b - a for a, b in spans])[:, None]
            vis = A / dens > 1e-4 * (A / dens).max()                      # what is within 40 dB of the loudest
            e = 10 * np.log10(np.maximum(B, 1e-30) / np.maximum(A, 1e-30))[vis]
            if long > 1: res['longnoise'] = float(np.sqrt((e ** 2).mean())); continue
            res['noise'] = float(np.sqrt((e ** 2).mean())); res['worst'] = float(np.abs(e).max())
            res['total'] = float(10 * np.log10(B.sum() / A.sum()))
        return name, res
    nb, res = 8192, {}
    for what, m in (('metal', 0.0), ('morph', (.25, .5, .75)[i % 3])):
        p = params(object.__new__(MorphManager)._interpolate_params({'metal_split': 0.0, **o}, {'metal_split': 0.0, **other}, m) if m else o, osc_mix=0.0, noise_vel=0.0)
        v = V.DrumVoice(44100, seed=3); v.set_params(p); v.trigger(127.0); v._apply_pending()
        # the metal by itself, from the kernel
        ph = np.array(v._fs[K.S_M_PH:K.S_M_PH + 6], float); ref = np.zeros(nb * 4)
        for k in range(nb * 4): ref[k] = K._metal_sample(v._p, v._fs, v._is)
        out = np.zeros(nb * 4, np.float32); lib.metal_render(i, j, ctypes.c_float(m), ctypes.c_float(127), ptr(ph), nb, ptr(out))
        res[what] = db(((out - ref) ** 2).mean(), (ref ** 2).mean())
    return name, res

def whole(o):
    """pythonic's settings for a factory drum."""
    return params(o, wave=o['osc_waveform'], osc_freq=o['osc_frequency'], osc_attack_ms=o['osc_attack'], osc_decay_ms=o['osc_decay'],
        mod_mode=o['pitch_mod_mode'], mod_rate=o['pitch_mod_rate'], mod_amount=o['pitch_mod_amount'], noise_filter=o['noise_filter_mode'],
        noise_freq=o['noise_filter_freq'], noise_q=o['noise_filter_q'], noise_env=o['noise_envelope_mode'], noise_attack_ms=o['noise_attack'],
        noise_decay_ms=o['noise_decay'], osc_mix=o['osc_noise_mix'], distortion=o['distortion'], eq_freq=o['eq_frequency'],
        eq_gain_db=o['eq_gain_db'], level_db=o['level_db'])

def bank(job):
    (s, side), name, o, exe = job
    hits, n = 16, 44032
    raw = subprocess.run([exe, 'hit', str(2 * (s - 1) + side), str(hits)], check=True, capture_output=True).stdout
    out = np.frombuffer(raw, '<i2').reshape(hits, -1)[:, :n] / 8000.0
    ref = []
    v = V.DrumVoice(44100, seed=1); v.set_params(whole(o))
    for h in range(hits):                           # each from silence, on the same voice: its metal's filters keep their state
        v.trigger(127.0); ref.append(v.process(n)[:, 0])
        while v.is_active: v.process(4096)
    spans = [(0, 256), (256, 1024), (1024, 4096), (4096, 16384), (16384, n)]
    bands = list(zip(np.geomspace(100, 20000, 9), np.geomspace(100, 20000, 9)[1:]))
    A, B = spectrum_power(np.stack(ref), spans, bands), spectrum_power(out, spans, bands)
    vis = A / np.array([b - a for a, b in spans])[:, None]; vis = vis > 1e-4 * vis.max()
    e = 10 * np.log10(np.maximum(B, 1e-12) / np.maximum(A, 1e-12))[vis]
    return f'{s:2d}{"AB"[side]} {name:20s} {10 * math.log10(B.sum() / A.sum()):5.1f} dB in all, {np.sqrt((e ** 2).mean()):4.1f} rms, {e[np.abs(e).argmax()]:5.1f} at most'

if __name__ == '__main__':
    L = {n: o for n, o in M.drums().items() if o.get('partials') or o.get('partial_bands') or (o.get('metal_band1_level') or 0) > 0 or (o.get('metal_band2_level') or 0) > 0}
    nums = [int(a) for a in sys.argv[2:] if a.isdigit()]
    pick = sorted(L)[::nums[0] if nums else 1]
    d = tempfile.mkdtemp()
    t, table = '', []
    with ProcessPoolExecutor(6) as ex: parts = list(ex.map(M.text, [{(k, 0): L[n]} for k, n in enumerate(pick)], [False] * len(pick)))
    for tt, tb in parts: t += tt; table += tb.items()
    open(os.path.join(d, 'extra_test.h'), 'w').write('#include "extra.h"\n' + t + f'static const struct dx_sound dx_kit[{len(pick)}][2] = {{\n' + ''.join(f'[{k[0]}][0] = {v},\n' for k, v in table) + '};\n')
    M_ = [n for n in pick if not (L[n].get('partials') or L[n].get('partial_bands'))]        # each metal and the next
    mate = {n: (0, None) for n in pick} | {n: (pick.index(q), L[q]) for n, q in zip(M_, M_[1:] + M_[:1])}
    so = os.path.join(d, 'extra.so')
    subprocess.run(['gcc', '-O2', '-ffast-math', '-fPIC', '-shared', '-Wall', '-Wextra', '-I', d, '-I', os.path.join(HERE, '..', 'firmware', 'drums'), '-o', so, os.path.join(HERE, 'extra_lib.c')], check=True)
    with ProcessPoolExecutor(6) as ex: R = list(ex.map(one, [(k, n, L[n], so, *mate[n]) for k, n in enumerate(pick)]))
    if '-v' in sys.argv:
        for n, r in R: print(f'{n:24s}', '  '.join(f'{k} {v:6.1f}' for k, v in r.items()))
    for k, unit in (('metal', 'dB, the error against the sound'), ('morph', 'dB, the same between two metals'), ('partials', 'dB, the error against the sound'), ('tuned', "dB from the power of pythonic's, an octave down"), ('long', "dB from the power of pythonic's, 5.6 times as long"), ('longnoise', 'dB rms from the bands\' power, 5.6 times as long'), ('noise', 'dB rms from the bands\' power'), ('worst', 'dB, the furthest band and stretch'), ('total', 'dB, all of it')):
        x = np.array([r[k] for _, r in R if k in r])
        if len(x): print(f'{k:9s} {len(x):3d} sounds: median {np.median(x):6.1f}, from {x.min():6.1f} to {x.max():6.1f} {unit}')
    exe = os.path.join(d, 'render')
    subprocess.run(['gcc', '-O2', '-w', '-I', os.path.join(HERE, '..', 'firmware'), '-o', exe, os.path.join(HERE, 'drums_render.c'), '-lm'], check=True)
    A = M.drums()
    with ProcessPoolExecutor(6) as ex:
        for line in ex.map(bank, [(k, n, A[n], exe) for k, n in M.SOUNDS.items()]): print(line)
