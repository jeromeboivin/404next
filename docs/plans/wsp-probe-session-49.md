# WSP probe, session 49 on the SP-404A

The forty-ninth run of the WSP probe on the real chip ([the plan](wsp-probe-milestone.md), step P6), the
twenty-seventh for the [WSP run milestone](wsp-run-milestone.md) (step 27). After session 48, 1.07's own tables
and programs showed two things the model now leans on without a measurement (`wsp.md`, "On the chip: probe session
48"): 1.07 loads an effect in one of two places on core 1, the second with its delay table at 0x3050 and its delay
ports and read requests 0x28 higher; and a table's control word says where its read ports start. This session
measures both, with our own programs and tables, and looks at what 1.07 leaves in the delay memory when the effect
changes: on the model, TAPE ECHO chosen after the DJFX LOOPER played back the Looper's recording, where the chip's
resample was silent.

The probe presses the keys itself, as in session 48. Your part is to turn the knobs, open the probe and wait about
forty seconds. The unit plays the test sound twice through its outputs.

## The experiments

| Mark | What | The model's answer |
|---|---|---|
| 1 | DJFX LOOPER chosen; A1 resampled through it onto A2, then A1 played once (as for B3 in session 48) | |
| 2 | TAPE ECHO chosen, nothing playing: the delay ports of both places (0x308–0x31F, 0x330–0x347) every 50 ms for 2 s | the Looper's recording comes back (−29 to −43 dB in session 48) |
| 3 | A1 played through TAPE ECHO, the ports every 100 ms; then TAPE ECHO off | |
| 4 | a table at 0x3014, control word 0x1F880A, a count stored at 0x308 each sample: are 0x30A and 0x30B read ports? | yes: the count from about 14 samples back; 0x30C keeps our marker |
| 5 | a table at 0x3050 only, control word 0x1FB032, the count at 0x330: is 0x332 a read port, and 0x30A not? | yes: about 14 back; 0x30A keeps our marker |
| 6 | a table at 0x3014 only, a read request at 0x232: does it read without a table at 0x3050? | yes: 7 and 8 samples back |
| 7 | a table at 0x3050 only, the count at 0x330, a request at 0x232 for 0x50002800 | 0x332 7 back, 0x333 8 back, 0x334 0x40000000 |
| 8 | the same with the request at 0x247 (MFX 20's last) | 0x347–0x349 as 0x332–0x334 |
| 9 | control word 0x1F8808 with eight words (Reverb's form), the fifth 10 after the first: is 0x30C a read port? | yes: about 14 back (a guess: four writes, then reads) |
| 10 | a 0x1F880A table with its reads 44,100 samples (1 s) behind the writes | 0x30A the count 44,103 back |
| 11 | that table cleared for 200 ms while the program runs, then set again: 0x30A right after | about 52,900 back: the pointer stopped while cleared (44,103: it went on; 0: the memory was cleared) |

Our own numbers throughout part 2 (marks 4–11): the tables, the counts and the marker 0x005A5A00. Core 1 is
written to from mark 4, after TAPE ECHO is switched off, and the probe puts its program and working RAM back at the
end. Nothing is flashed: the probe file is run by the 404Next 3.00 on the unit. No line input.

## What you need

- The SP-404A on its AC adaptor, with 404Next 3.00, and its SD card.
- The session folder, `out/wsp-probe-49/` (not in git). To make it again:
  ```
  cd firmware && python3 src/tools/build.py ../official/sp404sx_sys_v107/sp404sx_up.bin \
      -o ../out/wsp-probe-49/build/sp404sx_up.bin --probe
  cd .. && mkdir -p out/wsp-probe-49/card/404NEXT
  python3 scripts/wsp-probe.py session49 -o out/wsp-probe-49/session49.txt \
      --asm out/wsp-probe-49/card/404NEXT/PROBE.IN
  python3 scripts/wsp-probe.py sound48 -o out/wsp-probe-49/sound48.wav
  cp out/wsp-probe-49/build/probe/BROWSER.BIN out/wsp-probe-49/card/404NEXT/BROWSER.BIN
  ```
  The sample browser's file is backed up in `out/wsp-probe-1/card-backup/404NEXT/BROWSER.BIN`.

## The card (I do this, with the card plugged in)

1. Pad A1 holds the test sound (from session 48; otherwise import `sound48.wav` there) and A2 is emptied:
   ```
   four0four-next-emu pads /run/media/jerome/SP-404SX delete A2
   ```
2. Copy `card/404NEXT/BROWSER.BIN` and `card/404NEXT/PROBE.IN` to the card's `/404NEXT/`, replacing the browser's
   file.

## Steps

1. [ ] Turn the volume down to a comfortable level, or unplug the outputs.
2. [ ] Put the card in, switch on, and wait for the Play page. Leave EXT SOURCE off. Make sure **bank A** is
   chosen (its button lit) and no effect button is lit.
3. [ ] Turn **CTRL 1, CTRL 2 and CTRL 3 fully right**.
4. [ ] Hold FUNC, press SUB PAD, and let go of both. After three seconds the unit runs by itself: FX 5 lights, the
   display shows 1.07's resample texts (`LEU`, `---`, `rEC`), the pad plays, then MFX lights and the pad plays
   again. Don't touch anything. After about forty seconds the display shows `End`. `E` and a number instead: note
   it. The unit stops responding: note the display and switch off.
5. [ ] Wait ten seconds (1.07 saves the pad's settings), press CANCEL, then switch off.
6. [ ] Plug the card into the computer and tell me the display at step 4. I copy `PROBE.OUT` and pad A2 into
   `out/wsp-probe-49/`, put the browser back, delete the probe's files, and put your samples back from session 48's
   backup if you want them.

`PROBE.OUT` holds core 1's working RAM after each effect is chosen (1.07's tables), so it stays out of git.

## The emulator's side

`cargo test --release -p four0four-next-machine --test wsp_probe -- --ignored session_49` runs the session to its
end. The CPU reads the emulator's memories, not the core model's, so the model's answers above come from the core
model (`wsp_core.rs`; its tests `the_control_word_says_where_the_reads_start` and
`the_second_place_has_its_table_at_0x3050_and_its_ports_0x28_higher` for marks 4, 5 and 7).

## Why the sequence is as it is

- Part 1 repeats session 48's steps from B3 to B4: the Looper chosen and resampled, the pad played once, then TAPE
  ECHO chosen, which 1.07 loads in the same place with the same table words. The ports are read with nothing
  playing, so anything in them comes from before.
- TAPE ECHO is switched off before part 2, so core 1 holds 1.07's start-up program when the probe saved it and when
  it puts it back.
- In a session with KEYs the probe runs its records from 1.07's knob scan, in the UI task. Writing core 1 back
  there stopped 1.07 in the emulator (an address error); the probe now writes it back from its background task
  when the experiments end.
- Each mark of part 2 clears both tables before setting its own, as 1.07 clears the place it leaves.
- Mark 11's reads are 1 s behind the writes, so the counts read in the first second after the table is set again
  were written before it was cleared, or not at all.
