# WSP run: 1.07's Filter+Drive in an offline runner

**Goal:** run one of 1.07's effect programs, Filter+Drive, on a model of the WSP built from what the probe learnt
(`docs/hardware/wsp.md`, sessions 1–22), and let where it goes wrong pick the next probes. The probe sessions went
field by field; this works from the other end, as the probe milestone planned
([wsp-probe-milestone.md](wsp-probe-milestone.md), "the input to the next milestone").

**Not a release.** The emulator kept its bypass stand-in (`wsp.rs`) through steps 1–8, with the runner a dev tool
beside it; step 9 runs the effect that is on inside the emulator.

## Decisions (2026-12-15)

As settled with the owner:

- **An offline runner first.** A dev tool boots the emulator on 1.07, takes core 1's program and working RAM as 1.07
  uploaded them, runs them over a test signal sample by sample, and writes a WAV. Not live in the emulator, and not
  core 0 (the mixer): those come later, if this works.
- **Filter+Drive only.** FX 1 is in core 1 from power-on, a filter and drive should need no delay memory (step 1
  checks), and its three knobs write known coefficients (cutoff, resonance, drive).
- **Judged by behaviour, without hardware.** No recordings of the unit: the output must behave as the effect
  should. Bypass passes the signal; the cutoff knob moves a low-pass corner; resonance adds a peak; drive adds
  harmonics and loudness. Plots of frequency responses and WAVs, not sample-exact comparisons.
- **Roland's data stays local.** The program comes from `official/` at run time, as the tests already do; the
  runner's WAVs and dumps go to `out/`. Tests skip when `official/` is missing. Nothing from gearmulator.

## What we already know

From `docs/hardware/wsp.md` (the session that found each, in brackets):

- **A step:** three halfwords. Bits 15–14 of the first are the format (00 multiply, 01 two operands, 10 conditional
  register write, 11 register write and conditional jump). The second holds bit 15 (write the product), the scale
  (bits 14–13: ×1, ×2, ×4, ×16), the kind (bits 12–10: 4 loads X, 1/2/3 store the result / second / third
  register) and an address (bits 9–0). The third is a signed Q15 coefficient, or a second operand in format 01
  (1–9, 13).
- **Arithmetic:** the product is X held before the step × the coefficient × the scale, saturated (2, 6). Bits 3–2
  of the first halfword pick the multiplier's input: X, K, the second register, the result (8–9, 21–22). Bits 6–4
  write the second register: 0, the third register, X, the coefficient << 8/12/16, the result; format 10 and 11
  add or subtract X with bits 8 and 11 (12–16, 20–22).
- **Memory:** 0x000–0x1FF is a ring, relative to a base that goes down by one each sample (2–4); 0x200–0x37F is
  absolute and in two banks that swap each sample (3–5); 0x380–0x3BF 16 bits wide; 0x3C0–0x3DF constants (21).
- **Control:** format 11 jumps forward by its address's bits 9–4 after one more step, on the condition in bits 3–0
  tested on the second register as the step before left it (13, 17–20). Format 10 writes the second register only
  when that condition holds (22).

## Unknowns, and where each gets resolved

| Unknown | How |
|---|---|
| Where the input arrives and the output leaves core 1's memory (0x200–0x243 is written from outside: session 1) | Runner: feed a signal into each candidate, see where it comes out; 1.07's shared I/O addresses (0x20x, 0x300–0x302) narrow it |
| How sums are made: bits 6–4 = 7 copy the result, they don't add (11–12) | Runner: Filter+Drive's two channel copies need sums; try the readings the data allows, keep the one that filters |
| Whether a store writes this step's result or the previous step's (the XP stores the previous one) | Runner, then a probe if two readings both work |
| K (bits 3–0 = 4), bits 3–0 = 1, 2, 9, 10, kinds 5–7, format 01 | Count which ones Filter+Drive uses; model only those, and probe the rest only if they matter |
| The bank swap and the ring as a program sees them in one sample | Model as found; check that state carries from one sample to the next |

## Steps

