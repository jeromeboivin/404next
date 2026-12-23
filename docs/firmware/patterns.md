# Patterns: how 1.07 plays them, and how to step them

How 1.07's sequencer is clocked, where it keeps its position and tempo, how to start a pattern from any tick at any
tempo, and how to run the whole engine block by block, faster than it plays. Steps R1 and R3 of
[the pattern render plan](../plans/pattern-render-milestone.md). Addresses only: nothing of 1.07 is here.

The pattern file, and where loaded patterns sit in memory, are in the step entry plan:
[The pattern file, as 1.07 reads it](../plans/step-entry-milestone.md#the-pattern-file-as-107-reads-it) and
[How 1.07 keeps patterns](../plans/step-entry-milestone.md#how-107-keeps-patterns). The audio path is in
[`docs/hardware/wsp.md`](../hardware/wsp.md), the mixer in [preview.md](preview.md).

**[E]**: seen in the emulator, by tracing 1.07 or by the render probe, a throwaway build that is
not in this repository. The pattern render (`firmware/src/firmware/render`) is built on what it showed.
**[R]**: read in the disassembly only.

## Who does what

1.07 is a set of tasks with fixed priorities, 1 the highest. Each has an event flag of its own, where it waits when it
has nothing to do. **[E]**

| Task | Entry | What it does |
|---|---|---|
| audio interrupt | `audio_out_block`, 0x0C0948D4 | Every 32 frames: one call of `mixer`, through the word at 0xFFF80F94 |
| MTU2 channel 2 interrupt | `mtu2_tick`, 0x0C0B244C | Every millisecond: moves the sequencer's clock on |
| 1, samples | 0x0C0951B0 | Starts voices, and fills their buffers from the card |
| 3, card | 0x0C0D43E8 | The card's driver |
| 5, player | 0x0C0B5034 | Takes events from the ring as their tick comes, and asks task 1 for notes |
| 7, reader | 0x0C0B6724 | Reads the pattern ahead, into the ring |
| 8, timer | 0x0C0EF43C | Every 100 ms: the autosave, the fork's tick, a plugin's `tick` |
| 10, panel | 0x0C0D17D8 | The pages: a plugin's `event` and `refresh` |

So everything that makes a pattern's sound is above the two tasks a plugin's code runs in, or in an interrupt.

**One call of `mixer` is a whole step of the voices. [E]** It mixes the 12 voices into the block of the stream object at
0x0C17931C, and moves each voice on, Time Modify and the fork's varispeed included. It asks task 1 for the next 4096
frames when a buffer runs out. Nothing else in the interrupt has to run for the voices to go on.

## The clock

A block of words at 0x0C1389D8 **[E]**, moved on by `mtu2_tick` alone:

| Offset | What |
|---|---|
| +0 | The position, in ticks (96 a quarter note). It counts on: a pattern's start or its loop doesn't reset it |
| +4 | The ticks the player has dealt with |
| +8 | The metronome's next tick |
| +16 | The time, in 24ths of a millisecond: `mtu2_tick` adds 24 |
| +20, +24, +28 | The time of the next clock, the time of the last interrupt, and the fraction of a tick carried over |
| +32 | The position at the next clock |

- **A clock is 4 ticks**, a 24th of a quarter note, as MIDI's. It lasts 6,000,000 / (100 × BPM) units, the remainder
  carried to the next one, so a tempo doesn't drift. Between two clocks the position is interpolated. **[R]**, and
  **[E]** that the notes are still in place at the end of 10.7 s at 90 BPM.
- When the position passes +4, `mtu2_tick` sets bit 2 (value 4) of the player's flag (task 5); value 8 is the metronome.
- **The transport** is the word at 0x0CDAA508: 0 stopped, 1 about to start (it starts at the next clock), 2 playing, 3 and
  4 on their way to a stop. **[E]** for 0, 1 and 2.
- **Outside sync** changes how the word at 0x0CDAA500 + 4 and the interval at + 20 are used: 1 is the internal clock.
  The setting MIDI SYNC is the halfword at +52 of the sequencer's block: 0 AUTO, 1, 2 OFF. 0x0C0BA62C(mode) sets and stores it. With
  outside sync the transport waits for a MIDI clock, so a render turns it off meanwhile. **[E]**
- **A stop** asked for with 0x0C0B9AA4 also waits for the next clock, and a note due by then still starts. **[E]**
- **Going back to the start** of a pattern takes the player several calls of `mtu2_tick`, each a millisecond apart: the ticks dealt with
  (+4) stay behind the position meanwhile, and the notes on the first tick come up to 2 ms late. **[E]** The render makes these calls within one
  block.

**The tempo**, in hundredths of a BPM, is the halfword at 0x0CDAA510, set by 0x0C0B2A44(BPM × 100), which takes 4000 to
20000 and nothing while MIDI sync is on. The current pattern's is also at +6 of the sequencer's block (whose address is at
0x0C13B230), 10200 on a new card. **[E]** The pattern file has no tempo.

## The position in the pattern, and passes

- **The tick in the pattern** is at 0x0C13B234 (`SEQ_TICK`): 0 to the length less one, then 0 again. **[E]**
- **The reader's own**, ahead of it, is at 0x0C13B240.
- **1.07 keeps no count of passes.** The position at 0x0C1389D8 counts on across loops, so
  (position − position at the start) / length is the pass. **[E]** A render needs neither: it counts frames.
- **The ring** between reader and player, at 0x0CDAA79C, holds 512 events of 8 bytes. The reader fills it as it runs low,
  over the loop's end: a pattern loops with no gap and nothing to do at the seam. **[E]**

## Playing a pattern from a tick, at a tempo

What the probe does, in this order **[E]**:

1. **Stop**: 0x0C0B9AA4().
2. **Choose the pattern**: 0x0C0B9BD4(2, n, 0), n from 0 (A1) to 119.
3. **The tempo**: 0x0C0B2A44(BPM × 100).
4. **To start elsewhere than at 0**: as 1.07 does for a MIDI song position (0x0C0B2708), write 0 at 0x0C13B218 and
   0x0C13B228, the tick at 0x0C13B220, and last 1 at 0x0C13B208; then set bit 1 (value 2) of task 5's flag, with
   `set_flag`(5, 2), 0x0C0EE768. Then let the player and the reader settle.
5. **Start**: 0x0C0B9AC0().

From tick 384 of a two-bar pattern at 90 BPM, that plays the second bar, then the first, and so on: every note where the
same pattern played from 0 has it, to the block.

0x0C0B9BD4(5, bar, 0) goes to a bar from 1, by the same block. **[R]**

**Steps 1 and 2 only work from the panel task (10).** They ask the reader and wait for its answer on *that task's* flag,
bit 15, whoever calls. From the timer task they never come back. **[E]** So a plugin's `event` or `refresh` does them, not
its `tick`. Starting, the tempo and the locate don't wait.

## Stepping it, with the output detached

**It works in the emulator**, from the 100 ms tick. What the probe does:

- **Detach.** A hook in the mixer chain (`browser/mixchain.h`) that fills the output's block with zeros and does not call
  the mixer; MTU2 channel 2 stopped (bit 2 of 0xFFFE4280).
- **A step**, 32 frames:
  1. Move the time at 0x0C1389E8 on by the block's 17.415 units (17 or 18, the remainder carried). `mtu2_tick` adds 24
     itself, so the probe adds 17 − 24 or 18 − 24 and calls it, as the interrupt would.
  2. Wait until tasks 1, 5 and 7 have nothing to do. They run as soon as their flag is set, being above; waiting is only
     for the card.
  3. With interrupts out, point the stream object at a block of ours, call the mixer, put the object back.
- **Is a task idle?** Its flag's object is at the word 0x0CDB0898 + 4 × flag; the flag of task t: i = word at 0x0CDB24D4 + 4t, then the
  word at 0x0C138E2C + 24i + 8. The word at +4 of the object is the bits set, the byte at +9 the task waiting on it, 0 for none. **A task that
  waits isn't always idle:** one that has asked another for something, such as the card, waits on the same flag for bit 15 alone, the
  answer. What it waits for is word 6 of the block that its task block's first word points to (task blocks: 0x0CDB0D28 + 4 × task).
  So: idle when it waits, no bit is set, and it isn't waiting for 0x8000. **[E]**
- **Attach.** Channel 2 on again, and the hook passes the mixer's calls on.

**One thing in the engine does need the interrupt.** A pad struck again while it still sounds has its old voice faded out
first. Task 1 moves it to a list of voices let go (their number is at 0x0CCB7B00) and turns round and round (0x0C0845B8)
until the mixer has finished them. Nothing below task 1 runs meanwhile, so a step that waits for it waits for ever. The
probe's hook makes the block itself, in the interrupt, whenever that number isn't 0, and the block goes into the render
like the others: that is also when 1.07 lets time pass. In the probe's patterns that is one block each time. A
render built on this must do the same.

**Is it the same sound? [E]** Against the dry output of the same patterns played by 1.07 in the emulator:

- A long stereo pad streamed from the card, Time Modify slower and faster, and varispeed: 8 seconds each, alone,
  **sample for sample**. Two of them together: exactly the sum of each alone, to the last bit.
- **The notes' places are steadier.** 1.07 starts a note at the first block after a millisecond's interrupt and what the
  tasks then take, so the same note comes a few blocks earlier or later. Over the probe's short pattern the notes were
  within 38 frames (0.9 ms) of each other's right place in the render, and 142 (3.2 ms) as played.
- **Where it starts.** The player deals with tick 0 some blocks after the start is asked, 8 in the emulator, and `SEQ_TICK` moves then; the notes of a
  tick are heard from the next block on. The render begins there, so a note on tick 0 is in its first two frames.
- **The probe's late first notes on the SP-404A**, by 928 or 992 frames in three files of five: it took a task waiting for the card as idle,
  so time went on while the pad's file was being opened. A slow card in the emulator (`Sdhi::latency`) gives the same fault, 64 to 1,216 frames by
  the card's time, and none once the wait is told apart. That it is the whole cause on the machine is still to be heard there.
- **Exact in length**, as the render counts frames. A block is 32 of them, so a pass that isn't a whole number of blocks
  puts its notes up to 31 frames later than another pass.

On the SP-404A the probe ran at 1.54 to 2.86 times real time, writing included
([3.10 plan](../plans/v3.10-milestone.md), stage 3): the emulator counts instructions, not cycles, and its card answers at once.

## The level

A voice at level 127 reaches its bus at 127/1024 of its sample, and the dry output is the four buses added up, times 8, so
a pad made of the buses' sum × 8 plays as loud as the pattern did (8 × 127/1024 = 0.992, a tenth of a decibel under).
On the SP-404A the probe measured 8.06, and saturation at full scale, as in the emulator.
