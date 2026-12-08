#!/usr/bin/env python3
"""Static fingerprint of the I/O registers an unpacked SP-404SX/A image touches.

usage: scripts/peripheral-fingerprint.py official/image-1.07.bin [--sites] [--min N] [--registers MANUAL.txt]

Disassembles the image as SH-2A with binutils (sh4-linux-gnu-objdump, the toolchain EXTRAfirmware uses),
follows constants through registers within straight-line code, and lists every load or store whose
address is known and falls in an I/O area: on-chip peripherals (0xE0000000 and up) and the
external chip-select areas other than SDRAM and flash. Output: one line per register address with
access widths and read/write counts, grouped by 4 KiB page.

Linear disassembly also decodes data, so a register seen only once or twice may be noise: --sites
prints where each access is, to check it. --registers names each address from a Renesas hardware
manual's "List of Registers" section (the PDF turned into text with `pdftotext -layout`); addresses
the manual does not list are marked "?", and the summary counts how many of the image's I/O
addresses the part explains. Run it on an image you unpacked yourself; keep its output
out of the repository if it holds code (the default table holds only addresses).
"""
import argparse, collections, os, re, shutil, subprocess, sys

BASE = 0x0C080000
CALL_CLOBBERED = [f'r{i}' for i in range(8)]   # Renesas SH ABI: r0-r7 are caller-saved

LINE = re.compile(r'^\s*([0-9a-f]+):\s+((?:[0-9a-f]{2} )+)\s*\t(\S+)\s*(.*?)\s*$')
MEM = re.compile(r'@\(?([^)]*)\)?')


def objdump():
    for name in ('sh4-linux-gnu-objdump', 'sh-elf-objdump', 'sh-linux-gnu-objdump'):
        path = shutil.which(name) or shutil.which(os.path.expanduser(f'~/.local/sh4-gcc-13/bin/{name}'))
        if path:
            return path
    sys.exit('needs an SH objdump on PATH (see README: the SH cross toolchain)')


def disassemble(image):
    out = subprocess.run([objdump(), '-b', 'binary', '-m', 'sh2a', '-EB', '-D', f'--adjust-vma={BASE:#x}', image],
                         check=True, capture_output=True, text=True).stdout
    for line in out.splitlines():
        m = LINE.match(line)
        if not m:
            continue
        addr, mnem, rest = int(m.group(1), 16), m.group(3), m.group(4)
        operands, _, comment = rest.partition('!')
        yield addr, mnem, [o.strip() for o in split_operands(operands.strip())], comment.strip()


def split_operands(s):
    parts, depth, cur = [], 0, ''
    for ch in s:
        if ch == '(':
            depth += 1
        elif ch == ')':
            depth -= 1
        if ch == ',' and depth == 0:
            parts.append(cur)
            cur = ''
        else:
            cur += ch
    if cur:
        parts.append(cur)
    return parts


def imm(s):
    s = s.lstrip('#')
    return int(s, 0)


def is_io(a):
    a &= 0xFFFFFFFF
    if a >= 0xE0000000:
        return True                                     # on-chip peripherals, cache arrays
    area = (a & 0x1FFFFFFF) >> 26                       # chip-select area 0..7 (and the uncached mirror)
    return a < 0x40000000 and area not in (0, 3)        # not CS0 (flash) nor CS3 (SDRAM)


def width(mnem):
    m = re.search(r'\.(b|w|l)\b', mnem)
    return {'b': 1, 'w': 2, 'l': 4}[m.group(1)] if m else 4


