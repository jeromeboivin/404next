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

## Chromatic poly, step 0 (branch chromatic-poly-mode; investigation only, nothing built for hardware)
Owner's brief: CTRL 2 of the chromatic menu gets a third zone, `POL`: every key starts its own voice of the source at
its own pitch. Decisions (owner): a note is its pitch (a panel key and a MIDI note at the same pitch are the same note;
the same note again restarts it, or stops it on a loop source); a key pressed again after CTRL 3 moved is a new note;
MIDI notes ignore HOLD, a MIDI note on a latched key's note releases the latch; a latched key always releases on its
next press (Roland's HOLD is per pad), also after an octave change; a chopped bank refuses `POL`. The current tree
(main d258308) rebuilds the v2.30 file byte for byte (SHA-256 5c11d139...).
- Voice lists, mapped. 12 hardware channels, 32-byte slots at 0x0CCB7B14 + 32 * i; lists (head, count) at 0x0CCB7ABC
  + 8 * n: 0 free, 1 allocating, 3 playing, 7 stopping, 8 waiting for the hardware. Slot: +0 / +4 links, +8 partner,
  +12 pad (halfword, -1 none), +14 channel index, +15 list, +16 kind, +17 state (0 free, 1 / 2 playing, 4 stopping,
  5 allocating), +18 hardware bit (mask 0x0CCB7AA8), +20 velocity, +22 channel within the voice (0 L, 1 R), +23 the
  voice's first channel (= the voice object index), +28 note number (counter 0x0C175310). Voice objects 0x0CCAE0C8 +
  24 * (+23). A stereo pad takes two channels: at most 6 stereo notes. List moves 0x0C0843CC(slot, list), slot
  reset 0x0C0843E8; 0x0C0845AC(7) = 0x0C084500(7) (list 7 -> 8, hardware bits cleared with interrupts masked),
  0x0C0845B8 (list 8 -> 0 once the hardware lets go).
- play_pad 0x0C084974(kind, pad, vel): pad >= 120 or start == end -> 0; playing (bsr 0x0C0842CC: a slot with +12 ==
  pad in state 1 / 2) -> bsr stop 0x0C084400(pad, 0), 0x0C0845AC(7), 0x0C0845B8(); GATE off + LOOP on -> return 1;
  kind 6: 0x0C0F1A3C(0), current pad (param 52) set, 0x0C0D1C64, 0x0C131B98 / 0x0C131B4C (literals); literal
  0x0C08F4F4(0x0CC1CB6C), then bsr 0x0C08464C(pad); bsr 0x0C084634(channels) (channels missing) -> bsr 0x0C0846E0(n)
  (steal) -> 0x0C0845AC(7) / 0x0C0845B8(); bsr allocate 0x0C084874(kind, pad, vel, channels); literals 0x0C09407C,
  voice start 0x0C093FB8(voice, pad, vel); bsr 0x0C08492C; new slots -> list 3 (state 2); 0x0C095348(pad, 1).
  Registers from 0x0C0849E2 on: r8 entry, r9 pad, r10 kind, r13 vel; no stack locals (prologue pr, macl, r13..r8).
- Full house (0x0C0846E0): more channels needed than are playing -> refused (no note). Else from the oldest playing
  slot, never the newest note, the first voice in the lowest velocity band (+20 & 0x60); the whole voice (both
  channels) stopped (0x0C0940EC(voice, -, 1), list 7), repeated until there is room.
- Pad matching: +12 is what "playing" (0x0C0842CC), stop (0x0C084400: every slot of the pad, 0x0C0940EC(voice, pad,
  how) per voice, list 7, reset, "current voice" byte 0x0CCB7AAA cleared if it was that one, then 0x0C095348(pad, 0)),
  release 0x0C084B48 (stop(pad, 1) if GATE on), the play mask 0x0C085074, 0x0C08464C and 0x0C08492C read. One-voice
  stops exist: 0x0C084B9C / 0x0C084C9C(pad, voice, how) match +12 and +23 and free the slot directly (callers: the
  fills, 0x0C08B290, 0x0C08F8D4 / 0x0C094FA4). Stream refill 0x0C0943AC: refill -1 -> 0x0C093DE4(REQOBJ, voice +22)
  -> release of the whole pad. No interrupt code reading +12 found.
- Two voices of one pad: the RAM head is only read; each feeder copies the pad's fields at its start (0x0C091208). The
  card handle (head buffer +90152 -> feeder +60) is shared, and the forward classes seek only at the start
  (0x0C0913A0) and at the loop wrap (0x0C0912C8); buffer 1's load (0x0C091464) and refills read on from the
  handle's position, and Roland runs other voices' queued fills between the start's seek and read (0x0C094E78). So
  two notes of a sample longer than its head would read each other's chunks. Chop mode never meets this: each slice
  is a pad of its own with its own open of the file. Fix for POL sources only: seek to +68 + 24576 x (+12) right before
  each read, through the forward feeders' read literal 0x0C091498 (loaded at 0x0C091314 / 0x0C0913C8 / 0x0C091476,
  r8 = feeder at all three). Reverse classes seek before each read (0x0C091928; whether queued fills can run between
  is still to check). All these reads run in the sample task. The voice start also writes the velocity into the
  pad's head buffer +1 (readers not traced).
- Time Modify: set up per voice at its start (0x0C0927D0(voice +4, pad)).
- Voice start 0x0C0963AC, its five sites: 0x0C094046 in 0x0C093FB8 (fresh start, only from play_pad; return
  address 0x0C094050); 0x0C0941D2 in 0x0C094130 (restart via 0x0C093E00 from 0x0C08AF00, MARK / point edits);
  0x0C09430C in 0x0C0941F4 (loop restart via 0x0C093E48 from the sample task loop 0x0C0951EE); 0x0C0944E0 in
  0x0C09440C and 0x0C094632 in 0x0C0944FC (restarts from file task commands, probably FWD / BWD: the voice is
  0x0C08537C(current pad), the first one found, so with a chord only one note jumps; left as is).
- HOLD: release-all through chr_playmask answering per key (bit n while key n owns a sounding note) releases latched
  keys whose note ended and keeps the others; chr_holdclr not used for POL.
- Space (v2.30 tree): ~260 B free in gaps of 24 B at most (test page areas 216, vtdata 28, os / wsp / helper 16; led, vt
  code and the free area full). deadcode.py: no further unreferenced function; four candidates at
  0x0C0F2FE0..0x0C0F3E5C (~950 B) share constant pools, untraced. Design A needs ~700-800 B: owner agreed to move
  mute_st, pan_tab and chr_st into the heap RAM (not cleared at power-on: set up on the first tick past the UI guard).
- Fill path: stub 20 + pan_fill 40 + vari_fill 140 + pad_ratio 12 + base_bpm 16 + chr_ratio 8 B of stack; a pitch per
  voice is one table read in chr_ratio, no deeper call.
- Design chosen: A (several voices on the source pad). A POL key starts through an entry that repeats play_pad's
  prologue and jumps to 0x0C0849E2 (no stop of the pad's other voices; no parking around play_pad, whose voice start
  can wait on the card); the same note again / a release stops one voice (Roland's per-slot stop steps for that voice
  only); the pad's "stopped" notice 0x0C095348(pad, 0) (owner: only when the bank's last note ends) to be traced
  (0x0C0BDCCC: MIDI out or the pad light?); vstart_stub tags a fresh start (return address 0x0C094050) with the
  pending pitch and key, restarts keep their tag; MARK during a chord keeps the newest note's pitch (owner); the
  seek before each read above; a stream-end release stops only its voice. Design B (the bank's pads as pads of the
  source, chop mode's way) kept as the fallback if the seek fails on hardware.

## Chromatic poly, test build A0 (SHA-256 85f7fc3ca4cdb2c2..., MD5 6271e509...; works on hardware)
Space for the poly code, and nothing else: it must behave exactly as v2.30. Built with GCC 13.3.0 / binutils 2.42
(macOS); 14,100 program bytes changed (v2.30: 14,184); all build checks passed; chop stage A builds too.
- Moved into Roland's heap RAM (link.ld `chopram`, after chop_tab): vari_tab, vari_dirty_ms, vari_vs, vari_snap (444 B,
  out of the free area at 0x0C080400) and pan_tab (128 B, out of muteb). pan_gl was there already. mute_st stays (it is
  in chrg, which only holds data: moving it frees no code space). The whole range ram_lo .. ram_hi
  (0x0CE33C54..0x0CE34494, 2,112 of 4,096 B) is garbage at power-on.
- Power-on: chop_tick (tick_stub's target in both chop stages; build A has a small one of its own) now returns at once
  until the first page is shown: before it only the existing `chop_st.need` note of Roland's PAD_INFO load runs, less
  of our code than v2.30 ran before the update check. Its first tick past that clears the whole range with the loop
  that used to clear chop_tab alone (RAM_CLEAR, 12 B more), sets chop_st.init and the new chr_st.ram (in chr_st's
  padding), then mute_tick runs as before and, since vari_need_load is still 1 (or 2), loads VARISPD / CHROMA /
  MUTEGRP / PAN.BIN in that same tick. Until chr_st.ram, chr_play (every pad start) returns 0, so no voice reads the
  garbage; voices can't exist before it. mute_tick and every other function are unchanged.
- Change from v2.30 to check: the settings files load on the first tick after the first page is shown (<= 100 ms
  later than before; in practice inside Roland's own start-up loading of the pads); a pad or MIDI note in that window
  is dropped. A TIME/BPM, pan or mute menu opened inside it would show garbage until the load.
- Placement: chr_play +28 B stays in chrw (vari_xset moved to the free area for it); chop_tick +24 B in vt.
- Space now: free area 396 B, muteb 152, chrw 36, pand 24, muted 20, chrf / chrm / mutea 16 each, smaller gaps:
  744 B where code can go (348 in the test page areas + 396), plus 8 + 8 B data-only (chrg, chrk) and 4 B in vtdata.
- Host tests: test_boot (new; 19 checks in B, 18 in A): garbage RAM at power-on; with no page shown no file read or
  written, RAM untouched, pads and MIDI refused, no choke; Roland's PAD_INFO load before the UI; first tick with the UI
  up: cleared, all four files loaded, no garbage left, nothing written; saving afterwards; empty card; UI up before the
  card. test_chop's power-on check now expects the other tables' start-up load to wait for the UI too; test_chroma /
  test_mute set chr_st.ram as a running unit has it. All other tests unchanged and passing.
- To check on hardware (A0): power on with the usual card: speeds (incl. PTN), pan (mono and stereo), mute groups,
  chromatic banks and a chopped bank all back as saved; change each, wait 2 s, power cycle: kept; play pads and MIDI
  right after power-on (nothing odd, at most the very first press ignored); resampling, patterns, effects as v2.30;
  power on without a card, insert one: settings load, pads play; card pulled and re-inserted while running; the
  version screen still shows 2.30 (test build). If anything misbehaves: power off, the v2.30 file on a card, power on.
- Hardware report (owner, 2026-11-21): A0 works.

## Chromatic poly, test build A (SHA-256 3ef7c3587be24e2a..., MD5 227eabeb...; works on hardware)
`POL` in the chromatic menu, shown and saved; it plays as `MON` (no hook, no audio change). On A0 (works on hardware).
GCC 13.3.0 / binutils 2.42 (macOS); 14,115 program bytes changed; all build checks passed; rebuilds byte for byte;
chop stage A builds too.
- CTRL 2: OFF below 43 (as before), MON 43..84, POL 85 and up (chr_knob: mode bit 3 from the zone instead of always
  clear); turning the bank on / off unchanged, OFF -> POL turns it on in POL. chr_show: POL / MON / OFF. CHROMA.BIN
  unchanged in layout and magic (chr_check always accepted bit 3; v2.30 plays such a bank as MON). A new source
  (SHIFT + TIME/BPM on another pad) starts at MON, as before. Nothing that plays reads bit 3.
- Switching MON <-> POL stops nothing yet (both play the same): that comes with build B, where POL plays differently.
- Placement: chr_knob +12 B, chr_show +12 B; chr_stop (32 B) moved from chrd to the free area.
- Space now: free area 364 B, muteb 152, chrw 24, pand 24, chrd 20, muted 20, chrf / chrm / mutea 16, smaller gaps:
  720 B where code can go; data only 4 B (chrg) + 8 (chrk) + 4 (vtdata).
- Host tests: test_chroma 150 checks (new: CTRL 2 over all 128 positions both ways with its texts, channel / octave
  untouched, save marking, CTRL 3 keeps POL, OFF -> POL, a POL bank plays every key x octave, release and MIDI as MON,
  bit 3 saved / reloaded with magic and size unchanged, a new source starts at MON). Changed: the two "CTRL 2 above its
  left third is always MON" checks (replaced by the zones), and two checks that used CTRL 2 = 100 for MON now use 64.
- To check on hardware (A): CTRL 2 shows OFF / MON / POL at the right places, POL readable; a POL bank plays exactly as
  MON (pads, MIDI, HOLD, octaves); power cycle keeps POL, and MON after switching back; card to v2.30 and back: v2.30
  plays the bank as MON, POL back on this build; everything else as A0.
- Hardware report (owner, 2026-11-21): build A all looks good.

## Chromatic poly, test build B (SHA-256 49a57d1870c9a7dc..., MD5 6e6978aa...; on hardware: chords flam on long samples)
Polyphony from the panel pads in a `POL` bank. GCC 13.3.0 / binutils 2.42 (macOS); 14,812 program bytes changed; all
build checks passed; rebuilds byte for byte; `CHROMA_STAGE=A` and `CHOP_STAGE=A` build too. MIDI in a POL bank still
plays as MON (build C).
- Notes: a key of a POL bank (panel) starts its own voice of the source through playns_stub: play_pad's prologue, then
  on at 0x0C0849E2, past its stop of the pad's voices (build.py checks the prologue bytes and that spot). The note
  already sounding at the same pitch is stopped first (chr_vstop) and, on a loop source (GATE off, LOOP on), that is
  all, as a pad pressed twice. A full house is Roland's: play_pad's steal (oldest voice of the softest band, never the
  newest). A key's release stops only its note, with GATE on. Pattern playback and other pages: stock play_pad (the
  notes stop, its own pitch); Roland's restarts (MARK) too, at the newest note's pitch (cur in a POL bank).
- Pitch per voice: chr_pv[12] {source pad + 1, pitch, key pad + 1} in the heap RAM (.vbss, cleared at the start).
  chr_play leaves a tag in chr_st (tpad, tpitch, tkey) for every start of a source; vstart_stub now passes the feeder
  and Roland's return address to chr_vstart, which on a fresh start (return 0x0C094050, play_pad's) tags the voice
  from it (the key moves off older voices) or clears the tag; restarts (loops, MARK's point edits, FWD / BWD) keep it.
  chr_vratio(pad, voice, r): POL reads the voice's tag (none: its own pitch), MON chr_st.cur as before (chr_ratio(pad,
  r) is now a macro for chr_vratio(pad, -1, r)).
- One voice stopped (chr_vstop): Roland's stop 0x0C084400's per-slot steps for that voice only (0x0C0940EC for its
  first channel, list 7 0x0C0843CC, slot reset 0x0C0843E8, the current-voice byte), then 0x0C0845AC(7) / 0x0C0845B8; the
  pad's LED 0x0C095348(pad, 0), which also ends MARK's pad, only when nothing of the pad plays (owner's choice). Not by
  parking the other voices' pad bytes: Roland's player stop 0x0C096804 can call fill_head, a card read that waits.
- HOLD: chr_playmask answers per key for a POL bank (bit n: key n started a note that sounds); chr_holdclr isn't used.
- CTRL 2: MON <-> POL, or POL -> OFF (CTRL 2, SHIFT + TIME/BPM + CANCEL), stops the bank's notes (chr_stop).
- Card streaming: rd_stub on the forward feeders' read literal 0x0C091498 (loaded at 0x0C091314 / 0x0C0913C8 /
  0x0C091476, r8 = the feeder): a POL source's feeder first seeks to +68 + 24576 x (+12). Other pads: Roland's read.
  Reverse POL sources are not fixed (their reads go through 0x0C0D2AD8, not traced): two notes of a reverse sample
  longer than its head may glitch (owner's choice, for build C).
- Space (B needed ~1,060 B more than A left, then ~400 after rework): (1) C rework (chr_pplay folded into chr_play, one
  search chr_vfind, the play mask built from it). (2) chr_vfind / chr_vstop / chr_vstart by hand in stubs.S (POL_ASM;
  the C versions stay as the host tests' reference): 396 B against GCC's 440. (3) More dead test page code with the
  existing rules: CPageTestMidi methods 3..4 (midi +40), CPageTestExtract methods 1 (chrs +20) and 3..4 (chrb +16), the
  helper before chopy (0x0C0BDA98, called only through CPageTestMidi method 3's literal 0x0C0CE004), helpers polh
  0x0C0BD794 (bsr from chopy) and polk 0x0C0BF7EC (literal 0x0C0CE7A4 in muteb). (4) Size flags for everything but the
  audio path: -fno-optimize-sibling-calls -fno-move-loop-invariants -fno-tree-ch -fno-code-hoisting -fno-if-conversion
  (~280 B: tail calls copied whole epilogues); vari_fill / run / stream_refill / pan_fill and pad_fp are built without
  them (#pragma GCC optimize), and run's code is identical to before (vari_fill and stream_refill differ only in
  offsets). Most other functions' machine code changes (not their behaviour). (5) Every movable section placed anew.
  Left: 172 B in gaps of 28 B at most. Build C (MIDI) needs more space.
- build.py: branches_into missed a branch to an area's first byte (`lo < t`); now `lo <= t`. That found callers the
  helper-block lists lacked: 0x0C0CF1C8 (mutea) -> muted, 0x0C0CE80C (muteb) -> mutee, 0x0C0CF550 (chrm) -> pand
  (pand's span now 0x0C0CF49C.., as chopw's), all in areas reclaimed already: nothing unsafe had been built. The
  voice-start check (VSTART_FN, +2) never found anything before; it now checks. Two checks meant "past the first
  instruction" and say so now (chop's bsr delay slot, the display trampoline). Chop build A may leave areas empty.
- Host tests: test_poly (new, 42 checks): a model of Roland's slots (lists, play_pad with and without its stop,
  steal, voice start through chr_vstart, LEDs, play mask, HOLD layer). Chords (attack pitch, all 12 keys x 5 octaves x 3
  speeds within 0.1 cent, earlier notes untouched), release, LED only at the last note, same key twice, loop source,
  octave moved then the same key, HOLD (several latched, one released, release-all), full house and stereo steal,
  loop restart keeps pitch, a voice reused by another pad, pattern playback, MARK, POL / MON / OFF / CANCEL, two banks,
  mute groups, MIDI as MON, the seek (and the shared-handle bug it fixes), 20,000 random steps. test_chroma also runs
  as stage A (its POL-plays-as-MON checks); everything else unchanged and passing.
- To check on hardware (B), with a backup of the card. First, as A0 (the size flags changed most of the code): speeds
  (incl. PTN), pan mono / stereo while playing, mute groups, a MON bank exactly as v2.30 (keys, MIDI, HOLD, octave),
  a chopped bank (slices, X.ON, REC confirm, copy), resampling, patterns, power cycle with all settings. Then POL
  (bank set to POL with CTRL 2 fully right): 2-, 3- and 6-note chords from pads; stereo and mono sources; short samples
  and long card-streamed ones (several notes of one long sample at once, at -12, 0, +7, +12, +24: no glitches, each
  note its own pitch to the end); release order with GATE on (each key stops only its note); GATE off; loop source
  (same key stops its note only); same key again restarts only it; source varispeed and PTN; Time Modify on the
  source; panned source (mono and stereo); HOLD with several keys (each latches, pressing one releases only it); the
  source's LED stays lit while any note sounds; 12 notes then a 13th (the oldest goes); other pads and a pattern
  underneath (dropouts?); effects on; a mute group shared with another pad; MARK while a chord sounds (one note
  remains, the newest pitch); stopping notes in a chord of a long sample (no glitch in the others); octave knob while
  notes sound (new notes at the new octave, old ones keep theirs); POL -> MON -> OFF with notes sounding (all stop);
  SHIFT + TIME/BPM + CANCEL; two POL banks; MIDI on a POL bank's channel (plays as MON); reverse source (known: long
  ones may glitch with 2+ notes); power cycle. If anything misbehaves: power off, the v2.30 file on a card, power on.
- Hardware report on B (owner, 2026-11-23): POL chords play, but on a long sample (~6 s mono) the notes come in one after
  another with a slight lag, more on high keys; trimmed short, no lag; three ordinary pads at once don't flam. MON -> OFF
  and SHIFT + TIME/BPM + CANCEL: owner first reported the note going on at its own pitch, then withdrew it ("working okay").
  Cause of the flam: the sample task handles one press at a time and a voice start renders its first 4-5 blocks inside
  play_pad; for a long sample that includes card reads (stock: buffer 0's first load; issue #1's fix: buffer 1 loaded at
  the first fill of every note faster than normal; very fast notes: more refills), a few ms each.

## Chromatic poly, test build B2 (SHA-256 7c2b1cf2b4814d78..., MD5 c3105490...; works on hardware, flam left at octave +2)
B with fewer card reads inside a fast note's start. 14,857 program bytes changed; all build checks passed; rebuilds byte
for byte.
- vari_fill: a faster note loads buffer 1 at its first fill only if its start (5 blocks of 4096 frames at most) can
  get past the RAM head and buffer 0: r > (45,056 - 8) / 20,480 mono (about 2.2x, i.e. keys up to +13 no longer do),
  r > (22,528 - 8) / 20,480 stereo (about 1.1x). Slower ones leave the load to Roland's queue, run right after the
  start, as at normal speed. Channels from the pad's PAD_INFO entry (+22, through the pointer table). Also ordinary
  varispeed pads just above normal start with one card read fewer.
- test_stream: the model sets the pad's channels; new check: a note below its limit makes no card read of its own inside
  the start (162 of the 628 did before). All 628 still play to their end, every frame from the right chunk, no buffer
  reloaded in use (4- and 5-block starts, mono and stereo, every speed up to just under 8x).
- Space: vari_fill +44 B; vari_save (84 B) moved out of the debug dump area, the movable sections packed anew. 128 B left.
- To check on hardware (B2): first, chords of a long mono and a long stereo sample at 0, +7, +12, +19 (flam gone up to
  about +13 mono / +1 stereo, less above); long samples at high varispeed (knob 112..124) and chromatic +7 .. +24, each
  started cold several times: no note may cut out (issue #1); then B's whole checklist (the code moved again).
- Hardware report on B2 (owner, 2026-11-23): chords of the long sample at octave 0 and +1 better than B; everything else
  in the checklist fine; chords at octave +2 (4x .. 7.5x) on long samples still flam, and the owner needs them: a start
  at 4x renders about 80,000 source frames (head + buffer 0: 45,056 mono), so it reads 3..9 more chunks inside play_pad.

## Chromatic poly, test build B3 (SHA-256 73a4e70543e6374f..., MD5 b689877c...; on hardware: deferral dropped)
A POL key's voice start makes only its first 2 blocks; the rest is made right after, so a chord's notes start back to
back even at octave +2 on long samples. 15,073 program bytes changed; all build checks passed; rebuilds byte for byte;
`CHROMA_STAGE=A` and `CHOP_STAGE=A` build too.
- Traced: the voice start 0x0C0963AC makes blocks 1..2 (L/R at player +126 / +8318, +16384 / +24576), registers the
  voice with the hand-off (0x0C08EE9C), queues buffer 1's load / refills, then makes blocks 3..4 (+32768.., +49152..;
  a 5th, +65536.., while sampling: 0x0C0901FC(sampler, 3), +82116 = 4 or 5) only while the sample hasn't ended (+12),
  and leaves +125 (the block the next queued fill makes) at 0; +120 = blocks made and not yet played, +82068 + 4i a
  block's frames, +82048 + 4i the feeder's position after it. The hand-off service 0x0C096914 takes a played block
  off +120 and queues its refill, 0x0C094B3C(player +1): ring 0x0CCAF8F4 (256), event 2048; the sample task's drain
  0x0C094DF4 runs 0x0C096F2C, which makes block +125 (unless +12), +120 += 1, +125 = next mod +82116. With no block
  made in time the service plays silence for its 32 frames and the voice goes on (it ends one only at +82112). The
  sample task's loop (0x0C0951E0) handles per pass: service (4), refills (32), buffer loads (4096), block fills
  (2048), notes (16, all queued notes): a chord's keys all start before any of their queued blocks are made.
- chr_pv gains defer (struct 4 B), chr_st tvoice (+41). chr_vstart (stubs.S) sets defer = 3 for a key's note (POL key
  starts only: chr_play now tags the key only for them; pattern / MARK starts carry none). pan_fill: a voice with
  defer counts its fills; the third (the start's block 3) returns 0 at once (sample ended, nothing made, defer = 0xFF),
  so Roland's start stops after 2 blocks. chr_vfix (stubs.S; C reference in vari.c), after play_pad returns in
  chr_play: if defer is 0xFF, player +12 = 0, +120 = 2, +125 = 2, and +82116 - 2 fills queued with 0x0C094B3C; defer =
  0. A sample really ending within its first 2 blocks keeps its end (defer not used up).
- Space: B3 needed ~100 B more than was left. New reclaim, owner's choice: the dead block 0x0C0BD85C..0x0C0BDA97
  (helpers reached only by the bsr at 0x0C0BDAA0 in chopy) around the 12 words of one of its pools (0x0C0BD988..
  0x0C0BD9B7) that code before it loads. build.py (POOL_HOLE): only that bsr branches in, nothing points in, the loads
  from outside land exactly on those words (computed from the stock image, compared with the list), the gaps polx1
  (0x0C0BD85C.., 300 B) and polx2 (0x0C0BD9B8.., 224 B) avoid them, and after patching they are unchanged. (A first
  list of 15 words was wrong: 3 "loads" were a data table's bytes; the build's check caught it.) 432 B left (268 in vt).
- Host tests: test_poly 54 checks (new: a POL key's start makes 2 blocks and queues 2; the queued fills make blocks 3
  and 4 next, the ring wraps; deferred or not the four blocks are the same sample for sample at 0, +24, +35; 5 blocks
  while sampling; a sample ending in block 2 keeps its end; other pads, pattern playback, MARK: 4 blocks, no key tag).
- To check on hardware (B3): chords of 3..6 notes at octave +2 (+24 .. +35) on a long mono and a long stereo sample:
  no flam; the same with a pattern and other pads playing; listen ~0.2 s into each note for a gap or click (a block made
  too late); then B2's whole checklist (part 1 as v2.30, part 2 POL), the code moved again.
- Hardware report on B3 (owner, 2026-11-23): still a flam on high notes; and from about the middle of octave +1 up, a note
  repeats part of itself partway through. The streaming model with 2-block starts (942 cases) plays every note clean, so
  the repeat is the block ring: the deferred blocks aren't made in time (each needs card reads: at octave +2 a chord of
  long samples needs several times the card throughput the unit is built for, 12 voices at normal speed), and the hand-off
  plays blocks still holding the previous note's audio. B2's early buffer-1 load (from 2.2x mono) adds one more read to
  each start, matching where it begins. Deferring can't make the card faster: dropped (owner's choice).
- After B3 (built as B4, below): the deferral removed (pan_fill, chr_vfix, chr_pv's defer, chr_st's tvoice); kept: the pool
  block reclaim (POOL_HOLE) and that only a POL key's own start tags its key (pattern playback and Roland's restarts carry
  none); chr_pv stays 4 B per voice (a spare byte; stubs.S indexes by 4). Free code space: 656 B.
