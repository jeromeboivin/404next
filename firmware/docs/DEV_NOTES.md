# SP-404SX/A EXTRAfirmware: development notes

> Engineering log, kept as written during development. "Build N" / "test N" are internal test builds that
> were flashed on hardware one by one; release 1.0.0 is build 13. Addresses are run-time addresses in the
> official 1.07 image (loaded at 0x0C080000). Tool names in older entries refer to the development
> scripts that became `src/tools/build.py`; `sp404fw.py` and `sh.py` kept their names. The "Next" section
> near the end is a historical to-do list from the start of the project.

Source: official SP-404SX System Update v1.07 (`sp404_sys_v107.zip` → `sp404sx_up.bin`,
MD5 `96a4e2622738acd48cbbbfc667ebcfe5`, 468,176 bytes). SP-404A runs the same firmware.

## Update container (solved, round-trip verified)
`u32be L | u32be unpacked_size (0xB8FF4) | LZSS stream | zero pad | u16be checksum | 48-byte tag`
- LZSS: Okumura (N=4096, F=18, threshold 2, ring zero-filled, start N-F, flag bits LSB-first, 1 = literal,
  ref = `lo | (hi&0xF0)<<4`, length `(hi&0x0F)+3`).
- Checksum at L-2: 16-bit sum of bytes `file[4 : L-2]`. The updater checks it by reading back flash
  **after** programming (0x0C0F0E5C).
- Tag at L: `Roland MI059APLI` + `VER.1.07-BLD.03712 0829 09 10 19`. `MI059BOOT` = bootloader update
  (`/sp404sx_bup.bin`).
- Tool: `sp404fw.py` (unpack/pack, verified to decode back to the identical image).

## Hardware / memory map (from code)
- CPU: Renesas **SH-2A** with FPU (big-endian; movi20, jsr/n, rts/n, 32-bit mov.l @(disp12)). Not V850.
- Program runs from SDRAM at **0x0C080000** (image offset 0). Reset vector at image[0]: PC 0x0C080800, SP 0x0D000000.
- Flash at 0x20000000: bootloader 0x20000000–0x2007FFFF, application stored (compressed, as the
  file) at **0x20080000**. App update does not rewrite the bootloader.
- WSP voice chip (`CWSPDrv`, vtable 0x0C113950, methods 0x0C0A44BC–0x0C0A4BCC), register base held in
  the object (0x30000000 area); indexed access: index → +0x0C, data → +0x0A (16-bit) / +0x08 (32-bit).
  Per-channel 3-word groups at index 0x1000 + ch*4.
- Effects DSP: `CXVDSPDrv`. MFX classes `CMfx*` (incl. PITS/PITC pitch shifter, DJFXLP, BPMLP).
- Time Modify is CPU software (`TIME_MODIFY::Stretch/Compress/CrossFade` state machine).
- Samples are loaded ("charged") into wave memory by `CSmplCharge{WAV,AIF}{Mn,St}[Rev]`.

## Brick risk
- The card updater runs **inside the application** (card task 0x0C0F127C, started from 0x0C0F155C;
  waits ≤3 s for the card, then checks `/sp404sx_up.bin`). A modded app that crashes before that
  check can't be fixed from the card. The bootloader's own recovery ability is unknown.
- Before flashing anything: board photos, identify the flash chip, plan a programmer/debug-port recovery path.

## PAD_INFO.BIN (RAM copy at 0x0C179344, 120 × 32 bytes)
Fields per the firmware's own debug dump (READ_PAD_INFO.TXT): Data Start/End, Loop Start/End, Level,
LoFi, Loop Sw, Gate, Reverse, **Form** (offset 21: 1 = WAV, 0 = AIFF, not a spare byte), Ch,
Sync Type, Original BPM, Modify BPM. No spare byte → varispeed needs its own storage (sidecar file).

## Proposed design (draft)
- CTRL 3 in TIME/BPM = varispeed; display always shows the resulting BPM (base × stretch × varispeed).
- Varispeed applied as playback rate on top of Time Modify (stretch first, then speed).
- Varispeed "Ptn" position = tape sync (speed to pattern tempo, pitch follows). With Time Modify on Ptn
  and manual varispeed: tempo stays locked and stretch compensates, so varispeed acts as a pitch shift.
- Storage: sidecar `/ROLAND/SP-404SX/SMPL/VARI_INF.BIN` (120 × int16 cents), ignored by stock firmware;
  keep in sync on pad copy/exchange/delete/import.

## TIME/BPM page (CPageSmplEdit), mapped
- Param system: get(id, pad) 0x0C082B34, set(id, value, pad, flag) 0x0C082B98; pad = get(52, -1) (current pad).
  Pad param ids → PAD_INFO via pointer table 0x0C17B14C[pad]: 31/32 start, 33 end, 35 data end, 36 lofi(+17),
  37 stereo(+22==2), 38 gate(+19), 39 loop(+18), 40 reverse(+20), 41 level(+16), 42 orig BPM×10 (+24),
  43 sync type (+23: 0 OFF, 1 PTN, 2 user), 44 modify BPM×10 (+28).
- Knob handler 0x0C0CBB7C (page, ctrl, value 0–127):
  ctrl 0 = CTRL 1 Time Modify: value ≤2 → OFF, ≥125 → PTN, else BPM = lerp(0.5×, 1.3× orig) by value/127,
  rounded to whole BPM, clamped 40.0–200.0, written to param 44 (sync=2). Sets display mode 7.
  ctrl 1 = CTRL 2 (0x0C0CBD14, display mode 6, halve/double). **ctrl 2 = CTRL 3 → bra exit at 0x0C0CBBA2 (unused).**
- Display 0x0C0CB5D4 switches on page+4 (mode 0–7); mode 7: reverse on → "---", sync 0 → "OFF", 1 → "PTN",
  else param44 shown via (x+5)/10. Show-string 0x0C0CFF84, show-number 0x0C0CFFF8.

## Voice pipeline, mapped (no per-voice pitch hardware found)
- Samples stream from SD. Per pad 90,684-byte preload/head buffer at 0x0C18B32C + pad×90684.
- Voice feeder objects `CSmplCharge` (0x0CC1CBA0 + n×0xC05C); per-format subclasses WAV/AIF × Mn/St (+Rev).
  Fill 0x0C0914B8: copies source → 4096-frame L/R 16-bit blocks (double-buffered) inside the player object.
  Copy routines are 1:1 deinterleave (e.g. WAV stereo 0x0C090760, mono 0x0C09066C): no rate conversion.
- Voice start/service 0x0C0963C0 (player object ≥ 0x140C8 bytes, L/R blocks at +126, +0x2000, +0x4000, +0x6000).
- Time Modify = C++ state classes TIME_MODIFY::{Copy, CrossFade, Compress*, Stretch*, ModifyState*} working on
  16-bit L/R streams on the CPU (Copy method 0x0C08D950). Blocks are then handed off (0x0C08EE9C, on-chip RAM
  bookkeeping at 0xFFF80000) toward the effects chip.
- "WSP" (CWSPDrv, 2 register banks 0x30000000 / 0x30000200, objects 0x0CDA95C0 / 0x0CDA95CC) loads 192-word
  programs and 1536-entry tables → behaves like the effects/mixing DSP with its own SDRAM ("SDRAM (WSP)" in the
  service-notes test mode), not a pitchable voice generator.
- ⇒ Varispeed must be a CPU resampler in the voice path (best spot: the CSmplCharge copy stage, consuming
  ratio × frames per output frame), with Time Modify running on the result.

## Room for new code
- VBR = 0x0C080000: the image's zero block at 0x0C080010–0x0C0807FF holds the runtime vector table (not free).
- RAM below the image (0x0C001000–0x0C07FFFF) is essentially unreferenced by the app (likely boot loader work RAM).
- Reset code's first call (0x0C080808 → 0x0C0EF038) is an empty `rts` hook: can run a relocator that copies an
  appended code blob below the image before anything else starts.

## Hardware tests
- Test 1 (2 bytes: version shows E.01): flashed and worked on the test unit (2026-10-30).
- Minimal-change packer `sp404fw.splice`: keeps Roland's own LZSS tokens and only turns tokens touching changed
  bytes into literals. With no changes it reproduces the official file byte for byte. Padding: L aligned to 16.
- Boot loader uses a zero-filled LZSS ring: the official stream builds the reset code at 0x0C080800 from
  initial-ring references, so any other fill would break stock firmware.
- Free code space: 0x0C080400–0x0C0807FF (1 KB). VBR = 0x0C080000, vectors 0–255 only (installer 0x0C0E6154 rejects ≥256).
  Zero runs at 0x0C116D16 / 0x0C11754A are inside effects-DSP program data: NOT free. Image end is followed
  directly by .bss at 0x0C139000. Low RAM 0x0C000000+ is used by the file system (0x0C0E36DA).
- Test 2: version routine 0x0C0F112C → jump to cave function writing "E.02" (tools/build_test2.py, tools/sha.py).
  Worked on the test unit; normal operation fine; reflash to stock fine (2026-10-30).
- Test 3 (tools/build_test3.py, src3/): CTRL 3 on TIME/BPM → per-pad knob position in RAM table (cave, 120 B),
  display mode 8 shows base BPM × ratio (Q14 table, −12…+7 st, centre detent 62–65). Display only.
  Hooks: CPageSmplEdit vtable slot 0x0C12F414 (dispatcher 0x0C0CC078 → ev_stub) and a 12-byte trampoline at
  0x0C0CB5D4 (display) → disp_stub, which replays the 6 replaced instructions and continues at 0x0C0CB5E0.
  Event struct: +0 type (1 = knob), +4 ctrl id (u8), +5 value (s8). Page: +4 mode.
  Roland helpers: show number 0x0C0CFFF8(n), show text 0x0C0CFF84(str, 1), div 0x0C0F48AC(a, b).
- Toolchain: Ubuntu gcc-sh4-linux-gnu with -m4-nofpu -mb (SH-2A flags are rejected); the build checks every
  instruction against an SH-2A allow-list. Roland's ABI keeps MACH/MACL across calls (GCC doesn't), so the
  entry stubs save them.
- Test 3 result on the unit: CTRL 1/2 normal, display correct when switching pads, CTRL 3 still the effect knob
  outside TIME/BPM (2026-10-30).

## Audio plan (build 4)
- Fill = vtable slot 44 of every CSmplCharge class (forward 0x0C0914B8, reverse 0x0C0921FC):
  fill(this, L*, R*, flag*, int *frames) → produces *frames 16-bit L/R frames; handles SD streaming, loops,
  end-of-sample internally via slots 52 (frames→bytes), 60 (bytes→frames), 68 (copy), 76 (silence), 84 (end).
  Callers: voice service 0x0C09645C / 0x0C0964B8 (4096-frame double buffers in the player object).
- Varispeed = wrapper on slot 44 (pointer swap per class, 9 vtables): request floor(φ + F·r) source frames from
  the original fill into the destination buffer itself, then resample in place (r ≥ 1: source placed at +1,
  several passes; r < 1: source placed at the tail, one pass). Per-voice state: last two frames + phase.
  Linear interpolation by default.
- Code space: hidden PAD_INFO debug dump 0x0C089EF4–0x0C08A35F (1,132 bytes) is reached only through the literals
  0x0C0CFE48 (version page) and 0x0C0C26FC (another page); point both at a `return 1` stub, then reuse the space.

