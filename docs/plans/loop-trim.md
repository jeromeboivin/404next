# Loop trim

Trimming a sample to a whole number of bars, on the machine: the tool finds the beats, and the loop's end is where the
music's next bar starts, not where a tempo says it should be. Built 2026-12-29, and tried by a robot
on an SP-404A the same day, with all its checks good: [the test](hardware-test-loop-trim.md). It is in no release.

- `firmware/src/firmware/trim/detect.h`: the detector.
- `trim/bars.h`: what the page knows of a sample, and what the knobs do to it. No hardware in it.
- `trim/trim.c`: the page, a plugin (`TRIM.PLG`, `CUT` in the features menu).

## The page

[SHIFT] + [SUB PAD], [CTRL 1] to `CUT`, [REC]. It is about one pad at a time, the pad pressed last; another pad, of any bank,
takes its place. It proposes a start and a number of bars as soon as it can, and goes on reading.

| | |
| --- | --- |
| The pad | Plays from the start point, round and round; again: stops |
| [LOOP] | Plays the seam: the last bar, then the first, round and round |
| [CTRL 3] | `OFF`, 1, 2, 3, 4, 6, 8, 12, 16, 24, 32, 64, 128 bars, up to what fits. A percentage: not read that far yet |
| [CTRL 1] | The start, by beats; the length stays |
| [CTRL 2] | The end, by beats. At `OFF`: how much counts as silence |
| [MARK] while it plays | The start is the beat heard, or the half between two |
| [SHIFT] + [CTRL 3] | 4 beats a bar, or 3 |
| [SHIFT] + [CTRL 2] | Doubles or halves the tempo |
| [TAP TEMPO] while it plays | The tempo, from the fourth tap on |
| [SHIFT] + [CTRL 1] | Nothing: the knob can be turned back |
| [REC] | Stores the points, the BPM measured (between 40 and 200) and LOOP on. At `OFF`, the points alone |
| [DEL], blinking after [REC] | `TRC`: [DEL] again deletes what is outside the points, any other button doesn't |
| [CANCEL] | Leaves. What wasn't stored is as it was |

- `OFF` only takes the silence off both ends. A single hit starts there.
- `---`: no beat found. [TAP TEMPO] gives one, kept as it was tapped, its beats even; and `OFF` works.
- `PRT`: the bank is protected. `CHP`: its bank is chopped. `EJC`, `ERR`: the card.
- Nothing is written before [REC]: the pad's record isn't touched, and the page plays the sample with a player of its own.
- A pad that has its own start point keeps it, moved to the closest beat, and is read from 10 s before it.
- Level, GATE, REVERSE, speed, mute group and pan stay, also through [DEL].
- Up to 10 minutes of a sample are read.

### What was found on the way

- 1.07's FAT driver won't open a pad's file twice, but duplicates the handle its loader opened first. It reads whole
  sectors: asked for less at the end of a file, it answers with an error, so a whole buffer is always asked for.
- 1.07 empties a pad whose points are less than 1,024 frames apart, so they are never stored closer than 1,100.
- 1.07's truncate is a job of its file task. While it runs the page's tick waits, so the fork's own tick can't take the
  pad's speed, mute group and pan off before the pad has its new fingerprint.
- A start marked between two beats doesn't move the beats: the end is as far after its beat as the start is after its own.
  Beats made to go through such a mark slid back to the music within a bar, which came out a quarter of a second long.
- At a tempo halved by hand the beats are every second one of those before. Followed on their own at the slow tempo, they went over to
  louder snares in between, and the loop came out a quarter of a slow bar too long.
- The page works in 1.07's timer task, which comes before the panel's. Until it rested 2 ms in every 12, the buttons went unread for up to half a second
  while a sample was read, in the emulator made as slow as the SP-404A. Now 20 ms at most (`the_buttons_answer_while_it_reads`).
- After a cut to 24 bars or more the page could come back on 4 bars: the length was compared with the tempo times the beats, which is not exact
  enough over that many. It is compared with the beats themselves now.
- 1.07 keeps some 600 bytes for a pad, given back and taken again when the page stores it. With other pads on the card they landed behind the page's own memory, and
  left 1.07's heap in two pieces: 1,219 KB in one piece became 1,022, and the generator needs 723. The pad is loaded once more when the page
  gives its memory back (`the_memory_stays_in_one_piece`).

### How well it does

`trim_measure.py --page`, on 70 s cuts of the same recordings: [MARK] where the reference has a first beat, 20 ms early or late
as a finger is, the tempo doubled or halved by hand where it had to be. Both sets together:

