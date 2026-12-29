"""SP-404SX/A EXTRAfirmware: release build.

Compiles the firmware code in src/firmware into build/ (SH cross toolchain, see docs/DEVELOPMENT.md), places it into the
official SP-404SX system 1.07 image and writes a new sp404sx_up.bin. Every patch site is checked against the
stock bytes first, and the result is checked before it is written:
  * the instructions we generate are all valid SH-2A (allow-list);
  * nothing in Roland's code branches into, points into or loads constants from the areas we reuse;
  * every changed byte is inside a planned patch area;
  * the update container re-decodes to the new image and its checksum and tag are valid.

Patches on top of stock 1.07 (addresses in the unpacked image, loaded at 0x0C080000):
  * free 1 KB at 0x0C080400 (above vector 255): entry stubs, UI code (the speed table and per-voice state are in the heap RAM)
  * reclaimed hidden PAD_INFO debug dump 0x0C089EF4..0x0C08A35F: resampler + fill wrapper; its two callers'
    literals (0x0C0CFE48 / 0x0C0C26FC) -> a `return 1` stub; two literals of the PAD_INFO save routine that
    lived there are moved into the dead filename helper 0x0C089E9C
  * unreferenced OS routine 0x0C0EB5A0 (persistence), unreferenced effects method 0x0C0A9558 (ratio table, path)
  * factory test mode disabled at boot (0x0C0D1852); methods of CPageTestDevice / CPageTestMidi / CPageTestLED
    reused for code, their vtable slots pointed at the same page's `return 0` method
  * CPageSmplEdit (TIME/BPM page): event vtable slot 0x0C12F414 -> ev_stub; 12-byte trampoline at 0x0C0CB5D4 ->
    disp_stub; light (0x0C0CBF0C) and refresh (0x0C0CC0E6) mode ranges extended to the CTRL 3 view
  * fill() slot of all 10 CSmplCharge vtables -> fill_fwd / fill_rev (wrapping Roland's 0x0C0914B8 / 0x0C0921FC)
  * version screen text 1.07 -> 3.10 (0x0C0F1142, 0x0C0F115A, 0x0C0F116C)
  * PAD_INFO load pointer 0x0C093D78 and 100 ms auto-save pointer 0x0C0EF4E8 -> load_stub / tick_stub
  * chromatic mode: the note handler's play request literal 0x0C08948C -> req_stub, pad start pointer 0x0C093F44
    and pad release pointer 0x0C093F38 -> play_stub / rel_stub,
    CPagePlay event / enter / refresh slots 0x0C12E060 / 0x0C12E050 / 0x0C12E078 -> pev_stub / pen_stub /
    pref_stub, the event loop's note handler literal 0x0C08F778 -> note_stub, the MIDI receiver's and the note handlers' note gate
    literals 0x0C0F2784 / 0x0C089480 -> gate_stub / gate2_stub, HOLD's GATE lookup literals 0x0C0F1DD4 (arm) / 0x0C0F1FEC (release-all) -> hold_stub, release-all's playing-pads literal 0x0C0F1FE0 -> chr_playmask;
    pad copy / exchange worker literals 0x0C088BF8 / 0x0C088CB4 -> xcopy_stub / xexch_stub (varispeed follows the sample); TIME/BPM LED blinks in mode 9; code and state in 11 more factory test page methods
  * pan menu: CPageSmplEdit enter / refresh slots 0x0C12F404 / 0x0C12F42C -> pan_enter_stub / pan_refresh_stub
    (START/END/LEVEL blinks in mode 10); pan sound: the fill stubs call pan_fill; voice start literals 0x0C0942A4 /
    0x0C0945C0 / 0x0C09468C -> vstart_stub (a panned mono pad starts as 2 channels)
  * chop mode: code and state in the 14 factory test pages' vtables / type information / texts (0x0C12F6B0..0x0C1303BB,
    read by nothing once test mode is off) and in CPageTestVer methods 2..3; the head buffer close's PAD_INFO entry
    reset literal 0x0C08AAE0 -> reset_stub, delete's erase literals 0x0C088C58 / 0x0C08917C -> erase_stub, the MARK
    command handler literal 0x0C08F78C -> cmd_stub, the PAD_INFO save's bsr to its table check (0x0C089E1A) ->
    reval_stub (in the dead filename helper; pad_fp moved out of it); the copy / exchange stubs and the tick stub
    call chop_xop / chop_tick; its slots (up to 3 chopped banks) in 4 KB taken from the bottom of Roland's heap (the
    heap's start word 0x0C138F50 raised from 0x0CE33C54 to 0x0CE34C54); the FAT open's open-file lookup literal
    0x0C0D6D68 -> isopen_stub (a slice may open its source's file though it is open already); the copy worker's
    file name literal 0x0C087D68 -> path_stub (a slice is copied from its source's file); two dead helpers of CPageTestDevice
    (0x0C0C01CC..0x0C0C02A7, chopw)

usage: python3 src/tools/build.py official/sp404sx_up.bin [-o out/sp404sx_up.bin]
"""
import argparse, fnmatch, hashlib, json, os, re, struct, subprocess, sys
if not __debug__:                                          # every check below is an assert: python -O drops them all
    sys.exit('build.py needs its asserts: run it without -O and without PYTHONOPTIMIZE')
HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import sp404fw
from sha import movl_pc, jmp, nop, long

OFFICIAL_MD5 = '96a4e2622738acd48cbbbfc667ebcfe5'
BASE = 0x0C080000
CAVE, CAVE_END = 0x0C080400, 0x0C080800
DUMP, DUMP_END = 0x0C089EF4, 0x0C08A360
SRC = os.path.join(HERE, '..', 'firmware')                 # the source
BUILD = os.path.join(HERE, '..', '..', 'build')            # build products (gitignored)
# The last build confirmed on hardware (baseline.json's _what names it): where its fixed items sit (the packer anchors them there),
# its pinned functions, the value each patch site gets, the audio path's bytes. Written once from that build; the
# default build is checked against it.
BASELINE = json.load(open(os.path.join(HERE, 'baseline.json')))
assert all(k in BASELINE for k in ('fixed', 'pinned', 'sites', 'audio')), 'baseline.json is missing a section'
VT_SLOT, VT_OLD = 0x0C12F414, 0x0C0CC078
DISP = 0x0C0CB5D4
DISP_OLD = bytes.fromhex('4f22 2fa6 2f96 6a43 2f86 e407')
DUMP_LITS = (0x0C0CFE48, 0x0C0C26FC)
FILL_FWD, FILL_REV = 0x0C0914B8, 0x0C0921FC
# The PAD_INFO save routine (0x0C089DE4, 11 callers: copy, exchange, delete, ...) keeps two constants in the
# literal pool inside the reclaimed area. Move them into the dead filename helper (0x0C089E9C, only called by
# the removed debug dump) and retarget its two loads. (site, old insn, new insn, old literal addr, new literal addr)
HELPER, HELPER_END = 0x0C089E9C, 0x0C089EF4      # dead filename helper: 8 B relocated literals + 80 B code
HELPER_CODE = 0x0C089EA4
OSFN, OSFN_END = 0x0C0EB5A0, 0x0C0EB758          # unreferenced OS service routine (440 B)
WSPFN, WSPFN_END = 0x0C0A9558, 0x0C0A9604        # unreferenced effects method (172 B)
LOAD_PTR, LOAD_FN = 0x0C093D78, 0x0C08A68C       # pointer used to call Roland's PAD_INFO load
TICK_PTR, TICK_FN = 0x0C0EF4E8, 0x0C08A700       # pointer used to call Roland's 100 ms PAD_INFO auto-save
LIT_MOVES = ((0x0C089E80, 0xD3AE, 0xD306, 0x0C08A13C, 0x0C089E9C),
             (0x0C089E82, 0xD4AF, 0xD407, 0x0C08A140, 0x0C089EA0))
FILL_SLOTS_FWD = (0x0C0F5F44, 0x0C0F5FD0, 0x0C0F60B0, 0x0C0F6190, 0x0C0F6270)
FILL_SLOTS_REV = (0x0C0F6040, 0x0C0F6120, 0x0C0F6200, 0x0C0F62E0, 0x0C0F64C0)
# Factory test mode. Boot runs: kind = detect test file / key combo (0x0C0BFDE0); if kind: enter test pages.
# Gate: 0x0C0D1852 `mov r0,r3` -> `mov #0,r3` (the normal-boot value), so the test pages are never entered.
TEST_GATE, TEST_GATE_OLD, TEST_GATE_NEW = 0x0C0D1852, bytes.fromhex('6483 6303 2338 890a'), 0xE300
# CPageTestDevice method 5 (0x0C0CF568..0x0C0CF7B3) is only reachable through its vtable slot. Its first part holds
# the page's shared literal pool (0x0C0CF5D0..0x0C0CF61F), loaded by chrm, chopw and dev's code: 0x0C0CF620.. (dev) was
# reused first; since step 2 the head is a piece too (cf568: its loaders are all ours). The slot
# is pointed at the page's own `return 0` method (0x0C0CF7B8) in case the page were ever shown.
DEV_METHOD, DEV, DEV_END = 0x0C0CF568, 0x0C0CF620, 0x0C0CF7B4
DEV_SLOT, DEV_RET0 = 0x0C130318, 0x0C0CF7B8
# TIME/BPM LED: `mov #6,r4` (mode-1 <= 6, i.e. modes 5..7 light LED 22) -> `mov #7,r4` (modes 5..8)
LED_RANGE, LED_RANGE_OLD, LED_RANGE_NEW = 0x0C0CBF0C, bytes.fromhex('e406 3346 8b09'), 0xE407
# Page refresh (vtable method 5): `mov #2,r4; add #-5,r3; cmp/hi` (modes 5..7) -> `mov #3,r4` (modes 5..8)
REFRESH_RANGE, REFRESH_OLD, REFRESH_NEW = 0x0C0CC0E6, bytes.fromhex('e402 73fb 3346 890e'), 0xE403
# Version screen (hold MARK at power-on): Roland's text routine 0x0C0F112C turns the version number 107 into
# digits by adding '0'. The number itself (0x0C0F1128, also read by the removed test pages) stays 107; only
# the text changes: last digit 7 + 0x29 = '0', middle digit 0 + 0x32 = '2', first digit 1 + 0x32 = '3': 3.20.
# (src/tools/make_patch_data.py reads the release back from these three instructions.)
VERSION_TEXT = ((0x0C0F1142, 0x7030, 0x7029),   # add #48,r0 -> add #41,r0 (ones digit: '7' -> '0')
                (0x0C0F115A, 0x7030, 0x7032),   # add #48,r0 -> add #50,r0 (tens digit: '0' -> '2')
                (0x0C0F116C, 0x7030, 0x7032))   # add #48,r0 -> add #50,r0 (hundreds digit: '1' -> '3')
# More test page methods with no literal pool used from outside, no branch in, one vtable pointer:
# (section, start, end, vtable slot, the same page's `return 0` method). An area made of a page's consecutive
# methods lists all their vtable slots (each method's own; every one is pointed at `return 0`).
EXTRA = (('midi', 0x0C0CDDDC, 0x0C0CDEE4, (0x0C12FD24, 0x0C12FD2C, 0x0C12FD34), 0x0C0CE074),   # CPageTestMidi methods 2..4
         ('led',  0x0C0CD768, 0x0C0CD8FC, (0x0C12F97C, 0x0C12F984, 0x0C12F98C, 0x0C12F994, 0x0C12F99C, 0x0C12F9A4),
          0x0C0CD900),                                                  # CPageTestLED methods 0..5
         # chromatic mode: more methods of the factory test pages (unreachable since test mode is off)
         ('chra', 0x0C0CEE04, 0x0C0CEF44, (0x0C130144, 0x0C13014C), 0x0C0CEF48),   # CPageTestVer methods 4..5
         ('chrb', 0x0C0CD4D0, 0x0C0CD56C, (0x0C12F89C, 0x0C12F8A4, 0x0C12F8AC), 0x0C0CD740),   # CPageTestExtract methods 2..4
         ('chrd', 0x0C0CE0A0, 0x0C0CE3A0, (0x0C12FE0C, 0x0C12FE14, 0x0C12FE1C, 0x0C12FE24, 0x0C12FE2C, 0x0C12FE34),
          0x0C0CE3A4),                                                  # CPageTestMute methods 0..5
         ('chrf', 0x0C0CD17C, 0x0C0CD2C8, (0x0C12F6BC, 0x0C12F6C4, 0x0C12F6CC, 0x0C12F6D4, 0x0C12F6DC, 0x0C12F6E4,
          0x0C12F6EC), 0x0C0CD2C8),                                     # CPageTestBattery methods 0..6
         ('chrg', 0x0C0CE3F8, 0x0C0CE4E0, (0x0C12FEE8, 0x0C12FEF0, 0x0C12FEF8, 0x0C12FF00, 0x0C12FF08, 0x0C12FF10,
          0x0C12FF18), 0x0C0CE4E0),                                     # CPageTestPhones methods 0..6
         ('chri', 0x0C0CDADC, 0x0C0CDBBC, (0x0C12FB34, 0x0C12FB3C, 0x0C12FB44, 0x0C12FB4C, 0x0C12FB54, 0x0C12FB5C,
          0x0C12FB64), 0x0C0CDBBC),                                     # CPageTestMicExt methods 0..6
         ('chrk', 0x0C0CD398, 0x0C0CD3FC, 0x0C12F7B0, 0x0C0CD414),     # CPageTestCompleted method 2
         ('chrl', 0x0C0CEC38, 0x0C0CECEC, (0x0C130124, 0x0C13012C), 0x0C0CEF48),   # CPageTestVer methods 0..1
         ('chrm', 0x0C0CF49C, 0x0C0CF568, (0x0C1302F0, 0x0C1302F8, 0x0C130300, 0x0C130308, 0x0C130310), 0x0C0CF7B8),
                                                                        # CPageTestDevice methods 0..4
         ('chrp', 0x0C0CE720, 0x0C0CE768, 0x0C130044, 0x0C0CE834),     # CPageTestSw method 0
         ('chrq', 0x0C0CD358, 0x0C0CD394, 0x0C12F7A0, 0x0C0CD414),     # CPageTestCompleted method 0
         # larger test page methods whose literal pools the page's earlier methods share; see POOL_SPANS
         ('chrx', 0x0C0CD56C, 0x0C0CD73C, 0x0C12F8B4, 0x0C0CD740),     # CPageTestExtract method 5
         ('chry', 0x0C0CDEE4, 0x0C0CE070, 0x0C12FD3C, 0x0C0CE074),     # CPageTestMidi method 5
         # mute groups: whole runs of test page methods
         ('mutea', 0x0C0CF1BC, 0x0C0CF304, (0x0C1301FC, 0x0C130204, 0x0C13020C, 0x0C130214, 0x0C13021C, 0x0C130224,
          0x0C13022C), 0x0C0CF304),                                     # CPageTestVolume methods 0..6
         ('muteb', 0x0C0CE768, 0x0C0CE834, (0x0C13004C, 0x0C130054, 0x0C13005C, 0x0C130064, 0x0C13006C, 0x0C130074),
          0x0C0CE834),                                                  # CPageTestSw methods 1..6
         # first methods that start right after a literal pool word instead of a nop / rts
         ('chrs', 0x0C0CD474, 0x0C0CD4D0, (0x0C12F88C, 0x0C12F894), 0x0C0CD740),   # CPageTestExtract methods 0..1
         ('chru', 0x0C0CDC20, 0x0C0CDD24, (0x0C12FC20, 0x0C12FC28, 0x0C12FC30, 0x0C12FC38, 0x0C12FC40, 0x0C12FC48,
          0x0C12FC50), 0x0C0CDD24),                                     # CPageTestMicInt methods 0..6
         ('chrv', 0x0C0CD974, 0x0C0CDA6C, (0x0C12FA58, 0x0C12FA60, 0x0C12FA68, 0x0C12FA70, 0x0C12FA78, 0x0C12FA80,
          0x0C12FA88), 0x0C0CDA6C),                                     # CPageTestLine methods 0..6
         # helper functions after the CPageTestSw constructor (0x0C0CE838..0x0C0CE85F, live, kept), called only by
         # CPageTestVer methods; no vtable slot (see HELPER_BLOCKS)
         ('chrw', 0x0C0CE860, 0x0C0CEC34, None, None),
         # mute groups: helper functions called only by CPageTestVolume / CPageTestSw methods (mutea / muteb)
         ('muted', 0x0C0CEFAC, 0x0C0CF1BC, None, None),
         ('mutee', 0x0C0CE548, 0x0C0CE720, None, None),
         # pan: two helper functions of CPageTestDevice method 5 (dev), up to chrm
         ('pand', 0x0C0CF34C, 0x0C0CF49C, None, None),
         # chop mode: CPageTestVer methods 2..3, between chrl and chra; their pool is used by methods 0..1 (chrl)
         ('chopv', 0x0C0CECEC, 0x0C0CEE04, (0x0C130134, 0x0C13013C), 0x0C0CEF48),
         # chop mode: two helper functions called only by CPageTestDevice methods 0..5 (chrm, dev), through literals
         ('chopw', 0x0C0C01CC, 0x0C0C02A8, None, None),
         ('chopm', 0x0C0CDD88, 0x0C0CDDDC, (0x0C12FD14, 0x0C12FD1C), 0x0C0CE074),    # CPageTestMidi methods 0..1
         # chromatic menu: three helpers called only from chrx / chry / midi code (through literals), then three more
         # called only by bsr from chopz's helpers; see HELPER_BLOCKS
         ('chopy', 0x0C0BDA98, 0x0C0BDBC8, None, None),
         # pan's glide: two more helpers called only from chrx / chry code (through literals); see HELPER_BLOCKS
         ('chopz', 0x0C0BDC4C, 0x0C0BDCA0, None, None),
         # chromatic poly: two more helpers called only from areas reclaimed already; see HELPER_BLOCKS
         ('polh', 0x0C0BD794, 0x0C0BD7C4, None, None),
         ('polk', 0x0C0BF7EC, 0x0C0BF800, None, None),
         # chromatic poly: the gaps between the kept pool words of a dead block (POOL_HOLE)
         ('polx1', 0x0C0BD85C, 0x0C0BD988, None, None), ('polx2', 0x0C0BD9B8, 0x0C0BDA98, None, None),
         ('polf1', 0x0C0EFA3C, 0x0C0EFA98, None, None), ('polf2', 0x0C0EFAA4, 0x0C0EFF40, None, None),
         ('polt', 0x0C0C02A8, 0x0C0C042C, None, None))
# Dead code whose literal pools live code still loads from (chromatic poly). Per block: its span, the only branches into
# it (from other reclaimed areas), the only words that point into it (each loaded only from other reclaimed areas), the
# pool words that code outside it loads (they stay byte for byte, checked again after patching like every byte outside
# the planned areas), and the areas in the gaps between them.
# - 0x0C0BD85C..0x0C0BDA97: helpers that end right before chopy, reached only by the bsr at 0x0C0BDAA0 (chopy); 12
#   words of one of its pools (0x0C0BD988..0x0C0BD9B7) are loaded by code before it, which is ours since step 2 (bd764,
#   bd7c4, polh): no word is kept (None) and the pool words are a piece of their own (bdpool).
# - 0x0C0EFA3C..0x0C0EFF3F: the factory test mode's two flash tests (0x0C0EFA3C, 0x0C0EFC50) and flash checksum
#   (0x0C0EFE80) with its two helpers, reached only through the literals 0x0C0C040C / 0x0C0C0410 / 0x0C0C0414, which
#   only chopw's code loads (CPageTestDevice's helpers); the function before it (0x0C0EF9C8..) loads 3 words of its
#   first pool.
# - 0x0C0C02A8..0x0C0C042B, right after chopw: eight helpers of the factory test pages (0x0C0C02A8, 0x0C0C02B4,
#   0x0C0C036C, 0x0C0C0380, 0x0C0C038C, 0x0C0C03A8, 0x0C0C03C4, 0x0C0C03D0) and the literal pool they share with
#   chopw's code (0x0C0C03DC..). Reached only through 33 words in the test pages' own pools, each loaded only from a
#   test page area that is ours; its pool is loaded only by itself and by chopw (keep None: loads from our other areas
#   don't count, and no word is kept).
POOL_HOLES = (((0x0C0BD85C, 0x0C0BDA98), (0x0C0BDAA0,), (), None, ('polx1', 'bdpool', 'polx2')),
              ((0x0C0EFA3C, 0x0C0EFF40), (), (0x0C0C040C, 0x0C0C0410, 0x0C0C0414), ((0x0C0EFA98, 12),), ('polf1', 'polf2')),
              ((0x0C0C02A8, 0x0C0C042C), (),
               (0x0C0CD324, 0x0C0CD338, 0x0C0CD718, 0x0C0CD728, 0x0C0CD950, 0x0C0CD954, 0x0C0CDA94, 0x0C0CDAC4, 0x0C0CDAD4,
                0x0C0CDBE4, 0x0C0CDC08, 0x0C0CDC18, 0x0C0CDD4C, 0x0C0CDD74, 0x0C0CDD80, 0x0C0CE028, 0x0C0CE038, 0x0C0CE2E4,
                0x0C0CE31C, 0x0C0CE328, 0x0C0CE330, 0x0C0CE334, 0x0C0CE3D0, 0x0C0CE3D8, 0x0C0CE508, 0x0C0CE530, 0x0C0CE540,
                0x0C0CE794, 0x0C0CE7F4, 0x0C0CED74, 0x0C0CEDB4, 0x0C0CF220, 0x0C0CF23C), None, ('polt',)))
