"""Compares the drum voice (src/firmware/drums/voice.h) with pythonic's, the reference it is ported from.

    NUMBA_DISABLE_JIT=1 <pythonic>/venv/bin/python test_drums_voice.py <pythonic> [sounds]

Both get the same noise (voice.h's generator stands in for numpy's), so noise sounds compare sample by sample too.
Needs a pythonic checkout, which is not part of this repository: run by hand, not by run_tests.sh."""
import ctypes, glob, math, os, subprocess, sys, tempfile
import numpy as np
os.environ.setdefault('NUMBA_DISABLE_JIT', '1')
HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.abspath(sys.argv[1])
sys.path.insert(0, ROOT)
from concurrent.futures import ProcessPoolExecutor
from pythonic import voice as V, voice_kernel as K, po32_codec as C

class Rng:
    """voice.h's dm_noise."""
    def __init__(s, seed): s.s = seed
    def uniform(s, a, b):
        s.s = (s.s * 1664525 + 1013904223) & 0xFFFFFFFF
        return (s.s - (1 << 32) if s.s >> 31 else s.s) / 2147483648.0

def reference(norm, vel, at, nb, seed):
    n = dict(zip(C.PARAM_NAMES, [float(x) for x in norm]))
    p = C.normalized_to_synth_params(n)
    vp = V.VoiceParams(wave=p['osc_waveform'], osc_freq=p['osc_frequency'], osc_attack_ms=p['osc_attack'],
        osc_decay_ms=p['osc_decay'], mod_mode=p['pitch_mod_mode'], mod_rate=p['pitch_mod_rate'],
        mod_amount=p['pitch_mod_amount'], noise_filter=p['noise_filter_mode'], noise_freq=p['noise_filter_freq'],
        noise_q=p['noise_filter_q'], noise_env=p['noise_envelope_mode'], noise_attack_ms=p['noise_attack'],
        noise_decay_ms=p['noise_decay'], osc_mix=p['osc_noise_mix'], distortion=p['distortion'],
        eq_freq=p['eq_frequency'], eq_gain_db=p['eq_gain_db'], level_db=p['level_db'], osc_vel=2 * n['OscVel'],
        noise_vel=2 * n['NVel'], mod_vel=2 * n['ModVel'], mono=True)
    V.DrumVoice._kernel_ready = True
    v = V.DrumVoice(44100)
    v._rng = v._mod_rng = Rng(seed)
    v.set_params(vp)
    out = []                            # a block at a time: a longer call draws noise after the noise has ended
    for b in range(nb):
        if b in at: v.trigger(float(vel[at.index(b)]))
        out.append(v.process(4)[:, 0])
    return np.concatenate(out)

def one(job):
    name, norm, vel, at, nb, so = job
    lib = ctypes.CDLL(so)
    f = np.asarray(norm, np.float32); out = np.zeros(nb * 4, np.float32)
    ve = np.asarray(vel, np.float32); a = np.asarray(at, np.int32)
    P = lambda x: x.ctypes.data_as(ctypes.c_void_p)
    lib.drum_render(P(f), P(ve), P(a), len(at), nb, ctypes.c_uint(12345), P(out))
    ref = reference(norm, vel, at, nb, 12345)
    err = np.sqrt(np.mean((out - ref) ** 2)); rms = np.sqrt(np.mean(ref ** 2))
    return name, rms, 20 * math.log10(max(err, 1e-12) / max(rms, 1e-9)), float(np.abs(out).max())

def sounds():
    """Real sounds first (the transfer recordings pythonic comes with), then random ones over the whole space."""
    out = []
    for w in sorted(glob.glob(os.path.join(ROOT, 'audio_transfer', '*.wav'))):
        p = C.decode_wav_file(w)
        for side, d in (('L', p.left_patches), ('R', p.right_patches)):
            for i, x in sorted(d.items()):
                out.append((f'{os.path.basename(w)[:18]} {side}{i + 1}', [x.normalized[k] for k in C.PARAM_NAMES]))
    r = np.random.default_rng(1)
    for i in range(60):
        n = r.random(21)
        n[[0, 4, 7, 10]] = r.integers(0, 3, 4) / 2
        n[[2, 11]] *= r.random() < .5
        out.append((f'random {i}', list(n)))
    return out

if __name__ == '__main__':
    d = tempfile.mkdtemp()
    so = os.path.join(d, 'drums.so')
    subprocess.run(['gcc', '-O2', '-ffast-math', '-fPIC', '-shared', '-Wall', '-Wextra', '-o', so, os.path.join(HERE, 'drums_lib.c')], check=True)
    every = sounds()
    limit = int(sys.argv[2]) if len(sys.argv) > 2 else 90
    pick = every if len(every) <= limit else every[::max(1, len(every) // limit)][:limit]
    jobs = [(n, x, (64, 127), (8, 900), 1500, so) for n, x in pick]
    bad = 0
    with ProcessPoolExecutor(max_workers=6) as ex:
        for name, rms, db, pk in sorted(ex.map(one, jobs), key=lambda t: t[2]):
            flag = db > -40 and rms > 1e-6
            bad += flag
            if flag or '-v' in sys.argv: print(f'{name:28s} rms {rms:.4f} peak {pk:.3f} error {db:7.1f} dB')
    print(f'{len(jobs)} sounds, {bad} more than -40 dB from pythonic')
    sys.exit(bad > 0)