## Build 4 (tools/build_test4.py, src4/)
- Audible varispeed. vari_fill wraps fill (all 10 CSmplCharge vtables; stubs fill_fwd/fill_rev pass the original
  as a 6th argument). Unity → Roland's fill untouched. Otherwise floor(ph + (F-1)·r) source frames are fetched
  into the block itself and resampled in place (linear, Q16 phase, per-voice state indexed by obj+24, reset when
  obj+16 cursor isn't where we left it; nxt = cursor+1 so zeroed RAM means "not running").
- Ratio table now u8: ratio = (x+128)/256 (0.5..1.496), in the free area with the UI code. Resampler code in the
  reclaimed debug-dump area (1,032/1,132 B). Free area: 596 B code/data, RAM 0x0C080654–0x0C0807CC.
- Host tests (same C source): 400 randomized cases bit-exact vs a whole-stream reference (speeds, sizes 1–5000,
  end-of-sample); 300M samples under ASan/UBSan with random speed changes and retriggers.
- 1,630 program bytes changed, all inside: free area, reclaimed area, display jump, 2 dump literals,
  TIME/BPM vtable slot, 10 feeder vtable slots.

## Test 4 bug and 4b fix
- Test 4 on the unit: varispeed worked, but pad copy hung on "CPY", recording/resampling froze, and LO-FI in
  sampling didn't respond.
- Cause: the PAD_INFO save routine 0x0C089DE4 (11 callers) loads memcpy (0x0C0F4004) and PAD_INFO (0x0C17A244)
  from 0x0C08A13C/0x0C08A140, inside the reclaimed debug-dump area. Overwriting it made every save jump to garbage.
  My branch/pointer checks missed PC-relative literal loads.
- 4b: constants moved into the dead filename helper (0x0C089E9C/0x0C089EA0, only caller was the dump); loads at
  0x0C089E80/82 changed d3ae→d306, d4af→d407. build_test4.py now asserts that no live code loads a constant from
  inside any patched area (const_loads_into), before and after patching.
- The second dump caller (literal 0x0C0C26FC) is CPageHardChk (factory hardware check), not sampling.

## Build 5 (tools/build_test5.py, src5/)
- Test 4b results: copy/record/resample/delete fixed; LO-FI in sampling still not lighting (stock behaviour unconfirmed);
  exchange left varispeed on the pad; copy didn't copy it; power cycle forgot it.
- Persistence: table {u32 "VSP1"; 120 × {s8 pos, u8 fp}} = 244 B in RAM, saved verbatim as
  /ROLAND/SP-404SX/SMPL/VARISPD.BIN. fp = 1-byte hash of PAD_INFO data end (+4), form (+21), ch (+22); 0 = empty.
- Hooks (pointer swaps): 0x0C093D78 → load_stub (runs Roland's PAD_INFO load 0x0C08A68C, then sets vari_need_load);
  0x0C0EF4E8 → tick_stub (runs Roland's 100 ms auto-save 0x0C08A700, then vari_tick(ret, ms)).
- vari_tick (background task, every 100 ms while a card is ready): if need_load → read the file under lock 14 (fresh
  table if missing/invalid), resync, clear dirty, never write. Else resync (changed fp → take the speed from the pad
  that held that fp before, else 0) and write the file 1 s after the last change (CTRL 3 sets dirty too).
  vari_need_load starts at 1 in the image, so a tick before the first load can never overwrite the card file.
- Roland file API: lock/unlock 0x0C0EE838/844 (#14), create 0x0C0D2A04, open 0x0C0D2940 (mode 1 = read),
  read 0x0C0D2A80, write 0x0C0D2B30, close 0x0C0D2B8C, delete 0x0C0D2C50, card ready 0x0C0EF484.
  PAD_INFO save 0x0C089DE4 keeps a last-saved copy at 0x0C17A244; auto-save 0x0C08A700 is driven by the loop at 0x0C0EF458.
- More reclaimed space (unreferenced by branch, aligned pointer and constant load): unused OS service routine
  0x0C0EB5A0–0x0C0EB757 (resync + tick), unused effects method 0x0C0A9558–0x0C0A9603 (ratio table + path),
  rest of the dead filename helper 0x0C089EA4–0x0C089EF3 (pad_fp). vari_save sits at the start of the dump area.
- MAXV = 12 voices (polyphony); a voice index ≥ 12 plays at normal speed.
- Host tests: persistence 16/16 (boot order, missing/corrupt/short file, copy, exchange, delete, record, edits, reload,
  moved samples), resampler 400/400 + 300M sanitizer samples. 2,362 program bytes changed, all in expected areas.

## Build 6 (build_test5.py → out/test6, src5/)
- LO-FI in sampling is a real-time effect, not a bug (tester confirmed).
- CTRL 3 knob 0–2 = OFF (ratio 1.0, display Roland's "OFF" at 0x0C12F3EC); 3 = −12 st, 62–65 = 1.0, 127 = +7 st.
  "---" is Roland's string at 0x0C12F3E8. stub_table/persist_table removed (build reads linker symbols).
- Free area is now exactly full (RAM ends at 0x0C080800); OS area 4 B, effects 8 B, dump 8 B, helper 0 B left.
- Requested next: CTRL 3 fully right = PTN (tape sync to pattern tempo). Pattern tempo ×10 = 0x0C0A9E5C(2)
  (system value store 0x0CDAA010). Needs ~100–150 B more code space.

## Next
1. Board photos → confirm CPU/flash part numbers and a recovery path.
2. Patch plan: CTRL 3 hook at 0x0C0CBBA2 + new display mode; sidecar file; resampling copy routines + fill change.
3. First hardware test: version-display-only change.
4. Mute groups: voice start is 0x0C0963C0; still need the voice stop routine.

## Build 7 (test7, MD5 713010d0091128adfefb7ac004e53587, 2,700 program bytes changed)
- **Factory test mode removed for code space.** Boot (0x0C0D1840..) calls detect 0x0C0BFDE0 (FuncTest/LineTest/
  ServTest file on card or key combos 26+29+1 / 26+29+3) -> kind; if kind != 0: set kind (0x0C0BFC10) and
  setpage(0x0C0BFC40() = slot 44 = CPageTestVer). Test pages (slots 44..57, objects 0x0CDAFC9C..) navigate only
  among themselves (0x0C0BF800 table 0x0C138AE4, next/prev 0x0C0BF874/0x0C0BF8E0).
  Gate patch: 0x0C0D1852 `mov r0,r3` -> `mov #0,r3` (normal-boot value). 0x0C0BFC40 has no other reference.
- Page registry: 0x0CDAF84C[slot] filled by 0x0C0BEED4 from table 0x0C138C20[idx]; setpage = 0x0C0BE884(r5 = slot).
  Vtable entries are 8 bytes {s16 this_adj, pad, func}; typeinfo name = vtable[1]+4.
- Reused: CPageTestDevice method 5 (0x0C0CF568..0x0C0CF7B3, vtable slot 0x0C130318 -> 0x0C0CF7B8 `return 0`).
  0x0C0CF5D0..0x0C0CF61F is the page file's shared literal pool (kept); code at 0x0C0CF620..0x0C0CF7B3 (404 B).
  CPageVersion (power-on MARK version) is a separate class, unaffected.
- **PTN:** knob 125..127 (pos >= 61). pad_ratio(): table for pos < 61; else pattern tempo x10 (0x0C0A9E5C(2),
  plain halfword read) * 65536 / base_bpm, clamped 0x8000..0x17F00; unity if either <= 0.
  base_bpm: param40 == 1 (Time Modify unavailable) -> orig; sync 2 -> mod; sync 1 -> pattern; else orig.
  Computed in vari_fill per call (getters are lock-free reads of PAD_INFO / system store).
- Knob: 0..2 OFF, 3..61 -1200..0 c, 62..65 unity, 66..124 to +700 c, 125..127 PTN.
- **Display:** stock modes 6 (CTRL2: param42, or pattern tempo if page+12 == 1) and 7 (CTRL1: "---" if param40,
  OFF/PTN by sync, else param44). Hook shows value x pad_ratio when ratio != unity (mode 6 with page+12 == 1,
  and mode 7 texts stay stock). CTRL3 (mode 8): OFF / PTN text, else base_bpm x ratio.
- Layout: cave 536 B + RAM to 0x0C0807D0; dev 400/404 B (base_bpm, pad_ratio, show_bpm, vari_event).
- Host tests: resampler 560 cases bit-exact incl. PTN ratios; ASan/UBSan stress 300M samples with
  random tempos/params/stored bytes; persistence 16 checks; UI 31 checks (display numbers per mode/sync/PTN).

## Build 8 (test8, MD5 04e6a51c41f76fbd106337de58171668, 2,955 program bytes changed)
- PTN clamp widened to 0x4000..0x3FFFF (0.25x .. <4x). Resampler bound: after run() ph < UNITY + r, so the
  one-at-a-time path needs floor(ph) <= 4 -> any r < 4x is safe; frames_needed stays < 2^32 for F up to ~16k.
- Stock CTRL2 handler (0x0C0CBD14..): sets param42 (orig) then ALWAYS sets param44 (mod) = round(new orig),
  i.e. resets Time Modify on any CTRL2 move. CTRL1: mod = orig*(0.5 + 0.8*v/127), clamp 400..2000, rounded to 10.
- keep_tm (CPageTestMidi method 2, 0x0C0CDDDC, slot 0x0C12FD24 -> 0x0C0CE074 return 0): for CTRL2 with sync == 2
  and page+12 == 0, snapshot orig/mod, call Roland's dispatcher 0x0C0CC078 directly, then
  mod = clamp(round(mod*new_orig/orig), 400..2000) rounded to 10, R_SET(44) (0x0C082B98(id, v, pad, 0)), redisplay.
- vari_event moved to CPageTestLED method 5 (0x0C0CD838, slot 0x0C12F9A4 -> 0x0C0CD900 return 0).
- Host tests: resampler 760 cases bit-exact incl. 0.25x/0.3x/2.5x/3.9x; ASan stress 300M samples;
  UI 41 checks incl. CTRL2 keep-TM cases; persistence 16 checks.

## Build 9 (test9, MD5 da71ed7e5d998e8dedc2d1d83318ce17) — stock CTRL2 behaviour chosen
- keep_tm dropped (decision: since resetting TM is stock, CTRL2 resets varispeed too). vari_event (now in
  CPageTestMidi method 2): CTRL2 (id 1) in modes 5..8 with page+12 == 0 sets pos = 0 (normal) and dirty, then
  returns 0 so Roland's handler runs (it resets TM). CPageTestLED is untouched again. PTN range 0.25x..4x kept.

## Build 10 (test10, MD5 6e87ae195bd617ac36d70b667c7e0bc3) — PTN tempo source fixed
- Tester report: varispeed PTN did not lock to the pattern BPM. 0x0C0A9E5C(2) is NOT the pattern tempo (its store 0x0CDAA010
  is the effects parameter table; id 2 is only read by the TIME/BPM display when page+12 == 1).
- Stock Time Modify rate (per mille) = 0x0C09611C(PAD_INFO rec): sync 1 -> (0x0C0BAF24()/10)*1000/orig,
  sync 2 -> mod*1000/orig, then folded by octaves into 500..1300. 0x0C0BAF24 = u16 @(6, *0x0C13B230) =
  pattern tempo x100 (default 10200; valid 4000..20000).
- base_bpm now = orig * tm_rate / 1000 (tm_rate in CPageTestLED method 5, re-reused); PTN ratio = tempo100<<16 /
  (base*10), clamp 0.25x..4x; TM PTN -> varispeed PTN = unity. Guards: tempo/base outside 1..30000 -> unity.
- Host tests: UI 44 checks incl. half-time fold and 0.01 BPM precision; resampler 760; stress; persistence.

## Build 11 (test11, MD5 4000340f464174bb2894e6671628888c) — TIME/BPM LED
- Tester report: CTRL 3 turned the TIME/BPM light off. LED update 0x0C0CBEFC (called from the page refresh 0x0C0CC0D8 and
  0x0C0CBFD0): mode 1..4 -> LED 21 on; mode 5..7 -> LED 22 (TIME/BPM) on; else both off -> our mode 8 = off.
  (Corrected in the pan work: the ids are the other way round. Mode 1..4 -> LED 22 = START/END/LEVEL on, LED 21 off;
  mode 5..7 -> LED 21 = TIME/BPM on, LED 22 off; Roland's button -> LED table 0x0C138B74: 39 -> 22, 40 -> 21.)
  Patch 0x0C0CBF0C `mov #6,r4` -> `mov #7,r4` (modes 5..8). One byte vs test 10. LED set = 0x0C0AD8F4(id, on).

## Full review (build 12, test12 MD5 878d193fe1be766c5fdb18396fe8e71a)
- Inventory: every changed byte vs stock maps to a planned patch (29 regions, 2,924 bytes); checksum/tag OK.
- Mode 8 audit (CPageSmplEdit vtable 0x0C12F3F8: enter 0x0C0CBF58, leave 0x0C0CBFE0, event, refresh 0x0C0CC0D8).
  Mode readers: display (bounded), button handler 0x0C0CB738 and dispatcher (only see 7, ev_stub maps 8->7 first),
  enter (keeps mode; key 39 -> 1, key 40 -> 5), LED (fixed in 11), refresh (pattern-mode auto exit when
  page+12 == 1 and modes 5..7) -> patched 0x0C0CC0E6 `mov #2,r4` -> `mov #3,r4`. page+12 = global flag *0x0CE327C8.
- Card writes: loop 0x0C0EF458 calls r11 (our tick_stub, was 0x0C08A700 auto-save) and r10 0x0C082EFC only while
  *0x0C138F40 != 0; pages with card work disable it (0x0C0EF4AC, 21 callers) and re-enable (0x0C0EF4BC, 30).
  So VARISPD.BIN I/O runs under exactly the same gate, task and lock 14 as Roland's PAD_INFO auto-save.
- Audio: stack (-fstack-usage) vari_fill 124, run 32, fetch 32, pad_ratio 12, base_bpm 16, tm_rate 4; PTN lookups
  return before Roland's fill is called, so max depth is unchanged from the hardware-tested builds. All divisors
  non-zero; products bounded (t<<16 with t <= 30000; tm_rate target*1000 with target <= 30000).
- Number display 0x0C0CFFF8 uses (n/100)%100 as a digit index: n >= 1000 would show a garbage glyph (no crash);
  our values stay < 1000 for orig <= 200 BPM (max CTRL 2 with PTN = 2 x pattern tempo).
- Known limitations (not fixed): 1-byte sample fingerprint can collide (~1/255) -> a re-recorded pad may inherit
  another pad's speed; CTRL 3 also works on the TIME/BPM page in pattern mode (stock CTRL 1 is inactive there).

## Build 13 (test13, MD5 05f576c1b53c919e7c12c01aead09bb0) — CTRL 3 view persists
- Tester report: after CTRL 3 stops, display returns to "OFF" (mode 7 TM view). Mode 7 is only set by Roland's CTRL1 handler
  (0x0C0CBBB0) and by our hook's 8->7 on every non-CTRL3 event; the UI loop (0x0C0D1A4E) calls page refresh
  (slot 5 -> display) every other timer tick, which then draws mode 7.
- Event sources: knobs 0x0C0AD538 (ids 0..2, hysteresis, direct dispatch via 0x0C0BDEE0, positions in
  0x0CDAA428[id] s16); buttons via queue 0x0C0BE0C0 / pump 0x0C0BDFC8 (type 0). Button handler 0x0C0CB738 only
  differs between modes 7 and 8 for id 40 (0x0C0CB8A0: modes 5..7 -> "EDT", mode 6; else exit).
- vari_event now: CTRL3 -> ctrl3() (LED region): set pos, snapshot KNOBPOS[0..1], mode 8, show. CTRL1/CTRL2 in mode 8:
  |val - snapshot| <= 2 -> swallowed (return 1); else mode 7 and to Roland (CTRL2 also resets speed). Type 0 id 40
  in mode 8 -> mode 7. All other events keep mode 8 and go to Roland. vari_snap s16[2] in .vbss.
- Host tests: UI 52 checks; resampler 760; stress; persistence 16.

## Decision: PTN and mark edits (after build 13)
- Moving the start mark (param 31 setter 0x0C08B04A -> 0x0C08AF14) re-estimates orig BPM from the marked length via
  0x0C08F13C (closest to the old BPM, 40..200) and sets mod = orig. PTN (pattern / base BPM) therefore re-fits the
  marked region, same rule as stock Time Modify PTN. Decided to leave this as is (options offered: CTRL 2 keeps
  PTN; freeze the reference BPM when PTN is set).

## Release v2.00 (= build 13 + version screen)
- Name "SP-404SX/A EXTRAfirmware", release v2.00 (a full new version over Roland's 1.07).
- Version screen: Roland's text routine 0x0C0F112C builds the digits from the number 107 (0x0C0F1128, also read
  only by the removed CPageTestVer page) by adding '0'. Only the text is changed: ones digit `add #48` at
  0x0C0F1142 -> `add #41` (7 -> '0'), hundreds digit `add #48` at 0x0C0F116C -> `add #49` (1 -> '2'): "2.00".
  Same mechanism as test build 1 (0x0C0F116C +'0' -> +'D', shown as E.01 on hardware). Two bytes vs build 13.
- Output SHA-256 3093b7e677e285e4dd1f612d9f9ccc0df6e364998bc79f1ec52df0b9c11a7ffd, MD5 9e9afbcef474e57e49d2f3d53eea403c.

## Chromatic mode (test build C1, after v2.00)
Design: the 12 pads of the current bank play one source pad at 0..+11 semitones (pad 1 = own pitch), on top of
its varispeed. Live mode only (nothing on the card, patterns untouched); "spread to bank" left for later.

Note path, mapped:
- Every note is a 4-byte MIDI-style event {+0 note, +1 source kind, +2 channel (bank half), +3 velocity},
  queued (push 0x0C09290C, pop 0x0C092934) and handled by 0x0C089330 (from the loop 0x0C08F708). pad <-> note:
  0x0C0F15F0 / 0x0C0F1610 (pads 0..59 = ch 0 notes 47..106, pads 60..119 = ch 1 notes 47..106). Panel pad
  buttons arrive as raw 0xA0 events and are converted with the current bank (param 53): pad = bank*12 + n.
- Kinds: 6 = panel pads (play_pad selects the current pad for kind 6), 3 = MIDI in (channel minus param 2,
  the MIDI channel). Note 45 with kind 6 = SUB PAD (replays the last pad, 0x0C131BA0).
- 0x0C0892AC(kind, pad, vel): vel 0 -> release 0x0C093DE4(req, pad) -> 0x0C084B48(pad) (stops it if the pad's
  gate is on); else play request 0x0C093D28 -> **play_pad 0x0C084974(kind, pad, vel)**: stops the pad's running
  voice (0x0C0842CC / 0x0C084400) => one voice per pad; allocates voice(s) (0x0C084874, list *0x0CCB7ABC) and
  starts them via 0x0C093FB8(voice, pad, x). Voice objects 0x0CCAE0C8 + 24*i (i < 12): +0 feeder, +8 player,
  +22 s8 pad (-1 = none), +23 index (= feeder +24 = the voice index vari_fill already uses).
- The only pointers: play_pad at literal 0x0C093F44 (loaded only at 0x0C093DC8), 0x0C084B48 at literal
  0x0C093F38 (loaded only at 0x0C093DF2). Both swapped to stubs (play_stub, rel_stub).

UI, mapped:
- Pages: page manager 0x0CDAF934, +0 = page shown now (object, +0 = vtable). CPagePlay vtable 0x0C12E044
  (event 0x0C0C5384 -> buttons 0x0C0C4C68), CPageSmplEdit 0x0C12F3F8, CPagePtnRec (pattern recording) 0x0C12EF24.
  Event {+0 type (0 button, 1 knob), +4 id, +5 value}; buttons: value != 0 = press. Button ids 1..12 = pads of
  the current bank, 40 = TIME/BPM.
- 0x0C0BEA7C(id) = 1 while button id is held (Roland uses it for its own combinations, e.g. ids 20, 34, 44).
- Play page messages are drawn straight from the button handler (0x0C0D0150(str), as P.ON/P.OF at
  0x0C12E034); the play page refresh does not redraw the display. The TIME/BPM page redraws on every refresh.

Implementation (vari.c "chromatic mode"):
- Gesture: TIME/BPM held + pad press (on the play page through a new CPagePlay event hook, slot 0x0C12E060 ->
  pev_stub; on the TIME/BPM page in vari_event). Same pad as the source = off, other pad = new source.
  C.ON / C.OF on the play page (Roland's message call); on the TIME/BPM page while TIME/BPM is held.
- chr_play: kinds 6 and 3, only while the shown page is CPagePlay or CPageSmplEdit and not pattern mode
  (*0x0CE327C8): a pad of the current bank (key 0..11) plays the source instead; afterwards every voice whose
  +22 is the played pad gets vkey = key + 1 (0 for a stock start, so stale tags are cleared).
- chr_release: the sounding key releases the source; other keys do nothing; everything else stock.
- vari_fill: ratio = chr_ratio(voice, pad, pad_ratio(pad)) = pad speed x 2^(key/12) (Q16 table), clamped to
  < 4x. Root key and non-chromatic voices return the pad speed unchanged, so normal speed stays Roland's fill.
- TIME/BPM page while on: plain pad presses are swallowed (they are keys), so the page keeps showing the
  source and CTRL 3 keeps setting the source's varispeed.
- Code/data: 11 more factory test page methods (event / method 5 slots, the same kind already reused), each
  with no branch in, no constant load from outside and only its own vtable pointer; slots pointed at the same
  page's `return 0` method. State in CPageTestCompleted method 2 (SDRAM, zero in the image -> power-on off).
- Host tests: test_chroma (34 checks: gesture, keys, banks, kinds, page/pattern guards, release, pitch table,
  clamps, fill rate, root key bit-exact path).
- Not verified on hardware: pattern-mode flag meaning (*0x0CE327C8, from build 12), kind numbers in practice,
  the held-button query during a page switch, display texts.
- Layout: vari_show moved out of the free area (CPageTestVer method 5) and vari_save out of the debug dump area
  (CPageTestLine method 2) to make room; vari_ev (free area) wraps vari_event so the full CPageTestMidi area
  is unchanged in size; chr_ok in the free area. Every area now has a few bytes or more left (build.py prints usage).
- build.py: the new areas count as ours in the leftover-pointer check; the three hook sites may point at their
  stubs only; after patching, literal-pool words of the stock image stay data (0x0C0CD700 is a literal whose only
  loader was in the reused CPageTestExtract method 2, and otherwise decoded as a load into our area).
- Toolchain check: GCC 13.3.0 built on macOS (binutils 2.42, `--with-multilib-list=m4,m4-nofpu`, system zlib)
  rebuilds v2.00 byte-identical (SHA-256 3093b7e6...). Test build C1: MD5 fb34470b82bc73857d41d4bf0bda53e5,
  3,959 program bytes changed, all checks passed. Not yet tested on hardware.

## Test build C2 (MD5 3f3bdbff5447d1ec6f8b641a15627e4b) — C1 hardware report fixed
- C1 report: C.ON shown, but only some pads played, and their pitches seemed random/inconsistent.
- Cause 1: the play request 0x0C093D28 drops a pad whose sample isn't loaded (0x0C08A848(head buffer of the
  pressed pad): 1 if +90152 >= 0) before play_pad, so empty keys never reached chr_play. Fix: hook the note
  handler's own literal for the play request (0x0C08948C, loaded only at 0x0C0892DE; the two other literals of
  0x0C093D28 stay stock) -> req_stub -> chr_request, which remaps keys before that check.
- Cause 2: voice start 0x0C0963AC fills the first two 4096-frame blocks (~0.19 s) through fill() synchronously,
  inside play_pad, but C1 tagged the voice only after play_pad returned: each attack used the voice's previous
  tag. Fix: chr_request sets `pend` (key + 1) before the request; the play_pad hook sets the source's `cur` from
  it just before Roland starts the voice (0 for any other start of the source); vari_fill pitches every voice
  of the source by `cur`. One value is enough because a pad plays on one voice; the per-voice tags and the
  voice table read (0x0CCAE0C8 +22) are gone.
- Host mocks now model both (request drops unloaded pads; voice start renders its first block at the speed
  vari_fill computes then); test_chroma checks all 12 keys incl. empty pads and each note's attack pitch.

## Test build C3 (MD5 c5018c9b15b822e1a03b6abeb29a9457) — loop pads
- C2 report: all 12 keys play, semitones steady. With LOOP on, every second press stopped the note, and looping
  felt inconsistent.
- play_pad: if the pad is playing (0x0C0842CC: a voice slot of the pad in state 1/2) it runs stop(pad, 0)
  0x0C084400, 0x0C0845AC(7), 0x0C0845B8() (voice list upkeep), then returns if gate (+19) is off and loop
  (+18) is on: the stock "press a loop pad again to stop". Every key is the source pad, so keys alternated.
- Fix in chr_play (the play_pad hook, so after Roland's busy/loaded checks): when the press is a key (pend) other
  than the one sounding (cur) and the source is playing, run that same stop sequence first; play_pad then sees
  a stopped pad and starts the new note. The sounding key again goes to Roland unchanged (loop stops).
- Loop restarts were checked: the sample player task's restarts (0x0C093E00 / 0x0C093E48 -> voice methods
  0x0C094130 / 0x0C0941F4) and the new-sample auto-play (0x0C08B290) do not go through play_pad, so they
  keep the note's pitch. If looping still sounds off in C3, it is something else (asked for details).
- chr_play grew to 124 B: moved to CPageTestVer method 0 (0x0C0CEC38, slot 0x0C130124 -> 0x0C0CEF48),
  passing the same checks as the other reused methods.

## Test build C4 (MD5 b6e4f6ebe0408794a3094d4c9c3a0faa) — resampling
- Report: chromatic keys stop working on the resample screen, and the gesture doesn't work there (chr_ok and the
  gesture hooks only covered CPagePlay / CPageSmplEdit; resampling is CPageReSmpling, vtable 0x0C12F270).
- CPageReSmpling: event 0x0C0CAF40 (slot 0x0C12F28C) -> buttons 0x0C0CA7C4. Page +8 = state: 1..2 choosing the
  destination (pad button: if the pad is empty, 0x0C0903D4, it becomes the destination), 3 "---", 4 RDY, 5 REC
  (texts at 0x0C12F23C...; display code 0x0C0CA64E). Pad buttons only act in states 1..2; TIME/BPM (id 40) is
  ignored on this page in every state, so the hold-TIME/BPM gesture is safe there.
- chr_ok: also CPageReSmpling with state >= 3, so choosing the destination stays stock (otherwise empty keys
  would both play and move the destination).
- Gesture on the resample page: slot 0x0C12F28C -> rsm_stub. pev_stub / rsm_stub share chr_page_event(page, e,
  Roland's handler, show); the resample page passes show = 0 so RDY / REC is never overwritten.

## Test build C5 (MD5 cda07ba1db88e4e653dca75c2dbb517f) — five octaves, CANCEL exits
- Requested: CANCEL leaves chromatic mode (a separate mode), and banks A..E as a keyboard with bank C pad 1 at
  the source's own pitch (A/B lower, D/E higher). Bank E needs up to +35 st = 7.55x; owner chose to extend
  the engine to 8x. Automatic jump to bank C not done (bank select 0x0C0D0B10 is tangled with A/F toggling
  and other state); the bank stays where it is.
- Buttons: switch test order table 0x0C12FFC4 + CPageTestSw texts: 34 = CANCEL ("CAN", 0x0C130030), 35 = REMAIN.
  Bank buttons A..E = ids 25..29 (play page: 0x0C0D0B10(id - 25)). On the play page CANCEL is only a modifier
  (Roland checks it held: 0x0C0BEA7C(34)); on the resample page id 34 has its own action (0x0C0CAA72).
- Keys = pads 0..59 (banks A..E), semitones = pad - 24; banks F..J stock. MIDI: base channel notes 47..106 =
  pads 0..59, so note 71 = root, one contiguous 60-note range.
- CANCEL: a tap (press, release, no other button press in between) on the play / TIME/BPM page turns the mode
  off (C.OF); the resample page hook ignores CANCEL (show = 0) so it keeps cancelling the resample. TIME/BPM +
  pad now only selects the source (the source again keeps it on).
- chr_ratio: semitones -> octave shift (exact) x 2^(s/12) table, no division (GCC used dmulu.l for / 12 and
  % 12; not on the allow-list, so a subtraction loop). Worst error 0.05 cent over all 60 keys. Stored key
  bytes above 60 are ignored (stress test found the overflow). Clamp V_MAX just under 8x; PTN keeps R_MAX 4x.
- Resampler: the one-at-a-time path consumes floor(ph) <= floor(r) + 1 frames; tL/tR 4 -> 8 frames supports
  r < 8x (ASan: the old 4-frame buffer overflows above 4x, confirmed with the new cases). frames_needed stays
  < 2^32 (ph + 4095 r < 2^16 + 2^31). vari_fill frame 108 B (+16).
- Host tests: resampler 1080 cases bit-exact (new: 4x..7.9x and 1/8x); stress now randomizes chromatic keys and
  stored bytes (420M source frames for 307M outputs); test_chroma covers the 60-key layout, F..J, CANCEL taps
  and combinations, resample CANCEL, clamps, every key x speed.
- One more reused method: CPageTestDevice method 0 (0x0C0CF49C, slot 0x0C1302F0 -> 0x0C0CF7B8).
- To watch on hardware: SD read speed with long samples at 6..7.5x (bank E).

## Test build C6 (MD5 ba79701d3039baa55de0081b2209c019) — empty banks, SHIFT combination, C.ON on screen
- C5 report: banks C..E didn't play from the panel (MIDI did); in fact any bank without samples. The flag
  *0x0CE327C8 (taken from build 12 as "pattern mode") is "no current pad": set by the parameter code when a bank
  is selected (0x0C082B80 / 0x0C082C7C -> setter 0x0C0F1A3C(1)), cleared by play_pad for panel presses
  (0x0C0F1A3C(0)); getter 0x0C0F1A34 (the TIME/BPM page shows the pattern tempo in that state). chr_ok refused
  keys while it was set: in a bank with samples the first press played its own pad and cleared it; in an empty
  bank Roland dropped the press, so it stayed set. Pattern mode is a page of its own (CPagePtnSel, slot 18;
  pattern recording CPagePtnRec), so chr_page() now decides on the page only.
- Page slots (registry 0x0CDAF84C filled at 0x0C0BEF24 from 0x0C138C20): 1 Play, 2 MFXSelect, 3 TrigLevel,
  4 Smpling, 5 ReSmpling, 6 SmplEdit, 8 PadDel, 9 PadDelAll, 10 PadExch, 11 PadCopy, 13 SdFormat, 14 Remain,
  18 PtnSel.
- SHIFT = button 20: no action of its own on the play page (handler table 0x0C0C4EF4, index id - 15), only
  checked held (with 39 / 40: BWD / FWD while *0x0C138F5C is set; with 44). Not confirmed on hardware.
- Combination SHIFT + TIME/BPM + pad (outside FWD mode): the TIME/BPM press is kept from Roland (chr_eat: play
  page hook before Roland's handler, vari_ev on the TIME/BPM page); the pad selects the source; chr_request
  drops panel notes and chr_release ignores releases while SHIFT and TIME/BPM are held on a chromatic page.
- C.ON: the play page's idle display is blank (enter clears it, 0x0C0CFF34); Roland draws values / messages
  over it. New hooks: CPagePlay enter (slot 0x0C12E050 -> pen_stub) and refresh (slot 0x0C12E078 -> pref_stub;
  the UI loop calls vtable +52 of the shown page every other tick, 0x0C0BEA48). chr_st.show is set on enter and
  by every chromatic note (note task); the refresh (UI task) draws C.ON with Roland's message call.
- More reused methods (same checks): CPageTestMute method 3, CPageTestSw method 0, CPageTestCompleted method 0,
  CPageTestVolume method 5. Stubs split in two groups.

## Test build E1 (MD5 55170ff23b200b76bcb328a3aa7c89cc) — chromatic mode per bank, menu, MIDI channels, saving (replaces the C builds' design)
- Owner's redesign: SHIFT + TIME/BPM turns the last pad played into its bank's chromatic source and opens a
  chromatic menu (TIME/BPM blinking); CTRL 1 MIDI channel (lowest free by default; only free ones offered;
  fully left OFF), CTRL 2 mono / poly, CTRL 3 octave -2..+2; any number of banks; MIDI note 60 = own pitch,
  silent above B6 (owner's choice), octave knob for pads only; saved on the card. Poly is left for E2 (one
  risky change per build): stored and shown, plays mono.
- Menu = TIME/BPM page mode 9. The play page event hook only flags SHIFT + TIME/BPM (Roland still opens the
  page); the page's first display (our hook) opens the menu. In mode 9 Roland ignores the knobs (dispatcher
  handles modes 1..7) and leaves the page on TIME/BPM (handler 0x0C0CB8A0: modes other than 5..7 -> exit).
  LED: the TIME/BPM page refresh draws the display (0x0C0CC10C) and then the LEDs (0x0C0CC110, 0x0C0CBEFC); the
  LED routine's path for modes outside 1..8 now writes 2 (blink) to the TIME/BPM LED (0x0C0CBF12 e500 -> e502).
  LED driver: per-LED patterns in a multi-plane buffer scanned on a global clock (0x0C0ADEF8).
- Display font (0x0C0AE9E4, tables at 0x0C12CA94.. for digits, 0x0C12CA8F + 'A'): every letter has a glyph.
- MIDI in: the receiver posts note events for every channel (0x0C0F2670..: note <= 127 and MIDI on); the note
  handler 0x0C089330 subtracts the SP's channel (param 2) and drops channels other than it and the next. Hook:
  the event loop's literal for it (0x0C08F778, the loop calls it with r4 = event, result ignored) ->
  note_stub -> chr_note: kind 3 on a chromatic bank's channel plays its source through Roland's play request
  (object 0x0CCAE0C4) with the pitch pending; note off (velocity 0 or 255) releases it via 0x0C084B48.
  Pattern playback posts kind 2 (sequencer 0x0C0BBB48).
- State: chr_tab (CHROMA.BIN: "CHR1" + 10 x {src + 1, channel, mode: octave + 2 in bits 0..2, poly bit 3,
  fingerprint}), chr_st (per bank: sounding key / MIDI note, current pitch; pending pitch; menu). Mono pitch
  per source; the per-voice fill path is unchanged. chr_check turns off entries that don't fit or whose
  sample fingerprint changed (load and every tick). chr_tick wraps vari_tick (tick_stub literal) for load/save.
- Code space (E1 needs ~2.9 KB): more factory test page methods, with new build checks.
  * Pool-sharing methods (chrx/chry/chrz: CPageTestExtract / Midi / Mute method 5): constant loads into them
    only from their page's earlier methods (POOL_SPANS); each span + area has no branch in from outside, no
    pointer in except from test page vtables, and no test vtable load (constructors run at boot). Rejected:
    CPageTestVer m3, CPageTestVolume m3, CPageTestSw m2 (loaders after a constructor, in code not proven dead).
  * First methods starting right after a literal pool word (chrs/chru/chrv): start check accepts a stock pool
    word before the prologue.
  * chrw = 0x0C0CE860..0x0C0CEC34 (980 B): helper functions after the CPageTestSw constructor (0x0C0CE838..,
    live via the init table at 0x0C131B04, kept), reached only by 6 branches from CPageTestVer methods (4 in
    chrl, already ours). The build checks exactly those sources and their span.
  * Every function in its own section; placement found with a small bin-packing search (link.ld).
  * Allow-list kept as is: GCC's dmulu.l (/ 12) and rotcl (bit packing) avoided by code shape (loops, mode
    layout with poly in bit 3).
- Host tests: test_chroma rewritten (78 checks: menu, knobs, channel lists, OFF, keys and octaves, pages,
  releases, MIDI notes / offs / range / other channels, two banks, loops, every pitch x speed, saving incl.
  random file contents, C.ON); resampler 1080 bit-exact (down to -60 semitones); stress with per-bank state.

## Test build E1b (MD5 884f1a72ddd2cce83cac3eee82175170) — MIDI chromatic while resampling
- E1 report: chromatic pads work while resampling, MIDI doesn't. The MIDI receiver (0x0C0F2528, r8 = event)
  posts a note only if 0x0C08FD70() == 1 (0x0C0F2676..7C); that returns 0 while *0x0CC1CB8C is set (sampler
  recording) or *0x0CCAFCF8 == 1, so stock ignores all MIDI notes while sampling / resampling.
- Hook: the receiver's own literal for it (0x0C0F2784, loaded only at 0x0C0F2676; the note handler's literal
  0x0C089480 stays stock) -> gate_stub (passes r8) -> chr_gate(event, gate): a kind-3 note on a chromatic bank's
  channel while the resample page is at RDY / REC (chr_page() == 2) gets through; everything else gets Roland's
  answer. Host tests: 10 gate checks.

## Test build E1c (MD5 1e7cc6b8ccfb3586c0ce9e1706621e64) — chromatic MIDI starts the resample
- E1b confirmed on hardware (MIDI chromatic plays while resampling). Report: at RDY only a pad press starts the
  resample, not a chromatic MIDI note.
- Resample start: Roland's note handler 0x0C089330 first calls 0x0C08FDDC(): if the sampler (0x0CC1CB88) is armed
  (+4 state 1, +8 1, +20 1) it runs 0x0C08FD98: sampler state -> 3 (recording) and message 0 to the UI queue
  0x0CDAF744 (0x0C0D1BA0); the UI loop (0x0C0D1AE0..) hands it to the page's method 5 (vtable +44), and the
  resample page's 0x0C0CAFFC moves RDY -> REC from the sampler's state (query 0x0C0901FC id 0 = *0x0CC1CB8C).
  So the first note event reaching the handler starts the resample. chr_note handled chromatic MIDI before
  Roland's handler and skipped it; it now calls 0x0C08FDDC first for every event on a chromatic channel.
- chr_show moved to chrw (chr_note grew). Host tests: 3 more checks.
- E1c confirmed on hardware (2026-11-02): a chromatic MIDI note at RDY starts the resample.

## Test build E1d (MD5 aa86410c1c0133386cb2f2428b8a5d32) — any MIDI note while resampling; CTRL 2 mono only
- Request: any MIDI note (not only chromatic channels) can start the resample; remove POL from CTRL 2 for now.
- Roland checks "MIDI notes allowed" (0x0C08FD70: 0 while the sampler runs) twice: in the MIDI receiver (literal
  0x0C0F2784, hooked in E1b) and in both note handlers for MIDI events (shared literal 0x0C089480, loaded at
  0x0C08930A in 0x0C0892F0 and 0x0C08935E in 0x0C089330, each right after a kind == 3 test, jsr/n @r3, no
  arguments). Opening only the first would start the recording (0x0C08FDDC runs first) but drop the note.
  Now: chr_gate lets any MIDI note through at resample RDY / REC, and chr_gate2 (gate2_stub on 0x0C089480)
  answers 1 there, Roland's answer elsewhere. Choosing the destination and sampling stay stock.
- CTRL 2 shows MON and keeps the poly bit clear (POL text removed).

## Test build E1e (MD5 5ea84e913f6b901b87230cd4b5139bf7) — menu exits on another pad when OFF
- Stock TIME/BPM page: a pad other than the one shown -> setpage(1) (0x0C0CB8C4), back to the main screen; the
  same pad does nothing. In the chromatic menu, pad presses now go to Roland when the menu's bank is OFF (so the
  same happens); while the bank is chromatic they stay keys (swallowed for the page).
- MIDI channel 2 question: the SP-404SX/A receives on its channel (param 2) for pads 1..60 and on the next one for
  pads 61..120 (0x0C089330: channel - param 2, 0x0C0F1610), so chr_used reserves both. Kept as is (owner didn't
  choose to free it).

## Test build v2.10a (MD5 e1f88bfa3dfdd68121ceb4cfa6ff52d7) — version 2.10, menu exit, page keys, HOLD
- Version: release name becomes v2.10. Version text routine 0x0C0F112C: digits of 107 at 0x0C0F116C (hundreds),
  0x0C0F115A (tens), 0x0C0F1142 (ones), each `add #48`: now +49, +49, +41 -> "2.10".
- Menu: Roland's TIME/BPM page handler takes SHIFT + TIME/BPM for itself, so in mode 9 chr_menu_ev leaves the page
  itself on any TIME/BPM press (setpage(1), 0x0C0BE884, as Roland's own exit at 0x0C0CB8C4).
- TIME/BPM page outside the menu (TIME/BPM views 5..8 and START/END/LEVEL views 1..4): a pad of a chromatic bank
  is swallowed (chr_padkey), so the page stays (Roland would setpage(1) for another pad). Notes play anyway.
- HOLD: hold state per pressed pad 0x0CE327DC[pad]; on press, 0x0C0F1D50 arms it (1, or 2 with HOLD on,
  *0x0CE327D8) only if R_GET(38 = GATE, pad) == 1; on release 0x0C0F1CB8 (state 2) latches it (3) and drops the
  release; pressing a latched pad turns into its release (0x0C0F1CE8 / 0x0C0F1D34). Keys had their own GATE (off,
  or empty pads), so only the source latched. Hook: that R_GET call's own literal 0x0C0F1DD4 (loaded once, at
  0x0C0F1D5A) -> hold_stub -> chr_holdget: keys answer with the source's GATE. Each key latches like a pad.
- Varispeed copy / exchange (reported not following): nothing in its saving path changed since v2.00 except that
  the tick goes through chr_tick (which calls vari_tick unchanged); the PAD_INFO pointer table 0x0C17B14C is never
  rewritten (only entries are), so the fingerprint reads the right pads. Asked the owner for details.

## Test build v2.10b (MD5 3dcd9d530a3ff3129301c02248b211be) — MARK keeps the chromatic note
- Report: MARK on a sounding chromatic note -> the sample continues at its own pitch until the next key.
- chr_play set cur = pend (0) for every non-key start of the source. MARK has Roland restart the pad itself
  (candidate: 0x0C08B290, which re-estimates the BPM from the marks and requests the pad again with kind 6, through
  the play request's own literal, not the note handler's). Key presses of a chromatic bank always come with a
  pending pitch (the source pad is a key of its own bank), so a kind-6 start without one on a chromatic page is
  Roland restarting the source: cur is kept. Other kinds (pattern playback = 2) and other pages: own pitch.
  The exact MARK path is not traced; the rule covers any such restart.

## Test build v2.10c (MD5 cc470b9ebb1bf00a55dfec7ad36ac864) — varispeed follows copy / exchange explicitly
- Report: after exchanging two pads at different speeds, each pad kept its own speed (same for copy). Cause: the
  v2.00 design moves speeds in resync by matching 1-byte fingerprints (data end, format, channels); identical
  samples (a copy and its source, or two copies) have equal fingerprints, so a swap or copy between them is
  invisible, and with several identical pads resync takes the first match's speed.
- Roland's path: copy page (CPagePadCopy, pad handler 0x0C0C31B4) confirms with 0x0C0904C0(src, dst), exchange page
  with 0x0C090464(a, b). Both set params 60 / 61 and post command 12 (copy) / 11 (exchange) to the file task
  (event 0xA4, byte 3 = command; switch 0x0C08F5B0). Job wrappers 0x0C088BB0 / 0x0C088C6C call the workers
  0x0C087A64 (copy) / 0x0C087DEC (exchange) through their own literals 0x0C088BF8 / 0x0C088CB4 (each loaded
  once, jsr/n; the workers are referenced from nowhere else), then post the result back (byte 2: 1 = done, 2 =
  failed; the worker returned 0 / non-0). The workers read params 60 / 61 themselves and save PAD_INFO.
- Hook: both literals -> xcopy_stub / xexch_stub -> vari_xop(worker, exch): reads the pads (params 60 / 61) and
  their speeds before the job, runs it, and on success sets dest = source speed (copy) or swaps (exchange), with
  fresh fingerprints and the save timer started. The speeds are taken before the job because resync (100 ms tick,
  other task) may see the half-done PAD_INFO. Chromatic banks are unchanged (a bank whose source sample changes
  still turns off).
- Space: vari_xop 172 B + vari_xset 48 B in chrw; chr_check moved from chrw to chry. Stubs in chrstubs2 (shared tail).

## Release v2.10 (= test build v2.10c, SHA-256 733885e5935d0c2c4c887f0446afa8e2546d2520223cec7ccbe9297c08066b54)
- Built with GCC 13.3.0 / binutils 2.42 built from source on macOS; byte-identical to the v2.10c file tested on
  hardware. Patch data regenerated (RELEASE = '2.10': 246 runs, 6784 bytes).
- Checks: host tests; patch.py output identical to the build; the web patcher's code (patcher-core.js + patch
  data) run in JavaScriptCore (no Node on this machine; same checks as check_web_patch.js): official file
  accepted, result byte-identical with the release hash, patched file recognised, modified input refused.

