# Developer guide

How the repository is laid out, how to run the emulator and the debugger, and the checks every change must
pass. For players, the [README](../README.md) and the [firmware's guides](../firmware/docs/) are the place to start.
How the firmware is built and released: [firmware/docs/DEVELOPMENT.md](../firmware/docs/DEVELOPMENT.md). Commands
here run from the repository's root.

This repository contains no Roland code, and nothing derived from Roland's update file may be committed: no
unpacked images, disassembly, memory dumps or traces with code bytes.

## Layout

| Path | What |
|---|---|
| `crates/` | Rust workspace: update-file tools (`four0four-next-image`), SH-2A CPU (`sh2a`), machine (`four0four-next-machine`), samples and patterns on a card (`four0four-next-pads`), emulator binary (`four0four-next-emu`) |
| `firmware/` | Hard fork of SP-404SX/A EXTRAfirmware (C, patcher); see `firmware/FORK.md` |
| `scripts/` | Release reproduction and CI helpers; the kit of 3.10's [hardware test](plans/hardware-test-3.10.md) and its robot's script; the same for [step entry](plans/hardware-test-steps.md) and its [pitches](plans/hardware-test-step-pitch.md), the [generator](plans/hardware-test-generator.md), the [bass](plans/hardware-test-bass.md) and the [loop trim](plans/hardware-test-loop-trim.md) |
| `docs/` | ADRs (`docs/adr/`), plans (`docs/plans/`), hardware notes |
| `CONTEXT.md` | Glossary of the project's terms |
| `official/` | Roland's update file, gitignored, never committed |
| `reference/` | vendor manuals (Renesas), gitignored, never committed |

## Roland's update file

Download "SP-404SX System Update Version 1.07" from Roland's SP-404SX support page, which requires accepting
Roland's licence agreement. Extract it into `official/` so that `official/sp404sx_sys_v107/sp404sx_up.bin`
exists (MD5 `96a4e2622738acd48cbbbfc667ebcfe5`). Tests that need it are skipped when it is missing.

## Update file tools

```sh
cargo run -p four0four-next-emu -- image info official/sp404sx_sys_v107/sp404sx_up.bin
cargo run -p four0four-next-emu -- image unpack official/sp404sx_sys_v107/sp404sx_up.bin official/image-1.07.bin
cargo run -p four0four-next-emu -- image repack official/sp404sx_sys_v107/sp404sx_up.bin <new-image> <out>/sp404sx_up.bin
```

Write their outputs inside `official/` (or outside the repository): an unpacked or repacked image is Roland's code.

## Emulator

![The debugger window, its registers, code and memory panes blanked out here](../firmware/docs/images/debugger.png)

```sh
cargo run --release -p four0four-next-emu -- run official/sp404sx_sys_v107/sp404sx_up.bin             # direct boot until the first unknown access or the limit; prints a report
cargo run --release -p four0four-next-emu -- run official/sp404sx_sys_v107/sp404sx_up.bin --latch     # log unknown accesses and carry on
cargo run --release -p four0four-next-emu -- run official/sp404sx_sys_v107/sp404sx_up.bin --until card_wait --trace official/trace.txt
cargo run --release -p four0four-next-emu -- run official/sp404sx_sys_v107/sp404sx_up.bin --card blank --until update_check   # with an empty SD card
cargo run --release -p four0four-next-emu -- run official/sp404sx_sys_v107/sp404sx_up.bin --card <folder> --card-out official/card.img
cargo run --release -p four0four-next-emu -- run official/sp404sx_sys_v107/sp404sx_up.bin --card blank --midi song.mid --limit 2000000000   # MIDI file into MIDI IN from 3.5 s
cargo run --release -p four0four-next-emu -- run official/sp404sx_sys_v107/sp404sx_up.bin --card blank --line-in in.wav --audio-out out.wav --limit 2000000000   # 44.1 kHz WAV into the line input from 3.5 s; what it plays to a WAV
cargo run --release -p four0four-next-emu -- play official/sp404sx_sys_v107/sp404sx_up.bin            # the SP-404A to play with, with sound
cargo run --release -p four0four-next-emu -- debug official/sp404sx_sys_v107/sp404sx_up.bin           # debugger window (F5 run/pause, F10 step), sound on the default output
cargo run --release -p four0four-next-emu -- gate <build>/sp404sx_up.bin                               # the flash gate, with tests/scripts (about 17 s)
cargo run --release -p four0four-next-emu -- gate <build>/sp404sx_up.bin --scripts tests/scripts --scripts firmware/tests/scripts   # a fork build from build.py, with its own sessions
cargo run --release -p four0four-next-emu -- script <build>/sp404sx_up.bin tests/scripts/sampling.toml # one scripted session
cargo run --release -p four0four-next-machine --example speed                                 # how fast the emulator runs here, and a fingerprint of what it ran (about a minute)
sh scripts/flash-gate.sh                                                                      # the gate on 1.07 and on the fork's build
```

The play window shows the SP-404A as drawn from the unit (`crates/four0four-next-emu/assets/`): the back panel,
the top panel and the front edge, with the red and blue light around the display. It formats a card with the build, then runs at once. Click or drag the
controls; a right-click keeps a button held, through a power cycle too. Turn the unit off and on with POWER,
pull the card out or put it back at the SD slot. VOLUME sets the host output level. **Settings** (the button at the
bottom, Ctrl or ⌘ and a comma, or a click on MIDI IN or LINE OUT) chooses the host's audio output, its sample rate and
buffer, the latency (the sound kept in hand, 100 ms at first: less answers sooner, more has fewer gaps), and the host MIDI
port that plays into MIDI IN, with the last message it sent. A port that is unplugged is connected again when it is back.
The choices are kept in `404next-emu/settings.toml` in your configuration folder (`~/.config` on Linux, `~/Library/Application
Support` on macOS, `%APPDATA%` on Windows); the debugger starts with them too. On Linux each sound card is listed twice:
*direct* takes only what the card itself does, and is refused while another program uses the card; *converted* takes any
rate. `--card-out official/card.img` keeps the card when the window closes (a sparse file: a 4 GB card
takes only what is on it), and `--card official/card.img` brings it back.

Samples go on pads as a computer puts them on a real card, with no import on the SP-404 (the pad format in
`crates/four0four-next-pads`, after the SP404SXWaveConverter): `--pad A1=kick.wav` (repeatable) before power-on,
or, in the play window, pull the card out at the SD slot and drop WAV or AIFF files on a pad (on the bank whose
LED is lit; several fill the pads from there on), then put the card back and switch off and on. Files up to
44.1 kHz, mono or stereo, 8 or 16 bits go on as they are; others are mixed down to stereo, resampled to 44.1 kHz
and rounded to 16 bits. The same on a real card's folder or a card image:

```sh
cargo run --release -p four0four-next-emu -- pads /run/media/$USER/SP-404SX list        # the pads that hold a sample
cargo run --release -p four0four-next-emu -- pads /run/media/$USER/SP-404SX import A1 kick.wav A2 snare.aif
cargo run --release -p four0four-next-emu -- pads official/card.img export A1 a1.wav    # a pad's sample, as a plain WAV
cargo run --release -p four0four-next-emu -- pads official/card.img clear B             # empty bank B (or every pad)
```

Scripted sessions put sounds on pads the same way (`[pads]`, and `put_on_pad` with the card out:
`tests/scripts/README.md`).

The debugger window has a live panel. A click presses a pad or button. A right-click keeps a button held,
through ⟲ Reset too: hold MARK and reset to see the version, or CANCEL to turn protection off. Drag a knob
to turn it, and double-click it to centre it. Keys: pads on Q W E R / A S D F / Z X C V, effects on 1–5,
banks on 6–0. The MIDI IN list under the panel connects a host MIDI port (a keyboard, or a sequencer's virtual port): notes on
channel 1 play banks A–E from note 47, and channel 2 plays banks F–J. Card actions such as FUNC + pad 3 need a
card the SP-404 formatted. The sound goes to the output kept in the play window's settings, or the host's default (needs the ALSA development
package on Linux to build). With audio running, the emulator needs about 80% of a 2015 desktop CPU core to
keep real time, and all of one while the drums play a full pattern: `--no-effects` leaves it a little more room.
The window keeps 0.1 s of sound in hand (the settings' latency), so a pad sounds 0.1 s after it is pressed; on a
slower host, or while the sample browser previews a file, the sound pauses now and then, and `--audio-out`
still captures it whole. Press a bank
button, then
the same bank button again, then DEL, to have the emulated firmware format the card in the slot.

`--card <folder>` builds a 4 GB SDHC card holding a copy of the folder (for example a copy of a real card, or
a folder with `sp404sx_up.bin` in it), formatted as the SP-404 formats cards: 1.07 updates only from such a
card. `--watch <addr>` stops at the first data write to an address and `--from <addr>` starts the trace,
breakpoints and watchpoints at a point in the boot.

The gate boots the build with a card without an update file (to the update check, then the Play page), then
with Roland's file on the card (the update must flash it back), then power-cycles into the flashed firmware.
Meanwhile it replays each scripted session in `tests/scripts/` (format: `tests/scripts/README.md`): the panel
behaviours every build must keep. It prints pass or FAIL for each check with the reason, and exits with status
0 only if every check passes (see `docs/plans/emulator-milestone.md`, E6 and E10).

The report gives the machine time, the interrupts accepted, the I²C transfers, the SD commands and every
access to a stand-in or an unknown device. `symbols/1.07.sym` names addresses in the 1.07 image (names only,
no code). Traces contain Roland's
code addresses and data: keep them in `official/` or outside the repository.

## Checks

```sh
cargo fmt --all --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace
sh firmware/src/tests/run_tests.sh          # firmware host tests (any C compiler)
scripts/reproduce-release.sh                # needs official/ and the SH cross toolchain (GCC 13.3.0 + binutils 2.42); with Node, also checks the web patcher
```

The CPU core's differential tests compare it with GNU objdump and the GDB SuperH simulator. They are
skipped unless the tools are found on `PATH` or in `SH2A_TOOLS`:

```sh
scripts/build-sh-sim.sh ~/.local/sh-sim     # builds sh-elf-run (gdb 15.2)
SH2A_TOOLS=~/.local/sh-sim/bin:<dir of sh4-linux-gnu-as> cargo test -p sh2a --test differential
SH2A_DIFF_CASES=3000 SH2A_DIFF_SEED=1000 ...   # more random blocks; SH2A_DIFF_BISECT=<seed> narrows one down
```
