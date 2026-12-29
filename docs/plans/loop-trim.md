# Loop trim: the detector

Trimming a sample to a whole number of bars, on the machine: the tool finds the beats, and the loop's end is where the
music's next bar starts, not where a tempo says it should be. Stage 1, 2026-12-29: the detector alone
(`firmware/src/firmware/trim/detect.h`). There is no page yet, no plugin, and nothing has run on an SP-404.

## How it was measured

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

## For the page

- Cut `TD_LEAD` (10 ms) before both beats: one attack in ten comes earlier than its beat by that much or more.
- The start set by ear goes to `td_follow` as its first beat (within 25 ms). This is also what puts right a detector half a
  beat off, which stepping by whole beats can't.
- After [SHIFT] + [CTRL 2], follow the beats again from the chosen start: half the tempo must keep that beat.
- The follower goes on into the silence after the music: stop the bars that fit at what `td_sound` says.