HOLE_NAMES = tuple(n for *_, names in POOL_HOLES for n in names)
# Helper blocks: (the only branches into the block, the span of test page methods they all come from (no constructor,
# reached only through test vtables), the 4 bytes before the block or None for "after a pool word / rts / nop").
# chrw: from CPageTestVer methods; 4 of them are inside chrl, which is replaced by our code. muted / mutee: from the
# methods that are mutea / chrp + muteb. pand: from CPageTestDevice method 5 (dev), 0x0C0CF3B0 twice, 0x0C0CF3CC ten times.
HELPER_BLOCKS = {'chrw': ((0x0C0CEC9E, 0x0C0CECA8, 0x0C0CECB4, 0x0C0CECB8, 0x0C0CED4C, 0x0C0CEE4C), (0x0C0CEC38, 0x0C0CEF48),
                          bytes.fromhex('0c0b f920')),
                 'muted': ((0x0C0CF1C8, 0x0C0CF290, 0x0C0CF2A0, 0x0C0CF2CC), (0x0C0CF1BC, 0x0C0CF304), None),
                 'mutee': ((0x0C0CE75C, 0x0C0CE80C, 0x0C0CE826), (0x0C0CE720, 0x0C0CE834), None),
                 'pand': ((0x0C0CF550, 0x0C0CF5C8, 0x0C0CF626, 0x0C0CF644, 0x0C0CF662, 0x0C0CF6AE, 0x0C0CF6D2, 0x0C0CF6F6,
                           0x0C0CF71A, 0x0C0CF73E, 0x0C0CF762, 0x0C0CF786, 0x0C0CF7A6), (0x0C0CF49C, DEV_END), None),
                 # chopw: no branch in; called through the literals 0x0C0CF614 (-> 0x0C0C0298, loaded at 0x0C0CF530 in
                 # chrm and 0x0C0CF5B6) and 0x0C0CF61C (-> 0x0C0C01CC, loaded at 0x0C0CF584), both in method 5's head
                 # (cf568 since step 2: the span below is ours whole, the proof as it was)
                 'chopw': ((), (0x0C0CF49C, DEV_END), None, (0x0C0CF614, 0x0C0CF61C)),
                 # chopy: three helpers called only through literals in chrx (0x0C0CD6E0, loaded at 0x0C0CD626) and
                 # chry (0x0C0CDFF4 / 0x0C0CDFF8 / 0x0C0CE044, loaded at 0x0C0CDF64 / 0x0C0CDF38 and 0x0C0CDE40 in midi),
                 # and the three after them (0x0C0BDAF8 / 0x0C0BDB38 / 0x0C0BDB78), called only by the bsr's at
                 # 0x0C0BDC52 / 0x0C0BDC5C / 0x0C0BDC66, in chopz
                 # (chromatic poly: and the one before them, 0x0C0BDA98, called only through the literal 0x0C0CE004 of
                 # CPageTestMidi method 3, loaded at 0x0C0CDECC: midi)
                 'chopy': ((0x0C0BDC52, 0x0C0BDC5C, 0x0C0BDC66), None, None, (0x0C0CD6E0, 0x0C0CDFF4, 0x0C0CDFF8, 0x0C0CE004, 0x0C0CE044)),
                 # chopz: literals in chrx (0x0C0CD6D8, loaded at 0x0C0CD672) and chry (0x0C0CDFE8 / 0x0C0CDFEC, loaded
                 # at 0x0C0CDF96 / 0x0C0CDF72)
                 'chopz': ((), None, None, (0x0C0CD6D8, 0x0C0CDFE8, 0x0C0CDFEC)),
                 # polh: called only by the bsr at 0x0C0BDBA4 (chopy); polk: only through the literal 0x0C0CE7A4 (muteb),
                 # loaded at 0x0C0CE5D6 (mutee)
                 'polh': ((0x0C0BDBA4,), None, None),
                 'polk': ((), None, None, (0x0C0CE7A4,))}
# A 4th item: the only words that may point into the block, literals inside the callers' span loaded only from it.
# Span None: the callers are in areas reclaimed already; each such word, every load of it, and each branch into the
# block lies inside one.
# For these, constant loads into the area are allowed only from inside the span of that page's earlier methods.
# The build checks that each span is dead like the area itself: no branch into it from outside, no pointer into it
# except from a test page vtable, and no load of a test page vtable in it (a constructor, which runs at boot).
POOL_SPANS = {'chrx': (0x0C0CD474, 0x0C0CD56C), 'chry': (0x0C0CDD88, 0x0C0CDEE4),
              # helpers called only by the page's methods (CPageTestVolume: 0x0C0CEFAC, 0x0C0CF030; CPageTestSw:
              # 0x0C0CE548, 0x0C0CE608, then method 0 = chrp)
              'mutea': (0x0C0CEFAC, 0x0C0CF1BC), 'muteb': (0x0C0CE548, 0x0C0CE768),
              # CPageTestVer methods 2..3: their pool serves methods 0..1 (chrl) and the helpers before them (chrw),
              # which methods 4..5 (chra) call too
              'chopv': (0x0C0CE860, 0x0C0CECEC)}
TEST_VTABLES = (0x0C12F6B0, 0x0C12F794, 0x0C1302E4, 0x0C12F880, 0x0C12F970, 0x0C12FA4C, 0x0C12FB28, 0x0C12FC14,
                0x0C12FD08, 0x0C12FE00, 0x0C12FEDC, 0x0C130038, 0x0C130118, 0x0C1301F0)
TEST_VT_AREA = (0x0C12F6B0, 0x0C130330)
# Chromatic mode hooks: pointers through which Roland calls pad start / pad release, and the play page's
# event vtable slot (pointer site, Roland function it held)
REQ_PTR, REQ_FN, REQ_LOAD = 0x0C08948C, 0x0C093D28, 0x0C0892DE   # note handler -> play request (its own literal)
PLAY_PTR, PLAY_FN = 0x0C093F44, 0x0C084974       # play request 0x0C093D28 -> start pad (kind, pad, vel)
REL_PTR, REL_FN = 0x0C093F38, 0x0C084B48         # release request 0x0C093DE4 -> pad released (pad)
PEV_SLOT, PEV_FN = 0x0C12E060, 0x0C0C5384        # CPagePlay vtable: event handler
NOTE_PTR, NOTE_FN = 0x0C08F778, 0x0C089330      # event loop 0x0C08F708 -> note handler (event)
GATE_PTR, GATE_FN, GATE_LOAD = 0x0C0F2784, 0x0C08FD70, 0x0C0F2676   # MIDI receive -> "notes allowed?" (its own literal)
GATE2_PTR, GATE2_LOADS = 0x0C089480, (0x0C08930A, 0x0C08935E)      # note handlers -> the same check, MIDI events only
HOLD_PTR, HOLD_LOAD = 0x0C0F1DD4, 0x0C0F1D5A    # HOLD check 0x0C0F1D50 -> R_GET(38 = GATE, pressed pad) (its own literal)
# HOLD release-all 0x0C0F1E94 (called by page handlers): keeps a held pad only if R_GET(38 = GATE, pad) == 1; its own
# literal, loaded once into r2 and kept in macl (lds r2,macl), called at four sites as sts macl,r1; mov r8,r5; jsr @r1; mov #38,r4
HOLD2_PTR, HOLD2_LOAD, HOLD2_MACL = 0x0C0F1FEC, 0x0C0F1EF4, 0x0C0F1EF8
HOLD2_CALLS = (0x0C0F1F26, 0x0C0F1F8A, 0x0C0F200C, 0x0C0F2074)
# ... and lets go of a latched pad whose bit in 0x0C085074(bank) (pads with a voice playing) is clear: its own literal,
# loaded once (mov.l @(8,r15),r4; jsr @r3), straight to chr_playmask (release-all sets mach / macl only after the call)
PMASK_PTR, PMASK_FN, PMASK_LOAD = 0x0C0F1FE0, 0x0C085074, 0x0C0F1EDE
# Varispeed follows copy / exchange: the file task's job wrappers (commands 12 / 11, 0x0C088BB0 / 0x0C088C6C) call
# Roland's workers through their own literals, each loaded once; the workers take the pads from params 60 / 61
XCOPY_PTR, XCOPY_FN, XCOPY_LOAD = 0x0C088BF8, 0x0C087A64, 0x0C088BD2   # copy worker (0 = done)
XEXCH_PTR, XEXCH_FN, XEXCH_LOAD = 0x0C088CB4, 0x0C087DEC, 0x0C088C8E   # exchange worker (0 = done)
# TIME/BPM LED: modes other than 1..8 (the chromatic menu, mode 9) blink the TIME/BPM button instead of
# turning it off: `mov #0,r5` -> `mov #2,r5` (LED value 2 = blink)
# Step pitch: 1.07 makes a note event of each record a pattern plays (0x0C0BBC28; r8: the record). At a note on, byte 4 of the
# event is a constant nobody reads (movi20 #255,r3); it becomes the record's byte 3 (movu.b @(3,r8),r3), which holds the
# step's pitch (chr_ptnpad). A note off, on the other branch, keeps its 255.
STEP_EV, STEP_EV_OLD, STEP_EV_NEW = 0x0C0BBC54, bytes.fromhex('3f31 0003 0300 00ff a006 0009 0300 00ff'), (0x3381, 0x8003)
LED_BLINK, LED_BLINK_OLD, LED_BLINK_NEW = 0x0C0CBF12, bytes.fromhex('e500 480b e415'), 0xE502
PEN_SLOT, PEN_FN = 0x0C12E050, 0x0C0C5250        # CPagePlay vtable: enter
PREF_SLOT, PREF_FN = 0x0C12E078, 0x0C0C53F4      # CPagePlay vtable: refresh (UI loop, every other tick)
# Pan menu LEDs: CPageSmplEdit (TIME/BPM page) enter and refresh, each of which draws the display and then calls the
# LED routine 0x0C0CBEFC with bsr (out of reach of our areas), so their vtable slots go to pan_enter / refresh_stub
PANE_SLOT, PANE_FN = 0x0C12F404, 0x0C0CBF58      # CPageSmplEdit vtable: enter
PANR_SLOT, PANR_FN = 0x0C12F42C, 0x0C0CC0D8      # CPageSmplEdit vtable: refresh
# Pan of mono pads: Roland's voice start 0x0C0963AC (player, channels, pad, feeder, ...) is called through three
# literals, each loaded only at its call sites; all three go to vstart_stub (a panned mono pad starts with 2 channels)
VSTART_FN = 0x0C0963AC
VSTART_LITS = {0x0C0942A4: (0x0C094046, 0x0C0941D2), 0x0C0945C0: (0x0C09430C, 0x0C0944E0), 0x0C09468C: (0x0C094632,)}
# Chop mode. VT: the factory test pages' read-only data, one block per page in link order: vtable (first two words
# 0, type information pointer), type information of the class and its bases, the page's texts; from CPageTestBattery's
# vtable to the last name of CPageTestDevice's type information. The page objects are built at boot (their
# constructors store the vtable address) and registered in the page table, but a page's vtable is only read when
# the page is shown, and test mode is off (TEST_GATE). Everything else that points into the block is a literal of
# test page code that is already known dead (the areas above).
VT, VT_END = 0x0C12F6B0, 0x0C1303BC
# Diagnostics build (DIAG=1): the recorder (feat/diag.c) and its counters; DIAG.BIN on the card (docs/DEV_NOTES.md
# "Diagnostics"). Never a release. Its identity in the file: the commit, '+' when tracked files differ from it.
DIAG = os.environ.get('DIAG', '') == '1'
def diag_id():
    root = os.path.join(HERE, '..', '..')
    try:
        h = subprocess.run(['git', 'rev-parse', '--short', 'HEAD'], cwd=root, capture_output=True, text=True, check=True).stdout.strip()
        dirty = subprocess.run(['git', 'diff', '--quiet', 'HEAD', '--'], cwd=root).returncode != 0
    except (OSError, subprocess.CalledProcessError):
        return 'nogit'
    return (h + ('+' if dirty else ''))[:15]
# Chromatic poly: the voice slot glue by hand (POL_ASM, stubs.S; the host tests use the C reference in feat/).
# The forward feeders' card read 0x0C0D2A80(handle, buffer, bytes) through their own literal, loaded at three sites
# (refill 0x0C0912C8, first load 0x0C0913A0, buffer 1's load 0x0C091464), r8 = the feeder at each: -> rd_stub (B)
RD_PTR, RD_FN, RD_LOADS = 0x0C091498, 0x0C0D2A80, (0x0C091314, 0x0C0913C8, 0x0C091476)
# The sample task's block-fill drain 0x0C094DF4: its block maker 0x0C096F2C(player) through its literal, loaded only in
# its loop (0x0C094E18) -> fill_stub (test build F), which may leave the drain through its epilogue 0x0C094E5E (these
# bytes: pop r8..r13, gbr, mach, macl, pr, rts / pop r14) with the drain's frame as at the call; the drain's return
# address on that frame tells the main loop's call (bsr at 0x0C095234, so pr = 0x0C095238) from the others
FILL_PTR, FILL_FN, FILL_LOADS = 0x0C09511C, 0x0C096F2C, (0x0C094E18,)
# The reverse classes' reverse read 0x0C0D2AD8 and seek 0x0C0D2DD4 through their own literals, r8 = the feeder at every
# load (refill 0x0C091F48, start 0x0C092074, buffer 1's load 0x0C0921CC, load at a point 0x0C092600): -> rvio_stub
# (test build E3; the seek's r6 is 0 at every load: its n)
RV_READ, RV_SEEK = 0x0C0D2AD8, 0x0C0D2DD4
RV_LITS = {0x0C092184: (RV_READ, (0x0C091F78, 0x0C092090)), 0x0C092440: (RV_READ, (0x0C0921DE,)),
           0x0C09279C: (RV_READ, (0x0C092632,)),
           0x0C092188: (RV_SEEK, (0x0C091F84, 0x0C0920B0, 0x0C092100, 0x0C092144)), 0x0C092794: (RV_SEEK, (0x0C09261A,))}
DRAIN_FN, DRAIN_EXIT, DRAIN_MAIN_CALL = 0x0C094DF4, 0x0C094E5E, 0x0C095234
DRAIN_PROLOGUE = bytes.fromhex('2fe6 4f22 4f12 4f02 4f13 2fd6 2fc6 2fb6 2fa6 2f96 2f86')
DRAIN_EPILOGUE = bytes.fromhex('68f6 69f6 6af6 6bf6 6cf6 6df6 4f17 4f06 4f16 4f26 000b 6ef6')
DRAIN_CALL = (0x0C094E4A, bytes.fromhex('4c0b 0e87 041a 4b0b 34ac'))   # jsr @r12 (unmask); mul; sts; jsr @r11 (the block)
# play_pad 0x0C084974: playns_stub repeats its prologue (these bytes) and goes on at 0x0C0849E2, after its stop of the
# pad's voices, with r8 = the pad's PAD_INFO entry, r9 pad, r10 kind, r13 vel; nothing on the stack but the prologue's
PLAY_PROLOGUE = bytes.fromhex('4f22 4f12 2fd6 2fc6 2fb6 2fa6 2f96 6d63 6a43 6953 2f86')
PLAY_ON, PLAY_ON_CODE = 0x0C0849E2, bytes.fromhex('000b e001 e206 32a0')   # (rts; mov #1,r0 before it) mov #6,r2; cmp/eq r10,r2
# Roland's head buffer close 0x0C08A880 resets the PAD_INFO entry of the buffer's pad through its own literal, loaded
# at its two calls (jsr/n @r3; jsr @r3)
RESET_PTR, RESET_FN, RESET_LOADS = 0x0C08AAE0, 0x0C089BFC, (0x0C08A89A, 0x0C08A8B6)
# erase(pad) 0x0C0954A0 (close the buffer, delete the pad's files) is called by the two delete commands' handlers
# through their own literals, each loaded once, and by nothing else
ERASE_FN, ERASE_LITS = 0x0C0954A0, {0x0C088C58: 0x0C088C28, 0x0C08917C: 0x0C089038}
# the command switch 0x0C08F5B0 calls the MARK command's handler (command 13) through its own literal, loaded once
CMD_PTR, CMD_FN, CMD_LOAD = 0x0C08F78C, 0x0C088D78, 0x0C08F6DA
# the PAD_INFO save 0x0C089DE4 calls its table check 0x0C089C44 with `bsr; nop`; the check's only other caller is the
# PAD_INFO load (0x0C08A4E0), which is left alone
REVAL_SITE, REVAL_OLD, REVAL_FN = 0x0C089E1A, bytes.fromhex('bf13 0009'), 0x0C089C44
# Roland's heap is [end of .bss 0x0CE33C54, kernel pool 0x0CFA0000), its bounds in two words read only by the
# allocator 0x0C0EFF70's first-call set-up (0x0C0EFF9E); it hands out blocks from the top down. Chop mode's slots and
# pan's glide state, the speed and pan tables and the resampler state take CHOPRAM_LEN bytes from its bottom (link.ld
# region chopram) by raising the start word: both builds.
# The FAT driver's open 0x0C0D6B74 asks its open-file table for the file (0x0C0DB59C) through its own literal, loaded
# once (mov.l; ..; jsr @r3), and fails with -5 if it is found; the lookup's three other callers have their own
# literals and are left alone. Build B: -> isopen_stub (chop mode's slices open the source's file once each).
OPEN_PTR, OPEN_FN, OPEN_LOAD = 0x0C0D6D68, 0x0C0DB59C, 0x0C0D6CC4
OPEN_FN_LITS = [0x0C0D64BC, 0x0C0D6D68, 0x0C0D9AB4, 0x0C0D9F08]
# The copy worker 0x0C087A64..0x0C087DEB names its files after the pads with 0x0C0953FC(buf, pad), through its own
# literal (three loads, all in the worker; the function's other literals belong to other code and are left alone).
# Build B: -> path_stub (a slice's pad names its source's file while it is copied).
PATH_PTR, PATH_FN, PATH_LOADS = 0x0C087D68, 0x0C0953FC, [0x0C087A92, 0x0C087A9C, 0x0C087BBA]
# Backups (DEV_NOTES "Backups"): the backup name filter 0x0C08104C compares with strcmp through its own literal; the
# backup page (UI task, Roland's tick loop off) calls Backup Save / Load through literals of its own (slot, callback)
BKCMP_PTR, BKCMP_FN, BKCMP_LOADS = 0x0C081138, 0x0C0F2F4C, (0x0C081052, 0x0C081062)
BKSAVE_PTR, BKSAVE_FN, BKSAVE_LOAD = 0x0C0C182C, 0x0C08135C, 0x0C0C160E
BKLOAD_PTR, BKLOAD_FN, BKLOAD_LOAD = 0x0C0C121C, 0x0C0821DC, 0x0C0C11C0
# Chromatic notes in patterns (DEV_NOTES): the pattern recorder's input 0x0C0B9248 is called through one literal (by
# 0x0C0B9A6C, with its own copy of the event); its filter 0x0C0B8D2C maps a note to a pad through its own literal
PTNREC_PTR, PTNREC_FN, PTNREC_LOAD = 0x0C0B9D44, 0x0C0B9248, 0x0C0B9A80
PTNMAP_PTR, PTNMAP_FN, PTNMAP_LOAD = 0x0C0B8E80, 0x0C0F1610, 0x0C0B8D52
# Roland's pad light 0x0C095348(pad, on): its two callers, each through a literal of its own: the voice stop 0x0C084400
# (off) and play_pad 0x0C084974 (on)
PADLED_FN, PADLED_LITS = 0x0C095348, {0x0C08452C: 0x0C0844DE, 0x0C084D2C: 0x0C084B2A}
# The pages draw the pad lights from the playing pads' mask of the bank shown, 0x0C085220, which five of their
# functions reach through one wrapper (0x0C09031C) and its literal
LEDMASK_PTR, LEDMASK_FN, LEDMASK_LOAD = 0x0C090570, 0x0C085220, 0x0C09031E
# Chromatic poly while sampling (v2.40 test build C): play_pad's literal of Roland's getter 0x0C08F4F4 (the sampler
# mode word 0x0CC1CB6C), loaded at 0x0C084A20 (play_pad: while sampling, a pad with a voice playing is refused via
# 0x0C08464C) and 0x0C084940 (0x0C08492C, read only). The getter's other pool word 0x0C08F4B8 stays Roland's.
SMPMODE_PTR, SMPMODE_FN, SMPMODE_LOADS = 0x0C084A44, 0x0C08F4F4, (0x0C084A20, 0x0C084940)
# EXT SOURCE while resampling (v2.40 test build F): the EXT SOURCE handler 0x0C0F194C's literal of Roland's "the
# sampler's source is resampling" 0x0C08FD60, loaded at 0x0C0F1996 only (0x0C08FD60's other pool word 0x0C08F4B0,
# loaded at 0x0C08F378, stays Roland's).
EXTOK_PTR, EXTOK_FN, EXTOK_LOAD = 0x0C0F1ABC, 0x0C08FD60, 0x0C0F1996
# 404Next: the same handler's literal of Roland's "does the page shown let this kind play" 0x0C0BDD28 (panel presses only)
EXTPG_PTR, EXTPG_FN, EXTPG_LOAD = 0x0C0F1AC0, 0x0C0BDD28, 0x0C0F19A4
# A pattern's stop (v2.41): the sequencer posts command 8 (kind 2) to the sample task (0x0C08FE04), whose handler
# 0x0C088D40 calls Roland's stop of the pads of one kind 0x0C083F3C through its own literal, loaded at 0x0C088D4A only
KSTOP_PTR, KSTOP_FN, KSTOP_LOAD = 0x0C088D70, 0x0C083F3C, 0x0C088D4A
# Erasing a pattern's notes (DEV_NOTES "Erasing chromatic notes and slices from a pattern"): the record page's command to
# the sequencer 0x0C0B9B08 turns a held pad into a channel and note with 0x0C0F1658 through its own literal (the panel's
# pad press 0x0C0F1738 has another, 0x0C0F190C, left alone)
PTNERA_PTR, PTNERA_FN, PTNERA_LOAD = 0x0C0B9D24, 0x0C0F1658, 0x0C0B9B9E
# The octave on the pattern record page: its event, refresh and message methods, each reached only through its vtable slot
REC_SLOT, REC_FN = 0x0C12EF40, 0x0C0C9064
RECREF_SLOT, RECREF_FN = 0x0C12EF58, 0x0C0C91C4
RECMSG_SLOT, RECMSG_FN = 0x0C12EF50, 0x0C0C90E0
# Patterns while resampling (DEV_NOTES): the resampling page's event method and three of the pattern page's methods
# (event, MIDI start / stop, message), each reached only through its vtable slot; Roland's "sampler idle" check
# 0x0C08FD50, asked by the UI's pattern start 0x0C0B9AC0 (its own literal) and by the MIDI sync start / continue
# callbacks 0x0C0B2760 / 0x0C0B27A8 (one literal)
RSMEV_SLOT, RSMEV_FN = 0x0C12F28C, 0x0C0CAF40
RSMREF_SLOT, RSMREF_FN = 0x0C12F2A4, 0x0C0CB158    # (v2.40 test build G) the resampling page's refresh (vtable +52)
PTNEV_SLOT, PTNEV_FN = 0x0C12EFFC, 0x0C0C9C9C
PTNMIDI_SLOT, PTNMIDI_FN = 0x0C12F004, 0x0C0C9CD0
PTNMSG_SLOT, PTNMSG_FN = 0x0C12F00C, 0x0C0C9D18
IDLE_FN, IDLEUI_PTR, IDLEUI_LOAD, IDLESEQ_PTR, IDLESEQ_LOADS = 0x0C08FD50, 0x0C0B9D28, 0x0C0B9AC2, 0x0C0B2948, (0x0C0B2766, 0x0C0B27AE)
HEAP_LO, HEAP_HI = 0x0C138F50, 0x0CFA0000
HEAP_LOADS = [(0x0C0EFF9E, 0x0C0F0124), (0x0C0EFFA2, 0x0C0F0128)]  # (load, literal) of the start / limit word's address
CHOPRAM, CHOPRAM_LEN = 0x0CE33C54, 0x1000
# 404Next: the extension loaded from the card (ext.c, ext.h, browser/) runs in EXTRAM_LEN more bytes taken
# from the heap's bottom, right after CHOPRAM (docs/adr/0004-load-the-sample-browser-from-the-card.md).
# Its first EXT_MAX bytes are the extension file's (the browser and the host); after it come the plugins the host loads
# (plugin.h, browser/host.c), each at its own place: folder, file, base, length (docs/adr/0009-plugins-on-the-card.md).
EXTRAM, EXTRAM_LEN, EXT_MAX = CHOPRAM + CHOPRAM_LEN, 0x33000, 0x4000
PLUGINS = (('sidechain', 'SIDECHN.PLG', 0x0CE38C54, 0x1000),
           ('steps', 'STEPS.PLG', 0x0CE39C54, 0x4000),
           ('drums', 'DRUMS.PLG', 0x0CE3DC54, 0x1BC00),
           ('render', 'RENDER.PLG', 0x0CE59854, 0x2400),
           ('generator', 'GENERATE.PLG', 0x0CE5BC54, 0x6000),
           ('convert', 'CONVERT.PLG', 0x0CE61C54, 0x2000),
           ('trim', 'TRIM.PLG', 0x0CE63C54, 0x4000))
