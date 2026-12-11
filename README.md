# 404Next

Extensions to Roland's own firmware for the SP-404SX and SP-404A samplers, plus a Rust emulator of the
whole machine that every build must pass before it touches hardware. The first feature is an on-device sample
browser, released in 404Next 3.00 (see [firmware/README.md](firmware/README.md)).

<p align="center">
  <img src="firmware/docs/images/sample-browser.png" width="270" alt="The play window: the emulated SP-404A with 404Next's sample browser open, P.1 on the display and seven file pads lit">
  &nbsp;
  <img src="firmware/docs/images/debugger.png" width="520" alt="The debugger window: toolbar and live panel; the code panes are blanked out">
</p>
<p align="center"><sub>Left: the play window, in the sample browser. Right: the debugger, with its registers, code and
memory panes blanked out here (Roland's code is never published).</sub></p>

Get the firmware: [release v3.00](https://github.com/jeromeboivin/404next/releases/tag/v3.00), and the
[web patcher](https://jeromeboivin.github.io/404next/) that makes the update file from Roland's.

Not affiliated with, endorsed by or supported by Roland Corporation. This repository contains no Roland
code. You supply Roland's update file yourself. Roland, SP-404SX and SP-404A are trademarks or registered
trademarks of Roland Corporation; they are used here only to say which machines this project is for.

## Layout

| Path | What |
|---|---|
| `crates/` | Rust workspace: update-file tools (`four0four-next-image`), SH-2A CPU (`sh2a`), machine (`four0four-next-machine`), emulator binary (`four0four-next-emu`) |
| `firmware/` | Hard fork of SP-404SX/A EXTRAfirmware (C, patcher); see `firmware/FORK.md` |
| `scripts/` | Release reproduction and CI helpers |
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
sh scripts/flash-gate.sh                                                                      # the gate on 1.07 and on the fork's build
```

The play window shows the SP-404A as drawn from the unit (`crates/four0four-next-emu/assets/`): the back panel,
the top panel and the front edge. It formats a card with the build, then runs at once. Click or drag the
controls; a right-click keeps a button held, through a power cycle too. Turn the unit off and on with POWER,
pull the card out or put it back at the SD slot, pick a host MIDI port at MIDI IN. VOLUME sets the host
output level. `--card-out official/card.img` keeps the card when the window closes (a sparse file: a 4 GB card
takes only what is on it), and `--card official/card.img` brings it back.

The debugger window has a live panel. A click presses a pad or button. A right-click keeps a button held,
through ⟲ Reset too: hold MARK and reset to see the version, or CANCEL to turn protection off. Drag a knob
to turn it, and double-click it to centre it. Keys: pads on Q W E R / A S D F / Z X C V, effects on 1–5,
banks on 6–0. The MIDI IN list under the panel connects a host MIDI port (a keyboard, or a sequencer's virtual port): notes on
channel 1 play banks A–E from note 47, and channel 2 plays banks F–J. Card actions such as FUNC + pad 3 need a
card the SP-404 formatted. The sound goes to the host's default output (needs the ALSA development
package on Linux to build). With audio running, the emulator needs about 80% of a 2015 desktop CPU core to
keep real time. The window keeps 0.1 s of sound in hand, so a pad sounds 0.1 s after it is pressed; on a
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
scripts/reproduce-release.sh                # needs official/ and the SH cross toolchain (GCC 13.3.0 + binutils 2.42)
```

The CPU core's differential tests compare it with GNU objdump and the GDB SuperH simulator. They are
skipped unless the tools are found on `PATH` or in `SH2A_TOOLS`:

```sh
scripts/build-sh-sim.sh ~/.local/sh-sim     # builds sh-elf-run (gdb 15.2)
SH2A_TOOLS=~/.local/sh-sim/bin:<dir of sh4-linux-gnu-as> cargo test -p sh2a --test differential
SH2A_DIFF_CASES=3000 SH2A_DIFF_SEED=1000 ...   # more random blocks; SH2A_DIFF_BISECT=<seed> narrows one down
```

## Licence

MIT (`LICENSE`). `firmware/` keeps its upstream MIT licence.
