# Step pitch's test on the machine

A robot does most of it: a file on the card that presses the buttons and turns the CTRLs, and listens to what the machine plays. A program
on the computer then reads the result, and measures the pitches. It is the robot of [the steps' test](hardware-test-steps.md), with
another script.

**Done on an SP-404A, 2026-12-29:** `End`. The pitches are right to the cent, the view, the changes while it plays and the recording over a pattern too, and
no block of sound was lost. Parts 1 and 7 were `DIFFERENT`: the notes at +24 came late, 25 ms in stereo, and the check allows 15
([A late start](step-pitch-milestone.md#a-late-start)). Parts 5 and 6:
[the card's limit](step-pitch-milestone.md#the-cards-limit).

**Left:** the robot again with the build that puts them on time: all is good in the emulator, on both cards. Then section 3, by ear.

The machine gets an update: the pitch is played by the update file, not by a plugin. The version screen shows `3.20` with both: this
build has no number of its own. Step pitch is released with the bass, so the build to test is the one with both of them, once
[the bass's own test](hardware-test-bass.md) is over and its card is put back.

Everything is in one folder, on the computer only, made by `scripts/step-pitch-test-kit.sh`. It needs the version that the machine
has at that moment, for the way back. There is one command, with the card in the computer. It sees how far the test is and says what to
do next:

```bash
python3 card.py
```

## 1. Install (5 min)

- [ ] Card in the computer: `python3 card.py`. It first copies your sounds to the computer and checks the copy, then puts the
  test's content on the card. It doesn't touch `LIBRARY`.
- [ ] Machine on its power supply. Put the card in, switch on: `UPd`, then `Fin`. **Never switch off during `UPd`.** Switch off.
- [ ] Card in the computer: `python3 card.py` (it asks whether `Fin` came, and removes the update file).

## 2. The robot (about 3 min, without you)

- [ ] Turn the volume down. Put the card in, switch on, wait a few seconds.
- [ ] **SHIFT + SUB PAD**, then leave it alone. The buttons no longer answer, but for CANCEL, which stops the robot.
- [ ] At the end the display shows `End`. `E` and a digit: some parts failed, and the program will say which.
- [ ] Switch off. Card in the computer: `python3 card.py`.

If nothing moves for two minutes, switch off and run `python3 card.py`.

| Part | What it does | What the program checks |
|---|---|---|
| 1 | A tone at six pitches, -24 to +24, in mono and in stereo | Each pitch to 10 cents, each note on time |
| 2 | The pitch view, stopped | Each new pitch is heard, then silence; the saved pattern |
| 3 | Pitches changed while it plays | The change on the next round; the saved pattern |
| 4 | A ratchet and probabilities at 0 %, then a recording over them | The pitch of the plain hit; nothing lost |
| 5, 6 | Long samples from the card, one and two octaves up, more and more at once | How many are whole, and that no block of sound is lost |
| 7 | The first pattern again | As at first, then silence |

Parts 5 and 6 are what the emulator can't say: how fast a real card is. Only the fewest pads have to be whole there. The other numbers are in
[the card's limit](step-pitch-milestone.md#the-cards-limit).

## 3. To try yourself (10 min)

After `python3 card.py restore keep`, which puts your sounds back and keeps the version with the pitch view:

- [ ] SHIFT + SUB PAD, `StP`, REC, an empty pad. TIME/BPM: it lights.
- [ ] Hold a step and turn CTRL 3 slowly: each semitone comes, and `0` is easy to find in the middle.
- [ ] The preview while stopped: no click that bothers you, and it stops when you let go.
- [ ] Look at a step (hold it, let go): it stays. A short press takes it off.
- [ ] REC, then change pitches while it plays. Write a bass line with one sample.
- [ ] START/END/LEVEL, then TIME/BPM: one light at a time.

## 4. Back to the version before, if you want

Instead of `restore keep`, before step 3:

```bash
python3 card.py restore
```

Then switch the machine on (`UPd`, `Fin`), and run `python3 card.py` a last time.
