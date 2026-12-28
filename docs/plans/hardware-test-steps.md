# The steps' test on the machine

A robot does the test: a file on the card that presses the buttons and turns the CTRLs for you, listens to what the machine
plays, and notes everything. A program on the computer then reads the result. It is the robot of
[3.10's test](hardware-test-3.10.md), with another script.

**Result:** on 26 December 2026, on the SP-404A in 3.10: the robot's 14 checks are good. In part 3, 6 hits heard instead of 8 in
the emulator: the robot's presses go on a little slower on the machine, and two steps are switched on just after their turn.
0.5 s of delay in the emulator gives the same 6 hits. Part 2 (to look at) is still to be done.

The machine keeps its 3.10: only `STEPS.PLG` changes, there is no update to make. Everything is in `out/steps-test/`, on the
computer only (made by `scripts/steps-test-kit.sh`). There is one command, with the card in the computer. It sees how far the
test is and says what to do next:

```bash
python3 card.py
```

## 1. The robot (about 4 min, without you)

- [ ] Card in the computer: `python3 card.py`. It first copies your sounds to the computer and checks the copy, then puts the
  test's content on the card. It doesn't touch `LIBRARY`.
- [ ] Turn the volume down. Put the card in the machine, on its power supply. Switch on, wait a few seconds.
- [ ] **SHIFT + SUB PAD**, then leave it alone. The buttons no longer answer, but for CANCEL, which stops the robot.
- [ ] At the end the display shows `End`. `E` and a digit: some parts failed, and the program will say which.
- [ ] Switch off. Card in the computer: `python3 card.py`.

If the display shows `bLc`, or nothing moves for two minutes, switch off and run `python3 card.py`.

## 2. To look at yourself (5 min)

The robot doesn't see the pads, and doesn't try the real buttons. After `python3 card.py restore keep`, which puts your sounds back
with the new `STEPS.PLG`:

- [ ] SHIFT + SUB PAD, `StP`, REC, an empty pad. Pads 9 to 12 stay dark.
- [ ] Press START/END/LEVEL: the button lights, and each column shows its level. The three levels are easy to hear.
- [ ] Hold a step and turn CTRL 2: the circles and the dashes are easy to read.
- [ ] Hold a step and turn CTRL 1 down: when stopped, its pad blinks.
- [ ] REC, then change steps fast, with both hands: nothing freezes.

## 3. Finish

```bash
python3 card.py restore
```

puts the card back exactly as it was. `restore keep` does the same and keeps the new `STEPS.PLG`. The copy of your sounds stays in
`backups/`, what the robot recorded in `results/`. To run the robot again: `python3 card.py again`.

## What the robot does

Its script is `scripts/steps-test-robot.txt`. It listens to what the processor mixes, before the effects chip and the outputs.
The program compares with the same robot played in the emulator.

| Part | What it does | What the program checks |
|---|---|---|
| 1 | Steps at 100, 66 and 33 %, one taken out | The levels heard, the saved pattern |
| 2 | The levels changed while it plays, the fine setting | The change on the next round, without a restart |
| 3 | A full pattern, 24 steps changed in 5 seconds | No beat out of place by more than 6 ms |
| 4 | The 22 ratchets, three of them listened to | The drawings, the rhythm, the saved pattern |
| 5 | Eight steps at 50 %, in the editor and in pattern mode | Neither always nor never, and about half |
| 6 | A ratchet and a step at 0 %, then a recording over them | The plain hit alone, the probabilities kept |
| 7 | CTRL 1, SHIFT + CTRL 1, LENGTH, pad 12 | The position shown |

Not tested: MIDI clock sync.
