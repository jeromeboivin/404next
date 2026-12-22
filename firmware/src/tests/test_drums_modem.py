"""Checks the drums' audio transfer (src/firmware/drums/modem.h) against pythonic and its recordings.

    <pythonic>/venv/bin/python test_drums_modem.py <pythonic>

Every recording in pythonic's audio_transfer/ is received (two of them from real hardware, full backups) and sent
again; pythonic's decoder must read what we send as it reads the original. Run by hand, not by run_tests.sh."""
import ctypes, glob, os, subprocess, sys, tempfile, wave
import numpy as np
HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.abspath(sys.argv[1])
sys.path.insert(0, ROOT)
from pythonic import po32_codec as C

so = os.path.join(tempfile.mkdtemp(), 'drums.so')
subprocess.run(['gcc', '-O2', '-ffast-math', '-fPIC', '-shared', '-o', so, os.path.join(HERE, 'drums_lib.c')], check=True)
lib = ctypes.CDLL(so)
P = lambda x: x.ctypes.data_as(ctypes.c_void_p)
records = lambda p: ({k: v.raw_params for k, v in p.left_patches.items()}, {k: v.raw_params for k, v in p.right_patches.items()})

def active(p):
    """A pattern's bytes that matter: an inactive hit's own pitch and morph are not kept."""
    p = bytearray(p)
    for l in range(4):
        for s in range(16):
            if not p[1 + 48 * l + s] & 15: p[17 + 48 * l + 2 * s:19 + 48 * l + 2 * s] = b'\0\0'
    return bytes(p)

bad = 0
for w in sorted(glob.glob(os.path.join(ROOT, 'audio_transfer', '*.wav'))):
    f = wave.open(w)
    x = np.frombuffer(f.readframes(f.getnframes()), np.int16).reshape(-1, f.getnchannels())[:, 0].astype(np.float32) / 32768
    bank, info, log = np.zeros(lib.bank_size(), np.uint8), np.zeros(3, np.int32), np.zeros(64, np.int32)
    state = lib.modem_receive(P(x), len(x), P(bank), P(info), P(log))
    a = C.decode_modem_bytes(C.demodulate_fsk(x))
    sounds, pats = sum(1 << i for i in a.left_patches), sum(1 << p[0] for p in a.patterns)
    frame, out = np.zeros(8192, np.uint8), np.zeros(4000000, np.float32)
    n = lib.frame_build(P(frame), P(bank), sounds, pats)
    n = lib.modem_send(P(frame), n, P(out), len(out))
    b = C.decode_modem_bytes(C.demodulate_fsk(out[:n]))
    ok = state == 3 and records(a) == records(b) and [active(p) for p in a.patterns] == [active(p) for p in b.patterns] and a.state == b.state
    bad += not ok
    print(f'{os.path.basename(w)[:40]:40s} {len(a.left_patches)} sounds, {len(a.patterns)} patterns, {len(x) / 44100:.1f} s; '
          f'sent again in {n / 44100:.1f} s: {"the same" if ok else "DIFFERENT"}')
sys.exit(bad > 0)
