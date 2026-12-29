# The bass's test on the machine

A robot does most of it: a file on the card that presses the buttons, listens to what the machine plays, and times the processor. A
program on the computer then reads the result. It is the robot of [the generator's test](hardware-test-generator.md), with another
script and a meter for the processor's load. What it can't do is say what sounds good.

**Result:** not done yet.

The machine gets an update: the bass takes 12 KB more of the memory that 3.20 leaves to 1.07. The way back to 3.20 is planned for. The
version screen shows `3.20` with both: this build has no number of its own.

Everything is in `out/bass-test/`, on the computer only (made by `scripts/bass-test-kit.sh`). There is one command, with the card in
the computer. It sees how far the test is and says what to do next:

```bash
python3 card.py
```

## 1. Install (5 min)

- [ ] Card in the computer: `python3 card.py`. It first copies your sounds to the computer and checks the copy, then puts the
  test's content on the card. It doesn't touch `LIBRARY`.
- [ ] Machine on its power supply. Put the card in, switch on: `UPd`, then `Fin`. **Never switch off during `UPd`.** Switch off.
- [ ] Card in the computer: `python3 card.py` (it asks whether `Fin` came, and removes the update file).

## 2. The robot (about 6 min, without you)

- [ ] Turn the volume down. Put the card in, switch on, wait a few seconds.
- [ ] **SHIFT + SUB PAD**, then leave it alone. The buttons no longer answer, but for CANCEL, which stops the robot.
- [ ] At the end the display shows `End`. `E` and a digit: some parts failed, and the program will say which.
- [ ] Switch off. Card in the computer: `python3 card.py`.

If nothing moves for two minutes, switch off and run `python3 card.py`.

| Part | What it checks |
|---|---|
| 1 | A Backup Save holds `BASS.BIN` |
| 2, 3 | The processor: the heaviest drums alone, then with two waves, acid and a supersaw; the same while 12 pads ring. In part 3 a lost block is noted, not counted as a failure |
| 4, 5 | The bass sounds as in the emulator, as it plays and on a pad. On a pad and alone, it should be the same nearly to the bit |
| 6 | A chance is drawn again in each round |
| 7, 8 | A line written on the page, note, length, chance, accent, slide; the mute |
| 9 | A pad goes on without a hole while a render is made |
| 10, 11 | Renders through the delay and the filter: their length, where they start, no block lost |
| 12 | With the effects off a render is dry again; the generator leaves the bass alone; the memory; silence |

## 3. To listen to yourself (15 min)

After `python3 card.py restore keep`, which puts your sounds back and keeps the version with the bass:

- [ ] SHIFT + SUB PAD, CTRL 1 to `drU`, REC. LO-FI: it lights, `b 1`. The pads play notes.
- [ ] EXT SOURCE + each of the 16 keys, then a note. Write down the sounds that are too loud, too quiet or that you don't like.
- [ ] `ACd`: a few steps, LENGTH + a step (slide), BANK E/J + a step (accent), then CTRL 1 and CTRL 2 while it plays. Clicks? Steps in
  the sweep?
- [ ] Switch off and on: the line is still there.
- [ ] A render with an effect you like: does it loop without a gap?

## 4. Back to 3.20, if you want

Instead of `restore keep`, before step 3:

```bash
python3 card.py restore
```

Then switch the machine on (`UPd`, `Fin`), and run `python3 card.py` a last time.
