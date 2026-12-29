# MIDI IN

What the emulator models for the SP-404SX/A's MIDI input (milestone step E8), and the evidence for each part.
Code: `crates/four0four-next-machine/src/scif.rs` (the serial port), `midi.rs` (MIDI files and message helpers) and
`crates/four0four-next-emu/src/midi_port.rs` (host ports). Addresses are in the 1.07 image. Their names are in
`symbols/1.07.sym`.

## The port

- **MIDI IN only.** The owner's manual lists a MIDI IN connector and no MIDI OUT or USB (p. 49). 1.07 agrees.
  It sets up SCIF0 and never turns its transmitter on or writes SCFTDR. It never touches the USB module.
- **Set-up** (`scif0_init`, 0x0C0E51F8): it resets both FIFOs, then sets 8N1 with SCBRR = 32 and CKS = 0.
  At Pφ = 33.33 MHz that gives 31,566 baud, the closest setting to 31,250 (+1.0%). The receive trigger is one
  byte (SCFCR = 0x30). It sets SCIF0's IPR13 field to level 7. Then it sets RE and RIE (SCSCR = 0x50).
- **Interrupts**: the handlers are installed through 1.07's interrupt table.
  - RXI0 (194, `scif0_rxi`) reads SCFRDR for as long as SCFDR counts bytes. It passes each byte to the MIDI
    parser, then clears RDF.
  - BRI0 and ERI0 (192, 193, `scif0_error`) read SCFDR and throw that many bytes away. Then they clear ORER and
    the error flags and tell the parser.

## The model

- **Line timing**: a byte takes a whole frame on RxD: start bit, data bits, optional parity, and stop bits, at
  the rate SCSMR, SCBRR and SCEMR set. That is 317 µs for MIDI. Bytes queued together arrive one frame apart,
  as on a cable. A byte is queued with the earliest machine time its frame may start.
- **FIFO**: 16 bytes. RDF sets when the FIFO reaches the trigger. A write of 0 clears RDF once the FIFO is below
  the trigger. DR sets when fewer bytes than the trigger have waited 1.5 frames with the line quiet. A byte that
  finds the FIFO full sets ORER (SCLSR). A byte that arrives with RE off is lost. Framing errors, parity errors
  and breaks never happen.
- **Interrupts**: RXI when RIE and (RDF or DR); ERI when RIE or REIE and ER; BRI when RIE or REIE and (BRK or
  ORER); TXI when TIE and TDFE.
- **Transmit**: a byte written to SCFTDR with TE on goes straight to `Scif::sent`. TDFE and TEND always read 1.
  1.07 never transmits.
- **Channels 1–3** stay stand-ins: 1.07 doesn't use them.

## Sources

- **MIDI files**: `midi::read_file` takes Standard MIDI Files, formats 0 and 1, with metrical or SMPTE timing,
  tempo changes, running status and SysEx. `midi::schedule` queues the events at machine times. A run with a
  file is as deterministic as any other: the trace hash covers it. On the command line, `run --midi <file>`
  starts the file 3.5 s after power-on, which `--midi-at <ms>` changes. `debug` replays the file after every
  reset.
- **Host ports**: the play window's settings and the debugger window list the host's MIDI inputs (through midir: ALSA
  sequencer ports on Linux). Messages from the port are handed to the machine between two runs (in the debugger, once
  per frame), at the machine time it has reached. So live sessions are not deterministic.

## What 1.07 does with MIDI

Checked in the emulator and against the owner's manual (p. 47–48):

| Message | Effect |
|---|---|
| Note on/off, channel 1, notes 47–106 | pads of banks A–E: note 47 is A1, 58 is A12, 59 is B1, and so on up to 106 (E12) |
| Same on channel 2 | banks F–J |
| Note 46 | switches EXT SOURCE on |
| Running status | works |
| Clock (F8) | with MIDI SYNC at Auto or Tempo, the tempo follows it |
| Start, Stop, Continue | with MIDI SYNC at Auto, they start and stop the pattern (manual; not checked) |

- **Base channel**: channel 1 is the default. FUNC + pad 9 changes it (manual).
- **The tempo**: 1.07 keeps it at 0x0CDAA510 as BPM × 100. On a card with one sample it is 102.00 at power-on.
  After eight beats of clock at 150 BPM it reads 150.00. 1.07 measures the time between clocks in whole
  milliseconds, so 90 BPM reads between 89.82 and 90.36, and a table of recent readings sits at
  0x0CDAA620–0x0CDAA718.
- **MIDI SYNC**: FUNC + pad 10 opens the setting, which shows `AUt` by default. CTRL 3 chooses the value: fully
  up gives `oFF`. REC saves it. With Off, clock leaves the tempo alone.
- **The display**: the Play page shows the tempo of the current pad's sample, not the clock's.

- **Where the bytes go**: the parser holds a pointer to the routine that takes each byte, a word at 0x0C130B0C. `scif0_rxi` calls
  it with the parser in r4 and the byte in r5. The drums put their own there when their page first opens
  (`firmware/src/firmware/drums/mpage.h`), and hand on what is not theirs. RXI0 and the audio interrupt are both of level 7: neither
  breaks into the other.
- **The setting MIDI SYNC** is the halfword 52 bytes into the block the word at 0x0C13B230 points to: 0 `AUt`, 1 `tMP`, 2 `oFF`.

## Tests

`crates/four0four-next-machine/tests/midi.rs`: notes to pads, note 46, clock from a MIDI file at 150 and 90 BPM, and
MIDI SYNC Off. `drums_midi.rs`: the drums and the bass played by MIDI. The tests are skipped without `official/`. `scif.rs` and `midi.rs` have unit tests that run
everywhere.