- Next (owner's plan): build C (MIDI polyphony, reverse streaming), then a RAM cache: in a POL bank, the source's sample
  continued into the bank's other 11 head buffers (~1 MB: ~9 s mono, ~4.5 s stereo at normal speed), the feeders' card
  reads of that range served from RAM (rd_stub), so POL notes need no card reads at all there.

## Chromatic poly, test build B4 (SHA-256 cded8d4daaf913cb..., MD5 ca18d023...; works on hardware)
B2's behaviour, plus: the pool block reclaim (POOL_HOLE; first use on the unit) and the key-tag fix, code placed anew.
14,834 program bytes changed; all build checks passed; rebuilds byte for byte. Host tests: all pass (test_poly 46 checks).
- To check on hardware (B4): B2's checklist, part 1 (everything as v2.30) and part 2 (POL); chords at octave 0 and +1 as
  good as B2; octave +2 on long samples flams as in B2 (expected; the RAM cache comes after C); a pattern playing a POL
  source, then a key of it pressed and released (the pattern's note isn't the key's to stop).
- Hardware report on B4 (owner, 2026-11-23): everything seems good.

## Chromatic poly, test build C (SHA-256 59d67c0a020d7902..., MD5 b493e5bd...; works on hardware, two issues)
MIDI polyphony in POL banks. On B4. 14,996 program bytes changed; all build checks passed; rebuilds byte for byte.
Owner's rules: a note is its pitch; its latest trigger (a pad key or MIDI) owns it; a note-off / release stops only a note
it owns, with GATE on; a note-off for a note already gone does nothing; MIDI ignores HOLD, and a MIDI note on a latched
key's note takes it and the latch goes; each note its own velocity. Reverse long samples wait for the RAM cache.
- chr_note, POL bank: note-on: if the note sounding at that pitch is a key's (chr_pv key 1..120) latched one (HOLDST 3),
  that latch is cleared; chr_st.key[b] = KEY_MIDI (0x80; MON's releases compare pad + 1, so nothing changes there); then
  the play request as before, and chr_play's POL path (now for every kind with a pending pitch) starts its own voice,
  restarts the same pitch, or stops it on a loop source. Note-off: the voice at that pitch (chr_vfind) is stopped
  (chr_vstop, how 1) only if its key is KEY_MIDI and the source's GATE is on. MON banks: unchanged (mkey, R_RELPAD).
- chr_vstart (stubs.S and the C reference): a MIDI note's start doesn't move a key off other voices (several MIDI notes
  share KEY_MIDI); a key's start still does. chr_playmask / chr_release look only at keys 1..120.
- Space: chr_note +140 B; repacked; 512 B left.
- Host tests: test_poly 75 checks (new: MIDI chords with pitch and velocity per note, note-offs in any order, a note-off
  for a note gone or ended, the same note again, loop source, GATE off, latest trigger owning a note both ways, a chord of
  pads and MIDI, a latched key's note taken by MIDI and its latch gone, MIDI not latching, release-all, B6, other
  channels, 12 MIDI notes and a 13th, a MON bank's MIDI as before).
- To check on hardware (C): MIDI chords on a POL bank's channel at several octaves; note-offs in any order (GATE on), and
  GATE off; the same note held twice; a loop source; pads and MIDI on the same pitch (the latest owns it: its release
  stops it, the other's does nothing); HOLD-latched keys with MIDI on top (a MIDI note at a latched key's pitch releases
  that latch); 12 notes then a 13th; a MON bank's MIDI exactly as before; resampling started by a MIDI note at RDY; B4's
  checklist part 1.
- Hardware report on C (owner, 2026-11-23): the checklist all good. Found: (1) in chromatic mode SUB PAD replays the
  source at its own pitch, not the chromatic note last played; (2) in a POL bank with GATE on, with 7 or 8 notes sounding
  their releases take longer and longer to stop the notes.

## Chromatic poly, test build D (SHA-256 93a0470b2b9c631b..., MD5 181c6ca7...; works on hardware)
SUB PAD replays the pitch last played from the pads. On C. 15,148 program bytes changed; all build checks passed.
- Traced: SUB PAD is panel note 45 in Roland's note handler 0x0C089330: press: pad = 0x0C0842C4() (Roland's last pad
  0x0C131B4C, written only by play_pad for panel starts, read only there), kept in 0x0C131BA0, then the play request
  0x0C0892AC (our chr_request); release (velocity 255): the release of that pad (chr_release). A chromatic key starts
  the source, so the last pad is the source, and SUB PAD played the source's own key. MIDI never changes it (stock).
- chr_lastp[10] (heap RAM, cleared): per bank the pitch of its last pad note (chr_keydown). chr_note marks SUB PAD's
  event (chr_st.sub, a padding byte) around Roland's handler. chr_request: SUB PAD on a chromatic source with a last
  pitch plays that pitch, its owner SUB PAD (KEY_SUB 0x81) in POL, the key replayed in MON. chr_release: SUB PAD's
  release stops the SUB PAD-owned note in POL (GATE on). No pad played yet / other banks: stock.
- Space: link.ld: chr_note -> vt, chr_request and chr_page_refresh -> chry, chop_show -> vt; 344 B left.
- Host tests: test_poly 90 checks (new: SUB PAD before any key, after a key and its release, after CTRL 3 moved, after
  MIDI, ownership both ways with a key, in a chord, GATE off, a MON bank, a normal bank's pad).
- To check on hardware (D): POL: a key, then SUB PAD: its pitch; CTRL 3 turned, SUB PAD: still the pitch played; a MIDI
  note, SUB PAD: the last pad pitch; SUB PAD's release stops its note (GATE on) unless a key / MIDI took it over; a MON
  bank the same, one note; a normal bank: stock; C's checklist part 1.
- Hardware report on D (owner, 2026-11-23): everything looks good.

## Chromatic poly, test build E1 (SHA-256 31bf2fde3313ec73..., MD5 6decb2fe...; works on hardware)
The POL cache's takeover, notes still reading the card. On D. 16,067 program bytes changed; all build checks passed;
rebuilds byte for byte; `CHROMA_STAGE=A` and `CHOP_STAGE=A` build too.
- Traced (stock image): the forward feeders read with 0x0C0D2A80(handle, dest, size) into their two 24 KB buffers at
  feeder +88 / +24664, after a seek 0x0C0D2DD4(handle, offset, 0, 0) (to +68 at the start and at a loop's wrap); piece k
  of the card part is at file offset +68 + 24576 k, and a short read is an error. Feeder start 0x0C091208 copies from
  the head buffer: +60 handle = +90152, +68 head end = +90144, +8 pieces = +90164 (+90132.. Roland's fields). Head
  buffer data: 64 KB head at +4 (+65540 length, +65544 offset), 24 KB tail at +65548 (+90124 / +90128). Reverse
  feeders read through 0x0C0D2AD8 -> 0x0C0E476C -> the driver's 0x0C0D845C (backwards from the file position, it
  seems: 512 B then 24,064 B per piece); not traced further (E3). Roland's memcpy 0x0C0F4004 (fill_head uses it).
- Design (owner's choices): a POL bank (chromatic, POL, not chopped, source loaded with card pieces) takes its other 11
  pads: chop mode's unload (stopped, both handles closed, entry and file untouched), not queued for loading. Then one
  pad per step: one seek and 3 reads of 24 KB on the source's handle, pieces 3j..3j+2 on pad j of the bank (the source
  skipped; j = (k * 43) >> 7 = k / 3 for k < 33) at +4 / +24580 / +65548. At most 33 pieces (811,008 B: ~9.2 s mono,
  ~4.6 s stereo after the 64 KB head), fewer if the source has fewer. pol_c[10] (heap RAM, cleared): pieces filled,
  to fill, source pad + 1, taken, and the source's handle / head end / pieces the pieces were read with.
- Steps: chop mode's step command (the tick posts it while chop mode or a cache has work; the sample task runs one
  step per command, chop mode's work first). pol_step(1) per bank: taken and no longer wanted (POL off, chromatic off,
  chopped, source unloaded or another one): give the pads back (chop's unload again, now queued: Roland's load, one per
  step); taken but Roland loaded one of the 11 (sampling into an empty pad, a card load): take them anew; the source's
  handle / head end / pieces changed (points edited, another sample): start over; a failed read: stop there. The tick
  only asks (pol_step(0) changes nothing; it runs in another task).
- Roland kept off the 11 pads while taken: no entry reset by number (chop_reset), delete refused (chop_erase), copy /
  exchange refused either way (chop_xop). Chop mode and POL exclude each other: the chop menu offers nothing on a POL
  bank (chop_pend), CTRL 2's POL zone on a chopped bank sets MON (chr_knob), and a bank both (an older CHROMA.BIN) gets
  no cache. Known: a reverse note of the source can glitch while the cache fills (our reads move the shared file
  position; E3).
- Space: the new code is 936 B (pol_step 476, pol_set 140, pol_piece 84, pol_kept 64; the rest in existing functions).
  New reclaim, owner's OK: the factory test mode's flash tests 0x0C0EFA3C..0x0C0EFF3F (0x0C0EFA3C and 0x0C0EFC50, the
  flash checksum 0x0C0EFE80 and its helpers 0x0C0EFE3C / 0x0C0EFE60), reached only through the literals 0x0C0C040C /
  0x0C0C0410 / 0x0C0C0414, loaded only at 0x0C0C01F8 / 0x0C0C020C / 0x0C0C0220 (chopw, CPageTestDevice's helpers, ours);
  no branch, computed call, mova or other word reaches it. The function before it loads 3 words of its first pool
  (0x0C0EFA98..0x0C0EFAA3): kept. Areas polf1 (92 B) and polf2 (1,180 B). build.py: POOL_HOLES, a list (each block: its
  branches, its pointer words with their loaders, its kept words); after patching the pointer words are allowed as
  stock, and every block's kept words are checked. Repacked; 680 B left.
- Host tests: test_chop's model gains sample files with contents (shared position per file), seek, and the head end /
  piece count fields; 37 new checks (takeover, every piece's bytes and place, Roland's fields and the source's buffer
  untouched, guards, the chop menu and CTRL 2, start over on an edit, a pad reloaded by Roland, a card load, power-on,
  POL off / chromatic off giving the pads back, a short source, a failed read, chop and POL excluding each other).
- To check on hardware (E1): POL on a bank with a long sample: about a second later the bank's other pads are silent
  (patterns of them too) and POL plays as in D (still from the card); POL to MON: about a second later all 11 pads play
  their own samples with their own settings (level, points, speed, mute group, pan); the same after chromatic off;
  power off and on with a POL bank: POL works, other banks normal; delete / copy / exchange on one of the 11: refused;
  sample into an empty pad of the POL bank: nothing breaks, the new sample plays after POL off; the chop menu on a POL
  bank: REC doesn't blink; CTRL 2 to POL on a chopped bank: MON; start / end of the source edited while POL: plays
  right; D's checklist part 1 (the code moved).
- Hardware report on E1 (owner, 2026-11-26): everything works. Delete / copy / exchange on one of the 11 pads are
  refused silently: Roland's screens run through and report done, the sample stays (confusing). Traced Roland's delete
  0x0C0954A0: close the buffer (Roland's close), delete both files, reset the entry (its own literal 0x0C095624 ->
  0x0C089BFC, not hooked); it never writes the buffer's data. Proposed: allow delete / copy / exchange there.

## Chromatic poly, test build E2 (SHA-256 a4a00b745f3836eb..., MD5 787b2a5b...; works on hardware, one older issue)
A POL source's forward card reads served from its bank's cache; delete / copy / exchange on the 11 pads allowed. On
E1. 16,305 program bytes changed; all build checks passed; rebuilds byte for byte; `CHROMA_STAGE=A` and
`CHOP_STAGE=A` build too.
- rd_stub (the forward feeders' read literal 0x0C091498, three loads, r8 = feeder) calls chr_rread(handle, buffer,
  bytes, feeder) and returns its result (mach / macl kept: Roland's code keeps them across calls). chr_rread: a POL
  source's note: pol_serve, else chr_rseek (its own seek) and Roland's read 0x0C0D2A80; any other pad: Roland's read,
  as stock. pol_serve copies piece +12 with Roland's memcpy 0x0C0F4004(dst, src, n) (16 B per pass when aligned; all
  ours are) if the bank's cache is taken, the piece is filled, the note's handle (+60) and head end (+68) are the
  cache's, and the piece's pad is still closed (pol_piece returns 0 while Roland has it loaded: sampling, a copy, a
  card load; the fill stops there too). A note started before a point edit keeps its old points' data until the cache
  starts over, then reads the card; one started after reads the card until the new pieces are filled.
- Delete on the 11 pads: Roland's (its erase 0x0C0954A0 closes the buffer, deletes the files and resets the entry by
  its own call; it never writes the buffer's data; the cache stays). Copy / exchange with one of them, either side:
  Roland's, the bank's cache emptied first (pol_drop, same task); Roland loads the pads afterwards and the steps take
  them back and refill. No entry reset for the 11 pads still (chop_reset).
- Space: chr_rread 112 B (chopy), pol_serve 100 B (chrw); 436 B left.
- Host tests: test_chop, E2 checks with a model feeder (pieces from RAM byte for byte with no card read, the rest from
  the card at their offsets, other head end / handle, MON and other pads as stock, a point edit before / after a note,
  a pad loaded by Roland, delete, copy onto one of the 11 and its sample after POL off); E1's refusal checks now the
  new rules.
- To check on hardware (E2): chords of 3..6 notes at octave +2 (+24 .. +35) on a long mono and a long stereo sample
  (up to ~9 s mono / ~4.5 s stereo): no flam, no repeats, no clicks; fast chords of 7..8 notes in GATE mode: starts and
  stops on time; a note played right after POL is switched on (the cache still filling): as in D; a sample longer than
  the cache: plays to its end; loop on; delete / copy / exchange on one of the 11 pads: they work, POL still plays,
  the pads have the right samples after POL off; E1's checklist.
- Hardware report on E2 (owner, 2026-12-01): everything in the checklist good. One issue, the same on D: 6 POL notes
  at octave +2 with GATE on keep sounding after their keys are released. A short stereo sample (head only, LOOP on):
  they stop about a second late; 5 notes: slightly sooner; a long mono sample: they play to the sample's end, released
  inside the cached part or after it; audio clean throughout. So not the card and not the 12 voice slots: load. The
  sample task's loop (0x0C095206) handles per pass the block fills (event 2048: 0x0C094DF4, which loops until its
  queue 0x0C137930 is empty; each fill 0x0C096F2C through the literal 0x0C09511C, loaded only at 0x0C094E18) before
  the notes (event 16); at 4x .. 7.5x six notes cost as much as 25 .. 45 voices, the queue doesn't empty, and the
  releases wait. Proposed: leave that loop after each POL voice's block (from the main loop's call only), with the
  event raised again (0x0C0EE780(1, 2048), as the queue's poster 0x0C094B3C does), so notes get their turn.

## Chromatic poly, test build F (SHA-256 e72768b887eb274d..., MD5 fe4b6fac...; works on hardware)
Releases and new notes get their turn while POL notes load the sample task. On E2. 16,438 program bytes changed; all
build checks passed; rebuilds byte for byte; `CHROMA_STAGE=A` and `CHOP_STAGE=A` build too (no new hook in A).
- Traced: the sample task's loop (0x0C095206) waits for its events (0x0C0EE6E0), then per pass: service (4), refills
  (32), buffer loads (4096), block fills (2048: bsr at 0x0C095234 to the drain 0x0C094DF4), notes (16), ... The drain
  loops until its queue (0x0C137930, ring 0x0CCAF8F4, 256) is empty: unmask (0x0C0EE8C0), then the block maker
  0x0C096F2C(player 0x0CCB7CD4 + 82376 i) through its literal 0x0C09511C (loaded only at 0x0C094E18). Its frame: r14,
  pr, macl, mach, gbr, r13..r8 (pr at +36 at the call; nothing pushed in the loop); its epilogue 0x0C094E5E. Other
  callers: the wrappers 0x0C094E78 / 0x0C094E84 (around feeders' card reads). The queue's poster 0x0C094B3C raises the
  event with 0x0C0EE780(1, 2048): task 1 (0x0C0EE4F4), set flags (0x0C0E9F08); it doesn't block.
- fill_stub on 0x0C09511C: Roland's block maker, then chr_fillbrk(the drain's saved pr). pan_fill sets chr_pblk for a
  POL note's block (the voice's source tag and key both set: a fresh start of another pad clears the tag, not the
  key). chr_fillbrk clears it; with it set and pr = 0x0C095238 (the main loop's call): event 2048 raised again, 1;
  the stub then drops its frame and jumps to the drain's epilogue (r15 and r8..r14 as at the call, interrupts
  unmasked as after each dequeue), the rest of the queue kept for the next pass. So each pass makes the other pads'
  blocks up to one POL block, then the notes. No POL note playing: Roland's loop as stock. build.py checks the
  literal and its one load, the drain's prologue, epilogue and block-maker call bytes, the main loop's bsr + nop.
- Space: fill_stub 52 B, chr_fillbrk 56 B, pan_fill +32 B; repacked (chop_xop -> chra; pan_fill, chop_reset, chr_off
  -> polf2; pol_kept -> chry; pan_vch -> chrv; chr_fillbrk, fill_stub -> vt); 296 B left.
- Host tests: test_poly (the flag for POL key / MIDI / SUB PAD blocks only; chr_fillbrk's break and event; a model of
  the task loop: 6 POL notes at octave +2 with 24 blocks queued, the release after one POL block, every block made once
  in order; no POL note: every block before the notes).
- To check on hardware (F): 6 POL notes at octave +2, GATE on, released after ~0.5 s and after 3..4 s: a long stereo,
  a long mono and a short stereo sample (LOOP on): they stop promptly; new notes during such a chord start on time;
  listen for new stutters or gaps (normal pads, patterns, MON, POL at octave 0 and +1); E2's checklist.
- Hardware report on F (owner, 2026-12-05): good.

## Chromatic poly, test build E3 (SHA-256 a38f80b807539bc8..., MD5 0eb7204e...; on hardware: see E3b)
Reverse POL notes: each its own file position, cached pieces from RAM. On F. 16,715 program bytes changed; all build
checks passed; rebuilds byte for byte; `CHROMA_STAGE=A` and `CHOP_STAGE=A` build too (no new hooks in A).
- Traced: the reverse classes read with 0x0C0D2AD8(handle, dst, n) -> 0x0C0E476C -> the driver 0x0C0D845C: n a
  multiple of 512; reads [pos + 512 - n, pos + 512) in file order (sectors from pos - (n/512 - 1) x 512), clipped at the
  file start; then pos -= n. Refill 0x0C091F48: past the last piece, seek 0x0C0D2DD4(+80 - 512) and 512 B into the
  buffer's end + 24,064 B before it (the 24 KB before the tail +80); else one 24 KB read, no seek (the shared position).
  Start 0x0C092074 (state 0: the same plus piece 1 into buffer 1), buffer 1's load 0x0C0921CC, load at a point
  0x0C092600 (seek +16 - 512, pieces m, m + 1; +16 = +80 - 24576 m, from 0x0C09267C). Roland's fill_head puts the tail
  at head end + pieces x 24 KB, so reverse piece k = forward piece pieces - 1 - k: the cache needs no change. (20-bit
  immediates are signed: 0xFFE00 = -512, 0xFA000 = -24576.)
- rvio_stub on the 3 reverse read and 2 seek literals (0x0C092184 / 0x0C092440 / 0x0C09279C; 0x0C092188 / 0x0C092794;
  r8 = feeder at every load; every seek call sets r6 = 0, checked by the build) -> chr_rvio(handle, dst or offset, n,
  feeder), n = 0 a seek. A POL source's note (chr_vpos[voice], heap RAM): a seek sets its position; a read takes
  [pos + 512 - n, pos + 512) from the cache (pol_serve, now by file offset and length inside one piece; forward reads
  call it with their piece) or seeks the handle to its position and reads; pos -= n. Others: Roland's calls.
- Space: chr_rvio 188 B, pol_serve +52 B. New reclaim, owner's choice: the factory test pages' eight helpers after
  chopw, 0x0C0C02A8..0x0C0C042B with their pool (reached only through 33 words in the test pages' pools, each loaded
  only from a test page area of ours; the pool loaded only by them and chopw). POOL_HOLES entry with no kept words
  (loads from our areas don't count). Area polt (388 B). 408 B left.
- Host tests: test_chop's file model gains Roland's reverse read; a model reverse note (start, refills, wrap, load at
  a point): every buffer the right 24 KB, cached pieces without card reads; two reverse notes interleaved with a forward
  note: each its own; during the cache's fill: right; MON and other pads: as stock (two interleaved: wrong, stock).
- To check on hardware (E3): reverse POL chords (2..6 notes) of a long mono and a long stereo sample at octave 0, +1,
  +2: clean, no wrong audio; reverse with LOOP on; a reverse note while POL is switched on (cache filling); reverse MON
  and normal pads as before; forward POL and F's checks.
- Hardware report on E3 (owner, 2026-12-05): 3 reverse POL notes of a long stereo sample play right, slightly late to
  stop; 4 at the top of octave +2 stick. The cache held the source's first pieces; a reverse note plays its last
  first, so it read the card throughout (and Roland's voice start refills a reverse pad itself, inside the start).

## Chromatic poly, test build E3b (SHA-256 eab8a03e8def74fc..., MD5 4e4747cf...; works on hardware)
E3 plus: with REVERSE on the source (PAD_INFO +20), the cache holds its last 33 pieces before the tail. 16,799 program
bytes changed; all build checks passed; rebuilds byte for byte; `CHROMA_STAGE=A` and `CHOP_STAGE=A` build too.
- pol_c gains first (0, or pieces - 33 with REVERSE): part of what the cache was read with, so toggling REVERSE or
  another length starts it over; the fill seeks to head end + 24 KB x (first + k); pol_serve subtracts it.
- Space: pol_step +68 B; chop_reset -> chrw, chr_off -> polt; 328 B left.
- Host tests: test_chop (a reverse source caches pieces 28..60 of 61; its reverse note's first 33 pieces from RAM,
  byte for byte, the rest from the card; a forward note of it; REVERSE off starts over; a short reverse source).
- To check on hardware (E3b): 4..6 reverse POL notes at the top of octave +2 on a long stereo sample: they stop
  promptly; 3 reverse notes: no lag; toggling REVERSE on the source while POL is on; forward POL as before; E3's
  checklist.
- Hardware report on E3b (owner, 2026-12-05): good.

## Restructure (branch restructure; steps 1 and 2 of the code arrangement: same file, byte for byte)
The source and the build are rearranged without changing the firmware file. No hardware test: the hash is the proof.
Every commit runs `sh src/tools/same.sh` (one line: `same`, or the builds that differ) and the host tests.

### Baseline (main at 2949feb = poly test build E3b)
Toolchain: sh4-linux-gnu GCC 13.3.0, binutils 2.42 (built from source on macOS), Python 3.12.3.

| Build | MD5 | SHA-256 | Program bytes changed |
|---|---|---|---|
| default (E3b) | `4e4747cf12902ff4139f872aff5d2548` | `eab8a03e8def74fc1b9e28782c0872f92815012dccaebe9995c5de69d5e1b279` | 16,799 |
| `CHOP_STAGE=A` | `d4df941905f85b1bb2a58bd69351e30d` | `552e339fec10dddf95a2b8fc805613f74937e468136222c91b19d60921e4b252` | 12,640 |
| `CHROMA_STAGE=A` | `c9e616f4458ced37d071331b7b8133e0` | `d85d7174ac90e9d316b394a6026352ada14f4a98cb17333b2ff2bb99872b94b6` | 14,748 |

Free bytes per link.ld area in the default build (size, used, free):

| Area | Size | Used | Free | | Area | Size | Used | Free |
|---|---|---|---|---|---|---|---|---|
| cave | 1024 | 1020 | 4 | | chrs | 92 | 92 | 0 |
| dump | 1132 | 1132 | 0 | | chru | 260 | 256 | 4 |
| os | 440 | 424 | 16 | | chrv | 248 | 240 | 8 |
| wsp | 172 | 164 | 8 | | chrw | 980 | 980 | 0 |
| helper | 80 | 76 | 4 | | muted | 528 | 520 | 8 |
| dev | 404 | 396 | 8 | | mutee | 472 | 472 | 0 |
| midi | 264 | 264 | 0 | | pand | 336 | 336 | 0 |
| led | 404 | 392 | 12 | | chopv | 280 | 272 | 8 |
| chra | 320 | 316 | 4 | | chopw | 220 | 216 | 4 |
| chrb | 156 | 156 | 0 | | chopm | 84 | 84 | 0 |
| chrd | 768 | 720 | 48 | | chopy | 304 | 296 | 8 |
| chrf | 332 | 332 | 0 | | chopz | 84 | 80 | 4 |
| chrg | 232 | 228 | 4 | | polh | 48 | 40 | 8 |
| chri | 224 | 216 | 8 | | polk | 20 | 20 | 0 |
| chrk | 100 | 96 | 4 | | polx1 | 300 | 300 | 0 |
| chrl | 180 | 172 | 8 | | polx2 | 224 | 224 | 0 |
| chrm | 204 | 196 | 8 | | polf1 | 92 | 84 | 8 |
| chrp | 72 | 72 | 0 | | polf2 | 1180 | 1152 | 28 |
| chrq | 60 | 60 | 0 | | polt | 388 | 380 | 8 |
| chrx | 464 | 464 | 0 | | vt code | 3184 | 3184 | 0 |
| chry | 396 | 396 | 0 | | vt data | 156 | 84 | 72 |
| mutea | 328 | 308 | 20 | | | | | |
| muteb | 204 | 200 | 4 | | **total** | **17,440** | **17,112** | **328** |

(The arrangement note's 408 B free was measured at E3; E3b took the difference.) The linker warns that region `polq`
is not declared (link.ld names it; nothing is placed in it).

- Host tests (`sh src/tests/run_tests.sh`): all pass, the three stage-A variants included.
- `placement_poc.py` on the baseline: 105 section attributes stripped, 107 functions placed from the table, 44 loaded
  sections compared, 0 different.
- Owner's answers (2026-12-05): `CHOP_STAGE` / `CHROMA_STAGE` retired fully (build switches, the C conditionals, the
  stage-A host tests), as the first commit; the placement table (1e) before the file cut (1d); DEVELOPMENT.md keeps
  "How it works" and gets a generated "Patch sites" table.

### Commits (each: `same.sh` -> same, host tests pass)
- Stage builds retired: `CHOP_STAGE` / `CHROMA_STAGE` gone from build.py, the C `#if CHOP_FULL` / `CHR_POL` branches
  reduced to the released path (`POL(k)` keeps its 0 / 1 value: `!!(mode & 8)`), the three stage-A host test variants
  dropped. `POL_ASM` stays: it chooses the hand-written voice slot glue (build) over the C reference (host tests).
- Tools in: `deadclosure.py`, `deaddata.py`, `placement_poc.py` (src/tools). `placement_poc.py` on the tree at this
  commit: 105 attributes stripped, 107 functions placed, 44 sections compared, 0 different.
- Build folder: build.py compiles src/firmware into `build/` (gitignored): objects, vari.elf / vari.map, the section
  images, and ratio.c (`gen_ratio.py [folder]`); the host tests generate and include ratio.c from there too.
  src/firmware holds only source. `placement_poc.py` now takes the repo root.
- roland.h: every Roland address, parameter id, button / LED id, page vtable address, Roland object offset and
  `struct page` / `struct event` (and the four basic types they use) moved out of vari.c / chop.c into one header,
  included first. The `#ifndef` groups the host tests override are moved whole. One order kept on purpose: PAD_E's
  form depends on whether PADINFO is defined yet (in the firmware build it isn't: PADPTR), so PAD_E stays above both
  PADINFO definitions. stubs.S keeps its own addresses (assembly; see the stubs step).
- Placement table (1e, before the file cut as decided): no section attribute on any function (CHR(x) / MUTE(x) /
  CHOP(x) / PAN(x) became NOINLINE, the section-only MIDI / LED / DEV / CAVE / PERSIST went; every noinline stayed:
  94 uses + the 9 written out); data keep their sections. `-ffunction-sections`; build.py's AREAS (name, span,
  region attributes, kind of proof) and PLACEMENT (output section, area, contents in order) generate build/link.ld,
  whose MEMORY block equals the old one area for area (44). A new check fails the build when an allocated input
  section of any object is in neither PLACEMENT nor the discard list (shown: chop_sum taken out -> "vari.o:
  .text.chop_sum is not in PLACEMENT"). `polq` is gone; the linker no longer warns.
- File cut, step 1 (pure cut, today's order): vari.c becomes extra.c (the only C file compiled; header, roland.h,
  NOINLINE / SECT) including, in the old order, feat/vari.h, chroma.h, mute.h, pan.h (each feature's state, as the
  old state sections), feat/vari.c, chroma.c, mute.c, pan.c, core/audio.c (the pragma region, whole), core/store.c,
  feat/chop.c (git mv of chop.c). Build products are named extra.o / extra.elf / extra.map; the tests include extra.c.
- File cut, step 2 (moves, one commit per batch, each the same file): extra.c includes the features' state
  (feat/vari.h, chroma.h, mute.h, pan.h, chop.h), then core/ui.c (cur_pad, show_num), core/pages.c (chr_page and
  chr_ok, vari_display, vari_ev), feat/vari.c, chroma.c, mute.c, pan.c, core/audio.c (resampler, fill wrappers,
  pan_fill), core/voice.c (pan_channels, the C chr_vstart), core/store.c (fingerprints, VARISPD / CHROMA / MUTEGRP /
  PAN load and save, copy / exchange, file_io, due), feat/chop.c, feat/poly.c (chr_rseek, chr_fillbrk, chr_rread,
  chr_rvio, a POL bank's cache, the chr_vfind / chr_vstop glue), core/tick.c (chop_tick, RAM_CLEAR). The audio
  path's `#pragma GCC optimize` region is now three regions (audio.c, voice.c, poly.c) around exactly the same
  functions; pad_fp's stays in store.c.
  - Backed out (changed the file): the POL cache in feat/poly.c included *before* feat/chop.c (pol_off then came
    before chop_path in .rodata.chop). Included after chop.c instead: same file.
  - Left where they are: mute_show / mute_page_event (the SHIFT + MARK menu is chop mode's as much as mute's; they
    use chop's statics and its two texts, which can't move without reordering .rodata.chr); the POL state (pol_c,
    chr_pv, chr_pblk, chr_lastp) stays in feat/chroma.h (its order in .vbss); each feature's own tick (vari_tick,
    chr_tick, mute_tick) stays with the settings code in core/store.c until the dispatchers (N3).
- Hook table (1f): build.py's patch sites are rows of HOOKS (name, kind, sites with their exact load sites, stock
  value, stub or value written, feature, why it can't run before the card update check, and per row: the bytes
  expected at each load, "only these words hold the stock value", "no branch to it", one named check for the odd
  ones: the drain's frame, HOLD's macl, the reverse seeks' r6, play_pad's prologue, the heap bounds, the bsr's
  callers, the test page gate, the version number). check_hooks / apply_hooks replace the code written per site;
  the area checks are untouched. Same strength, compared on this build: the set of bytes allowed to change (17,338)
  and the planned entries of the pointer checks (32) are identical to the old build.py's. One reorder: the two
  literal moves are applied after the dump area is written, so the moved constant is copied from the stock image.
  The table "Patch sites" in DEVELOPMENT.md is written by `build.py --sites`.
  Deliberately wrong rows stop the build:
  - literal (MARK command handler, stock + 4): `0xc08f78c holds 0xc088d78, not 0xc088d7c`
  - slot (play page event, stock + 4): `0xc12e060 holds 0xc0c5384, not 0xc0c5388`
  - bsr (PAD_INFO save's table check, `bf14 0009`): `0xc089e1a is not the expected code`
  - literal, a load site missing (forward card read): the three loads listed
  - literal, wrong call after the load (pad copy worker, `430b`): `the code at its load 0xc088bd2 (+2: 430b)`
  Open: rows marked "task not traced" (PAD_INFO load, play request, pad release, note handler, both MIDI gates, the
  PAD_INFO save's bsr) carry the reason their code is harmless early, not which task runs them. The FAT open's
  lookup (isopen_stub) may run before the update check; it returns Roland's answer while chop_st.guard is 0.
- Stub macros (1g): stubs.S gets SAVE / RESTORE (PR, MACH, MACL), CALL_R0 (the shared tail: save, call r0, restore,
  return; 5 tails) and ENTRY orig, reg, fn, tail (13 entries). Written out still: disp_stub's replay, ev_stub, the fill
  entries, load_stub, tick_stub, xcopy / xexch (a second argument), vstart_stub, playns_stub, fill_stub, the hand-made
  POL glue and reval_stub (they use SAVE / RESTORE where the shape is the same). stubs.o disassembles identically.
- 1h (feature switches): nothing left to do; the two stage switches were retired in the first commit.

### Step 1 done (tidy, same file): 18 commits, 384c4ec .. 86e7c7f
Every commit: `same.sh` -> same (default SHA-256 eab8a03e8def74fc..., MD5 4e4747cf..., 16,799 program bytes changed);
host tests pass at every commit with code changes (from dd4c4eb on, each in a worktree of its own commit).
Free bytes per area: unchanged (the same file). placement_poc.py: 0 sections different. Open for the owner: the rows
marked "task not traced" in the patch-site table; the FAT open's lookup hook may run before the update check (harmless
by its code, not by its task).

### Step 2: space (same file: nothing placed in the new pieces)
- Re-derived on the current build (deadclosure.py on the built file, deaddata.py on the official one, both with the
  generated link.ld): every address of the arrangement note's candidates matches. The tools also list five runs the
  note doesn't: code 0x0C0AA5F0..0x0C0AA794 (420 B) and 0x0C0AA7A8..0x0C0AA7C0 (24 B), with no reference at all in
  the stock image either; code 0x0C0F11A0..0x0C0F11C0 (32 B: seven 4-byte functions pointed to only by the 12 pool
  words now reclaimed); data 0x0C12D220..0x0C12D248 and 0x0C131BA8..0x0C131BD0 (40 B each). Not added (not in the
  brief's list); candidates for later, each still to be read.
- 0x0C0D3198..0x0C0D32E7, left out: it invalidates the whole operand cache (the SH-2A cache address array at
  0xF0800000: 4 ways x 128 lines, V and U cleared). Nothing in the image branches to it, loads from its pool (but its
  own 0xF0800000) or points into it, except its own pool word 0x0C0D32CC (its address, beside 0x20000000), which
  nothing loads. That pair looks made for a caller running it through the uncached alias, from outside this image
  (boot loader, start-up); if so, overwriting it would break the unit at reset, before the update check.
- The effects tables (fxtab): the live method 0x0C0A93A0 reads 36-byte records at 0x0C128E94 + 36 x (7 x mode + n),
  mode = the word 0x0CDA955C. Its writers: 0x0C0A5C78 is the only code that stores through a loaded address of it
  (0 for r5 = 320, 2 for 480, else 1). The word is field +4 of an object at 0x0CDA9558, which follows a 3-element
  array of 268-byte objects at 0x0CDA9234 (3 x 268 ends exactly there); the object's three methods (0x0C09BD0C,
  0x0C09BD3C, 0x0C09BD84) never use their `this` (each overwrites r4 first). So the mode is 0..2 and the live table
  ends at 0x0C129188, where fxtab starts. Not traced: the bound of the array index itself (a 4th element would
  overlay that object). build.py checks the arithmetic, the method's read, the setter's code and that the setter's
  two stores are the only ones (_fx_modes: from each of the 45 loads of the word's or its object's address it
  follows every path, both sides of each branch, until the register is written or the function returns).
- build.py: PIECES are the proof units (today's areas plus NEW's 13: bd764, bd7c4, bdpool, bdbc8, be258, be404, be510,
  bffa0, cd3fc, cf568 code; dumpfmt, dumptxt, fxtab read-only data). AREAS merge every run of touching pieces (57
  pieces -> 35 areas): helper+dump, bd764+polh+bd7c4 (208 B), polx1+bdpool+polx2+chopy+bdbc8+chopz (1,092 B),
  chopw+polt, chrk+cd3fc, chrs+chrb+chrx, chopm+midi+chry, mutee+chrp+muteb, chrl+chopv+chra, muted+mutea,
  pand+chrm+cf568+dev (1,128 B). A section keeps its piece's start inside a merged area (link.ld pins it).
- Proofs: dead_code (on the stock image: no branch, no pc-relative load or mova, no 32-bit word at any even offset
  from outside our pieces into it; no live code falling into it) for the 10 code pieces; dead_data (on the built
  image: no 32-bit word at any byte offset outside our pieces points into it; no pc-relative load from code; code ends
  at 0x0C0F5000, beyond a mov.l's reach of all three) for the 3 data pieces. Restated, not deleted: POOL_HOLES' first
  block (its 12 pool words are the piece bdpool now, their loaders ours: no word kept); CPageTestDevice method 5's
  head (cf568; DEV's and chopw's notes). The not-yet-placed exception: NEW's pieces have no section and keep their
  stock bytes, checked. Every check can fail: a pointer into bd764, a pointer at an odd offset into fxtab, the mode
  setter storing 3, live code falling into be404: each stops the build with the piece and the reason.
- const_loads_into tests the target before the skip list (same hits): a build takes ~75 s instead of ~230 s.

| Area | Pieces | Size | Free before | Free after |
|---|---|---|---|---|
| bd764_m | bd764+polh+bd7c4 | 208 | 8 | 168 |
| polx1_m | polx1+bdpool+polx2+chopy+bdbc8+chopz | 1092 | 12 | 192 |
| be258 | be258 | 308 | 0 | 308 |
| be404 | be404 | 40 | 0 | 40 |
| be510 | be510 | 128 | 0 | 128 |
| bffa0 | bffa0 | 28 | 0 | 28 |
| chrk_m | chrk+cd3fc | 128 | 4 | 32 |
| pand_m | pand+chrm+cf568+dev | 1128 | 16 | 200 |
| dumpfmt | dumpfmt | 40 | 0 | 40 |
| dumptxt | dumptxt | 500 | 0 | 500 |
| fxtab | fxtab | 2148 | 0 | 2148 |
| every other area | | | 288 | 288 |
| **total** | | | **328** | **4,072** |

Largest contiguous free pieces: 2,148 B fxtab (data), 500 B dumptxt (data), 308 B be258, 192 B 0x0C0CF560..0x0C0CF620
(pand_m), 140 B 0x0C0BDBC0..0x0C0BDC4C (polx1_m), 128 B be510, 120 B 0x0C0BD7BC..0x0C0BD834 (bd764_m). Code alone:
1,384 B free (328 + 1,056), data 2,688 B.
- With the new link.ld the tools list: code 0x0C0AA5F0..0x0C0AA794, 0x0C0AA7A8..0x0C0AA7C0 and the left-out
  0x0C0D3198..0x0C0D32E7; data 0x0C120D0B..0x0C120E12 (263 B), 0x0C12D220..0x0C12D2C0 (160 B, grown: pointed to only
  from the pieces claimed now) and 0x0C131BA8..0x0C131BD0. 0x0C0F11A0..0x0C0F11BF is no longer listed (deadclosure's
  function bounds come partly from link.ld's areas; not looked into). All of them candidates only, to be read.

### Step 2 done: 2 commits, f134d59 .. c7c7018
same.sh -> same at both (default SHA-256 eab8a03e8def74fc...); host tests pass. Free: 328 -> 4,072 B (code 1,384 B,
read-only data 2,688 B). Open for the owner: 0x0C0D3198 (left out, see above); the effects array's index bound (not
traced); the five other runs the tools list.
- Owner (2026-12-06): 0x0C0D3198 stays out for good; the five other runs are read as N1's preparation; the six
  "task not traced" patch-site rows are traced when those hooks are next touched.

## Diagnostics (branch diagnostics, off restructure at 4f47aa5; step 0: investigation only)
A recorder for test builds: counters in the heap RAM, written to the card as DIAG.BIN by the tick while nothing
sounds; switched on by an environment variable (`DIAG=1`; the stage switches are retired and there is no FEATURES
switch). The default build stays the same file. Brief vs repo: BACKUP_FEASIBILITY.md and RESTRUCTURE_PROMPT.md are not
in the repo (the backup filter is traced below from the image).

a. The block queue (traced in the image). 0x0C137930 is the write index (s16), 0x0C137932 the read index (s16), the
   ring 0x0CCAF8F4 holds 256 player pointers. Only two functions touch the indices: the poster 0x0C094B3C (reached
   only through the literal at 0x0C096B88, the hand-off service: index + 1 mod 256, store, event 2048) and the drain
   0x0C094DF4 (main loop's bsr 0x0C095234 and the card-read wrappers 0x0C094E7A / 0x0C094E86), which masks interrupts
   (0x0C0EE8B4, level 15) around each dequeue and checks write == read after each block. Depth = (write - read) & 255.
   From fill_stub's C side (chr_fillbrk, after each block, inside the drain, sample task) both are aligned 16-bit
   words: two plain mov.w reads, no side effect; a post racing the read gives the old or the new depth, never a torn
   value. A drain pass starts with the first block after the queue was seen empty (or after our break): its depth
   then is the block just made + what is left.
b. Nothing sounding: Roland's 12 voice slots (0x0CCB7B14 + 32 i, +15 = list: 0 free, 1 allocating, 3 playing,
   7 stopping, 8 waiting for the hardware; DEV_NOTES "Voice lists"). Silence = every slot on list 0 (12 byte reads,
   release tails included). Sounding channels = slots on list 3; +23 is the slot's voice: summing our ratio of each
   playing slot's voice counts a stereo voice twice, which is "speed x channels". The per-voice ratio: one store
   into our RAM in vari_fill, where the voice and the final ratio (chr_vratio) are known, before the normal-speed
   shortcut.
c. Time: left out. Very few I/O-space constants are loaded anywhere (most of those found are small negative numbers),
   no timer could be identified with confidence, nor a read shown to be side-effect free.
d. The file: /ROLAND/SP-404SX/DIAG.BIN. The backup's name filter 0x0C08104C (strcmp through its literal 0x0C081138)
   passes PAD_INFO.BIN, STPINFO.BIN, 12-character "PTN" + ".BIN" / ".bin" names and 12-character ".WAV" / ".AIF"
   names: DIAG.BIN (8) passes nothing. The folders beside the backup code's strings are SMPL and PTN, so the file is
   outside both (read from the strings, not traced through the copy / delete code).
e. Size and place: see the summary to the owner (estimates until built); the heap block uses 2,424 of 4,096 B.
f. Observer effect: see the summary (estimates until built).
- Rare paths that fail or give up silently today: VARISPD.BIN / CHROMA.BIN / MUTEGRP.BIN / PAN.BIN / CHOP.BIN missing
  or invalid at a load (each starts fresh); every settings save (vari_save, file_io writes: create failure and short
  writes ignored); a POL cache read short (pol_step: cache truncated); chr_rread / chr_rvio returning short or failing;
  a chop slice's load failing (chop_load_pad); chop mode's command lost and posted again (3 s); a POL note restarted at
  its own pitch (chr_play stops the sounding one); a note giving up its turn (chr_fillbrk's break).

### Diagnostics: step 1, built (untested on hardware)
- Owner's answers (2026-12-06): plain reads of Roland's queue indices and voice slots from the drain hook allowed; the
  diagnostics build may use step 2's code pieces and move functions; "POL stolen" = our chr_play same-pitch restarts
  only (no patch site for Roland's steal 0x0C0846E0); the identity is the commit. No new patch site.
- Switch: `DIAG=1 python3 src/tools/build.py official/sp404sx_up.bin -o out/diag/sp404sx_up.bin`. Without it every hook
  is empty: the default build is the same file (same.sh), the build asserts no `diag` symbol exists, and run_tests.sh
  checks an object built without DIAG has none.
- The recorder: feat/diag.h (the file image, struct diag_file, format 1, 628 B, header first, byte order marked) and
  feat/diag.c. diag_block after every drained block (fill_stub -> chr_fillbrk): queue depth (write - read) & 255 + 1,
  passes (a pass starts after the queue was seen empty or after a break) and those with more than 1 / 4 / 16 waiting,
  the channels playing (voice slots on list 3) and speed x channels (each playing slot's voice's ratio, kept by
  vari_fill through DIAG_VRET). diag_tick on every tick past the UI guard: busy = any slot not free (release tails
  included); an interval opens when something sounds (drain or tick) and closes at silence into a ring of 16; the file
  is written 1 s after the close if still silent (R_CARDOK, file_io: lock 14, create, write, close); a failed write is
  counted and waits for the next interval.
- Counters (format 1, in order): a note giving up its turn (chr_fillbrk's break); a POL note restarted at its own pitch
  (chr_play); forward and reverse card-read hooks: a failure on any pad, a short read on a POL source (a short read
  is a sample's end otherwise); a POL cache piece read short (pol_step); settings saves done / failed (file_io writes,
  VARISPD.BIN's own write); settings loads (after PAD_INFO); VARISPD.BIN / CHROMA.BIN missing or invalid at a load;
  DIAG.BIN writes failed. Tried and dropped for code space: MUTEGRP / PAN / CHOP.BIN invalid, a chop slice's load
  failing, chop's command posted again.
- Time (the brief's item 6): left out (step 0 c).
- src/tools/diag.py DIAG.BIN [--csv]: identity, totals, one line per interval, counters by name; refuses another
  format. Host test test_diag (DIAG=1): passes and thresholds, the queue wrapping, voices and speed x channels (mono,
  stereo, POL), intervals and the ring, no write while sounding, the write a second after silence, a failed write
  counted and retried at the next silence only, the counters in the hooks; run_tests.sh decodes its file image with
  diag.py against diag_expected.txt and checks format 2 is refused. Every existing test unchanged.
- Placement (diagnostics builds only): the recorder is 988 B in 12 functions + 42 B data, the counters add 200 B to
  existing functions, and the default layout has 328 B free in old areas + 1,056 B in step 2's code pieces in many
  small holes. So in diagnostics builds a merged area's sections follow one another (helper_m keeps its pins), every
  section is written where it was linked (equal to its piece's start in the default build, asserted), and DIAG_MOVES
  (found by a search that moves the least existing code) moves vari_ev, chop_fits, chr_rseek, chr_off and vari_save
  (412 B) and puts the recorder's parts in the holes. The read-only data pieces stay untouched (checked). Every build
  check passes on the diagnostics build too (allow-list, area and hook proofs, changed-byte audit).
- RAM: the heap block uses 3,156 of 4,096 B in the diagnostics build (recorder 732 B: the file image, the open
  interval, 16 voice ratios), cleared with the rest at the first tick past the UI guard.
- Observer effect (from the code, instructions executed): per fill, one call storing the ratio (~10); per drained block,
  diag_block with its 12-slot scan and two pass updates (~270); per tick, the scan (~150). A block of 4,096 frames
  costs Roland and the resampler far more than 10^5 instructions: well under 1 %. The write runs only in silence.

| Build (commit f76f3fd) | MD5 | SHA-256 | Program bytes changed | Code free |
|---|---|---|---|---|
| default | `4e4747cf12902ff4139f872aff5d2548` | `eab8a03e8def74fc1b9e28782c0872f92815012dccaebe9995c5de69d5e1b279` (= baseline) | 16,799 | 1,384 B |
| `DIAG=1` (identity f76f3fd) | `a5da1c7d7648b1ef440a40ae5aaf46d7` | `ffd5f6ab9071e7c03072991baf0432d85f2ea3fcb83486b230a6a1e9ee9cb8e8` | 17,954 | 192 B |

(A diagnostics file carries its commit: built from another commit, its hash differs.)

### Diagnostics: hardware checklist
- Default build: nothing to test, the same file.
- Diagnostics build: boots and behaves as the baseline; after the first sound and a second of silence
  /ROLAND/SP-404SX/DIAG.BIN appears; it decodes (`python3 src/tools/diag.py DIAG.BIN`); a power cycle starts the
  counters again (ticks, intervals from 0).
- One test per interval, a few seconds of silence between: one pad; 12 mono pads; 6 stereo pads; a long sample
  streaming from the card; a pad at +12 and at the top of the speed range; Time Modify on; a POL chord of 6 at octave
  0, then at +2; POL with a stereo source; a chopped bank; a pattern playing while pads are played.
- By ear, the same tests on the default build and on the diagnostics build: the recorder must not be audible
  (dropouts, late releases).
- Card full or write-protected: the unit carries on; the failure is counted (and the next write after a fix shows it).
- The decoded report of this checklist on the baseline layout is the reference for every later one.

### Hardware checklist template (every test build from now on)
- Every later test build (N1..N3 and each feature stage) is also built with the recorder on (`DIAG=1`); the hardware
  report includes the decoded DIAG.BIN (`python3 src/tools/diag.py DIAG.BIN`) of its checklist.

### Diagnostics: first hardware run (build f76f3fd; owner, 2026-12-08)
- Works on hardware: DIAG.BIN written 22 times, no write failed, decoded. The owner heard nothing off in the
  checklist's tests.
- Totals over 373 s (234 s sounding): 3,285 blocks in 3,238 drain passes; passes finding more than 1 block waiting
  446, more than 4: 30, more than 16: none; queue max 8 (of 256); voices max 12; speed x channels max 56.3 (12
  channels at ~4.7x). A note gave up its turn 1,135 times (build F's break). No card-read failure, no short POL cache
  read, POL restarts 0; settings saves 39 done, 0 failed; 1 settings load; VARISPD / CHROMA.BIN valid.
- Load: no ceiling seen. At 56 units, past the 25..45 that gave late releases before build F, the queue still emptied
  within a few blocks, and nothing was heard. The arrangement note's "cap the load, not the voices" is not needed on
  this evidence: not built.
- Recorder fault found: 322 intervals. An interval closed at the first tick with every voice slot free, so the gaps
  between short notes split each test into many, and the ring kept only the last 16. Fixed in 1f11ed6: an interval
  closes after 2 s of silence (DIAG_QUIET); the write follows a second later. The reference report is the next run.

| Build (commit 1f11ed6) | MD5 | SHA-256 | Program bytes changed |
|---|---|---|---|
| default | `4e4747cf12902ff4139f872aff5d2548` | `eab8a03e8def74fc1b9e28782c0872f92815012dccaebe9995c5de69d5e1b279` (= baseline) | 16,799 |
| `DIAG=1` (identity 1f11ed6) | `5491344c69e2ee5675041aabdf8fa692` | `cf986769af60db551c99cd6ec6240a2f2878f0a8c8f435dc5238564947b0abc8` | 17,975 |

- Next run: the checklist with at least 4 s of silence between tests (2 s close the interval, the write follows 1 s
  later); one line per test; that report is the reference.

### Stuck POL note (second diagnostics run, build 1f11ed6; owner, 2026-12-08)
- Report: many POL notes at octave +2 on a long stereo source, reverse on, GATE on, LOOP on, no HOLD, 8..12 notes, not
  reproducible at will: one note kept sounding; pads (other banks too, as far as tried) and MIDI notes didn't play;
  out only through the chromatic menu (SHIFT + TIME/BPM, CTRL 2 OFF), after ~12 s.
- The recorder: interval #12 is the stuck note: 12.4 s with exactly one channel on Roland's playing list, at 4.0x
  (a +2 note at its own pitch), one voice's worth of blocks (11.5 a second), the queue empty. The source is stereo, so
  a whole voice would be two channels: half a stereo voice went on playing. #11 and #13 around it: the reverse POL
  chords, queue max 19 / 18, 178 passes with more than 16 waiting (none in the first run).
- Traced so far: the release path (chr_release -> chr_vfind by key -> chr_vstop) and the voice start's tag hand-over;
  the hand-written chr_vfind / chr_vstop / chr_vstart (stubs.S) match their C references line by line. Roland's
  one-voice stop 0x0C084B9C does what chr_vstop does (slots matched by pad +12 and voice +23, the voice object
  stopped through the first channel's slot only, at 24 x its +14).
- The host model (test_poly's voice slots, steals, restarts, stops), 20,000 random sequences of presses, releases,
  loop restarts and queued fills on a stereo GATE + LOOP source in a POL bank at +2 (~170,000 voice stops, steals
  included): nothing left sounding once every key is up. So not a logic fault the model can show: what it lacks is
  concurrency between the note path and the sample task, Roland's own stops from the fills, and the reverse feeder's
  loop and end handling.
- Leading hypothesis: one channel of a stereo POL voice stays on the playing list while its partner left it, and the
  other channels hang on the stopping / waiting lists, which the allocator counts neither free nor playing (stereo and
  MIDI notes refused). The chromatic menu's OFF stops the whole pad through Roland's stop and frees those lists.
- Next: the recorder's format 2 (slots stuck on the stopping / waiting lists, POL voices without an owner, a one-time
  snapshot of the 12 slots and our tags the first time something hangs for a second).

### Diagnostics format 2 (commit 7f2ac93; for the stuck POL note)
- Per interval, besides format 1's: the most slots at once on Roland's stopping / waiting lists (7 / 8), the longest any
  slot stayed there (ms), the ticks with a lone channel (a playing slot whose voice's first channel isn't playing).
  The first time since power-on that a slot stays on 7 / 8 for a second, or a channel plays alone for a second: a
  snapshot of Roland's 12 voice slots (raw, 32 B each) and our 12 POL tags, with its tick. File 1,136 B.
- Space for it in the diagnostics build (owner's choices, 2026-12-09): the settings counters off (DIAG_SETTINGS=1
  builds them; run_tests.sh tests both ways), the forward card-read counter counts failures only, and two new code
  pieces: the effects driver's unreferenced functions at 0x0C0AA5F0..0x0C0AA793 (three, 420 B) and
  0x0C0AA7A8..0x0C0AA7BF (one, 24 B), read and proved like step 2's (no branch, load, pointer, fall-in; the dead-code
  proof now also checks position-independent calls: 108 in the image, none into them). Their pools lie after them,
  shared with live code, untouched; the function between them (0x0C0AA794) is live. DIAG_MOVES moves 232 B of
  existing code. The default build: the same file.

| Build (commit 7f2ac93) | MD5 | SHA-256 | Program bytes changed |
|---|---|---|---|
| default | `4e4747cf12902ff4139f872aff5d2548` | `eab8a03e8def74fc1b9e28782c0872f92815012dccaebe9995c5de69d5e1b279` (= baseline) | 16,799 |
| `DIAG=1` (identity 7f2ac93) | `bfee25c081f09dd41148261c21eeddb3` | `6c3f856ab26afea9612b37690c1fe1bc9bae825c593a406e78debbe547449e22` | 18,154 |

- Heap RAM in the diagnostics build: 3,696 of 4,096 B.
- To check on hardware: as before, plus reverse POL chords (8..12 notes, octave +2, a long stereo source, GATE and LOOP
  on) until a note sticks. Then, before anything else, press a mono pad of a non-chromatic bank (does it play? does the
  stuck note stop?); then free the unit as before (chromatic menu, CTRL 2 OFF) and leave 4 s of silence, so DIAG.BIN
  is written with the snapshot (nothing is written while anything sounds).

### Diagnostics: third hardware run (build 7f2ac93, format 2; owner, 2026-12-12)
- The stuck note did not happen. 120 s, 5 intervals, 61 s sounding: queue max 18, 86 passes with more than 16 waiting
  (reverse POL chords again), speed x channels max 36.8, 2,694 turn breaks, no card-read failure, no DIAG.BIN write
  failure.
- The new watch on a healthy run: no lone channel at all; slots on the stopping / waiting lists seen once (10 at
  once, in interval #3, gone within one tick: a mass stop passing through); no snapshot. So under the same heavy load
  Roland's lists empty within a tick and stereo voices keep both channels: the stuck state is not a routine
  transient, and the recorder will show it when it happens.

### Stuck POL note: Roland's voice bookkeeping, traced (read only; 2026-12-12)
Read in the official image, for the cause of the stuck note. Not found yet; what is established:
- Tasks: every note (press, release) and every block is made by the sample task. Interval #12 made 142 blocks, so
  the task was running: the releases either came and matched nothing, or the voice and its slots disagreed.
- Lists (0x0CCB7ABC + 8 n: head, count) are circular, linked at the tail (0x0C084394), unlinked by 0x0C084354. The
  tables at 0x0C0F4B1D.. are all {3, -1}: stop by pad 0x0C084400, steal 0x0C0846E0 and the one-voice stops walk list 3
  only. Slot +8 ("partner") is only ever written 0 in 1.07.
- A voice object is stopped only through its first-channel slot (+22 == 0): Roland's stop by pad, its one-voice stops
  (0x0C084B9C / 0x0C084C9C), its steal, and our chr_vstop all call 0x0C0940EC only there. A voice whose first-channel
  slot is not on list 3 cannot be stopped by any of them.
- The steal takes the first slot of the oldest note in the lowest velocity band (never the newest note), then every
  following slot in list order with the same note number (+28, counter 0x0C175310, one per allocation): it relies on a
  voice's slots being neighbours on list 3. Only play_pad's last loop (0x0C084B1A) puts slots on list 3.
- The allocator 0x0C084874 takes `channels` slots from the head of list 0 without looking at its count, while
  0x0C084634 counts list 8 (waiting for the hardware) as free. With one slot on list 0 a stereo voice gets that one
  slot twice: one slot, marked second channel (+22 = 1), its voice unreachable for every stop.
- A slot waits on list 8 (0x0C0845B8) while the busy flag of its index (0x0CCB7AAC) is set and its hardware bit
  (mask 0x0CCB7AA8) is still set; 0x0C084500 (7 -> 8) clears the bit at once when the flag is 0. The flag is set only
  while two of the per-voice gain ramps run (table 0x0C131C4C, default 0x0C092B74): the 128-step fade 0x0C09364C (a stop
  with how = 3, or player +82104 == 1) and the 1,536-step ramp 0x0C0937C4 (installed by 0x0C09382C / 0x0C09392C, the
  sample task's command 0x0C093E94). Stops with how 0 / 1 (ours and Roland's releases) install ramps that clear it
  (0x0C0934D0: 4,096 steps, 0x0C093550: 1,536). So list 0 can run short only in those windows: rare.
- The voice start 0x0C093FB8 returns 0 and starts nothing when the voice's player state (player +8) is neither 0 nor
  6 (6: stopped by 0x0C0940EC; 1: playing; 7: restart pending); play_pad ignores the result, moves the slots to list
  3 and lights the pad: a silent note that holds channels. A slot reused while its old voice object still plays gives
  exactly that ("pads don't respond").
- Roland's "restart at" 0x0C0941F4 waits, sleeping a tick per round in the sample task (0x0C08F938 -> 0x0C0ED4AC), until
  its voice's busy flag clears; rounds counted at 0x0C137900. A stop of a voice already stopped is counted at 0x0C1378FC.
- What the report fixes: CTRL 2 OFF ends the note through Roland's stop by pad, which needs a first-channel slot of
  the source on list 3. So the stuck voice had its first-channel slot there, its second gone (the recorder's one
  channel), and no key release matched its tag. Open: how the second slot left, and how the key was lost.
- The recorder's lone-channel rule (a second-channel slot without its first) does not see this state (a first without
  its second). To add: a snapshot when chromatic mode is switched off or changed while something sounds (the owner's
  way out), the 12 voice objects' pad and player states in the snapshot, Roland's two counters.
- Owner (2026-12-12): the stuck POL note is parked as an edge case (seen once: 8..12 reverse POL notes at octave +2 on
  a long stereo source, GATE and LOOP on; not reproduced in a later session). Known issue, cause open. The way out on
  the unit: SHIFT + TIME/BPM, CTRL 2 to OFF. If it comes back: the recorder additions listed above first (snapshot at
  chromatic off / change, voice and player states, Roland's two counters), then the report with its DIAG.BIN.
- The reference report (owner, 2026-12-12): no separate run on the baseline layout; the first N1 run's decoded
  DIAG.BIN of the full checklist is the reference for later test builds. (The second run holds the stuck note, the
  third has 5 intervals.) N1 changes placement only, so its numbers stand for the baseline's.

## N1: placement only (branch n1, off diagnostics at 69c29f8; step 0: investigation, nothing moved)
Base checked: same.sh -> same (E3b), host tests pass.

a. The candidates the tools still list, read:
   - code 0x0C0F11A0..0x0C0F11BF (32 B): seven 4..8-byte "return a constant" functions beside live ones of the same
     kind; referenced only by pool words in bdpool (ours), loaded only by bd764 / bd7c4 code (ours); after an rts/n.
     Provable with dead_code.
   - data 0x0C131BA8..0x0C131BCF (40 B): ten pointers to the bank letters "A".."J" (0x0C0F581C..0x0C0F582F, 2 B each),
     the table pointed to only from the debug dump's pool (0x0C08A134, ours). The letters are pointed to only by the
     table. Both provable with dead_data; the letters join dumpfmt (0x0C0F57F4..0x0C0F5830: 60 B). The 4 bytes at
     0x0C0F5830 are live (0x0C08A67C points to them), so dumpfmt and dumptxt stay two blocks.
   - data 0x0C12D220..0x0C12D2BF (160 B): a 40 B table and copies of the backup folder strings, pointed to only from
     bdpool / bdbc8 (ours); the backup code uses its own copies (0x0C12D2D0..). Provable with dead_data.
   - data 0x0C120D0B..0x0C120E11 (263 B): left out. Its only "pointer" is two bytes inside fxtab's tables that happen
     to read as an odd address; no object boundary there.
b. What can run before the card update check (the rule "nothing early moves into a new area", as a list):
   - the tick task (not gated by the start task's event 0x8000): tick_stub, then chop_tick up to its `if (!CURPAGE)`
     guard (a compare and a byte store); everything chop_tick calls runs past the guard;
   - the MIDI receive task (entry 0x0C0F2810: sets up, then waits for MIDI events, never for 0x8000): gate_stub ->
     chr_gate and what it calls;
   - any task opening a file, the updater possibly: isopen_stub -> chop_isopen;
   - the PAD_INFO save's table check (reval_stub -> chop_repoint): the save can run from the tick task's auto-save,
     which tick_stub calls before chop_tick's guard.
   - Not early: load_stub (the PAD_INFO load is a command of the sample task's command switch 0x0C08F518; the start
     task's post of it, 0x0C0F16B4, is only acted on by the sample task, which waits for 0x8000); the note path, card
     reads, fills and voice starts (sample task); copy / exchange / delete / MARK (file and sample tasks); pages (UI).
c. Call graph of our code (default build): UI task only 3,144 B (mute_page_event 532, chr_knob 392, pan_event 308,
   vari_event 216, chr_open 192, vari_display 188, vari_ev 148, chr_menu_ev 148, chop_confirm 136, chr_playmask 128,
   chr_menu 108, chr_used 92, pan_show 84, chr_padkey 80, pan_pos 72, chr_free 72, chr_holdget 64, pan_led 60,
   pan_open 52, mute_close 40, chr_off 32); the tick past its guard only: chop_valid 208. chr_playmask stays (Roland
   calls it through a patched literal: moving it changes a patch site). So ~3.2 KB may go into the data blocks.
d. Free today (default build): 4,516 B; largest pieces fxtab 2,148, dumptxt 500, aa5f0 420, be258 308, 192, 140 B.
e. Executing from the data blocks, what the build must change (none of it changes a byte of the image by itself):
   their region attributes r -> rx; their sections in the instruction allow-list's disassembly and in the
   changed-byte audit; the "NEW pieces keep their stock bytes" check skips pieces that hold sections; the pieces'
   dead_data proof stays (it is on the stock image and on what lies outside our areas, which N1 doesn't touch).
f. The diagnostics build on N1's layout: the UI code leaving the old areas frees ~3 KB there; the recorder (1,278 B)
   and its moves fit with room to spare.

### N1, step 1: built (commits 36450d6 .. 90f5127; untested on hardware)
- Small pieces added (step 0 a): f11a0 (code), dumpabc + tab131 (the bank letters and their table), bkstr. Free
  4,516 -> 4,768 B.
- The data pieces may hold code (rx), and FILL overwrites a data piece whole: dumptxt and fxtab, 0x00 where no code
  lies, so every byte of the effects tables is tested.
- The placement packer in build.py replaces DIAG_MOVES (DEVELOPMENT.md, "Placement"): compile, pack, link. The build
  checks the packer's layout against the linker's to the byte.
- N1's layout (REQUESTS), UI-task code only, 2,604 B:
  - into the dump's texts (500 of 500 B): chr_knob, chr_menu;
  - into the effects tables (2,104 of 2,148 B): mute_page_event, pan_event, vari_event, chr_open, chop_pend,
    chr_menu_ev, chr_page_refresh, chr_used, pan_show, chr_padkey, chr_holdget, mute_page_refresh, chr_off.
  - Areas emptied: chrd, led, mutea, chopm, chopw, polx1, chrs.
- Corrections to step 0:
  - c: four more functions are UI-only. chr_page_refresh, chop_pend, mute_show and mute_page_refresh are reached only
    from the refresh stub and the mute menu's events. The earlier graph counted a stub's branch into another stub's
    shared tail as a call.
  - c: what lies before a stub or a pinned function in its section can't move in the default build (the section's
    items follow one another). The first table (4794df2) moved six UI functions out of the vtable block. That shifted
    the fill stub (a patch site's value), chop_repoint and chr_page. c5d9a86 fixed it: the packer refuses such a move.
    Hence chop_valid, mute_show, pan_pos, chr_free, pan_open, mute_close, vari_display and vari_ev stay.
  - f: bd764_m stays pinned in diagnostics builds too. Unpinned, it started .polh (chop_isopen) at the new piece
    bd764; the earlier diagnostics builds had it there.
- New checks, each shown failing once:

  | Check | Shown failing by |
  |---|---|
  | object files = E3b's (src/tools/baseline.json) | -O1 added: extra.o |
  | pinned functions at E3b's addresses | pan_channels requested into aa5f0 |
  | patch sites = E3b's | fill stub swapped with chr_fillbrk: 0x0C09511C |
  | no early function in a new piece (both builds) | the diagnostics build before the bd764_m fix: chop_isopen |

  The first three apply to the default build. Also: a request that would shift a fixed item
  (REQUESTS: chop_valid -> fxtab).
- same.sh: "N1 unconfirmed (no baseline until the hardware OK)" with the default build's hash.

| Build (commit 90f5127) | MD5 | SHA-256 | Program bytes changed |
|---|---|---|---|
| N1 default | `79acd834f330405b8021777f4323e7ec` | `44a6a0d87104024ec009ff885e1e84e7ee480e796e7ce099a818f0638c6b5c55` | 16,845 |
| N1 `DIAG=1` (identity 90f5127) | `cb79c55b7f35f5347da460245f2206a1` | `c3fcbfdcffa178ad393edbd5b209479625a50b5aea038c1f41a8112cbef6a971` | 18,191 |

- Free per area, default build, E3b -> N1 (others unchanged): polx1_m 192 -> 492, chopw_m 12 -> 260, chrs_m 0 -> 92,
  led 12 -> 404, chopm_m 0 -> 204, chrd 48 -> 768, mutee_m 4 -> 52, muted_m 28 -> 336, pand_m 200 -> 492,
  dumptxt 500 -> 0, fxtab 2,148 -> 44. Total 4,768 B both.
- Largest free pieces:
  - E3b: 2,148, 500, 420, 308, 192, 160, 140, 128 B;
  - N1: 768 (chrd, 0x0C0CE0A0), 420 (aa5f0), 404 (led), 348 (0x0C0BD85C), 336 (0x0C0CF1B4), 308 (be258), 292
    (0x0C0CF378), 220 B.
  - The envelope's 700..1,000 B: chrd alone, or two of the others.
- The diagnostics build on N1: the recorder (1,280 B) fits. The packer moves 3 functions of ours, 252 B: vari_ev and
  chop_reset into polt, chop_fits into be404. Nothing goes into a data piece. Free after: 3,388 B (largest 768, 492,
  480, 420, 404 B). Heap RAM: 3,696 of 4,096 B.

#### N1 hardware checklist (for the owner; the result goes here)
Keep a backup of the card and the E3b file at hand.

On the N1 default build (out/n1/sp404sx_up.bin):
1. Boot. The version screen is unchanged. An update file is still taken: put E3b's file on the card and install it,
   then N1's again.
2. A full regression as for poly's A0:
   - varispeed (CTRL 3, PTN);
   - the chromatic menu and keys (MON and POL);
   - mute groups and the mute menu;
   - pan;
   - chop mode (chop, re-slice, off);
   - settings saved and loaded across a power cycle;
   - copy / exchange / delete;
   - a pattern;
   - resampling.
   Most of the moved code is the menus' event and display code (the mute menu, the chromatic menu and knob, pan's
   page, the varispeed page): open each menu, turn its knobs, change and leave.
3. Every effect against E3b: the five effect buttons and MFX 1..24, each with its three knobs across their range. This
   is the test of the effects tables block.
4. The dump's texts block: nothing to test there beyond the chromatic knob and menu, which now run from it.

On the N1 DIAG=1 build (out/n1-diag/sp404sx_up.bin, identity 90f5127):
5. The diagnostics checklist: one test per interval, at least 4 s of silence between. Its decoded DIAG.BIN is the
   reference report for every later test build.
6. By ear: the same as the default build.

If an effect sounds wrong, stop and note which one and how. The fallback is N1b: the same build without the effects
tables block. If the stuck reverse POL note happens (a known issue, not N1's), note it and carry on.

#### N1 on hardware: the default build (owner, 2026-12-14)
- Everything works: boot, the update file, the regression, every effect. N1 is the default build's baseline now
  (same.sh: SHA-256 44a6a0d87104024e...).
- One observation, not N1's: a loop sample with varispeed on PTN speeds up and slows down while MARK edits its
  points. Moving a mark re-estimates the sample's original BPM from the marked length, and PTN follows it (the v2.00
  decision "PTN and mark edits", unchanged; N1 moved no varispeed arithmetic, its object files are E3b's).
- The N1 DIAG=1 run (build 90f5127, format 2; owner, 2026-12-14): THE REFERENCE REPORT for later test builds.
  - 268 s since power-on, 13 intervals, 112.1 s sounding, written 9 times, no write failure.
  - Load: 1,971 blocks, 1,833 passes; queue max 9 (interval #2: 11 voices, speed x channels 57.28, the run's heaviest);
    467 passes with more than 1 waiting, 68 with more than 4, none with more than 16; 709 turn breaks.
  - Rare paths: no card-read failure (forward, reverse, POL cache); 13 POL notes restarted at their own pitch.
  - Voices: no slot on the stopping / waiting lists, no lone channel, no snapshot.
  - Interval #13 (24 blocks, 0.0 s): a sound shorter than one 100 ms tick. Blocks open an interval when a voice
    exists, but sounding time counts only the ticks that see something playing.

## N2: the settings table (branch n2, off main at dcfdbbd; step 0: investigation, no code change)
Base checked: same.sh -> same (N1), host tests pass.

Decision (owner, 2026-12-14), replacing decision 3 of 2026-12-05 (one new settings file, older cards migrated): the
settings stay in their separate files. N2 is the table and its engine only; the files keep their names, formats and
sizes, and what N2 writes must be byte for byte what N1 writes. Why: nearly all the benefit is in the table. One
file would cost more code (every old reader kept for the import, a new format on top; the writers it removes are
~210 B), freeze what v2.30 sees at the day of the upgrade, leave a stale CHOP.BIN that v2.30's own check accepts
(size, magic, checksum and fingerprint all pass on a file this code wrote), and put every setting behind one write.

a. Today's paths, side by side (the spec the engine must reproduce).
   - Load: the tick that finds vari_need_load set (it starts at 1: the first tick past the UI guard; load_stub
     sets 2 after Roland's PAD_INFO load) reads VARISPD, CHROMA, MUTEGRP, PAN in that order, CHOP.BIN last and only
     after Roland's own load. A load never writes and leaves every table "unchanged".

     | File | Invalid when | Then | Per value |
     |---|---|---|---|
     | VARISPD | missing, short, other magic | all 0 | not range-checked; a pad whose fingerprint differs takes the speed of the first other pad stored with that fingerprint, else 0 (resync) |
     | CHROMA | missing, short, other magic | all 0 | a bank goes off (source = 0; its channel, mode, fingerprint bytes stay) if the source is out of range or not in its bank, channel > 15, octave > 4, mode > 15, or another fingerprint (chr_check) |
     | MUTEGRP, PAN | missing, short, other magic | all 0 | 0 if outside 0..10 / -50..+50, the pad is empty, or another fingerprint |
     | CHOP | missing, short, other magic, checksum | no slot | chop_valid (chop's own) |

   - Every tick after that, in this order: group and pan of a pad go to 0 if its fingerprint differs from the one
     varispeed last saw; speed follows the sample (resync); chr_check; then the files due, in the order VARISPD,
     CHROMA, MUTEGRP, PAN, and CHOP.BIN after them. A file is due 1 s after its table last changed, with the card
     ready (10 ticks; CHOP.BIN 8 ticks after a bank was just chopped, so it is written first).
   - Copy / exchange (Roland's workers, vari_xop): speed, group and pan are read before the job and written after
     it, to the destination (both pads on exchange); the speed's fingerprint is set at once.
   - A chopped bank: chop_tabs reads or writes the three values of its pads (the pads' own / the slices').
   - Corners where the paths differ (all kept in N2 unless decided otherwise below):
     1. speed follows a sample by fingerprint; group and pan only reset (they move through copy / exchange only);
     2. speed is not range-checked at a load; group and pan are;
     3. an empty pad keeps a stored speed; a group or pan on an empty pad loads as 0;
     4. MUTEGRP / PAN take the fingerprints at the save; VARISPD and CHROMA keep theirs in the table;
     5. a chromatic bank turned off by chr_check keeps its other three bytes;
     6. VARISPD clears its timer after the write, the other three before it. A change made by the UI task while
        VARISPD is being written is therefore not written until the next change (the others write it a second
        later). Not visible in a single-threaded host test.
b. The table and the engine (prototyped outside the repo to measure it; not tested for behaviour yet).
   - One row per file, 24 B: path, the table in RAM (it starts with its magic), its unsaved-change timer, magic,
     the bytes saved from the table, the stride of its per-pad values (0: not per pad), and a range lo..hi
     (lo < hi: the file ends with the fingerprints taken at the save, and a value out of range or on another
     sample loads as 0). Four rows: VARISPD, CHROMA, MUTEGRP, PAN (the order of loads and saves).
   - The engine: st_file (one row's file read and checked as its row says, or written), the tick (the load of every
     row; else the resets, resync, chr_check, and every row that is due), copy / exchange over the per-pad rows.
     chop_tabs loops over the per-pad rows. Gone: vari_tick, vari_save, vari_xset, chr_load, chr_save, chr_tick,
     tab_load, tab_save.
   - Stays feature code: resync (corner 1), chr_check, pad_fp, chop's shadow and CHOP.BIN's load and save (it loads
     only after Roland's own load, carries a checksum, is due by checksum and has the early write: as a row it would
     need four flags of its own for three lines of chop_tick).
   - A new per-pad setting afterwards (the envelope's attack and release as the example): a row and a path string
     per file (24 + ~34 B), its RAM table, and its index in the per-pad list; the engine's code doesn't grow. By
     hand today it would be ~150 B per setting (load, save, reset, copy / exchange, chop's shadow). One thing it
     does not solve: CHOP.BIN stores 3 values per pad (real / cur [3][12]); a 4th changes CHOP.BIN's layout, which
     is the envelope brief's question.
c. Size, measured on the prototype with the build's flags (default and DIAG=1 alike):

   | | Today | Prototype |
   |---|---|---|
   | vari_tick, vari_save, vari_xset, chr_load, chr_save, chr_tick, tab_load, tab_save | 896 | 0 |
   | mute_tick (the tick) | 312 | 292 |
   | vari_xop | 272 | 284 |
   | chop_tabs | 116 | 120 |
   | st_file | 0 | 268 |
   | the table | 0 | 96 |
   | **net** | | **-536 B** |

   Settings code without chop: 2,104 -> ~1,570 B. RAM: unchanged (the same tables).
d. "Byte-identical files" on the host: a new test with a mock card that holds all five files and logs every create
   and write (tick number, path, bytes). Scenarios: no files; valid files; each file missing / short / wrong magic /
   out-of-range values / other fingerprints; a change of each setting; changes of several in one tick; copy,
   exchange, a failed job; delete and record over (a fingerprint change); a sample moved to another pad; a chopped
   bank (chop, slice values, off); PAD_INFO reloaded; card not ready; a failing create. The log today's code
   produces is recorded first (a golden file); the engine must reproduce it line for line. The existing tests that
   call vari_tick / chr_tick / tab_load directly move to the tick entry.
e. The build.
   - Functions gone or changed in size sit before fixed items in two sections: mute_tick (-20) before chr_rseek
     (audio path) in chrw; chop_tabs, chr_load, chr_tick, tab_save, vari_xset before the POL glue, the stubs and
     the early functions in the vtable block. Left alone, those would shift.
   - Proposed: in the default build the link script anchors every fixed item at its baseline address
     (`. = offset;` before it: a gap if what precedes it shrank, a link error if it grew). The fixed items' addresses
     go into src/tools/baseline.json, rewritten from N1 (object hashes dropped: the source changes).
   - With every stub, early function and audio function anchored (as in N1), N2 changes no byte outside our own
     areas against N1: all 57 patch sites keep their values. The price is gaps inside sections: ~20 B in chrw and
     ~360 B in the vtable block (116, 108, 80, 48, 4 B; chop_tabs takes chr_load's place), usable again once the
     packer learns to fill gaps. The alternative (only the audio path anchored) leaves ~140 B of gaps and frees
     ~240 B at the vtable block's end, but stubs and early functions shift inside their areas and patch sites change
     value, as in every feature build before N1.
   - st_file (268 B) and vari_xop (284 B, no longer fits chopv's 272) get places from the packer.
   - Check: the pinned audio functions' bytes in the linked image equal N1's (the tables they address don't move).
f. The diagnostics build: fits (the same -536 B). The settings counters count the same events: VARISPD's write is
   counted by file_io like the others (done / failed), a missing or invalid VARISPD / CHROMA by st_file.

### N2, step 1: built (commits f385050 .. 73bfae8; untested on hardware)
Owner's choices after step 0 (2026-12-14): VARISPD.BIN's timer restarts before the write, like the others' (corner 6
unified: a change made during the write is no longer lost; no host test sees a difference); every fixed item
anchored at its N1 address.
- test_store (f385050): one session on the model card (now src/tests/mock_card.h, shared with test_chop), every file
  written logged with its tick and a hash of its bytes, every table after each step; run_tests.sh diffs the log with
  store_expected.txt, written by N1's code. Shown failing once (a save one tick early). Every later commit: the same
  log.
- The baseline is N1 (16c4713): src/tools/baseline.json holds the start of 26 fixed items (stub sections, the audio
  path, chr_playmask, the early functions), the 14 pinned functions, the 57 patch sites and a SHA-256 of each of the 10
  audio functions' bytes (their literal pools included). In the default build the packer puts an anchor
  (". = offset;") before each fixed item. Shown: chr_vratio moved -> "audio path not as in the baseline: vari_fill";
  chop_valid moved out of the vtable block without anchors -> chop_repoint and chr_page away; with them -> passes, a
  gap.
- The engine (3d912da, fc6c5ac, 5f4f1eb): st_rows (VARISPD, CHROMA, MUTEGRP, PAN, 24 B each), st_file, st_tick (the
  one settings tick), st_xop (copy / exchange over the per-pad rows), chop_tabs over the same rows. Gone: vari_tick,
  vari_save, vari_xset, chr_load, chr_save, chr_tick, tab_load, tab_save, and the recorder's diag_wr / DIAG_WR /
  DIAG_SET_IF. Corners 1..5 kept as they were. Tests that called the old functions call st_tick / st_file.
- The build on the way: a PLACEMENT naming a function no object has stops it; a data item may go into a code section
  (the instruction check skips its extent). The packer's places for the new code are written into PLACEMENT
  (fdb251b), so the layout tested is the committed one.
- Size: the settings code 508 B smaller (code + read-only data 15,479 -> 14,971 B; DIAG=1 alike). RAM unchanged.
- N2 against N1: 3,537 bytes differ, all inside our areas; every patch site, pinned function and audio byte as in N1.

| Build (commit 73bfae8) | MD5 | SHA-256 | Program bytes changed |
|---|---|---|---|
| N2 default | `e94ff321ed588e12dea7fead0712dbbf` | `d3287bf491086076aff283e27f162aa330bb7e6a27b3c67f3b2063d60073c516` | 16,963 |
| N2 `DIAG=1` (identity 73bfae8) | `1602100401b8cf4039697af9fc8e409d` | `26b02e477de472a3d546dcdd33c25b3c9dbec175f0005305a90ef6463d899c80` | 17,742 |

- Free, default build: 4,552 B (N1: 4,768), plus 724 B of gaps the anchors leave inside sections (312 B where
  mute_tick was in chrw before chr_rseek, the rest in the vtable block where chr_load, chr_tick, tab_save, vari_xset
  and chop_knob were): 5,276 B in all. Largest free pieces: 768, 420, 404, 336, 308, 288, 248, 220 B (N1: 768, 420,
  404, 348, 336, 308, 292, 220). The gaps are usable once the packer learns to fill them, or by unpinning.
- The diagnostics build on N2: fits (no anchors there); the packer moves vari_ev and chop_fits for the recorder.
  Free 3,896 B. Heap RAM 3,696 of 4,096 B, as before.
- same.sh: "unconfirmed" with N2's hash until the hardware OK.

#### N2 hardware checklist (for the owner; the result goes here)
Keep a backup of the card, and N1's file (out/n1/sp404sx_up.bin) at hand.

On the N2 default build (out/n2/sp404sx_up.bin):
1. Install it on a card set up on N1 (speeds, mute groups, pans, a chromatic bank in MON and one in POL, a chopped
   bank): every setting as it was.
2. Change some of each; power cycle: as set.
3. Copy / exchange / delete / record over a pad with a speed, a group and a pan: as on N1.
4. A chopped bank: chop, re-slice, change a slice's speed / group / pan, power cycle, chop off.
5. A card with no settings files: everything at default; each file appears after its first change.
6. The card back in N1: the settings as N2 left them, changes included. Then N2 again.
7. The regression as for N1: varispeed (CTRL 3, PTN), the chromatic menu and keys (MON and POL), mute groups, pan,
   chop mode, copy / exchange / delete, a pattern, resampling.
8. The file comparison, once on N1 and once on N2, each time starting from the same card backup. Use pads that
   hold samples on your card (the same pads both times) and an empty pad for the copy:
   1. restore the card backup; install the build; boot;
   2. pad A1: TIME/BPM page, CTRL 3 fully right (PTN); pad A2: CTRL 3 fully left (OFF);
   3. pad A1: SHIFT + MARK, CTRL 1 to `M 3`; pad A2: `M10`;
   4. pad A1: SHIFT + START/END/LEVEL, CTRL 3 fully left (`L50`); pad A3: fully right (`R50`);
   5. pad B1: SHIFT + TIME/BPM (chromatic): CTRL 2 to `POL`, CTRL 3 octave fully right (+2);
   6. copy pad A1 onto the empty pad;
   7. exchange pads A2 and A3;
   8. pad C1: SHIFT + MARK, CTRL 2 `EqL`, CTRL 3 `C 4`, REC; then slice C2: CTRL 3 fully right (PTN);
   9. wait 5 s; power cycle; wait 5 s; power off;
   10. copy VARISPD.BIN, CHROMA.BIN, MUTEGRP.BIN, PAN.BIN and CHOP.BIN from /ROLAND/SP-404SX/SMPL/ off the card.
   Send me both sets: they should be equal, byte for byte.

On the N2 DIAG=1 build (out/n2-diag/sp404sx_up.bin, identity 73bfae8):
9. The diagnostics checklist (one test per interval, at least 4 s of silence between); compare its report with N1's
   reference.
10. By ear: the same as the default build.

If a setting is lost or wrong, stop and note which and how; N1 is the fallback.

#### N2 on hardware: the default build (owner, 2026-12-17)
- "All seems good": the default build's checklist (items 1..7). N2 is the default build's baseline now (same.sh:
  SHA-256 d3287bf491086076...). src/tools/baseline.json stays as written from N1: N2 keeps every fixed item, patch
  site and audio byte of it.
- The file comparison (item 8): skipped (owner's call); the host test (test_store) stands for it.
- The N2 DIAG=1 run (build 73bfae8, format 2; owner): 99 s, 6 intervals, 60.2 s sounding, written 4 times. A light run:
  one voice at a time (queue max 1, speed x channels max 1.47), 38 turn breaks. No card-read failure, no DIAG.BIN
  write failure, no slot stuck, no lone channel, no snapshot. Not a test under the reference's load (N1's: 11
  voices, queue max 9); N2 leaves the audio path's bytes as N1's (checked by the build) and its settings code runs in
  the tick, so N1's reference stands.

## N3: the dispatchers (branch n3, off main at 2d39bd9; step 0: investigation, no code change)
Base checked: same.sh -> same (N2), host tests pass.

Decisions (owner, 2026-12-17, on my recommendations): the plan's N3 split in two, N3 = the dispatchers (UI and tick
hook points; the audio path's bytes stay N2's), N3b = the voice table (it rewrites vari_fill, pan_fill and the POL
glue's chr_pv indexing: another kind of proof); scope: the chained hook points and the page entries beside them; the
note path's single-feature hooks stay; size: not larger than today, else stop at step 0.

a. The hook points in scope, as they are:

   | Hook point | Today | Shape |
   |---|---|---|
   | TIME/BPM event (ev_stub) | pan_event -> vari_ev (chromatic: SHIFT + TIME/BPM, its menu, keys) -> vari_event | a chain: each returns 1 (taken) or 0 (Roland's), or calls the next |
   | TIME/BPM display (disp_stub) | vari_display asks chr_menu first | a two-line chain inside one function |
   | TIME/BPM enter / refresh (pan stubs) | pan_led: Roland's, then the pan menu's LEDs | one feature |
   | Play page event (pev_stub) | mute_page_event (the mute group / chop menu) -> chr_page_event -> Roland's | a chain (the menu takes an event by returning 0 without calling Roland's) |
   | Play page refresh (pref_stub) | mute_page_refresh -> chr_page_refresh -> Roland's, then the mute menu redrawn | a chain with a step after it |
   | Play page enter (pen_stub) | chr_page_enter: Roland's, then chromatic's, pan's and the mute menu's state reset | one function, three features' state |
   | Tick (tick_stub) | chop_tick (early, pinned): the guard, RAM clear, chop's load preparation, st_tick, CHOP.BIN, chop's work | chop's code runs before and after the settings tick |
   | Copy / exchange (xcopy / xexch stubs) | chop_xop: refuses, or wraps the job (a slice copied: its file, two passes) around st_xop | chop wraps the settings code |

   Only three are plain chains (TIME/BPM event, play page event, play page refresh). The tick and copy / exchange
   are wrappers by nature (chop mode's work is around the settings', not before it), the display and the play page
   enter are one function each.
b. The dispatchers (prototyped outside the repo): tb_event (pan, chromatic, varispeed; each returns 1, 0 or NEXT),
   play_event (the menu: taken or not; chromatic's want / show; Roland's), play_refresh (Roland's, C.ON, the mute
   menu). Adding a feature to one of them afterwards: one line, plus its handler returning NEXT for what isn't its.
d. Size, measured with the build's flags: tb_event +60, play_event +56, play_refresh +48; the features lose their
   chain calls: pan_event -16, vari_ev -12, mute_page_event -28, chr_page_event -20, mute_page_refresh -48 (gone),
   chr_page_refresh -12. Net **+28 B** (default and DIAG=1 alike). With tail calls allowed in them: +40 B (each tail
   call copies an epilogue: why the size flags turn them off). The display and the play page enter as dispatchers
   would only add more.
   What they would buy, from the plan's "How each feature lands": of the eight features, only MFX on the effect
   buttons joins an existing chained hook point (the play page event). The envelope joins the fill (audio path, N3b /
   its own brief); every other feature brings new hook points (the pattern pages, the resampling page, the backup
   and recorder filters), which get their own entry anyway (the two resampling features share one page: a dispatcher
   there from the start).
c, e, f not done: stopped here by the size rule.
- Decision (owner, 2026-12-17, on my recommendation): no N3 build. A chain becomes a dispatcher in the brief of the
  feature that joins it (the play page event with the MFX buttons). Next: N3b, the voice table.
- Decision (owner, 2026-12-17, on my recommendation): no N3b (the voice table) either. Each per-voice table keeps
  itself in step on its own (vari_vs and pan_gl notice a new note or a loop restart by the feeder's cursor in the
  fill; chr_pv is set at a fresh voice start; chr_vpos by the reverse seek), and the envelope's level and phase fit
  the same way, as one more 12-entry table set at a fresh voice start. One record per voice would rewrite vari_fill,
  pan_fill and the POL glue without enabling anything; revisit it only when a feature needs several per-voice fields
  to move together. The neutral builds end here (N1, N2); next: the features, Backups first.

## Backups (branch backups, off main at 75d9e97; step 0: investigation, no code change)
Base checked: same.sh -> same (N2), host tests pass. Owner's choices (2026-12-17): a backup with no settings files
loads as defaults; a change not yet written is written before Backup Save; DIAG.BIN stays out of backups.
Traced in the official image (the earlier BACKUP_FEASIBILITY note was never in the repo).

a. Roland's backup, as it is:
   - A backup is not a copied folder: Backup Save packs the files into container files /BKUP/BKUP<slot>/BKUP<nn>.bin
     (0x0C0F49D0 "%s/BKUP%02d.bin", slots "/BKUP/BKUP%1X"); each entry carries the file's full path and its bytes,
     the container ends in a 16-byte tag (XOR 0xFF: "ROLANDSYNARCNEXT" / "...CEND").
   - Save 0x0C08135C (called through the literal 0x0C0C182C, loaded only at 0x0C0C160E, by the backup page's step
     0x0C0C157C: UI task): the file list (0x0C081174: SMPL and PTN scanned, a file kept if the name filter passes,
     subfolders skipped, full paths + sizes into 0x0C164FD4), their total against the card's free space
     (0x0C0D2E44; too little: -1), /BKUP and the slot's folder made (0x0C0D28A8), the slot emptied, then packed. The
     page deletes the old slot first (0x0C0825CC).
   - Load 0x0C0821DC (literal 0x0C0C121C, loaded only at 0x0C0C11C0, page step 0x0C0C0FEC: UI task) -> the
     extractor 0x0C081A50: the backup's containers checked (tag), a space check (0x0C081950: the files there now,
     through the same scanner and filter, will make room), then **/ROLAND/SP-404SX/SMPL and PTN deleted whole**
     (0x0C0818F4 -> 0x0C082790: every file and subfolder, unfiltered, then the folder) and made again, then every
     entry written to "/" + its stored path (R_CREATE + write; no filter on the way back).
   - Delete 0x0C0825CC: the slot's folder deleted whole. Factory restore (0x0C082414, FCTRY%02d.bin) goes through
     the same extractor.
   - Around Save and Load the page turns the tick loop off (0x0C0EF4AC) and back on (0x0C0EF4BC): our tick (and
     Roland's PAD_INFO auto-save) don't run during them.
b. The filter 0x0C08104C (one caller: the scanner, 0x0C081254; used by Save and by Load's space check only): passes
   PAD_INFO.BIN and STPINFO.BIN (strcmp through its own literal 0x0C081138 = 0x0C0F2F4C, the only word in the image
   with that value, loaded only at 0x0C081052 / 0x0C081062), 12-character "PTN*.BIN" / ".bin", and 12-character
   names starting A..J ending .WAV / .wav / .AIF / .aif. Our names (VARISPD.BIN 11, CHROMA.BIN 10, MUTEGRP.BIN 11,
   PAN.BIN 7, CHOP.BIN 8 characters) pass nothing.
c. So today: Backup Save leaves the five files out; Backup Load deletes them with the SMPL folder (every setting
   lost: the tick then finds no files and starts at defaults); Backup Delete: not concerned. A backup holds Roland's
   files only, so after a Load nothing of ours comes back.
d. The design: three literal hooks, UI task only, nothing early.
   - bk_stub at 0x0C081138 (the filter's strcmp): bk_name(name, ref, strcmp): our five names compare equal (the
     filter passes them as it passes PAD_INFO.BIN); anything else as Roland's strcmp. The names: st_rows' paths and
     chop's, after "/ROLAND/SP-404SX/SMPL/" (no second list: a later row is in backups by itself). With them in the
     list, Save packs them, Load's space check counts them, and Load writes them back from the backup's paths.
   - bks_stub at 0x0C0C182C (Save) and bkl_stub at 0x0C0C121C (Load): bk_job runs one tick of ours (chop_tick with
     ms = 1000: the 1 s wait counted as over, so every file with a change is written, CHOP.BIN included) before
     Roland's job. The tick loop is off by then, so nothing runs beside it. Before Load it also leaves nothing pending
     that the tick could write into the restored folder when it resumes.
   - A backup with no settings files (stock, v2.30, older): Load deletes ours with the folder and writes none back:
     every setting at default (choice 1), with no code of ours. DIAG.BIN is in /ROLAND/SP-404SX, outside SMPL: never
     scanned, never deleted (choice 3).
   - Compatibility: a backup made with this build, loaded on stock, writes our files into SMPL (stock ignores them;
     v2.30 reads the four it knows and CHOP.BIN, in the formats it wrote them: its settings come back too).
   - Open: whether Roland reloads PAD_INFO after a Load (our load_stub then re-reads the restored files). Not proven
     from the code (the page's after-load calls go to the sequencer's objects); the hardware checklist shows it (the
     settings as saved without a power cycle). If not, bkl_stub sets vari_need_load = 2 after the job (a few bytes).
e. Chop mode: Save holds PAD_INFO.BIN and CHOP.BIN as written together (bk_job writes CHOP.BIN first if it changed);
   Load restores both, and the reload places the slices as at power-on. Roland closes every pad's buffer before the
   folder is deleted (its own pads' files are open too); the slices' buffers are Roland's buffers: to confirm on
   hardware (a chopped bank in the checklist).
f. Size (prototype, the build's flags): bk_name 80 B, bk_job 44 B; three ENTRY stubs and their literals ~48 B:
   ~170 B. No RAM. Three new HOOKS rows (literal; stock values and loads as above; UI task). Host tests first: the
   filter modelled with bk_name as its strcmp (our five names pass, Roland's names as before, DIAG.BIN and near
   misses don't); bk_job on the model card (a pending change written before the job, CHOP.BIN first, nothing when
   nothing is pending, nothing while a load is pending). Not testable on the host: Roland's packing, the folder
   deletion, the page and the tick loop: the hardware checklist.
g. The diagnostics build: fits (free 3,896 B).

### Backups, test build A (commits e1306c1 .. bd1a2e7; untested on hardware)
- feat/backup.c: bk_name (the backup filter's strcmp: our five files compare equal; 80 B) and bk_job (one tick of ours
  with the 1 s wait counted as over, before Save / Load; 44 B). Three literal hooks (bk_stub 0x0C081138, bks_stub
  0x0C0C182C, bkl_stub 0x0C0C121C), stubs in led; each row shown refusing a wrong image. test_backup: written first,
  shown failing, then passing.
- Found while testing: with every timer due at once, the tick writes the settings files, then CHOP.BIN (the normal
  tick writes CHOP.BIN first after a chop only because its timer starts earlier). Kept (the window is a few ms, right
  after a chop); stated in the code.
- The patch-site check holds N2's 57 sites to their values and lists the new ones (into the baseline after the
  hardware OK). Build A against N2: 185 bytes differ, all inside our areas or at the three new sites.
- Not settled from the code: whether Roland reloads PAD_INFO after a Load (our load hook then re-reads the restored
  files). The checklist shows it. A forced reload after Load was rejected: run before Roland's reload, chop's check
  would turn a restored chopped bank off and write that.

| Build (commit bd1a2e7) | MD5 | SHA-256 | Program bytes changed |
|---|---|---|---|
| Backups A default | `10cfa990d81da9b9896e941a6dd4eaad` | `0abffb69b39e37030a43ae337d6c86dfff84a6bf3bf4f5209a0d7d810fbc5119` | 17,148 |
| Backups A `DIAG=1` (identity bd1a2e7) | `80d8fb750c0d0b4fb60c0dd144a708ae` | `536bea032822e11e15e753d223e96208a69184c1bd2467d9eaa83fd4a2f9658c` | 17,916 |

- Free, default build: 4,368 B (N2: 4,552) plus 724 B of gaps; largest pieces 768, 420, 344, 336, 308 B.

#### Backups hardware checklist (for the owner; the result goes here)
First copy the whole card to a computer; keep N2's file (out/n2/sp404sx_up.bin) at hand. On build A
(out/backups-a/sp404sx_up.bin):
1. Set speeds, mute groups, pans, a chromatic bank (MON and one POL) and a chopped bank. Backup Save to a free slot.
2. Change every one of those settings and delete a sample. Backup Load that slot: the samples and every setting as
   saved, the chopped bank chopped, **without a power cycle** (if the settings only come back after one, tell me:
   that is the open point).
3. Load a backup made before this build (on N2 or v2.30; it has no settings files): samples as saved, every setting
   at default, nothing odd.
4. Change a setting and start Backup Save within a second: Load that backup later: the change is in it.
5. Backup Delete a slot: gone, as on stock.
6. Backup Save with the card nearly full: Roland's message, as on stock; the card unharmed.
7. On N2 (or v2.30), load a backup made with build A: works as today (v2.30 also gets its settings back).
8. The regression as for N2 (varispeed, chromatic MON / POL, mute, pan, chop, copy / exchange / delete, a pattern,
   resampling).
On the DIAG=1 build (out/backups-a-diag/sp404sx_up.bin, identity bd1a2e7): the diagnostics checklist, with a load
test this time (POL chords), against N1's reference report.
If a backup or a setting comes out wrong, stop and note which; N2 is the fallback, and the card copy.

#### Backups on hardware: test build A (owner, 2026-12-17)
- "Backup seems fine": the checklist's backup items pass. After a Backup Load the settings came back at once, without
  a power cycle: Roland reloads PAD_INFO after a Load (the open point of step 0, settled), and load_stub re-reads the
  restored files.
- The DIAG=1 run: skipped (owner's call).
- Build A is the default build's baseline (same.sh: 0abffb69b39e3703...). src/tools/baseline.json gains the three
  backup patch sites and the stub section's address (.text.bkstubs), so later builds keep them.

## Chromatic notes in patterns (branch ptnkeys, off main at 99f52c9; step 0: investigation, no code change)
Base checked: same.sh -> same (Backups A), host tests pass. Owner's choices (2026-12-17): a recorded key is resolved
when the pattern plays (the bank's source and octave then; bank off: the pads themselves); MIDI notes are recorded
only when they fall on the bank's 12 keys (a spare field for any note: to look for, a follow-up); pattern and live
notes as stock treats a pad (a note is its pitch, owned by its latest trigger).
Traced in the official image.

a. Recording.
   - A pattern's note is MIDI-like: a note number and a channel value. 0x0C0F1610(channel, note) maps it to a pad:
     channel 0, notes 47..106 -> pads 0..59; channel 1, 47..106 -> pads 60..119; anything else -1 (no pad).
   - The recorder is fed by Roland's note handler 0x0C089330 itself (calls at 0x0C0893EC / 0x0C08942C, and seven
     other places) through the tap 0x0C0B9E60(event): kind 3 (MIDI) and 6 (panel) are converted (0x0C0B9CD4) and,
     while recording (0x0C13B280 == 1), given to 0x0C0B9248, which keeps an event only if the filter 0x0C0B8D2C says
     1: the note mapped to a pad, and Roland's "has a sample" test 0x0C0903D4 through the filter's own literal
     0x0C0B8E84 (the only load: 0x0C0B8D5C).
   - So today: on the pattern record page chromatic keys are not chromatic at all (chr_page() is 0 there: the pads
     play as stock), a key on an empty pad is not recorded (no sample), a key with a sample is recorded as its pad,
     and a MIDI note on a chromatic bank's channel never reaches the recorder (chr_note takes it before Roland's
     handler).
b. Playback. The engine 0x0C0B2F78(event): a note off (byte 4 >= 128) is forwarded only if the pad's GATE is on
   (R_GET(38, pad) through its own literal 0x0C0B31A8, the only load 0x0C0B2FA0); note ons always. The forwarder
   0x0C0BBC28 makes a note event of kind 2, which comes through the note handler (our chr_note sees it) to Roland's
   play request (chr_request: kind 2 is not resolved as a key today) and release (chr_release).
c. MON / POL. With a pattern's key resolved like a panel key (chr_keydown: the bank's key state, the pending pitch;
   chr_play tags the voice with the key pad + 1), the pattern's note and the live key of the same pad are the same
   note with the same owner, as one pad is on stock: the later trigger restarts it and either release stops it
   (GATE on). Different pitches: independent in POL, newest wins in MON. No new owner value is needed.
d. The design.
   - chr_note brackets Roland's handler for kind-2 events (a flag, as chr_st.sub for SUB PAD): inside it, keys are
     resolved whatever page is shown (chr_ok), so chr_request, chr_play and chr_release treat the pattern's note as
     the key it is. chr_request takes kind 2 for keys.
   - The pattern record page counts as a page where keys play (chr_page), so what is recorded is what is heard.
   - Two literal hooks: the recorder filter's "has a sample" (0x0C0B8E84): a key of a chromatic bank counts as
     having one; the engine's GATE lookup (0x0C0B31A8): a key answers with its source's GATE (as HOLD's lookup does,
     but whatever the page).
   - MIDI: chr_note, for a note of a chromatic bank's channel that is one of its 12 keys, also gives the recorder's
     tap 0x0C0B9E60 a MIDI event of that key's pad (a call to Roland's tap, not a hook).
   - Nothing in the pattern but Roland's own events (the key pads): stock and v2.30 play such a pattern as pads.
   - Estimate: ~200..250 B, one byte of state, two new patch sites. Runs in the note handler's task and the
     sequencer engine's (reads tables only there).
e. Still to settle in step 1 (trace or hardware): whether the engine or the note handler drops a kind-2 note on of an
   empty pad before chr_request sees it; the converter's handling of the panel event on the record page; which pages
   a pattern can play under (keys are resolved on all); HOLD and pattern notes; a bank both chopped and in a pattern.
f. For the follow-up question "any MIDI note": the channel value is the spare field. Stock's map gives no pad for a
   channel above 1 or a note outside 47..106, and playback then drops the event. A note of any pitch could be stored
   as (note, a channel value of ours). Not proven: that stock's playback, quantize and pattern edits ignore such
   events cleanly; needs its own trace and a stock hardware test before anything is built on it.

### Chromatic notes in patterns, step 1: the panel keys (commit 4bdaed2; untested on hardware)
- Traces asked for with step 1:
  - Roland's note handler 0x0C089330 maps a kind-2 note to its pad and calls 0x0C0892AC(kind, pad, velocity): the
    release request at velocity 0, else the play request, with no sample test before our hook (an empty key pad
    reaches chr_request).
  - Correction to step 0 a: the recorder's tap 0x0C0B9E60 is called by the note handler only for SUB PAD (0x0C0893EC /
    0x0C08942C); presses and MIDI notes are tapped where they are made (the pad scan: 0x0C0F16DC, 0x0C0F18CA,
    0x0C0F1B4C, 0x0C0F1C80, 0x0C0F1EF0, 0x0C0F228C; the MIDI receiver: 0x0C0F2568).
  - The converter 0x0C0B9CD4 keeps a MIDI note's number and stores its channel minus the SP's (param 2), 0..15, with
    bit 7 (panel: bit 6). A note on a chromatic bank's channel is therefore (note, channel 2..15) at the filter: no pad,
    dropped.
  - HOLD (0x0C0F1D50) acts on panel presses only: a pattern's notes don't pass it. A pattern's note on a latched key
    is the key's note, as a pattern playing a latched pad on stock. Chopped banks: untouched (chop_shut isn't asked for
    kind 2, as before).
- Built: see the commit. A consequence of "resolved at playback": a pattern recorded before its bank was chromatic
  plays through the bank's keys once it is (the source's own pad too: it is the key of its position), as the pads do
  live.
- MIDI recording, for the owner to decide:
  1. the 12-key rule (decided 2026-12-17): the event must be rewritten into the key pad's before the recorder (a hook
     at the MIDI receiver's tap call); the pattern holds only Roland's events.
  2. any note: let the filter pass a note on a chromatic bank's channel as it is. The pattern then holds (note,
     channel 2..15); playback resolves it as the MIDI note (any pitch, the bank found by channel). Stock's playback
     drops such an event (the note handler's map gives no pad: read). Not traced: Roland's pattern edits (quantize,
     erase, copy) on such events.

### Chromatic notes in patterns, test build A (commits 4bdaed2 .. c6abc83; untested on hardware)
- MIDI recording: option 2 (owner, 2026-12-17: any note, on condition of the trace). The trace: the map 0x0C0F1610
  has five users, and each checks for "no pad" before using it (note handler: dropped; sequencer note off: forwarded
  without the GATE lookup; playback dispatcher 0x0C0B8C0C: its per-pad table 0x0CDADEC0 only below 120; the
  recorder's filter; the pad side). Limit: erasing by pad doesn't match such a note (no pad); erasing the pattern does.
- Three hooks: ptnhas_stub 0x0C0B8E84, ptnmap_stub 0x0C0B8E80, ptnget_stub 0x0C0B31A8 (stubs in led). One byte of
  state (chr_st.ptn). Space taken against Backups A: about 400 B (free 4,368 -> 4,076 B, and 104 B of the gaps,
  724 -> 620 B); changed program bytes 17,148 -> 17,454. Build A against Backups A: 1,424 bytes differ, all inside our areas or at the three new sites.

| Build (commit c6abc83) | MD5 | SHA-256 | Program bytes changed |
|---|---|---|---|
| Chromatic patterns A default | `1b63dcfdaf5020f80245f8fb678ce8f2` | `b883948c8511bc4edbbcc2088d60b3321fb4bdece25a50a652b28fbe6fbc7757` | 17,454 |
| Chromatic patterns A `DIAG=1` (identity c6abc83) | `0692abe5afb771afd9acf1795dcb6d3f` | `a4056b4fa0b677c871799c400b282744e6abd0d709a9b6e775e32d482088f993` | 18,329 |

#### Chromatic patterns hardware checklist (for the owner; the result goes here)
With a copy of the card and Backups A's file (out/backups-a/sp404sx_up.bin) at hand. On build A
(out/ptnkeys-a/sp404sx_up.bin):
1. A MON bank: record a pattern playing its keys (a melody, some keys on empty pads). The keys sound chromatic while
   recording. Play it back: as played.
2. A POL bank: record chords. Play back: as played.
3. Note lengths: short and long notes, with GATE on and with GATE off at the source: as recorded (GATE off: each
   note plays to its end).
4. Over a playing pattern, play keys live, in the same bank (the same key too) and in another bank.
5. While it plays: change the bank's octave, then its source, then turn chromatic off: the pattern follows (off: it
   plays the pads themselves, empty ones silent). Turn it on again.
6. MIDI: record notes on the bank's channel, inside and well outside the 12 keys' range (two octaves up and down).
   Play back: every note at its pitch.
7. Erase: hold-pad erase of a key's notes; erasing a whole pattern holding MIDI notes.
8. Quantize / pattern length settings while recording keys and MIDI notes: nothing odd.
9. Pattern chains, a tempo change, resampling a playing pattern, HOLD on a key while the pattern plays it.
10. **On stock or v2.30** (or Backups A): play the patterns made above. Keys play as the pads themselves; the MIDI notes
    are silent; nothing hangs or crashes. Edit and save one there, then play it on build A again.
11. The regression as for Backups A.
On the DIAG=1 build (out/ptnkeys-a-diag/sp404sx_up.bin, identity c6abc83): a POL pattern of chords at octave +2,
looped a minute, with live notes over it; send me its DIAG.BIN (against N1's reference report).
If a pattern plays wrong, or anything on stock misbehaves with these patterns, stop and note what.

#### Chromatic patterns on hardware: test build A (owner, 2026-12-18)
- "It looks to be working." Build A is superseded by the owner's refinements (build B), so it is not made the baseline.
- Decided for build B: (1) the pad of the exact note lights, not the source (a note outside the octave shown: no pad);
  (2) with chromatic mode off, a pattern still plays its recorded chromatic notes at pitch, the source pad lighting;
  on again: as (1). So every chromatic note (keys too) is stored as pitch + bank, not as its key pad: recorded keys
  are silent on stock / v2.30 (accepted), and an off bank remembers one source (bank-level memory; per-pad memory in
  the velocity byte was set aside). (3) Changes to the source sample apply to all its notes: already so.
- Chop mode's slices persisting in patterns after chop is off: left out (a slice needs a pad's preload buffer; set
  aside until a card-read delay is measured).

### Chromatic patterns, build B: investigation (no code change)
- Pad lights. Roland lights a pad through 0x0C095348(pad, on): the pad's bank and index (0x0C0F167C), and if that bank
  is the one shown (R_GET(53)), the LED (0x0C0BDCCC(index, on)); "off" also ends MARK's pad (0x0C131B98). Two callers,
  each through a literal: play_pad 0x0C084974 at 0x0C084B2A (on, at a voice's start) and the voice stop 0x0C084400 at
  0x0C0844DE (off). POL's own stop (chr_vstop, poly.c) already calls it itself. Design: both literals -> one stub ->
  for a chromatic source with keys on, the key of the note starting / stopping (pitch less the bank's octave, 0..11,
  else no pad) instead of the source; the lit key kept with the voice (chr_pv's spare byte; MON: per bank) so the off
  finds it after an octave change. Keys off: Roland's call as it is (the source lights).
- Storage. Every chromatic note as (note = pitch as a MIDI note, 60 = the source's own; channel = 2 + bank), which no
  Roland reader takes for a pad. One hook at the recorder's input (the literal at 0x0C0B9A80, the only caller of
  0x0C0B9248; the event there is the recorder's own 8-byte copy): a key pad's event and a chromatic channel's MIDI
  note are rewritten. The filter's map hook stays (channel 2 + bank: the bank's source). Gone from build A: the
  "has a sample" hook, the GATE lookup hook, the kind-2 bracket and chr_st.ptn (a pattern's pad notes are pads again,
  as stock). Playback: chr_note, kind 2, channel 2..11: the bank's source at the note's pitch, as a MIDI note is
  played. Limit: a MIDI note on a chromatic channel below the SP's own is dropped by Roland's converter before the
  recorder (channel - own must be 0..15).
- "Off" with memory. Off = a flag (mode bit 4) with the source kept; v2.30 and earlier builds read mode > 15 as an
  invalid bank and turn it off, which is the same thing to them. With the flag: no keys, no MIDI channel (and it
  isn't reserved), no C.ON, HOLD and the play mask as plain pads; chr_srcbank, the pitch and the voices as now, so a
  pattern's notes play. A source whose sample changed (fingerprint) is forgotten as today; chopping the bank forgets
  it.
- The catch: POL's cache. A POL bank keeps its source's card pieces in the bank's other 11 head buffers (pol_step),
  which is what makes chords of a long sample at a high pitch play cleanly (build E1). An off bank's pads play
  again, so the cache is given back: a pattern's POL chords of a long sample at a high octave, in an off bank, are
  back to the pre-E1 state (late or flammed notes). Short samples (no card pieces) and MON are not affected.
- Decided (owner, 2026-12-18): the POL cache of an off bank: option A (while off, the cache keeps only the bank's
  empty pads; pads holding samples are given back), as build C with its own load test. Build B: pad lights, the new
  storage, off with memory, an off bank giving its whole cache back for now. A dedicated cache in Roland's heap
  (needs a measurement of how full the heap gets) stays an idea.

### Chromatic notes in patterns, test build B (commits 8f2f0c6, 6a8e61b, b08bfde; untested on hardware)
- B1 storage: every chromatic note (keys and MIDI) as (60 + semitones, channel 2 + bank); hooks ptnrec_stub
  0x0C0B9D44 (the recorder's input) and ptnmap_stub 0x0C0B8E80. A MIDI note on any other foreign channel is not
  recorded (its stored channel could be a bank's). A pattern's pad notes are Roland's again. Build A's two other
  hooks, its kind-2 bracket and chr_st.ptn are gone. Patterns recorded on build A don't carry over.
- B2 off with memory: mode bit 4 (CHR_OFF), source / octave / MON-POL kept; no keys, MIDI channel, C.ON, play mask,
  POL cache; a pattern's notes still play (Roland's per-kind page check 0x0C0BDD1C asked first); on again: what it
  had. A changed sample or chopping the bank forgets it. v2.30 and earlier builds: mode > 15 = invalid = off.
- B3 pad lights: padled_stub at Roland's two pad light calls (0x0C08452C, 0x0C084D2C); the keys of the notes sounding
  at the octave shown; off banks: the source's pad (Roland's own). Synced also by the tick (a stolen voice makes no
  light call: stale for up to 100 ms). Known: when another bank is shown and the chromatic bank shown again, Roland
  redraws the pads from its own state (the source's pad) until the next note event.
- Size: free 4,368 (Backups A) -> 3,096 B, gaps 724 -> 768 B; changed program bytes 17,148 -> 18,281. 20 B of heap
  RAM (chr_lit, last in the block). The dump texts' request is chr_knob alone, the effects tables' without
  chr_padkey (the menu functions grew). The packer moves 6 existing functions (not written into PLACEMENT yet).
- Build B against Backups A: 7,752 bytes differ, all inside our areas or at the four new sites.

| Build (commit b08bfde) | MD5 | SHA-256 | Program bytes changed |
|---|---|---|---|
| Chromatic patterns B default | `702e8a128cc34828f67e9f43d112c7ec` | `14d036cc48b4753ab5d853fbb2b20a3fe9deaa64d94a9446154a02a33cc4e56e` | 18,281 |
| Chromatic patterns B `DIAG=1` (identity b08bfde) | `4da4e46adec0ad2cac034912d5b5b866` | `4c61b090991ce6ad357e747e6bfa42a2b622e6df494cf0c37ac03cd6fffb60b0` | 19,118 |

#### Chromatic patterns hardware checklist, build B (for the owner; the result goes here)
With a copy of the card and Backups A's file at hand. On build B (out/ptnkeys-b/sp404sx_up.bin). Record new patterns
(build A's don't carry over).
1. Pad lights, live: in a MON and a POL bank, each key lights its own pad while its note sounds, not the source's;
   chords light every key; a release darkens only its key. Change the octave (CTRL 3) under a held note.
2. Pad lights, MIDI: notes inside the octave shown light their key; notes outside it sound and light nothing.
3. Record a melody (MON) and chords (POL), with keys on empty pads; play back: as played, the keys lighting.
4. MIDI recorded at any pitch (two octaves up and down): every note back at its pitch.
5. Chromatic OFF (CTRL 2 left): the bank's pads are plain pads (play one); the pattern still plays its chromatic
   notes at pitch, the source's pad lighting. The source's own pad pressed: its own pitch.
6. ON again (SHIFT + TIME/BPM on the source, or CTRL 2): octave, MON / POL and channel as they were; lights as in 1.
7. Power cycle with a bank off: still off, still remembered; the pattern still plays.
8. While a pattern plays: change the octave, then the source's speed (varispeed) and its start point: every note
   follows. Make another pad of the bank the source: the pattern plays that pad.
9. A long sample in POL at octave +2, chromatic OFF, a pattern of chords: expected to flam (the cache is given back:
   build C). Note how bad.
10. Show another bank and come back while notes sound: note what the pads show.
11. Erase, quantize, chains, tempo, resampling, HOLD, as for build A.
12. On stock, v2.30 or Backups A: play these patterns: chromatic notes silent, pad notes as pads, nothing hangs. A
    card with an off bank on v2.30 / Backups A: the bank is off there, nothing odd.
13. The regression as for Backups A (chromatic MON / POL live, chop, mute, pan, varispeed, backups).
On the DIAG=1 build (out/ptnkeys-b-diag/sp404sx_up.bin, identity b08bfde): a looped POL chord pattern at octave +2
with live notes over it; send its DIAG.BIN.

#### Chromatic patterns on hardware: test build B (owner, 2026-12-19)
- The pad lights didn't work: any key lit only the source's pad; MIDI notes lit nothing.
- Owner: revert "off with memory" for now: chromatic mode must be on for a pattern's chromatic notes to play.
  (So build C of the earlier plan, the off bank's cache, is not needed.)

### Chromatic notes in patterns, test build C (commit c0c34ea; untested on hardware)
- Why the lights failed: the pages draw the pad lights from the playing pads' mask of the bank shown (0x0C085220:
  R_GET(53) then the mask 0x0C085074), which five page functions (0x0C0C1C1C, 0x0C0C2DC0, 0x0C0C3514, 0x0C0C4240,
  0x0C0D1150) reach through the wrapper 0x0C09031C and its one literal 0x0C090570. Roland's switch of one pad
  (0x0C095348 -> 0x0C0BDCCC, which acts on the play and resampling pages only) is overdrawn by it. Build B hooked
  only the switch.
- Now: ledmask_stub at 0x0C090570: chr_ledmask gives, for a chromatic bank shown, the notes' keys in place of the
  source's pad. padled_stub and the sync stay (the switch at a note's start and stop).
- Off with memory (6a8e61b) reverted: off = no source; an off bank's pattern notes are dropped (silent; they don't
  fall back to pads, being stored as pitches). Kept: the storage (pitch, channel 2 + bank; MIDI any pitch), keys on
  the record page, Roland's per-kind page check before a pattern's note on.
- Five new sites against Backups A: 0x0C0B9D44, 0x0C0B8E80, 0x0C08452C, 0x0C084D2C, 0x0C090570. Free 3,196 B, gaps
  800 B.

| Build (commit c0c34ea) | MD5 | SHA-256 | Program bytes changed |
|---|---|---|---|
| Chromatic patterns C default | `c2a63560634080054d79fb7f6ff038c0` | `4e2185d83463fc56053caf925797da54ecf5f4f6c402aa2d7ce05c7e876c3551` | 18,180 |
| Chromatic patterns C `DIAG=1` (identity c0c34ea) | `08d91fbaf520ef21226d9075852158c3` | `4b34faaaac45a80f281ee06782a986b59e2167e29f4e2274dbbfe24608a24cd7` | 19,028 |

#### Chromatic patterns hardware checklist, build C (for the owner)
On build C (out/ptnkeys-c/sp404sx_up.bin):
1. Pad lights, live, MON and POL: each key lights its own pad, not the source's; chords; a release darkens its key;
   the octave changed under a held note. On the play page and on the TIME/BPM page (note where they differ).
2. Pad lights, MIDI: inside the octave shown: its key; outside: sounds, no pad.
3. Pad lights from a pattern; with another bank shown and back.
4. Record and play back keys (MON melody, POL chords, keys on empty pads) and MIDI notes at any pitch.
5. Chromatic OFF: the pads are plain pads; the pattern's chromatic notes are silent. ON again (MON, octave 0, as a
   fresh bank; set them again): the pattern plays.
6. Changes to the source (speed, start point, another source pad) while a pattern plays.
7. Erase, quantize, chains, tempo, resampling, HOLD; these patterns on stock / v2.30 / Backups A; the regression.
On the DIAG=1 build (out/ptnkeys-c-diag/sp404sx_up.bin, identity c0c34ea): a looped POL chord pattern at octave +2
with live notes over it; its DIAG.BIN.

#### Chromatic patterns on hardware: test build C (owner, 2026-12-19)
- "Everything looks good": the pad lights work (keys and MIDI). The rest of the checklist (stock / v2.30 with these
  patterns, the regression, the DIAG run) skipped at the owner's call.
- Build C is the default build's baseline (same.sh: 4e2185d83463fc56...); src/tools/baseline.json gains its five patch
  sites and .text.ptnstubs. The packer's moves of this build are left to the packer (not written into PLACEMENT).
- Not tested on hardware: these patterns on stock / v2.30 (read from the code only: such notes get no pad and are
  dropped), and the load under POL pattern chords.

### Chop slices in patterns, test build D (commit 039f40e; untested on hardware)
Owner's request: chop mode as chromatic mode: with chop mode off, nothing recorded from it plays.
- A slice's pad is recorded with its own note and channel 12 / 13 (the pad's 0 / 1 + 12; of the channel values 2..15
  the forwarder keeps, 12..15 were free). Only pads that are slices when recorded; a chromatic key stays a chromatic
  note; a pad above the slices and every other pad are untouched.
- Playback (chr_note, kind 2): the pad is a slice now (chop_slot): the note goes to Roland as the pad's (channel
  12 / 13 back to 0 / 1), so sound, lights and release are Roland's; not a slice (chop mode off, or re-chopped to
  fewer): dropped, note on and note off (turning chop off or re-chopping stops the bank's pads itself).
- The recorder's filter (chr_ptnmap): channel 12 / 13 counts as the pad of its note.
- Resolved at playback: a re-chop plays the new slices. Patterns recorded before build D hold plain pad notes and play
  as before (the pad's own sample after chop off). On stock / v2.30 / build C these notes get no pad and are silent.
- No new patch site, no new RAM; the three pattern hooks of build C. Free 3,144 B, gaps 760 B.
- Tests: test_chop.c ptn_tests (shown failing before the code: 11 checks), test_chroma.c's filter check.

| Build (commit 039f40e) | MD5 | SHA-256 | Program bytes changed |
|---|---|---|---|
| Chromatic patterns D default | `5f8893aa5232a5770b1edf050eb34033` | `b64d9343b5f703f23d5224538b799706a1b8fd6e0866558848212b9256e6fe8d` | 18,249 |
| Chromatic patterns D `DIAG=1` (identity 039f40e) | `af6ccbcda019b85158e05fba79c50dd1` | `74ac198d81291b6bbe2633f18a8177a50cade34a61e8c4fb47f1d538f6f853df` | 19,130 |

#### Chop slices in patterns hardware checklist, build D (for the owner)
On build D (out/ptnkeys-d/sp404sx_up.bin):
1. Chop a bank, record a pattern from its slices (pads and, if at hand, MIDI on the SP's channel): it plays back as
   recorded, the slices' pads lighting.
2. Chop mode off for that bank: the pattern's slice notes are silent; other pads in the same pattern still play.
3. Chop it again with another count: the pattern plays the new slices; notes for pads above the last slice are silent.
4. A pattern recorded on build C or earlier from slices: plays as before.
5. Pattern erase of slice notes (whole pattern, and by holding the pad if that is used), quantize, chains.
6. Chromatic patterns as on build C (one quick pass): keys, MIDI, lights.

#### Chop slices in patterns on hardware: test build D (owner, 2026-12-19)
- "This all works." Build D is the default build's baseline (same.sh: b64d9343b5f703f2...); src/tools/baseline.json is
  unchanged (no new patch site, no fixed item moved).

## Patterns while resampling

Owner's request (2026-12-19; brief in the untracked docs/RESMP_PTN_PROMPT.md): with resampling armed, PATTERN SELECT
opens the pattern select screen; a pattern chosen there starts, and the recording starts with it; the display stays
on the pattern screen until PATTERN SELECT again, which goes back to the resampling screen, where REC ends the
recording; patterns can be started and stopped and pads played while it records. Branch `resmp-ptn` off main
(0bd59c6): same.sh "same" (build D), every host test passes.

### Step 0: findings (official image, read only; nothing run on hardware)

a. **The resampling page** (CPageReSmpling, object 0x0CDAFC0C, vtable 0x0C12F270: enter 0x0C0CAE04, leave
   0x0C0CAF3C, event 0x0C0CAF40 -> buttons 0x0C0CA7C4, sampler message 0x0C0CAFFC; page +8 = state, 4 RDY, 5 REC).
   - Buttons in states 3..5 (switch at 0x0C0CA950, ids 0..43): REC (32) in RDY / REC ends: stop the sampler, lights
     off, R_SETPAGE(1). CANCEL (34) up to state 3 the same. Bank buttons, the effect buttons (41..43), REMAIN (35).
     **PATTERN SELECT is button 22** (play page's table 0x0C0C4EF4: 22 -> R_SETPAGE(18)); on the resampling page it
     falls to the default: ignored in every state.
   - Arming stops a playing pattern in stock: the sampler's arm (0x0C090028) calls the pattern stop 0x0C0B9AA4.
b. **Leaving the page.** The page's leave is an empty function: nothing is disarmed or stopped by a page change. The
   recording lives in the sampler (0x0CC1CB88, state at +4 = 0x0CC1CB8C: 0 idle, 1 armed, 3 recording), not in the
   page. The page's enter asks the sampler first (0x0C0901FC id 0): state not 0 -> it skips its whole set-up and only
   redraws from page +8. So going away and coming back keeps the armed / recording state, by Roland's own code.
   - The page manager (0x0C0BE890) asks the new page's method 6 before entering it: answer 1 or 2 -> pattern stop;
     the resampling page answers 2 only in state 1, the pattern select page 3, the play page 0. So neither entering
     the pattern screen nor coming back at RDY / REC stops a pattern.
   - What is lost while another page is shown: the sampler's message (UI queue, message 0: "started" and "ended",
     the latter also at the time limit or a full card) goes to the page shown. CPagePtnSel's message method
     (0x0C0C9D18) handles 3 / 4 / 5 only, so RDY -> REC on the page and the end of a recording that ends by itself
     would be missed.
c. **The pattern select page** (CPagePtnSel, slot 18, vtable 0x0C12EFE0: event slot 0x0C12EFFC -> 0x0C0C9C9C ->
   buttons 0x0C0C9850, message slot 0x0C12F00C). Pads 1..12: pattern = 12 x bank + pad; not playing -> select
   (0x0C0B9BD4(2, n, 0)) and start (0x0C0B9AC0); playing another -> queued next; the playing one -> stop
   (0x0C0B9AA4). PATTERN SELECT (22) -> R_SETPAGE(1). Other buttons leave for other pages: REC (32) -> pattern
   record (19), 31 -> 20 / 21, REMAIN (35) -> 14, CANCEL (34), SHIFT + pads (the common picker 0x0C0BEE00), 30 -> 2.
   A MIDI stop (method 3, 0x0C0C9CD0) presses 22 by itself.
d. **What blocks a pattern today.** One check, three loads: "sampler idle" 0x0C08FD50 (1 only when the sampler's
   state is 0), asked by the UI's pattern start (0x0C0B9AC0, literal 0x0C0B9D28) and by two start functions of the
   sequencer (0x0C0B2760, 0x0C0B27A8, literal 0x0C0B2948). Nothing else found: the note handler gates only MIDI
   (kind 3, 0x0C08FD70, which our gate2 hook already answers on the resampling page); pattern notes (kind 2) pass,
   and Roland's per-page check (0x0C0BDD1C) allows them on the pattern page, the resampling page at RDY / REC and
   the play page. On the pattern page it refuses panel notes (kind 6): pads choose patterns there, as stock.
e. **The start.** Today the first note reaching the note handler starts an armed recording (0x0C08FDDC). For "the
   recording starts with the pattern": call 0x0C08FDDC where the UI start is allowed, before the start is posted to
   the sequencer. It runs in the UI task there, in the sample task today: to be shown on hardware (first test).
f. **REC on the pattern screen** is pattern record, not the sampler's: left out as decided (the button is ignored
   there while resampling). REC ends the recording from the resampling page only.
g. **Load.** Not readable from the code: a pattern's voices, pads and the card writes at once. Stock already records
   12 voices of pads; the pattern adds nothing new in kind. The DIAG build's load test decides.
h. **Design.** A flag `rsp` (1 B, our RAM): set by PATTERN SELECT on the resampling page at RDY / REC, cleared when
   the play page is entered (every end of resampling goes there).
   - Resampling page event slot 0x0C12F28C -> stub: button 22 pressed at state 4 / 5: flag, R_SETPAGE(18); else
     Roland's.
   - Pattern page event slot 0x0C12EFFC -> stub: with the flag: 22 -> R_SETPAGE(5) (the resampling page, which
     redraws); pads, bank buttons 25..29 and the knobs -> Roland's; every other button ignored. Without: Roland's.
   - Pattern page message slot 0x0C12F00C -> stub: with the flag, message 0 goes to the resampling page's method
     (0x0C0CAFFC on 0x0CDAFC0C), so RDY -> REC and a recording ending by itself are handled as on its own page.
   - The two "sampler idle" literals 0x0C0B9D28 and 0x0C0B2948 -> stub: with the flag 1, else Roland's answer; the
     UI one also starts an armed recording first.
   - Five new patch sites (three vtable slots, two literals), one stub section, about 250..350 B of code; no audio
     path change. Fits the 3,144 B free; the gap-filling packer is not needed for this.
i. **Edge cases.**
   - The destination pad: empty until the recording ends, so Roland's own has-sample check drops a pattern's note
     for it. No code.
   - REC ends the recording while a pattern plays: by the code read, nothing stops the pattern (the sampler's stop
     doesn't, the play page answers 0): it keeps playing on the play page. To confirm on hardware; stopping it there
     would be one call if wanted.
   - The time limit or a full card while the pattern screen is shown: the forwarded message runs Roland's ending,
     which goes to the play page.
   - A MIDI stop on the pattern screen while resampling leaves for the play page with the sampler still armed or
     recording: not covered by the design above. Either the MIDI method's slot is hooked too (a sixth site) or it is
     left as a known limit; owner's call.
   - Chains, tempo, HOLD, SUB PAD, chromatic notes and chop slices in the pattern: no difference expected from
     playing them outside resampling; on the checklist.
   - Sampling from the inputs: the flag is only ever set from the resampling page, so patterns stay blocked there.
j. **Tests first** (host): a model of the page manager (page shown, R_SETPAGE), the sampler's state and the three
   Roland methods; checks for each stub with and without the flag, the whitelist of buttons, the flag's life, the
   message forwarding, the idle answer. Hardware only: whether the sequencer runs normally while the sampler is
   armed, the start from the UI task, the load.
k. **Diagnostics build:** fits (the recorder needs no change); the voices and stream counters under a POL chord
   pattern with pads over it while recording.

### Patterns while resampling, test build A (commit 3569367; untested on hardware)
Owner's answers on Step 0: a playing pattern stops when the recording ends; the MIDI stop on the pattern page is
covered. Plan approved.
- Correction to Step 0 d: the second literal (0x0C0B2948) is not the sequencer's own start: its two loads are in
  Roland's MIDI sync start / continue callbacks (0x0C0B2760 / 0x0C0B27A8, registered by the sync mode 0x0C0B27F8). With
  an external clock, a MIDI start while resampling also starts the pattern (the first note then starts the recording).
- feat/resmp.c, flag chr_st.rsp (one of the two spare bytes before chr_st.dirty: nothing moves; 0 in the image):
  - rsp_rsmev (resampling page event slot 0x0C12F28C): PATTERN SELECT pressed at RDY / REC sets the flag and opens
    the pattern page (slot 18); anything else Roland's.
  - rsp_ptnev (pattern page event slot 0x0C12EFFC), with the flag: pads 1..12, bank buttons 25..29 and the knobs are
    Roland's; PATTERN SELECT goes back to the resampling page (slot 5), setting its state to REC first if the sampler
    is recording; every other button, and anything while SHIFT is held, is ignored.
  - rsp_ptnmsg (pattern page message slot 0x0C12F00C), with the flag: the sampler's message 0 is ignored while it
    records (the state is set on the way back) and, once the sampler is idle again (the time limit, a full card),
    handed to the resampling page's own method, which ends the recording and goes to the play page.
  - rsp_ptnmidi (pattern page MIDI start / stop slot 0x0C12F004), with the flag: nothing (Roland's goes to the play
    page).
  - rsp_start / rsp_idle ("sampler idle" literals 0x0C0B9D28 / 0x0C0B2948), with the flag: yes; the UI's start first
    calls Roland's kick (0x0C08FDDC), so an armed recording starts with the pattern.
  - chr_page_enter (play page enter, existing hook): with the flag, the flag goes and the pattern stops (every end of
    resampling enters the play page).
- Six new sites against build D. Cost about 490 B: free 2,656 B (was 3,144), gaps 736 B.
- Tests: test_resmp.c (15 checks shown failing before the code); each of the six rows shown refusing a wrong image
  (a slot holding something else, the code at a load changed, a second pointer to the method / check).

| Build (commit 3569367) | MD5 | SHA-256 | Program bytes changed |
|---|---|---|---|
| Resample patterns A default | `9a0cb7708944912fc71216418caa448b` | `cf7e6060910fb2a82924366c2320c030a08316ecaafcb56e7c330b2e08174840` | 18,737 |
| Resample patterns A `DIAG=1` (identity 3569367) | `066bd6d0c915056c2d52875152898f7d` | `a4805632772f9fc6b2ee5b3b71dd447b0fc398955d133b3ecd0f9ad7ec757fd5` | 19,618 |

#### Patterns while resampling hardware checklist, build A (for the owner)
With a copy of the card and build D's file at hand. On build A (out/resmp-a/sp404sx_up.bin), first the two unknowns:
1. Arm resampling (RDY), PATTERN SELECT, choose a pattern: does it play, and does the display show the recording
   started (REC) when you go back with PATTERN SELECT? If the pattern doesn't play, or the unit misbehaves, stop
   here and tell me.
2. REC: the recording ends, the pattern stops, the play page. Play the new sample: the pattern as heard, starting
   with the pattern (a pattern with silence before its first note: the silence is in it), in time when looped.
Then:
3. While recording: on the pattern page, stop the pattern, start another, queue one; go back and play pads over it.
4. On the pattern page while resampling: REC, CANCEL, REMAIN, the effect buttons and SHIFT + pads do nothing;
   PATTERN SELECT goes back.
5. Arm with a pattern playing: the pattern stops (stock). A pad first, then a pattern: the pad starts the recording.
6. A pattern with chromatic notes (MON, POL chords) and chop slices; a pattern that plays the destination pad
   (silent: the pad is empty until the end); an empty pattern.
7. The time limit (a long recording) while the pattern page is shown: the recording ends and the play page shows.
8. A MIDI stop (if you have a sequencer at hand) while on the pattern page resampling: the page stays.
9. Resampling from pads only, sampling from the inputs, pattern mode outside resampling: as build D.
On the DIAG=1 build (out/resmp-a-diag/sp404sx_up.bin, identity 3569367): a POL chord pattern with pads over it while
recording; its DIAG.BIN.

#### Patterns while resampling on hardware: test build A (owner, 2026-12-19)
- PATTERN SELECT did nothing while armed; once a pad had started the recording it opened the pattern page and
  patterns played (so patterns start and run while the sampler records).
- Cause: Roland's resampling page arms at state 3 and records at 5; it never sets 4 (its display has a "RDY" text for
  4, which misled the earlier note "3 ---, 4 RDY"). rsp_rsmev took only 4 and 5.

### Patterns while resampling, test build B (commit e21be7f; untested on hardware)
- rsp_rsmev takes PATTERN SELECT in page states 3..5. test_resmp models RDY as state 3 (shown failing first). Nothing
  else changed; same six sites, same size.

| Build (commit e21be7f) | MD5 | SHA-256 | Program bytes changed |
|---|---|---|---|
| Resample patterns B default | `8cb3f089e81c0b5d000096429c308402` | `3b98841d4c7c37513fc55935934c67c6a5018086eb365bcc69aaa7bd9437c594` | 18,738 |
| Resample patterns B `DIAG=1` (identity e21be7f) | `8369712904305c2ea6328eaba67a8d15` | `f56703f037ef9154e921d71c41bbc618148f2fdc7e55bdfe80e517bd17124f61` | 19,616 |

Hardware checklist: build A's, on out/resmp-b/sp404sx_up.bin (DIAG: out/resmp-b-diag, identity e21be7f). Item 1 is the
one still open: arm, PATTERN SELECT at RDY, choose a pattern: does the recording start with it (REC when you go
back), and does the sample begin with the pattern?

#### Patterns while resampling on hardware: test build B (owner, 2026-12-19)
- "That seems to work now": PATTERN SELECT at RDY opens the pattern page and a chosen pattern plays while resampling.
  Which of the other checklist items were tried is not yet reported; build B is not the baseline yet.
- Later the same day: "All of these look good from my testing": the whole checklist (the recorded sample in time,
  starting / stopping / queuing patterns and pads while recording, the ignored buttons, chromatic / chop / destination
  pad / empty patterns, the time limit, MIDI stop, the regression, the DIAG load run). Build B is the default build's
  baseline (same.sh: 3b98841d4c7c3751...); src/tools/baseline.json gains its six patch sites and .text.rspstubs.

## Release v2.40 prep (branch release-v240; untested on hardware)
- Owner's call (2026-12-19): release on the code review so far (2 of 8 areas reported: build tools, release files;
  nothing high or medium). The other six areas (audio, chromatic, settings, chop group, stubs, docs vs code) were
  paused before reporting and are not covered.
- Fixed from the review: `.text.rspstubs` named in PLACEMENT (it sat at 0x0C0CD888 only by coincidence) with
  `vari_ev` before it, where the packer had put it; build.py refuses `python -O`, prints a failing tool's stderr,
  flags DIAG=1 builds, needs every baseline.json section, takes the persistence / path literal ranges from symbols;
  make_patch_data.py reads the release from the image's version text; placement_poc.py removed; stale comments; docs
  (MIDI while resampling, recovery wording, bug report fields, the four unreleased features).
- The release build differs from patterns-while-resampling build B in one byte: 0x0C0F115B, version tens digit
  `3` -> `4`. SHA-256 `8d0e35b259917c276b9121e658afbde5018d8e56725feb9415323aed2405dae9`, MD5
  `06601278a74da393b0ee936c904f51c4`. patch.py and the web patcher's core (run under JavaScriptCore; no Node here)
  give the identical file.

### v2.40 hardware test: two bugs, step 0 (official image, read only; no code change)
Owner's report on the v2.40 release file (2026-12-19): (1) while resampling a `POL` bank plays one note at a time:
a new key starts only once the previous one is released; normal pads play together while resampling (v2.30 too).
(2) On the pattern page opened from resampling the bank buttons do nothing: the bank LED doesn't move and patterns
come from the same bank whatever is pressed; on the resampling page the bank buttons work. DIAG.BIN of a pattern
played and then resampled (build 6d1d294): no load (queue max 2, no card-read failure, no hang); at most 4 channels
in playback, 2 while resampling (counted only at blocks there: Roland's 100 ms tick is off while sampling).

a. **One POL note at a time while resampling.** play_pad 0x0C084974, after its first part (stop the pad's voices):
   at 0x0C084A20 it reads a sampler mode word 0x0CC1CB6C through the getter 0x0C08F4F4 (literal 0x0C084A44); when
   that is non-zero it asks 0x0C08464C(pad), which returns 0 if one of the 12 slots of this pad is in state 1 / 2
   (playing), and then refuses the start (returns 0). Stock never meets it (its first part stopped the pad's voices),
   except for a pad still sounding. playns_stub enters play_pad at 0x0C0849E2, after that stop on purpose (a POL
   bank's notes are all voices of its source pad), so while sampling every note after the first is refused until the
   one sounding stops (with GATE on, its key's release). The word is cleared by the sampler's reset 0x0C08FE20
   (0x0C08F33C). Literal 0x0C084A44 has a second load, 0x0C084940 in 0x0C08492C (called by play_pad after the
   start): with the mode 2 it walks the pad's slots and stores nothing: no effect.
   Proposed fix: hook the literal 0x0C084A44 (two loads, both in play_pad's path) with smpmode_stub -> chr_smpmode:
   0 while chr_play starts a POL note (a flag set only around R_PLAYNS), else Roland's getter. One new patch site.
b. **Pattern banks while resampling.** The bank buttons (25..29) reach Roland's pattern page handler, which calls
   the bank switch 0x0C0D0B10(bank) exactly as the resampling page does. The switch takes its current bank from
   0x0C0D06E4: with the mode word 0x0CE327C8 (getter 0x0C0F1A34, setter 0x0C0F1A3C) at 1 the pattern side, else the
   sample bank. The pattern page's pads choose 12 x R_GET(54) + pad (the pattern bank). Stock reaches the pattern
   page in that mode (the sequencer's start / stop messages and the play page set it to 1: 0x0C0BEEB0, 0x0C0C3B00);
   the resampling page's set-up sets 0 (0x0C0CA188, 0x0C0CAF08), and rsp_rsmev only changes the page, so on the
   pattern page the bank buttons switch the sample bank (unseen there; the destination's bank) and the pattern bank
   never moves. Not traced to the byte: where 0x0C0D0B10 writes 53 or 54 (the fix's test shows it).
   Proposed fix: rsp_rsmev sets the mode word to 1 before opening the pattern page; going back (rsp_ptnev, PATTERN
   SELECT) and at the end of resampling (chr_page_enter) it is set to 0 again, as the resampling page left it. No
   new patch site. To check on hardware: the destination pad's bank is unchanged after banks are changed on the
   pattern page.
c. Tests first: test_poly (a POL chord while the sampler mode word is set: every note starts; the flag only around
   a POL start; MON and normal pads unchanged), test_resmp (the mode word 1 on the pattern page, 0 back on the
   resampling page and after the end). Then test build C: the resampling checklist plus POL chords by hand and from
   a pattern while resampling, bank changes on the pattern page, the destination unchanged.

### v2.40 test build C: POL chords and pattern banks while resampling (untested on hardware)
- POL while sampling: smpmode_stub on play_pad's literal 0x0C084A44 (loads 0x0C084A20, 0x0C084940; the getter's
  other pool word 0x0C08F4B8 stays Roland's) -> chr_smpmode(word, Roland's getter): 0 while chr_play starts a POL
  note (chr_st.polst, a spare byte of chr_st: nothing moves), else Roland's answer. Stub section .text.smpstub and
  chr_smpmode in chrd (768 B free before). The row refuses a changed instruction after a load, another literal value
  and a third load (shown). test_poly: Roland's refusal modelled in play_pad's tail (through the hooked getter); a
  chord, a MIDI note and a pattern note on top while sampling (shown failing first: 3 checks), Roland's answer
  outside a POL start, normal pads, MON as before.
- Pattern banks: rsp_rsmev sets Roland's pattern mode word (R_PTNMODE, 0x0C0F1A3C) to 1 before opening the pattern
  page; rsp_ptnev sets 0 going back; chr_page_enter sets 0 before the play page's enter when resampling ends.
  test_resmp: 3 checks shown failing first.
- One new patch site (0x0C084A44). chr_play grew: the packer moved chr_holdclr, rsp_ptnev, chr_ledsync, chr_vstopk,
  rsp_rsmev, chr_ledtick between pieces; fixed items, pinned functions and the audio path as in the baseline. Free
  2,540 B (was 2,656), gaps 720 B. Against the v2.40 file: 1,042 bytes differ in 20 runs.

| Build | MD5 | SHA-256 | Program bytes changed |
|---|---|---|---|
| v2.40 test build C default | `803041382fec6ac0f75fa23cac2fe8aa` | `cd96b90493f84d1baac98fac8ede36f119fb62b8c01bcdaea191a0a7970db742` | 18,868 |

#### v2.40 test build C hardware checklist (for the owner)
With the v2.40 file (out/v240) at hand. On build C (out/v240-c/sp404sx_up.bin):
1. POL by hand while resampling: at RDY a chord starts the recording with every note; at REC chords of 3..6 keys,
   held and overlapping, all sound and are in the recording; GATE on: each release stops only its note.
2. A pattern of POL chords and chop slices (your test pattern) resampled from the pattern page: every note in the
   recording, as when the pattern plays outside resampling.
3. Pattern page while resampling: the bank buttons change the pattern bank (LED moves, pads choose that bank's
   patterns), A..J; back on the resampling page (PATTERN SELECT) the bank LED shows the destination's bank, and the
   recording lands on the destination pad you chose.
4. After REC ends: the play page's bank buttons and pattern mode as usual (PATTERN SELECT, choose / stop a pattern).
5. The same pad pressed twice while resampling (normal pad): as v2.30 (Roland's).
6. POL and MON outside resampling, normal pads, a pattern outside resampling: as v2.40.

#### v2.40 test build C on hardware (owner, 2026-12-19)
- POL chords while resampling: work. The test pattern (POL chords and slices) resampled: works.
- The pattern page's bank buttons while resampling: still nothing (the LED stays, nothing else changes). So the
  pattern mode word is not what holds them (step 0 b was incomplete). Stock changes pattern banks with a pattern
  playing (owner), so it is the resampling state.
- New: after starting a pattern and going back to the resampling page, the effect buttons do nothing until a pad is
  pressed (the owner believes on the v2.40 file too). Read: effect-on 0x0C0D14CC takes the pattern path with the mode
  word at 1, else acts on the current pad (parameter 52) and does nothing without one; play_pad's panel start sets
  the mode 0 and the pad. Which of the two is off after coming back is not known.
- Owner's wish: the effect buttons should work on the pattern page while resampling too (build D).
- Read since, not the cause: the button -> page lookup 0x0C0BEC38 answers only with SHIFT held; the bank presses
  reach 0x0C0D0B10 as on the resampling page; the "busy" test 0x0C0D177C (pattern playing / sampler not idle) has one
  caller, not on this path.

### Diagnostics format 3: the trace (commits 96d9b56, 82a8e32, 6a31f96; for the two open points)
- struct diag_tr, 16 B, the last 22 kept (diag_file 1,492 B; 32 x 24 B overflowed the 4 KB heap block by 392 B):
  taken by resmp.c's hooks at a button press while resampling with patterns: PATTERN SELECT in (1) and back (5), a
  pad or bank press on the pattern page before / after Roland's handler (2 / 3), a swallowed press (4), a press on
  the resampling page afterwards before / after (6 / 7), the play page entered (8). Each: the pattern mode word,
  system settings 1 / 11 / 23, parameters 52 / 53 / 54, the word 0x0CDAFDCC, the sampler's and the page's state,
  the words 0x0CDAF944 / 48, the bytes at 0x0C138D2C. diag.py reads formats 1 to 3.
- Only in DIAG=1 builds: the default build is test build C byte for byte (cd96b90493f84d1b..., rebuilt and compared).
- Test build: out/v240-c-trace/sp404sx_up.bin, identity 6a31f96, SHA-256
  5db6e96cce35aedb6993d8e7bd50de2927c1933744ee7b31185f45487949a980, MD5 f911179aeaea35b39ea6e0ce9390f5ac.
- The run (short: 22 entries): arm resampling (RDY); PATTERN SELECT; a bank button other than the one lit, then a
  second one; a pad (a pattern starts); PATTERN SELECT back; an effect button; a pad; the same effect button; REC.
  Then wait 5 s in silence, power off, DIAG.BIN.

#### The trace on hardware (owner, 2026-12-19; build 6a31f96)
60 presses, the last 22 kept (all on the resampling page after coming back, and the end). They settle the button ids:
the owner's "effect button" was id 28 and MFX id 30 (system setting 1, effect on, toggled 1 <-> 0 with each press of
28; setting 23, the effect chosen, went 3 -> 5 with MFX). So ids 25..29 are the five effect buttons, 30 MFX, and the
bank buttons are 15..19 (Roland's tables: the resampling page and the pattern page send 15..19 to the bank select
0x0C0D04E4(id - 15), 25..29 to the effect select 0x0C0D0B10, which step 0 b read as the bank switch).
- Banks: rsp_ptnev swallowed 15..19 (and let 25..29 through as "banks"). Roland's bank select takes its bank from the
  page shown (0x0C0D0260: the page's method +68), the pattern bank (parameter 54) on the pattern page: no sampler
  check in it.
- Effects: effect on 0x0C0D14CC acts on the pattern with the pattern mode word at 1, else on the current pad
  (parameter 52: the trace shows 59 at the end, 48 after a pad). The resampling page's set-up sets the mode 0 and its
  current pad is the destination (empty): an effect turned on there acts on a pad that plays nothing, until a pad is
  played. Build C made it so on the way back too (R_PTNMODE(0)).

### v2.40 test build D: pattern banks, effects on the pattern while resampling (untested on hardware)
- rsp_ptnev, while resampling: pads (1..12), banks (15..19) and the effect buttons (25..29) are Roland's; MFX (30)
  and everything else ignored, as before (MFX opens another page from there; not traced). BTN_BANK / BTN_FX in
  roland.h. Pattern mode: on when PATTERN SELECT opens the pattern page (build C), kept on the way back (build C's
  R_PTNMODE(0) there removed), off when resampling ends (chr_page_enter). A pad played turns it off (Roland's).
- test_resmp: banks through, effects through, MFX ignored, the mode kept going back (2 shown failing first);
  test_diag's bank press uses id 16. diag.py labels banks A..E, effects 1..5, MFX.
- No new patch site (C's 0x0C084A44 only). Against C: 567 bytes in 12 runs (rsp_ptnev 4 B shorter; the packer
  placed the same six functions differently). Free 2,544 B.

| Build | MD5 | SHA-256 | Program bytes changed |
|---|---|---|---|
| v2.40 test build D default | `0d3c455c4bb9c2977abfcaf2e79d4fc5` | `3d25854b6690875a74b0173911042a79a615d00e302ad02f1d996fa20212bd89` | 18,872 |

#### v2.40 test build D hardware checklist (for the owner)
On build D (out/v240-d/sp404sx_up.bin):
1. Resampling, pattern page: the bank buttons change the pattern bank (LED moves; pads choose that bank's patterns),
   A..E and F..J (a second press). Back on the resampling page: the recording lands on the destination pad chosen.
2. Effects: on the pattern page while resampling, an effect button turns its effect on and it is heard on the
   pattern (and is in the recording). Back on the resampling page, the same without a pad played first.
3. A pad played over the pattern: effects then act on that pad, as on stock.
4. MFX on the pattern page while resampling: ignored; on the resampling page: as before.
5. After REC: the play page's effects and pattern mode as usual.
6. Build C's checklist items 1, 2, 4..6 once more (POL chords and the test pattern while resampling, and outside it).

#### v2.40 test build D on hardware (owner, 2026-12-19)
"Everything seems to work as it should": pattern banks and effects on the pattern page while resampling, effects back
on the resampling page, POL and the test pattern. The owner asked for MFX on the pattern page too.

### v2.40 test build E: MFX on the pattern page while resampling (untested on hardware)
- Read: on the pattern page MFX (30) not with button 44 held opens slot 2, CPageMFXSelect (object 0x0CDAFA08, vtable
  0x0C12DC64); its button handler takes MFX's release to the page manager's back switch 0x0C0BE90C (the page before).
  The page manager stops the pattern (0x0C0B9AA4) and the pads only when it enters a page of class 1 / 2 (method
  +60); CPageMFXSelect is class 3, as is the pattern page: the pattern plays on both ways. The resampling page opens
  the same page (the trace: MFX pressed mid-recording there, back with the recording running).
- rsp_ptnev keeps 25..30 (was 25..29). Known, as on stock from the resampling page: a recording that ends by itself
  while MFX is held sends its message to CPageMFXSelect (ignored); back on the pattern page and the resampling page
  it shows RDY, idle; REC goes to the play page.
- test_resmp: MFX Roland's, still resampling (shown failing first). Against D: 2 bytes (rsp_ptnev's bound 29 -> 30
  and its button mask word); no new patch site.

| Build | MD5 | SHA-256 | Program bytes changed |
|---|---|---|---|
| v2.40 test build E default | `ddeb7bd9fafc864d2f84f572d38fb215` | `465e3efbd725f9cbe4cbaecf949ea7d0aa3d7c54086bd1a53f8450c9615b6703` | 18,872 |

#### v2.40 test build E hardware checklist (for the owner)
On build E (out/v240-e/sp404sx_up.bin):
1. Resampling, pattern page, a pattern playing, at RDY and while recording: hold MFX, choose an effect, release:
   back on the pattern page, the pattern still playing, the recording still running; the effect is the one chosen.
2. Build D's checklist once more, quickly: banks, effects, PATTERN SELECT back, REC.

#### v2.40 test build E on hardware (owner, 2026-12-19)
"It works good" (MFX on the pattern page while resampling). The owner asked for two more things in v2.40 (test build
F): CANCEL doing nothing in the pan menu, and the external input while resampling, as on the SP-303.

### Pan menu: CANCEL (commit 30ae96f; untested on hardware)
pan_event takes a CANCEL press in the pan menu (alone or with SHIFT) and does nothing: the menu stays, the pan as
dialled. Before, it closed the menu and Roland's CANCEL opened its START/END/LEVEL view. test_pan: 3 checks shown
failing first.

## EXT SOURCE while resampling, step 0 (official image, read only; nothing run on hardware)
Owner (2026-12-19): today the EXT SOURCE light goes out and the input is silent when resampling starts, and the button
does nothing at RDY / REC. Wanted, as on the SP-303: EXT SOURCE usable while resampling (toggled at RDY and REC), the
input heard and recorded with the pads and patterns, through the effect if one is on; on before resampling, it stays
on; the recording starts as now (a pad, a MIDI note, a pattern), not by the input signal.

a. **EXT SOURCE is a pad-like source, note 46.** Its handler 0x0C0F194C(object 0x0CE327C8, kind, pressed), reached
   through 0x0C0F1A10(kind, pressed) from the panel layer (0x0C0F1714: kind 6), from a note event 46 (0x0C0F1920:
   kind 2, so patterns hold it) and from 0x0C0F26C2. The object: +0 a word set to 1 by a panel press (the word
   resmp.c calls "pattern mode": see e), +4, +8 the kind that holds the input on (-1: off).
   - Press: refused when 0x0C08FD60() is 1; for a panel press also when the page refuses kind 6 (0x0C0BDD28: the
     pattern page does, class 3; the resampling page at RDY / REC doesn't, class 0); then the HOLD layer's latch
     handling; then +8 = kind, the input on: 0x0C0AAFA8(1).
   - Release: +8 = -1, 0x0C0AAFA8(0). 0x0C0F1A20 forces it off (+8 = -1, 0x0C0AAFA8(0)): from the HOLD layer's
     release-all 0x0C0F1B28 (a latched EXT SOURCE) and from 0x0C0F2278. 0x0C0F1A64: off when a pattern held it.
b. **The refusal is "the sampler's source is resampling".** 0x0C08FD60 returns 1 when the word 0x0CC1CB90 is 1. The
   sampler's set-up 0x0C090054(sampler, 3, source) stores the source there: 0 sampling (system setting 4 = 1, input
   on: 0x0C0AAFA8(1)), 1 resampling (setting 4 = 2, input off: 0x0C0AAFA8(0)); the sampler's reset stores -1. The
   handler loads the check through its own literal 0x0C0F1ABC, at 0x0C0F1996 only (0x0C08FD60's other user,
   0x0C08F378, has its own pool word 0x0C08F4B0).
c. **Two separate DSP switches.** 0x0C0AAFA8(on) -> 0x0C0AB4A8(system object 0x0CDAA010, on): kept at +894, sent to
   the DSP driver (0x0C0A5FE4 on 0x0CDA9564). The record source is another setting (+904, 0x0C0AB53C -> 0x0C0A5F0C,
   with a mute around the change). Nothing in the input switch reads the record source. Whether the DSP adds the
   input before the point a resample records is in the DSP's own program: not readable here. Hardware decides.
d. **Design, in two steps (the first answers c with the least code).**
   - F1: the literal 0x0C0F1ABC -> a stub answering 0: an EXT SOURCE press is taken while resampling, as outside it.
     Held or latched with HOLD as on stock; release and the forced offs are Roland's. One new patch site, a few
     bytes. The panel press reaches the handler whatever page is shown (the panel layer), so RDY and REC both; on
     the pattern page a panel press stays refused (Roland's page rule, as on stock in pattern mode).
   - F2, only if F1 records the input: "on before resampling stays on": the resampling set-up's own input off
     (0x0C090054's literal 0x0C09012C, loads 0x0C09010C / 0x0C09011E) kept from turning off an input that
     EXT SOURCE holds on, and the HOLD release-all's off at arming if it is what drops a latched one (to trace).
   - Open: an EXT SOURCE press at RDY passes Roland's note path, which starts an armed recording at every event:
     probably it starts the recording, as a pad does (to see on hardware; the owner's rule is about the signal).
e. **A name to correct.** The word 0x0CE327C8 that builds C..E set through R_PTNMODE is this object's first word: a
   panel press of EXT SOURCE sets it, a pad played clears it (play_pad), and the effect select / effect on take the
   other target with it at 1 (system setting 11) instead of the current pad's. Whether that target is "EXT SOURCE",
   "the pattern" or both is not settled by the code read so far; on hardware (build D) effects are heard on the
   pattern with it at 1. The name stays until that is known; F1's checklist has the effect on the input.

### v2.40 test build F: EXT SOURCE while resampling (step F1), pan menu CANCEL (untested on hardware)
- Owner's answers on step 0: F1 approved; an EXT SOURCE press at RDY must not start the recording.
- Read for that: Roland's kick of an armed sampler 0x0C08FDDC has one caller, the note handler (0x0C08933C). The
  panel's EXT SOURCE (button 13) goes from the panel loop 0x0C0F26A8 to the pattern recorder (0x0C0B9ED0 ->
  0x0C0B9A6C) and straight to the handler (0x0C0F1A10, kind 6): no note handler, no kick (the HOLD helpers
  0x0C0F224C / 0x0C0F2260 only set and test a flag). The resampling page ignores button 13 at RDY / REC. So the panel
  press needs nothing for it. MIDI note 46 on the unit's channel (0x0C0F16D0) does pass the note handler: it would
  start an armed recording, as any note does (stock behaviour kept in F1; asked).
- extok_stub (`rts; mov #0,r0`, section .text.smpstub, chrd) on the handler's literal 0x0C0F1ABC (load 0x0C0F1996):
  the "source is resampling" refusal answered no. No C, no RAM read (the panel task is not traced). The row refuses a
  changed instruction after the load, another literal value and a second load (shown).
- With the pan menu change (30ae96f): against E, 433 bytes in 12 runs (pan_event 4 B longer: the UI code after it in
  fxtab moves; the stub in chrd; the literal). Patch sites new against the baseline: 0x0C084A44 (C), 0x0C0F1ABC.

| Build | MD5 | SHA-256 | Program bytes changed |
|---|---|---|---|
| v2.40 test build F default | `a8f51c3584ddc8a1c1a398c53b79bcfd` | `181387f662740e3162670e7327f6d98fde6180b40d7b87d821008506314ee946` | 18,885 |

#### v2.40 test build F hardware checklist (for the owner)
On build F (out/v240-f/sp404sx_up.bin), with something playing into the input (line or mic):
1. Resampling at RDY: hold EXT SOURCE: is the input heard? Does the recording stay at RDY (it must not start)?
   Then start it with a pad: hold EXT SOURCE at REC: heard, and in the recording when played back?
2. The same with HOLD latching EXT SOURCE, and with an effect on: does the effect apply to the input?
3. A pattern resampled with EXT SOURCE held over it (back on the resampling page).
4. Outside resampling: EXT SOURCE, sampling from the input, as before.
5. Pan menu: CANCEL (and SHIFT + CANCEL) does nothing, the pan as set; the other buttons as before.
6. Build E's checklist once more, quickly (POL chords, banks, effects, MFX while resampling).
If the input is heard but not in the recording, the DSP records before the input joins: F2 is then not possible this
way (tell me what you heard).

#### v2.40 test build F on hardware (owner, 2026-12-19)
EXT SOURCE works while resampling (heard and recorded; "behaves well"), but its light stays off. The owner wants MIDI
EXT SOURCE to leave RDY alone too.

### v2.40 test build G: the EXT SOURCE light while resampling, MIDI EXT SOURCE at RDY (untested on hardware)
- Read: LED 61 (button 13's, Roland's button -> LED table 0x0C138B74) is drawn by the pages from the input state:
  0x0C0D1098 (lit when 0x0C0F1A58 answers 1), called by the play page, the pattern page and CPageMFXSelect; never by
  the resampling page, and the EXT SOURCE handler doesn't light it. The handler runs in the MIDI / panel input task
  (entry 0x0C0F2810, early: DEV_NOTES "N1" b), which never calls R_LED in Roland (the LED driver 0x0C0ADEF8 writes
  bits of a shared image): so the light is drawn in the UI task instead. Page refresh (vtable +52) is periodic: the
  UI loop calls the page shown's refresh every other pass (0x0C0D1A4E -> 0x0C0BEA64).
- rsmref_stub on the resampling page's refresh slot 0x0C12F2A4 (Roland's 0x0C0CB158, only that pointer): Roland's,
  then R_LED(61, 0x0C0F1A58() == 1). Covers every way the input turns on and off. (A first version hooked the input
  switch's literal 0x0C0F1AD4: dropped before building, for the task reason above.)
- MIDI EXT SOURCE: chr_note takes a MIDI note 46 on the unit's channel while resampling (RDY / REC, the pattern page
  with chr_st.rsp) and does nothing: Roland's MIDI path 0x0C0F16D0 has switched the input itself; its note handler
  would only kick the armed sampler. Other notes, other channels, other pages: as before.
- Tests: test_resmp (the light after Roland's refresh, on / off / another answer), test_chroma (MIDI note 46: no
  note handler, no kick at RDY, REC, the pattern page; Roland's otherwise: 6 shown failing first). The row refuses
  another slot value and a second pointer to the refresh (shown).
- New patch site 0x0C12F2A4. Against F: 751 bytes in 12 runs (chr_note longer in the vtable block, the code after it
  moves; rsp_refresh placed in bdpool; chop_erase, chop_cpath, chr_holdclr moved). Free 2,424 B.

| Build | MD5 | SHA-256 | Program bytes changed |
|---|---|---|---|
| v2.40 test build G default | `a9f098950ac68b33f6b734cac51d7d61` | `a964f26d42cded1616fb69029e60b7b6b8de1e4d76996cbc922724fd704ebf84` | 19,001 |

#### v2.40 test build G hardware checklist (for the owner)
On build G (out/v240-g/sp404sx_up.bin), with something playing into the input:
1. Resampling, RDY and REC: EXT SOURCE held, and latched with HOLD: lit while the input is on, dark when it goes off.
2. On the pattern page while resampling, and with MFX held: the light as the input is.
3. MIDI EXT SOURCE (note 46 on the unit's channel) at RDY: the input heard, the light on, the recording not started;
   a pad then starts it. MIDI EXT SOURCE outside resampling: as before.
4. Build F's checklist once more, quickly (pan CANCEL; EXT SOURCE recorded; outside resampling as before).

#### v2.40 test build G on hardware (owner, 2026-12-20)
"The light works now." Owner's call: step F2 (EXT SOURCE on before resampling stays on) left out of v2.40 (one press
at RDY does the same; it would touch Roland's sampler set-up shared with sampling from the input). Release from G.

## Release v2.40 (2026-12-20)
- Release file = test build G byte for byte (rebuilt from cb455f5 and compared): SHA-256
  `a964f26d42cded1616fb69029e60b7b6b8de1e4d76996cbc922724fd704ebf84`, MD5 `a9f098950ac68b33f6b734cac51d7d61`, 19,001
  program bytes changed. docs/extrafirmware-patch.js regenerated (615 runs); patch.py and the web patcher's core
  (patcher-core.js under JavaScriptCore; no Node here) give the identical file; patch.py refuses the patched file.
- baseline.json: G's patch sites 0x0C084A44, 0x0C0F1ABC, 0x0C12F2A4 and .text.smpstub (0x0C0CE0A0); same.sh's
  default hash is G's ("same" verified). Every host test passes.
- Docs: CHANGELOG, README, INSTALL, STATUS, USER_GUIDE, TROUBLESHOOTING and the web page updated for builds C..G.

## POL notes share one velocity: step 0 (official image, read only; branch pol-velocity off main a711118)
Owner (2026-12-20, before publishing v2.40): in a POL bank, a new note at another velocity changes every sounding
note to that velocity, at once (a jump), from the pads and from MIDI. v2.40 is held for the fix.

a. **Cause (Roland's design, there since POL build B).** The voice start 0x0C093FB8 stores the velocity in the pad's
   head buffer +1 (0x0C094010; noted in POL's step 0, readers not traced then). Its one reader is 0x0C092A88(player,
   &level, &velocity, &mode): the pad's level through the table 0x0C0F6538 and HEADBUF(pad) + 1, raw. It is called
   (bsr, two sites: 0x0C0933B4, 0x0C09341E) from the audio mixer 0x0C093000 (a callback: pool words 0x0C09320C,
   0x0C0F6528), which mixes 32 samples a pass as sample x level x velocity >> 17 (per-voice arrays at +192 / +240 of
   its state) and refreshes every voice's level / velocity / mode from its pad after each pass. So the velocity is
   per pad, read every 32 samples: every voice of a POL source takes the newest note's velocity within a millisecond.
   test_poly passed because it models the slots' velocity (+20: only the steal reads it), not the mixer.
b. **No hook in the mixer.** The read is a bsr (no literal; no area of ours in bsr range), inside the audio callback.
c. **Design: the velocity in our own per-voice stage.** pan_fill runs once a block for every voice, knows the voice
   and already recognises a POL note's voice (chr_pv[v]: pad and key set). So:
   - chr_play starts a POL note with velocity 127 (R_PLAYNS): the pad's velocity byte stays 127 while the bank plays
     POL notes, whatever is played, so Roland's mixer scales none of them.
   - The note's own velocity goes with its tag: chr_st.tvel (a spare byte, +44), copied by chr_vstart into
     chr_pv[v]'s spare byte at the fresh start, before the first blocks are made (as the pitch and key are).
   - pan_fill scales a POL voice's frames by (velocity + 1) / 128 (unity at 127; Roland's is velocity / 127, linear:
     within 1 %): folded into the two glide levels for two-channel voices, a plain scale of L for a one-channel
     voice. A voice with no POL tag (every other pad, MON banks): exactly as now.
   - MON banks keep Roland's velocity (one voice: nothing to share).
d. **What it touches.** pan_fill and chr_vstart (hand assembly, .text.polstart) are in the pinned audio path: their
   bytes change, so the baseline's audio hashes for them change with this build, deliberately. The bit-exact host
   tests (test_resampler, test_stream, test_pan, test_stress) must stay as they are for every voice without a POL
   tag. Known difference: Roland's steal picks its victim by the slots' velocity band (+20); POL notes all read 127
   there now, so among POL notes the oldest goes first whatever its velocity (before: the quietest band first).

### POL notes' own velocity, test build H (untested on hardware)
Owner approved the step 0 design. Read further first: Roland's mixer 0x0C093000 multiplies sample x level (+192) x
velocity (+240) >> 17, the velocity the raw byte 0x0C092A88 copies: linear, so vel / 127 per voice reproduces it.
- POL starts at 127 (chr_play -> R_PLAYNS(kind, pad, 127)); the note's velocity in chr_tvel (one byte at the end of
  the heap RAM block, .ledram: chr_st is image data with no spare byte left, 52 B, and chr_tab after it is addressed
  by the audio path's chr_rseek; a first try with a chr_st field grew it to 56 B and moved chr_tab: caught by the
  audio-bytes check, and chr_st's size is now a static assert); chr_vstart (C reference and .text.polstart) copies it
  into chr_pv[v].vel at the fresh start (0 for every other start), restarts keep it.
- pol_fill (new, in chrd, the audio pragma region): the fill stubs' literal .Lc_fill now points at it: pan_fill as
  before, then a POL voice's frames x vel x 258 >> 15 (L for a one-channel voice, L and R for two); 127 and voices
  without a POL velocity: nothing. pan_fill itself is unchanged (it is pinned and full: inline it was 116 B too many).
- Audio path: only .text.polstart's bytes changed (3 instructions, 1 literal), its address kept: baseline.json's
  audio hash for it updated, every other audio item as in the baseline (chr_rseek included).
- Tests: test_poly (Roland's per-pad velocity byte modelled as the voice start writes it): a chord at 40 / 100 / 127
  keeps the byte at 127 and each note at its own (exact frames for the own-pitch note), a later block of the first
  note unchanged by the louder ones, the same key after an octave change, MIDI, 127 bit for bit, MON and a normal pad
  Roland's, a panned mono source as two channels (both sides): 5 shown failing first. Two older checks corrected to
  the new design (Roland's slot holds 127; a POL block = the MON block x 100 / 127). Every bit-exact audio test passes
  unchanged (test_resampler, test_stream, test_pan, test_stress).
- Known: Roland's voice steal picks the oldest note of the lowest velocity band (slot +20); POL notes all read 127.

| Build | MD5 | SHA-256 | Program bytes changed |
|---|---|---|---|
| v2.40 test build H default | `0ab9511dae59eb460e4f9f278a970ddc` | `961e76b0c24f47208c082e7f853b4a5aa3d08e98c3c21e349a75e361bc44a757` | 19,233 |

#### v2.40 test build H hardware checklist (for the owner)
On build H (out/v240-h/sp404sx_up.bin):
1. A POL bank: hold a soft note, then play a hard one, and the reverse: no jump; each note keeps its own loudness.
   From the pads and from MIDI; chords of 3..6 notes at mixed velocities.
2. Loudness: a note at a given velocity sounds as loud in POL as the same note in MON (switch CTRL 2 and compare).
3. A stereo source and a panned mono source in POL: velocity and pan both right.
4. Varispeed and octaves on a POL bank; a loop source; GATE releases.
5. MON banks, normal pads, chop slices, patterns: as before (velocity as stock).
6. Resampling a POL chord (build G's resampling checks once, quickly).

#### v2.40 test build H on hardware (owner, 2026-12-20)
"Velocity is good now." Reported with it: a dense pattern that plays in full loses voices when resampled.

### Voices while resampling: stock leaves 4 channels (read only; no change)
Arming a resample (the command at 0x0C0891F4: the sampler mode word 0x0CC1CB6C = 2, then 0x0C0841A4) sets up the
destination pad (R_GET 47; 1 or 2 channels by setting 49) and starts the recording through 0x0C084EE8(6, pad, level):
it asks the slot counter 0x0C084634 for 8 free slots (lack = 8 - (list 0 + list 8)), steals for them (0x0C0846E0),
then 0x0C084E1C(kind, pad, 8, channels) takes the recording's own 1 or 2 slots from list 4 (to list 5, then 6) and
moves up to 8 slots from the free list 0 to list 10 (state 6, the destination's pad) for the recording's time. So of
the 12 slots 4 are left: 4 mono or 2 stereo voices; a further start steals. Plain playback has 12. (The diagnostics
run of build 6a31f96 shows it: at most 4 channels while resampling.) The 8 is a constant in two instructions
(0x0C084EFE `mov #8,r4`, 0x0C084F16 `mov #8,r6`). Owner's call: left as stock and documented for v2.40; reserving
fewer would be an experiment of its own (the mixer, the 5-block ring per start and the card writes share the time).

## Release v2.40, from test build H (2026-12-20; replaces the release from G, which was never pushed)
- Release file = test build H byte for byte (rebuilt from 275b61f and compared): SHA-256
  `961e76b0c24f47208c082e7f853b4a5aa3d08e98c3c21e349a75e361bc44a757`, MD5 `0ab9511dae59eb460e4f9f278a970ddc`, 19,233
  program bytes changed. docs/extrafirmware-patch.js regenerated (613 runs); patch.py and the web patcher's core give
  the identical file; patch.py refuses the patched file; same.sh "same" on H's hash; every host test passes.
- baseline.json: no new patch site or stub section against G; the audio hash of .text.polstart is H's (build H).
- Docs: each POL note its own velocity; 4 voice channels while resampling (user guide, troubleshooting, changelog).
- The local tag v2.40 moved from a711118 (G) to this release's merge.

#### v2.40: final review of the published documents (2026-12-20)
- origin/main held two commits made on GitHub after v2.30 (GitHub Sponsors: .github/FUNDING.yml, a line in the web
  page's footer) that local main did not: merged (f300179), both footer lines kept. A push would have been refused.
- Corrected: "POL chords record with every note" (README, CHANGELOG, the page: within the 4 voice channels while
  resampling); "up to 12 voices" for POL (12 notes of a mono sample, 6 of a stereo or panned mono one); STATUS no
  longer lists per-note velocity under the early POL builds (true since build H); the MIDI note that doesn't start a
  recording at RDY (EXT SOURCE's); TROUBLESHOOTING's CTRL 2 wording (MON or POL); the guide's overview names EXT SOURCE
  while resampling; DEVELOPMENT's hand-written hook table, source layout and test list brought up to the code.
- Docs only: the firmware file, the patch data and the SHA-256 (961e76b0...) are unchanged; the local tag v2.40
  moved to this commit.

## A pattern's one-shot chromatic note outlives the pattern (v2.41; branch ptnstop off main at 6dbbc8c)
User report (SP-404SX, v2.40, web patcher): a pattern playing a chromatic source with GATE off; the pattern stopped
with its pad: the chromatic note played on at its pitch, the other pads stopped. Reproduced by the owner on v2.40.
a. **Stock's pattern stop**, read in the official image. The sequencer's state machine 0x0C0BB3B8 ends a pattern
   through 0x0C0BB374(n): n 0 / 2 nothing; 3..5 (its states of the pattern record page) the stop of every pad
   (0x0C090520 -> command 0, 0x0C083EC8, any kind); else (1: a playing pattern stopped or ended) command 8 with kind 2
   (0x0C08FE04): only the pads the pattern started. The note-off pass 0x0C0B307C sends an off for
   every note the sequencer holds, which ends only GATE-on pads (the engine forwards an off only with GATE on).
   Command 8: the handler 0x0C088D40 calls 0x0C083F3C(kind) through its literal 0x0C088D70 (loaded at 0x0C088D4A
   only): every slot with a pad (+12 not -1) and that kind (+16) stops its whole pad (0x0C084B74 =
   0x0C084400(pad, 1)), then the stopping lists' upkeep 0x0C084B8C. Slot +16 is written by the allocator from
   play_pad's kind and read only there (the voice code's other +16 accesses are stores).
b. **The cause.** chr_note played a pattern's chromatic note with R_PLAYREQ(REQOBJ, K_MIDI, ...): its voice is kind 3,
   so command 8 never matches it; with GATE on the pattern's note off still ended it (hence only one-shot). Chop
   slices go to Roland's handler as kind-2 pad notes: not affected. Roland's play request and play_pad use the kind
   only for that tag and for panel starts (kind 6: the current pad), so kind 2 changes nothing else.
c. **Owner's answers.** Match stock: a note played again by hand is the hand's and survives the stop. In POL only
   the pattern's notes stop (Roland's stop takes the whole source pad, which would end the keys' and MIDI notes too).
   A v2.41 test build on its own.
d. **The change.** chr_note passes the event's own kind (2 pattern, 3 MIDI; read once into a local: written as ev[1]
   at the call chr_note grew 4 B and its area had none left). chr_kstop on the literal 0x0C088D70 (kstop_stub,
   .text.kstopstub; sample task, as Roland's): for each playing slot of the kind whose pad is a POL source, that voice
   only (chr_vstopk: Roland's per-slot steps reset the slot's pad to -1, so Roland's loop no longer sees it; a stereo
   voice's second slot the same), then Roland's 0x0C083F3C for the rest. MON: Roland's as is (one voice: the note).
   One new patch site, 124 B + 32 B stub; the packer moved 34 functions to place them. Free 2,064 B (was 2,424 at G).
e. **Tests.** test_chroma: a pattern's chromatic note is requested as kind 2, a MIDI note as kind 3 (failed first).
   test_poly: slots carry their kind; Roland's 0x0C083F3C modelled (whole pad per slot); POL one-shot: a pattern's
   note, a key and a MIDI note at once, the pattern's stop ends only its note (key light dark, the others lit); a
   pattern's plain pad stops and a hand-played pad doesn't; a pattern's note played again by hand survives; a stop of
   another kind leaves it; MON: the pattern's note stops, a key played over it survives. With chr_kstop reduced to
   Roland's call, three POL checks fail. All host tests pass.
f. **Byte check** against v2.40 (rebuilt from 6dbbc8c, SHA-256 961e76b0... as released): 1,166 bytes differ; the 171
   of them that v2.40 left stock are the new literal and free pieces the packer filled (bdbc8, be258, be510, f11a0,
   0x0C0CED88.., the vtable block); build.py's area check passes.
g. **The diagnostics build** first failed build.py's "pointers into the reused test page method" check: its packer
   put kstop_stub inside cf568, and the check didn't exempt hook sites. Now a planned hook site may point there when
   it holds its own stub's address (as the vtable-block check already allowed); commit 756b326. The default build is
   unchanged by it (same MD5). same.sh still holds v2.40's hash (H) until the owner confirms A.

| Build (commits c6fd4be, 756b326) | MD5 | SHA-256 | Program bytes changed |
|---|---|---|---|
| v2.41 test build A default | `da17aa6fb83ebec1c61d5d4ba80552d7` | `4f744cbe5d943e492d667676021a9b2ea7a52ad941e09cc9af7ee12d29c584f9` | 19,389 |
| v2.41 test build A DIAG (identity 756b326) | `995b7177dc9c497bfb37c397189eced5` | `3d6c13cfbf9a8d77acf1b7528c4b5d2c86168ec6bc903212bb2012d21cae82d9` | 20,797 |

#### v2.41 test build A hardware checklist (for the owner)
On build A (out/ptnstop-a/sp404sx_up.bin; DIAG: out/ptnstop-a-diag). The version screen still shows 2.40 (it changes at the release).
1. On v2.40 first: a pattern with a chromatic one-shot source (GATE off), MON and POL; stop the pattern with its pad:
   the note plays on (the report).
2. On A, the same patterns: the note stops with the pattern, MON and POL. Also when the pattern ends by itself (no
   loop) and when REC ends a resampling recording with the pattern.
3. GATE on: as before (the note stops with the pattern).
4. POL: hold or play one-shot keys and a MIDI note on the bank's channel while the pattern plays, stop the pattern:
   only the pattern's notes stop; the key lights follow.
5. A key played by hand at the pitch the pattern is playing, then stop the pattern: your note plays on (MON and POL).
6. Plain pads and chop slices in the pattern stop as before; pads played by hand over the pattern play on.
7. A loop source (GATE off, LOOP on) in a pattern: it stops with the pattern too.

#### v2.41 test build A on hardware (owner, 2026-12-21)
"This works from testing." Baseline = A: baseline.json gains the site 0x0C088D70 and .text.kstopstub (0x0C0F11A0);
same.sh holds A's hash (4f744cbe...) and says "same".

## Release v2.41, from test build A (2026-12-21)
- Release file = test build A with the version text 2.41 (VERSION_TEXT ones digit `add #42`, 0x702A; baseline.json's
  version site with it): the unpacked image differs from A only at 0x0C0F1143. SHA-256
  `cda27cfce5a5618bf2249c8e3dcb73a1442b263eb6b5994bec50c23620020fd5`, MD5 `8ccfb65cc0cb1f31991acc56008e3598`, 19,389
  program bytes changed. Owner's check on hardware: version screen `2.41` and a pattern stop ("all checks pass").
- docs/extrafirmware-patch.js regenerated (617 runs); patch.py gives the identical file and refuses the patched one;
  the web patcher's core under JavaScriptCore (Node here is broken: a missing ICU library) accepts the official file,
  gives the identical file, recognises a patched one and refuses a modified input. same.sh "same" on the release
  hash; every host test passes.
- Docs: version and SHA-256 (README, INSTALL, STATUS, CHANGELOG, the page, the guide, troubleshooting, the issue
  template, DEVELOPMENT); the guide says a pattern's chromatic notes stop with it.

## Erasing chromatic notes and slices from a pattern (branch ptnerase off main at 7da413f; test build A confirmed on hardware, v2.42)
Owner's report on v2.41: while recording a pattern, DEL (`ErS`), then a chromatic or chopped bank: the pads don't
light, and holding one doesn't erase its notes. Base checked on an exported copy of main: same.sh "same", every host
test passes, free 2,064 B in 44 pieces (largest 468 / 420 / 336 B), gaps 668 B. Read in the official image; nothing
run on hardware.

a. **DEL.** The record page's event method 0x0C0C9064 (vtable slot 0x0C12EF40) -> buttons 0x0C0C8994. DEL is button 31
   (case 0x0C0C8DB8), taken in page states (+44) 2 and 3 only: it clears the page's held-pad flags (page +24..+37,
   0x0C0C8298) and, by the sequencer's state (0x0C0B9A8C(0)): 4 -> command 23, page state 3; 5 -> command 24, page
   state 2. Page states: 1 `REC` waiting, 2 recording, 3 `ERS`, 4 rehearsal `REH` (REC switches 2 / 4). Commands 23 /
   24 (0x0C0B9540 / 0x0C0B9590) set the word 0x0C13B280 to 2 / back to 1. The text: 0x0C0C8744.
b. **A held pad** is a page button, not a note: buttons 1..12 with the sequencer in state 5 (0x0C0C8B3A press,
   0x0C0C89F6 release) call 0x0C0B9B08(4 press / 5 release, bank shown, pad 0..11) and set / clear the page's flag
   +24 + pad. No "has a sample" test. 0x0C0B9B08 turns bank and pad into channel and note with 0x0C0F1658 (literal
   0x0C0B9D24, its only load 0x0C0B9B9E) and posts command 25 to the sequencer. The note path (tap 0x0C0B9E60,
   ptnrec_stub, the filter) isn't involved: the tap records only while 0x0C13B280 == 1.
c. **The match** is 0x0C0B8ADC, called by the playback dispatcher 0x0C0B8C0C (at 0x0C0B8CD8) while 0x0C13B280 == 2. It
   compares **note and channel**, not pads: the word 0x0C13B296 is 0 nothing held, 1 a list, 2 everything; the list is
   one channel byte (0x0C13B298) for all, and 13 notes (0x0C13B299.., 128 = free): 12 pads and EXT SOURCE (note 46).
   Command 25 (0x0C0B972C) fills it; a release takes out every entry with its note, whatever its channel.
   - **The cause of the report's second half:** a key's pad is listed as its plain pad note (channel 0 / 1), but the
     pattern holds (60 + semitones, channel 2 + bank), a slice (its note, channel 12 / 13): never equal.
   - The same reading says that on v2.41 a held key or slice pad does erase that pad's *plain* notes.
d. **The removal.** In that state every event of the pass is played (0x0C0B2FB8) and given to the recorder's output
   (0x0C0B892C), as recorded notes are; a matching one is neither, so the new pass is written without it. Of a
   matching note off, 0x0C0B8BF0 still forwards it to the engine, which lets it through if that note is on its list of
   sounding notes (0x0C0B2F20) and then, for our notes (no pad), without the GATE lookup, to chr_note, as in playback
   today. So a sounding note that is erased ends as it would have without the erase (GATE on: at its note off; GATE
   off: at its end). Not run in an emulator or on hardware.
e. **HOLD** (button 14): 0x0C0B9B08(2) sets 0x0C13B296 to 2 = everything: ours too, silent ones included. Release (3):
   back to the list. Confirmed on hardware (v2.41, 2026-12-23): HOLD in `ErS` erases chromatic notes and slices too.
f. **The lights.** In page state 3 the page draws only the pads being held, from its own flags (0x0C0C8424 ->
   0x0C0D1284), at each press and release and every 100 ms: no sample, no note and no bank is asked. The playing pads'
   mask (ledmask_stub) isn't used by this page at all. No hook of ours is on this page's events, and Roland's light switch
   (0x0C0BDCCC, through our padled_stub) acts on the play and resampling pages only. So a held key or slice pad should
   light on v2.41 already; the owner looked again (2026-12-23): it does, in every kind of bank. No light fix needed.
g. **MIDI while erasing** erases nothing on stock: the list is filled by command 25 only, posted by the page only; and
   it isn't recorded (0x0C13B280 is 2).
h. **Bank change** with a pad held (buttons 15..19): 0x0C0C82D4 first releases every held pad with the *old* bank: fine
   for ours too. **DEL with a pad held** (stock): the page forgets its flags and ignores the later release (the
   sequencer isn't in state 5), but commands 23 / 24 don't clear the sequencer's list, so that note still counts as
   held at the next `ErS`, until its pad is pressed and released there. HOLD the same. Read, not tried.
i. **Tasks.** 0x0C0B9B08 runs in the UI task (its three calls, 0x0C0C82F0 / 0x0C0C8358 / 0x0C0C89E2, are all the
   record page's), so nothing here can run before the update check. The match and the dispatcher run in the sequencer.
j. **A second copy.** Erased events are left out of what the pass writes (d), whoever they belong to, so ours stay out
   as a pad's do. The way from that output to the file at CANCEL wasn't traced.

**The brief's leads.** Wrong: 0x0CDADEC0 (each pad's last start tick, so one pad doesn't start twice on a tick; not
held pads); 0x0C13B294 (both recorder branches only record; not the erase); a held pad through ptnrec_stub (no); the
lights asked of a mask (the page's own flags). Right: page state 3 is erasing; the dispatcher is where notes are
removed; the match can't find our notes because of how they are stored (by note and channel, not "no pad").

**Design.** One new site: the literal 0x0C0B9D24 (0x0C0F1658, loaded at 0x0C0B9B9E only; UI task) -> a stub -> a C
function: Roland's conversion, then for a key of a chromatic bank channel 2 + bank and note 60 + key + the octave,
for a slice channel + 12, else unchanged. Nothing changes when not erasing (no other caller of that literal), nor
without a chromatic / chopped bank. No RAM, the sequencer's code untouched. Size: the function 120 B in a scratch
compile, the stub about 30 B: **about 150 B**. The defaults that don't fit it:
- **Plain pad notes under a key or slice** can't be erased with it: the list has one channel. With this fix they stop
  being erasable while the mode is on (on v2.41 they are, c). They still go with HOLD, or with the mode off for the
  bank. Doing both means replacing Roland's match 0x0C0B8ADC for everybody: more risk, not recommended. The owner
  agreed to leave them out (2026-12-23).
- **A slice pad and a pad above the last slice held together:** the last one pressed gives the channel for both. (On
  stock, EXT SOURCE held with a pad of banks F..J has the same flaw.)
- The octave can't change on the record page today, so a release always finds its press.

**The octave on the record page** (owner's wish, 2026-12-23: SHIFT + TIME/BPM there opens the chromatic menu). Looks
possible, a separate piece of work: the page's event slot 0x0C12EF40 (a new site, UI task); TIME/BPM is button 40 there
(its own tempo view, SHIFT not looked at). Roland's temporary text (0x0C0D0150) stays 1.6 s, the page's 100 ms redraw
waits for it: the menu's texts could use it. The page also uses the knobs, so CTRL 3 must be taken only while the menu
is open. An octave change while a key is held in `ErS` must be refused, or the release misses its press (c). Size: not
measured. The owner agreed: its own build, after this one.

### Step 1: test build A (2026-12-23, code at a548514)
As designed: `chr_ptnera` (feat/chroma.c, 124 B) through `ptnera_stub` (28 B) at the literal 0x0C0B9D24: **152 B**, no
RAM. The panel's own literal to the same converter (0x0C0F190C) still points at Roland's. EXT SOURCE (pad 12) never
gets there: 0x0C0B9B08 handles it before the conversion; it ignores the converter's return value.

| build | SHA-256 | MD5 | file | program bytes changed | free | gaps |
|---|---|---|---|---|---|---|
| A | `85e3425202b4af8b2d30180355bfaebddb08b4661c05d27897c8a716187951a2` | a41ff095b4323666d64f9bed07b07ec0 | 482,960 B | 19,539 | 1,912 B in 43 pieces (largest 468 / 420 / 336) | 668 B |
| A, `DIAG=1` | `742fb3cfbc6c1853877ba3d5bc0476ef3567b901e934fed690a1f1ee2f00307d` | 6138944f6458d71cb15d078ba07c7745 | 483,712 B | 20,946 | 668 B in 24 pieces | 0 |

- **Against v2.41:** 625 program bytes differ: 3 at the new site, the rest inside our areas (the packer moved a few small
  functions between chrl_m, be258, bffa0, polf2, and the pointers to them follow). None elsewhere. The version screen
  still says 2.41.
- **Host tests:** the new checks (test_chroma.c, test_chop.c, with mock_erase.h: the held list, the match, HOLD and a
  pass as traced above) gave 9 and 6 failures with v2.41's behaviour, none with the fix. The whole suite passes, the
  earlier tests unchanged. mock_erase.h is our reading of Roland's code, not the hardware.
- `same.sh` says "differ" with A's hash until the owner confirms A: expected.
- `src/tools/ptndump.py` lists a pattern file's notes. Tried on made-up data only.
- The site table in DEVELOPMENT.md still had the version text's v2.40 value; regenerating it corrected that row.
- Two builds at once must not share a checkout: both write `build/` (a false link error here). Use a clone each.

### Step 2: hardware checklist for test build A
On copies of patterns you care about. The version screen still says 2.41. "Erase" = while recording, DEL (`ErS`), hold
the pad for a full pass, DEL again to go back to recording, CANCEL to save.
1. **Normal bank:** erase with a pad, with two pads, with HOLD; CANCEL: all as on v2.41.
2. **`MON`:** record a melody, erase one key: only that key's notes go. The held pad lights, as in 1.
3. **`POL`:** record chords, erase one note of the chord; then hold two keys at once: both go, the rest stays. Hold the
   source's own pad: only its own pitch goes.
4. Hold a key for part of a pass: only the notes passing by while it is held go.
5. Notes from two octaves (record, CANCEL, change the octave in the chromatic menu, record more): only the octave set
   now is erased. CANCEL, change the octave back, record again, erase the rest.
6. MIDI notes on the bank's channel, inside and outside the 12 keys: a key takes the MIDI notes at its pitch; HOLD takes
   the rest.
7. **Slices:** as 2, in a bank of A..E and one of F..J. Re-chop to fewer slices and try a pad above the last one: it
   erases plain notes only.
8. A pattern recorded on v2.41: its chromatic notes and slices can be erased. One from before v2.40 whose bank is
   chromatic now: its plain pad notes stay (agreed), and go with HOLD or with the mode off.
9. Turn chromatic or chop mode off: the pads erase their plain notes. Turn it on again: its own notes are still there.
10. Erase a long note while it sounds (GATE on, GATE off, a loop source): nothing sounds on longer than without erasing.
11. Hold a key and change bank: nothing stays held. Hold a key, press DEL, let go, DEL again: that key may still erase
    until it is pressed and released once in `ErS`. That is Roland's behaviour (h): compare with a normal pad.
12. After DEL again: keys and slices record and play back as before.
13. CANCEL, power off and on: the erased notes stay gone. `python3 src/tools/ptndump.py PTN00001.BIN` agrees.
14. Quantize, a pattern chain, a pattern while resampling: one quick pass.
15. The `DIAG=1` build: 3 and 10 with the pattern looping for a minute; send its DIAG.BIN.

#### v2.42 test build A on hardware (owner, 2026-12-23)
"I tested and this works for me." No item-by-item results, no DIAG.BIN and no pattern file were given.

## Release v2.42, from test build A (2026-12-23)
- Release file = test build A with the version text 2.42 (VERSION_TEXT ones digit `add #43`, 0x702B): the unpacked image
  differs from A only at 0x0C0F1143. SHA-256 `ef90446680532bb2814faaa07496fa833d8c132bdc4e0cabbb4503861eabd3c0`,
  MD5 `f2efe2b35b3fa3b319cb09d903367585`, 19,539 program bytes changed. baseline.json gains the site 0x0C0B9D24 and
  .text.ptnerastub (0x0C0BFFA0), and has the new version site.
- Superseded before it was merged: the owner wants the octave on the record page in v2.42 too (2026-12-23), below.

## v2.42 test build B: the octave on the pattern record page (2026-12-23, code at 904d9a6)
Owner's answers: octave only (no channel, no OFF / MON / POL); it stays shown until TIME/BPM; space agreed on an estimate
of 200 to 250 B; TIME/BPM blinks as in the chromatic menu.

**Traced** (record page, UI task). Buttons 0x0C0C8994, press table 0x0C0C8A88: 40 (TIME/BPM) toggles the view (+40) 4 / 0
and doesn't look at SHIFT; 39 view 3; CANCEL 34 leaves. Knobs 0x0C0C8E28: CTRL 3 (id 2) does nothing in views 0 and 4.
The redraw 0x0C0C8744 (each refresh, slot 0x0C12EF58 = 0x0C0C91C4) writes the text and LEDs 14, 15, 21, 22 every time.
Entry and exit set the state (+44) to 0. HOLD's state per pad: 0x0CE327DC (3 = latched).

**Design** (`chr_rec`, `chr_octshow` in feat/chroma.c): two vtable slots, one function. Roland's method runs, then the
octave is drawn over it with TIME/BPM blinking (the way the mute menu blinks MARK). chr_st.menu 3 = open. While open the
page's view is kept at 0, so CTRL 2 can't set something not shown.
- CTRL 3 is ignored while a pad is held or latched: a release must give the note its press gave.
- DEL in a chromatic bank first lets go of the pads held (Roland's 0x0C0C82D4), so the sequencer keeps no stale key (h).
- CHROMA.BIN is written about 1 s after the page is left: the refresh holds the save timer back.

| build | SHA-256 | MD5 | program bytes changed | free | gaps |
|---|---|---|---|---|---|
| B | `c9f2401af020c11401433beefff18d9c4b32a40dabc4df0b82db2d224c04acfd` | b9f985a4fd57ebb23cbb9df538a3dcc4 | 19,973 | 1,468 B in 43 pieces (largest 468 / 312 / 160) | 668 B |
| B, `DIAG=1` (no octave menu) | `ad05acdad9f5aec1d58a51a899144499ff904796feeb15ed9f200682bb26b2d3` | 749082a3b15e3a8a1a834e32cf705673 | 20,946 | 668 B in 24 pieces | 0 |

- **Size: 444 B**, well over the estimate (a first version was 544 B); with the erase fix 596 B. The add-on host (1,644 B)
  doesn't fit in what is left without freeing space.
- Against test build A: 1,086 program bytes differ, all inside our areas, at the two slots or the version digit (2.42).
- The packer finds no place for it beside the recorder, so diagnostics builds leave it out.
- Host tests: 16 of the new checks fail with Roland's page alone, none with the code; the whole suite passes. The page in
  the test is a model of the above, not the hardware.
- The release files for ef904466... (patch data, README, INSTALL, CHANGELOG, same.sh) don't match B: redone after its OK.

### Hardware checklist for test builds B and C (the version screen says 2.42)
1. Record on a pattern with a chromatic bank shown. SHIFT + TIME/BPM: `o 0` (or its octave), TIME/BPM blinks evenly.
   CTRL 3: `o-2` .. `o 2`. TIME/BPM: `REC` is back, the light is off. TIME/BPM again: the tempo, as before.
2. Play keys while it is open, change the octave, play again: heard, recorded and played back at the right octaves.
3. DEL (`ErS`), SHIFT + TIME/BPM: choose an octave, hold a key: only that octave's note goes. Change it, erase the other.
4. Hold a key and turn CTRL 3: nothing changes. The same with a key latched by HOLD. Let go, turn it: it changes.
5. Bank buttons while open: another chromatic bank shows its own octave; a normal bank closes it.
6. Hold a key in `ErS`, press DEL, let go, change the octave, DEL again: nothing is erased until a key is held.
7. CANCEL while open: the pattern is saved, the main screen is normal. Power off and on: the octave is as set last.
8. `MON` and `POL`; a stereo source with several notes playing while CTRL 3 turns: no dropouts.
9. A normal bank: SHIFT + TIME/BPM, TIME/BPM, CTRL 2 / 3, DEL + pad: all as on v2.41.

### Test build B on hardware (owner, 2026-12-23), and test build C (code at dc3920c)
"The deleting works", but with the octave open in `ErS` the display flickers between it and the pattern's step.
- **Cause:** the page's message method (slot 0x0C12EF50 = 0x0C0C90E0): message 5, at the sequencer's steps, calls the
  redraw 0x0C0C8744 and nothing else; the octave came back only at the next refresh. The third of the page's ways to
  redraw (events and the refresh were covered). It is the same while recording.
- **Fix:** `chr_rec_msg` leaves message 5 out while the octave is open; other messages are Roland's. The refresh still draws
  Roland's page and then the octave, at once, so the page's lights go on.
- PLACEMENT now names the stubs of the pattern's stop and the erase, so they stay at their confirmed addresses.

| build | SHA-256 | MD5 | program bytes changed | free | gaps |
|---|---|---|---|---|---|
| C | `7f3eb2654bf3ea71e5e5081152444d942b8ae93dda80b79b33b3cb689a3c7f49` | 873a89aa1a10de24c0271c437067e6ca | 20,027 | 1,420 B in 43 pieces (largest 468 / 256 / 160) | 668 B |
| C, `DIAG=1` (no octave menu) | `da2fd77579f5da75ad8d7a82d4a25fa3571a8514e9ca7cfe8674ed92a6766d76` | ad3db4d47759158e766ae33fa0d39df1 | 20,946 | 668 B in 24 pieces | 0 |

The fix is 48 B; the menu 492 B in all. Against B: 257 program bytes differ, all inside our areas or at the page's three
slots. The new check fails without the fix; the whole suite passes.

### Test build C on hardware, review, release v2.42 (2026-12-23)
"This works!" (owner). Release file = test build C, byte for byte.
- **Review** of the whole change since v2.41: nothing to fix. Read again: Roland clears HOLD's state of a key at its release
  (0x0C0F1DA4), so CTRL 3 doesn't stay blocked after a GATE key; EXT SOURCE never reaches the converter.
- **Emulator** (404Next's, scripted sessions, not in the repository), all pass on C: the octave read 40 times in a row at `REC`
  and `ErS`, also with a key held and after CTRL 3; TIME/BPM blinking and dark again; erasing one or both of two octaves,
  `MON`, one octave in `POL`, a normal bank's note; a key held or latched against CTRL 3; a key held across DEL, both ways;
  changing bank, leaving while open, the chromatic menu afterwards; the octave saved 1.5 s after leaving. Build B fails
  the first two, as on hardware.
- baseline.json has the page's three slots and .text.recstubs (0x0C0AA5F0); patch data, same.sh and the docs are on C's hash.

## Slices in step entry (3.10, stage 6; emulator only)

Code: `steps/steps.h` (se_pad, se_is, se_first), `steps/steps.c` (st_slice, st_smp). Only `STEPS.PLG` changes: 5,628 bytes,
6,368 of its 12,288 of memory; the update file is the same to the byte.

- **Which pads are slices now** is read from 1.07, not from chop mode: PADPTR[pad] is the pad's own PAD_INFO entry, except
  while chop_set has it on a slot's entry. That is chop_slot's answer without its address, which the packer chooses, and
  without a new word in the interface. chop_live's cases agree: when Roland reads PAD_INFO again it puts every pointer
  back. The one difference: during Roland's own PAD_INFO save, until chop_repoint, a slice reads as a plain pad. build.py
  checks that plugin.h has roland.h's two addresses.
- **Asked every time** (st_smp), so a bank whose slices are placed after the pattern was opened, just after power-on, is right too.
- **A hit keeps its record's bytes 1, 2, 4 and 5** as read, and se_pad says what it is on. Before, a pad's note was written anew:
  bit 7 of the channel (recorded by MIDI), the release velocity and a velocity of 0 were lost. Byte 3 is written as 0, which is all
  1.07 puts there.
- **A chopped bank that is chromatic too:** its pads are keys on the panel, but a pad below the slice count is chosen as a slice.
- **The pads' lights:** 1.07 lights the pad SUB PAD chooses while it sounds. The page set only what had changed, so that light
  stayed as a step that wasn't there. On and off are now set at every refresh; a blink still only once.
- Tests: test_steps.c (test_slices), `crates/four0four-next-machine/tests/steps.rs`.

To try on hardware: chop a bank, enter two slices and a plain pad in a new pattern, REC, CANCEL, and play it; chop again into fewer
slices: the pattern follows; chop mode off: only the plain pad plays; on again; open a pattern recorded live from slices.

## Live resample (3.10)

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
  empty pad). Sound alone never starts it. 3.10 calls request(2) there instead (the page's literal 0x0C0CAB40).
- Muting: the note handler 0x0C089330 drops every event while the mode byte is 1 (standby, set by 0x0C084074), unless
  0x0C08FDDC started a recording. Then it asks the page shown (0x0C0BEB60 -> vtable +60) whether the event's kind
  may sound: pattern notes are kind 2, pads kind 6; answer 0 all, 1 only kind 6, 2 none, 3 all but kind 6. The resample
  page (0x0C0CB170) answered 2 in state 1 (choosing) and 0 otherwise; 3.10 answers 3 in states 1 and 2 and drops
  the standby check (bra at 0x0C08934C). Line-in's page (vtable 0x0C12F4F4) stops the pattern itself at its first REC
  and keeps its pads silent in standby.
- Space: every code area of the image is full in 3.00, so all of it is in place (16 halfwords, `LIVE_RESAMPLE`).

### The combined resample (3.10, stage 5; emulator only)

Code: `feat/resmp.c`, whose comments say how each part works. What was found on the way:

- **The start** (rsp_first). 1.07's sequencer plays the first note 6 to 8 ms after it is asked to start (state word
  0x0CDAA508: 1 asked, 2 running a millisecond later, the note up to 6 ms after that). Recording from the press gave 512
  frames of silence, against 192 with 1.07's own start. So the armed recorder's "start on the first event" word
  (0x0CC1CB9C) is set, nothing else being able to play by then, and the pattern's first note starts it as on stock. For a
  pattern that begins with a rest, the page's final REC follows 8 ms after the start is asked.
- **Over a pattern already playing.** A stop asked of the sequencer waits for its next clock (15 ms and more); choosing a
  pattern right after it (0x0C0B9BD4) ends it at once. The voices then fade over some 800 frames (18 ms). Without a wait
  the new pad began with that fade; the UI task waits 20 ms (0x0C0BDD00). An effect's tail is not waited for.
- **Measured** (`crates/four0four-next-machine/tests/resample.rs`), frames before the first sound of the new pad: 1.07
  with a pad 192; a pattern alone 192; over another pattern, pressed at four places in it, 192 each. The first 200 frames
  of the sound are those of 1.07, and nothing of the old pattern is there. A rest of one beat lasts one beat.
- **The effect buttons.** The word at 0x0CE327C8, called pattern mode here, makes an effect button act on system setting
  11, which is the **input's** effect, not the pattern's: with it at 1 the button lights and the pattern stays dry. A
  pattern's notes take the effect by their own pads' flags (parameters 62 + pad), and turning an effect on clears those of
  every other pad. After the choice of the destination that is all of them, since the empty pad gets none. So upstream's
  build D, which sets the word, lights the button without an effect on the pattern: rsp_fx then sets the flags of all
  pads but the destination. In the emulator, all five buttons change what is heard and recorded, on both pages.
- **EXT SOURCE.** Its handler (0x0C0F194C) asks whether the page shown lets pads sound (0x0C0BDD28, kind 6), which the
  resampling page refuses until it records. rsp_extok says yes once the destination is chosen; pads stay silent.
- **A full card** on the pattern page: `FUL`, then the play page, the pad kept, the pattern playing on.
- `aa5f0`, never run on hardware, stays empty: rsp_ptnmsg and rsp_refresh are placed in `chrd`.

To try on hardware: a pattern started with the recording, alone and over another one, ten times each, listening to the
start of the pad; the same with a delay or reverb on (its tail is in the pad); each effect button and MFX turned on while
the destination is chosen, while recording, and on the pattern page, then a pad played and the button again; the effect on
the input with EXT SOURCE on; EXT SOURCE turned on before the recording; a slow card.

## Backups with the sidechain and the drums (3.10, stage 6; emulator only)

Code: `browser/host.c`, "backups", with the loading in `ext.c` (ext_load) and `feat/backup.c` (bk_job). How 1.07's own
backups work is in "Backups" above; found since:

- **Any path can be packed.** Save (0x0C08135C) builds its list at 0x0C164FD4, 256 paths of 256 characters, sorts it by
  path, adds up the sizes (262 bytes more a file, and 1 MB), compares the sum with the card's free space (0x0C0D2E44, through its
  own literal 0x0C081410), then opens each path. In a container the path has no first `/`, and each pair of bits of its
  bytes is swapped, as in all the container. Load puts the `/` back and creates the file, wherever it is.
- **Load gives up at the first file it can't create**, and it creates no folder. By then SMPL and PTN are deleted. So a file
  in another folder must be the last: k_free adds `DRUMS.BIN` in the call for the free space, after the sort (by path,
  `/404NEXT` would come before `/ROLAND`, and a card without the folder would lose every sample). 1.07 itself, on such a card,
  restores all but the drums, shows nothing special, and doesn't read PAD_INFO again (the page does that only after a
  whole Load): a power cycle does. Ours makes the folder first: bk_job, when the extension isn't there.
- **The words k_free changes** are Save's own, just before the two it passes (its stack: the count at +16, the sum at +20
  and +24, the free space at +32 and +36).
- **A Save needs an empty slot;** the page doesn't let a used one be chosen.
- **1.07 stops and restarts its audio around a Load** (0x0C08FCF0, 0x0C08FCE4), and the mixer pointer 0xFFF80F94 is its own
  mixer's again afterwards. The sidechain, linked by its own account, was out of the chain until power-off, before this
  stage too. mix_keep (`browser/mixchain.h`) puts the chain back from the tick. A reverse and a resample leave the pointer
  alone (checked).
- **The extension is loaded by a Save or a Load** if it wasn't yet: 9.6 KB, then the plugins, once. This is what takes the
  code out of the update file, which keeps 108 bytes of it. The tick loop is off, as for the fork's own files.
- **Not covered:** a change in the drums made while a Load runs (the pads do nothing then), and a card whose folder is there
  but not `BROWSER.BIN`: its Save leaves both files out, its Load brings both back.

To try on hardware (copy the card first): a Save with a chopped bank, a sidechain and the drums on it, all changed, and a
Load: all as saved, at once; the sidechain heard; the same with the drums playing during the Load; the Save as the first
thing after power-on; a backup of 3.00 or 1.07: the drums as they were, the sidechain off; a nearly full card: `FUL`.

## Pattern render (3.10, stage 7; emulator only)

Code: `render/render.c`, a plugin, whose comments say how each part works; how 1.07 plays a pattern and how its engine is stepped is in
`docs/firmware/patterns.md`. The update file changes only in the heap's start and the interface's version. Decided or found on the way:

- **Dry means the pads alone.** The render calls 1.07's mixer itself, not the chain of hooks, so neither the sidechain nor the drums are in it, and
  the drums stand still meanwhile. "Exactly as the pattern's pads sound" is then what the pads give with nothing added.
- **Where it starts and ends.** It starts at the block after the one in which the player deals with tick 0, whatever came before; no fixed count.
  It is passes × length frames long, to the nearest (for a mono pad the nearest even number: 1.07 keeps a pad's points in units of 4 bytes).
- **The seam.** The sequencer goes on into another pass until the voices that sounded at the end are over, 8 passes more at most, then a fade of 1,024
  frames. They alone are heard meanwhile: any voice that has started a note since is muted by its level for the block. What they give is added to the
  file from its start. So a pad cut by its mute group, or struck again in the next pass, is cut there too.
- **The late start.** The render probe's first notes were 928 or 992 frames late on the SP-404A. Reproduced with a slow card in the emulator: see
  patterns.md. The render waits for the card's answer before time goes on.
- **The file** is `SMPL/RENDER.TMP` until it is whole, then takes the pad's name, and the record is written: start and end, GATE and LOOP on, both BPM the
  render's. The temporary file is deleted by a CANCEL and an error; after a power cut or a card pulled out, when the menu first opens. The import isn't used:
  it takes half the sample's length more.
- **The fork's speed table.** A pad whose sample changed takes the speed of one with the same fingerprint, its length and format, which
  two renders of the same pattern share. The render sets its pad's entry itself (vari_tab, vari_dirty_ms: build.py checks the addresses).
- **MIDI SYNC** is off while it renders, and the setting comes back. MIDI notes are refused through the gate's pointer (0x0C0F2784).
- **A pattern that plays** is stopped and doesn't start again. The pattern chosen and the tempo come back.
- **Mono** is the average of the two sides, where 1.07's own mono sampling keeps the left one.
- **RAM.** 7,984 of the slot's 12,288 bytes, and 36 KB of 1.07's heap while it renders. Every pad with a sample costs 592 bytes of the heap, its open file.
  With all 120 full and a render running, 1,208,696 bytes stay free.
- **Tests:** `crates/four0four-next-machine/tests/render.rs` (the same samples as 1.07 plays), `render_edges.rs` (what else goes on), and the sessions
  `render-*.toml`.

To try on hardware, with the card copied first:

1. The same pattern rendered twice, and once at 60 and 200 BPM: do the notes start with the pad, with no silence before them? Send the pads' files if not.
2. A dense pattern of long stereo pads with Time Modify and varispeed: how long it takes against the pattern, and whether it sounds the same. Then on the
   slowest card there is.
3. The pad held for a minute with a metronome or the pattern beside it: the loop has no click and doesn't drift. A long sound across the end.
4. Chords, slices, mute groups, a pad struck again quickly, REVERSE and pan, against the pattern as heard.
5. Silence while it renders, headphones on; the drums playing before: they go on after.
6. CANCEL early, late and at 99; the card pulled out; a nearly full card: `FUL`. The pad stays empty, and 1.07 plays as before.
7. MIDI clock and notes coming in during a render, and MIDI SYNC as it was after.
8. 8 passes of a long pattern, then a power cycle, a Backup Save and a Load: the pad is as it was.

## 3.10's release (stage 8)

**Notes that kept sounding.** Looked for with `tests/pol_load.rs`. Two causes, both also in upstream's 2.41, both fixed in `feat/chroma.c`:

- **A key let go on another page.** 1.07 tells the page shown that a pad is up. After PATTERN SELECT, say, that is not the chromatic one, so the key
  was taken for a plain pad and its note played on, in `MON` as in `POL`. `chr_release` now looks for the key's own note whatever the page.
- **MARK on a held `POL` key.** MARK starts the note again, in a voice that belonged to no key, so letting go stopped nothing. `chr_owner` gives it the key.

`chr_owner` and `chr_menu` are in the piece at `aa5f0`, empty until now; `build.py`'s placement changed, none of its checks. 808 bytes are free in 44 pieces.

**The stuck note upstream reports** (one channel of a stereo voice, with an empty queue) was not seen. `search_for_a_stuck_note` (ignored: it is long)
draws sessions of fast chords: 4 to 20 s stereo sources, GATE, LOOP and REVERSE on or off, +1 and +2 octaves, with or without resampling, the drums, a pattern and
other pads, on cards that answer in 0 to 8 ms. 103 sessions: 87 left nothing, 16 ended in the overload below, none left a note otherwise.

**An overload that didn't end; fixed after the machine showed it.** Fast `POL` chords two octaves up, on a long stereo source with GATE and LOOP: notes
played on after their keys, and pads, REC and CTRL 2 `OFF` went unanswered until power-off. All 16 sessions that ended in it had a card of 1.5 ms or more:

| The card answers in | Sessions | Overloaded, before the fix |
|---|---|---|
| 0 ms | 17 | 0 |
| 0.3 ms | 18 | 0 |
| 1.5 ms | 24 | 1 |
| 4 ms | 25 | 8 |
| 8 ms | 19 | 7 |

- **On the SP-404A** (the robot, 2026-12-26) it takes less: four pads changing every 250 ms for 10 s, or every 70 ms for 30 s, left notes sounding.
  In an earlier run a resample stayed at `rEC`, with no button answering. The emulator is too fast: it counts one cycle an instruction and no wait for the
  memory. With its processor at half speed and a card of 1.5 ms it does what the machine did, the frozen `rEC` included.
- **Why.** A voice's start reads the card, and that read makes the queued blocks until none is left (`0x0C094E78`). Under this load blocks are queued
  faster than they are made, so the call never came back (seen open for 57 s), and the sample task came to no release. One cause for both faults.
- **The way out** (`chr_fillbrk`). Such a call now makes what was queued when its first block was done, then leaves and raises event 2048 again. The same for the
  call that a voice makes before it is set up again (`0x0C094E84`): none of that voice's own blocks may be left, and all of them were queued by then.
  The notes on "issue1" above are about something else: that build made blocks from inside a fill. Leaving a nested call early had not been tried.
- **Leaving wasn't enough**: each start still costs up to 0.4 s, and starts for keys already up kept the task behind. `chr_request` now drops a key's
  note when its pad is up before its turn comes (GATE on, `HOLDST` 0). Not SUB PAD's, not MIDI's. Step entry plays pads of banks that aren't the
  panel's, so `st_request` marks them down for the time of the call.
- **Tried and dropped:** leaving a card read's call after a single block. The starts were shorter, but the same 30 s of notes didn't get to its end.
- **What stays.** Under such playing the task is late: at half speed the last notes end up to about 2 s after the last key, and blocks come late, which can be
  heard. When nothing waits, nothing changes: at the emulator's own speed, three or four held notes changing
  every 250 to 300 ms make as many blocks as before, none later.
- **Searched again:** the 40 sessions of `POL_SEEDS=5..45`, 11 of which had not ended before. All end now: 35 at once, 4 within 8 s, and one after 27 s
  (`rEC`, a pattern of quick chords and a card of 8 ms: the pattern had stopped, its notes were still in the queue). `OFF` ends that at once, and the search
  still reports it, as it allows 20 s. Two of the sessions that had not ended, 9 and 11, are now in the quick tests.
- **With the processor at half speed**, a card of 1.5 ms: silence 1 s after the 30 s of fast notes, less than 2 s after the 10 s; the part that froze goes to its end.
- **Confirmed on the SP-404A** (2026-12-26, the robot's whole script): silence 1 s after the last key in both, and the part that froze goes to its end, 12.5 s
  recorded without a gap. The renders are the emulator's byte for byte.
- **A render that started late, once** (first run, an earlier build): 640 frames, 14.5 ms, into the pattern, the rest identical. 19 other renders on the machine started
  in time. Not reproduced, not at half speed either; cause unknown.

**Files of different versions**, tried with the real files: 3.10's update file with 3.00's `BROWSER.BIN`, or the other way round: SHIFT + SUB PAD does nothing.
A `.PLG` of another version: its name isn't in the menu. Nothing crashes.

**`DIAG=1` no longer fits.** What finds no place takes 3,092 bytes; the pieces where code may go have 2,468 left: 624 short at least, and splitting makes it worse.
Leaving out `diag_trace` (332 bytes) isn't enough. To record on hardware, build it with a feature left out, or make it a plugin.

**To try on hardware:** [`docs/plans/hardware-test-3.10.md`](../../docs/plans/hardware-test-3.10.md) replaces the lists at the end of the parts above. The kit is
made by `scripts/hardware-test-3.10-kit.sh`.

**The test robot** (`src/firmware/robot/`, `build.py --robot`, never released) does that test alone. It is `BROWSER.BIN` with a player added, so the update file and the
plugins on the test card are the release's, byte for byte.

- **Buttons and knobs** go in where 1.07's scans report them (`0x0C1389C8`, `0x0C138998`), from the UI task's knob scan, as the WSP probe's did on the SP-404A.
- **It waits for the display**: 1.07's three digits are at `0x0CDAA4AC`, the blinking dots apart, at `0x0CDAA4B9`.
- **It listens** to the block 1.07 has just mixed, all four buses, at the end of DMA channel 0's block: sidechain and drums in, effects and outputs not.
- **Its script** is `scripts/hardware-test-3.10-robot.txt`, made into `/404NEXT/ROBOT.IN` by `scripts/robot-script.py`. A part that fails is noted, with what the
  display showed, and the next one goes on.
- **It brought about the overload above** on the machine and, before the fix, in the emulator with a slow card.
- `examples/hardware_kit.rs` has `robot`, which plays it in the emulator for the reference.

## Playing in step entry: live edits and probabilities (after 3.10; the robot's checks pass on the SP-404A)

Code: `steps/steps.c`, "playing", and `steps/steps.h` (the file's bytes, the draws). How 1.07 plays a pattern, addresses only:

- **A queue.** One task reads the pattern ahead and queues records of 8 bytes (0x0CDAA79C: write and read indexes, then 512
  entries); another takes them out in time (0x0C0B3EBC). Before a tick's notes comes a mark, for which it calls 0x0C0B5A04
  through the literal 0x0C0B40E0 and adds 1 to 0x0C13B234, which goes back to 0 with the pattern. Every other record goes to
  0x0C0B8C0C through the literal 0x0C0B40FC. Those two literals are the hooks, set in RAM by the plugin's init.
- **Bytes 3 and 5 reach the hook as they are in the file**, in the note and in its end (the same record, with bit 7 of the
  velocity set). 1.07 sets neither to anything but 0 and 64, and gives byte 3 no meaning.
- **0x0C0B8C0C** drops a second note of a pad in the same tick, so the choice between a ratchet and its plain hit is made before
  it. It then plays the record (0x0C0B2FB8), and while recording sends it to the recorder (0x0C0B892C). 0x0C0B2FB8 keeps the
  notes that sound: an end without its note does nothing, and a stop ends them all.
- **Recording over a pattern** writes it again from the records that play. So hits not drawn go to the recorder alone (pl_rec), or
  the pattern would lose them. The words at 0x0C13B280 say it records: the first and the tenth are 1.
- **Reloading the pattern that plays stops the sequencer.** The editor doesn't: its own list plays at the tick's mark, 1.07's
  notes are left out, and the file waits. The two loop on their own: after a change of length the editor counts by the
  new one, while 1.07's pattern goes round as it was loaded.
- **The tasks.** The hooks run in the sequencer's task, which can interrupt the UI task: `pl.edit` keeps them off the list
  during an event, and the ticks missed are played at the next one.
- **A record's velocity is linear in the amplitude:** 127, 84 and 42 play at 100, 66 and 33 % in the emulator.
- **The display's segments:** 0x0C0AE5C8(digit, segments, 0xFF00, 1), a to g as bits 0 to 6.

Checked in the emulator (`crates/four0four-next-machine/tests/steps.rs`): the tick count runs on through edits, each click is on
its step; the draws in the editor, in pattern mode and while recording. To try on hardware: the test robot does it alone,
[`docs/plans/hardware-test-steps.md`](../../docs/plans/hardware-test-steps.md) (`scripts/steps-test-kit.sh`); with 3.10's `STEPS.PLG` all its checks fail, as they should.
On the SP-404A, 2026-12-26: all 14 pass. The pads' lights and the real buttons are still to be looked at. Not tried: a pattern driven by MIDI clock.

## The generator's knobs and MARK (2026-12-28, in the emulator only)

- **MARK** draws new latents for one slot (`gn_redraw`) and makes the whole set again beside the first, as the slots read each other; only
  that slot's hits and length are taken, so the other 11 and the chain stay to the byte. The room for work grows from 40 to 44 KB of 1.07's heap.
- **Daring** (CTRL 2) is the spread of the draws: 0.3, 1 in the middle, 1.6. Measured over 60 kits each: at 2, 2.7 % of the drums can't be
  heard; at 1.6, 0.4 %. **Density** (CTRL 3) is the probability a hit needs, from 250 to 17 of 255: 15 to 50 hits a pattern, 31 in the
  middle. **Type** (CTRL 1): 17 of the model's 18, `other` left out.
- `GENERATE.PLG` took 22,228 of its 22,528 bytes. 3.20 needs a new update file anyway (its version text), so its slot grew by 4 KB, to 26,624, and
  what is added after the release can fit without another one. `EXT_VERSION` and `PLG_VERSION` went from 5 (test builds only) to 6.

## The generator's test, and what it found

[`docs/plans/hardware-test-generator.md`](../../docs/plans/hardware-test-generator.md), made by `scripts/generator-test-kit.sh`. What the
generator makes is never the same twice, so its checks compare the machine's recordings with each other.

- **1.07 restarted its streams of sound after nearly each generation**, a hole of up to a block. Its timer task runs the fork's and the
  plugins' ticks every 100 ms, and after them has the audio task see whether a block came since the last look. A tick of half a second
  is followed by the next at once: two looks with nothing between them, and 1.07 takes the streams for stopped. `h_tick`
  (`browser/host.c`) now sleeps 3 ms, four blocks, after the plugins' ticks. The restarts are counted at `0x0C137934`;
  `the_streams_are_not_restarted` (`tests/generator.rs`) watches it. The conversion still has some, while nothing plays.
  - **The same at the end of a render** (2026-12-29, in the emulator, by the bass's test robot): with the inputs off (0x0C138F40 is 0), as
    during an import, the timer task leaves the ticks out, and `h_tick`'s wait with them, but still has the audio task look. The tick due
    during the render then gave two looks in a row: a hole in a pad that plays, in 1 render of 6 with the drums alone and most of them with a
    bass, which takes longer. `h_import` now lets that tick pass first, 20 ms. None in 24 renders since;
    `a_render_leaves_the_sound_alone` (`tests/bass.rs`) watches it.

## The bass's test, three runs (SP-404A, 2026-12-29)

Figures and corrections: [`docs/plans/bass-milestone.md`](../../docs/plans/bass-milestone.md), "The processor's time". What it taught about 1.07:

- **The task that runs:** its priority is the byte at `0x0CDB06E8` (1 samples, 3 card, 8 timer, 10 panel, 11 nobody). Read in the audio interrupt
  it tells who has the time: 11 in 95 blocks of 100 when all is well, 1 in all of them when the buttons are dead.
- **The buttons can be dead without the lower tasks being so.** The timer's task (8) also holds the panel's (10) up, with the plugins' ticks, and
  on the SP-404A the panel was still scanned once in 0.4 to 1.3 s: a guard that took any task from 8 down for a sign of life never acted.
  1.07 sets bit 2 of the panel task's flags every 10 ms to have it scan; the bit still set, block after block, tells. When the sample task holds
  everything, what sets the flag is held up too, so both signs are needed. The robot's clock now writes down whose time it was:
  with 12 pads and the heaviest drums, once the bass is silent, the sample task has 57 to 59 blocks in 100, the panel or nobody 40, and the flag waits
  in 21. Without pads: 0, 99 and at most 1.
- **Each pad with a sample keeps some 600 bytes of 1.07's heap, from the moment it is loaded or made.** Made while something large is there, it can
  land under it and leave the heap in two pieces. The robot did that: it had a pad made while its own recording took 132 KB, and the
  generator, which needs 723 KB in one piece, said `FUL`. A render gives its memory back before its pad is opened, so by hand it doesn't happen. (The
  looped pad blamed after the first run had nothing to do with it.) The drums' loops of noise are kept as well, made in the first seconds
  after their page opens.
- **1.07 keeps more memory for a larger card**, in the emulator: 1,217 KB free on 4 GB, 1,172 on 16, 1,113 on 32. With 32 GB and nearly all the 120
  pads full, the generator could lack room: not tried.
- **The emulator forgives late blocks:** it keeps the WSP's requests, where the chip loses them. So a test must look at how late a block is, not only
  whether one is lost. `Machine::slowness` makes its processor slower: at 130 a render's lost blocks appear, from 165 the dead buttons.
- **A converted sound that is cut at full scale** was counted as loud as before the cut, so its plain hits came out too soft
  (`bounce_block`, `drums/drums.c`). What goes past full scale is still lost: loud generated drums convert up to about 4 dB softer.
- **New sounds heard on their accents alone.** The model puts a plain hit (velocity 64) as far under an accent as down to nothing: one new
  sound in eight was silent on its plain hits, and on its own key, so more than half the sets had one. The conversion then left its pad
  empty, which is how the SP-404A's second run showed it. `gt_plain` (`generator/tracks.h`) limits both velocity numbers to 0.4: 19 dB
  at most, and the accents as they were. About one sound in 600 is still too soft to hear, whatever the velocity.
- **Memory.** With the drums and both models loaded, 187 KB of 1.07's heap are left in the emulator (928 KB with the drums alone). The
  largest piece is 107 KB on the SP-404A, 161 KB in the emulator. Eight openings in a row leave it the same.
- **On the SP-404A**, three runs (2026-12-28), all 20 checks good in the last: the models load in 0.2 to 0.3 s, 12 patterns take 0.6 s, 8 sounds and 12 patterns 0.9 s, a
  conversion 10 to 15 s; no block lost, no restart outside the conversion, the latest block 0.06 ms late. The robot's own faults: its
  recordings were too long for the memory left; and it expected pattern 7 where the drums, stopped on the pattern chained to it, show 8.
- **A converted pattern against the drums**: 4 to 20 % apart on the SP-404A, by the levels of 20 ms slices. At 20 %, the same conversion worked
  out on the computer gives 18 %, and 13 % with each hit as the drums make it: their noise is never the same twice. The rest is the plain
  hits, an accent's sample played softer: a few dB off where a sound's pitch or balance follows the velocity. Volumes set by energy instead
  of by mean level are no better (18 and 16 % against 18 and 14).
- **The robot** has a clock (`clock`, `clock n`): the time, the longest wait between two blocks, the blocks that never came and the
  restarts. `rec n mono` records the left side at 22,050 Hz, for less time if the memory is short. `heap n` writes down the largest
  piece of memory left, `quiet` stops the drums.

## Step pitch: the sound (2026-12-29)

A pattern's hit starts its pad at a pitch of its own, from -24 to +24 semitones. The design and what is still to come:
[`docs/plans/step-pitch-milestone.md`](../../docs/plans/step-pitch-milestone.md).

- **The way of a pitch.** Byte 3 of the hit's record -> byte 4 of the note event (0x0C0BBC54: `movi20 #255,r3` becomes `movu.b @(3,r8),r3`;
  note offs keep their 255) -> `chr_ptnpad`, which makes it `chr_step` while Roland's note handler runs -> `chr_play`, which leaves it in the
  tag of the voice it starts -> `chr_vratio`. The whole event goes through the sample task's queue, so a note that waits keeps its own pitch.
- **In the tag** it is `vel` from 128 up: a velocity ends at 127, and `pol_fill` leaves the sound alone from there on. So the tag's
  size and `chr_vstart`'s assembly are as they were. It also tells a step's pitch from a chromatic note's: a source whose bank is turned off
  while it sounds goes back to its own pitch, as before.
- **Every start of every pad writes the tag now**, a pitch or none. Else a start Roland refuses would leave its pitch to the pad's next one.
- **`chr_step` lies in the byte that was free** between `chr_tvel` and `chr_blim`. GCC lays a section's variables out last first: declared
  after `chr_tvel` it took that one's place, and the build stopped at `.text.polstart` (audio path not as in the baseline).
- **Room.** 156 bytes. The packer only adds at the end of a section, never in the gaps before the anchors (764 bytes, 596 now). PLACEMENT puts
  `chr_ptnpad` and `chop_sum` there by hand, before `pan_channels` and `chr_rseek`. The audio path's functions are the baseline's, byte for byte.
- **The readers.** Of the ten CSmplCharge tables, eight are a pad's: WAV or AIFF, mono or stereo, forward or reverse. The object has its table's
  address at +0xC058. `tests/step_pitch.rs` plays all eight and checks which were used.
- **On the SP-404A** (2026-12-29, the robot): right to the cent. A long sample two octaves up started late, 9 ms in mono and 25 in stereo. In the
  emulator, 4 ms for each piece (`sdhi.latency`) gives this card's figures.

## Step pitch: the late start (2026-12-29)

A pattern's hit that has to wait for the card is put on after its first block (`core/late.c`).

- **Why it was late.** Roland's voice start (0x0C0963AC) makes blocks 1 and 2, puts the voice on (0x0C08EE9C, player +84), then makes 3 and 4. At +24 in
  stereo two blocks are 32,768 frames: the head has 16,384, the feeder's set-up reads 6,144 more, and three reads are left, plus `vari_fill`'s early load.
- **What it does now.** `step_start` (in the voice start's hook, after `chr_vstart`) sees such a start: from a pattern, and fast enough for that early load.
  It holds the load back. `step_fill` refuses block 2: to Roland the sample has ended, so it puts the voice on and makes no more. When `play_pad` is back,
  `step_go` loads the second buffer, makes blocks 2 and 3 with Roland's own block maker (0x0C096F2C), and queues the rest (0x0C094B3C). So as much is made in
  one go after the voice is on as before.
- **The count of blocks, player +120.** Roland counts a block *before* it asks for it, all but the first. After a refusal the count is one too many, and must go
  back: left as it was, a voice short of data plays a block that was never made. Chromatic poly's test build B3 had it: it refused block 3 and set +120
  to 2, where two blocks made are 1. That may be the repeat heard in its notes, put down to the card then.
- **Every hit of a pattern, not only pitched ones.** On a pad with varispeed, its plain hits would else come 10 ms after its pitched ones.
- **Not in reverse, in full.** The first block itself is read from the card: 45 ms late became 19, in stereo at +24.
- **On the SP-404A** (2026-12-29, the robot's second run): at +24, 1 ms after its place in stereo (25 before) and 2 ms ahead in mono (9 after, before). No
  block lost, all 15 checks good. Reverse, varispeed and fast repeats: in the emulator only.
- **Room.** 408 bytes, 380 of them in gaps before anchors (596 bytes, 216 now). 8 bytes of RAM, after all other. The audio path's functions are the baseline's,
  byte for byte: the hooks' two literals changed, nothing else.

## Step pitch: the pattern (2026-12-29)

Step entry reads, keeps, plays and writes the pitches (`steps/steps.h`, `steps/steps.c`). The update file is the same as before this.

- **In the list, nothing else changes.** A hit has its pitch in a byte that was spare (`se_hit.p`); `x` and `rv` say what they did. Only the
  file has another form for a pitched hit: `se_dec` and `se_rec` go from one to the other, and an unpitched hit is written as before, to the byte.
- **The plain hit of a pitched ratchet comes first in its step**, in the list too (`se_setodds`). Without a pitch it still comes after the
  ratchet's hit on the same tick. So a step's pitch is set with `se_setpitch`, which does its odds again, never by writing `p` alone.
- **The record of chances** (byte 3 = 116) is in the file only. The player holds the plain hit until the next record (`pl.wait`), which has the
  same tick; when none comes, it plays at the next tick, always. 1.07 drops the record as a second hit on the tick: it never sounds,
  before the features menu has opened either.
- **Recording over a pattern** with the plugin loaded keeps every record. Without it, 1.07 keeps one hit a pad and tick: the chances are lost, and the
  ratchet's first hit. What is left always plays. (An unpitched ratchet should lose its plain hit in the same way: not tried.)
- **A note's end has bytes 3 and 5 of its hit.** `pl_key` finds by them the end of a hit left out of a recording: a pitched step's hits all have the same byte 3.
- **Half of a ratchet cleared on a finer grid** can leave a first hit with a ratchet's probability and no plain hit. With a pitch there is no room for
  both: the file gets their product, which plays as often.
- **Room.** 12,240 of the 12,288 bytes of the plugin's place were used: see the pitch view.

## Step pitch: the pitch view (2026-12-29)

TIME/BPM in step entry (`steps/steps.c`): CTRL 3 on a held step is its pitch.

- **Room.** The plugin's place grew from 12 to 16 KB, 13,156 bytes used. The 4 KB come from the sidechain's, just before it, which used 2,892 of its 8,192
  bytes. So nothing else moves: only `BROWSER.BIN` and `STEPS.PLG` differ from the build before, and 1.07's heap is as it was.
- **Hearing a pitch while stopped.** `0x0C0BBC28` turns a record into a note event for the sample task, with its pitch. The hook's
  `0x0C0B8C0C` is of no use there: it drops a pad's second note in the same tick, and the tick stands still while nothing plays.
- **A loop without GATE** takes a note as its stop while it sounds, in a pattern as from its pad. So a new pitch is two notes, and its end is one (`st_hear`, `st_hush`).
- **The end of the note** is sent by the refresh, up to 100 ms after the step is let go: one place for all the ways to leave a step.
- **The knob.** 49 pitches on 128 places, two or three each, six for 0 (`se_turned`). 1.07 smooths its knobs: turned at once, one can stop a place or two
  beside. Turned slowly, it reaches every pitch in the emulator.

## EXTRAfirmware v2.42 on our code (2026-12-30, in the emulator only)

Upstream's changes from 7da413f to 4b0e6c2, applied to our tree. How the erase and the octave work is in their two sections ("Erasing
chromatic notes and slices from a pattern", "v2.42 test build B"). What differs here is only where the code is and how it is cut:

- **Room.** Before: 792 B free in 44 pieces, the largest 160 B. Theirs needs 644 B, 260 B of it in one piece (`chr_rec`). So `chr_rec`
  is `chr_octev`, `chr_octknob`, `chr_rec` and, for the refresh, `chr_recref`; `chr_ptnera` lets `chr_ptnrec` do the conversion
  (`chr_nop` stands for the original it calls), so a held pad and a recorded one can't disagree. After: 316 B in 39 pieces, the
  largest 28 B.
- **Places.** `tab131`, `bkstr`, `dumptxt`, `dumpfmt` and `fxtab` hold code (`REQUESTS` in build.py): texts and tables of Roland's that nothing
  reads any more. All of it runs in the UI task, after the update check.
- **The stubs' tail.** `ptnera_stub` and the record page's three have no save and restore of their own: they go to `rv_body` in
  `.text.polstubs`, a `bra` across sections (`BRA_FAR` in stubs.S), so they have to stay within 4 KB of it. gas adds a label's
  offset in its section twice in such a relocation: the first version went 46 bytes too far, past every check of the build and the host
  tests, which don't run the stubs. The macro counts from the section's first label now, and build.py checks where each one lands.
- **baseline.json** has none of the seven new sites and none of the two stub sections: ours are elsewhere than upstream's, and are not
  confirmed on hardware.
- **Our own fixes** (`chr_release`, `chr_owner`, `chr_fillbrk`, `chr_request`) are upstream's pull request 9, not merged there. Compared line by line
  with its branch at 0abdb35 after the merge: all there.
- **A step's own pitch** (byte 3 of its record) doesn't matter to an erase: Roland compares note and channel.
- The octave left out of diagnostics builds, as upstream; the `DIAG=1` build itself doesn't pack, before this move either.
