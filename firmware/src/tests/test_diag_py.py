"""Host test of src/tools/diag.py's reader for the formats it doesn't get from test_diag (which writes format 3): a format 1 file
(written by diagnostics builds up to 1f11ed6) and a format 2 file (up to ec1e4ed), big-endian as the unit writes them;
a size that doesn't match its format refused.
usage: python3 src/tests/test_diag_py.py"""
import os, struct, sys
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), '..', 'tools'))
import diag

IV1 = '>IIIIIIIHBB'
n, ncnt = struct.calcsize(IV1), 11
size = 40 + n + 4 * ncnt + 16 * n
img = bytearray(size)
struct.pack_into('>4sHHHH16sIII', img, 0, b'DIAG', 0x0102, 1, size, ncnt, b'abc1234', 1570, 8, 2)
struct.pack_into(IV1, img, 40, 725, 2893, 2123, 1114, 320, 178, int(58.27 * 65536), 19, 12, 0)
struct.pack_into('>11I', img, 40 + n, *range(11))
struct.pack_into(IV1, img, 40 + n + 4 * ncnt + n, 124, 142, 142, 0, 0, 0, 4 * 65536, 1, 1, 0)   # interval 2
d = diag.decode(bytes(img))
ok = (d['format'] == 1 and d['order'] == 'big-endian' and d['id'] == 'abc1234' and d['total']['qmax'] == 19 and
      len(d['intervals']) == 2 and d['intervals'][1][1]['blocks'] == 142 and d['snap'] is None and d['counters'][10] == 10)
text = diag.report(d)
ok = ok and 'format 1, build abc1234' in text and 'stuck slots' not in text and 'snapshot' not in text
def refused(data):
    try: diag.decode(data)
    except ValueError: return True
    return False
ok = ok and refused(bytes(img[:size - 4]))                  # cut short
struct.pack_into('>H', img, 8, size + 4)
ok = ok and refused(bytes(img))                             # a size that isn't format 1's
# a format 2 file (diagnostics builds up to ec1e4ed), big-endian: still read, no trace
IV2 = '>IIIIIIIHBBHH'
n2 = struct.calcsize(IV2)
size2 = 40 + n2 + 4 * ncnt + 16 * n2 + struct.calcsize('>IB3x384s48s')
img2 = bytearray(size2)
struct.pack_into('>4sHHHH16sIII', img2, 0, b'DIAG', 0x0102, 2, size2, ncnt, b'6d1d294', 292, 2, 2)
struct.pack_into(IV2, img2, 40, 116, 365, 365, 4, 0, 0, int(17.64 * 65536), 2, 4, 0, 0, 0)
d2 = diag.decode(bytes(img2))
text2 = diag.report(d2)
ok = ok and size2 == 1136 and d2['format'] == 2 and d2['id'] == '6d1d294' and d2['total']['vmax'] == 4 and d2['trace'] is None
ok = ok and 'snapshot: none' in text2 and 'trace' not in text2
ok = ok and refused(bytes(img2[:size2 - 1]))                 # cut short
print('diag.py formats 1 and 2: ok' if ok else 'diag.py formats 1 and 2: FAILED')
sys.exit(0 if ok else 1)
