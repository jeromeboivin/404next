# WSP probe, session 44 on the SP-404A

The forty-fourth run of the WSP probe on the real chip ([the plan](wsp-probe-milestone.md), step P6), the
twenty-first for the [WSP run milestone](wsp-run-milestone.md) (step 21), and the fifth for core 0. Session 43 found
how sound passes between the cores, and that core 0's stores at 0x3E0/0x3E1 most likely go to the converters. What's
left before the emulator can run core 0 is where the CPU's sound comes in. Core 0 loads eight words at 0x3F0–0x3F7,
an area that reads 0 to the CPU and, in session 21, to a program too, with nothing playing: the eight channels of
each block 1.07 sends (four stereo buses), most likely.

The probe gains a command for this, `SEND`. Like the browser's preview, it hooks the audio interrupt's mixer and
writes a known pattern over the whole block the CPU sends: channel c (0 to 7) at (c + 1) × 0x0800, then the same plus
the frame's number (0 to 31). Our program on core 1 loads 0x3E0–0x3FF each sample, as session 21's did, and stores
them at 0x300 up, where the CPU reads them. Core 0's ring is read too, to see which buses it passes to the effect.

It takes about ten seconds. **No effect on, nothing playing, outputs unplugged**: the pattern is a loud steady
offset on every bus. Core 0 is only read. Nothing is flashed: the probe runs from the card, as in sessions 1 to 43,
on the 404Next 3.00 on the unit. No line input.

## What you need

- The SP-404A on its AC adaptor, with 404Next 3.00, and its SD card.
- The session folder, `out/wsp-probe-44/` (not in git). To make it again:
  ```
  cd firmware && python3 src/tools/build.py ../official/sp404sx_sys_v107/sp404sx_up.bin \
      -o ../out/wsp-probe-44/build/sp404sx_up.bin --probe
  cd .. && mkdir -p out/wsp-probe-44/card/404NEXT
  python3 scripts/wsp-probe.py session44 -o out/wsp-probe-44/session44.txt \
      --asm out/wsp-probe-44/card/404NEXT/PROBE.IN
  cp out/wsp-probe-44/build/probe/BROWSER.BIN out/wsp-probe-44/card/404NEXT/BROWSER.BIN
  ```
  This probe file is new (it has `SEND`): use this session's, not an earlier one. The sample browser's file is
  backed up in `out/wsp-probe-1/card-backup/404NEXT/BROWSER.BIN`.

## Steps

1. [ ] Copy `card/404NEXT/BROWSER.BIN` and `card/404NEXT/PROBE.IN` from the session folder to the card's
   `/404NEXT/`, replacing the browser's file. (Or plug the card in and ask me.)
2. [ ] **Unplug the outputs and the headphones**, or turn the volume right down.
3. [ ] Put the card in, switch on, and wait for the Play page. Leave EXT SOURCE off, every effect off, and don't
   play a pad.
4. [ ] Hold FUNC and press SUB PAD. The display shows `PRB`, then numbers. It counts to ` 5`, then shows `End`.
   Don't touch anything meanwhile. `E` and a number instead: note it; the results up to there are still written
   (`E08`: the audio wasn't running as the probe expects, and nothing was sent). The same number for more than
   thirty seconds, or the unit stops responding: note the display and switch off.
5. [ ] Press CANCEL: the Play page comes back.
6. [ ] The effect check: press one effect button to switch it on, then off ([the
   picture](wsp-probe-effect-buttons.png)). Then switch off.
7. [ ] Plug the card into the computer and tell me: I copy `PROBE.OUT` into `out/wsp-probe-44/`, put the browser
   back and delete the probe's files. Tell me the display at step 4.

`PROBE.OUT` holds 1.07's program read back from the chip (MARK 5), so it stays out of git.

## What each part asks

Each mark reads the 34 copied words (0x2F5, 0x2F3, 0x3E0–0x3FF, 0x2F6, at 0x300 up) and core 0's ring 0x200–0x23F
four times, and captures 2 blocks of what the WSP sends back (not mark 4).

| MARK | What the CPU sends | What to look for |
|---|---|---|
| 1 | 1.07's own blocks: silence | the copy program's alignment (0x60000000 then 0xC0000000 first), and 0x3E0–0x3FF at 0 as in session 21 |
| 2 | channel c at (c + 1) × 0x0800 in every frame | which words carry which channel, and how a 16-bit sample sits in the 32-bit word; core 0's ring words: which buses it passes on |
| 3 | the same plus the frame's number | whether all channels come from one frame, and that the words follow the frames |
| 4 | 1.07's own blocks again | everything back at 0 |
| 5 | core 1 put back | 1.07's program, as before MARK 1 |

The model has no answer here: it reads 0x3E0–0x3FF as 0. If 0x3F0–0x3F7 carry the eight channels, the emulator
can run core 0 on the blocks 1.07 sends, with session 43's ring between the cores and 0x3E0/0x3E1 as the output.
If some channels show elsewhere, or not at all, the copy shows where they went.
