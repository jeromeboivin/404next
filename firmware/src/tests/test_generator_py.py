"""Compares the generator's models (src/firmware/generator/model.h, with the files of src/tools/make_models.py) with
pythonic's Python versions of the same small models.

    <pythonic>/venv/bin/python test_generator_py.py <pythonic> <teachers.pt> <students folder> <folder of the .MDL files>

Both get the same normal numbers. Needs a pythonic checkout and its models, which are not part of this repository: run by
hand, not by run_tests.sh."""
import ctypes, os, subprocess, sys, tempfile
import numpy as np
import torch
HERE = os.path.dirname(os.path.abspath(__file__))
ROOT, TEACHERS, STUDENTS, CARD = (os.path.abspath(p) for p in sys.argv[1:])
sys.path[:0] = [ROOT, os.path.join(ROOT, 'small_models')]
import small_models as M
from pythonic.app.po32 import sound_to_normalized
from pythonic.drum_generator import DRUM_TYPES, LEGACY_CONTINUOUS_PARAMS, PatchPreprocessor
from pythonic.pattern_generator import PatternPreprocessor
from pythonic.po32_codec import PARAM_NAMES
from pythonic.preset_manager import PythonicPresetParser

P = lambda x: x.ctypes.data_as(ctypes.c_void_p)
F = ctypes.c_float
failed = []


def check(what, value, limit):
    ok = value <= limit
    print(f'  {what:58s} {value:10.6f}  (at most {limit:g}){"" if ok else "  FAILED"}')
    if not ok: failed.append(what)


so = os.path.join(tempfile.mkdtemp(), 'generator.so')
subprocess.run(['gcc', '-O2', '-shared', '-fPIC', '-o', so, os.path.join(HERE, 'generator_lib.c'), '-lm'], check=True)
lib = ctypes.CDLL(so)
files = []
for name, load in (('GENDRUMS.MDL', lib.open_drums), ('GENPATS.MDL', lib.open_patterns)):
    data = open(os.path.join(CARD, name), 'rb').read()
    files.append(ctypes.create_string_buffer(data, len(data)))
    assert load(files[-1], len(data)) == 0, name
work = np.zeros(lib.work_size(), np.float32)
packed, _, teacher = M.load_teachers(TEACHERS, 'cpu')
drums, patterns = (M.load_student(os.path.join(STUDENTS, n + '.pt'))[0] for n in ('drums', 'patterns'))
g = torch.Generator().manual_seed(5)

print('Drums: 21 numbers from 0 to 1, 200 of each of the 18 types')
pre, parser = PatchPreprocessor(LEGACY_CONTINUOUS_PARAMS), PythonicPresetParser()
pre.load_scaler_state(packed['drums']['scaler'])
kind = torch.arange(18).repeat(200)
z = (torch.randn(len(kind), 64, generator=g) * (0.3 + 1.2 * torch.rand(len(kind), 1, generator=g))).numpy()
with torch.no_grad(): out = drums(torch.tensor(z), torch.eye(18)[kind])
out[:, :16] = torch.sigmoid(out[:, :16])
want, got = np.zeros((len(kind), 21)), np.zeros((len(kind), 21), np.uint16)
kits = []
for i, k in enumerate(kind.tolist()):
    raw = pre.decode_patch(out[i].numpy().copy(), DRUM_TYPES[k])
    n = sound_to_normalized(parser._convert_drum_patch(raw))
    want[i] = [min(65535, round(n[p] * 65536)) / 65536 for p in PARAM_NAMES]
    kits.append(raw)
    lib.drum(k, P(z[i]), P(work), P(got[i:]))
err = np.abs(got / 65536 - want)
for p, e in zip(PARAM_NAMES, err.max(0)): 
    if e > 1e-4: print(f'    {p}: {e:.6f}')
check('largest difference', err.max(), 2e-4)