## After v2.10 — HOLD on every key (reported: only the source latches, keys stop on release, GATE on)
- Roland's HOLD layer 0x0C0F1818 (panel 0xA0 events, converted by 0x0C0F1738 with the current bank into the key's
  own note / channel; pad = 0x0C0F1610(ch, note)) arms and latches per pressed pad, i.e. per key; the v2.10a hook
  makes the arm's GATE lookup answer the source's GATE, so keys did arm and latch.
- Cause: release-all 0x0C0F1E94 (called from many page handlers, e.g. the play page at 0x0C0C4C4A, result = HOLD
  LED). Per bank (0..9, back to 0x0C0F1EDE) it takes m = 0x0C085074(bank) (bit n: pad bank*12 + n has a voice
  playing, from the voice list) and walks the 12 pads: a pad in states 2..4 whose bit is clear is released (release
  event, state 0); if the bit is set it is kept only if R_GET(38 = GATE, pad) == 1. A key never has a voice of its
  own (the source's voice plays it), so every latched key was released on the next pass.
- First attempt (hooking only the GATE lookup) did not help on hardware: keys never get past the bit test.
- Hooks: the mask literal 0x0C0F1FE0 (loaded once at 0x0C0F1EDE, `mov.l @(8,r15),r4; jsr @r3`) -> chr_playmask
  directly (no stub: release-all sets mach / macl only after this call, and Roland's mask function clobbers them
  anyway): on a chromatic bank with anything playing (only the source can play there), all 12 bits are set. The GATE
  literal 0x0C0F1FEC (loaded once at 0x0C0F1EF4, kept in macl; called at 0x0C0F1F26 / 1F8A / 200C / 2074 as
  `sts macl,r1; mov r8,r5; jsr @r1; mov #38,r4`) -> hold_stub -> chr_holdget, so keys answer the source's GATE (the
  stub saves mach / macl, which hold release-all's two function pointers there). The two other R_GET literals of
  this code ask for the bank (53, 0x0C0F1908) and the MIDI channel (2, 0x0C0F1730).
- One voice per bank: a key latched earlier stayed at state 3 after another note took the voice; its next press
  was turned into its release (ignored by chr_release, not the sounding key). chr_holdclr (chrz) clears state 3 of
  the bank's pads when a key or MIDI note starts the source (chr_play with a pending pitch).
- Bank off with a latched key: the source kept sounding (release-all then releases the key pad, which no longer maps
  to the source). chr_off (chrx, 28 B, tail call) releases the source (R_RELPAD) when CTRL 1 goes to OFF; CANCEL
  now goes through chr_knob(0, 0) too.
- Space: chrz 272 of 288 B, chrw 964 of 980 B, chrh 100 of 100 B (chr_playmask), chrx 464 of 464 B.

## Release v2.11 (fixes only, SHA-256 a66d915701e90430fad1263ec63f8f1f7e5e0e441c9a5465d3139e5f877a52f4)
- The last fix test build (MD5 0c058823deea623db4c801ad072fee92, tested on hardware) plus the version screen:
  ones digit `add #41` -> `add #42` at 0x0C0F1142 ("2.11"). Built with GCC 13.3.0 / binutils 2.42 built from
  source on macOS. Patch data regenerated (RELEASE = '2.11': 260 runs, 7013 bytes).
- Checks: host tests; patch.py output identical to the build; the web patcher's code (patcher-core.js + patch
  data) run in JavaScriptCore (no Node on this machine; same checks as check_web_patch.js): official file
  accepted, result byte-identical with the release hash, patched file recognised, modified input refused.