# 404Next 3.10, live resample: four rules of 1.07's resampling changed in place, no code added (docs/plans/
# pattern-render-milestone.md, L1; ADR 0008). Each entry is (address, our halfword). The stock halfwords are checked
# through LIVE_OLD_SHA, a digest, so none of Roland's bytes are written here.
LIVE_RESAMPLE = (
    # Voices: the record start's reservation parks 0 voices (mov #0,r4 / mov #0,r6): all 12 play while recording.
    # Shared with line-in sampling, which gets 12 voices too.
    (0x0C084EFE, 0xE400), (0x0C084F16, 0xE600),
    # The arm no longer stops the sequencer (nop for its jsr/n); line-in sampling still stops it on its own page.
    (0x0C09003A, 0x0009),
    # The note handler no longer drops every event while the recorder waits (mode 1): bra to its normal path, where
    # the page shown decides (line-in's page keeps its pads silent).
    (0x0C08934C, 0xA000),
    # The resample page's final REC asks the sample task to start at once, request(2) as line-in's does, instead of
    # waiting for the next event: mov.l <request>,r3 (its own literal 0x0C0CAB40); nop; jsr @r3; mov #2,r4.
    (0x0C0CA9E4, 0xD356), (0x0C0CA9E6, 0x0009), (0x0C0CA9E8, 0x430B), (0x0C0CA9EA, 0xE402),
    # The resample page's "may this event sound?" method (vtable +60): 3 (all but pads) while choosing the destination
    # (states 1 and 2), 0 (all) otherwise. mov.l @(8,r4),r3; add #-1,r3; mov #2,r2; cmp/hi r3,r2; movt r0;
    # neg r0,r0; rts; and #3,r0.
    (0x0C0CB170, 0x5342), (0x0C0CB172, 0x73FF), (0x0C0CB174, 0xE202), (0x0C0CB176, 0x3236),
    (0x0C0CB178, 0x0029), (0x0C0CB17A, 0x600B), (0x0C0CB17C, 0x000B), (0x0C0CB17E, 0xC903),
)
LIVE_OLD_SHA = '35117c48d01ad5d3'                    # first 16 hex digits of SHA-256 over the stock halfwords, in order
LIVE_REQ_LIT, LIVE_REQ_FN = 0x0C0CAB40, 0x0C0929D4   # the resample page's literal of request(n)
LIVE_METHOD = (0x0C0CB170, 0x0C0CB180)               # the rewritten method: reached only through its vtable slot
LIVE_REC = (0x0C0CA9E4, 0x0C0CA9EC)                  # the rewritten call

# Pieces reclaimed in the restructure's step 2 (N1 places code and data in some, NEW_USED / FILL): Roland code that lost its last reference
# when the pieces above were taken, the debug dump's texts, and the tables only the reclaimed effects method read.
# (name, start, end, code / rodata, what it is). Their proofs: dead_code() / dead_data() in build().
NEW = (('bd764', 0x0C0BD764, 0x0C0BD794, 'code', 'a function called only by the bsr at 0x0C0BDBF4 (bdbc8)'),
       ('bd7c4', 0x0C0BD7C4, 0x0C0BD834, 'code', 'two functions, no reference but the first falling into the second'),
       ('bdpool', 0x0C0BD988, 0x0C0BD9B8, 'code', '12 pool words of the dead block 0x0C0BD85C.., loaded only by bd764 / bd7c4 / polh'),
       ('bdbc8', 0x0C0BDBC8, 0x0C0BDC4C, 'code', 'a function between chopy and chopz, no reference'),
       ('be258', 0x0C0BE258, 0x0C0BE38C, 'code', "three functions reached only from bdbc8's pool and be510"),
       ('be404', 0x0C0BE404, 0x0C0BE42C, 'code', 'a function called only from be510'),
       ('be510', 0x0C0BE510, 0x0C0BE590, 'code', "two functions reached only through bdbc8's pool"),
       ('bffa0', 0x0C0BFFA0, 0x0C0BFFBC, 'code', "two functions, the first pointed to only from cf568's pool"),
       ('cd3fc', 0x0C0CD3FC, 0x0C0CD418, 'code', 'CPageTestCompleted: the function after method 2 (chrk), no reference'),
       ('cf568', DEV_METHOD, DEV, 'code', "CPageTestDevice method 5's head and the pool chrm / chopw / dev load"),
       # effects driver functions with no reference anywhere in the stock image either (deadclosure.py; read 2026-12-09:
       # three functions calling 0x0C0A55CC / 0x0C0A55F8 / 0x0C0A5598, plain prologues, their pools after them, shared
       # with live code and untouched); the function between them (0x0C0AA794) is live
       ('aa5f0', 0x0C0AA5F0, 0x0C0AA794, 'code', 'three unreferenced effects driver functions'),
       ('aa7a8', 0x0C0AA7A8, 0x0C0AA7C0, 'code', 'an unreferenced effects driver function'),
       # N1 (read 2026-12-12): seven "return a constant" functions beside live ones of their kind, referenced only by
       # bdpool's words (loaded only by bd764 / bd7c4)
       ('f11a0', 0x0C0F11A0, 0x0C0F11C0, 'code', 'seven constant functions pointed to only from bdpool'),
       ('dumpfmt', 0x0C0F57F4, 0x0C0F581C, 'rodata', "the debug dump's two file name formats"),
       # N1: the bank letters "A".."J" (2 B each) and the table of pointers to them, read only by the debug dump (its
       # pool word 0x0C08A134); the 4 bytes after the letters (0x0C0F5830) are live
       ('dumpabc', 0x0C0F581C, 0x0C0F5830, 'rodata', "the debug dump's bank letters"),
       ('tab131', 0x0C131BA8, 0x0C131BD0, 'rodata', "the debug dump's pointers to the bank letters"),
       # N1: a 40 B table and copies of the backup folder strings, pointed to only from bdpool / bdbc8 (the backup code
       # uses its own copies at 0x0C12D2D0..)
       ('bkstr', 0x0C12D220, 0x0C12D2C0, 'rodata', 'a table and backup folder strings only dead code used'),
       ('dumptxt', 0x0C0F5834, 0x0C0F5A28, 'rodata', "the debug dump's texts"),
       ('fxtab', 0x0C129188, 0x0C1299EC, 'rodata', 'eleven tables only the reclaimed effects method (wsp) read'))
CHR_DATA = ('chrk', 'chrg')                      # areas holding only chromatic tables, texts and state (no code)

# ---- Patch sites: one row each, read by the generic checks and patches in build() (and printed into DEVELOPMENT.md by
# --sites). Fields: name; kind (literal: a pool word Roland's code loads and calls through; slot: a vtable slot;
# word: a data word; bsr; insn: one instruction; move: a literal moved and its load retargeted; code: bytes replaced);
# sites: {address: its exact pc-relative load sites, or None: not checked}; stock: the value there now; to: the stub
# (symbol) or value written; feature; why: why it can't run before the card update check (DEV_NOTES "Power-on order":
# everything of ours must run after it, or be harmless before it). Optional: at: bytes expected at each load site
# ((offset, hex) or (0, 'movl'); a dict per load site), only: the stock value is held by these aligned words and no
# others (True: the sites), nobranch: no branch to stock + (lo, hi), check: (function of the stock image, message),
# planned (default True): among the planned entries the pointer checks after patching accept, ctx: (offset, hex) the
# stock bytes around an insn, old / new: an insn's halfwords or a move's ops and literals.
def _hold2(img):          # release-all: its literal is loaded once into r2, kept in macl, called at four sites
    return img[HOLD2_MACL - BASE:HOLD2_MACL - BASE + 2] == bytes.fromhex('421a') and \
        all(img[a - BASE:a - BASE + 8] == bytes.fromhex('011a 6583 410b e426') for a in HOLD2_CALLS)
def _drain(img):          # the drain's frame (pr 36 bytes above r15 at the call), its epilogue, the main loop's bsr to it
    bsr = (img[DRAIN_MAIN_CALL - BASE] << 8) | img[DRAIN_MAIN_CALL - BASE + 1]
    d = bsr & 0xFFF; d = d - 0x1000 if d & 0x800 else d
    return img[DRAIN_FN - BASE:DRAIN_FN - BASE + len(DRAIN_PROLOGUE)] == DRAIN_PROLOGUE and \
        img[DRAIN_EXIT - BASE:DRAIN_EXIT - BASE + len(DRAIN_EPILOGUE)] == DRAIN_EPILOGUE and \
        img[DRAIN_CALL[0] - BASE:DRAIN_CALL[0] - BASE + len(DRAIN_CALL[1])] == DRAIN_CALL[1] and \
        bsr >> 12 == 0xB and DRAIN_MAIN_CALL + 4 + 2 * d == DRAIN_FN and \
        img[DRAIN_MAIN_CALL - BASE + 2:DRAIN_MAIN_CALL - BASE + 4] == bytes.fromhex('0009')
def _seek_r6(img):        # each reverse seek call: mov #0,r7 and mov r7,r6 nearby (rvio_stub: n = 0)
    return all(bytes.fromhex('e700') in near and bytes.fromhex('6673') in near
               for lit in (0x0C092188, 0x0C092794) for a, _ in const_loads_into(img, lit, lit + 4, [])
               for near in [[img[x - BASE:x - BASE + 2] for x in range(a - 6, a + 10, 2)]])
def _play_on(img):        # play_pad's prologue and where playns_stub goes on
    return img[PLAY_FN - BASE:PLAY_FN - BASE + len(PLAY_PROLOGUE)] == PLAY_PROLOGUE and \
        img[PLAY_ON - BASE - 4:PLAY_ON - BASE + 4] == PLAY_ON_CODE
def _reval(img):          # the bsr alone; its target's only other caller is the PAD_INFO load; no pointer to it
    return not branches_into(img, REVAL_SITE + 2, REVAL_SITE + 4) and \
        sorted(int(a, 16) for a, _ in branches_into(img, REVAL_FN - 2, REVAL_FN + 2)) == [REVAL_SITE, 0x0C08A4E0] and \
        not [i for i in range(0, len(img) - 3, 4) if struct.unpack('>I', img[i:i + 4])[0] == REVAL_FN]
def _first_page(img):     # the test mode's first page is reached only from the gated boot path
    return [i for i in range(0, len(img) - 3, 4) if struct.unpack('>I', img[i:i + 4])[0] == 0x0C0BFC40] == [0x0C0D1978 - BASE]
def _path_loads(img):     # the copy worker's own literal: all its loads are inside the worker
    return all(XCOPY_FN <= a < XEXCH_FN for a, _ in const_loads_into(img, PATH_PTR, PATH_PTR + 4, []))
def _heap(img):           # the heap's bounds: two words read only by the allocator's first-call set-up
    return u32(img, HEAP_LO + 4) == HEAP_HI and not const_loads_into(img, HEAP_LO, HEAP_LO + 8, []) and \
        sorted(const_loads_into_value(img, HEAP_LO) + const_loads_into_value(img, HEAP_LO + 4)) == HEAP_LOADS and \
        [BASE + i for i in range(0, len(img) - 3, 2) if struct.unpack('>I', img[i:i + 4])[0] in (HEAP_LO, HEAP_LO + 4)] == \
        [t for _, t in HEAP_LOADS]
def _version(img):
    return img[0x0C0F1128 - BASE:0x0C0F1128 - BASE + 2] == bytes.fromhex('e06b')
def _disp(img):           # nothing branches into the trampoline's body or loads from it
    return not branches_into(img, DISP + 2, DISP + 12) and not const_loads_into(img, DISP, DISP + 12, [])

UI = 'UI task (page methods): started by the start task only after the update check (event 0x8000)'
SMP = 'sample task: waits for the start task\'s event 0x8000, after the update check'
UNTRACED = 'task not traced; '
def H(name, kind, sites, stock, to, feature, why, **kw):
    return dict(name=name, kind=kind, sites=sites, stock=stock, to=to, feature=feature, why=why, **kw)
