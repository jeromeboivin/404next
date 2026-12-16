# WSP probe, session 24 on the SP-404A

The twenty-fourth run of the WSP probe on the real chip ([the plan](wsp-probe-milestone.md), step P6), the second
for the [WSP run milestone](wsp-run-milestone.md). After session 23, the core model runs 1.07's Filter+Drive on three
guesses: which data word R is (the word the R input, bits 1–0 and bit 9 read), what kinds 5–7 do, and when code 6
holds. Most of Filter+Drive's kind 5–7 steps point at 0x0C0–0x0FF, which suggests the working RAM (0x3000–0x30BF),
so those parts mark the working RAM and read it back. This session asks each. It takes about twenty seconds. Nothing is flashed: the probe is the same file as in
sessions 1 to 23, run by the 404Next 3.00 on the unit. No line input.

## What you need

- The SP-404A on its AC adaptor, with 404Next 3.00, and its SD card.
- The session folder, `out/wsp-probe-24/` (not in git). To make it again:
  ```
  cd firmware && python3 src/tools/build.py ../official/sp404sx_sys_v107/sp404sx_up.bin \
      -o ../out/wsp-probe-24/build/sp404sx_up.bin --probe
  cd .. && mkdir -p out/wsp-probe-24/card/404NEXT
  python3 scripts/wsp-probe.py session24 -o out/wsp-probe-24/session24.txt \
      --asm out/wsp-probe-24/card/404NEXT/PROBE.IN
  cp out/wsp-probe-24/build/probe/BROWSER.BIN out/wsp-probe-24/card/404NEXT/BROWSER.BIN
  ```
  The sample browser's file is backed up in `out/wsp-probe-1/card-backup/404NEXT/BROWSER.BIN`.

## Steps

1. [ ] Copy `card/404NEXT/BROWSER.BIN` and `card/404NEXT/PROBE.IN` from the session folder to the card's
   `/404NEXT/`, replacing the browser's file. (Or plug the card in and ask me.)
2. [ ] **Unplug the outputs and the headphones**, or turn the volume right down.
3. [ ] Put the card in, switch on, and wait for the Play page (`---`). Don't turn on any effect, and leave EXT
   SOURCE off.
4. [ ] Hold FUNC and press SUB PAD. The display shows `PRB`, then numbers (` 1` to `21`) for about twenty seconds,
   then `End`. `E` and a number instead: note it; the results up to there are still written. The same number for
   more than twenty seconds, or the unit stops responding: note the display and switch off.
5. [ ] Press CANCEL: the Play page comes back.
6. [ ] The effect check: press DELAY (or VOICE TRANS, ISOLATOR, DJFX LOOPER;
   [the picture](wsp-probe-effect-buttons.png)): it lights; press it again: it goes out. Then switch off.
7. [ ] Plug the card into the computer and tell me: I copy `PROBE.OUT` into `out/wsp-probe-24/`, put the browser
   back and delete the probe's files. Tell me the display at step 4, and anything you noticed.

`PROBE.OUT` holds 1.07's program read back from the chip (MARK 21), so it stays out of git.

## What each part asks

Core 1's program is cleared (64 steps) before every fill. Words written twelve times each, so each lands in both
banks: 0x2F0 = 0x40000000, 0x2F3 = 0xC0000000, 0x2F4 = 0, 0x2F5 = 0x60000000, 0x2F6 = 0x08000000, 0x2F7 =
0x20000000, 0x2F8 = 0x12340000. Before each part the ring is filled in four quarters (absolute 0x000–0x07F with
0x01000000, 0x080–0x0FF 0x02000000, 0x100–0x17F 0x03000000, 0x180–0x1FF 0x04000000), 0x244–0x2EF with 0x05000000,
and the result words with 0x005A5A00. Each part's results are read three times; in parts 4–16, after the result words
(the result, the second and third registers, X, R × 1 and bit 9's write at the step's address), the working RAM once.

| MARK | Program | Question |
|---|---|---|
| 1, 2 | Core 1 cleared; the words written and read back | Did they land as planned? |
| 3, 20 | Ring words 0x010, 0x090, 0x110, 0x190 loaded and stored (one per quarter); R × 1 at ring 0x010, at 0x010 with coefficient 0x4080, at 0x2F7, at 0x2F8; the second register (0x40000000) × V at 0x010; bit 9's write (0 + R) at 0x010 | Is R the word at the step's address, and V its top half? |
| 4 | A plain step, the working RAM marked (blocks 0x0A000000, 0x0B000000, 0x0C000000; words 0x03 and 0x23 of each marked) | Does anything else move the working RAM? |
| 5–7 | Kind 5, 6, 7 at 0x0C3 | Does it store a register in the working RAM, or load from it? Which block and word? |
| 8–10 | The same with first-halfword bit 10 | What does bit 10 add? |
| 11 | Kind 7 at 0x0C3 with a product (bit 15, coefficient 0x4000) | Does the product go in? |
| 12 | Kind 4 (load X) at 0x0C3 | Is 0x0C0–0x0FF the ring or the working RAM for a plain load? |
| 13, 14 | Kind 7 at 0x0E3; kind 6 at 0x0E3 with bit 10 | How the address picks the word |
| 15 | Kind 7, then kind 5 three steps on, at 0x0C3 with bit 10 | Does one write what the other reads? |
| 16 | Kind 7 at ring 0x020 | Outside 0x0C0–0x0FF |
| 17–19 | Format 10 0x8060 = 0x4000 at 0x006 after the second register's sum saturates (0x30000000 + 0x60000000), after one that doesn't; at 0x00E after one that does | Is code 6 the register's overflow (and E its opposite)? |
| 21 | Core 1 put back, and read back | Did the restore work? |
