#!/usr/bin/env python3
"""The generator's two model files, from the small models pythonic trains (its small_models/).

    <pythonic>/venv/bin/python make_models.py <teachers.pt> <students folder> <out folder>

Writes GENDRUMS.MDL and GENPATS.MDL, which generator/model.h uses in place, as they are read from the card. All words
are big-endian, the SH-2A's order:

    "GEN1", kind (1 drums, 2 patterns), size in bytes, sum of the words with this one as 0, 8 dimensions; then

    a matrix: a float scale for each row, a float bias for each row, then the weights, 8 bits, signed, four rows at a
              time: the four weights of column 0, those of column 1... Rows are filled up to a multiple of four.
    a triangle (the latents' spread): the same, each four rows stopping at their last column; the diagonal, larger than
              the rest, is apart as floats, where a matrix has its biases, and 0 in the weights.
    floats:   as they are.

drums:    dimensions hidden, blocks. Matrices: in, each block, out.
patterns: dimensions d, heads, layers, ff, prior. Matrices cond, bank, z; floats slot[12][d]; for each layer, floats
          norm 1 (gains, then offsets), norm 2, matrices qkv, o, a, b; floats norm; matrices grid, length, chain, the
          prior's two; the triangle; for each slot, how its 16 latents follow from the other 240, and their spread."""
import os, struct, sys
import numpy as np

SLOTS, BANK, SLOT = 12, 64, 16
LATENT = BANK + SLOTS * SLOT


def eight(w):
    """Whole numbers of 8 bits and one scale a row, rounded as the small models were trained to play."""
    import torch
    w = torch.as_tensor(np.asarray(w), dtype=torch.float32)
    scale = w.abs().amax(-1, keepdim=True).clamp_min(1e-12) / 127
    return (w / scale).round().numpy().astype(np.int8), scale[:, 0].numpy()


def floats(x):
    return np.asarray(x, dtype='>f4').tobytes()


def matrix(w, bias=None):
    q, scale = eight(w)
    more = -len(q) % 4
    q = np.pad(q, ((0, more), (0, 0)))
    bias = np.zeros(len(scale)) if bias is None else np.asarray(bias)
    return floats(np.pad(scale, (0, more))) + floats(np.pad(bias, (0, more))) + \
        q.reshape(-1, 4, q.shape[1]).transpose(0, 2, 1).tobytes()


def triangle(w):
    q, scale = eight(w - np.diag(np.diag(w)))
    return floats(scale) + floats(np.diag(w)) + b''.join(q[r:r + 4, :r + 4].T.tobytes() for r in range(0, len(q), 4))


def redo(tril, slot):
    """One slot's latents given the others, both as distances from the kit's mean (pythonic's reroll)."""
    cov = tril @ tril.T
    mine = np.zeros(LATENT, bool)
    mine[BANK + slot * SLOT:][:SLOT] = True
    gain = cov[np.ix_(mine, ~mine)] @ np.linalg.inv(cov[np.ix_(~mine, ~mine)])
    left = cov[np.ix_(mine, mine)] - gain @ cov[np.ix_(~mine, mine)]
    return gain, np.linalg.cholesky((left + left.T) / 2 + 1e-6 * np.eye(SLOT))


def file(kind, dims, body):
    head = [0x47454E31, kind, 48 + len(body), 0] + dims + [0] * (8 - len(dims))
    data = struct.pack('>12I', *head) + body
    head[3] = int(np.frombuffer(data, '>u4').sum(dtype=np.uint64)) & 0xFFFFFFFF
    return struct.pack('>12I', *head) + body


def drums(s):
    c, w = s['config'], {k: v.numpy() for k, v in s['state'].items()}
    names = ['inp', *(f'blocks.{i}' for i in range(c['blocks'])), 'out']
    return file(1, [c['hidden'], c['blocks']], b''.join(matrix(w[n + '.weight'], w[n + '.bias']) for n in names))


def patterns(s, tril):
    c, w = s['config'], {k: v.numpy() for k, v in s['state'].items()}
    m = lambda n: matrix(w[n + '.weight'], w[n + '.bias'])
    norm = lambda n: floats(w[n + '.weight']) + floats(w[n + '.bias'])
    body = m('cond') + m('bank') + m('z') + floats(w['slot'])
    for i in range(c['layers']):
        b = f'blocks.{i}.'
        body += norm(b + 'n1') + norm(b + 'n2') + m(b + 'qkv') + m(b + 'o') + m(b + 'a') + m(b + 'b')
    body += norm('norm') + m('grid') + m('length') + m('chain') + m('prior.0') + m('prior.2') + triangle(tril)
    for slot in range(SLOTS):
        body += b''.join(matrix(x) for x in redo(tril.astype(np.float64), slot))
    return file(2, [c['d'], c['heads'], c['layers'], c['ff'], c['prior']], body)


def check_scales(t):
    """model.h turns the models' numbers into the drums' 21, and back, with these ranges written into it."""
    ln = np.log
    want = [(ln(20), ln(20000)), (ln(10), ln(10000)), (-96, 96), (ln(.001), ln(100000)), (ln(20), ln(20000)), (ln(.5), ln(100)),
            (ln(.001), ln(10000)), (0, ln(10000)), (0, 100), (0, 100), (ln(20), ln(20000)), (-40, 40), (-50, 20), (0, 200), (0, 200),
            (0, 200)]
    d, p = t['drums']['scaler'], t['patterns']['scaler']
    assert t['drums']['continuous_params'] is None and np.allclose(list(zip(d['data_min_'], d['data_max_'])), want, atol=1e-5)
    kit = [(ln(20), ln(20000)), (ln(10), ln(10000)), (0, 100), (ln(20), ln(20000)), (0, 100)] * 8
    assert np.allclose(list(zip(p['data_min_'], p['data_max_'])), kit, atol=1e-5)


def main():
    teachers, students, out = sys.argv[1:]
    import torch
    t = torch.load(teachers, map_location='cpu', weights_only=False)
    check_scales(t)
    load = lambda n: torch.load(os.path.join(students, n + '.pt'), map_location='cpu', weights_only=False)
    os.makedirs(out, exist_ok=True)
    for name, data in (('GENDRUMS.MDL', drums(load('drums'))),
                       ('GENPATS.MDL', patterns(load('patterns'), t['patterns']['state']['scale_tril'].numpy()))):
        with open(os.path.join(out, name), 'wb') as f:
            f.write(data)
        print(f'{name}: {len(data):,} bytes')


if __name__ == '__main__':
    main()