HOOKS = (
    # ---- core: the entries every feature hangs on
    H('PAD_INFO load', 'literal', {LOAD_PTR: None}, LOAD_FN, 'load_stub', 'core',
      UNTRACED + 'load_stub stores one byte (vari_need_load = 2), then Roland\'s load', only=True, planned=False),
    H('100 ms tick', 'literal', {TICK_PTR: None}, TICK_FN, 'tick_stub', 'core',
      'tick task, not gated: chop_tick returns at once until the first page is shown (a compare and a byte store before)',
      only=True, planned=False),
    H('debug dump callers', 'literal', {a: None for a in DUMP_LITS}, DUMP, 'dump_ok', 'core',
      UI + '; `return 1`', planned=False),
    H('TIME/BPM page event', 'slot', {VT_SLOT: None}, VT_OLD, 'ev_stub', 'vari', UI, planned=False),
    H('TIME/BPM page display', 'code', {DISP: None}, DISP_OLD, 'disp_stub', 'vari', UI, check=(_disp, 'display trampoline')),
    H('fill (forward)', 'slot', {a: None for a in FILL_SLOTS_FWD}, FILL_FWD, 'fill_fwd', 'vari', SMP, planned=False),
    H('fill (reverse)', 'slot', {a: None for a in FILL_SLOTS_REV}, FILL_REV, 'fill_rev', 'vari', SMP, planned=False),
    H('PAD_INFO save literal 1', 'move', {LIT_MOVES[0][0]: None}, LIT_MOVES[0][1], None, 'core',
      'not a hook: Roland\'s own constant, moved out of the reclaimed dump', old=LIT_MOVES[0]),
    H('PAD_INFO save literal 2', 'move', {LIT_MOVES[1][0]: None}, LIT_MOVES[1][1], None, 'core',
      'not a hook: Roland\'s own constant, moved out of the reclaimed dump', old=LIT_MOVES[1]),
    H('test mode gate', 'insn', {TEST_GATE: None}, None, TEST_GATE_NEW, 'core',
      'the UI start\'s gate, after its wait for event 0x8000: a constant instead of a register', ctx=(-2, TEST_GATE_OLD),
      check=(_first_page, 'test-mode first page is reachable from elsewhere')),
    H('version text (ones)', 'insn', {VERSION_TEXT[0][0]: None}, VERSION_TEXT[0][1], VERSION_TEXT[0][2], 'core',
      'digits of a text: no code of ours runs', check=(_version, 'version number 107')),
    H('version text (tens)', 'insn', {VERSION_TEXT[1][0]: None}, VERSION_TEXT[1][1], VERSION_TEXT[1][2], 'core',
      'digits of a text: no code of ours runs'),
    H('version text (hundreds)', 'insn', {VERSION_TEXT[2][0]: None}, VERSION_TEXT[2][1], VERSION_TEXT[2][2], 'core',
      'digits of a text: no code of ours runs'),
    H('heap start', 'word', {HEAP_LO: None}, CHOPRAM, EXTRAM + EXTRAM_LEN, 'core',
      'read by the allocator\'s first call; the 4 KB below it are ours and cleared only by the tick past the UI guard',
      check=(_heap, 'heap bounds')),
    # ---- varispeed
    H('TIME/BPM LED range', 'insn', {LED_RANGE: None}, None, LED_RANGE_NEW, 'vari', UI, ctx=(0, LED_RANGE_OLD)),
    H('TIME/BPM refresh range', 'insn', {REFRESH_RANGE: None}, None, REFRESH_NEW, 'vari', UI,
      ctx=(-2, bytes.fromhex('5381') + REFRESH_OLD)),
    H('pad copy worker', 'literal', {XCOPY_PTR: (XCOPY_LOAD,)}, XCOPY_FN, 'xcopy_stub', 'vari',
      'file task, on a copy the UI starts', at=((2, '434b'),), only=True),
    H('pad exchange worker', 'literal', {XEXCH_PTR: (XEXCH_LOAD,)}, XEXCH_FN, 'xexch_stub', 'vari',
      'file task, on an exchange the UI starts', at=((2, '434b'),), only=True),
    # ---- chromatic mode
    H('play request', 'literal', {REQ_PTR: (REQ_LOAD,)}, REQ_FN, 'req_stub', 'chroma',
      UNTRACED + 'note handler; chromatic tables are 0 until loaded (no bank on)'),
    H('pad start', 'literal', {PLAY_PTR: None}, PLAY_FN, 'play_stub', 'chroma',
      'chr_play starts no voice before chr_st.ram (set by the first tick past the UI guard)', only=True,
      check=(_play_on, 'play_pad prologue / where playns_stub goes on')),
    H('pad release', 'literal', {REL_PTR: None}, REL_FN, 'rel_stub', 'chroma',
      UNTRACED + 'a release finds no key sounding before the first note', only=True),
    H('play page event', 'slot', {PEV_SLOT: None}, PEV_FN, 'pev_stub', 'chroma', UI, only=True),
    H('note handler', 'literal', {NOTE_PTR: None}, NOTE_FN, 'note_stub', 'chroma',
      UNTRACED + 'event loop\'s note handler; chromatic tables are 0 until loaded', only=True),
    H('MIDI gate (receiver)', 'literal', {GATE_PTR: (GATE_LOAD,)}, GATE_FN, 'gate_stub', 'chroma',
      UNTRACED + 'reads tables, then Roland\'s gate', at=((2, '434b'),)),
    H('MIDI gate (note handlers)', 'literal', {GATE2_PTR: GATE2_LOADS}, GATE_FN, 'gate2_stub', 'chroma',
      UNTRACED + 'reads tables, then Roland\'s gate', at=((2, '434b'),)),
    H('HOLD GATE lookup', 'literal', {HOLD_PTR: (HOLD_LOAD,)}, 0x0C082B34, 'hold_stub', 'chroma', UI,
      at=((4, '430b e426'),)),
    H('HOLD release-all GATE lookup', 'literal', {HOLD2_PTR: (HOLD2_LOAD,)}, 0x0C082B34, 'hold_stub', 'chroma', UI,
      at=((0, 'd2'),), check=(_hold2, 'HOLD release-all GATE literal')),
    H('HOLD release-all playing pads', 'literal', {PMASK_PTR: (PMASK_LOAD,)}, PMASK_FN, 'chr_playmask', 'chroma', UI,
      at=((0, 'd3'), (2, '54f2 430b'), (16, '420a'))),
    H('TIME/BPM LED blink', 'insn', {LED_BLINK: None}, None, LED_BLINK_NEW, 'chroma', UI, ctx=(0, LED_BLINK_OLD)),
    H('pattern note event (1)', 'insn', {STEP_EV: None}, None, STEP_EV_NEW[0], 'chroma',
      'an instruction for one of the same kind: no code of ours runs', ctx=(-4, STEP_EV_OLD),
      check=(lambda img: not branches_into(img, STEP_EV, STEP_EV + 4), 'something branches to the event\'s byte 4')),
    H('pattern note event (2)', 'insn', {STEP_EV + 2: None}, None, STEP_EV_NEW[1], 'chroma',
      'an instruction for one of the same kind: no code of ours runs', ctx=(-6, STEP_EV_OLD)),
    H('play page enter', 'slot', {PEN_SLOT: None}, PEN_FN, 'pen_stub', 'chroma', UI, only=True),
    H('play page refresh', 'slot', {PREF_SLOT: None}, PREF_FN, 'pref_stub', 'chroma', UI, only=True),
    # ---- pan
    H('TIME/BPM page enter', 'slot', {PANE_SLOT: None}, PANE_FN, 'pan_enter_stub', 'pan', UI, only=True),
    H('TIME/BPM page refresh', 'slot', {PANR_SLOT: None}, PANR_FN, 'pan_refresh_stub', 'pan', UI, only=True),
    H('voice start', 'literal', dict(VSTART_LITS), VSTART_FN, 'vstart_stub', 'pan', SMP, only=True, nobranch=(0, 2)),
    # ---- chromatic poly
    H('forward card read', 'literal', {RD_PTR: RD_LOADS}, RD_FN, 'rd_stub', 'poly', SMP, at=((0, 'movl'),)),
    H('block maker', 'literal', {FILL_PTR: FILL_LOADS}, FILL_FN, 'fill_stub', 'poly', SMP,
      check=(_drain, 'the block-fill drain\'s frame, epilogue and main loop call')),
    H('reverse read', 'literal', {lit: ld for lit, (fn, ld) in RV_LITS.items() if fn == RV_READ}, RV_READ, 'rvio_stub',
      'poly', SMP, at=((0, 'movl'),)),
    H('reverse seek', 'literal', {lit: ld for lit, (fn, ld) in RV_LITS.items() if fn == RV_SEEK}, RV_SEEK, 'rvio_stub',
      'poly', SMP, at=((0, 'movl'),), check=(_seek_r6, 'reverse seek: r6 = 0')),
    # ---- chop mode
    H('head buffer close: entry reset', 'literal', {RESET_PTR: RESET_LOADS}, RESET_FN, 'reset_stub', 'chop', SMP,
      at={RESET_LOADS[0]: ((6, '434b'),), RESET_LOADS[1]: ((6, '430b'),)}),
    H('delete: erase', 'literal', {lit: (site,) for lit, site in ERASE_LITS.items()}, ERASE_FN, 'erase_stub', 'chop',
      SMP, only=True, nobranch=(-2, 2)),
    H('MARK command handler', 'literal', {CMD_PTR: (CMD_LOAD,)}, CMD_FN, 'cmd_stub', 'chop', SMP, at=((2, '434b'),),
      only=True, nobranch=(-2, 2)),
    H('PAD_INFO save: table check', 'bsr', {REVAL_SITE: None}, REVAL_OLD, 'reval_stub', 'chop',
      UNTRACED + 'PAD_INFO save; chop_repoint does nothing while no slot is ready (chop_st: 0 in the image)',
      check=(_reval, 'PAD_INFO table check call')),
    H('FAT open: open-file lookup', 'literal', {OPEN_PTR: (OPEN_LOAD,)}, OPEN_FN, 'isopen_stub', 'chop',
      'may run before it (any file open; the updater\'s not ruled out): Roland\'s answer unless chop_st.guard, which is 0 '
      'in the image and set only in the sample task', at=((6, '430b'),), only=tuple(OPEN_FN_LITS), nobranch=(-2, 2)),
    H('copy worker: file name', 'literal', {PATH_PTR: tuple(PATH_LOADS)}, PATH_FN, 'path_stub', 'chop',
      'file task, on a copy the UI starts', at=((0, 'd3'),), check=(_path_loads, 'the copy worker\'s file name literal')),
    # ---- backups
    H('backup name filter: strcmp', 'literal', {BKCMP_PTR: BKCMP_LOADS}, BKCMP_FN, 'bk_stub', 'backup',
      UI + '; the backup page (Save\'s file list, Load\'s space check)', at=((4, '430b'),), only=True),
    H('Backup Save', 'literal', {BKSAVE_PTR: (BKSAVE_LOAD,)}, BKSAVE_FN, 'bks_stub', 'backup',
      UI + '; the backup page, with the tick loop off', at=((4, '434b'),), only=True),
    H('Backup Load', 'literal', {BKLOAD_PTR: (BKLOAD_LOAD,)}, BKLOAD_FN, 'bkl_stub', 'backup',
      UI + '; the backup page, with the tick loop off', at=((4, '434b'),), only=True),
    # ---- chromatic notes in patterns
    H('pattern recorder: input', 'literal', {PTNREC_PTR: (PTNREC_LOAD,)}, PTNREC_FN, 'ptnrec_stub', 'chroma',
      UNTRACED + 'only while a pattern is recorded; chromatic tables are 0 until loaded (the event untouched)',
      at=((2, '430b'), (4, '64f3')), only=True),
    H('pad light', 'literal', {lit: (site,) for lit, site in PADLED_LITS.items()}, PADLED_FN, 'padled_stub', 'chroma',
      UNTRACED + 'a pad starting or stopped; chromatic tables are 0 until loaded (Roland\'s call as it is)',
      at={0x0C0844DE: ((4, '430b'), (6, 'e500')), 0x0C084B2A: ((4, '430b'), (6, 'e501'))}, only=True),
    H('pad lights: playing pads of the bank shown', 'literal', {LEDMASK_PTR: (LEDMASK_LOAD,)}, LEDMASK_FN,
      'ledmask_stub', 'chroma', UI + '; chromatic tables are 0 until loaded (Roland\'s mask as it is)',
      at=((2, '434b'), (4, '4f26')), only=True),
    H('pattern recorder: note to pad', 'literal', {PTNMAP_PTR: (PTNMAP_LOAD,)}, PTNMAP_FN, 'ptnmap_stub', 'chroma',
      UNTRACED + 'only while a pattern is recorded; chromatic tables are 0 until loaded (Roland\'s answer)',
      at=((2, '434b'), (4, '6403'))),
    # ---- patterns while resampling (chr_st.rsp: 0 in the image, so each is Roland's until the resampling page sets it)
    H('resampling page event', 'slot', {RSMEV_SLOT: None}, RSMEV_FN, 'rsmev_stub', 'resmp', UI, only=True),
    H('pattern page event', 'slot', {PTNEV_SLOT: None}, PTNEV_FN, 'ptnev_stub', 'resmp', UI, only=True),
    H('pattern page MIDI start / stop', 'slot', {PTNMIDI_SLOT: None}, PTNMIDI_FN, 'ptnmidi_stub', 'resmp', UI, only=True),
    H('pattern page message', 'slot', {PTNMSG_SLOT: None}, PTNMSG_FN, 'ptnmsg_stub', 'resmp', UI, only=True),
    H('pattern start: sampler idle', 'literal', {IDLEUI_PTR: (IDLEUI_LOAD,)}, IDLE_FN, 'idleui_stub', 'resmp',
      UI + '; Roland\'s answer while chr_st.rsp is 0', at=((2, '434b'), (4, '2008'))),
    H('MIDI sync start / continue: sampler idle', 'literal', {IDLESEQ_PTR: IDLESEQ_LOADS}, IDLE_FN, 'idleseq_stub',
      'resmp', UNTRACED + 'reads one byte (0 in the image), then Roland\'s answer', at=((2, '434b'), (4, '2008')),
      only=(IDLEUI_PTR, IDLESEQ_PTR)),
    H('play_pad: sampler mode (busy-pad refusal)', 'literal', {SMPMODE_PTR: SMPMODE_LOADS}, SMPMODE_FN, 'smpmode_stub',
      'chroma', SMP + '; Roland\'s answer unless chr_play is starting a POL note (chr_st.polst, 0 in the image)',
      at={0x0C084A20: ((4, '434b'), (6, '2008')), 0x0C084940: ((6, '434b'), (8, '8802'))}),
    H('resampling page refresh (EXT SOURCE light)', 'slot', {RSMREF_SLOT: None}, RSMREF_FN, 'rsmref_stub', 'resmp',
      UI + '; Roland\'s refresh, then LED 61 from the input state (0x0C0F1A58), as the play page draws it', only=True),
    H('EXT SOURCE: refused while resampling', 'literal', {EXTOK_PTR: (EXTOK_LOAD,)}, EXTOK_FN, 'extok_stub', 'resmp',
      UNTRACED + 'a constant answer (0): no RAM read, nothing of ours called', at=((2, '434b'), (4, '8801'))),
    H('EXT SOURCE: may the page shown play it', 'literal', {EXTPG_PTR: (EXTPG_LOAD,)}, EXTPG_FN, 'rsp_extok', 'resmp',
      UNTRACED + 'reads the page shown (no write), then Roland\'s answer', at=((2, '430b'), (4, 'e406'))),
    H('stop the pads of one kind (a pattern\'s stop)', 'literal', {KSTOP_PTR: (KSTOP_LOAD,)}, KSTOP_FN, 'kstop_stub',
      'chroma', SMP + '; chromatic tables are 0 until loaded (no POL source: Roland\'s stop as it is)',
      at=((2, '34418001'), (6, '434b')), only=True),
    H('pattern erase: held pad to note', 'literal', {PTNERA_PTR: (PTNERA_LOAD,)}, PTNERA_FN, 'ptnera_stub', 'chroma',
      UI + '; the pattern record page while erasing; chromatic tables are 0 until loaded (Roland\'s note)',
      at=((6, '430b'), (8, '6493')), only=(PTNERA_PTR, 0x0C0F190C)),
    *(() if DIAG else (                                  # (diagnostics builds: no room for it)
    H('pattern record page event (octave)', 'slot', {REC_SLOT: None}, REC_FN, 'rec_stub', 'chroma',
      UI + '; Roland\'s method unless the bank shown is chromatic', only=True),
    H('pattern record page refresh (octave)', 'slot', {RECREF_SLOT: None}, RECREF_FN, 'recref_stub', 'chroma',
      UI + '; Roland\'s refresh, then the octave while it is open', only=True),
    H('pattern record page message (octave)', 'slot', {RECMSG_SLOT: None}, RECMSG_FN, 'recmsg_stub', 'chroma',
      UI + '; Roland\'s method, but not its redraw at a step while the octave is open', only=True),)),
)

def hook_value(h, syms):
    """What a row writes: its stub's address or a plain value."""
    return syms[h['to']] if isinstance(h['to'], str) else h['to']

def check_hooks(img):
    """Every row against the stock image: the stock value, the exact load sites and the bytes at each, the words that
    hold the stock value, the branches to it, and the row's own check."""
    words = lambda v: [BASE + i for i in range(0, len(img) - 3, 4) if struct.unpack('>I', img[i:i + 4])[0] == v]
    for h in HOOKS:
        n, k, sites, stock = h['name'], h['kind'], h['sites'], h['stock']
        for s, loads in sites.items():
            if k in ('literal', 'slot', 'word'):
                assert u32(img, s) == stock, f'{n}: {s:#x} holds {u32(img, s):#x}, not {stock:#x}'
            elif k == 'bsr' or k == 'code':
                assert img[s - BASE:s - BASE + len(stock)] == stock, f'{n}: {s:#x} is not the expected code'
            elif k == 'insn':
                o, ctx = h['ctx'] if 'ctx' in h else (0, struct.pack('>H', stock))
                ctx = bytes.fromhex(ctx) if isinstance(ctx, str) else ctx
                assert img[s - BASE + o:s - BASE + o + len(ctx)] == ctx, f'{n}: {s:#x} is not the expected instruction'
            if loads is not None:
                got = sorted(const_loads_into(img, s, s + 4, []))
                assert got == sorted((a, s) for a in loads), f'{n}: loads of {s:#x}: {[(hex(a), hex(t)) for a, t in got]}'
                for a in loads:
                    at = h.get('at', ())
                    for o, b in (at.get(a, ()) if isinstance(at, dict) else at):
                        ok = img[a - BASE] >> 4 == 0xD if b == 'movl' else \
                            img[a - BASE + o:a - BASE + o + len(bytes.fromhex(b))] == bytes.fromhex(b)
                        assert ok, f'{n}: the code at its load {a:#x} (+{o}: {b})'
        if h.get('only'):
            want = sorted(sites) if h['only'] is True else sorted(h['only'])
            assert words(stock) == want, f'{n}: {stock:#x} is referenced from {[hex(p) for p in words(stock)]}'
        if h.get('nobranch'):
            lo, hi = h['nobranch']
            assert not branches_into(img, stock + lo, stock + hi), f'{n}: something branches to {stock:#x}'
        if h.get('check'):
            fn, msg = h['check']
            assert fn(img), f'{n}: {msg}'

def apply_hooks(img, new, syms):
    """Write every row into the new image (each word / instruction checked against its stock value as it is written);
    the byte offsets each row may change."""
    changed = set()
    for h in HOOKS:
        k, v = h['kind'], hook_value(h, syms) if h['to'] is not None else None
        for s in h['sites']:
            o = s - BASE
            if k in ('literal', 'slot', 'word'):
                put32(new, s, h['stock'], v); changed |= set(range(o, o + 4))
            elif k == 'bsr':
                d = (v - (s + 4)) // 2
                assert v % 2 == 0 and 0 <= d < 0x800, f"{h['name']}: {h['to']} out of bsr range"
                new[o:o + 2] = struct.pack('>H', 0xB000 | d); changed |= {o, o + 1}
            elif k == 'insn':
                old = bytes(new[o:o + 2]); new[o:o + 2] = struct.pack('>H', v)
                changed |= {o + i for i in range(2) if old[i] != new[o + i]}
            elif k == 'move':
                site, old_op, new_op, old_lit, new_lit = h['old']
                assert struct.unpack('>H', new[o:o + 2])[0] == old_op
                assert (site & ~3) + 4 + (new_op & 0xFF) * 4 == new_lit and (new_op & 0xFF00) == (old_op & 0xFF00)
                new[new_lit - BASE:new_lit - BASE + 4] = img[old_lit - BASE:old_lit - BASE + 4]   # (old_lit: in the dump, ours now)
                new[o:o + 2] = struct.pack('>H', new_op)
                changed |= set(range(new_lit - BASE, new_lit - BASE + 4)) | {o, o + 1}
            elif k == 'code':
                assert new[o:o + 12] == h['stock']
                new[o:o + 12] = movl_pc(s, s + 8, 0) + jmp(0) + nop() + nop() + long(v); changed |= set(range(o, o + 12))
    return changed

def sites_table():
    """The patch-site table of DEVELOPMENT.md, from HOOKS."""
    def val(h, x):
        if isinstance(x, (bytes, bytearray)): return '`' + x.hex(' ', 2) + '`'
        return f'`{x:#010x}`' if isinstance(x, int) and x > 0xFFFF else f'`{x:#06x}`' if isinstance(x, int) else f'`{x}`'
    rows = ['| Site | Kind | Address | Stock | Becomes | Feature | Before the card update check |', '|---|---|---|---|---|---|---|']
    for h in HOOKS:
        stock = h['old'][1] if h['kind'] == 'move' else h['stock'] if h['stock'] is not None else bytes.fromhex(
            h['ctx'][1]) if isinstance(h['ctx'][1], str) else h['ctx'][1]
        to = h['old'][2] if h['kind'] == 'move' else h['to']
        rows.append(f"| {h['name']} | {h['kind']} | {', '.join(f'`{s:#010x}`' for s in h['sites'])} | {val(h, stock)} | "
                    f"{val(h, to)} | {h['feature']} | {h['why']} |")
    return '\n'.join(rows) + '\n'

# ---- The proofs of NEW's pieces. `ours`: every piece we take (PIECES but the heap RAM), as (start, end) pairs.
_WORDS = {}
def words_into(img, lo, hi, step):
    """Addresses of the 32-bit words (at every `step`-th byte offset) whose value is in [lo, hi): one sorted index per
    image and step, searched by bisection."""
    import bisect
    key = (id(img), step)
    if key not in _WORDS or _WORDS[key][0] is not img:    # (the object kept with its index: an id is never reused)
        b = bytes(img)
        _WORDS[key] = (img, sorted((struct.unpack_from('>I', b, i)[0], BASE + i) for i in range(0, len(b) - 3, step)))
    w = _WORDS[key][1]
    return [a for _, a in w[bisect.bisect_left(w, (lo, 0)):bisect.bisect_left(w, (hi, 0))]]

def _inside(a, ours):
    return any(lo <= a < hi for lo, hi in ours)

_PIC = {}
def pic_calls(img):
    """Position-independent calls and jumps (the C library part of the image calls itself so): `mov.l off,rN` ...
    `bsrf rN` / `braf rN` within 10 instructions -> the bsrf + 4 + off; `mov.l off,rN` ... `mova L,r0` ... `add r0,rN`
    -> L + off (deadclosure.py's rule). (site, target) pairs, once per image."""
    key = (id(img), len(img))
    if key in _PIC and _PIC[key][0] is img: return _PIC[key][1]
    pools, out = literal_pools(img), []
    for i in range(0x800, len(img) - 1, 2):
        a = BASE + i; op = (img[i] << 8) | img[i + 1]
        if a in pools or op >> 12 != 0xD: continue
        rn, t = (op >> 8) & 15, (a & ~3) + 4 + (op & 0xFF) * 4
        if t + 4 > BASE + len(img): continue
        v = struct.unpack('>i', img[t - BASE:t - BASE + 4])[0]
        if not -0x40000 < v < 0x40000: continue
        b, mova = a + 2, None
        for _ in range(10):
            if b in pools or b + 2 > BASE + len(img): break
            o = (img[b - BASE] << 8) | img[b - BASE + 1]
            if o & 0xF0FF in (0x0003, 0x0023) and (o >> 8) & 15 == rn: out.append((b, b + 4 + v)); break
            if o >> 8 == 0xC7: mova = (b & ~3) + 4 + (o & 0xFF) * 4
            if o & 0xF0FF == 0x300C and (o >> 8) & 15 == rn and mova is not None: out.append((b, mova + v)); break
            if o >> 12 in (0xE, 0xD, 0x9) and (o >> 8) & 15 == rn: break
            b += 2
    _PIC[key] = (img, out)
    return out

def dead_code(img, lo, hi, ours):
    """Roland code nothing outside our pieces can reach: no branch into it, no pc-relative load or mova into it, no
    32-bit word at any even offset pointing into it, and no live code falling into it. (None or a reason.)"""
    br = [a for a, _ in branches_into(img, lo, hi) if not _inside(int(a, 16), ours)]
    if br: return f'branches from {br}'
    ld = [hex(a) for a, _ in const_loads_into(img, lo, hi, ours)]
    if ld: return f'constant loads from {ld}'
    pt = [hex(a) for a in words_into(img, lo, hi, 2) if not _inside(a, ours)]
    if pt: return f'pointers at {pt}'
    pic = [hex(a) for a, t in pic_calls(img) if lo <= t < hi and not _inside(a, ours)]
    if pic: return f'position-independent calls from {pic}'
    a = lo - 2                                        # what comes before it: ours, data, or an unconditional end
    while True:
        op = (img[a - BASE] << 8) | img[a - BASE + 1]
        if _inside(a, ours) or a in literal_pools(img) or op == 0x006B: return None           # rts/n
        prev = (img[a - 2 - BASE] << 8) | img[a - 1 - BASE]
        if prev in (0x000B, 0x002B) or prev >> 12 == 0xA or prev & 0xF0FF in (0x402B, 0x0023): return None   # delay slot
        if op != 0x0009: return f'live code before {lo:#x} may fall into it ({a:#x}: {op:04x})'
        a -= 2                                        # nop padding: look further back

# The image's data part starts here (deaddata.py): above it, a halfword that looks like a pc-relative load is data
# (a text, a table, half a pointer). A mov.l reaches 1,020 B forward at most, so no code below it reaches our data pieces.
DATA_START = 0x0C0F5000

def dead_data(img, new, lo, hi, ours):
    """Read-only data nothing outside our pieces reaches: in the built image no 32-bit word at any byte offset outside
    our pieces points into it, and no pc-relative load or mova from outside them lands in it. (None or a reason.)"""
    pt = [hex(a) for a in words_into(bytes(new), lo, hi, 1) if not _inside(a, ours)]
    if pt: return f'pointers at {pt}'
    ld = [hex(a) for a, _ in const_loads_into(img, lo, hi, ours + [(DATA_START, BASE + len(img))])]
    if ld: return f'constant loads from {ld}'
    assert lo - (DATA_START - 2) > 1020 + 4, 'a data piece within reach of code'
    return None

