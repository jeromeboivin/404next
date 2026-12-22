"""SP-404SX/A EXTRAfirmware: release build.

Compiles the firmware code in src/firmware (SH cross toolchain, see docs/DEVELOPMENT.md), places it into the
official SP-404SX system 1.07 image and writes a new sp404sx_up.bin. Every patch site is checked against the
stock bytes first, and the result is checked before it is written:
  * the instructions we generate are all valid SH-2A (allow-list);
  * nothing in Roland's code branches into, points into or loads constants from the areas we reuse;
  * every changed byte is inside a planned patch area;
  * the update container re-decodes to the new image and its checksum and tag are valid.

Patches on top of stock 1.07 (addresses in the unpacked image, loaded at 0x0C080000):
  * free 1 KB at 0x0C080400 (above vector 255): entry stubs, UI code, RAM (per-pad speed, per-voice state)
  * reclaimed hidden PAD_INFO debug dump 0x0C089EF4..0x0C08A35F: resampler + fill wrapper; its two callers'
    literals (0x0C0CFE48 / 0x0C0C26FC) -> a `return 1` stub; two literals of the PAD_INFO save routine that
    lived there are moved into the dead filename helper 0x0C089E9C
  * unreferenced OS routine 0x0C0EB5A0 (persistence), unreferenced effects method 0x0C0A9558 (ratio table, path)
  * factory test mode disabled at boot (0x0C0D1852); methods of CPageTestDevice / CPageTestMidi / CPageTestLED
    reused for code, their vtable slots pointed at the same page's `return 0` method
  * CPageSmplEdit (TIME/BPM page): event vtable slot 0x0C12F414 -> ev_stub; 12-byte trampoline at 0x0C0CB5D4 ->
    disp_stub; light (0x0C0CBF0C) and refresh (0x0C0CC0E6) mode ranges extended to the CTRL 3 view
  * fill() slot of all 10 CSmplCharge vtables -> fill_fwd / fill_rev (wrapping Roland's 0x0C0914B8 / 0x0C0921FC)
  * version screen text 1.07 -> 3.00 (0x0C0F1142, 0x0C0F116C)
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
    (0x0C0C01CC..0x0C0C02A7, chopw). CHOP_STAGE=A builds test build A: the menu only, none of these hooks

usage: python3 src/tools/build.py official/sp404sx_up.bin [-o out/sp404sx_up.bin]
       CHOP_STAGE=A python3 src/tools/build.py ...   (chop mode test build A: its menu only)
"""
import argparse, hashlib, os, re, struct, subprocess, sys
HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import sp404fw
from sha import movl_pc, jmp, nop, long

OFFICIAL_MD5 = '96a4e2622738acd48cbbbfc667ebcfe5'
BASE = 0x0C080000
CAVE, CAVE_END = 0x0C080400, 0x0C080800
DUMP, DUMP_END = 0x0C089EF4, 0x0C08A360
SRC = os.path.join(HERE, '..', 'firmware')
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
# CPageTestDevice method 5 (0x0C0CF568..0x0C0CF7B3) is only reachable through its vtable slot. Its first part
# keeps the page's shared literal pool (0x0C0CF5D0..0x0C0CF61F), so only 0x0C0CF620.. is reused. The slot
# is pointed at the page's own `return 0` method (0x0C0CF7B8) in case the page were ever shown.
DEV_METHOD, DEV, DEV_END = 0x0C0CF568, 0x0C0CF620, 0x0C0CF7B4
DEV_SLOT, DEV_RET0 = 0x0C130318, 0x0C0CF7B8
# TIME/BPM LED: `mov #6,r4` (mode-1 <= 6, i.e. modes 5..7 light LED 22) -> `mov #7,r4` (modes 5..8)
LED_RANGE, LED_RANGE_OLD, LED_RANGE_NEW = 0x0C0CBF0C, bytes.fromhex('e406 3346 8b09'), 0xE407
# Page refresh (vtable method 5): `mov #2,r4; add #-5,r3; cmp/hi` (modes 5..7) -> `mov #3,r4` (modes 5..8)
REFRESH_RANGE, REFRESH_OLD, REFRESH_NEW = 0x0C0CC0E6, bytes.fromhex('e402 73fb 3346 890e'), 0xE403
# Version screen (hold MARK at power-on): Roland's text routine 0x0C0F112C turns the version number 107 into
# digits by adding '0'. The number itself (0x0C0F1128, also read by the removed test pages) stays 107; only
# the text changes: last digit 7 + 0x29 = '0', middle digit 0 + 0x30 = '0', first digit 1 + 0x32 = '3': 3.00.
VERSION_TEXT = ((0x0C0F1142, 0x7030, 0x7029),   # add #48,r0 -> add #41,r0 (ones digit: '7' -> '0')
                (0x0C0F115A, 0x7030, 0x7030),   # add #48,r0 stays (tens digit: '0')
                (0x0C0F116C, 0x7030, 0x7032))   # add #48,r0 -> add #50,r0 (hundreds digit: '1' -> '3')
# More test page methods with no literal pool used from outside, no branch in, one vtable pointer:
# (section, start, end, vtable slot, the same page's `return 0` method). An area made of a page's consecutive
# methods lists all their vtable slots (each method's own; every one is pointed at `return 0`).
EXTRA = (('midi', 0x0C0CDDDC, 0x0C0CDEBC, 0x0C12FD24, 0x0C0CE074),     # CPageTestMidi method 2
         ('led',  0x0C0CD768, 0x0C0CD8FC, (0x0C12F97C, 0x0C12F984, 0x0C12F98C, 0x0C12F994, 0x0C12F99C, 0x0C12F9A4),
          0x0C0CD900),                                                  # CPageTestLED methods 0..5
         # chromatic mode: more methods of the factory test pages (unreachable since test mode is off)
         ('chra', 0x0C0CEE04, 0x0C0CEF44, (0x0C130144, 0x0C13014C), 0x0C0CEF48),   # CPageTestVer methods 4..5
         ('chrb', 0x0C0CD4D0, 0x0C0CD55C, 0x0C12F89C, 0x0C0CD740),     # CPageTestExtract method 2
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
         ('chrs', 0x0C0CD474, 0x0C0CD4BC, 0x0C12F88C, 0x0C0CD740),     # CPageTestExtract method 0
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
         ('chopy', 0x0C0BDAA8, 0x0C0BDBC8, None, None),
         # pan's glide: two more helpers called only from chrx / chry code (through literals); see HELPER_BLOCKS
         ('chopz', 0x0C0BDC4C, 0x0C0BDCA0, None, None))
