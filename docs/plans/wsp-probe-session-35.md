# WSP probe, session 35 on the SP-404A

The thirty-fifth run of the WSP probe on the real chip ([the plan](wsp-probe-milestone.md), step P6), the twelfth for
the [WSP run milestone](wsp-run-milestone.md) (step 12). All five effects now run on the core model, but each still
leans on guesses where the probe measured one case and the model assumes the rest. This session measures the forms
1.07's effects actually use, each with our own words:

- **Read requests** (Voice Trans, Delay, DJFX Looper): only port 0x20A at one address was measured (session 32). Here
  the other ports 1.07 uses, other addresses, and why session 32's other marks read nothing. Every request in 1.07
  comes right after the step that sets the second register, and session 32's marks that read nothing had two steps
  that write no register between.
- **Delay's write ports 0x30A and 0x30B**: what they write, read back by a request.
- **Bit 13**: with a sum that overflows, it saturates or wraps? Session 34 saw Voice Trans's length wrap; here
  each form with bit 13 that 1.07 uses.
- **Format 10 0x9100** (Filter+Drive, half its samples): the third register takes X when the condition holds?
- **A product with C's low half, then the result into the second register** (Delay, Isolator): >> 15, as into the
  third (session 28)?
- **Voice Trans's step 262**, which stored 0x00300000 on the chip and 0 on the model (session 34). Either a step
  with bits 1–0 = 2 writes its own product to the register (the model: the result from before), or a format 11
  condition sees the second register from further back than two steps.

It takes about fifteen seconds. DJFX LOOPER on, so core 1 holds the table 1.07 gives it; no knob to turn, nothing to
listen to. Nothing is flashed: the probe is the same file as in sessions 1 to 34, run by the 404Next 3.00 on the unit.
No line input.

## What you need

- The SP-404A on its AC adaptor, with 404Next 3.00, and its SD card.
- The session folder, `out/wsp-probe-35/` (not in git). To make it again:
  ```
  cd firmware && python3 src/tools/build.py ../official/sp404sx_sys_v107/sp404sx_up.bin \
      -o ../out/wsp-probe-35/build/sp404sx_up.bin --probe
  cd .. && mkdir -p out/wsp-probe-35/card/404NEXT
  python3 scripts/wsp-probe.py session35 -o out/wsp-probe-35/session35.txt \
      --asm out/wsp-probe-35/card/404NEXT/PROBE.IN
  cp out/wsp-probe-35/build/probe/BROWSER.BIN out/wsp-probe-35/card/404NEXT/BROWSER.BIN
  ```
  The sample browser's file is backed up in `out/wsp-probe-1/card-backup/404NEXT/BROWSER.BIN`.

## Steps

1. [ ] Copy `card/404NEXT/BROWSER.BIN` and `card/404NEXT/PROBE.IN` from the session folder to the card's
   `/404NEXT/`, replacing the browser's file. (Or plug the card in and ask me.)
2. [ ] **Unplug the outputs and the headphones**, or turn the volume right down.
3. [ ] Put the card in, switch on, and wait for the Play page. Leave EXT SOURCE off. Press **DJFX LOOPER** (the
   fifth effect button, [the picture](wsp-probe-effect-buttons.png)): it lights. Don't touch the knobs.
4. [ ] Hold FUNC and press SUB PAD. The display shows `PRB`, then numbers. It counts to `27`, then shows `End`. `E`
   and a number instead: note it; the results up to there are still written. The same number for more than thirty
   seconds, or the unit stops responding: note the display and switch off.
5. [ ] Press CANCEL: the Play page comes back.
6. [ ] The effect check: press DJFX LOOPER to switch it off, then on and off again. Then switch off.
7. [ ] Plug the card into the computer and tell me: I copy `PROBE.OUT` into `out/wsp-probe-35/`, put the browser
   back and delete the probe's files. Tell me the display at step 4.

`PROBE.OUT` holds 1.07's working RAM (MARK 1) and program (MARK 27) read back from the chip, so it stays out of git.

## What each part asks

The model's answers are in `out/wsp-probe-35/model-prediction.txt`.

**Parts Q and D (marks 2–11): read requests.** Each sample the third register counts up 0x2000 and is stored at a
write port (0x308, or 0x30A/0x30B with Delay's table) and at 0x27F; the second register is set to an address, then
(right after, unless said) a kind-0 step at the port's 0x2xx; the port and the next two are loaded and copied to
0x260–0x262, read after 10, 100 and 500 ms. Session 32: the count from 7 and 8 samples before, and the fraction
<< 19.

| MARK | Port, address, between | Question |
|---|---|---|
| 2, 3, 4 | 0x20D, 0x210, 0x213; 0x20002800 | Each port reads as 0x20A does? |
| 5 | 0x20A; 0x20002000 | No fraction: 0 in the third port? |
| 6 | 0x20A; 0x203E8000 | 1000 words further: the count from about 1000 samples further back? |
| 7 | 0x20A; one filler step between (kind 0 at 0x2F0) | Does one step that writes nothing stop the read? |
| 8 | 0x20A; a load of 0x2F0 between | A step of another kind: the same? |
| 9 | 0x20A; 0x0400 between (the second register = 0 + itself) | A register write right before: reads? |
| 10 | Delay's table (written here); the count at 0x30A; 0x4C002800 at 0x210 | Does 0x30A write at its table word? |
| 11 | The count at 0x30B; 0x4E002800 at 0x213 | Does 0x30B? |

**Parts B, F, L, S (marks 12–26): one step under test.** X loaded (0x60000000, or 0x7C000000), the result X × 0.5
(or × −0.5), the second register (0x10000000 unless said), the third 0x08000000, C 0x10001000, R 0x40000000, B
(0x04000000, or 0x60000000); the step; then the result, the second and the third register and X stored at
0x260–0x263.

| MARK | Step under test | Question |
|---|---|---|
| 12 | 0x2470 (bit 13; the result + the second register): 0x30000000 + 0x60000000 | 0x90000000 (wraps) or 0x7FFFFFFF? |
| 13 | 0x2470: 0xD0000000 + 0xA0000000 | 0x70000000 or 0x80000000? |
| 14 | 0x2270 (bit 13; the result + B): 0x30000000 + 0x60000000 | Wraps? |
| 15 | 0x2150 (bit 13; the coefficient << 12 + X): 0x07000000 + 0x7C000000 | Wraps? |
| 16 | Format 01 0x6470 (bit 13; the result + the second register) | Wraps? |
| 17 | Format 10 0xA460 (bit 13; the coefficient << 16 + the second register), condition 15 | Wraps? |
| 18 | 0x2C70 (bit 13; the result − the second register): 0x30000000 − 0xA0000000 | Wraps? |
| 19, 20, 21 | Format 10 0x9100, condition 15; 9 with the second register positive; 9 with it negative | The third register = X, then nothing, then X? |
| 22 | X × C's low half, then 0x0470 (the result + the second register) | The result >> 15 (0x10000C00), as into the third? |
| 23 | The same, then 0x0473 with a scale of 4 | The same? |
| 24 | The same, then 0x1470 (into the third register) | Session 28's >> 15 again |
| 25 | 0x0472 (bits 1–0 = 2; the result + the second register), bit 15, a scale of 2 | 0x40000000 (the result before) or 0x14000000 (its own product, B)? |
| 26 | Format 11 condition 8 (not negative), a jump of 3; the second register 0xA0000000 five steps before, 0 from four steps before; four steps after it each add 0x10000 to the third | 0x08020000 (jumped: two ran) or 0x08040000 (all four)? |
| 27 | Put back, read back | Core 1 as at boot? |