# fxtab: the live method before it (0x0C0A93A0) reads 36-byte records at 0x0C128E94 + 36 x (7 x mode + n), mode the
# word 0x0CDA955C, n < 7 (its index table 0x0C128E84: 7 entries and a pad word). The mode is field +4 of an object at
# 0x0CDA9558 whose three methods (0x0C09BD0C / 0x0C09BD3C / 0x0C09BD84) never use their `this`; it is written only by
# 0x0C0A5C78: 0 (r5 = 320), 2 (480), else 1. So 3 modes x 7 records end at 0x0C129188, where the dead tables start.
MODE_WORD, FX_RECORDS, FX_SETTER = 0x0CDA955C, 0x0C128E94, 0x0C0A5C78
FX_SETTER_CODE = bytes.fromhex('0300 0140 3530 8905 0300 01e0 3530 8905 a005 e301 d231 e300 000b 2232 e302 d22f 2232 006b')
def _fx_modes(img):
    """The live table ends where the dead block starts, the method reads it as 7 x mode + n, and the only stores to the
    mode word (through a register its address or its object's was just loaded into, up to the register's next write or
    a branch, delay slot included) are the setter's two."""
    h = lambda a: (img[a - BASE] << 8) | img[a - BASE + 1]
    if FX_RECORDS + 3 * 7 * 36 != PIECE['fxtab'][0] or u32(img, 0x0C0A9530) != MODE_WORD: return False
    if img[0x0C0A93FE - BASE:0x0C0A9414 - BASE] != bytes.fromhex('d34c 6332 e407 0437 061a e324 36ac 0367 0a1a d34a 3a3c'):
        return False                                  # mode -> r3; x 7; + n; x 36; + 0x0C128E94
    if img[FX_SETTER - BASE:FX_SETTER - BASE + len(FX_SETTER_CODE)] != FX_SETTER_CODE: return False
    def store(o, r, off):
        n, m, lo4 = (o >> 8) & 15, (o >> 4) & 15, o & 15
        return (o >> 12 == 2 and n == r and lo4 in (0, 1, 2, 4, 5, 6) and off == 0) or (o >> 12 == 1 and n == r and lo4 * 4 == off) \
            or (o >> 8 == 0x80 and m == r and lo4 == off) or (o >> 8 == 0x81 and m == r and lo4 * 2 == off)
    def disp(o, bits):
        d = o & ((1 << bits) - 1)
        return d - (1 << bits) if d >> (bits - 1) else d
    stores = set()
    for i in range(0, len(img) - 1, 2):
        op, a = (img[i] << 8) | img[i + 1], BASE + i
        if op >> 12 != 0xD: continue
        t = (a & ~3) + 4 + (op & 0xFF) * 4
        if t + 4 > BASE + len(img) or not MODE_WORD - 60 <= u32(img, t) <= MODE_WORD: continue
        r, off = (op >> 8) & 15, MODE_WORD - u32(img, t)
        # every path from the load, both sides of each branch, until r is written, the function returns, or (r4..r7)
        # a call; 400 instructions at most per load
        todo, seen, budget = [a + 2], set(), 400
        while todo and budget:
            x = todo.pop()
            while budget and x not in seen:
                seen.add(x); budget -= 1
                o = h(x)
                if store(o, r, off): stores.add(x)
                if (o >> 8) & 15 == r and o >> 12 in (0x3, 0x6, 0x7, 0x9, 0xD, 0xE): break      # r written
                if o >> 8 in (0x89, 0x8B): todo.append(x + 4 + 2 * disp(o, 8))                  # bt / bf
                elif o >> 8 in (0x8D, 0x8F):                                                     # bt/s / bf/s
                    if store(h(x + 2), r, off): stores.add(x + 2)
                    todo.append(x + 4 + 2 * disp(o, 8))
                elif o >> 12 == 0xA:                                                             # bra
                    if store(h(x + 2), r, off): stores.add(x + 2)
                    todo.append(x + 4 + 2 * disp(o, 12)); break
                elif o in (0x000B, 0x002B) or o & 0xF0FF in (0x402B, 0x0023):                   # rts, rte, jmp, braf
                    if store(h(x + 2), r, off): stores.add(x + 2)
                    break
                elif o == 0x006B: break                                                          # rts/n
                elif o >> 12 == 0xB or o & 0xF0FF in (0x400B, 0x0003, 0x404B):                   # bsr, jsr, bsrf, jsr/n
                    if o & 0xF0FF != 0x404B and store(h(x + 2), r, off): stores.add(x + 2)
                    if r < 8: break                                                              # (r4..r7: the callee's)
                    x += 2 if o & 0xF0FF == 0x404B else 4
                    continue
                x += 2
    return stores == {FX_SETTER + 0x1A, FX_SETTER + 0x20}

# ---- Where everything goes: two tables, from which build/link.ld is generated (nothing in the C source says where a
# function goes). PIECES: every piece of the image we take, each with its own proof, (name, start, end, linker region
# attributes, kind of proof). The proof of each kind is the check of that name in build() (the details per piece:
# EXTRA, HELPER_BLOCKS, POOL_HOLES, POOL_SPANS, VT, NEW above). AREAS: the pieces that touch merged into one area each:
# link.ld's MEMORY block. A section keeps its piece's start inside a merged area (PLACEMENT names pieces).
def _proof(n, slot):
    if n in HOLE_NAMES: return 'pool hole'                      # gaps between the pool words of a dead block
    if slot is None: return 'helper block'                      # helpers called only from dead test page code
    return 'test page methods' + (', pool span' if n in POOL_SPANS else '')   # methods reached only via their slots
PIECES = (('cave', CAVE, CAVE_END, 'rwx', 'free'),                           # free: above vector 255
          ('dump', DUMP, DUMP_END, 'rx', 'debug dump'),                        # reclaimed hidden PAD_INFO debug dump
          ('os', OSFN, OSFN_END, 'rx', 'unreferenced routine'),                # unreferenced OS service routine
          ('wsp', WSPFN, WSPFN_END, 'r', 'unreferenced routine'),              # unreferenced effects method
          ('helper', HELPER_CODE, HELPER_END, 'rx', 'dead helper'),            # rest of the dead filename helper
          ('dev', DEV, DEV_END, 'rx', 'test page method'),                     # CPageTestDevice method 5, after its head
          *((n, lo, hi, 'rw' if n in CHR_DATA else 'rx', _proof(n, slot)) for n, lo, hi, slot, _ in EXTRA),
          *((n, lo, hi, 'rx', 'dead ' + k) for n, lo, hi, k, _ in NEW),   # (rx: the data pieces may hold code, N1)
          ('vt', VT, VT_END, 'rwx', 'vtable block'),                           # the test pages' vtables, types, texts
          ('chopram', CHOPRAM, CHOPRAM + CHOPRAM_LEN, 'rw', 'heap RAM'))       # taken from the bottom of Roland's heap
PIECE = {n: (lo, hi) for n, lo, hi, *_ in PIECES}

def _merge(pieces):
    """Pieces that touch (one's end is the next one's start) as one area: (name, start, end, attributes, kinds,
    pieces). A single piece keeps its name; a merged area is named after its first piece, with _m."""
    out = []
    for p in sorted(pieces, key=lambda p: p[1]):
        if out and out[-1][2] == p[1]:
            n, lo, hi, attr, kinds, names = out[-1]
            out[-1] = (n, lo, p[2], ''.join(c for c in 'rwx' if c in attr + p[3]), kinds + (p[4],), names + (p[0],))
        else:
            out.append((p[0], p[1], p[2], p[3], (p[4],), (p[0],)))
    return tuple((n + '_m' if len(names) > 1 else n, lo, hi, attr, kinds, names) for n, lo, hi, attr, kinds, names in out)
AREAS = _merge(PIECES)
AREA_OF = {p: a for a, *_, names in AREAS for p in names}           # piece -> the area it lies in
# PLACEMENT: per output section (in link order), its area and what goes in, in order: a C function by name (its
# section .text.<name> under -ffunction-sections; GCC's clones keep their suffix), an input section (".name": stubs.S's
# sections, data), or a linker statement (ending in ";"). Each section ends 4-aligned unless it ends in a statement.
A4 = '. = ALIGN(4);'
PLACEMENT = (
    ('.entry', 'cave', ('.entry', '.text.cavestubs', 'vari_display', '.rodata.cave', A4, '.cavedata', 'chr_play',
                        'step_fill', '.text.polfind')),
    ('.text', 'dump', ('run.constprop.0.isra.0', 'vari_fill', '.rodata', '.rodata.str*', 'chop_fits')),
    ('.persist', 'os', ('resync', 'st_file')),
    ('.wsp', 'wsp', ('.rodata.wsp',)),
    ('.helper', 'helper', ('.text.helper', 'chop_live')),
    ('.midi', 'midi', ('chr_show', 'chop_open')),
    # (vari_ev: where the packer had put it when the free area filled up; .text.rspstubs after it, at its baseline address)
    ('.led', 'led', ('chr_knob', '.text.bkstubs', '.text.ptnstubs', 'vari_ev', '.text.rspstubs')),
    ('.dev', 'dev', ('base_bpm', 'cur_pad', 'show_bpm', 'pad_ratio')),
    ('.chra', 'chra', ('chop_xop',)),
    ('.chrb', 'chrb', ('rsp_first',)),
    ('.chrd', 'chrd', ('mute_page_event', 'chop_pend', '.text.smpstub', 'chr_smpmode', 'pol_fill', 'rsp_ptnmsg',
                        'rsp_refresh', 'ext_load', 'rsp_fx', 'chr_vstopk')),
    ('.chrf', 'chrf', ('.text.panstubs', '.text.polstop', 'chr_stop')),
    ('.chri', 'chri', ('chop_set',)),
    ('.chrl', 'chrl', ('file_io',)),
    ('.chrm', 'chrm', ('tm_rate', 'stream_refill', 'ctrl3')),
    ('.chrp', 'chrp', ('chr_gate', 'chr_gate2')),
    ('.chrq', 'chrq', ('show_num',)),
    ('.chrs', 'chrs', ('chr_used', 'chr_ptnmap')),
    ('.chru', 'chru', ('.text.chrstubs', 'chop_plan')),
    ('.chrv', 'chrv', ('chop_erase', 'chr_ptnpad', 'pan_channels')),   # (chr_ptnpad, chop_sum, step_*: in the gaps before anchors)
    ('.chrx', 'chrx', ('chr_check', 'chop_confirm', 'chop_count', 'pan_led')),
    ('.chry', 'chry', ('chr_request', 'chr_page_refresh', '.rodata.st')),
    ('.chrw', 'chrw', ('chop_tick', 'chop_sum', 'step_start', 'step_rest', 'chr_rseek', 'chop_reset')),
    ('.chrg', 'chrg', ('.rodata.chr', A4, '.mutedata')),
    ('.mutea', 'mutea', ('ext_tick', 'pan_event', 'rsp_ptnev')),
    ('.muteb', 'muteb', ('chop_load_pad',)),
    ('.muted', 'muted', ('vari_show', 'chop_cmd', 'chr_playmask', 'chop_unload')),
    ('.mutee', 'mutee', ('.rodata.mute', 'chop_apply', 'mute_page_refresh', 'chop_cpath')),
    ('.pand', 'pand', ('chr_menu_ev', 'chr_padkey', 'chr_holdget', 'st_tick')),
    ('.chopv', 'chopv', ('chr_ledwant', 'rsp_rsmev')),
    ('.chopm', 'chopm', ('pan_show', 'bk_name')),
    ('.chopy', 'chopy', ('.text.chrstubs2', 'chr_rread')),
    ('.chopz', 'chopz', ('pad_fp',)),
    # (chr_ptnera .. chr_octev: v2.42's pattern erase and octave, into data pieces by REQUESTS)
    ('.chopw', 'chopw', ('vari_event', 'chr_ptnrec', 'chr_ptnera', 'chr_bankkey',
                         *(() if DIAG else ('chr_rec', 'chr_octknob', 'chr_octev')))),
    ('.polh', 'polh', ('chop_isopen',)),
    ('.bd7c4', 'bd7c4', ('bk_job',)),
    ('.polk', 'polk', ('chr_bankof',)),
    ('.polx1', 'polx1', ('chr_open', 'st_xop')),
    ('.polx2', 'polx2', ('chr_vratio',)),
    ('.polt', 'polt', ('chr_rvio', 'pol_serve', 'chr_off')),
    ('.polf1', 'polf1', () if DIAG else ('chr_octshow',)),
    ('.be258', 'be258', ('chr_release',)),
    ('.cf568', 'cf568', ('ext_pev',)),
    # (404Next: v2.41 leaves this piece empty; upstream's diagnostics builds ran code here on hardware, and 3.10's
    # chr_menu and chr_ledsync ran here on the SP-404A)
    ('.aa5f0', 'aa5f0', ('chr_owner', 'chr_menu', 'chr_ledsync', 'pol_kept')),
    ('.be404', 'be404', ('mute_close',)),
    ('.polf2', 'polf2', ('pol_step', 'pol_set', 'pol_piece', 'pan_fill', *(() if DIAG else ('chr_rec_msg',)))),
    ('.vt', 'vt', ('.text.chopstubs', 'chop_find', 'chop_at', 'chop_slot', 'mute_show', 'chop_tabs', 'chop_valid',
                   'chop_kept.constprop.0', 'chop_shut', *(() if DIAG else ('chr_recref',)), 'chop_repoint', 'chr_note',
                   '.text.ptnerastub', '.text.polstart',
                   'chr_page_event', 'mute_choke', 'step_go', '.text.polstubs', 'chr_cancel.isra.0', 'chr_keyof',
                   'chr_keydown', 'pan_pos', 'chr_free', '.text.recstubs', 'chr_page', 'due', 'chr_srcbank', 'pan_open',
                   'chr_page_enter', 'chr_holdclr', 'chr_fillbrk', '.text.fillstub', 'chop_knob')),
    ('.vtdata', 'vt', ('vtdata_start = .;', '.rodata.chop', A4, '.chopdata', A4, 'vtdata_end = .;')),
    ('.chrk', 'chrk', ('.chrdata',)),
    ('.f11a0', 'f11a0', ('.text.kstopstub',)),           # (stubs confirmed on hardware: they stay there)
    # all cleared by the first tick past the UI guard (ram_lo .. ram_hi): chop mode's slots, speeds, resampler state,
    # pan, pan glide
    ('.chopram (NOLOAD)', 'chopram', ('ram_lo = .;', '.chopram', A4, '.vbss', A4, '.pandata', A4, '.panram', A4,
                                      '.ledram', A4, '.lateram', A4, 'ram_hi = .;')))
# The placement packer (N1, owner 2026-12-12): what the build links, from PLACEMENT (the committed layout), REQUESTS and
# the compiled objects' section sizes. Everything stays where PLACEMENT puts it, except: a requested move (item: piece);
# a section PLACEMENT doesn't name (the recorder, in diagnostics builds) gets a place; a unit that overflows (a piece, or
# in a diagnostics build an unpinned merged area) gives up the smallest function whose leaving makes it fit (if none
# does alone: its largest, then again). What has no home then goes, largest first, into the fullest unit that takes it,
# by a depth-first search. Deterministic: the same objects give the same placement.
# Never moved (PINNED): every "."-section (the stubs, data); the audio path (the functions of the #pragma GCC optimize
# regions, the POL glue); chr_playmask (Roland calls it through a patched literal); EARLY, what can run before the card
# update check (DEV_NOTES "N1" b). In the default build every fixed item (those, and every stub section) also keeps its
# address in the baseline: an anchor (a linker statement) before it puts it there; what precedes it may shrink (a gap)
# or must give up a function (N2). The packer itself never puts anything into a data piece: only REQUESTS do, and only UI_CODE (code of the UI task, or of the tick past its
# guard: if a table there were live, an effect sounds wrong, no note path fails).
PIN_AUDIO = ('run.constprop.0.isra.0', 'vari_fill', 'stream_refill', 'pan_fill', 'pan_channels', 'pad_fp', 'chr_rseek',
             '.text.polfind', '.text.polstop', '.text.polstart')
EARLY = ('ext_tick', 'chop_tick', 'chop_isopen', 'chop_repoint', 'chop_live', 'chr_gate', 'chr_page')
PINNED = frozenset(PIN_AUDIO + EARLY + ('chr_playmask',))
# Diagnostics builds: in these merged areas the sections follow one another instead of starting at their pieces (the
# space is shared: every piece of an area is ours, each with its own proof). The default build pins every section.
# Not where an early function would slide into a new piece (N1: bd764_m, whose .polh holds chop_isopen).
DIAG_UNPIN = {a for a, *_, names in AREAS if len(names) > 1} - {'helper_m'} - \
    {AREA_OF[pc] for _, pc, items in PLACEMENT if set(items) & set(EARLY) and
     any(AREA_OF[n] == AREA_OF[pc] for n, *_ in NEW)}
UI_CODE = ('chr_free', 'chr_holdget', 'chr_knob', 'chr_menu', 'chr_menu_ev', 'chr_off', 'chr_open', 'chr_padkey',  # (DEV_NOTES
           'chr_page_refresh', 'chr_used', 'chop_confirm', 'chop_pend', 'mute_close', 'mute_page_event',         #  "N1" c)
           'mute_page_refresh', 'mute_show', 'pan_event', 'pan_led', 'pan_open', 'pan_pos', 'pan_show', 'vari_display',
           'vari_ev', 'vari_event', 'chop_valid',
           'chr_bankkey', 'chr_ptnera', 'chr_octshow', 'chr_octknob', 'chr_octev', 'chr_rec', 'chr_recref', 'chr_rec_msg')
# N1's layout (owner 2026-12-12): UI code into the two data blocks, chosen to empty whole areas (chrd, led, mutea,
# chopm, chopw, polx1, chrs), so the space they free is in large pieces. (UI code followed by a stub stays: the vtable
# block's, the free area's.)
REQUESTS = {'chr_knob': 'dumptxt',               # (with chr_menu until chr_knob grew: chromatic patterns)
            **dict.fromkeys(('mute_page_event', 'chop_pend', 'pan_event', 'vari_event', 'chr_open', 'pan_show', 'chr_used',
                             'chr_menu_ev', 'chr_padkey', 'chr_holdget', 'chr_page_refresh', 'mute_page_refresh',
                             'chr_off', 'chr_ptnera'), 'fxtab'),
            # 404Next, v2.42's pattern erase and octave: the last read-only pieces, unused until then
            'chr_bankkey': 'tab131',
            **({} if DIAG else {'chr_octev': 'bkstr', 'chr_octknob': 'dumptxt', 'chr_rec': 'dumpfmt'})}
DATA_PIECES = frozenset(n for n, lo, hi, k, _ in NEW if k == 'rodata')
DATA_SECS = frozenset({'.wsp', '.vtdata', '.chopram (NOLOAD)', *('.' + n for n in CHR_DATA)})   # no code goes in these
assert all(it in UI_CODE for it, pc in REQUESTS.items() if pc in DATA_PIECES), 'only UI code into a data piece'
# Set by the build: NEW pieces holding sections, what moved, each item's (start, end), the bytes the anchors leave free
# (the packer); patch sites not in the baseline (build: a feature's new sites, into the baseline after the hardware OK)
NEW_USED, MOVES, ITEMS, GAPS, NEW_SITES = (), (), {}, 0, []
# Read-only data pieces overwritten whole (N1, owner 2026-12-12): the bytes their sections don't cover become FILL_BYTE,
# so the hardware checklist tests every byte (if a table were live, what reads it gets zeros: an effect sounds wrong).
FILL, FILL_BYTE = ('dumptxt', 'fxtab', 'tab131', *(() if DIAG else ('bkstr', 'dumpfmt'))), 0x00
assert all(k == 'rodata' for n, _, _, k, _ in NEW if n in FILL), 'only data pieces are filled'
DISCARD = ('.comment', '.note*', '.eh_frame*', '.data*', '.bss*')

def placed(item):
    """The input section pattern a PLACEMENT item stands for (None: a linker statement)."""
    return None if item.endswith(';') else item if item.startswith('.') else '.text.' + item

def _pins(placement):
    """Each section's fixed start, or None: a piece's first section in a merged area starts at the piece (unless the
    area is unpinned, diagnostics builds); the others follow what precedes them in their area."""
    first, out = set(), {}
    for sec, pc, _ in placement:
        a = AREA_OF[pc]
        out[sec] = PIECE[pc][0] if a != pc and not (DIAG and a in DIAG_UNPIN) and pc not in first else None
        first.add(pc)
    return out

def link_ld():
    """build/link.ld, from AREAS and PLACEMENT."""
    names = [a[0] for a in AREAS]
    assert len(set(names)) == len(names) and all(r in PIECE for _, r, _ in PLACEMENT), 'PLACEMENT names an unknown piece'
    out = ['/* generated by src/tools/build.py from PIECES / AREAS and PLACEMENT: do not edit */',
           'OUTPUT_FORMAT("elf32-shbig-linux")', 'ENTRY(_start)', 'MEMORY {']
    for n, lo, hi, attr, kinds, pieces in AREAS:
        what = ', '.join(f'{p}: {k}' for p, k in zip(pieces, kinds))
        out.append(f'  {n} ({attr}) : ORIGIN = 0x{lo:08X}, LENGTH = 0x{hi - lo:X}   /* {what} */')
    out += ['}', 'SECTIONS {']
    pins = _pins(PLACEMENT)
    for sec, piece, items in PLACEMENT:
        body = [it if placed(it) is None else f'*({placed(it)})' for it in items]
        if not items or not items[-1].endswith(';'): body.append(A4)
        pin = f' 0x{pins[sec]:08x}' if pins[sec] is not None else ''     # its piece's start
        out.append(f'  {sec}{pin} : {{ {" ".join(body)} }} > {AREA_OF[piece]}')
    out += ['  /DISCARD/ : { ' + ' '.join(f'*({d})' for d in DISCARD) + ' }', '}']
    return chr(10).join(out) + chr(10)

def _al(x, a): return (x + a - 1) & -a

ANCHOR = '. = 0x%x;'                                    # (an item's offset in its section: see the packer)
def _anchor(it): return int(it[4:-1], 16) if it.startswith('. = 0x') else None

