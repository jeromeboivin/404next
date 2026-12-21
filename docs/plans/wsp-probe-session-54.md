# WSP probe, session 54 on the SP-404A

The fifty-fourth run of the WSP probe on the real chip ([the plan](wsp-probe-milestone.md), step P6), the
thirty-fourth for the [WSP run milestone](wsp-run-milestone.md) (step 34). Session 53's observer found where
three effects part from the model, but not why:

- **VINYL SIM:** step 441's product (bits 1–0 = 2, the second register's input, bit 15) gives a steady
  +0.3125 × 0x7FFF0000 on the chip. On the model it gives −0.3125 × the third register, which two steps
  just before it keep moving. 0x7FFF0000 is what the format 10 steps two steps earlier write to the third register.
- **PHASER and FLANGER:** a word each (PHASER's 0x058, FLANGER's 0x100) holds the LFO's phase of the same sample
  on the chip. The step that stores it comes before the phase is computed, so the model can't give it. That word
  feeds the coefficient, which the model saturates.

This session measures both directly, in two parts.

**A. Test programs of our own,** run after 1.07's program where its pass end was (step 1073), as session 53's
observer was. A session that presses keys can't clear core 1 and put it back, so the programs set every register
they use themselves.

| Marks | What runs | What it tells |
|---|---|---|
| 1 | our words set and read back | they hold |
| 2 | the third register written 1, 2, 3, 4, 5 steps before a 0x000A product | which third it takes: how many steps back |
| 3–7 | VINYL SIM's order: the second set, format 10 0x9060 and 0x90E0, then 0x000A, with five variants between | whether the format 10 steps or the sign explain +0x27FFB000 |
| 8 | B set 1, 2, 3 steps before a 0x0002 product (FLANGER's step 386) | which B it takes |
| 9–10 | FLANGER's order around step 386: 0x0160, then 0x0002 storing the second | what the store takes |
| 11–12 | PHASER's order around step 31: 0x1060, 0x000A, the result stored at once | what the store takes |

**B. 1.07's programs, patched.** Each effect is chosen in session 53's order and watched by session 53's observer.
Then steps are emptied in turn (all-zero steps of our own), and the watched words read again after each.

| Marks | Effect | Steps emptied | What it tells |
|---|---|---|---|
| 13–15 | MFX 5 PHASER | 31, then 56 and 68 too | which step writes the phase into 0x058 |
| 16–17 | MFX 4 FLANGER | 386 | whether step 386 writes the phase into 0x100 |
| 18 | MFX 22 C.CANCELER | — | only so that VINYL SIM takes the second place, as in session 53 |
| 19–20 | MFX 16 VINYL SIM | 439 and 440 | whether 0x0F0 stays at 0x27FFB000 without them |

No sound goes in and no pad plays. With steps emptied, PHASER may make a loud noise: the outputs can stay
unplugged.

## What you need

- The SP-404A on its AC adaptor, with 404Next 3.00, and its SD card.
- The session folder, `out/wsp-probe-54/` (not in git). To make it again:
  ```
  cd firmware && python3 src/tools/build.py ../official/sp404sx_sys_v107/sp404sx_up.bin \
      -o ../out/wsp-probe-54/build/sp404sx_up.bin --probe
  cd .. && mkdir -p out/wsp-probe-54/card/404NEXT
  python3 scripts/wsp-probe.py session54 -o out/wsp-probe-54/session54.txt \
      --asm out/wsp-probe-54/card/404NEXT/PROBE.IN
  cp out/wsp-probe-54/build/probe/BROWSER.BIN out/wsp-probe-54/card/404NEXT/BROWSER.BIN
  ```
  The sample browser's file is backed up in `out/wsp-probe-1/card-backup/404NEXT/BROWSER.BIN`. The probe is the
  same as session 53's.

## The card (I do this, with the card plugged in)

1. Copy `card/404NEXT/BROWSER.BIN` and `card/404NEXT/PROBE.IN` to the card's `/404NEXT/`, replacing the browser's
   file. Your pads stay as they are.

## Steps

1. [ ] Turn the volume down, or leave the outputs unplugged.
2. [ ] Put the card in, switch on, and wait for the Play page: the display shows `---` (no pad chosen yet). Leave
   EXT SOURCE off. Make sure no effect button is lit.
3. [ ] Turn **CTRL 1, CTRL 2 and CTRL 3 fully right**.
4. [ ] Hold FUNC, press SUB PAD, and let go of both. After three seconds the unit runs by itself: the test programs
   first (nothing to see), then the MFX button lights four times. Don't touch anything, the knobs included. After
   about half a minute the display shows `End`. If it shows `E` and a number instead, note it. If the unit stops
   responding, note the display and switch off.
5. [ ] Press CANCEL, then switch off.
6. [ ] Plug the card into the computer and tell me what the display showed at step 4. I copy `PROBE.OUT` into
   `out/wsp-probe-54/`, put the browser back and delete the probe's files.

## The emulator's side

The same session runs in the emulator (`session_54_the_product_s_inputs_and_1_07_s_steps`), to check that it runs
through. Its reads come from the emulator's memories, not the core model's. The model's side comes from running
the test programs on the model offline, and session 52's programs with the same patches.

```
WSP_PROBE_OUT=out/wsp-probe-54/PROBE-emu.OUT cargo test --release -p four0four-next-machine --test wsp_probe \
    -- --ignored session_54
```

## Why the sequence is as it is

- The test programs come first, while the Play page has its boot effect, so they run with 1.07's program as it
  always is before them. They store only at 0x260 and up and read only our words at 0x2F0 and up, which none of
  1.07's programs here touch.
- The test programs and the observers are written after the pass end first and the pass end's step last, so the
  program never runs half of one.
- Each patch keeps the ones before it, since the probe can't put one of 1.07's steps back without holding it. The
  probe puts the whole of core 1 back at the end.
- 617 records and at most 3 KB of results, within the probe's 1023 records and 256 KB. Part B's results hold
  1.07's working values, so `PROBE.OUT` stays in `out/`.

## Result

Run 2026-12-21: all 21 marks, no error. The leads above came from session 53's observer, which made the pass longer
than a sample holds; findings in `wsp.md` (On the chip: probe session 54).
