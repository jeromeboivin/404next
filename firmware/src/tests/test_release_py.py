"""Release tooling checks: the version make_patch_data.py reads from an image's version-screen code, and build.py
refusing to run without its asserts (python -O). Needs Roland's official/sp404sx_up.bin (skips without it).
usage: python3 src/tests/test_release_py.py"""
import os, struct, subprocess, sys
HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.join(HERE, '..', '..')
sys.path.insert(0, os.path.join(ROOT, 'src', 'tools'))
import make_patch_data, sp404fw

BASE, SITES = 0x0C080000, (0x0C0F1142, 0x0C0F115A, 0x0C0F116C)   # ones, tens, hundreds: `add #imm,r0`


def with_text(img, ones, tens, hundreds):
    b = bytearray(img)
    for site, imm in zip(SITES, (ones, tens, hundreds)):
        b[site - BASE:site - BASE + 2] = struct.pack('>H', 0x7000 | imm)
    return bytes(b)


def main():
    official = os.path.join(ROOT, 'official', 'sp404sx_up.bin')
    if not os.path.exists(official):
        print('skipped: no official/sp404sx_up.bin'); return
    img = sp404fw.unpack(open(official, 'rb').read())[0]
    v = make_patch_data.version_of
    assert v(img) == '1.07', v(img)
    assert v(with_text(img, 0x29, 0x33, 0x31)) == '2.30'
    assert v(with_text(img, 0x29, 0x34, 0x31)) == '2.40'
    assert v(with_text(img, 0x29, 0x31, 0x32)) == '3.10'
    for bad in (with_text(img, 0x29, 0x80, 0x31),                  # not a digit
                bytes(img[:SITES[1] - BASE]) + b'\x00\x09' + bytes(img[SITES[1] - BASE + 2:])):   # not `add #imm,r0`
        try: v(bad)
        except ValueError: pass
        else: raise AssertionError('a broken version text was read')
    # build.py's checks are asserts: python -O must not run it
    r = subprocess.run([sys.executable, '-O', os.path.join(ROOT, 'src', 'tools', 'build.py'), official, '-o', os.devnull],
                       capture_output=True, text=True)
    assert r.returncode != 0 and 'asserts' in r.stderr, (r.returncode, r.stderr[-300:])
    print('release tooling: 7 checks passed')


if __name__ == '__main__':
    main()