def _layout(placement, ins, claim, items=None, anchors=None):
    """Each section's (start, end) as the linker lays them out (link_ld's script; ins: the input sections, claim: the
    inputs each item takes). items: filled with each item's (start, end). anchors: with each anchor's room
    ((section, index): the gap it leaves, negative if what precedes it is too long: the linker would refuse)."""
    pins, cur, out = _pins(placement), {}, {}
    area_lo = {a: lo for a, lo, *_ in AREAS}
    for sec, pc, its in placement:
        a = AREA_OF[pc]
        al = max([ins[i][2] for it in its for i in claim.get(it, ())] or [1])
        x = s = pins[sec] if pins[sec] is not None else _al(cur.get(a, area_lo[a]), al)
        for k, it in enumerate(its):
            if it == A4: x = _al(x, 4)
            off = _anchor(it)
            if off is not None:
                if anchors is not None: anchors[(sec, k)] = s + off - x
                x = max(x, s + off)
            first = None
            for i in claim.get(it, ()):
                x = _al(x, ins[i][2])
                if first is None: first = x
                x += ins[i][1]
            if items is not None and first is not None: items[it] = (first, x)
        if not its or not its[-1].endswith(';'): x = _al(x, 4)
        cur[a], out[sec] = x, (s, x)
    return out

def free_pieces(placement, lay):
    """The free space the layout leaves: [(start, end)], each a run of bytes no section covers inside one area (RAM
    left out)."""
    out = []
    for a, lo, hi, *_ in AREAS:
        if a == 'chopram': continue
        x = lo
        for s, e in sorted(lay[sec] for sec, pc, _ in placement if AREA_OF[pc] == a and lay[sec][1] > lay[sec][0]):
            if s > x: out.append((x, s))
            x = max(x, e)
        if hi > x: out.append((x, hi))
    return out

def pack(ins):
    """The placement the build links (the packer, above): (placement, moves, layout, items, gaps). ins: every allocated
    input section of the objects in link order, (name, size, alignment). moves: (item, size, from section or None, to
    section). layout: each section's (start, end) as the packer computed it (the build compares it with the linker's).
    items: each item's (start, end). gaps: the bytes the anchors leave free inside sections."""
    secs = [(sec, pc, list(items)) for sec, pc, items in PLACEMENT]
    left, claim = list(range(len(ins))), {}                # the inputs each item takes: its pattern's first match
    def take(it):
        claim[it] = [i for i in left if fnmatch.fnmatchcase(ins[i][0], placed(it))]
        left[:] = [i for i in left if i not in claim[it]]
    for _, _, items in secs:
        for it in items:
            if placed(it): take(it)
    stale = [it for it in claim if not claim[it] and not it.startswith('.')]   # (a section pattern may match nothing)
    assert not stale, f'PLACEMENT names functions no object has: {stale}'
    left[:] = [i for i in left if not any(fnmatch.fnmatchcase(ins[i][0], d) for d in DISCARD)]
    homeless = []
    for i in list(left):                                   # what PLACEMENT doesn't name: a function, or a section
        if i not in left: continue
        n = ins[i][0]
        it = n[len('.text.'):] if n.startswith('.text.') else n
        take(it); homeless.append(it)
    size = lambda it: sum(_al(ins[i][1], 4) for i in claim[it])
    unpinned = lambda pc: DIAG and AREA_OF[pc] in DIAG_UNPIN
    unit = lambda pc: AREA_OF[pc] if unpinned(pc) or AREA_OF[pc] == pc else pc
    span = {**PIECE, **{a: (lo, hi) for a, lo, hi, *_ in AREAS}}      # a unit: a piece, or an area
    units = sorted({unit(pc) for pc in PIECE}, key=lambda u: span[u])
    secs_of = lambda u: [s for s in secs if unit(s[1]) == u]
    pieces_of = lambda u: [p for p in PIECE if unit(p) == u]
    def free(u):                                           # room left at the unit's end (negative: it overflows)
        lay = _layout(secs, ins, claim)
        return span[u][1] - max([lay[s[0]][1] for s in secs_of(u)] or [span[u][0]])
    moves = []
    fixed = lambda x: x in PINNED or x == '.entry' or x.startswith('.text.')      # (a stub section: a hook's target)
    if not DIAG:                                           # the default build: every fixed item at its baseline address
        base, pins, seen = BASELINE['fixed'], _pins(secs), set()
        for sec, pc, its in secs:
            start = pins[sec] if pins[sec] is not None else None if AREA_OF[pc] in seen else span[AREA_OF[pc]][0]
            seen.add(AREA_OF[pc])
            for it in [x for x in its if fixed(x) and x in base]:
                assert start is not None, f'{it}: anchored in {sec}, whose start is not fixed'
                its.insert(its.index(it), ANCHOR % (int(base[it], 16) - start))
    movable = lambda it: not it.startswith('.') and not it.endswith(';') and it not in PINNED and it not in REQUESTS
    def trouble(u):                                        # (bytes too many, the items that may leave to fix it) or None
        anch = {}
        lay = _layout(secs, ins, claim, anchors=anch)
        for s in secs_of(u):
            prev = 0
            for k, it in enumerate(s[2]):
                if (s[0], k) in anch:
                    if anch[(s[0], k)] < 0: return -anch[(s[0], k)], [x for x in s[2][prev:k] if movable(x)]
                    prev = k
        over = max([lay[s[0]][1] for s in secs_of(u)] or [span[u][0]]) - span[u][1]
        if over <= 0: return None
        tail = lambda s: max([k for k in range(len(s[2])) if (s[0], k) in anch] or [0])   # after its last anchor
        return over, [x for s in secs_of(u) for x in s[2][tail(s):] if movable(x)]
    def remove(it):
        s = next(s for s in secs if it in s[2])
        s[2].remove(it)
        return s[0]
    def target(u, it):                                     # the section an item would join in unit u (or None)
        if u == 'chopram' or any(p in DATA_PIECES for p in pieces_of(u)): return None
        code = not it.startswith('.')                      # (code only into code sections; data into any: in a code
        ss = [s for s in secs_of(u) if not code or s[0] not in DATA_SECS]   # section the instruction check skips it)
        if ss: return ss[-1]
        new = [p for p in pieces_of(u) if code and any(n == p and k == 'code' for n, lo, hi, k, _ in NEW)]
        return ('.' + new[0], new[0], []) if new else None
    def add(s, it):                                        # at its end, before trailing linker statements
        if s not in secs: secs.append(s)
        k = len(s[2])
        while k and s[2][k - 1].endswith(';'): k -= 1
        s[2].insert(k, it)
    for it, pc in sorted(REQUESTS.items()):                # the requested moves
        assert it in claim and pc in PIECE and not fixed(it), f'REQUESTS: {it} -> {pc}'
        old = remove(it)
        ss = [s for s in secs if s[1] == pc and (s[0] not in DATA_SECS) == (not it.startswith('.'))]
        s = ss[-1] if ss else ('.' + pc, pc, [])
        add(s, it); moves.append((it, size(it), old, s[0]))
    for u in units:                                        # overflowing units (or anchors) give up functions
        while trouble(u):
            over, cand = trouble(u)
            mov = sorted((size(it), it) for it in cand)
            assert mov, f'{u}: {over} B too many and nothing it may give up'
            it = next((it for n, it in mov if n >= over), mov[-1][1])
            moves.append((it, size(it), remove(it), None)); homeless.append(it)
    homeless.sort(key=lambda it: (-size(it), it))
    def dfs(k):
        if k == len(homeless): return True
        it, tried = homeless[k], set()
        room = sorted((free(u), n, u) for n, u in enumerate(units) if target(u, it))
        for f, _, u in room:
            if f < size(it) or f in tried: continue
            tried.add(f)                                   # (units with the same room are alike)
            s = target(u, it); fresh = s not in secs
            add(s, it)
            if free(u) >= 0 and dfs(k + 1): return True
            s[2].remove(it)
            if fresh: secs.remove(s)
        return False
    assert dfs(0), f'the packer found no place for {homeless}'
    where = {it: s[0] for s in secs for it in s[2]}
    moved = {m[0] for m in moves}
    moves = [(it, n, old, where[it]) for it, n, old, _ in moves] + \
            [(it, size(it), None, where[it]) for it in homeless if it not in moved]
    items, anch = {}, {}
    lay = _layout(secs, ins, claim, items, anch)
    assert all(g >= 0 for g in anch.values()), 'an anchor the packer could not keep'
    return tuple((sec, pc, tuple(its)) for sec, pc, its in secs), moves, lay, items, sum(anch.values())
CF = '-m4-nofpu -mb -Os -ffreestanding -fno-pic -fno-builtin -nostdlib -fno-asynchronous-unwind-tables -fno-jump-tables'.split()
# Size flags (chromatic poly build B: the code space ran out): no tail calls (each one copied a whole epilogue), no
# loop-invariant motion / loop header copying / code hoisting / if-conversion. They change only how the code is laid
# out. The C builds its audio path (fills, resampler, pan) without them (#pragma GCC optimize), as before.
SIZE_FLAGS = '-fno-optimize-sibling-calls -fno-move-loop-invariants -fno-tree-ch -fno-code-hoisting -fno-if-conversion'.split()
CF += SIZE_FLAGS
CF += ['-ffunction-sections']                     # each function its own section: PLACEMENT puts it

DENY = {'pref', 'movca.l', 'ocbi', 'ocbp', 'ocbwb', 'ldtlb', 'icbi', 'prefi', 'synco', 'movli.l', 'movco.l',
        'fschg', 'frchg', 'fsca', 'fsrra', 'ftrv', 'fipr', 'clrs', 'sets', 'movua.l'}
ALLOW = {'mov', 'mov.l', 'mov.w', 'mov.b', 'sts.l', 'lds.l', 'sts', 'lds', 'jsr', 'jmp', 'rts', 'nop', 'bf', 'bt',
         'bf.s', 'bt.s', 'bf/s', 'bt/s', 'bra', 'bsr', 'add', 'sub', 'cmp/hi', 'cmp/hs', 'cmp/eq', 'cmp/pz', 'cmp/pl',
         'cmp/gt', 'cmp/ge', 'tst', 'extu.w', 'extu.b', 'exts.w', 'exts.b', 'mul.l', 'muls.w', 'mulu.w', 'shad', 'shld',
         'shll', 'shlr', 'shll2', 'shlr2', 'shll8', 'shlr8', 'shll16', 'shlr16', 'shar', 'shal', 'and', 'or', 'xor',
         'neg', 'not', 'dt', 'movt', 'mova', 'addc', 'subc', 'negc', 'swap.w', 'swap.b', 'rotl', 'rotr', 'sett', 'clrt'}
ALLOW_CARD = ALLOW | {'rotcl', 'rotcr', 'dmulu.l', 'dmuls.l'}   # SH-2 base instructions, part of the SH-2A's set

# The card's files (the browser and the plugins) have room: they keep the flags they were tested with, without SIZE_FLAGS.
CF_CARD = '-m4-nofpu -mb -Os -ffreestanding -fno-pic -fno-builtin -nostdlib -fno-asynchronous-unwind-tables -fno-jump-tables'.split()
# The drums (drums/) play in floating point, on the SH-2A's own FPU (single precision only): compiled for the SH-4 and
# held to the instructions the two share. Their hook saves and sets the FPU's state (drums/drums.c).
CF_FPU = [*(f for f in CF_CARD if f not in ('-m4-nofpu', '-Os')), '-m4', '-O2', '-ffast-math', '-fno-tree-loop-distribute-patterns',
          '-ffunction-sections', '-fdata-sections']      # drums/drums.ld places them one by one
ALLOW_FPU = ALLOW_CARD | {'fmov', 'fmov.s', 'fadd', 'fsub', 'fmul', 'fdiv', 'fmac', 'fcmp/gt', 'fcmp/eq', 'float', 'ftrc', 'fneg',
                     'fabs', 'fsqrt', 'fldi0', 'fldi1', 'flds', 'fsts', 'ldc', 'stc', 'div0s', 'div0u', 'div1', 'xtrct', 'braf', 'bsrf'}

def run(cmd, **kw):
    r = subprocess.run(cmd, cwd=BUILD, capture_output=True, text=True, **kw)
    if r.returncode:                                     # the tool's own messages (a compile error), then stop
        sys.stderr.write(r.stderr)
        sys.exit(f'{os.path.basename(cmd[0])} failed (exit {r.returncode})')
    return r.stdout

def compile_all():
    os.makedirs(BUILD, exist_ok=True)
    run(['python3', os.path.join(SRC, 'gen_ratio.py')])
    stage = ['-DPOL_ASM'] + (['-DDIAG=1', f'-DDIAG_ID="{diag_id()}"'] if DIAG else [])
    for c in (os.path.join(SRC, 'extra.c'), 'ratio.c'):
        run(['sh4-linux-gnu-gcc', *CF, *stage, '-c', c, '-o', os.path.basename(c)[:-2] + '.o'])
    run(['sh4-linux-gnu-gcc', '-mb', *stage, '-c', os.path.join(SRC, 'stubs.S'), '-o', 'stubs.o'])
    ins = []                                             # every allocated input section, in link order
    for o in ('stubs.o', 'extra.o', 'ratio.o'):
        h = run(['sh4-linux-gnu-objdump', '-h', o]).splitlines()
        for i, l in enumerate(h):
            f = l.split()
            if len(f) == 7 and f[0].isdigit() and int(f[2], 16) and 'ALLOC' in h[i + 1]:
                ins.append((f[1], int(f[2], 16), 2 ** int(f[6].split('**')[1])))
    global PLACEMENT, NEW_USED, MOVES, ITEMS, GAPS
    PLACEMENT, MOVES, lay, ITEMS, GAPS = pack(ins)       # the committed layout, as the packer adjusts it
    NEW_USED = tuple(pc for _, pc, _ in PLACEMENT if pc in {n for n, *_ in NEW})
    assert all(k == 'code' or n in FILL for n, _, _, k, _ in NEW if n in NEW_USED), 'a data piece holds code but is not filled'
    # every allocated input section is in PLACEMENT (or discarded): no function lands anywhere by default
    pats = [placed(it) for _, _, items in PLACEMENT for it in items if placed(it)] + list(DISCARD)
    for n, _, _ in ins:
        assert any(fnmatch.fnmatchcase(n, pt) for pt in pats), f'{n} is not in PLACEMENT'
    with open(os.path.join(BUILD, 'link.ld'), 'w') as f: f.write(link_ld())
    run(['sh4-linux-gnu-ld', '-EB', '--no-warn-rwx-segments', '-z', 'noexecstack', '-T', 'link.ld',
         '-Map', 'extra.map', '-o', 'extra.elf', 'stubs.o', 'extra.o', 'ratio.o'])
    run(['sh4-linux-gnu-objcopy', '-O', 'binary', '-j', '.entry', 'extra.elf', 'cave.bin'])
    run(['sh4-linux-gnu-objcopy', '-O', 'binary', '-j', '.text', 'extra.elf', 'dump.bin'])
    for sec in ('persist', 'wsp', 'helper', 'dev', 'vt', 'vtdata', *(n for n, *_ in EXTRA), *NEW_USED):
        run(['sh4-linux-gnu-objcopy', '-O', 'binary', '-j', '.' + sec, 'extra.elf', sec + '.bin'])
    syms = {}
    for line in run(['sh4-linux-gnu-nm', 'extra.elf']).splitlines():
        a, t, n = line.split()
        syms[n] = int(a, 16)
    sizes = {}                                           # objects' sizes, for the checks on where they end
    for line in run(['sh4-linux-gnu-nm', '-S', '--defined-only', 'extra.elf']).splitlines():
        f = line.split()
        if len(f) == 4: sizes[f[3]] = int(f[1], 16)
    syms['size'] = sizes
    vma, got = {}, {}                                    # where each output section landed
    for line in run(['sh4-linux-gnu-objdump', '-h', 'extra.elf']).splitlines():
        f = line.split()
        if len(f) == 7 and f[0].isdigit():
            vma[f[1][1:]] = int(f[3], 16)
            got[f[1]] = (int(f[3], 16), int(f[3], 16) + int(f[2], 16))
    syms['vma'] = vma
    # stubs.S's BRA_FAR, whose offset the linker fills in: each such bra must land on the shared tail
    far = [l.split() for l in run(['sh4-linux-gnu-objdump', '-r', 'stubs.o']).splitlines() if 'R_SH_IND12W' in l]
    tails = [l.split() for l in run(['sh4-linux-gnu-objdump', '-d', '-j', '.vt', 'extra.elf']).splitlines() if '\tbra\t' in l]
    tails = [int(l[0][:-1], 16) for l in tails if int(l[4], 16) == syms['rv_body']]
    assert len(far) == (1 if DIAG else 2) and sum(syms[n] <= a < syms[n] + 16 for a in tails for n in
        ('ptnera_stub', *(() if DIAG else ('recref_stub',)))) == len(far), 'a BRA_FAR misses rv_body'
    # the packer decided what fits from its own layout: it must be the linker's, to the byte
    bad = [(s, [hex(x) for x in lay[s]], [hex(x) for x in got.get(s.split()[0], ())]) for s, _, _ in PLACEMENT
           if lay[s] != got.get(s.split()[0], (lay[s][0], lay[s][0]))]
    assert not bad, f"the packer's layout is not the linker's: {bad}"
    syms['free'] = free_pieces(PLACEMENT, lay)
    assert not run(['sh4-linux-gnu-nm', '-u', 'extra.elf']).strip(), 'undefined symbols'
    code = ('.entry', '.text', '.persist', '.helper', '.dev', '.vt', *('.' + n for n, *_ in EXTRA if n not in CHR_DATA),
            *('.' + n for n in NEW_USED))
    dis = run(['sh4-linux-gnu-objdump', '-d', *(x for s in code for x in ('-j', s)), 'extra.elf'])
    rd = lambda n: open(os.path.join(BUILD, n), 'rb').read()
    extra = {n: rd(n + '.bin') for n, *_ in EXTRA}
    extra.update({n: rd(n + '.bin') for n in NEW_USED})              # (step 2's pieces the build uses)
    extra['vt'], extra['vtdata'] = rd('vt.bin'), rd('vtdata.bin')      # not EXTRA areas: placed and checked on their own
    return rd('cave.bin'), rd('dump.bin'), rd('persist.bin'), rd('wsp.bin'), rd('helper.bin'), rd('dev.bin'), extra, syms, dis

def build_browser():
    """The sample browser, loaded from the card (browser/). Returns the file."""
    return build_ext('browser', 'BROWSER.BIN')

def build_probe():
    """The WSP probe (probe/), a debug extension file used in place of the browser's: never released
    (docs/plans/wsp-probe-milestone.md). Returns the file."""
    return build_ext('probe', 'PROBE.BIN')

def build_robot():
    """The test robot (robot/), a debug extension file with the browser in it, used in place of the browser's: never
    released (docs/plans/hardware-test-3.10.md). Returns the file."""
    return build_ext('robot', 'ROBOT.BIN')

def build_ext(name, out):
    """An extension file loaded from the card, from <name>/<name>.c and <name>.ld: linked for EXTRAM, header filled
    in, written to <name>/<out>. Returns the file."""
    f, _ = link_card_file(name, out, CF_CARD, ['-T', name + '.ld'], EXTRAM, ALLOW_CARD)
    assert len(f) <= EXT_MAX, f'{name}: {len(f)} B, more than {EXT_MAX}'
    assert struct.unpack('>I', f[0:4])[0] >> 8 == 0x535058, f'{name}: magic'
    return fill_header(f, 4, 8)

def build_plugin(name, out, base, room):
    """A plugin (plugin.h), from <name>/<name>.c and plugin.ld (the drums: drums.ld): linked for base. Returns the
    file, and the memory it takes in all."""
    fpu = name == 'drums'
    ld, floats = 'drums.ld' if fpu else '../plugin.ld', fpu or name == 'generator'
    f, syms = link_card_file(name, out, CF_FPU if floats else CF_CARD, ['-T', ld, f'--defsym=PLG_BASE={base:#x}'], base,
                             ALLOW_FPU if floats else ALLOW_CARD)
    end = syms['plg_end']
    if fpu:                                              # its code for the on-chip RAM goes at the file's end
        assert syms['fast_image'] == base + len(f), f'{name}: the on-chip part'
        run(['sh4-linux-gnu-objcopy', '-O', 'binary', '-j', '.fast', os.path.join(SRC, name, name + '.elf'), os.path.join(SRC, name, 'fast.bin')])
        f += open(os.path.join(SRC, name, 'fast.bin'), 'rb').read()
        assert syms['fast_image'] + syms['fast_end'] - syms['fast_start'] == base + len(f), f'{name}: the on-chip part'
        assert syms['fast_end'] <= syms['fast_start'] + 0x8000 <= syms['E'], f'{name}: the pages'
    assert len(f) <= end - base <= room, f'{name}: {end - base} B of memory, more than {room}'
    assert struct.unpack('>I', f[0:4])[0] >> 8 == 0x34504C, f'{name}: magic'
    f[4:8], f[16:20] = struct.pack('>I', base), struct.pack('>I', end)
    return fill_header(f, 8, 12), end - base

def build_plugins():
    """Every plugin: {file name: (file, memory, room)}."""
    return {out: (*build_plugin(name, out, base, room), room) for name, out, base, room in PLUGINS}

def fill_header(f, size, total):
    """The file with its length and the sum of its words (that word as 0) at these offsets."""
    f[size:size + 4] = struct.pack('>I', len(f))
    f[total:total + 4] = bytes(4)
    f[total:total + 4] = struct.pack('>I', sum(struct.unpack(f'>{len(f) // 4}I', f)) & 0xFFFFFFFF)
    return bytes(f)

