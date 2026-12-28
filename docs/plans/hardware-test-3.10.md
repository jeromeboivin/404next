# 3.10's test on the machine

A robot does the test: a file on the card that presses the buttons and turns the CTRLs for you, listens to what the machine
plays, and notes everything. A program on the computer then reads the result. Yours to do: install, start it, a short
listening, and put your sounds back.

**Result (2026-12-26, SP-404A, update `0d782a37…`):** the robot went through to `End`, and its 24 checks are good. The short
listening (part 3), done afterwards with the original sounds, is good too. One point stays open: on the first try, with an
earlier version, one render out of 20 (all tries together) began 14.5 ms too late. It wasn't seen again, and its cause isn't
known.

Everything is in `out/hardware-test-3.10/`, on the computer only (made by `scripts/hardware-test-3.10-kit.sh`). There is one
command, with the card in the computer. It sees how far the test is and says what to do next:

```bash
python3 card.py
```

## 1. Install (10 min)

- [ ] Card in the computer: `python3 card.py`. It first copies your sounds to the computer and checks the copy, then puts the
  test's content on the card. It doesn't touch `LIBRARY`.
- [ ] Machine on its power supply. Put the card in, switch on: `UPd`, then `Fin`. **Never switch off during `UPd`.** Switch off.
- [ ] Card in the computer: `python3 card.py` (it asks whether `Fin` came, and removes the update file).

## 2. The robot (6 to 10 min, without you)

- [ ] Turn the volume down. Put the card in, switch on, wait a few seconds.
- [ ] **SHIFT + SUB PAD**, then leave it alone. The buttons no longer answer, but for CANCEL, which stops the robot.
- [ ] At the end the display shows `End`. `E` and a digit: some parts failed, and the program will say which.
- [ ] Switch off. Card in the computer: `python3 card.py`.

Towards the end it plays as fast as it can, on purpose. If the machine freezes, the display shows `bLc` after 20 seconds: switch
off, it is the fault already known with a slow card. All the rest is already recorded. If nothing moves for five minutes at
another moment, switch off too, and run `python3 card.py`.

## 3. A short listening (5 min)

The robot doesn't hear the headphone output, and doesn't try the real buttons. The program has taken it off the card and put the
real `BROWSER.BIN` there. Card in the machine, switch on:

- [ ] Bank E (the E/J button, steady light). Hold E1 for about thirty seconds: neither a click nor a hole. The same with E3.
- [ ] SHIFT + SUB PAD, turn CTRL 1: `Lib`, `StP`, `SdC`, `drU`, `rnd`. In `Lib`, listen to one of your files. CANCEL to leave,
  as many times as it takes.
- [ ] MARK, SELECT, the banks, the three CTRLs, an effect: everything answers.

## 4. Finish (5 min)

To put your sounds back and keep 3.10:

```bash
python3 card.py restore
```

Or to put your sounds **and** 3.00 back (then switch the machine on, `Fin`, and run `python3 card.py` a last time):

```bash
python3 card.py restore 3.00
```

The copy of your sounds stays in `backups/`, what was recorded in `results/`. To run the robot again from the start:
`python3 card.py again`.

## What the robot does

The firmware tested is the one to release, byte for byte: the update and the four plugins. Only `BROWSER.BIN` is replaced on the
test card, by a version that holds the same browser and the robot (`firmware/src/firmware/robot/robot.c`). Its script is
`scripts/hardware-test-3.10-robot.txt`.

| Part | What it does | What the program checks |
|---|---|---|
| 1 | Backup to 2, load from 1 | Each sound, pattern and setting |
| 2 | Four patterns put on pads, a cancelled render | Exact length, settings, first sound to within 2 ms, level, seam, content |
| 3 to 5 | Resamples: with the pattern, over another, all at once, with DELAY | First sound, content, holes, that the effect is there |
| 6 | A pattern step by step, the drums on a pad | The pattern, the sound |
| 7 | Sidechain, without and with DELAY | The held sound goes down, comes back, no click |
| 8 | Keys let go after a change of page, ten MARKs on a held key, fast playing | Silence afterwards |
| 9 | The drums, while the CTRLs turn, then away from their page | Neither a stop, nor a click, nor a hole |
| 10 | The library: listen to a file, load it | The sound heard, the pad identical to the file |
| 11 | Very fast playing | The machine still answers, and goes silent |

Parts 7 to 10 are listened to in what the machine's processor mixes, before the effects chip and the outputs: a fault after those
wouldn't be seen, hence the listening.

## If you have the time (5 min each, by hand)

- [ ] A render with a keyboard or a MIDI clock plugged in: it goes to its end, and MIDI works afterwards.
- [ ] EXT SOURCE on during a resample, with something in the input: you hear it, and it is on the pad.

Left out, because the emulator already proves them: a full card (`FUL`), backups from 1.07 and 3.00, each page's settings. This list
replaces those of `hardware-test-step-entry-and-sidechain.md`, of live resampling and of the
[development notes](../../firmware/docs/DEV_NOTES.md).