## Issue #1: long samples stop after their head at high speed (branch varispeed-stream-cutoff; take 2 works on hardware)
- Report (v2.00, still on v2.10): varispeed in the last ~10 CTRL 3 positions before PTN (about 1.4x to 1.5x), or
  chromatic around +7: a ~10 s sample plays about a second and stops. Only if the speed is set before the pad starts
  (raising it during playback is fine), only long samples.
- Card streaming, mapped (forward feeder vtable 0x0C0F5F18, the same methods in all 5 forward classes):
  feeder +8 card chunks after the head, +12 chunks read, +16 cursor, +20 buffer the next refill writes,
  +32 state (0 head, 1 / 2 card buffer 0 / 1, 3 tail), +36 next state, +0 / +4 end of buffer 0 / 1, +48 buffer 1's
  first load pending, +68 head end. Head 64 KB in the pad's RAM head buffer; then two 24 KB card buffers in turn
  (stereo 6,144 frames, mono 12,288). init slot 24 (0x0C0913A0, >= 3 chunks) reads chunk 1 into buffer 0, presets
  both end pointers, sets +48 = 1 and +20 = 1; slot 32 (0x0C091464) loads buffer 1 (+48 = 0, +20 = 0); refill slot 16
  (0x0C0912C8) reads the next chunk into buffer +20 and flips it, returns -1 when +8 <= 2.
