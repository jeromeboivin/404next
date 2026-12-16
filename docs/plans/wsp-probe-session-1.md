# WSP probe, session 1 on the SP-404A

The first run of the WSP probe on the real chip ([the plan](wsp-probe-milestone.md), step P5). It reads what the
WSP shows of itself, then clears the effects core's program and runs single test steps of our own, and writes
everything it reads to the card. It takes a few seconds. Nothing is flashed: the probe is a card file, loaded
by the 404Next already on the unit (3.00, or a later build; the loader hasn't changed since 3.00).

## What you need

- The SP-404A on its AC adaptor, with 404Next installed, and its SD card **backed up first**.
- The session folder, `out/wsp-probe-1/` (not in git). To make it again:
  ```
  cd firmware && python3 src/tools/build.py ../official/sp404sx_sys_v107/sp404sx_up.bin \
      -o ../out/wsp-probe-1/build/sp404sx_up.bin --probe
  cd .. && mkdir -p out/wsp-probe-1/card/404NEXT
  python3 scripts/wsp-probe.py session1 -o out/wsp-probe-1/session1.txt \
      --asm out/wsp-probe-1/card/404NEXT/PROBE.IN
  cp out/wsp-probe-1/build/probe/BROWSER.BIN out/wsp-probe-1/card/404NEXT/BROWSER.BIN
  ```
  It holds `card/404NEXT/BROWSER.BIN` (the probe, not the browser), `card/404NEXT/PROBE.IN` (the experiments) and
  `session1.txt` (the same experiments, readable).

## Steps

0. [ ] If the unit runs anything but a 404Next release (a test build, say), put the 3.00 release back first. The
   probe was run in the emulator on both the release and the current build (`WSP_PROBE_FIRMWARE` picks the update
   file for `tests/wsp_probe.rs`). Make the release with `python3 firmware/patch.py
   official/sp404sx_sys_v107/sp404sx_up.bin -o out/wsp-probe-1/sp404sx_up-v3.00.bin` (SHA-256 `49642c1c…`), copy
   it to the card's **root** as `sp404sx_up.bin`, then power on: `UPd`, then `Fin`. **Never power off during
   `UPd`.** Power off, delete `sp404sx_up.bin` from the card, and check: hold MARK at power-on, the display shows
   `3.00`.
1. [ ] On the computer, copy the card's `/404NEXT/BROWSER.BIN` somewhere safe: it is the sample browser, and goes
   back at the end.
2. [ ] Copy `card/404NEXT/BROWSER.BIN` and `card/404NEXT/PROBE.IN` from the session folder to the card's
   `/404NEXT/`, replacing the browser's file.
3. [ ] **Unplug the outputs and the headphones**, or turn the volume right down. The experiments change the
   effects core's program while it runs, and may make any sound, loud ones included.
4. [ ] Put the card in, switch on, and wait for the Play page (`---`). Don't turn on any effect.
5. [ ] Hold FUNC and press SUB PAD, as for the browser. The display shows `PRB`, then numbers (` 1` to `19`) for
   a few seconds, then `End`.
   - `E` and a number instead of `End`: note it. The results up to there are still written. `E01` means the probe
     didn't find `PROBE.IN`; `E06` that it got no memory.
   - Nothing at all after a few seconds, or the unit stops responding: note what the display shows, then switch
     off. Nothing is kept, so a power cycle puts everything back.
6. [ ] Press CANCEL: the Play page comes back.
7. [ ] A quick check that effects still work. Press VOICE TRANS, DELAY, ISOLATOR or DJFX LOOPER (green in [this
   picture](wsp-probe-effect-buttons.png); not FILTER+DRIVE or MFX, red): it lights, as when you pick an effect.
   Press it again: it goes out. Filter+Drive's program is already in the effects core from power-on, so its button
   only sets two registers; any of the other four makes 1.07 upload that effect's own program into the effects core,
   the very memory the probe wrote, so it shows 1.07 still drives the core after the probe. If you like, plug the
   headphones in at low volume first and play a pad with that effect on: it should sound as it always does (the
   probe has finished by now, so the effects core runs 1.07's own program). Then switch off. If the button doesn't
   light, the unit stops responding, or the effect sounds wrong, note it: a power cycle resets the WSP in any case.
8. [ ] On the computer, copy the card's `/404NEXT/PROBE.OUT` into `out/wsp-probe-1/`, then put the browser's
   `BROWSER.BIN` back on the card and delete `PROBE.IN` and `PROBE.OUT` from it.
9. [ ] Tell me how it went: the display at step 5, and anything you noticed. I read `PROBE.OUT` with
   `python3 scripts/wsp-probe.py show out/wsp-probe-1/PROBE.OUT`.

`PROBE.OUT` holds 1.07's programs read back from the chip (MARK 2 and 19), so it stays out of git, like the rest of
1.07. What we learn from it goes in `docs/hardware/wsp.md`.

## What each part asks

| MARK | Experiment | Question |
|---|---|---|
| 1 | +0x34, +0x04, +0x1E of both cores, read 200–2000 times in a row, and +0x34 again 100 ms later | Does +0x34 count samples, or the moving base? Do the others change? |
| 2 | Both programs read back, 1536 steps each | Does the program read back as written? Do steps past the end repeat the start (a smaller memory)? |
| 3 | Data memory (1024 words) and working RAM (192), both cores, twice 100 ms apart | What changes while the programs run? How wide are the words? |
| 4 | Six words written to core 1 and read back at once | Which bits of a data word are kept? |
| 5 | Core 1's data memory filled with a marker, compared at once and after 100 ms; 4 blocks captured | Which words does the running effects program write? What does the WSP send back? |
| 6 | Core 1's program cleared as 1.07 clears it, then the same | Does an all-zero program still write anything? Does +0x34 still move? |
| 7–18 | One test step of our own as step 0 of an otherwise cleared program: each of the four formats, with the operand's bits 12–10 at 0, 2 and 4, reading 0x100 (0x00400000) and 0x101 (0x00200000), coefficient 0x4000 | Which steps write, where, and what? The first look at read versus store and at the formats. |
| 19 | Core 1 put back, and read back | Did the restore work? |