def double_signs(asm):
    """The compiler's assembly -> its FNEG and FABS on an odd register that can run while FPSCR.PR is set.
    A function is entered with PR set and clears it (LDS Rn,FPSCR) for its arithmetic. The compiler takes FNEG and FABS
    for the same at either precision, as on an SH-4, and may move them out of there. We have not confirmed it for the
    SH-2A, where an odd register names no double: the drums must not depend on it."""
    bad, code, labels, name = [], [], {}, None
    def target(arg, i):
        at = labels[arg if arg in labels else arg[:-1]]                                  # 1f, 1b: the next, the last 1
        return at[0] if arg in labels else min(a for a in at if a > i) if arg[-1] == 'f' else max(a for a in at if a <= i)
    def switch(i, pr):
        reg = code[i][1].split(',')[0]
        how = next(m for m, a in reversed(code[:i]) if a.endswith(',' + reg) and m in ('and', 'or', 'xor'))
        return {'and': 0, 'or': 1, 'xor': pr ^ 1}[how]
    def walk():
        todo, seen = [(0, 1)], set()
        while todo:
            i, pr = todo.pop()
            while i < len(code) and (i, pr) not in seen:
                seen.add((i, pr))
                m, arg = code[i]
                slot = m in ('bra', 'rts', 'jmp', 'bt.s', 'bf.s', 'bt/s', 'bf/s')        # the next one runs first
                for k in (i + 1, i) if slot else (i,):
                    if k < len(code):
                        m2, a2 = code[k]
                        if m2 == 'lds' and a2.endswith('fpscr'): pr = switch(k, pr)
                        if m2 in ('fneg', 'fabs') and pr and int(a2[2:]) & 1: bad.append((name, m2, a2))
                if m in ('bra', 'bt', 'bf', 'bt.s', 'bf.s', 'bt/s', 'bf/s'): todo.append((target(arg, i), pr))
                if m in ('bra', 'rts', 'jmp'): break
                i += 2 if slot else 1
        # code that only a jump through a register reaches: either precision
        reached = {i for i, _ in seen}
        reached |= {i + 1 for i in reached if code[i][0] in ('bra', 'rts', 'jmp', 'bt.s', 'bf.s', 'bt/s', 'bf/s')}
        bad.extend((name, m, a) for i, (m, a) in enumerate(code)
                   if i not in reached and m in ('fneg', 'fabs') and int(a[2:]) & 1)
    for line in re.split(r'[\n;]', re.sub(r'"(\\.|[^"\\])*"|![^\n]*', '', asm)):
        w = line.split()
        if w[:1] == ['.type'] and w[-1].endswith('@function'):
            if name: walk()
            name, code, labels = w[1].split(',')[0], [], {}
        elif w and w[0].endswith(':'): labels.setdefault(w[0][:-1], []).append(len(code))
        elif name and w and not w[0].startswith(('.', '#')): code.append((w[0], w[1] if len(w) > 1 else ''))
    if name: walk()
    return sorted(set(bad))

def link_card_file(name, out, cf, ld, base, allow):
    """Compiles and links <name>/<name>.c; every instruction on the allow-list. Returns the bytes and the symbols."""
    d = os.path.join(SRC, name)
    r = lambda cmd: subprocess.run(cmd, cwd=d, check=True, capture_output=True, text=True).stdout
    r(['sh4-linux-gnu-gcc', *cf, '-c', name + '.c', '-o', name + '.o'])
    r(['sh4-linux-gnu-ld', '-EB', '--no-warn-rwx-segments', '-z', 'noexecstack', *ld,
       '-Map', name + '.map', '-o', name + '.elf', name + '.o'])
    undefined = r(['sh4-linux-gnu-nm', '-u', name + '.elf']).strip()
    assert not undefined, f'{name}: undefined symbols: {undefined}'
    syms = {l.split()[2]: int(l.split()[0], 16) for l in r(['sh4-linux-gnu-nm', name + '.elf']).splitlines()}
    assert syms['ext_header'] == base, f'{name}: the header must come first'
    r(['sh4-linux-gnu-objcopy', '-O', 'binary', '-j', '.ext', name + '.elf', out])
    f = bytearray(open(os.path.join(d, out), 'rb').read())
    f += bytes(-len(f) % 4)
    # every instruction on the SH-2A allow-list, as the compiler wrote them: floating-point constants are read through a
    # moving pointer, so a disassembly can't tell them from code
    bad = []
    asm = r(['sh4-linux-gnu-gcc', *cf, '-S', name + '.c', '-o', '-'])
    if '-m4' in cf: assert not double_signs(asm), f'{name}: a sign changed at double precision: {double_signs(asm)}'
    for n, line in enumerate(asm.splitlines(), 1):
        line = re.sub(r'"(\\.|[^"\\])*"', '""', line)                  # tables are written as strings
        for part in line.split('!')[0].split(';'):
            m = re.sub(r'^\s*[\w.$]+:', '', part).split()
            if m and not m[0].startswith(('.', '#')) and (m[0] in DENY or m[0] not in allow): bad.append((n, m[0]))
    assert not bad, f'{name}: instructions not on the SH-2A list: {bad}'
    return f, syms

def check_instructions(dis, syms, cave_len):
    """Decoded instructions in code ranges must be on the SH-2A allow-list.
    Data: literal pools (targets of pc-relative loads), the stub literal block, and .rodata.cave."""
    pools = set()
    for line in dis.splitlines():
        p = line.split('\t')
        if len(p) >= 4 and p[2].split() and p[2].split()[0] in ('mov.l', 'mov.w'):
            try: t = int(p[3].split(',')[0].split()[0], 16)
            except ValueError: continue
            pools.update(range(t, t + (4 if p[2].split()[0] == 'mov.l' else 2), 2))
    data = [(syms['dump_ok'] + 4, syms['stub_lits_end']),                   # stub literals
            (syms['persist_lits'], syms['persist_lits_end']),  # persistence stub literals
            (syms['chr_lits'], syms['chr_lits_end']),                        # chromatic stub literals
            (syms['chr_lits2'], syms['chr_lits2_end']),
            (syms['pan_lits'], syms['pan_lits_end']),                        # pan stub literals
            (syms['pol_lits'], syms['pol_lits_end']),                        # chromatic poly stub literals
            (syms['pf_lits'], syms['pf_lits_end']), (syms['ps_lits'], syms['ps_lits_end']),
            (syms['pv_lits'], syms['pv_lits_end']),
            *((syms[p], syms[p] + syms['size'][p]) for p in ('mute_path', 'pan_path')),   # paths
            (syms['vari_need_load'], CAVE + cave_len),                     # .cavedata
            (WSPFN, WSPFN_END)] + \
           [ITEMS[it] for it in ITEMS if it.startswith('.') and it != '.entry' and not it.startswith('.text')]   # data items
    bad, seen = [], set()
    for line in dis.splitlines():
        p = line.split('\t')
        if len(p) < 3 or not p[0].strip().endswith(':') or not p[2].strip():
            continue
        a = int(p[0].strip()[:-1], 16)
        m = p[2].split()[0]
        if a in pools or any(lo <= a < hi for lo, hi in data) or m.startswith('.'):
            continue
        seen.add(m)
        if m in DENY or m not in ALLOW:
            bad.append((hex(a), m))
    return bad, seen

_POOLS = {}
def literal_pools(img):
    """Halfword addresses holding literal-pool data: targets of every mov.l/mov.w @(disp,PC) in the image."""
    key = id(img)
    if key not in _POOLS:
        pools = set()
        for i in range(0, len(img) - 1, 2):
            op = (img[i] << 8) | img[i + 1]
            a = BASE + i
            if op >> 12 == 0xD:
                t = (a & ~3) + 4 + (op & 0xFF) * 4; pools.update((t, t + 2))
            elif op >> 12 == 0x9:
                pools.add(a + 4 + (op & 0xFF) * 2)
        _POOLS[key] = pools
    return _POOLS[key]

def branches_into(img, lo, hi):
    """Branches (bra/bsr/bt/bf) from code outside [lo, hi) to inside it (lo included: a call to an area's first
    function counts), ignoring literal-pool words."""
    hits, pools = [], literal_pools(img)
    for i in range(0x800, len(img) - 1, 2):
        a = BASE + i
        if lo <= a < hi or a in pools: continue
        op = struct.unpack('>H', img[i:i + 2])[0]
        if op >> 12 in (0xA, 0xB):
            d = op & 0xFFF; d -= 0x1000 if d & 0x800 else 0; t = a + 4 + 2 * d
        elif op >> 8 in (0x89, 0x8B, 0x8D, 0x8F):
            d = op & 0xFF; d -= 0x100 if d & 0x80 else 0; t = a + 4 + 2 * d
        else:
            continue
        if lo <= t < hi: hits.append((hex(a), hex(t)))
    return hits

def const_loads_into(img, lo, hi, skip):
    """Constant loads (mov.l/mov.w @(disp,PC), mova) from code outside `skip` ranges whose target is in [lo, hi)."""
    pools, hits = literal_pools(img), []
    for i in range(0x800, len(img) - 1, 2):
        op = (img[i] << 8) | img[i + 1]
        a = BASE + i
        if op >> 12 == 0xD or op >> 8 == 0xC7: t = (a & ~3) + 4 + (op & 0xFF) * 4
        elif op >> 12 == 0x9: t = a + 4 + (op & 0xFF) * 2
        else: continue
        # (the target first: the same hits as testing the pools and `skip` first, much faster)
        if lo <= t < hi and a not in pools and not any(s0 <= a < s1 for s0, s1 in skip): hits.append((a, t))
    return hits

def const_loads_into_value(img, value):
    """(load address, pool address) of every mov.l @(disp,PC) in the image that loads `value`."""
    res = []
    for i in range(0x800, len(img) - 1, 2):
        op = (img[i] << 8) | img[i + 1]
        if op >> 12 == 0xD:
            a = BASE + i; t = (a & ~3) + 4 + (op & 0xFF) * 4
            if t + 4 <= BASE + len(img) and struct.unpack('>I', img[t - BASE:t - BASE + 4])[0] == value: res.append((a, t))
    return res

def u32(buf, addr):
    return struct.unpack('>I', buf[addr - BASE:addr - BASE + 4])[0]

def put32(buf, addr, old, new):
    o = addr - BASE
    assert struct.unpack('>I', buf[o:o + 4])[0] == old, f'{addr:#x}: expected {old:#x}'
    buf[o:o + 4] = struct.pack('>I', new)

def slots_of(slot):
    """An EXTRA entry's vtable slots: none (the helper block), one, or one per method of a run of methods."""
    return () if slot is None else slot if isinstance(slot, tuple) else (slot,)