| Bars | Within 35 ms | Within 60 ms | Over 250 ms | Median | Marks |
| --- | --- | --- | --- | --- | --- |
| 1 | 92 % | 95 % | 4 % | 9 ms | 225 |
| 2 | 92 % | 94 % | 5 % | 10 ms | 227 |
| 4 | 91 % | 93 % | 4 % | 10 ms | 226 |
| 8 | 89 % | 91 % | 5 % | 11 ms | 228 |
| 16 | 89 % | 92 % | 4 % | 10 ms | 198 |

The start itself is within 35 ms of the reference's first beat for 93 to 95 %.

In the emulator (`crates/four0four-next-machine/tests/trim.rs`, on drums made up there): 8 bars stored and cut are
played by 1.07 after a power cycle, a loop later sample for sample the same. A mono pad and an AIFF one get the right
points and are cut to them. On seven real recordings the page's own playing has no gaps, on four of them also while it
reads. The first proposal of a pad comes about 2.5 s after it is chosen, 32 bars at 100 BPM after some 10 s. The card is
faster in the emulator than a real one.

Memory: a slot of 16 KB, and for the pad on the page 114 KB of 1.07's free memory, 37 KB for the first-beat search and 800 bytes a
second of sound, given back as it closes.

## How the detector was measured

`firmware/src/tests/trim_measure.py`, on 57 commercial recordings that aren't in the repository: rock, jazz, soul, French
and African songs, 1930s swing, live takes, most played without a click. 32 of them were used to tune it; the other 25,
by other artists, were measured once it was tuned. The reference is a neural beat tracker's beats (beat-this), not a
person's; places where that reference isn't steady are left out.

**The loop's length**, from a given first beat, the tempo's octave right (as after the owner's double, half or tap).
Within 35 ms of the reference:

| Bars | Tuning set | Unseen | Together |
| --- | --- | --- | --- |
| 1 | 26 of 32 | 22 of 25 | 84 % |
| 2 | 26 of 32 | 21 of 25 | 82 % |
| 4 | 27 of 32 | 21 of 25 | 84 % |
| 8 | 22 of 25 | 20 of 24 | 86 % |
| 16 | 20 of 21 | 20 of 21 | 95 % |
| 32 | 15 of 19 | 19 of 20 | 87 % |
| 64 | 14 of 15 | 15 of 16 | 94 % |
| 128 | 3 of 5 | 6 of 6 | 9 of 11 |

Half of the lengths are within 8 to 17 ms (22 ms for the tuning set's 128 bars). Most misses are off by the same amount at
every length, a quarter to half a beat: the detector slid off the beat in the first bars and stayed there. The longer rows have fewer songs:
those steady enough to be counted.

**Alone**, on 30 s cuts from anywhere, nothing told but 3 or 4 beats a bar:

| | Tuning set | Unseen |
| --- | --- | --- |
| Tempo right | 83 % | 89 % |
| Tempo half or double | 12 % | 6 % |
| Proposed start on a beat | 82 % | 85 % |
| Proposed start on a first beat | 50 % | 61 % |

The unseen recordings at a quarter and a sixteenth of their level give nearly the same.

**Silence**: pieces of the 32 recordings between stretches of made-up noise. Down to noise at -50 dB the start is within
5 ms in every case. At -40 dB it is for 99 % of the single hits, but 85 % of them lose the end of their tail (some 20 ms), and for
only 64 % of longer pieces: the knob is for those. On pieces without any silence, 2 % lose more than 20 ms at the start and
3 % at the end.

## What it costs

Compiled for the SH-2A (`-O2`) and run by the emulator's CPU, alone, with the cycle model of
`crates/four0four-next-machine/tests/drums_cycles.rs`. Six recordings gave the same answers as on a PC, bit for bit.
An estimate: no audio interrupt and no card in it.

| | Time at 200 MHz |
| --- | --- |
| Reading a second of sound | 0.08 s |
| Tempo, once | 0.44 s |
| Following the beats of 260 s | 0.37 s |
| First beat, silence | under 0.01 s each |

So 8 bars at 120 BPM take about 2 s and 128 bars about 21 s, plus whatever the audio interrupt and the card take. The
card's speed isn't known.

Memory: 5.4 KB of code and tables, 16 KB of working room, 37 KB for the first-beat search, and 800 bytes a second of
sound: about 70 KB for 8 bars, 270 KB for 128.