1. **Extract.** A test that boots 1.07 in the emulator to the Play page and saves core 1's program, working RAM and
   data memory to `out/` (local). Counts of the fields Filter+Drive uses, printed, so that the unknowns above are
   sized before the model is written.
   *Done 2026-12-15* (`tests/wsp_run.rs`, `scripts/wsp-fields.py`). The emulator's core 1 program and working RAM
   at the Play page are the same, word for word, as the chip read back at the end of probe session 22. Core 1
   runs 260 steps before the pass end: 244 of format 00 and 16 of format 10 (codes 9, 6 and 8, the clamps of
   session 22); no format 01, and no format 11 but the end. Nearly every operand is in the ring; 11 loads read the
   constants at 0x3C0–0x3DF. **155 of the 260 steps use a field the probe hasn't measured**: bits 1–0 of the first
   halfword (49 steps), kinds 5, 6 and 7 (19, 15, 25), format 00's bits 8, 12, 9, 7 and 13 (26, 21, 20, 12, 2),
   the K input (12) and code 6 (5). Only 105 use measured fields alone. Kinds 5–7 may be the delay memory (the
   XP's `st` field has an external read), as working RAM holds what look like external-RAM pointers; then Filter+Drive
   would use it after all.
2. **The core model** (`crates/four0four-next-machine/src/wsp_core.rs`): one core's step loop over the program,
   with the registers (X, the result, the second and third, K, the condition flags), the ring and banks, and
   saturating arithmetic. Unknown fields are counted, not guessed silently. Unit tests replay the probe's findings
   (sessions 6–22) as small programs with known answers, so the model agrees with the chip on everything measured.

   *Model done 2026-12-15, before session 23's results.* `wsp_core.rs`: formats 00, 10 and 11, the ring, the
   constants, the second register's write and carry, the lagged conditions, the pass end; twelve unit tests
   replay sessions 6–22. Every unmeasured field does nothing and is counted (`Core::unmodelled`), and the module's
   header lists the readings it assumes. Filter+Drive runs a second of samples on it (`tests/wsp_run.rs`), and
   the guesses it meets are exactly step 1's census, all of them session 23's questions.

   *Session 23 folded in, 2026-12-15* (`wsp.md`, On the chip: probe session 23). "K" is a data word, R; bits 1–0
   multiply by its top half V; format 00's bits 7, 8, 9 and 12 negate, add X, add R and send the write to the third
   register; kinds 5–7 change nothing a program or the host sees. Fourteen unit tests, the last three replaying
   session 23 to the bit. Filter+Drive now leans, per sample, on three things only: which word R is (81 reads; the
   model takes the ring word at the step's address), kinds 5–7 (59 steps: the delay memory?) and code 6 (5).
3. **The runner** (a dev command of `four0four-next-emu`): load the extracted state, put a test signal where the
   input arrives, run N samples, write the output as a WAV, and report the unknown fields met.

   *Done 2026-12-15:* `four0four-next-emu wsp-run <update-file>` boots to the Play page, presses FX 1, sets the
   knobs, then runs core 1 on the model with an impulse, a sine, a sweep or a WAV written to the input words; it
   prints the guesses met and each recorded word's peak, writes the recorded words as a WAV (`--out`), and with
   `--changed` lists every data word that ever differs from a run with silence.

   *First run:* the program loads its input from 0x205 (left half) and 0x207 (right half), and an impulse written
   there reaches no other word: right after each load the signal passes through kind 5–7 steps, which the model
   leaves out. 45 of Filter+Drive's 59 kind 5–7 steps point at 0x0C0–0x0FF, the XP's ramped working RAM's range,
   so kinds 5–7 probably move values through the working RAM (0x3000–0x30BF). Session 24 was revised to ask.

   *Session 24* (`wsp.md`): kinds 5–7 don't touch the working RAM; they set two latches, R and B, which the R input,
   V and bit 9 read. With them in the model the input still stops, at a step with first-halfword bit 10: a field
   step 1's count missed (it counted bits 13, 12, 11, 9, 8 and 7; `wsp-fields.py` now counts 10 too) and the model
   ignored without counting. Session 25 asks about bit 10 and the latches' source.

   *Session 25* (`wsp.md`): kinds 5, 6, 7 set latches B, R and C from the word at the address; V is C's top half;
   first-halfword bits 10–8 pick what the register write adds. With these, **the signal gets through**: an impulse
   into 0x205/0x207 comes out at 0x214 and 0x216 (left = right), and the response follows the knobs. From
   `wsp-run --signal impulse` minus a run with silence (`--raw`), 16384 samples:

   | Knobs (CTRL 1, 2, 3) | Peak | Level at the peak | At 30 Hz |
   |---|---|---|---|
   | 0, 512, 512 | 347 Hz | −46 dB | −64 dB |
   | 256, 512, 512 | 587 Hz | −47 dB | −69 dB |
   | 768, 512, 512 | 958 Hz | −56 dB | −78 dB |
   | 512, 0, 512 | 425 Hz | −54 dB | −69 dB |
   | 512, 1023, 512 | 778 Hz | −24 dB | −73 dB |
   | 512, 512, 1023 | 595 Hz | +14 dB | +7 dB |

   The cutoff moves the peak, resonance raises it, drive raises everything: a resonant filter. But not yet
   Filter+Drive's: 45–55 dB too quiet at middle settings, low frequencies cut where a low-pass passes them, and the
   output away from 0 with silence in (0.002 of full scale; 0.37 at full drive). The guesses it still leans on per
   sample: bits 10–8 = 3 (12 steps), 6 (4), 7 (2), and kind 7's change to R (25 kind 7 steps), all in this path.

   *Session 26* asks about these four. In 1.07's Filter+Drive, values 3 and 6 mostly come with a load, a kind 5 or a
   store in the same step, and 7 with bits 1–0 = 2, so the session tries them alone and in those pairings. For kind
   7, the program keeps a ramp in the ring, so any ring word R takes names its address. A replay of the session on
   the model (a throwaway test) checked that the ramp builds and each part's words line up.

   *Session 26* (`wsp.md`): bits 10–8 = 3 add R, 6 and 7 the second and third registers; kind 7 doesn't change
   R; with the X input, bits 1–0 = 1 take C's low half as an unsigned fraction; bits 1–0 = 2 with bit 15 and
   coefficient 0 wrote 0. In the model, four guesses are gone. The response barely moves:

   | Knobs (CTRL 1, 2, 3) | Peak | Level at the peak | At 30 Hz |
   |---|---|---|---|
   | 0, 512, 512 | 347 Hz | −46 dB | −64 dB |
   | 512, 512, 512 | 568 Hz | −47 dB | −69 dB |
   | 768, 512, 512 | 958 Hz | −56 dB | −78 dB |
   | 512, 1023, 512 | 778 Hz | −24 dB | −73 dB |
   | 512, 512, 1023 | 557 Hz | −46 dB | −60 dB |

   Full drive no longer adds 60 dB, and its offset in silence is gone; the rest stands. Two guesses are left per
   sample: which half of C bits 1–0 = 1 take with the R and second-register inputs (20 steps), and bits 1–0 = 2 with
   bit 15 (11 steps). Taking the low half there too makes the filter saturate (+80 dB, peak near 100 Hz whatever
   the cutoff), so that isn't it.

   *Session 27* asks about both, with C set to words whose two halves differ in value and sign: every bits 1–0
   mode with each input Filter+Drive uses, and bits 1–0 = 2 with bit 15 and two coefficients.

   *Session 27* (`wsp.md`): bits 1–0 = 1 take C's top half (its low half with bit 15); 2 and 3 take B or the third
   register in place of the input. With these in the model, **no guess is left on Filter+Drive's path** (bits 10–8
   in formats 10 and 11 come up less than once in a hundred samples). The response is unchanged:

   | Knobs (CTRL 1, 2, 3) | Peak | Level at the peak | At 30 Hz |
   |---|---|---|---|
   | 0, 512, 512 | 347 Hz | −46 dB | −64 dB |
   | 512, 512, 512 | 568 Hz | −47 dB | −69 dB |
   | 768, 512, 512 | 958 Hz | −56 dB | −78 dB |
   | 1023, 512, 512 | 1518 Hz | −52 dB | −80 dB |
   | 512, 0, 512 | 425 Hz | −54 dB | −69 dB |
   | 512, 1023, 512 | 778 Hz | −24 dB | −73 dB |
   | 512, 512, 0 | 568 Hz | −47 dB | −69 dB |
   | 512, 512, 1023 | 573 Hz | −28 dB | −55 dB |

   So the gap to Filter+Drive (45–55 dB quiet, low frequencies cut, 0.002 of full scale in silence, drive 0 the same
   as 512) is outside the fields the probe measured: in the runner (where the input goes in and the output comes
   out, the CPU's writes while it runs), or in the model's untested assumptions (when a store or a multiplier input
   sees a register write, when a latch takes effect).

   *The runner, 2026-12-16:* the gap was the runner's two mistakes, not the model's.
   - **The effect fades in.** The emulator doesn't run the WSP's programs, so core 1 starts the model where the
     firmware left it when the effect was switched on, and the program then ramps its output up over a few
     thousand samples. An impulse at sample 0 was lost in that; a sine measured after 0.1 s passed at full level.
     `wsp-run` now runs `--warmup` samples of silence first (default 44100).
   - **Knobs at 512 didn't move.** The emulated ADC starts every knob at 512, and the firmware keeps an effect's
     stored settings until a knob moves (512 ± 1 isn't a move), as on the unit: "512" measured the stored
     settings, which is why drive 512 matched drive 0. `wsp-run` now switches the effect on, then turns each knob
     away and back to its position.

   With both, Filter+Drive on the model is what the Reference Manual's effect list says it is: a low-pass filter
   with overdrive, CTRL 1 the cutoff, CTRL 2 the resonance (the peak at the cutoff), CTRL 3 the drive (distortion). From `wsp-run --signal impulse --level 0.05` minus silence, 16384 samples, one knob
   at a time with the others at 0:

   | Knobs (CTRL 1, 2, 3) | At 30 Hz | Peak | −3 dB | At 5 kHz |
   |---|---|---|---|---|
   | 0, 0, 0 | −0.1 dB | 412 Hz, +2.1 dB | 673 Hz | −73 dB |
   | 256, 0, 0 | −0.1 dB | 681 Hz, +2.0 dB | 1125 Hz | −55 dB |
   | 512, 0, 0 | −0.1 dB | 1569 Hz, +1.5 dB | 2662 Hz | −23 dB |
   | 768, 0, 0 | −0.1 dB | 3090 Hz, +0.7 dB | 5739 Hz | −1.2 dB |
   | 1023, 0, 0 | −0.1 dB | flat: the filter open | | −0.1 dB |
   | 512, 256, 0 | −0.7 dB | 2124 Hz, +9.3 dB | 3217 Hz | −23 dB |
   | 512, 512, 0 | −1.9 dB | 2210 Hz, +15.0 dB | 3308 Hz | −25 dB |
   | 512, 768, 0 | −3.6 dB | 2237 Hz, +21.5 dB | 3335 Hz | −27 dB |
   | 512, 1023, 0 | −6.1 dB | 2239 Hz, +30.1 dB | 3332 Hz | −29 dB |

   The cutoff spans the audio range, the roll-off is steep (about 24 dB an octave), and resonance raises a peak at
   the cutoff while the lows sink, as in a four-pole ladder filter. Drive raises the gain before a clipper (up to
   +24 dB at 30 Hz for this small signal); a 200 Hz sine at half scale through CTRL 3 = 640–1023 comes out with its
   third harmonic 12–13 dB below the fundamental, and 110 dB below it with drive 0. Left and right are equal. In
   silence the output sits at +0.002 of full scale with drive 0, less with drive; whether the unit does too isn't
   known.

   Caveat: resonance and drive are the two parameters Effect Limit mode restricts (SHIFT + pad 8; the manual's
   mark 2). The runner measures them as the emulated unit has that setting.
4. **Find the input and output.** Impulse into the candidates; the addresses where a filtered copy comes back are
   the output. *Done:* 0x205 and 0x207 in, 0x214 and 0x216 out (step 3's runs).
5. **Behaviour checks.** Impulse and sine sweeps at several cutoff, resonance and drive settings (the coefficients
   1.07 writes for each knob position, taken from the emulator): a low-pass response that follows the cutoff, a
   peak that grows with resonance, harmonics with drive. Plots and WAVs in `out/wsp-run/`.
   *Done 2026-12-16* on the model (not compared with the unit's own output): `scripts/wsp-response.py` runs
   `wsp-run` for each setting and writes, in `out/wsp-run/response/`, `cutoff.svg` and `resonance.svg` (the
   response as CTRL 1 or CTRL 2 turns, the others at 0), `drive.svg` (a 200 Hz sine's spectrum as CTRL 3 turns, the
   filter open), a sine sweep through each setting plotted (`sweep-<knobs>.wav`) and a 110 Hz sine through each
   drive setting (`drive-<knobs>.wav`). The curves are the table in step 3: four-pole slopes, a peak that resonance
   raises to +30 dB, odd harmonics with drive. One thing not explained: a component at half the input's frequency
   (100 Hz for 200 Hz), about 58 dB down, with or without drive.
6. **Findings.** What worked, what the model had to assume, and the next probes, in `docs/hardware/wsp.md`.
   *Done 2026-12-16:* `wsp.md`, "1.07's Filter+Drive on the core model". Filter+Drive runs with no guess on its
   path, and the milestone's exit criteria hold on the model.

7. **A second effect: Isolator (FX 4).** *2026-12-16.* None of FX 2–5 reads 0x205/0x207. Isolator reads its
   input at 0x201 and 0x203 and stores its output at 0x210 and 0x212; FX 2, 3 and 5 aren't placed yet. At first
   only the high band came out: the program sums its three bands into the second register with steps whose bits
   6–4 are 1, which the model took as A = 0, so each overwrote the last. Sessions 13 and 17 measured 1 only alone,
   where it "leaves the register as it is", which can't tell 0 from the register itself; taken as the register
   itself (a guess the model counts), the bands add and Isolator does what the manual says. From impulses, the
   left channel, dB:

   | Knobs (LOW, MID, HIGH) | 30 Hz | 300 Hz | 1 kHz | 3 kHz | 16 kHz |
   |---|---|---|---|---|---|
   | 512, 512, 512 | +13.8 | +13.9 | +13.8 | +13.5 | +13.9 |
   | 0, 512, 512 | −53.3 | +1.4 | +13.7 | +13.5 | +13.9 |
   | 512, 0, 512 | +13.8 | +11.6 | −18.8 | +4.4 | +13.9 |
   | 512, 512, 0 | +13.8 | +13.9 | +13.8 | +10.0 | −60.2 |
   | 1023, 1023, 1023 | +17.9 | +18.0 | +17.9 | +17.6 | +18.0 |
   | 0, 0, 0 | silent | | | | |

   Each knob removes its band at 0 and adds about 4 dB at 1023. But the whole response sits 13.8 dB above the
   input on the left and 3.9 dB on the right, where 12 o'clock should be 0 dB and both alike. Isolator leans on two
   combinations no session has tried: bits 6–4 = 1 with an addend (5 steps a sample), and bits 1–0 = 3 with bit 15
   (3 steps; session 27 tried 3 only without it, and bit 15 changes 2). Taking 3 with bit 15 as × the coefficient,
   as 2 is, puts the right channel at 0 dB, flat, with each band removed at 0; the left channel stays at +13.8 dB,
   and its path differs only in a bits 1–0 = 1 step with bit 15 at scale ×4 with a register write, a form session
   27 didn't try either. A short probe session can settle all three.

   *Session 28* (run 2026-12-16, all 7 marks, no error) settled them. Bits 6–4 = 1 are the second register, also
   when bit 12 sends the write to the third; bits 1–0 = 3 with bit 15 take C's low half, as 1 does; and a register
   write takes the result of a low-half product >> 15, where a store takes it whole. That last makes the gain word's
   low half (0xFE01 at 12 o'clock) the low part of a 32-bit coefficient, not a second ×4. With it Isolator is flat
   at 0 dB at 12 o'clock, left and right alike (dB, from impulses):

   | Knobs (LOW, MID, HIGH) | 30 Hz | 300 Hz | 1 kHz | 3 kHz | 10 kHz | 16 kHz |
   |---|---|---|---|---|---|---|
   | 512, 512, 512 | −0.2 | 0.0 | −0.1 | −0.4 | −0.1 | 0.0 |
   | 0, 512, 512 | −67.2 | −12.6 | −0.2 | −0.4 | −0.1 | 0.0 |
   | 1023, 512, 512 | +11.9 | +10.4 | +0.4 | −0.4 | −0.1 | 0.0 |
   | 512, 0, 512 | −0.2 | −2.3 | −32.7 | −9.5 | −0.1 | 0.0 |
   | 512, 1023, 512 | −0.1 | +4.6 | +11.8 | +9.1 | +0.1 | 0.0 |
   | 512, 512, 0 | −0.2 | 0.0 | −0.1 | −4.0 | −42.6 | −74.1 |
   | 512, 512, 1023 | −0.2 | 0.0 | 0.0 | +5.8 | +11.9 | +12.0 |
   | 0, 0, 0 | silent | | | | | |

   Each knob removes its band at 0 and raises it 12 dB at 1023. One guess remains, 3 steps a sample: the >> 15
   was seen for a write to the third register, and Isolator also makes one to the second. Filter+Drive has no
   low-half product, so nothing of it changed.

8. **Voice Trans, Delay and DJFX Looper (FX 2, 3, 5).** *2026-12-16.* All three read their input at 0x201 and
   0x203 and store their output at 0x210 and 0x212, as Isolator does (Filter+Drive alone uses 0x205/0x207 and
   0x214/0x216; all five also store at 0x224 and 0x226). On the model, an impulse comes out of Voice Trans as the
   input plus half the previous sample, with no voice effect, and out of Delay and DJFX Looper not at all. All
   three run format 01 steps (17, 14 and 2 a sample), which the probe has measured only as loads: each pairs two
   memory operands, one in the second halfword and one in the third, of every kind (loads, stores, latches). In
   Delay they load and store words in 0x308–0x30F, which the model leaves at 0. The driver keeps delay-line pointers
   into the 8 MB delay memory in the working RAM, so these words are most likely the delay memory's ports, which the
   emulator doesn't have. Next: a probe session on format 01's second operand for each kind, and on whether a word
   stored at those addresses comes back later, as a delay line would return it.

   Turning Delay on makes the CPU write nine words at 0x3014–0x301C of core 1's working RAM (a control word, four
   buffer starts in the delay memory, 0x16000 words apart for the first two, and four positions); DJFX Looper writes
   three there, Filter+Drive none. *Session 29* sets that table and stores a counter through 0x308–0x30B.

   *Session 29* (run 2026-12-16, all 21 marks, no error): format 01's third halfword is a second operand of every
   kind; and the delay memory moves words by itself each sample, each port at its table word plus a pointer that
   goes down by one a sample (0x30C read what 0x308 held 0x15886 samples before). With both in the model, Delay
   echoes at 2.000 s and 4.000 s (feedback 0.5), whatever TIME says: TIME is synced to the tempo and changes no
   table word, so the delay time comes from something not yet found. Voice Trans still passes its input dry and
   DJFX Looper stays silent. The model reads its own word for a latch beside a load, which Delay needs but one
   session 29 test contradicted (`wsp.md`, probe session 29). Next: a session on how the delay time is set
   (stores at 0x30A and 0x30B, the control word, the tempo), and that contradiction.

   Delay's TIME flips the direction of a crossfade (steps 57 and 63 drive it, ±0x95 a sample, about 10 ms end to
   end) between the taps at 0x30C and 0x30D, whose gains it stores for the two tap reads: so 1.07 must move one tap's
   table word while the other plays. In the emulator it never does (no word of either core changes but those two
   coefficients), most likely because it waits for the fade, which only a running WSP makes. *Session 30* watches
   the real unit with DELAY on while TIME turns.

   *Session 30* (run 2026-12-16, all 17 marks, no error) ran without DELAY on, so the watch read nothing; it needs
   another run. The rest landed: format 01's two operands share one word when both reach 0x200 up and work apart
   when one is in the ring, which is how Delay pairs its tap loads with ring coefficients; and port 0x309 returns at
   0x30E/0x30F 0x15886 + 4 samples later, as 0x308 does at 0x30C/0x30D. On the model, Delay still echoes at 2.000 s
   and 4.000 s, with one guess left on its path (two ring operands each take their own word, 6 a sample).
   *Session 31* (run 2026-12-16, all 9 marks, no error), the watch with DELAY on: nothing moved while the probe ran
   (1.07 ignores knobs then), but TIME, turned before, had put all four read taps 4132 samples behind their writes
   (93.8 ms with the latency), against the emulator's 2 s that sessions 29 and 30 wrote. The emulator shows how 1.07 changes them: one tap of
   each pair and the crossfade's direction per TIME change. The distance is TIME's note at the current tempo, in whole
   samples, capped at 2 s, minus 2; the chip's unit was at 80, pad A1's tempo on its card. `wsp-run` boots on a fresh card, which has no tempo,
   so 1.07 gives it the 2 s cap; `--delay-distance <n>` sets the taps by hand (a 32nd note at 80 is 4132, and Delay
   then echoes every 0.094 s on the model).

9. **Effects in the emulator.** *2026-12-17.* The stand-in mixer stays; with effects on (the default in `play`,
   `debug` and `run`; `--no-effects` bypasses them), core 1's effect program runs on the core model over channels
   0/1, where 1.07 moves the voices when an effect is on, and its output replaces them in the mix
   (`wsp_effects.rs`, [wsp.md](../hardware/wsp.md), "The model"). On a thread, one block late, so runs stay
   deterministic; a copy of the machine gets its own thread from the same state. The model got 3 to 4 times faster
   by skipping runs of empty steps (its output unchanged, bit for bit, on all five effects). A 6 kHz tone on a pad:
   Filter+Drive at cutoff 200 takes it out, at 1023 lets it through; Delay at TIME 0 repeats it for about a second
   (`tests/wsp_effects.rs`). A 5 Hz high-pass on the return removes Filter+Drive's offset with silence in, which
   comes from the model or the chip, not known which. Not modelled: core 0, so whatever it does to the return.

10. **DJFX Looper.** *2026-12-17.* The Looper was silent on the model because its table has write words only.
    Its program asks for its reads another way: an address in the second register, then a kind-0 step at 0x200 plus
    the port, then three reads (two neighbouring words and the fraction between them). With that read as a guess,
    counted in `wsp-run`'s list ([wsp.md](../hardware/wsp.md), "1.07's DJFX Looper on the core model"), the loop
    holds a tone after the pad stops in the emulator, SPEED 0.0 freezes the read point and −1.0 plays backward.
    Delay, Filter+Drive and Isolator are bit for bit unchanged. Open: a probe of the rule on the chip, and whether
    SPEED 0.0 is silent on the unit too.

    *Session 32* ([checklist](wsp-probe-session-32.md)) checks it on the chip, with DJFX LOOPER on so the table is
    1.07's own: a count stored at 0x308, an address and the kind-0 step, the three ports read back, against the
    model's answers. It also checks Delay's last guess (both format 01 operands in the ring), and has you listen to
    the Looper's SPEED and hold. Run 2026-12-17, all 15 marks, no error: the request works as the model had it, one
    sample later (read latency 4, now in the model), and as 1.07 places it; with two other kind-0 steps just before
    it, nothing was read, which 1.07's programs never do. Both ring operands take their own word, so Delay's signal
    path has no guess left. On the unit, SPEED 0.0 is silent, the hold keeps the sound, −1.0 plays backward, as on
    the model.

11. **Voice Trans.** *2026-12-17.* Voice Trans (FX 2) changes a voice's formant (the manual: FORMANT, EFFECT
    LEVEL, DIRECT LEVEL), so its output keeping the input's pitch is right; but on the model its formant doesn't
    move either: the wet signal's spectrum is the input's at every FORMANT. Its program writes the input to the delay
    memory at 0x308 and reads it back through two read requests (0x20A and 0x20D), at 0x20000000 plus a phase × 0x80;
    FORMANT sets how fast the phase moves (0.5, 0 or −1 a sample, steps 329 and 337), and the phase is compared with
    a length. On the model a counter that feeds that length (step 267) climbs 0x03000000 a sample and saturates
    after 43 samples, the length saturates too, and the phase stays at 0. Step 267 is a format 01 step that also
    writes a register, a form the probe hasn't measured; Voice Trans has six such forms, and two format 11 steps with
    an addend, the model's only guesses there. *Session 33* ([checklist](wsp-probe-session-33.md)) measures them.
    Run 2026-12-17, all 17 marks, no error: every register as the model had it, so those forms aren't guesses any
    more, and they don't explain Voice Trans. Its counter's steps don't depend on the input, nothing else in the
    program stores that word, and 1.07 writes nothing to core 1 while it runs; on the model it can't reset. Open:
    what resets it on the chip ([wsp.md](../hardware/wsp.md), "Voice Trans on the core model").
    *Session 34* ([checklist](wsp-probe-session-34.md)) lets 1.07's Voice Trans run on the chip with our own steps
    after it copying the counter, the length and the phases out each sample. Run 2026-12-17, all 6 marks, no error:
    the counter saturates on the chip too, but the length, written by a step with first-halfword bit 13, wraps
    where the model saturated it. With bit 13 wrapping in the model (counted as a guess), the length and the phases
    move as on the chip, and FORMANT changes Voice Trans's sound; the other four effects are bit for bit as before.
    Open: whether it sounds as the unit does, bit 13 measured directly, and one word that differs (step 262's
    store, after a format 11 jump).
12. **The guesses left.** *2026-12-17.* With all five effects running, the model still leans on these guesses: read
    requests at the ports and addresses session 32 didn't reach (Voice Trans, Delay, the Looper), Delay's write ports
    0x30A and 0x30B, bit 13's wrap (Voice Trans), format 10 0x9100 (Filter+Drive), a low-half product's result into
    the second register (Delay, Isolator), and Voice Trans's step 262. Probe session 35
    ([checklist](wsp-probe-session-35.md)) measures each of the forms 1.07 uses with our own words. Run 2026-12-17,
    all 27 marks, no error: 26 as the model had them, so those guesses are gone. The other: conditions test the last
    register write, to either register; with that in the model, all five effects are bit for bit as before, and
    none meets a counted guess on a 1 s sweep. Open: Voice Trans's step 262 (both readings ruled out), session 32's
    blocked requests, and whether the effects sound as the unit does.
13. **Voice Trans's step 262.** *2026-12-18.* What step 262 stores at ring 0x04B comes back the next sample as
    0x04C, which steps 243, 247 and 253 read: the word feeds itself. On the model it stays 0 once 0, goes to
    0x00300000 from any positive value and keeps a negative one; the emulator starts core 1's data memory at 0, so
    it stays at 0, where the chip had 0x00300000 (session 34). The two states sound different: on a 220 Hz sine,
    Voice Trans's output is about 1.5 times louder in the emulator's state. So no rule of the model needs to
    differ; what the data memory holds when the effect starts does. Probe session 36
    ([checklist](wsp-probe-session-36.md)) forces the word on the chip, to 0, a negative value and a positive one,
    and watches it after each; then the emulator's starting memory gets fixed from what it shows.
    Run 2026-12-18, all 10 marks, no error: 0 stayed 0 and a positive value went back to 0x00300000, as on the
    model, so its rules for the loop are the chip's (the negative value, written in one bank of 0x2F0 only, wasn't
    really tried). The emulator needed no fix: its effects model runs from power-on, through Filter+Drive and
    1.07's rewrite of the program, and lands at 0x00300000 within 50 ms of the press
    (`tests/wsp_effects.rs`). Only `wsp-run` started from the emulator's memories, with the ring at 0; it now
    takes the core from that running model. Also seen: the chip copies a saturated 0x7FFFFFFF exactly at
    × 0.5 × 2, where the model takes one off (it shifts before the scale); open.
14. **How a product drops its low bits.** *2026-12-18.* The model shifts X × the coefficient right by 15,
    rounding down, then applies the scale; the chip's copy of 0x7FFFFFFF at × 0.5 × 2 says otherwise. Probe
    session 37 ([checklist](wsp-probe-session-37.md)) takes ten products that fall between two integers, small
    odd X with 0.5 and 2⁻¹⁵ at scales 1, 2 and 16, both signs, and stores each result: the scale before or after the
    shift, rounding down, to nearest or toward 0.
    Run 2026-12-18, all 12 marks, no error: every product as "the scale, then round down" has it (3 × 0.5 × 2 gave
    3, × 16 gave 24, −1 × 2⁻¹⁵ gave −1). The model now scales first. Filter+Drive moves by up to about one
    millionth of full scale on a sweep, the other four by at most 16 in the 32-bit word. Isolator's products with
    C's low half at a scale above ×1 are scaled first too, counted as a guess (six a sample): the one guess any of
    the five effects meets.
15. **Products with C's low half at a scale.** *2026-12-18.* Isolator's six steps with C's low half at ×4 are the
    one guess left in the five effects. Probe session 38 ([checklist](wsp-probe-session-38.md)) takes such products
    at ×1, ×2, ×4 and ×16, in Isolator's forms (0x0071 and 0x1073) and plain, and stores each result: scaled before
    or after the shift.
    Run 2026-12-18, all 11 marks, no error: every product scaled first, as the model had it, in Isolator's forms
    too. One surprise: 0x12345679 × a low half of 0x0001 × 4 gave 0, so C's lowest 8 bits take no part; the model
    now leaves them out. All five effects are bit for bit as before, and **none meets a counted guess** on a
    sweep at several knob settings. Open: how the effects sound against the unit, and core 0.
16. **Filter+Drive's offset.** *2026-12-18.* With silence in and no effect on, Filter+Drive's output words hold
    0x0044A360 and 0x0044A358 on the model (about 0.2% of full scale; nearly 0 with CTRL 3 fully right; the 0.37
    in step 3 was an early version of the model). The emulator takes it out with a 5 Hz high-pass. Probe session
    39 ([checklist](wsp-probe-session-39.md)) reads those words, the input words and the program on the chip,
    writing nothing.
    Run 2026-12-18, all 4 marks, no error: the program was the emulator's at its stored settings, and the words
    read 0x0044A358 and 0x0044A370, the model's right output exactly and 16 above its left. So the offset is the
    chip's own; the high-pass stays, standing in for the outputs' coupling. (The values came in runs across all the
    words, as the banks swap, so the read can't place them at 0x214 and 0x216.)
17. **Core 0's 16-bit area.** *2026-12-18.* Core 0's program (the mixer, 719 steps) runs on the core model, but
    meets four unmeasured fields every sample, in 41 steps: the 16-bit area 0x380–0x3BF (18 steps), format 10/11
    with bits 10–8 above 1 or bit 12 (11), format 01 with a register write (10), and stores to 0x3C0–0x3FF (2). All
    18 of the first are loads into C, at 0x381–0x390. 1.07 writes there through core 0's +0x04 (the index less
    0x380) and +0x12C (0x4000 or 0), 18 times at power-on, which the emulator doesn't pass on, so core 0's gains
    read 0 on the model. Probe session 40 ([checklist](wsp-probe-session-40.md)) sets the area on core 1, through
    the 32-bit register and through 1.07's pair, and loads it into X and into C.
    Run 2026-12-18, all 7 marks, no error: a load gets the halfword in the top half (C a Q15 coefficient there,
    its low half 0), a C load from the area in format 01 takes its own word, and +0x04 and +0x12C are the area's
    index and value. The core model and the emulator do the same now, and the emulator's core 0 area matches the
    chip's after power-on. Core 0 meets three guesses left, in 23 steps. Open: one write through the pair (0x386)
    that rose toward its value instead of landing.
18. **Core 0's format 10 forms.** *2026-12-18.* Core 0's biggest guess left: three format 10 forms in 10 steps,
    with bits 10–8 above 1 or bit 12 — 0x8200 (the second register = B) and 0x9060 (the third = the coefficient <<
    16) under condition 8, and 0x8400 (the second = itself) under condition 1. Probe session 41
    ([checklist](wsp-probe-session-41.md)) runs each on core 1 with its condition holding and not, and 0x8400 with
    the address bits format 11 jumps by.
    Run 2026-12-18, all 8 marks, no error: every word as the model had it, so the three forms are measured, and
    format 10's address bits 9–4 don't jump. The guess also counted three format 01 steps that the format 01 guess
    counts already; it now counts formats 10 and 11 only. Core 0 meets two guesses left, in 12 steps: format 01
    with a register write (10) and stores to 0x3C0–0x3FF (2).
19. **Core 0's format 01 forms.** *2026-12-18.* Five format 01 forms with a register write in 10 of core 0's steps:
    0x4073, 0x4079, 0x407B and 0x417B (B, the second or the third register × V, no bit 15, the second register =
    the result, or the result + X) and 0x4600 (the second = itself), each beside a load into C or X from the 16-bit
    area. Probe session 42 ([checklist](wsp-probe-session-42.md)) runs each on core 1 as core 0 does, and reads
    what the step took and left.
    Run 2026-12-18, all 8 marks, no error: every word as the model had it (the product with C, and the write with
    the result, as they stood before the step). Core 0 now meets one guess on the model, in 2 steps: its stores of
    the second and the third register to 0x3E0 and 0x3E1, an area that reads 0, likely its output.
20. **How sound gets in and out of core 0.** *2026-12-18.* Session 1 found the cores don't share their data
    memory, yet core 0 stores 0x200–0x206 and loads 0x211–0x217, while core 1 loads 0x205/0x207 (or 0x201/0x203) and stores 0x214/0x216
    (or 0x210/0x212): each store an even word, each load the odd word above. And core 0 stores two registers at
    0x3E0 and 0x3E1. Probe session 43 ([checklist](wsp-probe-session-43.md)) has core 1 store markers that name
    their address at those words and at 0x3E0–0x3E7, and reads both cores' words and the blocks the WSP sends the
    CPU. Run 2026-12-18, all 6 marks, no error. 0x200–0x23F is a ring of 64 words that both cores share and that
    moves with the base, so a store at an even word is the other core's load at the odd word above, a sample later.
    The model moves it, and the effects thread takes the output where core 0 loads it. Markers at 0x3E0–0x3E7 showed
    nowhere the CPU reads, nor in the captured blocks: the converters, most likely, so core 0's stores there would
    be its output.
21. **Where the CPU's sound enters core 0.** *2026-12-18.* Core 0 loads 0x3F0–0x3F7, eight words that read 0 to the
    CPU and, in session 21, to a program too, with nothing playing: the eight channels of each block 1.07 sends,
    most likely. Probe session 44 ([checklist](wsp-probe-session-44.md)) adds `SEND` to the probe, which writes a
    known value on each channel (channel c at (c + 1) × 0x0800, then that plus the frame's number) over the blocks,
    while our program on core 1 copies 0x3E0–0x3FF to words the CPU reads. Core 0's ring words show which buses it
    passes to the effect. Run 2026-12-18, all 5 marks, no error. The pattern reached core 0: its ring words held
    about +0.5 of full scale, and the way back to the CPU passed it through a high-pass near 1 Hz. Core 1 read 0 at
    0x3E0–0x3FF throughout, so the inputs, if core 0 reads them at 0x3F0–0x3F7 (four pairs, left into X, right into
    B), are its own. The model's core 0, fed the pattern there, doesn't give the chip's ring values yet; a changing
    pattern, a channel at a time, is next.
22. **All 29 effects on the model.** *Done 2026-12-18.* Each of the five buttons and MFX 1–24 chosen in the emulator
    as the manual says, a tone played through it at three knob settings, and the model's guesses counted (`wsp.md`,
    "1.07's 29 effects on the core model"). 18 meet no guess: FX 1–5 and 13 MFX, COMP among them, though it is
    silent in the emulator (it takes a second feed from core 0 at 0x20D/0x20F). 11 MFX still meet guesses of six
    kinds; ten format 01 forms not measured, in 8 of them, are the most common.
23. **The MFX's format 01 forms.** *2026-12-18.* Probe session 45 ([checklist](wsp-probe-session-45.md)) measures the
    ten forms (0x4071, 0x4100, 0x4170, 0x4290, 0x4470, 0x4471, 0x44B0, 0x5070, 0x5570, 0x6170), bit 15 clear and scale
    ×1, with the operand kinds 1.07 gives them, against the model's format 00 reading. Run 2026-12-18, all 13 marks,
    no error: every word as the model had it. The forms join the measured list; 23 of the 29 effects now meet no
    guess, and MFX 2, 11, 16, 19, 20 and 21 still meet five kinds.
24. **Three guesses of MFX 2, 16 and 19.** *2026-12-18.* Probe session 46 ([checklist](wsp-probe-session-46.md)):
    bits 1–0 = 1 with bit 15 and the result, R and second-register inputs; bits 1–0 = 2 with the second register's
    input and no bit 15, with the third register, B, C and the coefficient changed; format 10 conditions two steps
    after a write to the third register. Run 2026-12-18, all 16 marks, no error: the low half and the conditions as
    the model had them, and the second product the third register × 0.125, which the model now takes. 25 of the 29
    effects meet no guess; MFX 11, 16 (a negative third register), 20 and 21 still do.
25. **The last four MFX.** *2026-12-18.* Probe session 47 ([checklist](wsp-probe-session-47.md)), DJFX LOOPER on:
    read requests at 0x20C, 0x20F, 0x212, 0x215, 0x216, 0x218, 0x219, 0x21B, 0x21C and 0x21F (MFX 20 and 21), format
    11 0xC200 with its condition met and not (MFX 11), and the third register × 0.125 with negative third registers
    (MFX 16). Run 2026-12-18, all 17 marks, no error: the ports read as 0x20A, and a request lasts one sample, which
    the model now does; 0xC200 and the signed product as the model had them. **All 29 effects now run on the model
    with no counted guess** from their choice on; what's left are the start-up guesses before any choice, and core
    0, which isn't run.
26. **The effects, chip against model.** Probe session 48 ([checklist](wsp-probe-session-48.md)): the probe presses
    the panel's keys (its new KEY command, through 1.07's key-scan report), so the unit itself chooses 15 effects
    (none, MFX 7, 13, 14, 1, 11, 21, 12, FX 1 to 5, MFX 2 and 23) and resamples a test sound through each, the knobs
    fully right; the emulator runs the same session on the core model (`session_48_resamples_every_effect`), and
    `scripts/compare-resamples.py` compares the pads, level by part of the sound and residual. *2026-12-19.* Run
    on the unit: all 16 marks, no error, every pad resampled. **MFX 13 EQUALIZER, FX 4 ISOLATOR and MFX 23
    SUBSONIC match the chip to the last bits** (residual −34 to −40 dB). Tape Echo, Bit Crash and Octave keep every
    part's level but not the waveform. Reverb, Distortion and Voice Trans are off by a few dB. Delay gives no echo.
    Filter+Drive and the sound before any effect are a steep low-pass on the model where the chip passes the
    sound dry. PITCH, COMP and DJFX LOOPER are silent on the model. *Then:* the model gets the second place's delay
    table and ports (0x3050, 0x28 higher) and the read ports from the table's control word. All 15 sound; EQ,
    ISOLATOR, SUBSONIC, BIT CRASH, OCTAVE, DELAY, DJFX LOOPER and TAPE ECHO match within 0.5 dB in every part;
    REVERB had no tail (fixed below). Left: REVERB's tail, COMP 5 dB loud, PITCH, VOICE TRANS and DISTORTION a few dB
    off, FILTER+DRIVE and the start-up sound low-passed, and the delay memory not cleared between effects.
27. **The two places and the delay memory.** Probe session 49 ([checklist](wsp-probe-session-49.md)) measures what
    the model took from 1.07's tables after session 48: the second place's table at 0x3050 and its ports and read
    requests 0x28 higher, the control word's read start (0x1F880A, 0x1FB032), Reverb's form (0x1F8808 with eight
    words), and what a cleared table does to the delay memory and its pointer; and reads the delay ports after
    TAPE ECHO is chosen following the DJFX LOOPER, where the model plays the Looper's recording back. *2026-12-19.*
    All 12 marks. The second place is measured; reads and writes go by each table word's bit 21. Still open:
    whether a cleared table clears the delay memory or stops its pointer, and why the model's Tape Echo played an
    earlier sound in session 48 where the chip was silent. *Reverb (2026-12-19):* its table has 34 words, reads and
    writes numbered from their own first ports, and a read arrives 3 samples after it is made; REVERB now matches
    the chip within 0.1 dB, its tail too (the 440 Hz tone 3 dB low). *The plain sound (2026-12-19):* core 0's
    levels at 0x388/0x389 take the first bus from the effect's return or as it is, and the emulator's session now
    turns the knobs on the Play page; the plain resample matches the chip within 0.1 dB, FILTER+DRIVE within
    0.7 dB up to 8.5 kHz.
28. **The other effects, the knobs turned.** Probe session 50 ([checklist](wsp-probe-session-50.md)) resamples the
    15 MFX never compared with the chip, and COMP, PITCH, VOICE TRANS, DISTORTION and FILTER+DRIVE again, with the
    probe turning the knobs after each effect is chosen (its new KNOB command calls 1.07's knob-scan report), so
    both sides take the knobs' settings. In session 48 the working RAM was already the same on both sides for these
    five, so their few dB may lie elsewhere. *Run 2026-12-19:* the working RAM is the same on both sides for all 21;
    the knobs move the chip and the model the same way (DISTORTION 12 and 10 dB louder), and DISTORTION is now
    within 2 dB. C.CANCELER, RING MOD, FUZZ and OVERDRIVE match closely; COMP stays 5 dB loud, and the modulation
    effects, WAH, VINYL SIM and the pitch shifters' high bands are off (`wsp.md`, probe session 50).
29. **A register's magnitude.** From session 50's recordings, core 1 read out of the emulator and run offline:
    bits 10–8 = 6 and 7 add the second or third register's magnitude (session 26 saw positive registers only).
    Tremolo's pulses then last as on the chip, to the sample; CHORUS, TREMOLO/PAN, WAH, SLICER+FLG, CHROMATIC PS,
    PITCH and VOICE TRANS come within about 1 dB, COMP from 5.3 to 2.1 dB loud (`wsp.md`, A register's magnitude).
    Open: COMP's 2 dB, RADIO TUNING, the drive effects, FLANGER, PHASER, VINYL SIM, NOISE GEN.
30. **The magnitude and COMP on the chip.** Probe session 51 ([checklist](wsp-probe-session-51.md)) resamples a
    440 Hz staircase (−60 to 0 dBFS) through COMP, for its curve, attack and release against the model's. It then
    measures single steps of our own: bits 10–8 = 4 to 7 with the second and third registers negative, and the
    forms COMP's level detector and gain use, with their inputs' signs changed (the ring store loaded into C and
    used the next step, and format 11's jump on a sign, too). *Run 2026-12-20:* all 43 single steps match the
    model, so the magnitude is no longer a guess. COMP matches below its knee; above it the model is 2.0–2.3 dB
    loud at every level, and the detector's level parameter × 1.32 makes it match within 0.1 dB (`wsp.md`, probe
    session 51). The parameter 1.07 writes, not the arithmetic, is what differs.
31. **The programs 1.07 leaves.** Probe session 52 ([checklist](wsp-probe-session-52.md)) chooses each effect still
    off on the model (COMP, RADIO TUNING, the drive effects, FLANGER, PHASER, VINYL SIM, NOISE GEN) and C.CANCELER
    as a control, turns the knobs, and reads core 1's program, data memory and working RAM, to find the parameters
    1.07 writes differently on the chip and in the emulator. *Run 2026-12-20:* the programs and working RAM are the
    same on both sides for all 11, so the parameters aren't it. What is left is the routing core 0 does on the
    chip: core 1 gets the bus × 4/3 and its output comes back × 3/4. With that gain, OVERDRIVE, FUZZ, DISTORTION,
    RADIO TUNING, COMP and FILTER+DRIVE match the chip within 0.2 dB in every band, in sessions 48, 50 and 51
    alike (`wsp.md`, probe session 52). Open: FLANGER, PHASER, VINYL SIM and NOISE GEN's dry path.
32. **Core 0's send path.** Core 0's program as 1.07 leaves it, run on the model from its bus inputs to core 1's
    input words and back, shows where step 31's gain is made. *Done 2026-12-21:* each bus is scaled by 43/32 as it
    is read (0x0AC0 at scale ×16), the send and return levels are ×1, and the dry sound keeps the 43/32. So core 1
    gets the bus × 43/32 and its output comes back × 32/43 against the dry sound; the emulator now uses 43/32.
    Core 0's levels are the same for every effect, so VINYL SIM's and NOISE GEN's dry path is in their own programs
    (`wsp.md`, core 0's send and return).
33. **Where PHASER, FLANGER and VINYL SIM part.** Their LFO turns on the model but never reaches the audio
    (PHASER's coefficient saturates, FLANGER's read address stays put), and VINYL SIM is a steady +1.5 dB. NOISE GEN
    matches once its recordings are aligned (its noise hid the sound's start from the comparison), and BPM LOOPER is
    silent on the chip too. Probe session 53 ([checklist](wsp-probe-session-53.md)) puts an observer of our own
    after 1.07's program on the chip, which copies the words the program stores each sample; the same observer on
    the model shows the first word that parts. Run 2026-12-21: the observer made the pass longer than a sample
    holds, so most of what it showed was its own doing (`wsp.md`, sessions 53 and 54).
34. **The square, and the negated result.** Probe session 54 ([checklist](wsp-probe-session-54.md)) ran test
    programs of our own, which agree with the model to the bit, and emptied 1.07's steps one at a time under a
    shorter observer. Two rules were missing from the model. The second register's input without bit 15 squares
    it: × its own top half. And a negated result whose product shifted bits off is one less. PHASER and FLANGER
    use both in their LFO. With them the model gives the chip's words exactly. In session 50 run again, FLANGER is
    within 0.5 dB of the chip in every band and PHASER within −0.9 to +1.1 dB; no other effect moved by 0.1 dB.
    VINYL SIM is still +1.5 dB, its cause open.
35. **VINYL SIM's +1.5 dB.** Probe session 55 ([checklist](wsp-probe-session-55.md)) watches its signal path
    while it plays a tone, under observers short enough to fit in a sample. The same observers run on the model
    show the first word whose ratio to the input parts. Run 2026-12-21: format 10 makes the product bits 1–0 ask
    for, whether or not its condition holds. With it, VINYL SIM is within 0.1 dB of the chip.
36. **The mixer in the emulator.** *Done 2026-12-21:* the emulator runs core 0's program too, in place of its own
    sum, gains and routing. Its inputs and outputs are found (`wsp.md`, "Core 0, the mixer, in the emulator"), with
    one rule more, which the chip's memory read in sessions 1 and 2 shows: two forms of format 10 stop a level's
    ramp at 0. The dry resample is the chip's bit for bit. The model decodes each step once, which makes it about
    twice as fast. A pattern resampled through an effect records the effect (`tests/wsp_effects.rs`).

## Exit criteria

- The runner turns a test signal into Filter+Drive's output with no unknown field left unmodelled.
- The frequency response follows the cutoff knob, and resonance and drive change it as expected.
- Every assumption the model makes beyond the probe's findings is listed, with the probe that would check it.

## Risks

- **The sums.** If the way products add up can't be inferred from Filter+Drive, the runner stalls on it: then a probe
  session aimed at that alone (multiply-accumulate shapes as 1.07 writes them).
- **Timing.** Steps that see a register one step late, and the banks' swap, can make a filter unstable or silent when
  modelled a step off; the probe's lag findings are the guide.
- **Input and output may not be in core 1's memory at all** (they may travel through core 0, or registers): then
  the runner feeds and reads the addresses Filter+Drive itself reads first and writes last.
