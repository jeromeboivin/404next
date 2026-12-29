"""How well the trim's detector (firmware/trim/detect.h) finds beats, tempo and bars on recordings, against reference beats.

usage: trim_measure.py [--page] FOLDER...      each with <name>.f32 (mono, 22,050 Hz, 32-bit float) and ai_*.jsonl: one line a
                                      recording, {"name", "beats", "downbeats"} in seconds, and "bar": 3 when it isn't 4
A span of the reference counts only where every beat is within 15 % of the first ones: elsewhere it can't be trusted.
The recordings and the references are the owner's and stay out of the repository."""
import ctypes, glob, json, os, subprocess, sys, tempfile
from multiprocessing import Pool
import numpy as np

HERE = os.path.dirname(os.path.abspath(__file__))
FPS, LENGTHS = 22050 / 110, (1, 2, 4, 8, 16, 32, 64, 128)
ANCHOR = 11                                     # frames the start may move by to meet the music
P = ctypes.c_void_p


def library():
    so = os.path.join(tempfile.mkdtemp(), 'trim.so')
    subprocess.run([os.environ.get('CC', 'gcc'), '-O2', '-shared', '-fPIC', '-I' + os.path.join(HERE, '../firmware'), '-o', so, os.path.join(HERE, 'trim_lib.c')], check=True)
    return so


class Detector:
    def __init__(self, so, x):
        self.l = l = ctypes.CDLL(so)
        l.tl_open.restype, l.tl_open.argtypes = P, [P, ctypes.c_int]
        for f, a in (('close', []), ('frames', []), ('tempo', [ctypes.c_int] * 2), ('follow', [ctypes.c_int] * 3 + [P, ctypes.c_int]), ('first', [P, ctypes.c_int, ctypes.c_int])):
            getattr(l, 'tl_' + f).argtypes = [P, *a]
        x = np.ascontiguousarray(x, '<i2')
        self.h = l.tl_open(x.ctypes.data, len(x))
        self.n = l.tl_frames(self.h)
    def tempo(self, start=0, near=0): return self.l.tl_tempo(self.h, start, near)
    def follow(self, start, p, first=0):
        b = np.zeros(4096, 'i4')
        return b[:self.l.tl_follow(self.h, start, first, p, b.ctypes.data, 4096)]
    def first(self, beats, bar):
        b = np.ascontiguousarray(beats, 'i4')
        return self.l.tl_first(self.h, b.ctypes.data, len(b), bar)
    def close(self): self.l.tl_close(self.h)


def regular(b, k, n):
    """Whether beats k .. k + n of the reference are one steady run."""
    if k + n >= len(b): return False
    d = np.diff(b[k:k + n + 1]); m = np.median(d[:32])
    return bool((np.abs(d / m - 1) < .15).all())


def one(job):
    so, path, r = job
    x = np.fromfile(path, '<f4'); x = np.clip(x * 32767, -32768, 32767).astype('<i2')
    b, d = np.array(r['beats']), np.array(r['downbeats']); bar = r.get('bar', 4)
    out = {'name': r['name'], 'loops': {}, 'octave': [], 'start': []}
    ks = [k for k in (int(np.argmin(abs(b - t))) for t in d if t > 2) if regular(b, k, 4 * bar)]
    if not ks: return out
    # 1. loops: from one of the reference's first beats, the tempo right (as after the owner's double or half)
    k = ks[0]; at = b[k]; D = Detector(so, x[int((at - .5) * 22050):]); per = np.median(np.diff(b[k:k + 33])) * FPS * 16
    p0 = D.tempo(100); near = D.tempo(100, int(per)); t = D.follow(95, near or int(per), ANCHOR) / FPS + at - .5
    j = int(np.argmin(abs(t - at)))
    out['p'] = tuple(round(float(v) / 16, 1) for v in (per, p0, near))
    for n in LENGTHS:
        if regular(b, k, n * bar): out['loops'][n] = 1000 * ((t[j + n * bar] - t[j]) - (b[k + n * bar] - b[k])) if j + n * bar < len(t) else 1e4
    D.close()
    # 2. alone: a 30 s cut from anywhere, nothing told but the bar's 3 or 4
    rng = np.random.default_rng(sum(map(ord, r['name'])))
    for s in rng.choice(ks, min(6, len(ks)), replace=False):
        a = b[s] - rng.uniform(.3, 2); a = max(a, 0); D = Detector(so, x[int(a * 22050):int((a + 30) * 22050)])
        per = np.median(np.diff(b[s:s + 17])); p = D.tempo(); out['octave'].append(p / 16 / FPS / per if p else 0)
        for f in (1, 2, .5, 3, 1 / 3, 1.5, 2 / 3):
            if p and abs(p * f / 16 / FPS / per - 1) < .06: p = int(p * f); break
        t = D.follow(0, p) / FPS + a if p else np.array([])
        if len(t) > 12:
            q = t[D.first((t - a) * FPS + .5, bar)]; e = abs(b - q).min(); w = (int(np.argmin(abs(b - q))) - int(s)) % bar
            out['start'].append(w if e < .05 else -1)
        D.close()
    return out