# Helper blocks: (the only branches into the block, the span of test page methods they all come from (no constructor,
# reached only through test vtables), the 4 bytes before the block or None for "after a pool word / rts / nop").
# chrw: from CPageTestVer methods; 4 of them are inside chrl, which is replaced by our code. muted / mutee: from the
# methods that are mutea / chrp + muteb. pand: from CPageTestDevice method 5 (dev), 0x0C0CF3B0 twice, 0x0C0CF3CC ten times.
HELPER_BLOCKS = {'chrw': ((0x0C0CEC9E, 0x0C0CECA8, 0x0C0CECB4, 0x0C0CECB8, 0x0C0CED4C, 0x0C0CEE4C), (0x0C0CEC38, 0x0C0CEF48),
                          bytes.fromhex('0c0b f920')),
                 'muted': ((0x0C0CF290, 0x0C0CF2A0, 0x0C0CF2CC), (0x0C0CF1BC, 0x0C0CF304), None),
                 'mutee': ((0x0C0CE75C, 0x0C0CE826), (0x0C0CE720, 0x0C0CE834), None),
                 'pand': ((0x0C0CF5C8, 0x0C0CF626, 0x0C0CF644, 0x0C0CF662, 0x0C0CF6AE, 0x0C0CF6D2, 0x0C0CF6F6, 0x0C0CF71A,
                           0x0C0CF73E, 0x0C0CF762, 0x0C0CF786, 0x0C0CF7A6), (DEV_METHOD, DEV_END), None),
                 # chopw: no branch in; called through the literals 0x0C0CF614 (-> 0x0C0C0298, loaded at 0x0C0CF530 in
                 # chrm and 0x0C0CF5B6) and 0x0C0CF61C (-> 0x0C0C01CC, loaded at 0x0C0CF584), both in method 5's head
                 'chopw': ((), (0x0C0CF49C, DEV_END), None, (0x0C0CF614, 0x0C0CF61C)),
                 # chopy: three helpers called only through literals in chrx (0x0C0CD6E0, loaded at 0x0C0CD626) and
                 # chry (0x0C0CDFF4 / 0x0C0CDFF8 / 0x0C0CE044, loaded at 0x0C0CDF64 / 0x0C0CDF38 and 0x0C0CDE40 in midi),
                 # and the three after them (0x0C0BDAF8 / 0x0C0BDB38 / 0x0C0BDB78), called only by the bsr's at
                 # 0x0C0BDC52 / 0x0C0BDC5C / 0x0C0BDC66, in chopz
                 'chopy': ((0x0C0BDC52, 0x0C0BDC5C, 0x0C0BDC66), None, None, (0x0C0CD6E0, 0x0C0CDFF4, 0x0C0CDFF8, 0x0C0CE044)),
                 # chopz: literals in chrx (0x0C0CD6D8, loaded at 0x0C0CD672) and chry (0x0C0CDFE8 / 0x0C0CDFEC, loaded
                 # at 0x0C0CDF96 / 0x0C0CDF72)
                 'chopz': ((), None, None, (0x0C0CD6D8, 0x0C0CDFE8, 0x0C0CDFEC))}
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
# 404Next 3.01, live resample: four rules of 1.07's resampling changed in place, no code added (docs/plans/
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

CHOP_FULL = os.environ.get('CHOP_STAGE', 'B').upper() != 'A'   # A: the menu only (no hooks, pad_fp stays in the helper)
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
# pan's glide state take CHOPRAM_LEN bytes from its bottom (link.ld region chopram) by raising the start word: both
# builds (build A has the pan glide too).
# The FAT driver's open 0x0C0D6B74 asks its open-file table for the file (0x0C0DB59C) through its own literal, loaded
# once (mov.l; ..; jsr @r3), and fails with -5 if it is found; the lookup's three other callers have their own
# literals and are left alone. Build B: -> isopen_stub (chop mode's slices open the source's file once each).
OPEN_PTR, OPEN_FN, OPEN_LOAD = 0x0C0D6D68, 0x0C0DB59C, 0x0C0D6CC4
OPEN_FN_LITS = [0x0C0D64BC, 0x0C0D6D68, 0x0C0D9AB4, 0x0C0D9F08]
# The copy worker 0x0C087A64..0x0C087DEB names its files after the pads with 0x0C0953FC(buf, pad), through its own
# literal (three loads, all in the worker; the function's other literals belong to other code and are left alone).
# Build B: -> path_stub (a slice's pad names its source's file while it is copied).
PATH_PTR, PATH_FN, PATH_LOADS = 0x0C087D68, 0x0C0953FC, [0x0C087A92, 0x0C087A9C, 0x0C087BBA]
HEAP_LO, HEAP_HI = 0x0C138F50, 0x0CFA0000
HEAP_LOADS = [(0x0C0EFF9E, 0x0C0F0124), (0x0C0EFFA2, 0x0C0F0128)]  # (load, literal) of the start / limit word's address
CHOPRAM, CHOPRAM_LEN = 0x0CE33C54, 0x1000
# 404Next: the extension loaded from the card (ext.c, ext.h, browser/) runs in EXTRAM_LEN more bytes taken
# from the heap's bottom, right after CHOPRAM (docs/adr/0004-load-the-sample-browser-from-the-card.md).
# Its first EXT_MAX bytes are the extension file's (the browser and the host); after it come the plugins the host loads
# (plugin.h, browser/host.c), each at its own place: folder, file, base, length (docs/adr/0009-plugins-on-the-card.md).
EXTRAM, EXTRAM_LEN, EXT_MAX = CHOPRAM + CHOPRAM_LEN, 0x20000, 0x4000
PLUGINS = (('sidechain', 'SIDECHN.PLG', 0x0CE38C54, 0x2000),
           ('steps', 'STEPS.PLG', 0x0CE3AC54, 0x3000),
           ('drums', 'DRUMS.PLG', 0x0CE3DC54, 0x17000))
