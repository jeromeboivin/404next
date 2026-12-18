# WSP probe, session 43 on the SP-404A

The forty-third run of the WSP probe on the real chip ([the plan](wsp-probe-milestone.md), step P6), the twentieth
for the [WSP run milestone](wsp-run-milestone.md) (step 20), and the fourth for core 0. On the model, core 0 (the
mixer) now meets one guess: its stores of the second and third registers to 0x3E0 and 0x3E1 each sample, an area
that reads 0. And the emulator can't run core 0 until it knows how sound gets in and out of it. The cores don't share
their data memory, yet their programs look linked: core 0 stores 0x200–0x206 and loads 0x211–0x217, while core 1
loads 0x205/0x207 (or 0x201/0x203) and stores 0x214/0x216 (or 0x210/0x212), each store an even word and each load
the odd word above. This session has core 1 store markers that name their own address, and reads both cores' words
and what the WSP sends the CPU. It takes about ten seconds. **No effect on, nothing playing, outputs unplugged**: a
marker reaching the output would be a small steady offset. Core 0 is only read. Nothing is flashed: the probe is the
same file as in sessions 1 to 42, run by the 404Next 3.00 on the unit. No line input.

## What you need

- The SP-404A on its AC adaptor, with 404Next 3.00, and its SD card.
- The session folder, `out/wsp-probe-43/` (not in git). To make it again:
  ```
  cd firmware && python3 src/tools/build.py ../official/sp404sx_sys_v107/sp404sx_up.bin \
      -o ../out/wsp-probe-43/build/sp404sx_up.bin --probe
  cd .. && mkdir -p out/wsp-probe-43/card/404NEXT
  python3 scripts/wsp-probe.py session43 -o out/wsp-probe-43/session43.txt \
      --asm out/wsp-probe-43/card/404NEXT/PROBE.IN
  cp out/wsp-probe-43/build/probe/BROWSER.BIN out/wsp-probe-43/card/404NEXT/BROWSER.BIN
  ```
  The sample browser's file is backed up in `out/wsp-probe-1/card-backup/404NEXT/BROWSER.BIN`.

## Steps

1. [ ] Copy `card/404NEXT/BROWSER.BIN` and `card/404NEXT/PROBE.IN` from the session folder to the card's
   `/404NEXT/`, replacing the browser's file. (Or plug the card in and ask me.)
2. [ ] **Unplug the outputs and the headphones**, or turn the volume right down.
3. [ ] Put the card in, switch on, and wait for the Play page. Leave EXT SOURCE off, every effect off, and don't
   play a pad.
4. [ ] Hold FUNC and press SUB PAD. The display shows `PRB`, then numbers. It counts to ` 6`, then shows `End`.
   Don't touch anything meanwhile. `E` and a number instead: note it; the results up to there are still written.
   The same number for more than thirty seconds, or the unit stops responding: note the display and switch off.
5. [ ] Press CANCEL: the Play page comes back.
6. [ ] The effect check: press one effect button to switch it on, then off ([the
   picture](wsp-probe-effect-buttons.png)). Then switch off.
7. [ ] Plug the card into the computer and tell me: I copy `PROBE.OUT` into `out/wsp-probe-43/`, put the browser
   back and delete the probe's files. Tell me the display at step 4.

`PROBE.OUT` holds 1.07's program read back from the chip (MARK 6), so it stays out of git.

## What each part asks

A marker is the address it is stored at, shifted up 16 bits: 0x02100000 at 0x210, 0x03E00000 at 0x3E0. Each mark
reads core 0's words 0x200–0x24F and core 1's eight times (the banks swap every seven reads or so, so half the reads
may show 0).

| MARK | Core 1 stores markers at | What to look for |
|---|---|---|
| 1 | nothing (its program cleared); 4 blocks captured | both cores' words with silence, the baseline |
| 2 | 0x210, 0x212, 0x214, 0x216 (where its effects put their output); 2 blocks captured | the markers in core 0's 0x211, 0x213, 0x215, 0x217 |
| 3 | 0x200, 0x202, 0x204, 0x206 (what core 0 stores, for core 1's inputs at the odd words) | where they land, in either core |
| 4 | 0x21C, 0x21E, 0x220, 0x222 (core 0 stores these and loads the odd words above) | the markers in core 0's odd words above |
| 5 | 0x3E0–0x3E7; 4 blocks captured | the markers anywhere: core 0's words, core 1's, the captured blocks |
| 6 | core 1 put back | 1.07's program, as before MARK 1 |

The model has no link between the cores, so it has no answer to set beside these. It reads them as stores into
core 1's own memory, and the stores at 0x3E0–0x3E7 as lost.

- If mark 2's markers show in core 0 at the odd word above, the cores pass words through 0x200 up, a store at an
  even word arriving at the odd word above in the other core. The emulator can then run core 0 with core 1's
  output fed in that way.
- If mark 5's markers show nowhere, 0x3E0 and up go out of the chip's memories: the converters, most likely. Then
  core 0's stores there are its output, which a recording of the unit would show.
- If they show in the captured blocks, 0x3E0 and up feed what 1.07 records (resampling).
