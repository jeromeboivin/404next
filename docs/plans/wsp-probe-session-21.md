# WSP probe, session 21 on the SP-404A

The twenty-first run of the WSP probe on the real chip ([the plan](wsp-probe-milestone.md), step P6), designed from
session 20's results (`docs/hardware/wsp.md`, "On the chip: probe session 20") and from Roland's older CSP effects
chip, whose stores to special addresses set hidden registers (delay-memory latches, variable coefficients). It looks
for whether format 10, as 1.07 writes it, sets a register that later steps use; what a program loads from
0x3C0–0x3FF, which the host reads as 0; which value format 10 writes; and whether format 11's bit 8 adds X to the
result and to the third register. It takes about half a minute. Nothing is flashed: the probe is the same file as in
sessions 1 to 20, run by the 404Next 3.00 on the unit. No line input.

## What you need

- The SP-404A on its AC adaptor, with 404Next 3.00, and its SD card.
- The session folder, `out/wsp-probe-21/` (not in git). To make it again:
  ```
  cd firmware && python3 src/tools/build.py ../official/sp404sx_sys_v107/sp404sx_up.bin \
      -o ../out/wsp-probe-21/build/sp404sx_up.bin --probe
  cd .. && mkdir -p out/wsp-probe-21/card/404NEXT
  python3 scripts/wsp-probe.py session21 -o out/wsp-probe-21/session21.txt \
      --asm out/wsp-probe-21/card/404NEXT/PROBE.IN
  cp out/wsp-probe-21/build/probe/BROWSER.BIN out/wsp-probe-21/card/404NEXT/BROWSER.BIN
  ```
  The sample browser's file is backed up in `out/wsp-probe-1/card-backup/404NEXT/BROWSER.BIN`.

## Steps

1. [ ] Copy `card/404NEXT/BROWSER.BIN` and `card/404NEXT/PROBE.IN` from the session folder to the card's
   `/404NEXT/`, replacing the browser's file. (Or plug the card in and ask me.)
2. [ ] **Unplug the outputs and the headphones**, or turn the volume right down.
3. [ ] Put the card in, switch on, and wait for the Play page (`---`). Don't turn on any effect, and leave EXT
   SOURCE off.
4. [ ] Hold FUNC and press SUB PAD. The display shows `PRB`, then numbers (` 1` to `21`) for about half a minute,
   then `End`. `E` and a number instead: note it; the results up to there are still written. The same number for
   more than twenty seconds, or the unit stops responding: note the display and switch off.
5. [ ] Press CANCEL: the Play page comes back.
6. [ ] The effect check: press DELAY (or VOICE TRANS, ISOLATOR, DJFX LOOPER;
   [the picture](wsp-probe-effect-buttons.png)): it lights; press it again: it goes out. Then switch off.
7. [ ] Plug the card into the computer and tell me: I copy `PROBE.OUT` into `out/wsp-probe-21/`, put the browser
   back and delete the probe's files. Tell me the display at step 4, and anything you noticed.

`PROBE.OUT` holds 1.07's program read back from the chip (MARK 21), so it stays out of git.

## What each part asks

Core 1's program is cleared (64 or 128 steps) before every fill. Words written twelve times each, so each lands in
both banks: 0x2F0 = 0x40000000, 0x2F3 = 0xC0000000, 0x2F4 = 0, 0x2F5 = 0x60000000, 0x2F6 = 0x08000000. Stores are
filled with a marker twice first. Field values from 1.07 as approved on 2026-12-15 (0x8100 and 0x8200 added that
day).

The observer (marks 3–8, 12–15, 20): X loaded from 0x2F5 (0x60000000), a product × 0.5 (the result 0x30000000),
the format 10 steps under test (bit 15 clear, as in 1.07), then eleven steps, each × 0.125 and stored: bits 3–0 of
the first halfword at 0 (the plain product, 0x0C000000), 1, 2, 4 (the coefficient × K), 8, 9, 10 and 12; kind 7;
format 01; and bits 3–0 = 0 again (X still held?). Steps that wrote 0 or K so far may use a register format 10 sets.

Format 11's tests (marks 16–19) hold four or three cases each: a word loaded and multiplied into the result, X
loaded, a plain step, the writer (format 11 at 0x000: code 0, distance 0), a plain step, then blocks of 0xC000 at
codes 2 (= 0), 8 (≥ 0) and A (> 0), each a format 11, a store and a store its jump skips.

| MARK | Experiment | Question |
|---|---|---|
| 1 | Core 1's program cleared | |
| 2 | The words above written, then read back | Did they land as planned? |
| 3 | The observer, no format 10 | The baseline: K, and what each step writes |
| 4–5 | 0x8060 at 0x006, or 0x008, = 0x7FFF, then 0x8060 at 0x009 = 0 (1.07's pairs); the observer | Does a later step change? |
| 6–8 | 0x8060 at 0x006, 0x008 or 0x009 = 0x4000 alone (one per mark); the observer | Which address is which register? |
| 9–10 | 0x3C0–0x3DF, then 0x3E0–0x3FF, each word loaded by a step and stored, after 0x60000000 and 0xC0000000 | What does a program see where the host reads 0? |
| 11 | 0x3D0–0x3DF the same, after 1.07's pair at 0x006 and 0x009 | Does format 10 change what is there (a delay-memory read)? |
| 12–14 | 0x80E0 at 0x009, 0x8070 at 0x006 (bits 6–4 = 7) and 0x8030 at 0x008 (bits 6–4 = 3), each = 0x4000; the observer | Which value does format 10 write: the coefficient, the result or X? |
| 15 | 0x8100 at 0x008 = 0, then 0x8200 at 0x009 = 0; the observer | What do bits 8 and 9 do in format 10? |
| 16–17 | 0xC170, then 0xC970: the result −0x08000000 with X 0x08000000, 0x40000000 and 0, and +0x08000000 with X 0x08000000 | Does bit 8 add X to the result (bit 11: subtract)? |
| 18–19 | 0xC120, then 0xC920, with X 0x40000000, 0xC0000000 and 0 | Does bit 8 add X to the third register? |
| 20 | The observer again, no format 10 | Did anything set in marks 4–15 stay? |
| 21 | Core 1 put back, and read back | Did the restore work? |