def scan(image):
    insns = list(disassemble(image))
    targets = set()
    for addr, mnem, ops, comment in insns:
        if mnem.startswith(('bra', 'bsr', 'bt', 'bf')) and ops and ops[0].startswith('0x'):
            targets.add(int(ops[0], 16))
    regs, gbr = {}, None
    pending = None                                      # 'all' or 'call', applied after a delay slot
    hits = collections.defaultdict(lambda: collections.Counter())
    sites = collections.defaultdict(list)

    def access(addr, ea, w, kind):
        ea &= 0xFFFFFFFF
        if is_io(ea):
            hits[ea][(w, kind)] += 1
            sites[ea].append((addr, w, kind))

    for addr, mnem, ops, comment in insns:
        if addr in targets:
            regs, gbr = {}, None
        delayed, pending = pending, None
        # memory operands
        for i, op in enumerate(ops):
            if '@' not in op:
                continue
            kind = 'R' if i == 0 and len(ops) > 1 else 'W'
            if mnem.startswith(('and.b', 'or.b', 'xor.b', 'tas.b', 'bset', 'bclr', 'bst', 'bld', 'band', 'bor', 'bxor',
                                'bldnot', 'bandnot', 'bornot')):
                kind = 'RW' if mnem.startswith(('and.b', 'or.b', 'xor.b', 'tas.b', 'bset', 'bclr', 'bst')) else 'R'
            if mnem.startswith('tst.b'):
                kind = 'R'
            inner = MEM.search(op).group(1)
            parts = [p.strip() for p in inner.split(',')]
            ea = None
            if len(parts) == 1:
                r = parts[0].rstrip('+').lstrip('-')
                if r in regs and r != 'pc':
                    ea = regs[r]
            elif parts[1] == 'gbr' and parts[0] != 'r0' and gbr is not None:
                ea = gbr + imm(parts[0])
            elif parts[1] == 'gbr' and parts[0] == 'r0' and gbr is not None and 'r0' in regs:
                ea = gbr + regs['r0']
            elif parts[0] == 'r0' and parts[1] in regs and 'r0' in regs:
                ea = regs['r0'] + regs[parts[1]]
            elif parts[1] in regs and parts[1] != 'pc':
                try:
                    ea = regs[parts[1]] + imm(parts[0])
                except ValueError:
                    ea = None
            if ea is not None:
                access(addr, ea, width(mnem), kind)
        # register effects
        dst = ops[-1] if ops else None
        if mnem in ('mov.l', 'mov.w') and len(ops) == 2 and ops[0].startswith('0x') and comment:
            v = int(comment.split()[0], 16)
            if mnem == 'mov.w' and v & 0x8000:
                v |= 0xFFFF0000
            regs[dst] = v
        elif mnem in ('movi20', 'movi20s'):
            regs[dst] = imm(ops[0]) & 0xFFFFFFFF
        elif mnem == 'mov' and ops[0].startswith('#'):
            regs[dst] = imm(ops[0]) & 0xFFFFFFFF
        elif mnem == 'mov' and ops[0] in regs:
            regs[dst] = regs[ops[0]]
        elif mnem == 'add' and ops[0].startswith('#') and dst in regs:
            regs[dst] = (regs[dst] + imm(ops[0])) & 0xFFFFFFFF
        elif mnem == 'add' and ops[0] in regs and dst in regs:
            regs[dst] = (regs[dst] + regs[ops[0]]) & 0xFFFFFFFF
        elif mnem == 'ldc' and dst == 'gbr':
            gbr = regs.get(ops[0])
        elif mnem in ('mov.l', 'mov.w', 'mov.b') and len(ops) == 2 and '@' in ops[0] and ops[0].endswith('+'):
            r = MEM.search(ops[0]).group(1).rstrip('+')
            regs.pop(r, None)
            regs.pop(dst, None)
        else:
            if dst and re.fullmatch(r'r\d+', dst) and not (mnem.startswith(('cmp', 'tst')) or '@' in dst):
                regs.pop(dst, None)
            for op in ops:                              # post-increment / pre-decrement change the base
                mm = re.fullmatch(r'@(?:-(r\d+)|(r\d+)\+)', op)
                if mm:
                    regs.pop(mm.group(1) or mm.group(2), None)
        # control flow
        if mnem in ('rts/n', 'rtv/n', 'jsr/n'):
            if mnem == 'jsr/n':
                for r in CALL_CLOBBERED:
                    regs.pop(r, None)
            else:
                regs, gbr = {}, None
        elif mnem in ('bra', 'braf', 'jmp', 'rts', 'rte'):
            pending = 'all'
        elif mnem in ('bsr', 'bsrf', 'jsr'):
            pending = 'call'
        elif mnem in ('trapa', '.word', '.long'):
            regs, gbr = {}, None
        if delayed == 'all':
            regs, gbr = {}, None
        elif delayed == 'call':
            for r in CALL_CLOBBERED:
                regs.pop(r, None)
    return hits, sites


REG_LINE = re.compile(r"(\S+)\s+(\d+)\s+H'([0-9A-F]{8})\s+(\d+(?:\s*,\s*\d+)*)\s*$")


def registers(path):
    """Address -> (abbreviation, size in bits, access sizes), from a manual's register list."""
    regs = {}
    for line in open(path, encoding='utf-8', errors='replace'):
        m = REG_LINE.search(line.rstrip())
        if m:
            abbr, bits, addr, acc = m.groups()
            regs.setdefault(int(addr, 16), (abbr, int(bits), acc.replace(' ', '')))
    return regs


def name_of(regs, ea):
    """The register at ea, or the one it lies inside (a byte or word of a wider register)."""
    for base in range(ea, ea - 4, -1):
        if base in regs and base + regs[base][1] // 8 > ea:
            return regs[base][0] + ('' if base == ea else f'+{ea - base}')
    return None


def main():
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument('image')
    ap.add_argument('--sites', action='store_true', help='list the instruction address of each access')
    ap.add_argument('--min', type=int, default=1, help='hide registers with fewer accesses')
    ap.add_argument('--registers', help="a hardware manual as text, to name each address")
    a = ap.parse_args()
    hits, sites = scan(a.image)
    regs = registers(a.registers) if a.registers else None
    named = unnamed = 0
    page = None
    for ea in sorted(hits):
        n = sum(hits[ea].values())
        if n < a.min:
            continue
        if ea >> 12 != page:
            page = ea >> 12
            print(f'\n{page << 12:#010x}')
        acc = ' '.join(f'{k}{w * 8}x{c}' for (w, k), c in sorted(hits[ea].items()))
        line = f'  {ea:#010x}  {acc}'
        if regs is not None and ea >= 0xE0000000:
            name = name_of(regs, ea)
            named, unnamed = named + bool(name), unnamed + (not name)
            line += f'  {name or "?"}'
        if a.sites:
            line += '  @ ' + ' '.join(f'{s:#x}' for s, _, _ in sites[ea][:12])
        print(line)
    if regs is not None:
        print(f'\non-chip addresses named by the manual: {named}, not listed: {unnamed} ({len(regs)} registers read)')


if __name__ == '__main__':
    main()
