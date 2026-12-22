# WSP probe, session 40 on the SP-404A

The fortieth run of the WSP probe on the real chip ([the plan](wsp-probe-milestone.md), step P6), the seventeenth
for the [WSP run milestone](wsp-run-milestone.md) (step 17), and the first for core 0. Core 0's program (the mixer)
loads C, the multiplier's coefficient latch, from the 16-bit area (0x381–0x390) 18 times a sample. 1.07 writes
there through core 0's registers +0x04 (the index less 0x380) and +0x12C (0x4000 or 0). The CPU reads a word there
as its low halfword twice (session 2), and what a program load gets isn't known, so the model can't run core 0 yet.
This session sets the area on core 1 and loads it with our own programs. It takes about five seconds. **No effect on,
nothing playing.** Core 0 is only read. Nothing is flashed: the probe is the same file as in sessions 1 to 39, run by
the 404Next 3.00 on the unit. No line input.

## What you need

- The SP-404A on its AC adaptor, with 404Next 3.00, and its SD card.
- The session folder, `out/wsp-probe-40/` (not in git). To make it again:
  ```
  cd firmware && python3 src/tools/build.py ../official/sp404sx_sys_v107/sp404sx_up.bin \
      -o ../out/wsp-probe-40/build/sp404sx_up.bin --probe
  cd .. && mkdir -p out/wsp-probe-40/card/404NEXT
  python3 scripts/wsp-probe.py session40 -o out/wsp-probe-40/session40.txt \
      --asm out/wsp-probe-40/card/404NEXT/PROBE.IN
  cp out/wsp-probe-40/build/probe/BROWSER.BIN out/wsp-probe-40/card/404NEXT/BROWSER.BIN
  ```
  The sample browser's file is backed up in `out/wsp-probe-1/card-backup/404NEXT/BROWSER.BIN`.

## Steps

1. [ ] Copy `card/404NEXT/BROWSER.BIN` and `card/404NEXT/PROBE.IN` from the session folder to the card's
   `/404NEXT/`, replacing the browser's file. (Or plug the card in and ask me.)
2. [ ] **Unplug the outputs and the headphones**, or turn the volume right down.
3. [ ] Put the card in, switch on, and wait for the Play page. Leave EXT SOURCE off, every effect off, and don't
   play a pad.
4. [ ] Hold FUNC and press SUB PAD. The display shows `PRB`, then numbers. It counts to ` 7`, then shows `End`.
   Don't touch anything meanwhile. `E` and a number instead: note it; the results up to there are still written.
   The same number for more than thirty seconds, or the unit stops responding: note the display and switch off.
5. [ ] Press CANCEL: the Play page comes back.
6. [ ] The effect check: press one effect button to switch it on, then off ([the
   picture](wsp-probe-effect-buttons.png)). Then switch off.
7. [ ] Plug the card into the computer and tell me: I copy `PROBE.OUT` into `out/wsp-probe-40/`, put the browser
   back and delete the probe's files. Tell me the display at step 4.

`PROBE.OUT` holds core 0's 16-bit area as 1.07 set it (MARK 1) and 1.07's program read back from the chip (MARK 7),
so it stays out of git.

## What each part asks

The area is set through the 32-bit register: 0x380 = 0x00004000, 0x381 = 0x12345678, 0x382 = 0x0000C000, 0x383 =
0x00007FFF, 0x384 = 0x00000001, 0x385 = 0x00008000. X is 0x10000000 (from 0x2F0) where it multiplies. The answers
below take a load to get what the CPU reads, the low halfword twice (0x12345678 → 0x56785678).

| MARK | Asks | The answer if a load gets the low halfword twice |
|---|---|---|
| 1 | The area and 0x2F0 read back; core 0's area and +0x04 read | 0x40004000, 0x56785678, 0xC000C000, 0x7FFF7FFF, 0x00010001, 0x80008000; core 0's: 0x4000 or 0 repeated at 0x381–0x38F |
| 2 | 1.07's pair on core 1: +0x04 = 6, +0x12C = 0x2000; +0x04 = 7, +0x12C = 0x11112222 | 0x386 = 0x20002000, 0x387 = 0x22222222 (or 0x11111111) |
| 3 | X loaded from 0x380–0x385, × 1.0 | the six words of mark 1 |
| 4 | C from 0x380–0x383, X × V (C's top half) | 0x08000000, 0x0ACF0000, 0xF8000000, 0x0FFFE000 |
| 5 | C from 0x380, 0x381, 0x384, 0x385, X × C's low half (its low byte dropped, session 38) | 0x04000000, 0x05600000, 0, 0x08000000 |
| 6 | Format 01: X from 0x2F0 and C from 0x381 in one step; X × V, then X × 1.0 | 0x02000000 (C took X's word, session 30), 0x10000000 |
| 7 | Core 1 put back | 1.07's program, as before MARK 1 |

- If a load gets the low halfword zero-extended instead (0x00004000), mark 3 shows it, mark 4 reads 0 throughout,
  and mark 5 reads as above.
- If mark 2 doesn't land at 0x386 and 0x387, the pair works only on core 0, or isn't index and value; mark 1's
  read of core 0's area, set beside the 18 writes 1.07 makes there at power-on, still shows where they go.
- Mark 6 is the form two of core 0's 18 loads take: if C reads 0x0ACF0000's worth there, the area doesn't share the
  word as the banked half does.