def build(official):
    if hashlib.md5(official).hexdigest() != OFFICIAL_MD5:
        sys.exit('input is not the official SP-404SX system 1.07 sp404sx_up.bin (MD5 mismatch)')
    cave, dump, persist, wsp, helper, dev, extra, syms, dis = compile_all()
    bad, seen = check_instructions(dis, syms, len(cave))
    assert not bad, f'non-SH-2A or unexpected instructions: {bad}'
    assert syms['_start'] == CAVE and CAVE + len(cave) <= CAVE_END
    assert DUMP + len(dump) <= DUMP_END and OSFN + len(persist) <= OSFN_END
    assert WSPFN + len(wsp) <= WSPFN_END and HELPER_CODE + len(helper) <= HELPER_END
    start = lambda n: syms['vma'][n]                    # a piece's section: where it landed
    def limit(n):                                        # its end: the piece's, or in an unpinned area the area's
        a = AREA_OF[n]
        return next(hi for m, lo, hi, *_ in AREAS if m == a) if DIAG and a in DIAG_UNPIN else PIECE[n][1]
    placed_pieces = [pc for _, pc, _ in PLACEMENT if pc in syms['vma'] and pc not in ('vt', 'chopram')]
    if not DIAG:
        assert all(start(pc) == PIECE[pc][0] for pc in placed_pieces if AREA_OF[pc] != pc or pc in ('dev',)), \
            'a section away from its piece start'
    assert start('dev') + len(dev) <= limit('dev') and syms['base_bpm'] == start('dev')
    if not DIAG:                                         # the pinned functions where they are in the baseline
        moved = [n for n, a in BASELINE['pinned'].items() if syms[n] != int(a, 16)]
        assert not moved, f'pinned functions away from their baseline addresses: {moved}'
    # nothing that can run before the card update check lies in a piece no default build had used before N1
    early = [n for n in EARLY for _, lo, hi, *_ in NEW if syms[n] < hi and lo < syms[n] + syms['size'][n]]
    assert not early, f'early functions in a new area: {early}'
    emptied = {pc for _, pc, items in PLACEMENT if not items}           # (N1: everything moved out by REQUESTS)
    for n, lo, hi, slot, ret0 in EXTRA:
        assert start(n) + len(extra[n]) <= limit(n) and (extra[n] or n in HOLE_NAMES or n in emptied or DIAG), \
            f'{n} empty or too big'
    assert syms['vari_path'] >= WSPFN and syms['reval_stub'] == HELPER_CODE and syms['resync'] >= OSFN
    assert DIAG == any(n.startswith('diag') for n in syms), 'the recorder is in the build exactly when DIAG=1'
    for n in NEW_USED:
        assert start(n) + len(extra[n]) <= limit(n), f'{n} too big'
    vt, vtdata, vtd = extra.pop('vt'), extra.pop('vtdata'), syms['vtdata_start']
    assert vt and vtdata and VT + len(vt) <= vtd and vtd % 4 == 0 and vtd + len(vtdata) == syms['vtdata_end'] <= VT_END
    assert vtd <= syms['chop_st'] and syms['chop_st'] + syms['size']['chop_st'] <= syms['vtdata_end'], 'chop_st in the block'
    load_stub, tick_stub = syms['load_stub'], syms['tick_stub']
    disp_stub, ev_stub, fill_fwd, fill_rev, dump_ok = (syms[n] for n in ('disp_stub', 'ev_stub', 'fill_fwd', 'fill_rev', 'dump_ok'))

    img, tag = sp404fw.unpack(official)
    new = bytearray(img)
    co, do_ = CAVE - BASE, DUMP - BASE
    assert new[co:CAVE_END - BASE] == bytes(CAVE_END - CAVE), 'cave not empty'
    assert new[do_:do_ + 4] == bytes.fromhex('2fe64f22'), 'debug dump prologue not found'
    assert not branches_into(img, DUMP, DUMP_END), 'something branches into the reclaimed debug dump'
    assert not branches_into(img, HELPER, DUMP_END), 'something branches into the dead filename helper'
    for lo, hi in ((OSFN, OSFN_END), (WSPFN, WSPFN_END)):
        assert not branches_into(img, lo, hi), f'something branches into {lo:#x}'
        assert not const_loads_into(img, lo, hi, [(lo, hi)]), f'constant loads into {lo:#x}'
        ptr = [hex(BASE + i) for i in range(0, len(img) - 3, 4) if lo <= struct.unpack('>I', img[i:i + 4])[0] < hi]
        assert not ptr, f'pointers into {lo:#x}: {ptr}'
        assert img[lo - BASE:lo - BASE + 2] == b'\x4f\x22', f'{lo:#x} is not the expected function start'
    # factory test page method: no branch, constant load or pointer reaches it except its vtable slot
    assert not branches_into(img, DEV_METHOD, DEV_END), 'something branches into the test page method'
    assert not const_loads_into(img, DEV, DEV_END, [(DEV_METHOD, DEV_END)]), 'constant loads into the reused part'
    ptr = [BASE + i for i in range(0, len(img) - 3, 4) if DEV_METHOD <= struct.unpack('>I', img[i:i + 4])[0] < DEV_END]
    assert ptr == [DEV_SLOT], f'pointers into the test page method: {[hex(p) for p in ptr]}'
    assert img[DEV_METHOD - BASE - 4:DEV_METHOD - BASE + 2] == bytes.fromhex('006b 0009 4f22'), 'method boundary'
    assert img[DEV_END - BASE:DEV_END - BASE + 8] == bytes.fromhex('e004 006b e000 006b'), 'next methods'
    ctor_loads = [a for vt in TEST_VTABLES for a, _ in const_loads_into_value(img, vt)]
    # the pool-sharing blocks: only the listed branches reach each (from other reclaimed areas), only the listed words
    # point into it (each loaded only from other reclaimed areas), and the loads into it from outside land exactly on
    # the kept words; its areas lie inside it, clear of them
    other = [(l0, h0) for m, l0, h0, *_ in PIECES if m not in HOLE_NAMES and m != 'chopram']
    inother = lambda a: any(l0 <= a < h0 for l0, h0 in other)
    for (hlo, hhi), srcs, ptrs, keep, names in POOL_HOLES:
        br = sorted(int(a, 16) for a, _ in branches_into(img, hlo, hhi))
        assert br == sorted(srcs) and all(inother(a) for a in br), f'branches into the pool block {hlo:#x}: {br}'
        pt = [BASE + i for i in range(0, len(img) - 3, 2) if hlo <= struct.unpack('>I', img[i:i + 4])[0] < hhi
              and not hlo <= BASE + i < hhi]
        assert pt == sorted(ptrs), f'pointers into the pool block {hlo:#x}: {[hex(p) for p in pt]}'
        for p in ptrs:
            ld = const_loads_into(img, p, p + 4, [])
            assert ld and all(inother(a) and t == p for a, t in ld), f'loads of the pointer {p:#x}: {ld}'
        kept = set()
        for a, t in const_loads_into(img, hlo, hhi, [(hlo, hhi)] + (other if keep is None else [])):
            kept.update(range(t, t + (4 if img[a - BASE] >> 4 == 0xD else 2)))
        assert kept == {x for k, n in keep or () for x in range(k, k + n)}, f'pool block {hlo:#x}: loaded words {sorted(kept)}'
        for n, lo, hi, *_ in PIECES:
            if n in names:
                assert hlo <= lo < hi <= hhi and not any(lo <= x < hi for x in kept) and lo % 4 == 0, f'{n} in the pool block'
    for n, lo, hi, slot, ret0 in EXTRA:
        if n in HOLE_NAMES: continue
        if slot is None:                                   # a helper block
            srcs, span, before, *lits = HELPER_BLOCKS[n]
            lits = lits[0] if lits else ()
            br = branches_into(img, lo, hi)
            assert sorted(int(a, 16) for a, _ in br) == sorted(srcs), f'branches into {n}: {br}'
            if span is None:                               # callers only in areas reclaimed already (other EXTRA items)
                inr = lambda a: any(l0 <= a < h0 for m, l0, h0, _, _ in EXTRA if m != n)
                assert (srcs or lits) and all(inr(a) for a in (*srcs, *lits)), f'{n} callers'
                s0, s1 = lo, lo                            # (no span of its own)
                okload = inr
            else:
                s0, s1 = span
                assert all(s0 <= a < s1 for a in srcs) and not [a for a in ctor_loads if s0 <= a < s1], f'{n} callers'
                assert not branches_into(img, s0, s1), f'something branches into the callers of {n}'
                sp = [BASE + i for i in range(0, len(img) - 3, 4) if s0 <= struct.unpack('>I', img[i:i + 4])[0] < s1]
                assert all(TEST_VT_AREA[0] <= p < TEST_VT_AREA[1] for p in sp), f'pointers into the callers of {n}: {sp}'
                assert all(s0 <= p < s1 for p in lits), f'pointers into {n}'
                okload = lambda a, s0=s0, s1=s1: s0 <= a < s1
            assert not const_loads_into(img, lo, hi, [(lo, hi)]), f'constant loads into {n}'
            assert [BASE + i for i in range(0, len(img) - 3, 4) if lo <= struct.unpack('>I', img[i:i + 4])[0] < hi] == \
                sorted(lits), f'pointers into {n}'
            assert all(okload(a) for p in lits for a, _ in const_loads_into(img, p, p + 4, [])), f'loads of pointers into {n}'
            if before is not None:
                assert img[lo - BASE - 4:lo - BASE] == before and img[lo - BASE:lo - BASE + 2] == bytes.fromhex('2f96'), f'{n} start'
            else:
                assert img[lo - BASE:lo - BASE + 2] == bytes.fromhex('4f22') and (img[lo - BASE - 2:lo - BASE] in
                    (bytes.fromhex('0009'), bytes.fromhex('006b')) or lo - 2 in literal_pools(img)), f'{n} start'
                assert (img[hi - BASE - 2:hi - BASE] == bytes.fromhex('006b') or                 # rts/n, or
                        img[hi - BASE - 4:hi - BASE] == bytes.fromhex('006b 0009')) and \
                    img[hi - BASE:hi - BASE + 2] == bytes.fromhex('4f22'), f'{n} end'           # then a function
            continue
        assert not branches_into(img, lo, hi), f'something branches into {n}'
        loads = const_loads_into(img, lo, hi, [(lo, hi)])
        if n in POOL_SPANS:
            s0, s1 = POOL_SPANS[n]
            assert s1 == lo and all(s0 <= a < s1 for a, _ in loads), f'constant loads into {n} from outside its span'
            assert not [b for b in branches_into(img, s0, hi) if not any(a <= int(b[0], 16) < z for _, a, z, _, _ in EXTRA)], \
                f'something branches into the span of {n}'   # span + area: only from other test page areas
            assert not [a for a in ctor_loads if s0 <= a < s1], f'a constructor in the span of {n}'
            sp = [BASE + i for i in range(0, len(img) - 3, 4) if s0 <= struct.unpack('>I', img[i:i + 4])[0] < s1]
            assert all(TEST_VT_AREA[0] <= p < TEST_VT_AREA[1] for p in sp), f'pointers into the span of {n}: {sp}'
            assert img[hi - BASE:hi - BASE + 4] in (bytes(4), bytes.fromhex('e000 006b')) or hi + 4 == ret0 or \
                any(a == hi for _, a, *_ in EXTRA), f'{n} end'
        else:
            assert not loads, f'constant loads into {n}'
            assert img[hi - BASE - 2:hi - BASE] == bytes.fromhex('006b') or \
                img[hi - BASE - 4:hi - BASE] == bytes.fromhex('006b 0009'), f'{n} end'
        ptr = [BASE + i for i in range(0, len(img) - 3, 4) if lo <= struct.unpack('>I', img[i:i + 4])[0] < hi]
        ss = slots_of(slot)                                # only the methods' own vtable slots, the first at `lo`
        assert ptr == sorted(ss) and u32(img, ss[0]) == lo and all(TEST_VT_AREA[0] <= s < TEST_VT_AREA[1] for s in ss), \
            f'pointers into {n}: {[hex(p) for p in ptr]}'
        assert img[lo - BASE:lo - BASE + 2] in (bytes.fromhex('4f22'), bytes.fromhex('006b')) and (img[lo - BASE - 2:lo - BASE] in
            (bytes.fromhex('0009'), bytes.fromhex('006b')) or lo - 2 in literal_pools(img)), f'{n} start'   # 006b: a method that only returns
        assert img[ret0 - BASE:ret0 - BASE + 4] == bytes.fromhex('e000 006b'), f'{n} return-0 method'
    # the test pages' vtable block (chop mode). Its ends; every word of the image that points into it is inside it, or
    # is a constructor's literal of a vtable (stored into the page object, loaded nowhere else), or a literal loaded
    # only by test page code in the areas checked above
    assert img[VT_END - BASE - 12:VT_END - BASE] == b'CHMITools\0\0\0' and u32(img, VT) == 0 and u32(img, VT + 4) == 0x0C12F6F8, 'vtable block'
    assert all(VT <= v < VT_END for v in TEST_VTABLES) and TEST_VT_AREA[0] == VT and TEST_VT_AREA[1] <= VT_END
    dead = [(lo, hi) for _, lo, hi, _, _ in EXTRA] + [(DEV_METHOD, DEV_END), *POOL_SPANS.values()]
    loaders = {}
    for a, t in const_loads_into(img, BASE, BASE + len(img), []): loaders.setdefault(t, []).append(a)
    for i in range(0, len(img) - 3, 2):
        v, a = struct.unpack('>I', img[i:i + 4])[0], BASE + i
        if not VT <= v < VT_END or VT <= a < VT_END: continue
        ld = loaders.get(a, [])
        assert a % 4 == 0 and ld and (all(any(lo <= x < hi for lo, hi in dead) for x in ld) or
                                      (v in TEST_VTABLES and all(x in ctor_loads for x in ld))), \
            f'{a:#x} points into the vtable block ({v:#x}), loaded at {[hex(x) for x in ld]}'
    assert sorted(v for v in TEST_VTABLES) == sorted({u32(img, t) for a in ctor_loads for t in
                                                      [(a & ~3) + 4 + (img[a - BASE + 1]) * 4]}), 'constructors'
    ours_all = [(lo, hi) for n, lo, hi, *_ in PIECES if n != 'chopram']
    for n, lo, hi, kind, _ in NEW:                         # step 2's pieces: code nothing can reach any more
        if kind == 'code':
            why = dead_code(img, lo, hi, ours_all)
            assert why is None, f'{n} ({lo:#x}..{hi:#x}) is not dead: {why}'
    assert _fx_modes(img), 'fxtab: the live effects table and its mode word'
    check_hooks(img)                                       # every patch site (HOOKS)
    # every constant load from live code into the reclaimed area must be one we relocate
    loads = const_loads_into(img, DUMP, DUMP_END, [(HELPER, DUMP_END)])
    expect = sorted((m[0], m[3]) for m in LIT_MOVES)
    assert sorted(loads) == expect, f'unexpected constant loads into the reclaimed area: {[(hex(a), hex(t)) for a, t in loads]}'
    new[co:co + len(cave)] = cave
    new[do_:do_ + len(dump)] = dump
    new[OSFN - BASE:OSFN - BASE + len(persist)] = persist
    new[WSPFN - BASE:WSPFN - BASE + len(wsp)] = wsp
    new[HELPER_CODE - BASE:HELPER_CODE - BASE + len(helper)] = helper
    new[start('dev') - BASE:start('dev') - BASE + len(dev)] = dev
    put32(new, DEV_SLOT, DEV_METHOD, DEV_RET0)
    for n, lo, hi, slot, ret0 in EXTRA:
        new[start(n) - BASE:start(n) - BASE + len(extra[n])] = extra[n]
        for s in slots_of(slot): put32(new, s, u32(img, s), ret0)
    new[VT - BASE:VT - BASE + len(vt)] = vt                 # over the test pages' vtables (and the slots set above)
    new[vtd - BASE:vtd - BASE + len(vtdata)] = vtdata
    for n in FILL:                                      # a filled piece: all of it, then its sections over it
        new[PIECE[n][0] - BASE:PIECE[n][1] - BASE] = bytes([FILL_BYTE]) * (PIECE[n][1] - PIECE[n][0])
    for n in NEW_USED:
        new[start(n) - BASE:start(n) - BASE + len(extra[n])] = extra[n]
    # Roland's heap starts CHOPRAM_LEN higher: chop mode's slots and pan's glide state below it (both builds)
    # all of it cleared by the first tick past the UI guard (ram_lo .. ram_hi, word-aligned): chop mode's slots first
    assert syms['ram_lo'] == syms['chop_tab'] == CHOPRAM and \
        syms['ram_lo'] % 4 == 0 and syms['ram_hi'] % 4 == 0 and syms['ram_hi'] <= CHOPRAM + CHOPRAM_LEN and \
        all(syms['ram_lo'] <= syms[n] and syms[n] + syms['size'][n] <= syms['ram_hi']
            for n in ('vari_tab', 'vari_dirty_ms', 'vari_vs', 'vari_snap', 'pan_tab', 'pan_gl')), 'heap RAM layout'
    changed = apply_hooks(img, new, syms)                 # every patch site (HOOKS)
    hdr = open(os.path.join(SRC, 'ext.h')).read()
    assert f'#define EXT_BASE    {EXTRAM:#010X}u'.replace('0X', '0x') in hdr and f'#define EXT_MAX     {EXT_MAX:#x}u' in hdr, 'ext.h'
    ends = [EXTRAM + EXT_MAX, *(b + n for _, _, b, n in PLUGINS)]
    assert [b for _, _, b, _ in PLUGINS] == ends[:-1] and ends[-1] == EXTRAM + EXTRAM_LEN, 'the plugins fill the extension RAM'
    hsrc = open(os.path.join(SRC, 'browser', 'host.c')).read()
    assert all(f'"/404NEXT/{f}"' in hsrc and re.search(rf'{b:#010X}u, +{n:#x} '.replace('0X', '0x'), hsrc) for _, f, b, n in PLUGINS), 'host.c slots'
    # the pattern render sets its pad's speed itself (render.c, VARI_TAB)
    rsrc = open(os.path.join(SRC, 'render', 'render.c')).read()
    assert all(f'){a:#010X})'.replace('0X', '0x') in rsrc for a in (syms['vari_tab'], syms['vari_dirty_ms'])), 'render.c: the speeds'
    # the conversion sets its pads' mute groups itself (convert.c, MUTE_TAB)
    csrc = open(os.path.join(SRC, 'convert', 'convert.c')).read()
    assert f'#define MUTE_TAB   ((unsigned char *){syms["mute_st"] + 4:#010X})'.replace('0X', '0x') in csrc, 'convert.c: the mute groups'
    # how step entry tells a slice's pad (steps.c, st_slice): by the pointers chop mode moves
    rom, plg = (open(os.path.join(SRC, f)).read() for f in ('roland.h', 'plugin.h'))
    for n in ('PADPTR', 'PADINFO'):
        at = [set(re.findall(rf'#define {n} .*\)(0x[0-9A-F]+)\)', t)) for t in (rom, plg)]
        assert len(at[0]) == 1 and at[0] == at[1], f'plugin.h: {n}'
    old = b''.join(img[a - BASE:a - BASE + 2] for a, _ in LIVE_RESAMPLE)
    assert hashlib.sha256(old).hexdigest()[:16] == LIVE_OLD_SHA, 'live resample sites'
    assert u32(img, LIVE_REQ_LIT) == LIVE_REQ_FN and (LIVE_REC[0] & ~3) + 4 + 0x56 * 4 == LIVE_REQ_LIT, 'request literal'
    assert [BASE + i for i in range(0, len(img) - 3, 4) if struct.unpack('>I', img[i:i + 4])[0] == LIVE_METHOD[0]] == \
        [0x0C12F2AC], 'the resample page method is reached only through its vtable slot'
    for lo, hi in (LIVE_METHOD, LIVE_REC):
        assert not branches_into(img, lo, hi) and not const_loads_into(img, lo, hi, []), f'into {lo:#x}'
    for a, op in LIVE_RESAMPLE:
        new[a - BASE:a - BASE + 2] = struct.pack('>H', op)
        changed |= {a - BASE, a - BASE + 1}      # planned: the check of every changed byte below
    if not DIAG:                                         # every patch site of the baseline gets what it gets there
        got = {f'{s:#010x}': f'{hook_value(h, syms):#x}' for h in HOOKS if h['to'] is not None for s in h['sites']}
        bad = sorted(s for s in BASELINE['sites'] if got.get(s) != BASELINE['sites'][s])
        assert not bad, f'patch sites not as in the baseline: {bad}'
        NEW_SITES[:] = sorted(s for s in got if s not in BASELINE['sites'])   # (a feature's: into the baseline after
                                                                             #  the hardware OK)
        # the audio path: its functions' bytes as in the baseline, where they are in it (literal pools included: what
        # they call and read hasn't moved either)
        bad = [it for it, h in BASELINE['audio'].items() if it not in ITEMS or int(BASELINE['fixed'][it], 16) !=
               ITEMS[it][0] or hashlib.sha256(bytes(new[ITEMS[it][0] - BASE:ITEMS[it][1] - BASE])).hexdigest() != h]
        assert not bad, f'audio path not as in the baseline: {bad}'
    # no pointer to the dump or fill routines left anywhere except in our own code and stub literals
    for target in (DUMP, FILL_FWD, FILL_REV):
        left = [hex(BASE + i) for i in range(0, len(new) - 3, 4)
                if struct.unpack('>I', new[i:i + 4])[0] == target and not any(
                    lo - BASE <= i < hi - BASE for lo, hi in ((CAVE, CAVE_END), (DUMP, DUMP_END), (OSFN, OSFN_END),
                                                               (HELPER_CODE, HELPER_END), (DEV, DEV_END),
                                                               *((start(n), start(n) + len(extra[n])) for n, *_ in EXTRA),
                                                               *((start(n), start(n) + len(extra[n])) for n in NEW_USED)))]
        assert not left, f'{target:#x} still referenced at {left}'
    assert not const_loads_into(img, CAVE, CAVE_END, []), 'constant loads into the free area'

    # after patching: no live code outside our areas loads a constant from inside them
    ours = [(CAVE, CAVE_END), (DUMP, DUMP_END), (HELPER, HELPER_END), (DISP, DISP + 12),
            (OSFN, OSFN_END), (WSPFN, WSPFN_END), (DEV_METHOD, DEV_END), (VT, VT_END)] + [(lo, hi) for _, lo, hi, _, _ in EXTRA] + \
           [(lo, hi) for _, lo, hi, *_ in NEW]
    for lo, hi in ((DUMP, DUMP_END), (CAVE, CAVE_END), (DISP, DISP + 12), (OSFN, OSFN_END), (WSPFN, WSPFN_END),
                   (HELPER_CODE, HELPER_END), (DEV, DEV_END), *[(lo, hi) for _, lo, hi, _, _ in EXTRA],
                   *[(lo, hi) for _, lo, hi, *_ in NEW]):
        # a literal-pool word of the stock image stays data even when its only loader was in an area we reused
        stray = [(a, t) for a, t in const_loads_into(bytes(new), lo, hi, ours + ([(DATA_START, BASE + len(new))] if lo >= DATA_START else []))
                 if a not in literal_pools(img) and not any(s0 <= a < s1 for s0, s1 in POOL_SPANS.values())]
        assert not stray, f'constant loads into {lo:#x}: {[(hex(a), hex(t)) for a, t in stray]}'
    hooks = {s: hook_value(h, syms) for h in HOOKS if h['kind'] in ('literal', 'slot') and h.get('planned', True)
             for s in h['sites']}                          # planned entries
    # (a hook's own site may point at its stub, wherever the packer put it)
    left = [hex(BASE + i) for i in range(0, len(new) - 3, 4) for v in [struct.unpack('>I', new[i:i + 4])[0]]
            if DEV_METHOD <= v < DEV_END and not any(lo - BASE <= i < hi - BASE for lo, hi in ours)
            and hooks.get(BASE + i) != v]
    assert not left, f'pointers into the reused test page method: {left}'
    # the vtable block: outside our areas only stock words (checked above: constructors' literals and literals of
    # dead test page code) and our hooks point into it
    left = [hex(BASE + i) for i in range(0, len(new) - 3, 2) for v in [struct.unpack('>I', new[i:i + 4])[0]]
            if VT <= v < VT_END and not any(a - BASE <= i < b - BASE for a, b in ours)
            and new[i:i + 4] != img[i:i + 4] and hooks.get(BASE + i) != v]
    assert not left, f'pointers into the vtable block: {left}'
    # (a pool block's listed pointer words stay as stock: their only loaders were in areas now ours, checked above)
    hole_ptrs = {p for _, _, ptrs, _, _ in POOL_HOLES for p in ptrs}
    for n, lo, hi, slot, ret0 in EXTRA:
        left = [hex(BASE + i) for i in range(0, len(new) - 3, 4) if lo <= struct.unpack('>I', new[i:i + 4])[0] < hi
                and not any(a - BASE <= i < b - BASE for a, b in ours)
                and hooks.get(BASE + i) != struct.unpack('>I', new[i:i + 4])[0]
                and not (BASE + i in hole_ptrs and new[i:i + 4] == img[i:i + 4])]
        assert not left, f'pointers into {n}: {left}'
    for site, _, new_op, old_lit, new_lit in LIT_MOVES:
        assert new[new_lit - BASE:new_lit - BASE + 4] == img[old_lit - BASE:old_lit - BASE + 4]
    for n, lo, hi, kind, _ in NEW:
        # a step-2 piece the build doesn't use: no section, the stock bytes
        used = n in NEW_USED or n in FILL or (DIAG and kind == 'code')   # (diagnostics builds: code flows into them)
        if not used:
            assert n not in {pc for _, pc, _ in PLACEMENT} and new[lo - BASE:hi - BASE] == img[lo - BASE:hi - BASE], f'{n} not empty'
        if kind == 'rodata':
            why = dead_data(img, new, lo, hi, ours_all)
            assert why is None, f'{n} ({lo:#x}..{hi:#x}) is not dead: {why}'
    assert all(new[x - BASE] == img[x - BASE] for _, _, _, keep, _ in POOL_HOLES for k, m in keep or () for x in range(k, k + m)), \
        'a kept pool word of a pool block changed'

    out, rewritten = sp404fw.splice(official, bytes(new))
    img2, tag2 = sp404fw.unpack(out)
    assert img2 == bytes(new) and tag2 == tag
    L = struct.unpack('>I', out[:4])[0]
    assert sum(out[4:L - 2]) & 0xFFFF == struct.unpack('>H', out[L - 2:L])[0]
    assert out[L:L + 16] == b'Roland MI059APLI' and b'localInfo:' not in out[L - 128:L]
    diff = [i for i in range(len(img)) if img[i] != img2[i]]
    allowed = (set(range(co, co + len(cave))) | set(range(do_, do_ + len(dump))) | changed |
               set(range(OSFN - BASE, OSFN - BASE + len(persist))) | set(range(WSPFN - BASE, WSPFN - BASE + len(wsp))) |
               set(range(HELPER_CODE - BASE, HELPER_CODE - BASE + len(helper))) |
               {DEV_SLOT - BASE + k for k in range(4)} | set(range(start('dev') - BASE, start('dev') - BASE + len(dev))) |
               {x - BASE for n, lo, hi, slot, ret0 in EXTRA for x in (*range(start(n), start(n) + len(extra[n])), *(x for s in slots_of(slot) for x in range(s, s + 4)))} |
               set(range(VT - BASE, VT - BASE + len(vt))) | set(range(vtd - BASE, vtd - BASE + len(vtdata))) |
               {x - BASE for n in NEW_USED for x in range(start(n), start(n) + len(extra[n]))} |
               {x - BASE for n in FILL for x in range(*PIECE[n])})
    assert set(diff) <= allowed, [hex(BASE + d) for d in diff if d not in allowed]
    info = dict(extra={n: len(b) for n, b in extra.items()}, dev=len(dev), cave=len(cave), dump=len(dump), diff=len(diff), rewritten=rewritten, seen=sorted(seen),
                stubs=dict(disp=disp_stub, ev=ev_stub, fill_fwd=fill_fwd, fill_rev=fill_rev, dump_ok=dump_ok),
                ram=(syms['ram_lo'], syms['ram_hi']), persist=len(persist), wsp=len(wsp), helper=len(helper),
                vt=(len(vt), vtd - VT, len(vtdata), VT_END - vtd),
                load_stub=load_stub, tick_stub=tick_stub, free=syms['free'])
    return out, info

if __name__ == '__main__':
    ap = argparse.ArgumentParser()
    ap.add_argument('official', nargs='?'); ap.add_argument('-o', default='out/sp404sx_up.bin')
    ap.add_argument('--probe', action='store_true',
                    help="also build the WSP probe, a debug extension file, as probe/BROWSER.BIN next to the update file")
    ap.add_argument('--robot', action='store_true',
                    help="also build the test robot, a debug extension file, as robot/BROWSER.BIN next to the update file")
    ap.add_argument('--sites', action='store_true', help="write HOOKS into docs/DEVELOPMENT.md's patch-site table")
    a = ap.parse_args()
    if a.sites:                                          # the table between its two markers, nothing else
        doc = os.path.join(HERE, '..', '..', 'docs', 'DEVELOPMENT.md')
        s, m0, m1 = open(doc).read(), '<!-- patch sites: begin (build.py --sites) -->\n', '<!-- patch sites: end -->\n'
        open(doc, 'w').write(s[:s.index(m0) + len(m0)] + sites_table() + s[s.index(m1):])
        sys.exit(0)
    if not a.official: ap.error('the official sp404sx_up.bin is needed')
    if DIAG:
        print('DIAGNOSTICS BUILD (DIAG=1 in the environment): baseline checks skipped, the recorder included; never a release',
              file=sys.stderr)
    out, info = build(open(a.official, 'rb').read())
    os.makedirs(os.path.dirname(a.o) or '.', exist_ok=True)
    open(a.o, 'wb').write(out)
    print(f'wrote {a.o} ({len(out)} bytes, MD5 {hashlib.md5(out).hexdigest()})')
    browser = build_browser()
    bp = os.path.join(os.path.dirname(a.o), 'BROWSER.BIN')
    open(bp, 'wb').write(browser)
    print(f'wrote {bp} ({len(browser)} of {EXT_MAX} B); copy it to the card as /404NEXT/BROWSER.BIN')
    for name, (f, mem, room) in build_plugins().items():
        pp = os.path.join(os.path.dirname(a.o), name)
        open(pp, 'wb').write(f)
        print(f'wrote {pp} ({len(f)} B, {mem} of {room} B in memory); copy it to the card as /404NEXT/{name}')
    if a.probe:
        probe = build_probe()
        pp = os.path.join(os.path.dirname(a.o), 'probe', 'BROWSER.BIN')
        os.makedirs(os.path.dirname(pp), exist_ok=True)
        open(pp, 'wb').write(probe)
        print(f'wrote {pp} ({len(probe)} of {EXT_MAX} B), the WSP probe: a debug build, never released. For a test '
              'session only, copy it to the card as /404NEXT/BROWSER.BIN in place of the browser\'s')
    if a.robot:
        robot = build_robot()
        pp = os.path.join(os.path.dirname(a.o), 'robot', 'BROWSER.BIN')
        os.makedirs(os.path.dirname(pp), exist_ok=True)
        open(pp, 'wb').write(robot)
        print(f'wrote {pp} ({len(robot)} of {EXT_MAX} B), the test robot: a debug build, never released. '
              'scripts/hardware-test-3.10-kit.sh puts it on the test card')
    print(f"free area: {info['cave']} of {CAVE_END - CAVE} B code/data; heap RAM tables {info['ram'][0]:#x}..{info['ram'][1]:#x} "
          f"(cleared at the first tick past the UI guard); "
          f"reclaimed area: {info['dump']} of {DUMP_END - DUMP} B")
    print(f"program bytes changed: {info['diff']}; Roland tokens rewritten: {info['rewritten']}")
    print('stubs:', {k: hex(v) for k, v in info['stubs'].items()}, 'load', hex(info['load_stub']), 'tick', hex(info['tick_stub']))
    print(f"OS routine area: {info['persist']} of {OSFN_END - OSFN} B; effects area: {info['wsp']} of {WSPFN_END - WSPFN} B; "
          f"helper: {info['helper']} of {HELPER_END - HELPER_CODE} B; test-page areas: {info['dev']} of {DEV_END - DEV} B, {info['extra']}")
    print(f"vtable block (chop mode): code {info['vt'][0]} of {info['vt'][1]} B, "
          f"data {info['vt'][2]} of {info['vt'][3]} B")
    print('instructions used:', ' '.join(info['seen']))
    big = sorted(info['free'], key=lambda p: (p[0] - p[1], p[0]))[:8]
    print(f"free: {sum(e - s for s, e in info['free'])} B in {len(info['free'])} pieces; the largest: " +
          ', '.join(f'{e - s} B at {s:#x}' for s, e in big) + f"; gaps the anchors leave in sections: {GAPS} B")
    if DIAG: print('DIAGNOSTICS BUILD: not a release')
    if NEW_SITES: print('patch sites not in the baseline (new):', ' '.join(NEW_SITES))
    for it, n, old, to in MOVES:
        print(f'packer: {it} ({n} B) {"from " + old if old else "(not in PLACEMENT)"} -> {to}')