- Fill 0x0C0914B8 sets *flag after finishing a card buffer (only when +8 > 2). Entering a buffer whose end pointer
  is behind: 0x0C084B9C and return 0 (the voice ends). Entering buffer 1 before its load: plays what it holds.
- Queues, all run by the sample task (entry 0x0C0951B0, priority 1, 32 KB stack; event loop 0x0C0951E0):
  refill 0x0C094968(voice) -> ring 0x0CCAF0F4, event 32 -> 0x0C094C6C -> 0x0C0943AC -> 0x0C0911B4 (+40 > 0: skip
  once; else slot 16; on -1 the pad is released via 0x0C093DE4). Buffer 1 load 0x0C0949A4(voice) -> ring 0x0CCAF4F4,
  event 4096 -> 0x0C094CEC -> 0x0C0943D8 -> slot 32. Loop order per pass: service (4), refills (32), loads (4096).
  Voice = feeder +24 (voice objects 0x0CCAE0C8 + 24 * i).
- Notes run in the sample task too: event 16 -> 0x0C08F83C -> note loop 0x0C08F708 -> play_pad -> 0x0C093FB8 ->
  voice start 0x0C0963AC. The start renders 4 or 5 blocks of 4096 frames at once (player +0x140C4 = 4 or 5), blocks 1 and 2
  with one flag; after block 2 it queues buffer 1's load (if +48 and the pad's info byte +20 == 0) and refills a
  finished buffer itself (0x0C0911B4); after blocks 3..5 it queues refills (pad info +20 != 0: refills directly).
  Nothing queued can run before the start returns.
- Cause: a stereo start consumes 4 x 4096 x r frames. Stock (r = 1) stays inside head + buffer 0 (22,528 frames).
  At r > 1.375 it passes buffer 0 and reads buffer 1 before its load; past head + 2 buffers it needs buffer 0 again,
  whose refill is only queued, and fill ends the voice: knob 112..124 (1.38x .. 1.50x), after 28,672 frames
  (0.65 s); mono only at chromatic speeds (> 2.75x). Once a note runs, the task keeps both buffers loaded, so raising
  the speed later works. A second problem at > 1.5x stereo: a block can finish two buffers, and *flag (one bit per
  call) queues only one refill.
- Test build issue1 (SHA-256 0f6baca1..., MD5 e52dca63...) FAILED on hardware: long samples cut out after 1-2 s at
  every varispeed, slower ones too. It called the sample task's queue drains (0x0C094CEC buffer-1 loads, 0x0C094C6C
  refills) from inside vari_fill, before each Roland fill call, at any speed but normal. Roland never runs them
  there, and they aren't safe there: every drain sets the interrupt mask to 15 around its dequeue (0x0C0EE8B4 ->
  0x0C0EC858(15)) and then to 0 (0x0C0EE8C0 -> 0x0C0EC858(0)), not back to the caller's level; and the buffer-1
  load (slot 32) runs 0x0C094E78 -> 0x0C094DF4 around its card read, which runs queued block fills (0x0C096F2C,
  i.e. fill and vari_fill again, possibly for a voice already inside its fill). Which of these ended the notes
  isn't proven; the host model had none of them, so it passed.
- Playback refill, mapped: block fills run from queue 0x0C137930 (queued by the hand-off service 0x0C096914 via
  0x0C094B3C, event 2048 -> 0x0C094DF4 -> 0x0C096F2C). After a flagged fill 0x0C096F2C refills directly:
  0x0C0911B4(feeder) when player +16 == 0 (0x0C097012). Only the voice start (0x0C0962E4..) queues refills or loads.
- Fix, take 2 (vari.c, voices faster than normal only; normal, OFF and slower run exactly the v2.11 path): after
  each Roland fill call that flagged a finished buffer, clear *flag and refill it directly with 0x0C0911B4, the call
  Roland's playback service makes after a flagged fill (stream_refill, led area). Nothing is left in *flag, so the
  caller neither refills nor queues; a block that finishes two buffers refills both. Each of our fill calls asks for
  < 4096 frames, so it crosses at most one buffer end. On a faster note's first fill with +48 set and +8 > 2: clear
  +48 and refill, which loads buffer 1 (+20 = 1), as Roland does for pads it streams synchronously; the start then
  doesn't queue that load. No drains, no queue, no interrupt-mask change. The reverse classes never set +48.
- Space: cur_pad moved from the dump area to dev (dev 404 of 404 B), dump 1132 of 1132 B, led 192 of 196 B.
- Host test test_stream models the head, both buffers, end pointers, the start's queues and its 4- or 5-block
  burst, and the playback service's direct refill: v2.11 fails 175 of 628 cases (stereo from knob 112 with a 4-block
  start), take 2 plays all 628 through, every frame from the right chunk, no buffer reloaded while in use, and at
  normal speed and slower never refills on its own. Test build issue1b: SHA-256 6d6d0ba7..., MD5 46b28f27....
- To check on hardware: a ~10 s stereo and a mono sample at knob 124, started cold, several times; chromatic +7 and
  higher (+12, +24) on the same samples; PTN at a fast pattern tempo; reverse; loop on and off; normal speed and
  OFF unchanged; several long samples at once (other voices keep streaming while one starts).

## Release v2.12 (fixes only, SHA-256 a717922dc42cadd133f5f23719e112817bd3239bc18460e5407f6a049a6aeeb1)
- Test build issue1b (MD5 46b28f2779c812f903bb582f0244ada2, tested on hardware) plus the version screen: ones
  digit `add #42` -> `add #43` at 0x0C0F1142 ("2.12"); the unpacked image differs from issue1b only at 0x0C0F1143.
  Built with GCC 13.3.0 / binutils 2.42 built from source on macOS. Patch data regenerated (RELEASE = '2.12':
  258 runs, 7108 bytes).
- Checks: host tests; patch.py output identical to the build; the web patcher's code (patcher-core.js + patch
  data) run in JavaScriptCore (no Node on this machine; same checks as check_web_patch.js): official file
  accepted, result byte-identical with the release hash, patched file recognised, modified input refused.

## Mute groups, test build A (branch pad-mute-group, SHA-256 83caf18b..., MD5 7ebda162...; works on hardware)
- Owner's design: per pad a mute group 1..10 or none; a pad starting stops the other playing pads of its group in
  any bank (choke). SHIFT + MARK on the play page opens a menu for the current pad (overlay on the main screen, not
  a page): CTRL 1 OFF fully left, then 1..10, shown OFF / M 1 .. M10; CTRL 2 / 3 reserved (auto chop later); MARK
  blinks; MARK closes it; the edited pad plays and keeps it; any other pad or button closes it. Saved on the card
  and following the sample on copy / exchange: build B (one risky change per build).
- Stock MARK (SP-404SX manual): sets a sample's start / end points while it plays (MARK lights); hold MARK + pad
  to change them. No stock SHIFT + MARK function found; the play page handler passes MARK on regardless of SHIFT.
- Buttons and LEDs: LED setter 0x0C0AD8F4(led, 0 off / 1 on / 2 blink). Button -> LED table at 0x0C138B74 (and a
  copy at 0x0C138BD4), by button id: pads 1..12 -> 49..60, 13 -> 61, 14 (HOLD) -> 48, 15..19 -> 0..4, 25..30
  (banks) -> 6..11, 34 / 35 (CANCEL / REMAIN) -> none, 36 -> 18, 39 (START/END/LEVEL) -> 22, 40 (TIME/BPM) -> 21.
  Play page button handler 0x0C0C4C68: presses of ids 15..44 go through a jump table at 0x0C0C4EF4. Id 36 posts
  {0xA4, 6, 0, 13, 1} on press and {..., 0} on release (0x0C08F244 -> sample task, queue 0x0C0928F8), the only
  non-bank button reporting both: MARK, LED 18 (confirmed on hardware by build A). 37, 38, 41..43 look like
  the effect buttons, 32 / 33 / 35 / 22 open pages 4 / 5 / 14 / 18.