CHR_DATA = ('chrk', 'chrg')                      # areas holding only chromatic tables, texts and state (no code)
CF = '-m4-nofpu -mb -Os -ffreestanding -fno-pic -fno-builtin -nostdlib -fno-asynchronous-unwind-tables -fno-jump-tables'.split()

DENY = {'pref', 'movca.l', 'ocbi', 'ocbp', 'ocbwb', 'ldtlb', 'icbi', 'prefi', 'synco', 'movli.l', 'movco.l',
        'fschg', 'frchg', 'fsca', 'fsrra', 'ftrv', 'fipr', 'clrs', 'sets', 'movua.l'}
ALLOW = {'mov', 'mov.l', 'mov.w', 'mov.b', 'sts.l', 'lds.l', 'sts', 'lds', 'jsr', 'jmp', 'rts', 'nop', 'bf', 'bt',
         'bf.s', 'bt.s', 'bf/s', 'bt/s', 'bra', 'bsr', 'add', 'sub', 'cmp/hi', 'cmp/hs', 'cmp/eq', 'cmp/pz', 'cmp/pl',
         'cmp/gt', 'cmp/ge', 'tst', 'extu.w', 'extu.b', 'exts.w', 'exts.b', 'mul.l', 'muls.w', 'mulu.w', 'shad', 'shld',
         'shll', 'shlr', 'shll2', 'shlr2', 'shll8', 'shlr8', 'shll16', 'shlr16', 'shar', 'shal', 'and', 'or', 'xor',
         'neg', 'not', 'dt', 'movt', 'mova', 'addc', 'subc', 'negc', 'swap.w', 'swap.b', 'rotl', 'rotr', 'sett', 'clrt',
         'rotcl', 'rotcr', 'dmulu.l', 'dmuls.l'}   # SH-2 base instructions, part of the SH-2A's set

# The drums (drums/) play in floating point, on the SH-2A's own FPU (single precision only): compiled for the SH-4 and
# held to the instructions the two share. Their hook saves and sets the FPU's state (drums/drums.c).
CF_FPU = [*(f for f in CF if f not in ('-m4-nofpu', '-Os')), '-m4', '-O2', '-ffast-math', '-fno-tree-loop-distribute-patterns',
          '-ffunction-sections', '-fdata-sections']      # drums/drums.ld places them one by one
ALLOW_FPU = ALLOW | {'fmov', 'fmov.s', 'fadd', 'fsub', 'fmul', 'fdiv', 'fmac', 'fcmp/gt', 'fcmp/eq', 'float', 'ftrc', 'fneg',
                     'fabs', 'fsqrt', 'fldi0', 'fldi1', 'flds', 'fsts', 'ldc', 'stc', 'div0s', 'div0u', 'div1', 'xtrct', 'braf', 'bsrf'}

def run(cmd, **kw):
    return subprocess.run(cmd, cwd=SRC, check=True, capture_output=True, text=True, **kw).stdout

def compile_all():
    run(['python3', 'gen_ratio.py'])
    stage = f'-DCHOP_FULL={int(CHOP_FULL)}'
    for c in ('vari.c', 'ratio.c'):
        run(['sh4-linux-gnu-gcc', *CF, stage, '-c', c, '-o', c[:-2] + '.o'])
    run(['sh4-linux-gnu-gcc', '-mb', stage, '-c', 'stubs.S', '-o', 'stubs.o'])
    run(['sh4-linux-gnu-ld', '-EB', '--no-warn-rwx-segments', '-z', 'noexecstack', '-T', 'link.ld',
         '-Map', 'vari.map', '-o', 'vari.elf', 'stubs.o', 'vari.o', 'ratio.o'])
    run(['sh4-linux-gnu-objcopy', '-O', 'binary', '-j', '.entry', 'vari.elf', 'cave.bin'])
    run(['sh4-linux-gnu-objcopy', '-O', 'binary', '-j', '.text', 'vari.elf', 'dump.bin'])
    for sec in ('persist', 'wsp', 'helper', 'dev', 'vt', 'vtdata', *(n for n, *_ in EXTRA)):
        run(['sh4-linux-gnu-objcopy', '-O', 'binary', '-j', '.' + sec, 'vari.elf', sec + '.bin'])
    syms = {}
    for line in run(['sh4-linux-gnu-nm', 'vari.elf']).splitlines():
        a, t, n = line.split()
        syms[n] = int(a, 16)
    sizes = {}                                           # objects' sizes, for the checks on where they end
    for line in run(['sh4-linux-gnu-nm', '-S', '--defined-only', 'vari.elf']).splitlines():
        f = line.split()
        if len(f) == 4: sizes[f[3]] = int(f[1], 16)
    syms['size'] = sizes
    assert not run(['sh4-linux-gnu-nm', '-u', 'vari.elf']).strip(), 'undefined symbols'
    code = ('.entry', '.text', '.persist', '.helper', '.dev', '.vt', *('.' + n for n, *_ in EXTRA if n not in CHR_DATA))
    dis = run(['sh4-linux-gnu-objdump', '-d', *(x for s in code for x in ('-j', s)), 'vari.elf'])
    rd = lambda n: open(os.path.join(SRC, n), 'rb').read()
    extra = {n: rd(n + '.bin') for n, *_ in EXTRA}
    extra['vt'], extra['vtdata'] = rd('vt.bin'), rd('vtdata.bin')      # not EXTRA areas: placed and checked on their own
    return rd('cave.bin'), rd('dump.bin'), rd('persist.bin'), rd('wsp.bin'), rd('helper.bin'), rd('dev.bin'), extra, syms, dis

def build_browser():
    """The sample browser, loaded from the card (browser/). Returns the file."""
    return build_ext('browser', 'BROWSER.BIN')

def build_probe():
    """The WSP probe (probe/), a debug extension file used in place of the browser's: never released
    (docs/plans/wsp-probe-milestone.md). Returns the file."""
    return build_ext('probe', 'PROBE.BIN')