print('The kit as the patterns see it')
pat = PatternPreprocessor()
pat.load_scaler_state(packed['patterns']['scaler'])
conds, worst = [], 0.0
for i in range(0, 2400, 8):
    bpm, swing = 60 + i % 180, i % 100
    c = np.zeros(48, np.float32)
    lib.kit(P(np.ascontiguousarray(got[i:i + 8])), F(bpm), F(swing / 100), P(c))
    worst = max(worst, np.abs(c - pat.encode_condition(kits[i:i + 8], bpm, swing, 4.0, '1/16')).max())
    conds.append(c)
check('largest difference', worst, 2e-4)

print('Sets of 12 patterns, half of them for the drums above, half for kits of the dataset')
cond = np.concatenate([np.array(conds), packed['cond_valid'][:300].numpy()]).astype(np.float32)
normal = torch.randn(len(cond), 256, generator=g).numpy()
tril = teacher.scale_tril.numpy()
e = np.zeros_like(normal)
for i in range(len(cond)): lib.spread(P(normal[i]), P(e[i:]))
check('latents: largest difference (8-bit spread against full)', np.abs(e - normal @ tril.T).max(), 0.05)


class Set(ctypes.Structure):
    _fields_ = [('p', ctypes.c_uint8 * (12 * 8 * 16 * 3)), ('length', ctypes.c_uint8 * 12), ('chain', ctypes.c_uint32)]


def make(cond, e):
    p, length, chain, s = [], [], [], Set()
    assert ctypes.sizeof(s) == lib.set_size()
    for i in range(len(cond)):
        lib.make(P(cond[i]), P(e[i]), P(work), ctypes.byref(s))
        p.append(np.array(s.p, np.uint8).reshape(12, 8, 16, 3)), length.append(list(s.length))
        chain.append([s.chain >> k & 1 for k in range(11)])
    return np.array(p), np.array(length), np.array(chain)


def compare(cond, e, exact, title, limit):
    p, length, chain = make(cond, e)
    with torch.no_grad(): t = M.outcome(patterns(patterns.prior(torch.tensor(cond)) + torch.tensor(exact), torch.tensor(cond)))
    tp = t[0].numpy()
    same = length == t[1].numpy()
    check(title + ': hits that differ, of all steps', ((p[..., 0] >= 128) != (tp[..., 0] >= 0.5)).mean(), limit)
    check(title + ': lengths that differ', 1 - same.mean(), limit)
    check(title + ': chains that differ', (chain != t[2].numpy()).mean(), limit)
    return np.abs((p + 0.5) / 256 - tp)[same & True][tp[same] > 0].max()


check('probabilities, same latents: largest difference', compare(cond, e, e, 'same latents', 1e-5), 0.5 / 256 + 1e-4)
compare(cond, e, (normal @ tril.T).astype(np.float32), 'same draw', 0.005)

print('One slot redone, the others kept')
cov, worst, moved = tril.astype(float) @ tril.T.astype(float), 0.0, 0.0
for i in range(120):
    slot, more = i % 12, torch.randn(16, generator=g).numpy()
    new = e[i].copy()
    lib.respread(slot, P(more), P(new))
    mine = np.zeros(256, bool)
    mine[64 + slot * 16:][:16] = True
    gain = cov[mine][:, ~mine] @ np.linalg.inv(cov[~mine][:, ~mine])
    left = cov[mine][:, mine] - gain @ cov[~mine][:, mine]
    exact = gain @ e[i][~mine] + np.linalg.cholesky((left + left.T) / 2 + 1e-6 * np.eye(16)) @ more
    worst, moved = max(worst, np.abs(new[mine] - exact).max()), max(moved, np.abs(new - e[i])[~mine].max())
check('its latents: largest difference (8-bit against full)', worst, 0.05)
check('the others moved by', moved, 0)

print('Chance')
x = np.zeros(1 << 20, np.float32)
lib.normals(P(x), len(x), F(1.0), 12345)
check('mean', abs(x.mean()), 0.004)
check('deviation, from 1', abs(x.std() - 1), 0.004)
check('beyond 2, from 0.0455', abs((np.abs(x) > 2).mean() - 0.0455), 0.001)
check('each number and the next: correlation', abs(np.corrcoef(x[:-1], x[1:])[0, 1]), 0.004)
sys.exit(f'FAILED: {", ".join(failed)}' if failed else print('all as pythonic'))
