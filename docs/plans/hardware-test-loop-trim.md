# The loop trim's test on the machine

A robot does most of it: a file on the card that presses the buttons and turns the CTRLs, and listens to what the machine plays. A program
on the computer then reads the result: where the samples were cut, to the frame, and whether what was heard has a hole. It is the robot
of [step pitch's test](hardware-test-step-pitch.md), with another script.

**The robot has run on an SP-404A (2026-12-29): all 24 checks are good.** Every sample was cut where the emulator cut it. Section 3, by ear,
is still to do.

| Measured | SP-404A | Emulator, a card that answers at once | Emulator, 1.5 ms |
|---|---|---|---|
| 128 bars: the first proposal, 1 s of it the robot's own | 5.5 s | 4.1 s | 4.3 s |
| 260 s of stereo read, while it plays at times | 65.1 s | 47.9 s | 51.3 s |
| Deleting what is outside 8 bars | 3.4 s | 2.2 s | 2.7 s |
| Deleting what is outside 128 bars | 21.1 s | 3.4 s | 8.5 s |
| The longest block of sound, with the drums' heaviest pattern | 75 % | 67 % | 68 % |
| The latest block | 0.06 ms | 0.00 ms | 0.00 ms |
| 1.07's memory in one piece, after eight openings | 802 KB | 801 KB | 801 KB |

The machine gets an update: the loop trim takes 16 KB of 1.07's memory, which the update file sets aside. The version screen shows `3.20`
with both: this build has no number of its own.

Everything is in one folder, on the computer only, made by `scripts/loop-trim-test-kit.sh`. It needs the version that the machine has at
that moment, for the way back. There is one command, with the card in the computer. It sees how far the test is and says what to do
next:

```bash
python3 card.py
```

## 1. Install (5 min)

- [ ] Card in the computer: `python3 card.py`. It first copies your sounds to the computer and checks the copy, then puts the
  test's content on the card. It doesn't touch `LIBRARY`.
- [ ] Machine on its power supply. Put the card in, switch on: `UPd`, then `Fin`. **Never switch off during `UPd`.** Switch off.
- [ ] Card in the computer: `python3 card.py` (it asks whether `Fin` came, and removes the update file).

## 2. The robot (about 7 min, without you)

- [ ] Turn the volume down, and CTRL 1 to 3 to the middle. Put the card in, switch on, wait a few seconds.
- [ ] **SHIFT + SUB PAD**, then leave it alone. The buttons no longer answer, but for CANCEL, which stops the robot.
- [ ] At the end the display shows `End`. `E` and a digit: some parts failed, and the program will say which.
- [ ] Switch off. Card in the computer: `python3 card.py`.

If nothing moves for five minutes, switch off and run `python3 card.py`. (Deleting what is outside 128 bars writes 46 MB: `trC` stays
on the display meanwhile.)

| Part | What it does | What the program checks |
|---|---|---|
| 1 | A hit between two silences, `OFF`, REC, DEL DEL | Only the silence is gone |
| 2 | 8 bars, the seam, a first DEL undone, then cut and played by 1.07 | Start and length to a few ms; no hole, on the page and then in 1.07 |
| 3 | A mono pad with a speed, a mute group, a pan and GATE: MARK, CTRL 1, CTRL 2 | On a beat, two bars and two beats more or less; its settings stay |
| 4 | An AIFF pad, half its tempo tapped | A whole number of bars at that tempo |
| 5 | 128 bars in stereo, played while they are read | How long the card takes; no block of sound lost; the cut; the memory left |
| 6 | 12 bars while the drums play their heaviest pattern | The processor's time; no block of sound lost |
| 7 | Everything turned, then CANCEL | The pad and its file are as before, to the byte |
| 8 | Opened, used and closed eight times | The memory comes back; silence |

What the emulator can't say is in part 5 and 6: how fast a real card is, and how much time the processor has.

## 3. To try yourself (15 min)

After `python3 card.py restore keep`, which puts your sounds back and keeps the version with the loop trim. Work on a pad you have a
copy of: DEL twice can't be undone.

- [ ] A pad with a song or a long loop on it: press it, then SHIFT + SUB PAD, CTRL 1 to `CUt`, REC. Bars are proposed.
- [ ] Press the pad: does it start on a beat? Press MARK on the first beat you want, as it plays.
- [ ] CTRL 3 to 4 or 8 bars, then LOOP: the last bar, then the first, round and round. Is the seam right?
- [ ] If it isn't: CTRL 2 a beat at a time; SHIFT + CTRL 2 if the tempo is half or double; or tap it with TAP TEMPO.
- [ ] REC, CANCEL twice, and play the pad. Then again in the page: DEL twice.
- [ ] While it reads (a percentage), are the buttons quick to answer?
- [ ] Take the card out while the page reads: `EJC`, and the machine still answers.

## 4. Back to the version before, if you want

Instead of `restore keep`, before step 3:

```bash
python3 card.py restore
```

Then switch the machine on (`UPd`, `Fin`), and run `python3 card.py` a last time.