def build_ext(name, out):
    """An extension file loaded from the card, from <name>/<name>.c and <name>.ld: linked for EXTRAM, header filled
    in, written to <name>/<out>. Returns the file."""
    f, _ = link_card_file(name, out, CF, ['-T', name + '.ld'], EXTRAM, ALLOW)
    assert len(f) <= EXT_MAX, f'{name}: {len(f)} B, more than {EXT_MAX}'
    assert struct.unpack('>I', f[0:4])[0] >> 8 == 0x535058, f'{name}: magic'
    return fill_header(f, 4, 8)

def build_plugin(name, out, base, room):
    """A plugin (plugin.h), from <name>/<name>.c and plugin.ld (the drums: drums.ld): linked for base. Returns the
    file, and the memory it takes in all."""
    fpu = name == 'drums'
    ld = 'drums.ld' if fpu else '../plugin.ld'
    f, syms = link_card_file(name, out, CF_FPU if fpu else CF, ['-T', ld, f'--defsym=PLG_BASE={base:#x}'], base,
                             ALLOW_FPU if fpu else ALLOW)
    end = syms['plg_end']
    if fpu:                                              # its code for the on-chip RAM goes at the file's end
        assert syms['fast_image'] == base + len(f), f'{name}: the on-chip part'
        run(['sh4-linux-gnu-objcopy', '-O', 'binary', '-j', '.fast', f'{name}/{name}.elf', f'{name}/fast.bin'])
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
    for n, line in enumerate(r(['sh4-linux-gnu-gcc', *cf, '-S', name + '.c', '-o', '-']).splitlines(), 1):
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
            ((syms['tick_stub'] + 0x22 + 3) & ~3, syms['persist_lits_end']),  # persistence stub literals
            (syms['chr_lits'], syms['chr_lits_end']),                        # chromatic stub literals
            (syms['chr_lits2'], syms['chr_lits2_end']),
            (syms['pan_lits'], syms['pan_lits_end']),                        # pan stub literals
            (syms['mute_path'], syms['mute_path'] + 34), (syms['pan_path'], syms['pan_path'] + 30),   # paths
            (syms['pan_tab'], syms['pan_tab'] + 128),                        # pan table (RAM)
            (syms['vari_need_load'], CAVE + cave_len),                     # .cavedata
            (WSPFN, WSPFN_END)]                                            # ratio table + path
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
    """Branches (bra/bsr/bt/bf) from code outside [lo, hi) to inside it, ignoring literal-pool words."""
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
        if lo < t < hi: hits.append((hex(a), hex(t)))
    return hits