def page(job):
    """The page on 70 s of the recording: MARK where the reference has a first beat, late or early by a finger's 20 ms, the
    tempo doubled or halved by hand if it must be; then each number of bars, against the reference's."""
    so, path, r = job
    x = np.fromfile(path, '<f4'); x = np.clip(x * 32767, -32768, 32767).astype('<i2'); l = ctypes.CDLL(so)
    l.tp_open.restype, l.tp_open.argtypes = P, [P] + [ctypes.c_int] * 4
    for f, a in (('close', []), ('mark', [ctypes.c_int]), ('twice', [ctypes.c_int]), ('bars', [ctypes.c_int]), ('p', []), ('points', [P, P])): getattr(l, 'tp_' + f).argtypes = [P, *a]
    b, d = np.array(r['beats']), np.array(r['downbeats']); bar = r.get('bar', 4); rng = np.random.default_rng(sum(map(ord, r['name']))); out = []
    ks = [k for k in (int(np.argmin(abs(b - t))) for t in d if t > 2) if regular(b, k, 8 * bar) and b[k] + 50 < len(x) / 22050]
    for k in rng.choice(ks, min(4, len(ks)), replace=False) if ks else []:
        a = max(0, b[k] - rng.uniform(2, 20)); c = np.ascontiguousarray(x[int(a * 22050):int((a + 70) * 22050)])
        t = l.tp_open(c.ctypes.data, len(c), -1, -1, bar); per = np.median(np.diff(b[k:k + 33])) * FPS * 16; at = int((b[k] - a + rng.normal(0, .02)) * FPS + .5)
        p = l.tp_p(t)
        if p and abs(p / per - 2) < .2: l.tp_twice(t, 1)
        elif p and abs(p / per - .5) < .05: l.tp_twice(t, 0)
        l.tp_mark(t, at); lo, hi = ctypes.c_int(), ctypes.c_int()
        for i, n in ((1, 1), (2, 2), (4, 4), (6, 8), (8, 16)):
            if not regular(b, k, n * bar) or b[k + n * bar] - a > 69: continue
            l.tp_bars(t, i); ok = l.tp_points(t, ctypes.byref(lo), ctypes.byref(hi))
            out.append((n, 1000 * ((hi.value - lo.value) / FPS - (b[k + n * bar] - b[k])) if ok else 1e4, 1000 * ((lo.value + 2) / FPS + a - b[k]) if ok else 1e4))
        l.tp_close(t)
    return out


def pages(folders):
    so = library()
    jobs = [(so, os.path.join(f, r['name'] + '.f32'), r) for f in folders for g in sorted(glob.glob(f + '/ai_*.jsonl')) for r in map(json.loads, open(g))]
    with Pool(4) as pool: R = np.array([e for r in pool.map(page, jobs, 1) for e in r])
    for n in (1, 2, 4, 8, 16):
        e = np.abs(R[R[:, 0] == n]); print(f'MARK, then {n:2} bars: within 35 ms {np.mean(e[:, 1] <= 35):4.0%}, 60 ms {np.mean(e[:, 1] <= 60):4.0%}, over 250 ms {np.mean(e[:, 1] > 250):4.0%}, median {np.median(e[:, 1]):.0f} ms | the start within 35 ms {np.mean(e[:, 2] <= 35):4.0%} of {len(e)}')


def measure(folders, quiet=False):
    so = library()
    jobs = [(so, os.path.join(f, r['name'] + '.f32'), r) for f in folders for g in sorted(glob.glob(f + '/ai_*.jsonl')) for r in map(json.loads, open(g))]
    with Pool(6) as pool: R = pool.map(one, jobs, 1)
    if not quiet:
        for r in R: print(f"{r['name']:15}{r.get('p')}", ' '.join(f'{n}:{e:.0f}' for n, e in r['loops'].items()), '| octave', [round(float(o), 2) for o in r['octave']], '| first', r['start'])
    line = []
    for n in LENGTHS:
        e = np.abs([r['loops'][n] for r in R if n in r['loops']])
        if len(e): line.append(f"{n}: {(e <= 35).sum()}/{len(e)} ({(e > 250).sum()} far, median {np.median(e):.0f})")
    o = np.array([x for r in R for x in r['octave']]); s = [x for r in R for x in r['start']]
    print('loops within 35 ms, by bars |', ' | '.join(line))
    print(f'alone: tempo right {np.mean(abs(o - 1) < .06):.0%}, half or double {np.mean((abs(o - 2) < .12) | (abs(o - .5) < .03)):.0%}; start on a beat {np.mean([x >= 0 for x in s]):.0%}, on a first beat {np.mean([x == 0 for x in s]):.0%} of {len(s)}')


if __name__ == '__main__':
    pages(sys.argv[2:]) if sys.argv[1] == '--page' else measure(sys.argv[1:])
