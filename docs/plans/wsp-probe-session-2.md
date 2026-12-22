# WSP probe, session 2 on the SP-404A

The second run of the WSP probe on the real chip ([the plan](wsp-probe-milestone.md), step P6), designed from
session 1's results (`docs/hardware/wsp.md`, "On the chip: probe session 1"). It captures the line input as the WSP
sends it, measures the data word again, and works on the step that stores: what it stores, the other values of the
operand's bits 12–10, and the ring of addresses it writes. It takes about five seconds. Nothing is flashed: the
probe is the same file as in session 1, run by the 404Next 3.00 already on the unit.

## What you need

- The SP-404A on its AC adaptor, with 404Next 3.00 (session 1 left it so), and its SD card.
- **A sound source for LINE IN**: a phone or a player, with a cable to the SP-404A's LINE IN, playing music without
  pauses at a normal level for the whole run.
- The session folder, `out/wsp-probe-2/` (not in git). To make it again:
  ```
  cd firmware && python3 src/tools/build.py ../official/sp404sx_sys_v107/sp404sx_up.bin \
      -o ../out/wsp-probe-2/build/sp404sx_up.bin --probe
  cd .. && mkdir -p out/wsp-probe-2/card/404NEXT
  python3 scripts/wsp-probe.py session2 -o out/wsp-probe-2/session2.txt \
      --asm out/wsp-probe-2/card/404NEXT/PROBE.IN
  cp out/wsp-probe-2/build/probe/BROWSER.BIN out/wsp-probe-2/card/404NEXT/BROWSER.BIN
  ```
  It holds `card/404NEXT/BROWSER.BIN` (the probe, not the browser), `card/404NEXT/PROBE.IN` (the experiments) and
  `session2.txt` (the same experiments, readable). The sample browser's file is backed up in
  `out/wsp-probe-1/card-backup/404NEXT/BROWSER.BIN`.

## Steps

1. [ ] On the computer, copy `card/404NEXT/BROWSER.BIN` and `card/404NEXT/PROBE.IN` from the session folder to the
   card's `/404NEXT/`, replacing the browser's file.
2. [ ] **Unplug the outputs and the headphones**, or turn the volume right down. The experiments change the
   effects core's program while it runs, and may make any sound, loud ones included.
3. [ ] Put the card in, switch on, and wait for the Play page (`---`). Don't turn on any effect.
4. [ ] Connect the sound source to LINE IN, start the music, and press **EXT SOURCE** so that it lights: the input
   then goes through the mixer. Keep the music playing until step 6.
5. [ ] Hold FUNC and press SUB PAD. The display shows `PRB`, then numbers (` 1` to `33`) for about five seconds,
   then `End`.
   - `E` and a number instead of `End`: note it. The results up to there are still written. `E04` means the
     results didn't fit; `E07` that the WSP sent no audio blocks for two seconds.
   - Nothing at all after ten seconds, or the unit stops responding: note what the display shows, then switch
     off. Nothing is kept, so a power cycle puts everything back.
6. [ ] Press CANCEL: the Play page comes back. Stop the music, press EXT SOURCE again so that it goes out, and
   unplug the source.
7. [ ] The effect check, as in session 1: press DELAY (or VOICE TRANS, ISOLATOR, DJFX LOOPER; not FILTER+DRIVE or
   MFX, [the picture](wsp-probe-effect-buttons.png)): it lights; press it again: it goes out. Headphones at low
   volume and a pad played with the effect on, if you like. Then switch off.
8. [ ] On the computer, copy the card's `/404NEXT/PROBE.OUT` into `out/wsp-probe-2/`, then put the browser's
   `BROWSER.BIN` back on the card and delete `PROBE.IN` and `PROBE.OUT` from it. (Or plug the card in and ask me.)
9. [ ] Tell me how it went: the display at step 5, what was playing, and anything you noticed.

`PROBE.OUT` holds 1.07's program read back from the chip (MARK 33) and its data while it ran (MARK 1), so it stays
out of git, like the rest of 1.07. What we learn from it goes in `docs/hardware/wsp.md`.

## What each part asks

Every test step runs as step 0 (and 1) of core 1's otherwise cleared program, on a data memory filled with a marker
(0x005A5A00) up to 0x37F, with 0x00400000 and 0x00200000 at 0x100/0x101 (inside the ring session 1 found) and at
0x2F0/0x2F1 (outside it). What differs from the marker 100 ms later is kept. Session 1's storing step is `0000 0900
4000`: format 00, bits 12–10 = 2, address 0x100, coefficient 0x4000 at scale ×1; it wrote 0x00005400 to all of
0x000–0x1FF.

| MARK | Experiment | Question |
|---|---|---|
| 1 | With 1.07's programs running and music at LINE IN: 8 blocks captured, both data memories read, 8 more blocks | Which of the channels the WSP sends carry the line input? Where does the input land in the data memory? |
| 2 | Core 1's program cleared, then 8 blocks, and core 1's 0x200–0x243 | Does the input still come back with the effects core silent? Does it reach core 1 through 0x200–0x243? |
| 3 | Six words written at 0x370–0x375 and two at 0x380–0x381, read back; two halfwords through the 16-bit port at 0x376 and 0x382, read back both ways; the 32-bit port read three times | Which bits of a data word are kept? How do halfwords land in a word, and in the 16-bit area? Does the 32-bit port step the index? |
| 4–13 | The storing step with one change each: coefficient 0, 0x2000, 0x7FFF, 0xC000; scale 1 and 3; bit 15; first-halfword bit 0, bits 3–2; address 0x080 | What decides the value stored (0x5400 in session 1)? |
| 14–16 | A read of 0x2F0 before the storing step, three ways (bits 12–10 = 4 with bit 15, 0 with bit 15, 4 without) | Does a read load what the store then writes? |
| 17–26 | One step with bits 12–10 at 1, 3, 5, 6 and 7, in format 00 (address 0x100) and format 01 (0x100 and 0x101) | Which other values store, and where? |
| 27–30 | The storing step for 0, 3000, 30000 and 300000 busy loops of the CPU, then stopped | How far does the ring move in a given time, and which way? |
| 31 | The storing step at address 0x300, and 16 blocks captured | Does an address above 0x1FF ring in 0x200–0x3FF? |
| 32 | The storing step at address 0x3C0, and 16 blocks (one turn of the ring) captured | Does what is stored at 0x3C0–0x3FF (which reads as 0) come out to the CPU? |
| 33 | Core 1 put back, and read back | Did the restore work? |