def const_loads_into(img, lo, hi, skip):
    """Constant loads (mov.l/mov.w @(disp,PC), mova) from code outside `skip` ranges whose target is in [lo, hi)."""
    pools, hits = literal_pools(img), []
    for i in range(0x800, len(img) - 1, 2):
        a = BASE + i
        if a in pools or any(s0 <= a < s1 for s0, s1 in skip): continue
        op = (img[i] << 8) | img[i + 1]
        if op >> 12 == 0xD or op >> 8 == 0xC7: t = (a & ~3) + 4 + (op & 0xFF) * 4
        elif op >> 12 == 0x9: t = a + 4 + (op & 0xFF) * 2
        else: continue
        if lo <= t < hi: hits.append((a, t))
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
    assert DEV + len(dev) <= DEV_END and syms['base_bpm'] == DEV
    for n, lo, hi, slot, ret0 in EXTRA:
        assert lo + len(extra[n]) <= hi and extra[n], f'{n} empty or too big'
    assert syms['vari_path'] >= WSPFN and syms['reval_stub' if CHOP_FULL else 'pad_fp'] == HELPER_CODE and syms['resync'] >= OSFN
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
    for n, lo, hi, slot, ret0 in EXTRA:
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
    if CHOP_FULL:
        assert u32(img, RESET_PTR) == RESET_FN and sorted(a for a, _ in const_loads_into(img, RESET_PTR, RESET_PTR + 4, [])) == \
            sorted(RESET_LOADS) and img[RESET_LOADS[0] - BASE + 6:RESET_LOADS[0] - BASE + 8] == bytes.fromhex('434b') \
            and img[RESET_LOADS[1] - BASE + 6:RESET_LOADS[1] - BASE + 8] == bytes.fromhex('430b'), 'entry reset literal of the buffer close'
        assert sorted(BASE + i for i in range(0, len(img) - 3, 4) if struct.unpack('>I', img[i:i + 4])[0] == ERASE_FN) == \
            sorted(ERASE_LITS) and not branches_into(img, ERASE_FN - 2, ERASE_FN + 2), 'erase is referenced from elsewhere'
        for lit, site in ERASE_LITS.items():
            assert const_loads_into(img, lit, lit + 4, []) == [(site, lit)], f'erase literal {lit:#x}'
        assert u32(img, CMD_PTR) == CMD_FN and const_loads_into(img, CMD_PTR, CMD_PTR + 4, []) == [(CMD_LOAD, CMD_PTR)] and \
            img[CMD_LOAD - BASE + 2:CMD_LOAD - BASE + 4] == bytes.fromhex('434b'), 'MARK command handler literal'
        assert [BASE + i for i in range(0, len(img) - 3, 4) if struct.unpack('>I', img[i:i + 4])[0] == CMD_FN] == [CMD_PTR] \
            and not branches_into(img, CMD_FN - 2, CMD_FN + 2), 'the MARK command handler is referenced from elsewhere'
        assert img[REVAL_SITE - BASE:REVAL_SITE - BASE + 4] == REVAL_OLD and not branches_into(img, REVAL_SITE, REVAL_SITE + 4) \
            and sorted(int(a, 16) for a, _ in branches_into(img, REVAL_FN - 2, REVAL_FN + 2)) == [REVAL_SITE, 0x0C08A4E0] \
            and not [i for i in range(0, len(img) - 3, 4) if struct.unpack('>I', img[i:i + 4])[0] == REVAL_FN], 'PAD_INFO table check call'
    assert img[TEST_GATE - BASE - 2:TEST_GATE - BASE + 6] == TEST_GATE_OLD, 'test-mode gate not found'
    assert [i for i in range(0, len(img) - 3, 4) if struct.unpack('>I', img[i:i + 4])[0] == 0x0C0BFC40] == \
        [0x0C0D1978 - BASE], 'test-mode first page is reachable from elsewhere'
    # the MIDI note gate is called through two literals; only the MIDI receiver's one (loaded once) is swapped
    assert u32(img, GATE_PTR) == GATE_FN and const_loads_into(img, GATE_PTR, GATE_PTR + 4, []) == [(GATE_LOAD, GATE_PTR)], \
        'MIDI gate literal'
    assert img[GATE_LOAD - BASE + 2:GATE_LOAD - BASE + 4] == bytes.fromhex('434b'), 'MIDI gate call (jsr/n @r3)'
    # the note handlers' literal: loaded at exactly two sites, each called right after a "kind == 3" test
    assert u32(img, GATE2_PTR) == GATE_FN and sorted(a for a, _ in const_loads_into(img, GATE2_PTR, GATE2_PTR + 4, [])) == \
        sorted(GATE2_LOADS), 'note handler MIDI gate literal'
    for a in GATE2_LOADS:
        assert img[a - BASE + 2:a - BASE + 4] == bytes.fromhex('434b'), f'MIDI gate call at {a:#x}'
    assert u32(img, HOLD_PTR) == 0x0C082B34 and const_loads_into(img, HOLD_PTR, HOLD_PTR + 4, []) == [(HOLD_LOAD, HOLD_PTR)] \
        and img[HOLD_LOAD - BASE + 4:HOLD_LOAD - BASE + 8] == bytes.fromhex('430b e426'), 'HOLD GATE lookup literal'
    assert u32(img, HOLD2_PTR) == 0x0C082B34 and const_loads_into(img, HOLD2_PTR, HOLD2_PTR + 4, []) == [(HOLD2_LOAD, HOLD2_PTR)] \
        and img[HOLD2_LOAD - BASE] == 0xD2 and img[HOLD2_MACL - BASE:HOLD2_MACL - BASE + 2] == bytes.fromhex('421a') \
        and all(img[a - BASE:a - BASE + 8] == bytes.fromhex('011a 6583 410b e426') for a in HOLD2_CALLS), 'HOLD release-all GATE literal'
    assert u32(img, PMASK_PTR) == PMASK_FN and const_loads_into(img, PMASK_PTR, PMASK_PTR + 4, []) == [(PMASK_LOAD, PMASK_PTR)] \
        and img[PMASK_LOAD - BASE] == 0xD3 and img[PMASK_LOAD - BASE + 2:PMASK_LOAD - BASE + 6] == bytes.fromhex('54f2 430b') \
        and img[PMASK_LOAD - BASE + 16:PMASK_LOAD - BASE + 18] == bytes.fromhex('420a'), 'HOLD release-all playing-pads literal'
    for p, f, ld in ((XCOPY_PTR, XCOPY_FN, XCOPY_LOAD), (XEXCH_PTR, XEXCH_FN, XEXCH_LOAD)):
        assert u32(img, p) == f and const_loads_into(img, p, p + 4, []) == [(ld, p)] and \
            img[ld - BASE + 2:ld - BASE + 4] == bytes.fromhex('434b'), f'copy / exchange worker literal {p:#x}'
        assert [i for i in range(0, len(img) - 3, 4) if struct.unpack('>I', img[i:i + 4])[0] == f] == [p - BASE], \
            f'{f:#x} is referenced from more than {p:#x}'
    # the play request is called through three literals; only the note handler's one (loaded once) is swapped
    assert u32(img, REQ_PTR) == REQ_FN and const_loads_into(img, REQ_PTR, REQ_PTR + 4, []) == [(REQ_LOAD, REQ_PTR)], \
        'play request literal'
    for p, f in ((LOAD_PTR, LOAD_FN), (TICK_PTR, TICK_FN), (PLAY_PTR, PLAY_FN), (REL_PTR, REL_FN), (PEV_SLOT, PEV_FN),
                 (NOTE_PTR, NOTE_FN), (PEN_SLOT, PEN_FN), (PREF_SLOT, PREF_FN), (PANE_SLOT, PANE_FN), (PANR_SLOT, PANR_FN)):
        assert [i for i in range(0, len(img) - 3, 4) if struct.unpack('>I', img[i:i + 4])[0] == f] == [p - BASE], \
            f'{f:#x} is referenced from more than {p:#x}'
    # the voice start: reached only through its three literals, each loaded only at its call sites
    vlits = [BASE + i for i in range(0, len(img) - 3, 4) if struct.unpack('>I', img[i:i + 4])[0] == VSTART_FN]
    assert sorted(vlits) == sorted(VSTART_LITS), 'voice start literals'
    assert not branches_into(img, VSTART_FN, VSTART_FN + 2), 'something branches to the voice start'
    for lit, sites in VSTART_LITS.items():
        loads = sorted(a for a, _ in const_loads_into(img, lit, lit + 4, []))
        assert loads == sorted(sites), f'voice start literal {lit:#x}'
    # every constant load from live code into the reclaimed area must be one we relocate
    loads = const_loads_into(img, DUMP, DUMP_END, [(HELPER, DUMP_END)])
    expect = sorted((m[0], m[3]) for m in LIT_MOVES)
    assert sorted(loads) == expect, f'unexpected constant loads into the reclaimed area: {[(hex(a), hex(t)) for a, t in loads]}'
    for site, old_op, new_op, old_lit, new_lit in LIT_MOVES:
        so = site - BASE
        assert struct.unpack('>H', new[so:so + 2])[0] == old_op
        assert (site & ~3) + 4 + (new_op & 0xFF) * 4 == new_lit and (new_op & 0xFF00) == (old_op & 0xFF00)
        new[new_lit - BASE:new_lit - BASE + 4] = new[old_lit - BASE:old_lit - BASE + 4]
        new[so:so + 2] = struct.pack('>H', new_op)
    new[co:co + len(cave)] = cave
    new[do_:do_ + len(dump)] = dump
    new[OSFN - BASE:OSFN - BASE + len(persist)] = persist
    new[WSPFN - BASE:WSPFN - BASE + len(wsp)] = wsp
    new[HELPER_CODE - BASE:HELPER_CODE - BASE + len(helper)] = helper
    new[DEV - BASE:DEV - BASE + len(dev)] = dev
    put32(new, DEV_SLOT, DEV_METHOD, DEV_RET0)
    for n, lo, hi, slot, ret0 in EXTRA:
        new[lo - BASE:lo - BASE + len(extra[n])] = extra[n]
        for s in slots_of(slot): put32(new, s, u32(img, s), ret0)
    new[VT - BASE:VT - BASE + len(vt)] = vt                 # over the test pages' vtables (and the slots set above)
    new[vtd - BASE:vtd - BASE + len(vtdata)] = vtdata
    chop_hooks = {}
    if CHOP_FULL:
        assert u32(img, OPEN_PTR) == OPEN_FN and const_loads_into(img, OPEN_PTR, OPEN_PTR + 4, []) == [(OPEN_LOAD, OPEN_PTR)] \
            and img[OPEN_LOAD - BASE + 6:OPEN_LOAD - BASE + 8] == bytes.fromhex('430b') and \
            [BASE + i for i in range(0, len(img) - 3, 4) if struct.unpack('>I', img[i:i + 4])[0] == OPEN_FN] == OPEN_FN_LITS \
            and not branches_into(img, OPEN_FN - 2, OPEN_FN + 2), "the FAT open's open-file lookup literal"
        assert u32(img, PATH_PTR) == PATH_FN and [a for a, _ in const_loads_into(img, PATH_PTR, PATH_PTR + 4, [])] == PATH_LOADS \
            and all(XCOPY_FN <= a < XEXCH_FN and img[a - BASE:a - BASE + 1] == b'\xd3' for a in PATH_LOADS), "the copy worker's file name literal"
        chop_hooks = {RESET_PTR: (RESET_FN, syms['reset_stub']), CMD_PTR: (CMD_FN, syms['cmd_stub']),
                      OPEN_PTR: (OPEN_FN, syms['isopen_stub']), PATH_PTR: (PATH_FN, syms['path_stub']),
                      **{lit: (ERASE_FN, syms['erase_stub']) for lit in ERASE_LITS}}
        for lit, (old, stub) in chop_hooks.items(): put32(new, lit, old, stub)
        d = (syms['reval_stub'] - (REVAL_SITE + 4)) // 2
        assert syms['reval_stub'] % 2 == 0 and 0 <= d < 0x800
        new[REVAL_SITE - BASE:REVAL_SITE - BASE + 2] = struct.pack('>H', 0xB000 | d)   # bsr reval_stub
    # Roland's heap starts CHOPRAM_LEN higher: chop mode's slots and pan's glide state below it (both builds)
    assert u32(img, HEAP_LO + 4) == HEAP_HI and not const_loads_into(img, HEAP_LO, HEAP_LO + 8, []) and \
        sorted(const_loads_into_value(img, HEAP_LO) + const_loads_into_value(img, HEAP_LO + 4)) == HEAP_LOADS and \
        [BASE + i for i in range(0, len(img) - 3, 2) if struct.unpack('>I', img[i:i + 4])[0] in (HEAP_LO, HEAP_LO + 4)] == \
        [t for _, t in HEAP_LOADS], 'heap bounds'
    assert syms['chop_tab'] == CHOPRAM and syms['chop_tab'] + syms['size']['chop_tab'] <= syms['pan_gl'] and \
        syms['pan_gl'] + syms['size']['pan_gl'] <= syms['vbss_start'] <= syms['vari_vs'] and \
        syms['vari_tab'] + 244 <= syms['vbss_end'] <= CHOPRAM + CHOPRAM_LEN, 'chop slots, pan glide state, then the fork RAM, in CHOPRAM'
    hdr = open(os.path.join(SRC, 'ext.h')).read()
    assert f'#define EXT_BASE    {EXTRAM:#010X}u'.replace('0X', '0x') in hdr and f'#define EXT_MAX     {EXT_MAX:#x}u' in hdr, 'ext.h'
    ends = [EXTRAM + EXT_MAX, *(b + n for _, _, b, n in PLUGINS)]
    assert [b for _, _, b, _ in PLUGINS] == ends[:-1] and ends[-1] == EXTRAM + EXTRAM_LEN, 'the plugins fill the extension RAM'
    hsrc = open(os.path.join(SRC, 'browser', 'host.c')).read()
    assert all(f'"/404NEXT/{f}"' in hsrc and re.search(rf'{b:#010X}u, +{n:#x} '.replace('0X', '0x'), hsrc) for _, f, b, n in PLUGINS), 'host.c slots'
    put32(new, HEAP_LO, CHOPRAM, EXTRAM + EXTRAM_LEN)
    new[TEST_GATE - BASE:TEST_GATE - BASE + 2] = struct.pack('>H', TEST_GATE_NEW)
    old = b''.join(img[a - BASE:a - BASE + 2] for a, _ in LIVE_RESAMPLE)
    assert hashlib.sha256(old).hexdigest()[:16] == LIVE_OLD_SHA, 'live resample sites'
    assert u32(img, LIVE_REQ_LIT) == LIVE_REQ_FN and (LIVE_REC[0] & ~3) + 4 + 0x56 * 4 == LIVE_REQ_LIT, 'request literal'
    assert [BASE + i for i in range(0, len(img) - 3, 4) if struct.unpack('>I', img[i:i + 4])[0] == LIVE_METHOD[0]] == \
        [0x0C12F2AC], 'the resample page method is reached only through its vtable slot'
    for lo, hi in (LIVE_METHOD, LIVE_REC):
        assert not branches_into(img, lo, hi) and not const_loads_into(img, lo, hi, []), f'into {lo:#x}'
    for a, op in LIVE_RESAMPLE:
        new[a - BASE:a - BASE + 2] = struct.pack('>H', op)
    assert img[LED_RANGE - BASE:LED_RANGE - BASE + 6] == LED_RANGE_OLD, 'TIME/BPM LED range check not found'
    new[LED_RANGE - BASE:LED_RANGE - BASE + 2] = struct.pack('>H', LED_RANGE_NEW)
    for a, old_op, new_op in VERSION_TEXT:
        assert struct.unpack('>H', img[a - BASE:a - BASE + 2])[0] == old_op, f'version text {a:#x}'
        new[a - BASE:a - BASE + 2] = struct.pack('>H', new_op)
    assert img[0x0C0F1128 - BASE:0x0C0F1128 - BASE + 2] == bytes.fromhex('e06b'), 'version number 107'
    assert img[REFRESH_RANGE - BASE - 2:REFRESH_RANGE - BASE + 8] == bytes.fromhex('5381') + REFRESH_OLD, 'refresh check'
    new[REFRESH_RANGE - BASE:REFRESH_RANGE - BASE + 2] = struct.pack('>H', REFRESH_NEW)
    put32(new, LOAD_PTR, LOAD_FN, load_stub)
    put32(new, TICK_PTR, TICK_FN, tick_stub)
    put32(new, REQ_PTR, REQ_FN, syms['req_stub'])
    put32(new, PLAY_PTR, PLAY_FN, syms['play_stub'])
    put32(new, REL_PTR, REL_FN, syms['rel_stub'])
    put32(new, PEV_SLOT, PEV_FN, syms['pev_stub'])
    put32(new, NOTE_PTR, NOTE_FN, syms['note_stub'])
    put32(new, GATE_PTR, GATE_FN, syms['gate_stub'])
    put32(new, GATE2_PTR, GATE_FN, syms['gate2_stub'])
    put32(new, HOLD_PTR, 0x0C082B34, syms['hold_stub'])
    put32(new, HOLD2_PTR, 0x0C082B34, syms['hold_stub'])
    put32(new, PMASK_PTR, PMASK_FN, syms['chr_playmask'])
    put32(new, XCOPY_PTR, XCOPY_FN, syms['xcopy_stub'])
    put32(new, XEXCH_PTR, XEXCH_FN, syms['xexch_stub'])
    assert img[LED_BLINK - BASE:LED_BLINK - BASE + 6] == LED_BLINK_OLD, 'TIME/BPM LED off path not found'
    new[LED_BLINK - BASE:LED_BLINK - BASE + 2] = struct.pack('>H', LED_BLINK_NEW)
    put32(new, PEN_SLOT, PEN_FN, syms['pen_stub'])
    put32(new, PREF_SLOT, PREF_FN, syms['pref_stub'])
    put32(new, PANE_SLOT, PANE_FN, syms['pan_enter_stub'])
    put32(new, PANR_SLOT, PANR_FN, syms['pan_refresh_stub'])
    for lit in VSTART_LITS: put32(new, lit, VSTART_FN, syms['vstart_stub'])
    for lit in DUMP_LITS:
        put32(new, lit, DUMP, dump_ok)
    put32(new, VT_SLOT, VT_OLD, ev_stub)
    for s in FILL_SLOTS_FWD: put32(new, s, FILL_FWD, fill_fwd)
    for s in FILL_SLOTS_REV: put32(new, s, FILL_REV, fill_rev)
    # no pointer to the dump or fill routines left anywhere except in our own code and stub literals
    for target in (DUMP, FILL_FWD, FILL_REV):
        left = [hex(BASE + i) for i in range(0, len(new) - 3, 4)
                if struct.unpack('>I', new[i:i + 4])[0] == target and not any(
                    lo - BASE <= i < hi - BASE for lo, hi in ((CAVE, CAVE_END), (DUMP, DUMP_END), (OSFN, OSFN_END),
                                                               (HELPER_CODE, HELPER_END), (DEV, DEV_END),
                                                               *((lo, lo + len(extra[n])) for n, lo, *_ in EXTRA)))]
        assert not left, f'{target:#x} still referenced at {left}'
    o = DISP - BASE
    assert new[o:o + 12] == DISP_OLD and not branches_into(img, DISP, DISP + 12)
    assert not const_loads_into(img, DISP, DISP + 12, []), 'constant loads into the display trampoline'
    assert not const_loads_into(img, CAVE, CAVE_END, []), 'constant loads into the free area'
    new[o:o + 12] = movl_pc(DISP, DISP + 8, 0) + jmp(0) + nop() + nop() + long(disp_stub)

    # after patching: no live code outside our areas loads a constant from inside them
    ours = [(CAVE, CAVE_END), (DUMP, DUMP_END), (HELPER, HELPER_END), (DISP, DISP + 12),
            (OSFN, OSFN_END), (WSPFN, WSPFN_END), (DEV_METHOD, DEV_END), (VT, VT_END)] + [(lo, hi) for _, lo, hi, _, _ in EXTRA]
    for lo, hi in ((DUMP, DUMP_END), (CAVE, CAVE_END), (DISP, DISP + 12), (OSFN, OSFN_END), (WSPFN, WSPFN_END),
                   (HELPER_CODE, HELPER_END), (DEV, DEV_END), *[(lo, hi) for _, lo, hi, _, _ in EXTRA]):
        # a literal-pool word of the stock image stays data even when its only loader was in an area we reused
        stray = [(a, t) for a, t in const_loads_into(bytes(new), lo, hi, ours) if a not in literal_pools(img)
                 and not any(s0 <= a < s1 for s0, s1 in POOL_SPANS.values())]
        assert not stray, f'constant loads into {lo:#x}: {[(hex(a), hex(t)) for a, t in stray]}'
    left = [hex(BASE + i) for i in range(0, len(new) - 3, 4) if DEV_METHOD <= struct.unpack('>I', new[i:i + 4])[0] < DEV_END
            and not any(lo - BASE <= i < hi - BASE for lo, hi in ours)]
    assert not left, f'pointers into the reused test page method: {left}'
    hooks = {REQ_PTR: syms['req_stub'], PLAY_PTR: syms['play_stub'], REL_PTR: syms['rel_stub'], PEV_SLOT: syms['pev_stub'], NOTE_PTR: syms['note_stub'], GATE_PTR: syms['gate_stub'], GATE2_PTR: syms['gate2_stub'], HOLD_PTR: syms['hold_stub'], HOLD2_PTR: syms['hold_stub'], PMASK_PTR: syms['chr_playmask'], XCOPY_PTR: syms['xcopy_stub'], XEXCH_PTR: syms['xexch_stub'], PEN_SLOT: syms['pen_stub'], PREF_SLOT: syms['pref_stub'], PANE_SLOT: syms['pan_enter_stub'], PANR_SLOT: syms['pan_refresh_stub'],
             **{lit: syms['vstart_stub'] for lit in VSTART_LITS},
             **{lit: stub for lit, (_, stub) in chop_hooks.items()}}   # planned entries
    # the vtable block: outside our areas only stock words (checked above: constructors' literals and literals of
    # dead test page code) and our hooks point into it
    left = [hex(BASE + i) for i in range(0, len(new) - 3, 2) for v in [struct.unpack('>I', new[i:i + 4])[0]]
            if VT <= v < VT_END and not any(a - BASE <= i < b - BASE for a, b in ours)
            and new[i:i + 4] != img[i:i + 4] and hooks.get(BASE + i) != v]
    assert not left, f'pointers into the vtable block: {left}'
    for n, lo, hi, slot, ret0 in EXTRA:
        left = [hex(BASE + i) for i in range(0, len(new) - 3, 4) if lo <= struct.unpack('>I', new[i:i + 4])[0] < hi
                and not any(a - BASE <= i < b - BASE for a, b in ours)
                and hooks.get(BASE + i) != struct.unpack('>I', new[i:i + 4])[0]]
        assert not left, f'pointers into {n}: {left}'
    for site, _, new_op, old_lit, new_lit in LIT_MOVES:
        assert new[new_lit - BASE:new_lit - BASE + 4] == img[old_lit - BASE:old_lit - BASE + 4]

    out, rewritten = sp404fw.splice(official, bytes(new))
    img2, tag2 = sp404fw.unpack(out)
    assert img2 == bytes(new) and tag2 == tag
    L = struct.unpack('>I', out[:4])[0]
    assert sum(out[4:L - 2]) & 0xFFFF == struct.unpack('>H', out[L - 2:L])[0]
    assert out[L:L + 16] == b'Roland MI059APLI' and b'localInfo:' not in out[L - 128:L]
    diff = [i for i in range(len(img)) if img[i] != img2[i]]
    allowed = (set(range(co, co + len(cave))) | set(range(do_, do_ + len(dump))) | set(range(o, o + 12)) |
               {a - BASE + k for a in (*DUMP_LITS, VT_SLOT, *FILL_SLOTS_FWD, *FILL_SLOTS_REV) for k in range(4)} |
               {m[4] - BASE + k for m in LIT_MOVES for k in range(4)} | {m[0] - BASE + k for m in LIT_MOVES for k in range(2)} |
               set(range(OSFN - BASE, OSFN - BASE + len(persist))) | set(range(WSPFN - BASE, WSPFN - BASE + len(wsp))) |
               set(range(HELPER_CODE - BASE, HELPER_CODE - BASE + len(helper))) |
               {a - BASE + k for a in (LOAD_PTR, TICK_PTR, DEV_SLOT, REQ_PTR, PLAY_PTR, REL_PTR, PEV_SLOT, NOTE_PTR, GATE_PTR, GATE2_PTR, HOLD_PTR, HOLD2_PTR, PMASK_PTR, XCOPY_PTR, XEXCH_PTR, PEN_SLOT, PREF_SLOT, PANE_SLOT, PANR_SLOT, *VSTART_LITS) for k in range(4)} |
               set(range(DEV - BASE, DEV - BASE + len(dev))) |
               {x - BASE for n, lo, hi, slot, ret0 in EXTRA for x in (*range(lo, lo + len(extra[n])), *(x for s in slots_of(slot) for x in range(s, s + 4)))} | {TEST_GATE - BASE, TEST_GATE - BASE + 1, LED_RANGE - BASE + 1, REFRESH_RANGE - BASE + 1, LED_BLINK - BASE + 1} |
               {a - BASE + 1 for a, _, _ in VERSION_TEXT} |
               set(range(VT - BASE, VT - BASE + len(vt))) | set(range(vtd - BASE, vtd - BASE + len(vtdata))) |
               {a - BASE + k for a in chop_hooks for k in range(4)} |
               set(range(HEAP_LO - BASE, HEAP_LO - BASE + 4)) |
               {a - BASE + k for a, _ in LIVE_RESAMPLE for k in range(2)} |
               ({REVAL_SITE - BASE, REVAL_SITE - BASE + 1} if CHOP_FULL else set()))
    assert set(diff) <= allowed, [hex(BASE + d) for d in diff if d not in allowed]
    info = dict(extra={n: len(b) for n, b in extra.items()}, dev=len(dev), cave=len(cave), dump=len(dump), diff=len(diff), rewritten=rewritten, seen=sorted(seen),
                stubs=dict(disp=disp_stub, ev=ev_stub, fill_fwd=fill_fwd, fill_rev=fill_rev, dump_ok=dump_ok),
                ram=(syms['vbss_start'], syms['vbss_end']), persist=len(persist), wsp=len(wsp), helper=len(helper),
                vt=(len(vt), vtd - VT, len(vtdata), VT_END - vtd),
                load_stub=load_stub, tick_stub=tick_stub)
    return out, info

