# The generator's test on the machine

A robot does the test: a file on the card that presses the buttons, listens to what the machine plays, and times it. A program
on the computer then reads the result. It is the robot of [3.10's test](hardware-test-3.10.md), with another script and a clock.

**Result:** passed on an SP-404A on 2026-12-28, at the third run: all 20 checks. The first two runs failed parts by the robot's own fault,
and showed that some new sounds were silent on their plain hits, since corrected. Still to do: listening (step 3).

This time the machine gets an update: the generator takes memory that 3.10 leaves to 1.07. The way back to 3.10 is planned for.
Everything is in `out/generator-test/`, on the computer only (made by `scripts/generator-test-kit.sh`). There is one command, with
the card in the computer. It sees how far the test is and says what to do next:

```bash
python3 card.py
```

## 1. Install (5 min)

- [ ] Card in the computer: `python3 card.py`. It first copies your sounds to the computer and checks the copy, then puts the
  test's content on the card. It doesn't touch `LIBRARY`.
- [ ] Machine on its power supply. Put the card in, switch on: `UPd`, then `Fin`. **Never switch off during `UPd`.** Switch off.
- [ ] Card in the computer: `python3 card.py` (it asks whether `Fin` came, and removes the update file).

## 2. The robot (about 5 min, without you)

- [ ] Turn the volume down. Put the card in, switch on, wait a few seconds.
- [ ] **SHIFT + SUB PAD**, then leave it alone. The buttons no longer answer, but for CANCEL, which stops the robot.
- [ ] At the end the display shows `End`. `E` and a digit: some parts failed, and the program will say which.
- [ ] Switch off. Card in the computer: `python3 card.py`.

If the display shows `bLc`, or nothing moves for two minutes, switch off and run `python3 card.py`.

## 3. To listen to yourself (10 min)

The robot doesn't hear the headphone output, and can't say what sounds good. After `python3 card.py restore keep`, which puts your
sounds back and keeps the generator:

- [ ] SHIFT + SUB PAD, CTRL 1 to `drU`, REC, then MARK: `Lod`, then `P` and a number.
- [ ] SUB PAD plays. SHIFT + SELECT a few times: neither a click nor a hole in the headphones when the new patterns come.
- [ ] A pad: a new sound, close to what you expect in that place. Note which are too loud or distort.
- [ ] REC, switch off and on: your patterns are there. MARK, DEL: the drums from before come back.

## 4. Back to 3.10, if you want

Instead of `restore keep`, before step 3:

```bash
python3 card.py restore
```

It puts the card back exactly as it was, with 3.10's update on it. Switch on (`UPd`, `Fin`), then run `python3 card.py` a last time.
The copy of your sounds stays in `backups/`, what the robot recorded in `results/`. To run the robot again:
`python3 card.py again`.

## What the robot does

Its script is `scripts/generator-test-robot.txt`. It listens to what the processor mixes, before the effects chip and the
outputs. What the generator makes is never the same twice: the program compares the machine's recordings with each other, not
with the emulator's.

| Part | What it does | What the program checks |
|---|---|---|
| 1 | Opens the generator, makes 12 patterns, then 8 sounds and 12 patterns | How long it takes |
| 2 | The same while the drums play | No block of sound lost |
| 3 | REC, DEL, REC | What was heard is kept, the drums from before come back byte for byte, patterns 13 to 16 stay |
| 4 and 5 | Converts two patterns, the second over the first | How long, the pads, and that each sounds as it did in `drU` |
| 6 | A steady tone read from the card, while the generator opens and works | Neither a hole nor a click |
| 7 | Four long pads, the drums and the generator at once | No block of sound lost |
| 8 | Opens, makes and closes ten times | The models still fit in memory, the machine answers, then is silent |

A block is what the machine works out at once: 32 samples, 0.7 ms.

Not tested: the real buttons, a full or removed card, a MIDI clock.