- Play page hooks: pev_stub -> mute_page_event (menu, then chr_page_event, then Roland's 0x0C0C5384, which sends
  buttons to 0x0C0C4C68 and knobs to 0x0C0C51E8; the return value isn't used, a taken event returns 0);
  pref_stub -> mute_page_refresh (chr_page_refresh, then the menu's text R_SHOWS and LED 18 = 2 while open);
  chr_page_enter closes the menu. The opening / closing MARK press and its release are taken (Roland would start
  or end marking with them). Choke: chr_play (every pad start) calls mute_choke before Roland's play_pad: other
  playing pads of the group stop with chr_stop (Roland's stop sequence).
- RAM: mute_st {g[120], open, pad, eat, txt[4]} in the Phones test page area (data only, after the chromatic texts).
- Space: EXTRA entries may now list several vtable slots, one per method of a run of a test page's methods (each
  slot pointed at the page's `return 0`; build.py checks every pointer into the run is one of them, all in test
  vtables). The LED page's area now covers methods 0..5 (old `led` + `chre`), the Phones page's methods 0..6
  (old `chrg`), and new areas: mutea = CPageTestVolume methods 0..6 (0x0C0CF1BC..0x0C0CF304; their pool is shared
  only with the page's helpers 0x0C0CEFAC / 0x0C0CF030, called only by those methods: POOL_SPANS), muteb =
  CPageTestSw methods 1..6 (0x0C0CE768..0x0C0CE834; helpers 0x0C0CE548 / 0x0C0CE608 and method 0 = chrp),
  mutec = CPageTestMicExt methods 0..1. Use: mutea 308 / 328, muteb 184 / 204, mutec 48 / 68, led 384 / 404,
  chrg 200 / 232. Still unclaimed: the dead tails of the Line, MicInt, Battery, Device and Completed pages.
- Host test test_mute: opening (no current pad, MARK alone), all 128 CTRL 1 positions (monotonic, OFF only at the
  left, every group, zones >= 10 positions), texts, knobs taken, refresh order, edited pad / other pad / other bank
  / other button / MARK closing and release taking, page enter, choke across banks and kinds (panel, pattern, MIDI),
  only playing pads stopped.

## Mute groups, test build B (SHA-256 13eecd99..., MD5 f78c9276...; works on hardware)
- Build A report: works as designed (menu, MARK blinking on LED 18, closing, choke).
- Saving: MUTEGRP.BIN = "MUT1", 120 groups (the start of mute_st, written / read verbatim), 120 sample fingerprints
  (pad_fp at the time of saving; 120 B on the stack, as varispeed's resync) = 244 B. Read after PAD_INFO is
  (re)loaded (vari_need_load, with VARISPD.BIN and CHROMA.BIN); a missing / short file, another magic, a group
  above 10 or a pad whose fingerprint differs: no group. Written 1 s after the last change (menu, cleared group,
  copy / exchange), only with the card ready, under lock 14 like the others.
- Sample changes at runtime: no fingerprint table of our own. tick_stub -> mute_tick, before chr_tick / vari_tick:
  a pad with a group whose pad_fp differs from varispeed's stored fingerprint (vari_tab.e[p].fp, which varispeed's
  resync updates in the same tick right after) lost its sample (delete, record over, import): group cleared.
- Copy / exchange: xcopy_stub / xexch_stub -> mute_xop (params 60 / 61 read before the job, then vari_xop, which
  runs Roland's job and moves the speeds); on success the destination gets the source's group, exchange swaps.
  Groups are read before the job as a tick can run on the half-done PAD_INFO and clear the destination's group.
- Space: the helper functions of the reclaimed CPageTestVolume / CPageTestSw methods, called only by those methods,
  are reclaimed too (HELPER_BLOCKS, generalised from chrw's HELPER_BLOCK: the only branches into each block are the
  listed ones, all from inside the page's methods span; nothing else points or loads into it): muted =
  0x0C0CEFAC..0x0C0CF1BC (mute_load, mute_tick, the path; 496 / 528 B; callers in mutea), mutee =
  0x0C0CE548..0x0C0CE720 (mute_xop, mute_save; 272 / 472 B; callers in chrp + muteb). mute_st 136 B (chrg 208 / 232).
- Host test test_mute (saving part): boot with no file, write timing (not within a second, once after it), file
  layout, reload, sample changed while away, delete / record over at runtime, copy, exchange, exchange of identical
  samples, failed job, invalid pads, a tick during the copy, invalid files (magic, group > 10, short).

## Mute groups, test build C (SHA-256 e8db260e..., MD5 045d8f01...; not yet on hardware)
- Build B report: works as designed. Code review found one edge case: the MARK release owed to the menu (after the
  press that opened or closed it) is taken by the play page hook; if it happened on another page (MARK held while
  leaving the play page), the flag stayed set and swallowed the next ordinary MARK release on the play page, so
  Roland could think MARK held (hold MARK + pad = start / end point editing). Fix: the flag is cleared on any MARK
  press while the menu is closed (before the SHIFT check that may set it again) and on play page enter. test_mute
  covers both.

## Pan, test build A (branch per-pad-pan, SHA-256 7fe60b73..., MD5 6521db94...; works on hardware, no sound by design)
- Owner's brief: per-pad pan, SHIFT + START/END/LEVEL menu (TIME/BPM page mode 10), CTRL 3 L50 .. C .. R50, saved
  as PAN.BIN following the sample; balance law (centre bit-exact, attenuate the far side, no boost). Staged: A =
  menu / LEDs / saving (no sound change), B = stereo pads, C = mono pads.
- START/END/LEVEL = button 39. Play page (jump table 0x0C0C4EF4 -> 0x0C0C50CE): in FWD mode with SHIFT it is BWD
  (posts control 54; 40 posts 55 = FWD); otherwise SHIFT isn't looked at: if 0x0C0903D4(pad) or 0x0C0F1A34(),
  R_SETPAGE slot 6 = CPageSmplEdit (0x0C0C5196), whose enter (0x0C0CBF58) picks mode 1 if 39 is held, 5 if 40.
- CPageSmplEdit buttons: jump table 0x0C0CB7B8 by id. 39 -> 0x0C0CB888: modes 1..4 leave for the play page,
  any other mode (5..10) shows text 0x0C12F3F4 and sets mode 1 (so the pan menu takes 39 itself). 40 ->
  0x0C0CB8A0: modes 5..7 leave, others -> mode 6. With CANCEL held, 39 is dropped. Pads 1..12 -> 0x0C0CB820:
  @(12,page) == 1 -> leave; pad == the page's pad @(8,page) (R_GET(52) at enter) -> stays (the note plays through
  the note path); another pad -> R_SETPAGE(page, 1). Independent of the mode. Knobs (0x0C0CC078): modes 1..4 ->
  0x0C0CB9CC, 5..7 -> 0x0C0CBB7C, others dropped.
- LED routine 0x0C0CBEFC: modes 1..4 LED 21 = 0, 22 = 1; 5..8 (range patched) 21 = 1, 22 = 0; else 21 = 2 (v2.11
  blink, the `e415` in the jsr's delay slot = LED 21 = TIME/BPM), 22 = 0; then MARK's LED 18 (0x0C0D13B8), others,
  HOLD's 48. Its two callers (refresh 0x0C0CC110, enter 0x0C0CBFD0) use bsr, out of reach of our areas, so the page's
  enter / refresh vtable slots (0x0C12F404 -> 0x0C0CBF58, 0x0C12F42C -> 0x0C0CC0D8; both use only r4) go to
  pan_enter_stub / pan_refresh_stub -> pan_led: Roland's method, then in the pan menu only LED 21 = 0, LED 22 = 2.
- Mono / Level (for builds B / C): the mono copy (0x0C09066C) writes only the L block; the voice start passes the
  channel count (PAD_INFO +22) as r5 to 0x0C0963AC, which hands 1 or 2 block pointers to 0x0C08EE9C, which picks the
  mono or stereo on-chip routing tables by it. Level (param 41) is only stored (0x0C08B16E) and isn't applied by any
  CPU stage (Time Modify Copy 0x0C08D930 is a plain copy); no per-voice gain found in the WSP writes (0x0C0896A8 is
  one global block). So: pan = gain in vari_fill; a panned mono pad is started as a 2-channel voice (r5 = 2 at the
  three voice start literals 0x0C0942A4 / 0x0C0945C0 / 0x0C09468C, five call sites) with the R block made from L.
- Pan menu: mode 10 shares chromatic mode's state (chr_st.want 1 = chromatic / 2 = pan, chr_st.menu 1 / 2, mpad);
  chr_page_event flags SHIFT + 39 for the page Roland opens; chr_menu (the display hook) opens / draws it, and a mode
  10 left over with the menu closed falls back to mode 1; ev_stub -> pan_event (SHIFT + 39, the pan menu) ->
  vari_ev. Knob 0..127 -> pan: 62 positions each side of the 62..65 detent, (n * 50 + 61) / 62 as
  ((n * 50 + 61) * 1057) >> 16 (exact for n = 1..62).
- Saving: pan_tab {"PAN1", s8 v[120], dirty} like mute_st's start; one table-driven load / save for MUTEGRP.BIN and
  PAN.BIN (magic, 120 values, 120 fingerprints = 244 B; a value outside its range or a pad whose fingerprint
  differs: 0); one check loop in the tick against varispeed's fingerprints; vari_xop moves speed, group and pan.
- Reorganised for space, same behaviour (all existing host tests unchanged): one card file helper (file_io) for
  CHROMA.BIN / MUTEGRP.BIN / PAN.BIN, one copy / exchange function (vari_xop; mute_xop kept as its alias), one text
  helper (show_num: M 1 .. M10, C 1 .. C16, o-2 .. o 2, L50 .. R50), one save timer (due(): the timer restarts
  before the write, so a change made during it is saved next time), the mute and pan menus' event wrapper and
  handler merged. Slack 40 -> 252 B.
- Space: the Line, Battery, MicInt, MicExt and Device test page runs merged with the chromatic areas in them
  (chrv / chrf / chru / chri / chrm cover each page's methods); new helper block pand = 0x0C0CF34C..0x0C0CF49C, two
  helpers of CPageTestDevice method 5 (dev), called from it at 12 listed sites (an earlier scan of mine wrongly
  called the second one unreferenced; the build check caught it); helper blocks may end on rts/n. Placement keeps
  every section where it was unless it grew. Slack left: 252 B.
- Host test test_pan (53 checks): opening from the play page and TIME/BPM page modes 1..9, not in FWD mode, not
  without a current pad; all 128 CTRL 3 positions (ends, detent, symmetric, every value, texts); no jump on open;
  LEDs in every mode; every way of closing incl. chromatic keys and switching to / from the chromatic menu;
  PAN.BIN missing / short / bad magic / out of range / reload / sample changed / delete / re-record / copy /
  exchange incl. identical samples / failed copy.

## Pan, test build B (SHA-256 aaf6e79f..., MD5 cbc4f791...; works on hardware)
- Build A report: menu, LEDs, saving and the reorganised features work; the sound stays centred (no audio in A).
- Sound, stereo pads: fill_fwd / fill_rev -> pan_fill (in place of vari_fill): vari_fill unchanged (the main area is
  byte for byte v2.12's), then the pad's pan on the *frames it made: pan 0, a pad number >= 120 or PAD_INFO +22 != 2
  (mono) -> untouched; else the far channel (R for L pans, L for R) x (50 - |pan|) * 655 >> 15 (muls.w), the near one
  untouched. One extra call level on the fill path; pan_fill is a leaf apart from vari_fill.
- Space: the dead Ver / Mute methods next to our areas are merged into them as runs of a page's methods, with the
  existing checks (their references, from chra / chrd / chrz, become internal): chrl = Ver m0..m1, chra = Ver
  m4..m5, chrd = Mute m0..m5 (old chrd + chrn + chrz; chrz's POOL_SPANS entry dropped). Ver m2 / m3 untouched. The
  standard start check also accepts an area whose first method only returns (rts/n, Ver m4). Slack 560 B.
- Host test test_pan, sound part: centre bit-exact against vari_fill (normal speed and varispeed), L50 / R50,
  L25 / R 1 exact gains, no overflow, mono untouched, end of sample (only the frames made), pad out of range.
- To check on hardware: stereo pads at L50 / L25 / C / R25 / R50; with varispeed, Time Modify, reverse, loop; long
  streamed samples; a chromatic bank with a panned source; pattern playback; resampling; many voices + effects.

## Pan, test builds C1 / C2 (C1 SHA-256 a54e86e8..., MD5 9a90727b...; C2 SHA-256 3f1b726f..., MD5 a520ad09...;
## C1 works on hardware, kept)
- Build B report: stereo pan works as designed in every case of its checklist.
- Mono pads: Roland's voice start 0x0C0963AC (player r4, channels r5, pad r6, feeder r7, one stack argument; it stores
  r5 at player +4 and hands 1 or 2 block pointers to 0x0C08EE9C, which picks the mono or stereo routing by it) is
  called through three literals (0x0C0942A4 <- 0x0C094046 / 0x0C0941D2, 0x0C0945C0 <- 0x0C09430C / 0x0C0944E0,
  0x0C09468C <- 0x0C094632), all -> vstart_stub: saves pr / mach / macl / r4 / r6 / r7, r5 = pan_channels(r5, r6)
  (2 for a mono pad with pan != 0), restores, jmp to Roland's start (stack argument untouched). build.py checks the
  three literals are the only references to 0x0C0963AC, nothing branches to it, each is loaded only at its sites.
- pan_fill, mono pad: only if the voice was started as 2 channels (voice object 0x0CCAE0C8 + 24 * vi, +8 player,
  player +4 == 2): R made from L (Roland's mono copy writes only L): near side x MONO_TRIM, far side x MONO_TRIM x
  (50 - |pan|) * 655 >> 15; at pan 0 both = the mono signal. A 1-channel voice is untouched (a mono pad at C plays
  as stock; one panned while it plays changes from its next start).
- C1: MONO_TRIM = unity; C2: 23170 (-3 dB). The WSP's level for a mono voice vs a stereo voice's channels isn't
  known from the code: the owner compares C -> L 1 on a mono pad in both and the level-matched one stays.
- Space: pan_channels in chrl; chr_menu_ev / chr_gate moved into chrd (Mute run). Slack 388 B.
- Host test test_pan, mono part (run with both trims): pan_channels; 1-channel voice untouched; L50 / R50 (with
  varispeed) / L25 / R 1 / started panned now at C; end of sample.
- To check on hardware (both): mono C -> L 1 level (choose C1 / C2); mono L50 / L25 / C / R25 / R50; with varispeed,
  Time Modify, reverse, loop; long streamed mono samples; chromatic keys of a panned mono source; pattern playback;
  resampling; many panned mono voices + effects (polyphony, dropouts).
- Build C report: C1 (mono near side at unity) works well, no complaints; kept as the default (MONO_TRIM 32768).

## Release v2.20 (mute groups, pan; SHA-256 8cb970c8697bad3cd1c3292dac20393c515025184ff62e6017631360fb1c6964)
- Test build pan C1 (SHA-256 a54e86e8..., tested on hardware; includes the mute groups) plus the version screen:
  ones digit `add #43` -> `add #41` at 0x0C0F1142, tens digit `add #49` -> `add #50` at 0x0C0F115A ("2.20"); the
  unpacked image differs from C1 only at 0x0C0F1143 and 0x0C0F115B. Built with GCC 13.3.0 / binutils 2.42 built
  from source on macOS. Patch data regenerated (RELEASE = '2.20': 345 runs, 9951 bytes).
- Checks: host tests; patch.py output identical to the build; the web patcher's code run in JavaScriptCore: official
  file accepted, result byte-identical with the release hash, patched file recognised, modified input refused.

## Chop mode, test builds A / B (released in v2.30 as build B, tested on hardware)
A: SHA-256 07e42cea42d28330..., MD5 175aea33...; B: SHA-256 4f45f57b1e2209a0..., MD5 b63784fa... (GCC 13.3.0 /
binutils 2.42; the same toolchain rebuilds v2.20 byte for byte). **B 553e60af... (slices take the source's GATE)
worked on hardware** (owner: "this works"). Then a review of the whole branch before merging; fixed (below,
"Review fixes"). **B c0c5b3c5... (CTRL 3 limit, C--) worked on
hardware** (owner: "that all works"). Since then (owner's change): slices take the source's GATE (they were all GATE
on), LOOP still always off; chop_plan no longer writes byte 19; a re-chop applies the same. A unchanged (A
05ecc7db... is the same file). **B 7b062c54... (same-count re-chop) worked on
hardware** (owner: "for the most part everything is working"; a 1-bar sample chopped into 2..10, not 11 / 12: the
shortest slice, as designed; the knob now stops there, below). **B e8072b09... (pan glide) worked on hardware**
(owner: panning fine). **B f4742fde... worked on hardware** (owner: X.ON, the chop menu, slice copy, bank-select text
and the chromatic CTRL 2 OFF all fine; popping when turning pan while a mono pad plays, fixed below). Before them,
never on hardware: A 3ff4401d... (with B e8072b09); A 54c1e76f... /
B 7d2d969c... (chromatic OFF still on CTRL 1); A f004eb52... /
B bcc4b413... (copy, without C.ON / X.ON on bank select); A b22364fb... /
B 19d8b676... (X.ON and the menu, without copy). **B 0cf4fe28... (each slice opens the source's file
itself) worked on hardware: a pad chopped into 12, every slice playing** (the first chop mode build to; A f68c6203...
was its pair). Superseded: B c19ac7c0... (duplicated handles; on
hardware exactly as before: only the first slice played, below), the 3-bank files A 0f47f8af... / B 150dd2a1...
(B on hardware: chopping pad 1 into 12 left only pad 1 playing its slice, below), the one-bank files with only the slices
playing (A d8384c63..., B 990bdebd...), the first REC files (A d8333515...,
B fd14cc88...: pads above the slices still played), the MARK-confirm files A 7a205b9e... /
B d68e252e... (B tried once on hardware: MARK, meant to confirm a chop, set a start / end point instead; MARK had
stopped blinking before it was pressed, so the menu had already closed, cause not found), and earlier ones of the
same day (A 7ec0997e..., B a0f41eb7... / 856c3af6...: that B could overwrite the speed / mute group / pan files at
power-on, below).
- Confirming with REC (owner's change after that test): CTRL 2 / CTRL 3 changes are confirmed with REC (button 32,
  LED 64 from Roland's button -> LED table; the play page's handler opens sampling, page 4, with it). REC blinks
  while chop_pend() says confirming would change something; REC then confirms and closes the menu, press and release
  taken. REC with nothing to confirm closes the menu and is Roland's (sampling as usual). MARK in the menu only
  closes it. mute_st.eat is now a set of owed releases (EAT_MARK, EAT_REC), so a REC confirm while the opening MARK
  is still held owes both.
- X.ON and the menu on a chopped bank (owner's changes after the first working build). mute_page_refresh calls
  chop_xon() on the refreshes where chromatic mode draws C.ON (chr_st.show: page entered, a key played): X.ON
  (R_MSG) if the bank shown has its slices in place and isn't chromatic. chop_shut, asked for every panel / MIDI pad
  of a chopped bank, sets chr_st.show, so X.ON comes back after each pad as C.ON does after each key. In the menu a
  pad of the menu's chopped bank no longer closes it: a slice becomes mute_st.pad (CTRL 1 = its group); a dialled
  count is kept (turned and m_mode), otherwise chop_open() starts the menu over for that slice, which also drops an
  OFF dialled, or left from a pad above the slices; a pad above the slices changes nothing. Unverified on hardware:
  how the display draws `X`. (X.ON is drawn by chr_page_refresh itself, next to C.ON: no function of its own.)
  C.ON / X.ON on bank select (owner's request): chr_page_event sets chr_st.show on a press of a bank button (ids
  25..30, from Roland's button -> LED table; not confirmed on hardware), so the next refresh, after Roland has
  switched the bank, draws the new bank's text. Both builds (A shows C.ON only). chop_count moved chrf -> muteb.
- Chromatic menu knobs (owner's change, both builds): OFF moved from CTRL 1 to CTRL 2, as chop mode's. CTRL 1 picks
  the channel among the free ones over the whole knob ((v * free) >> 7) and never turns the bank on or off; with
  the bank off it only sets the channel it will use. CTRL 2: OFF below 43 (chr_off at once, its note released), MON
  above: a bank that is off turns on with the menu's pad as its source, on CTRL 1's channel, or the first free one
  if chr_used says it has been taken. Still immediate (chop mode's CTRL 2 waits for REC). The display: CTRL 1
  always its channel, CTRL 2 OFF / MON. SHIFT + TIME/BPM + CANCEL turns the bank off through CTRL 2's OFF. Space:
  chr_knob grew 56 B; three more dead helpers, 0x0C0BDAA8..0x0C0BDAF7 (`chopy`, 80 B), called only through literals
  in chrx (0x0C0CD6E0, loaded at 0x0C0CD626) and chry (0x0C0CDFF4 / 0x0C0CDFF8 / 0x0C0CE044, loaded at
  0x0C0CDF64 / 0x0C0CDF38 / 0x0C0CDE40 in midi). build.py's helper-block check takes span None for such a block:
  the callers' literals, and every load of them, must lie inside other reclaimed areas. mute_due -> chopy,
  chr_bankof chrw -> chrx.
- Pan glide (owner's report on B f4742fde: popping, like the vinyl sim's crackle, while turning pan as a sample
  plays, mostly mono). Cause: pan_fill read the pan once per fill (Roland's 4096-frame block, ~93 ms) and applied it
  flat, so a moving pan stepped a channel's level at every block boundary. Now each voice keeps its two levels
  (pan_gl[vi]: Q15 << 12, and its feeder's cursor + 1 after its last fill) and each fill glides them frame by frame
  from there to where the pan is now, a step of 1/4096 of the way per frame: there exactly at the end of a whole
  block, part way in a block cut short by the sample's end. A fill whose cursor isn't where the voice's last one
  ended is a new note (or a loop's restart: vari_fill's test): its levels start on its pad's pan. Stereo at C,
  settled: untouched as before (bit for bit). pan_gl lives in the RAM taken from Roland's heap, after chop mode's
  slots (.panram, not cleared: a garbage cursor only makes the first fill start on its pan), so the heap reservation
  is now in both builds. Per frame the loop does two multiplies (one before), for panned voices only. Space:
  pan_fill 316 B (from 244) still in chra; mute_page_refresh and chop_cpath into two more dead helpers,
  0x0C0BDC4C..0x0C0BDC9F (`chopz`, 84 B, called only through literals in chrx (0x0C0CD6D8, loaded at 0x0C0CD672)
  and chry (0x0C0CDFE8 / 0x0C0CDFEC, loaded at 0x0C0CDF96 / 0x0C0CDF72); the span-None helper-block rule, checks
  unchanged); the X.ON and EqL texts moved to .rodata.chr (chrg). Unverified on hardware: CPU headroom with many
  panned voices.
- Re-chop at the same count (owner's request: a way back from edited slices). chop_st.turned is now a set of bits
  (chop_knob: |= id, 1 = CTRL 2, 2 = CTRL 3). chop_pend on a slice with EqL: something to confirm if CTRL 3 was
  touched (bit 2) or the count differs; CTRL 2 alone, back on EqL at the same count: nothing, as before. REC then goes
  the existing way (chop_apply: the slot off, chopped anew), so every slice is reset: points, level, GATE on, LOOP
  off, speed / group / pan the source's. chop_pend in build A compiles 8 B bigger and goes to vt (section choppendA).
- CTRL 3 stops at what the sample has room for (owner's request, after a 1-bar sample, mono, chopped into 2..10 but
  not 11 / 12: chop_plan refused them, each slice shorter than CHOP_MIN = 2048 4-byte units, 46 ms stereo / 93 ms
  mono). chop_count(v) now returns min(its zone's count, (end - start) >> 13) of the menu's pad's entry in Roland's
  table (the bank's source's in a chopped bank): floor(u / n) >= 2048 exactly when u >> 11 >= n, so what the knob
  shows is what chop_plan accepts; every count keeps its knob position, and the knob stops at the limit. Below 2: the
  display shows C-- and chop_pend never blinks for EqL. Used when the knob turns and when the menu opens. Space: a
  second round of dead helpers, 0x0C0BDAF8..0x0C0BDBC7 (208 B: 0x0C0BDAF8 / 0x0C0BDB38 / 0x0C0BDB78), called only
  by the bsr's at 0x0C0BDC52 / 0x0C0BDC5C / 0x0C0BDC66 in chopz (reclaimed for the pan glide), joined to chopy
  (now 0x0C0BDAA8..0x0C0BDBC7, 288 B). build.py's span-None helper-block rule now takes branch callers too: each
  branch into the block, like each pointer word and its loads, must lie inside another reclaimed area. chopv:
  chop_confirm + chop_count; chopy: mute_due + chop_pend + chop_slot. About 280 B left in B, in gaps of 64 B at most
  (pand 64).
- Copy of a slice (owner's request). Roland's copy worker 0x0C087A64, traced: params 60 (source) / 61 (destination);
  both file names from the pad numbers with 0x0C0953FC(buf, pad), through its own literal 0x0C087D68 (loaded at
  0x0C087A92, 0x0C087A9C, 0x0C087BBA, all in the worker); both entries saved from the pointer table (scratch
  0x0C17657C +256 / +288); both head buffers closed (0x0C08A880: each resets its pad's entry by number); both
  entries = the saved source's, written through the pointer table; the source's file opened by name
  (0x0C0D2940 -> 0x0C0E3874, the driver's open with a mode, which has its own "open already" lookup), the
  destination created, copied, its header fixed for the destination (0x0C087790 / 0x0C0877FC by format); PAD_INFO
  saved; load_pad for both pads. So with a slice's pad as the source the entry copied is the slice's, and only the
  file name is wrong: the literal -> path_stub -> chop_cpath, which names the source's file for the pad in
  chop_st.cfrom. chop_xop: exchange with a slice's or the source's pad and copy onto a slice's pad are refused as
  before; copy of a slice's pad or of the source's pad: the slices placed anew (chop_set: every slice's buffer
  closed and queued) and the source's own buffer closed and queued, since Roland's open by name is refused while
  anything has the file open; guard set (no entry reset by number from Roland's closes, so the tick never sees the
  source's entry empty); vari_xop (the slice's speed / group / pan go to the new pad); then the same closing again
  (Roland has loaded the slice's pad from the file of its own name) and the slices load in the next steps, about
  0.1 s each. Not traced: the copy page around the worker (does it offer a slice as a source? has-sample goes
  through the pointer table, so it should), and the worker's error paths with a slice as the source.
- Only the slices play (owner's change, as in a chromatic bank): chr_request (the note handler's play request) asks
  chop_shut(pad) for kinds 6 (panel) and 3 (MIDI on the SP's own channel) when the pad isn't a chromatic key; a pad
  of the chopped bank above its slices, chop live, is dropped (return 0, as Roland's request does for a pad with no
  sample, so it doesn't become the current pad either). Pattern playback (kind 2) isn't asked, as for chromatic
  banks. B only. One chopped sample per bank: chop_pend refuses EqL on the chopped bank's other pads (off first).
- Up to 3 chopped banks at once (owner's change). RAM, traced: Roland's .bss is 0x0C139000 + 0xCFAC54 (startup
  table at 0x0C0F4940) = ..0x0CE33C54 (the highest variable its code loads: 0x0CE33C50); the kernel's memory pool
  starts at 0x0CFA0000 (kernel start 0x0C0E62BC, stored at 0x0CDB061C) and runs up to the stack. In between is
  Roland's heap: its bounds {0x0CE33C54, 0x0CFA0000} at 0x0C138F50, read only by the allocator 0x0C0EFF70 (about 48
  callers) when it first sets up its one free block; it cuts every block from the top of a free block, so the heap
  fills from 0x0CFA0000 down, and its free count 0x0C13DE34 is read only by malloc / free (nothing sizes itself to
  what is left). Build B raises the start word to 0x0CE34C54: the 4 KB below it (link.ld region chopram, NOLOAD)
  hold the slots, chop_tab = {magic, 3 x struct chop} (1396 B). That RAM isn't in the image and Roland never clears
  it: nothing reads chop_tab before the first tick past the UI guard clears it (chop_st.init); chop_st (in the image:
  0 at power-on) holds ready (bit per slot), the 120-bit load queue todo[4] and early. A 4th bank: REC doesn't blink.
  The others are untouched by a bank's chop / re-slice / off; a bank's source changed while away writes off only that
  slot. Code space: chop_tab out of vt freed its data; chop_place / chop_remove became one chop_set(s, on); chop_at
  is built on chop_find; chop_live (B) goes to the helper after reval_stub, chop_knob chrd, chop_slot pand, chop_pend
  chopv, chop_erase led, chop_shut chra. Unverified on hardware: that Roland never needs the last 4 KB of its 1.42 MB
  heap.
- Hardware, 3-bank B: pad 1 chopped into 12; REC blinked and confirmed, CHOP.BIN written, pad 1 played the first
  slice, pads 2..12 silent, also after waiting. Cause, traced: the slices' buffers all opened the source's file by path
  (Roland's load_pad of the source pad), and Roland's FAT driver refuses a file that is open already: open
  0x0C0D2FB0 -> 0x0C0E47BC -> 0x0C0D6B74 looks the file's first cluster up in the open-file table (0x0C0DB59C) and
  returns -5 if found (also 0x0C0DBA24 + a mode test). Stock never opens a file twice: each pad has its own, and a
  buffer's second handle is a duplicate (0x0C0D3028 -> 0x0C0E481C -> 0x0C0D6DB0, a new table slot on the same file).
  First fix (B c19ac7c0...), wrong: only a bank's first slice opened the file, the others took two handles
  "duplicated" from a loaded buffer. On hardware nothing changed. 0x0C0D6DB0 is not a general duplicate: it takes
  only a file's first handle (flags 0x18000; anything else -> -18) and gives one of 8 cursors per open (a 32-byte
  table, 0x0C0DBA64 / 0x0C0DBAA4; a 9th -> -11), returned as cursor | (handle & 0xFFFF). The fix made a slice's
  second handle from its first cursor (-18, the slice closed again), and 12 slices would need 23 cursors anyway. The
  host model had let any duplicate succeed.
  Second fix: every slice opens the source's file itself. The open's lookup 0x0C0DB59C (256 slots of 16 B at
  volume +72, compared by first cluster; 0 = found, -1 = not) is called through the open's own literal 0x0C0D6D68,
  loaded only at 0x0C0D6CC4 -> isopen_stub -> chop_isopen: Roland's lookup, but -1 while chop_st.guard is set (a
  slice, or the source pad's own buffer above its slices, is loading). The lookup's three other callers (their own
  literals 0x0C0D64BC, 0x0C0D9AB4, 0x0C0D9F08) and every open outside the guard get Roland's answer. Traced for it: a
  read open takes its own table slot (0x0C0DB4CC) and builds its own cluster map (0x0C0DB754, 512-byte blocks from
  the heap); the name record at volume +64 is counted per open (0x0C0DB1D8 / 0x0C0DB2F0); the list at volume +60
  (0x0C0DBA24, flags 0x36000000) is only filled by the write / create opens. So two opens of one file are
  independent and close on their own; the slices replace the hidden pads' opens one for one. The guard is seen by
  any task that opens a file meanwhile, but only changes the answer for a file that is open already, which stock
  never opens again. The host model's file system refuses a second open unless chop_isopen says otherwise (and
  Roland's card load drops every handle first, as a remount does).
- Space for that: two more dead helpers, 0x0C0C01CC..0x0C0C02A8 (`chopw`, 220 B), called only from CPageTestDevice
  methods 0..5 through literals 0x0C0CF614 / 0x0C0CF61C in method 5's head (its vtable slot already points at a
  `return 0`). build.py's helper-block check takes, as a 4th item, the only words that may point into a block, each
  inside the callers' dead span and loaded only from it. chop_valid (B) / chop_live (A) live there.
- Owner's design: non-destructive chop, in the SHIFT + MARK menu's reserved knobs. CTRL 2: OFF / equal slices / auto
  (transients, later); CTRL 3: 2..12 slices; between the sample's start and end points; slices on pads 1..n of the
  bank; the bank's other samples hidden, not lost; each slice a normal pad (polyphony, varispeed, patterns, MIDI,
  START/END editing, edits kept until a re-slice is confirmed); saved on the card; off = the bank as it was;
  SHIFT + MARK + CANCEL turns it off. Equal slices first.
- The earlier feasibility note (CHOP_FEASIBILITY.md, on v2.10) planned shadow entries written into Roland's PAD_INFO
  table, a stash, and a hook on the PAD_INFO write. Dropped for what follows: Roland's table and its save are never
  touched.
- Roland, traced for this:
  - Pad pointer table 0x0C17B14C[120] -> each pad's PAD_INFO entry (in the table 0x0C179344). All 46 per-pad accesses
    in the code go through it (getters 0x0C08AC04, has-sample 0x0C0903D4 = pointer != 0 and entry +4 > 512, start
    point setter 0x0C08AF14, fill_head, path_full, play 0x0C084974, ...). The table itself is referenced directly only
    by its own module: entry reset 0x0C089BFC(index) (defaults: 512 x4, level 127, gate 1, WAV, 2 ch), the table
    check 0x0C089C44, save 0x0C089DE4, load 0x0C08A368 / 0x0C08A4EC, auto-save 0x0C08A700.
  - Table check 0x0C089C44 (bsr from the save at 0x0C089E1A and from the load at 0x0C08A4E0): per entry
    0x0C089B5C(entry) (+0 == 512, +4 / +8 / +12 >= 512, level < 128, flags <= 1, form <= 1, ch <= 2, sync <= 2; rounds
    +4 and +12 down to 4); a valid entry gets pointer[i] = &table[i], an invalid one is reset and its pointer left as
    it was (0 after boot: has-sample tests for it).
  - Head buffer 0x0C18B32C + pad * 90684: +90152 / +90156 two file handles (< 0: not loaded; loaded() 0x0C08A848),
    +90168 the pad whose entry it is filled from, +90169 the path. load_pad 0x0C08AAEC(buf, pad): path from the pad
    number (and form from pointer[pad]), buf.pad = pad (0x0C08A85C), open (0x0C0D2FB0 -> +90156, 0x0C0D3028 -> +90152;
    it does not close what the buffer had open), header byte == pad number, then fill_head. fill_head 0x0C08A8CC(buf):
    start / end from pointer[buf.pad]; region < 2048 (mono) / 4096 (stereo) bytes or a read error -> close; else 64 KB
    from the start point (through a shared 64 KB scratch at 0x0C17B32C) and 24 KB before the end. close 0x0C08A880(buf):
    closes both handles, then **resets the PAD_INFO entry of buf.pad by index** (literal 0x0C08AAE0, loaded at
    0x0C08A89A / 0x0C08A8B6). So for Roland an unloadable pad is an empty pad.
  - Play request 0x0C093D28 drops a pad whose buffer isn't loaded (and so does the restart 0x0C093E00).
  - The sample task (0x0C0951B0) is also the "file task": its note loop 0x0C08F708 takes 16-byte events; 0xA4 = a
    command, byte 3 through the switch 0x0C08F5B0 (56 entries; 0 / 1 / 3 / 5 jobs, 2 record, 4 and 7 delete, 11
    exchange, 12 copy, 13 MARK, 18 = load the card: PAD_INFO, then all 120 load_pad, an entry reset by index for
    each that fails, 49 PAD_INFO save, 54 / 55 FWD / BWD; most others empty). Every handler is called through its own
    literal with the event in r4. MARK = command 13: literal 0x0C08F78C -> 0x0C088D78, which reads the word at event
    +6 (1 pressed, 0 released); posted by the play page with 0x0C0960C4(-, arg) -> 0x0C08F244(13, 6, 0, arg).
    All head buffer work (loads, fills after a point edit, the shared scratch) happens in this task.
  - Delete: commands 4 (0x0C089018) and 7 (0x0C088C04) call erase 0x0C0954A0(pad) through literals 0x0C08917C /
    0x0C088C58 (its only references): close the buffer, delete both files named after the pad, reset the entry.
    Sampling (0x0C0CC700) and resampling (0x0C0CAA48) accept a destination only if has-sample says empty.
  - Factory test pages: 14 static objects 0x0CDAFC9C..0x0CDAFDB3, built by static constructors (init table
    0x0C1312DC..; each calls the base constructor 0x0C0BE7E4, which only stores the base vtable, then stores its own
    vtable), registered in page slots 44..57 (0x0C0BEF1C fills 0x0CDAF84C; the slot table is read only by the page
    switch 0x0C0BE800). A page's vtable is read when it is left / asked / entered by the switch, i.e. only for a page
    that is shown; test pages are shown only from test mode (gated off since v2.00). Their read-only data is one
    block per page, in link order, 0x0C12F6B0..0x0C1303BB: vtable (9 x 8 B), type information of the class and its
    bases, texts. Every word of the image pointing into the block is inside it, a constructor's vtable literal, or a
    literal of test page code in areas already reclaimed.
- Design (chop.c). The slices' pads get pointer-table entries to PAD_INFO entries of our own (the source's entry with
  the slice's points, GATE on, LOOP off), and their head buffers are loaded from the source's file with those points:
  Roland's load of the *source* pad into the slice's buffer (file, header check), then buf.pad = the slice's pad and
  fill_head again. No hook in the load path. Pads above the last slice stay their own. Up to 3 banks (below).
  - Sample task only: the 100 ms tick posts Roland's MARK command with argument 0x4348; cmd_stub -> chop_cmd does one
    step per command (apply the request: stop + unload the pads, switch the pointers; then one head buffer per step,
    so playing voices are served in between: ~0.1 s per slice). Unloaded pads don't play (Roland's check).
  - Keeping Roland off the hidden pads: reset literal of the buffer close -> reset_stub -> chop_reset (no reset for a
    slice's pad, nor while we load a slice); erase literals -> erase_stub (not for a slice's pad or the source's);
    copy / exchange stubs -> chop_xop (refused with a slice's pad; exchange also with the source's); the save's bsr
    to its table check -> reval_stub (in the dead filename helper; the check, then the slices' pointers again).
    Sampling can't pick a slice (never looks empty).
  - Speed / mute group / pan are tables by pad: the slices' pads hold the slices' values (the source's when chopped),
    the pads' own wait in CHOP.BIN (real) and return when chop mode goes off. pad_fp reads Roland's table, so the
    other files' fingerprints keep describing the pads' own samples. pan_fill reads the channel count through the
    pointer table (PAD_E).
  - CHOP.BIN: the table (magic + 3 slots of 464 B: on, bank, source, its fingerprint, slices, real / cur values, the
    12 entries; 1396 B) + a rotating XOR checksum. Read after PAD_INFO (re)loads (Roland then has every pad on its own
    entry); per slot, source fingerprint still right -> the sample task installs it; not -> the pads' own values are
    put back. Written ~1 s after the table
    last changed (found by checksum each tick, so edits made with Roland's START/END/LEVEL count), before the other
    files when a bank was just chopped, after them when turned off.
  - Menu (mute_page_event / mute_show moved into chop.c): CTRL 2 OFF below 43, EqL above (right third kept for
    auto); CTRL 3 C 2 .. C12 in 11 zones; the display shows the knob last turned. Nothing happens until REC (blinking
    only while there is something to confirm: CTRL 2 / CTRL 3 turned, and on a slice OFF = off, another count =
    re-slice its source; on another pad EqL = chop that pad); MARK closes without confirming. SHIFT + MARK + CANCEL (CANCEL while both are still held from opening) = the bank's chop
    mode off.
- Power-on order and recovery, traced. The task that starts everything else (entry 0x0C0F1558) first runs
  0x0C0F127C: up to 30 x 100 ms (0x0C0ED4AC) for the card (0x0C0EF484), then the **update check 0x0C0F0F78**
  (`/sp404sx_up.bin`, flashing included), then 0x0C0F1234, and only then releases the other tasks with event flag
  0x8000 (0x0C0EE768 for tasks 10, 1, 7, 6). Nine places wait for that flag before doing anything, among them the
  sample task (0x0C0951D2) and the UI start (0x0C0D182A, followed by the test gate and the first page). The one
  task of ours that doesn't wait is the tick task 0x0C0EF43C (card service, then the 100 ms tick once the card is
  ready). The update code shows its texts itself (0x0C0F0658), no page. So: a build whose new code runs only in
  the UI and sample tasks, or behind a "first page shown" test in the tick, can always be replaced from a card with
  an update file, whatever that code does; what a card can't fix is a fault before the update check (reset code,
  static constructors, task start-up, the tick's ungated part).
  - chop_tick therefore starts with `if (!CURPAGE) return mute_tick(...)` (before it only a compare and one byte
    store). Everything else of chop mode is in the UI task (menu) or the sample task (command, reset / erase /
    copy hooks, the save's table check).
  - Before the update check, Roland's code holds an address inside the vtable block only in the 14 constructors'
    literals; all 14 have the same shape (base constructor 0x0C0BE7E4, which stores the base vtable; then
    `mov.l vtable,r3; mov.l r3,@r8`, two of them one more store): they store the address and read nothing.
- A power-on fault of the first B file, found while tracing the above: the first tick runs before Roland loads
  PAD_INFO (vari_need_load starts at 1), the other tables load against an empty table (all 0, never written), and
  CHOP.BIN, read then, looked like a bank whose source is gone: the pads' own values were put back and the tables
  marked unsaved; had Roland's load come more than a second later, the speed / group / pan files would have been
  written from those emptied tables. Now load_stub stores 2 and CHOP.BIN is read only then (chop_st.need); the
  start-up tick doesn't touch it. A bank written off at a real load is written off on the card too.
- Space: the vtable block is a new area `vt` (3340 B: 3196 B code + 76 B data in B, since the slots moved to the
  heap RAM); CPageTestVer methods 2..3 =
  `chopv` (280 B; its pool is used by chrl and chrw, which chra calls too: POOL_SPANS + branches allowed from other
  test page areas). pad_fp moved from the filename helper to vt (the helper holds reval_stub, in bsr range of the
  save). For REC: chop_pend in chopv, chop_live moved chopv -> chrd, chop_count pand -> led. For only the slices
  playing: chop_shut in led, chop_count led -> chrf, chop_sum led -> chrx. For several banks and the shared file: see above.
  For copy: CPageTestMidi methods 0..1 (0x0C0CDD88..0x0C0CDDDB, `chopm`, 84 B, the usual test page method area: slots
  0x0C12FD14 / 0x0C12FD1C, checks unchanged) hold chop_at; mute_page_refresh and chop_cpath in chra, chop_erase
  chri, chop_isopen led. About 250 B left in B, in gaps of 24 B at most (vt 12, chopw 24, muteb 24, chrx 20,
  muted 20, mutea 16, chrm 16, chopv 12, chrf 12, led 8, pand 8, helper 4, chopm 4, ...): the next addition needs
  more reclaimed space. build.py checks the block's ends, every pointer into it (stock and patched), each new
  literal's value and load sites, and that nothing lands on the bsr's delay slot.
- Stages (CHOP_STAGE=A python3 src/tools/build.py ...; default B). A = the menu only: the vtable block in use (the
  play page's event hook and the menu's display run from it on every event), pan_fill's channel lookup through the
  pointer table, nothing else: no hook, no pad touched, nothing saved. B = everything above. Unpacked images: A
  differs from v2.20 only in vt, pand, chopv, led, chra, chrd, chrf, chrx, mutea and two literals (chri, chrw)
  (chrd, chrf, chrx and mutea since REC, from the link map); B also in chri (chr_request); B from A in those, the four
  Roland literals, the bsr, the helper, the tick stub's literal, pad_fp's callers' literals, the heap's start
  word 0x0C138F50 and the FAT open's lookup literal 0x0C0D6D68.
- Host test test_chop (198 checks) against a model of the Roland parts (table + pointers, head buffers with handles
  and the reset-on-close, MARK command, save, card): menu zones and texts; request / post / one step per tick;
  slices' entries, points (also 20000 random regions x 2..12), buffers and handles; Roland's table byte-identical
  throughout and never reset; speed / group / pan in and out; edits saved and reloaded; fewer slices; another
  source; another bank; both ways off; refused cases; damaged / short / missing / stale CHOP.BIN; source sample
  changed; PAD_INFO reloaded mid-way; a lost command; card write order; power-on with the UI not up and with
  PAD_INFO not loaded yet, the slots' RAM full of garbage; three banks at once, a fourth refused, Roland's save and a
  power cycle with three, one turned off, its slot reused, one bank's source changed while away; a file system that
  refuses a second open (every slice opens its source through chop_isopen; outside a slice load the refusal
  stands; a source above its slices). It found two bugs (an argument evaluation order in the load path, a stale state between
  Roland's reload and the next tick); the power-on fault above was found by reading the boot code, then added.
- Review fixes (a review of main..chop-mode before merging): (1) COPY onto the source's pad when it is above its
  slices was let through; Roland would have written the file every slice plays. chop_xop now refuses a copy onto a
  slice's pad or the source's (chop_kept(b, 1)). (2) chop_isopen answered "not open" during a slice's COPY too
  (guard), for any file any task opened; now only while a slice loads (guard && !cfrom). (3) A COPY's chop_set wrote
  the slot's cur back, up to 100 ms old (the tick refreshes it): chop_xop reads the slices' speed / group / pan
  into cur first. (4) A source replaced away from the unit by a shorter sample with the same 1-byte fingerprint
  (1 in 256) would be placed with slices past its data: chop_valid also asks chop_fits (the last slice's end
  <= the source's data end) and writes the slot off like a changed fingerprint. Tidy: chop_load_pad uses chop_kept;
  PADPTR is defined once (vari.c), PAD_E uses it; build.py checks chop_st / chop_tab / pan_gl ends with their
  sizes from nm -S (the old chop_st + 24 and chop_tab-in-vt checks were stale). Tests: test_chop 198 checks.
- Known limits / to decide: the slices' speed / group / pan sit in VARISPD / MUTEGRP / PAN.BIN under the hidden pads'
  numbers while a bank is chopped (a card moved to v2.20 or stock shows them on those pads until it comes back);
  delete and copy on a slice's pad do nothing (Roland's page still says done / error); a chopped bank can also be
  made chromatic (the keys then play the chromatic source, which can be a slice); a slice shortened below one block
  with START/END goes silent until lengthened and reloaded (re-slice or power cycle). From the review, left as they
  are:
  - Auto-save window: Roland's PAD_INFO auto-save (0x0C08A700) runs in the tick task; its table check points every
    pad back at its own entry and reval_stub puts the slices back right after. A slice's note or head-buffer refill
    in the sample task in that window (microseconds) would use the hidden pad's points with the source's file. A fix
    would make the check skip the slices' pads, or run the save in the sample task.
  - Request race: the tick task writes a turn-off request (r_src / r_mode / go) for a source whose sample changed
    while the UI task writes a REC-confirmed one; at the same instant one is lost. Only with a sample changing under
    a chopped bank (a card swap) at the moment REC is pressed. A fix: a separate request for the tick's turn-off.
  - Write order with the card busy: the 250 ms head start puts CHOP.BIN before the other files after a chop, but
    while R_CARDOK is false every timer waits, and when it comes back mute_tick (called first) writes before CHOP.BIN.
    Matters only with power lost between those writes. A fix: hold the other files while CHOP.BIN is early-dirty.
  - Loading speed: one head buffer per 100 ms tick (12 slices ~1.2 s, 3 banks at power-on ~3.6 s). chop_cmd could
    post the next command itself while pads are left, if the sample task's other work allows.
- If a test build misbehaves after it has started (freezes on a button, a pad, a menu): power off, put the
  official or the v2.20 `sp404sx_up.bin` on a card, power on with it and touch nothing: the updater runs before any
  of the new code.
- To check on hardware, A (first; the unit must boot and behave as v2.20): boot with and without a card; play page
  buttons and knobs; SHIFT + MARK menu: CTRL 1 as before, CTRL 2 `OFF` / `EqL` (is `EqL` readable?), CTRL 3 `C 2` ..
  `C12`, MARK blinks and closes, REC blinks once CTRL 2 is at `EqL` (is it the REC light?), REC then closes
  without opening sampling, REC with nothing blinking opens sampling; SHIFT + MARK + CANCEL closes; mute groups, pan (mono and stereo pads), varispeed,
  chromatic mode as before.
- To check on hardware, B (with a backup of the card): boot; MARK alone still sets points; chop a stereo and a mono
  sample into 2, 8, 12 with REC (MARK in the menu sets no point): every slice's pad plays (the unit's first try:
  only pad 1); a source on pad 8 into 2; 8 then 4 with the source on pad 6; pads above the slices silent from the pads and
  MIDI, patterns still play them; EqL on such a pad: REC doesn't blink; X.ON on the main screen (readable?), C.ON
  if the bank is chromatic too, also right after its bank button (C.ON for a chromatic bank in A and B too);
  chromatic menu (A and B): CTRL 1 only the channel (never OFF), CTRL 2 OFF / MON at once, MON on again on CTRL 1's
  channel, SHIFT + TIME/BPM + CANCEL still off; pan turned quickly while a mono and a stereo pad play: no popping;
  a busy pattern with many panned pads: no dropouts;
  in the menu the bank's pads play and keep it open, CTRL 1 sets the pressed slice's
  group; COPY with a slice as the source to an empty pad of another bank: the new pad plays the slice, with its
  speed / group / pan, also after chop mode is turned off and after a power cycle; the chopped bank silent ~1 s then
  as before; the same from a bank whose hidden pad under that slice is empty, and one where it has a sample; COPY of
  the chopped sample's own pad; copy onto a slice and exchange still refused; each pad plays its slice at once, several at a time, with the source's speed and pan; the
  other pads of the bank silent for a moment only while loading; a pattern with the slices; MIDI; edit a slice's
  start / end / level, GATE, LOOP, REVERSE, power cycle: still there; fewer slices: pads above are their own samples
  again; three banks chopped at once (a fourth: REC doesn't blink), each playing its own slices, power cycle: all
  three back, one off: the others stay; a long session with sampling, resampling, patterns and effects (does anything
  misbehave? Roland's heap is 4 KB smaller); OFF by CTRL 2 and by SHIFT + MARK + CANCEL: the bank exactly as before (samples, points,
  speed, group, pan); PAD_INFO.BIN on a computer unchanged by all of it; delete / copy / exchange on slices refused,
  on other pads as before; sampling and resampling into another bank, and into a free pad of the chopped bank above
  the slices; resampling the slices; a long streamed source at high varispeed; card pulled and re-inserted while
  chopped; other voices playing while a bank is chopped (dropouts?).


## Live resample (3.01)

Traced in the emulator on branch `proto/resample-voices` (tests `proto_resample.rs`), and tried on the SP-404A
with a binary-patched 3.00 (build A: 11 voices at once through Vinyl Sim and a distortion, no dropouts).
- Voices: the record start 0x0C0841A4 (mode byte 0x0C17530E = 2) calls the reservation 0x0C084EE8 (only caller, literal
  0x0C0842BC), which computes the excess over 8 parked voices (0x0C084634, count at 0x0C084EFE), steals it (0x0C0846E0)
  and parks 8 voices in list 10 (0x0C084E1C, count at 0x0C084F16). Shared with line-in sampling. Counts 0: 12 voices.
- The recorder's armed block 0x0CC1CB88 (+4 state: 1 armed, 3 recording; +8 -1 after arming, 1 on the resample page,
  0 for line-in; +16 destination chosen; +20 "start on the first event"). The sample task serves requests stored at
  0x0C131C3C by request(n) 0x0C0929D4: 1 arms (0x0C090028, which also stops the sequencer through 0x0C0B9AA4 at
  0x0C09003A), 2 starts (0x0C08FD98: armed, +8 not -1 and a destination -> state 3, start message, record start),
  3 runs 0x0C08FE5C (not traced). Line-in's final REC calls
  request(2). The resample page's final REC (state 3 at 0x0C0CA9D8) instead calls set_param(7, 1) (0x0C090054), which
  sets +20; then the note handler's first call 0x0C08FDDC starts on the next event, a pad or a pattern note (even on an
  empty pad). Sound alone never starts it. 3.01 calls request(2) there instead (the page's literal 0x0C0CAB40).
- Muting: the note handler 0x0C089330 drops every event while the mode byte is 1 (standby, set by 0x0C084074), unless
  0x0C08FDDC started a recording. Then it asks the page shown (0x0C0BEB60 -> vtable +60) whether the event's kind
  may sound: pattern notes are kind 2, pads kind 6; answer 0 all, 1 only kind 6, 2 none, 3 all but kind 6. The resample
  page (0x0C0CB170) answered 2 in state 1 (choosing) and 0 otherwise; 3.01 answers 3 in states 1 and 2 and drops
  the standby check (bra at 0x0C08934C). Line-in's page (vtable 0x0C12F4F4) stops the pattern itself at its first REC
  and keeps its pads silent in standby.
- Space: every code area of the image is full in 3.00, so all of it is in place (16 halfwords, `LIVE_RESAMPLE`).