if __name__ == '__main__':
    ap = argparse.ArgumentParser()
    ap.add_argument('official'); ap.add_argument('-o', default='out/sp404sx_up.bin')
    ap.add_argument('--probe', action='store_true',
                    help="also build the WSP probe, a debug extension file, as probe/BROWSER.BIN next to the update file")
    a = ap.parse_args()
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
    print(f"free area: {info['cave']} of {CAVE_END - CAVE} B code/data; fork RAM {info['ram'][0]:#x}..{info['ram'][1]:#x}; "
          f"reclaimed area: {info['dump']} of {DUMP_END - DUMP} B")
    print(f"program bytes changed: {info['diff']}; Roland tokens rewritten: {info['rewritten']}")
    print('stubs:', {k: hex(v) for k, v in info['stubs'].items()}, 'load', hex(info['load_stub']), 'tick', hex(info['tick_stub']))
    print(f"OS routine area: {info['persist']} of {OSFN_END - OSFN} B; effects area: {info['wsp']} of {WSPFN_END - WSPFN} B; "
          f"helper: {info['helper']} of {HELPER_END - HELPER_CODE} B; test-page areas: {info['dev']} of {DEV_END - DEV} B, {info['extra']}")
    print(f"vtable block (chop mode{'' if CHOP_FULL else ', test build A: menu only'}): code {info['vt'][0]} of {info['vt'][1]} B, "
          f"data {info['vt'][2]} of {info['vt'][3]} B")
    print('instructions used:', ' '.join(info['seen']))
