# Scripted sessions

Each `.toml` file here is a session with the SP-404, written as its owner would go through it:
switch on, press buttons, play pads, sample, pull the card. The flash gate runs every one on the
build it checks. A build passes only if each session still goes as written, so the files hold the
behaviours every build must keep. Behaviours that only stock 1.07 has, such as MARK at power-on
showing `1.07`, stay in the Rust tests.

```sh
cargo run --release -p four0four-next-emu -- script <build>/sp404sx_up.bin tests/scripts/bank-buttons.toml
cargo run --release -p four0four-next-emu -- gate <build>/sp404sx_up.bin      # the gate, with every script here
sh scripts/flash-gate.sh                                             # the gate on 1.07 and on the fork's build
```

Each session starts at power-on and runs its steps in order. It stops at the first step that fails, and the
report gives the file, the line of that step's `[[step]]`, the step and the reason, for example:

```
FAIL  wrong on purpose: wrong.toml:8: until_display = "EMP", within = "200ms": not shown within 0.20 s; the display showed "---"
```

Expectations are written in the scripts. Nothing recorded from a firmware is compared. Sounds are made when
the script runs, so there are no audio files here.

## The file

```toml
name = "an imported sample plays from its pad"   # what the report calls it
card = "sp404"     # the card in the slot at power-on (default sp404)
held = ["CANCEL"]  # buttons held at power-on, for the power-on combinations (default none)
effects = true     # the effects are heard; without it they are bypassed, which is faster and what the levels below are for

[sounds.tone]      # a sound
tone = 330.0       # a sine at this frequency in Hz; or `noise = true`
seconds = 0.5
stereo = false     # stereo: the right side at half the left (tone) or other noise (noise)
amplitude = 2000   # peak (default 2000: twelve at once stay clear of clipping)
rate = 44100       # its file's rate in Hz (default 44100)
bits = 16          # its file's bits: 8, 16 or 24 (default 16; 24-bit samples are the 16-bit ones times 256)
aiff = false       # its file is an AIFF instead of a WAV

[sounds.beat]      # or a WAV file, by its path from the script's folder: its length, level and rate are its own
file = "beat.wav"
stereo = true

[files]            # put on the card before power-on, as the sounds' files (whatever the name says)
"/ROLAND/IMPORT/TONE.WAV" = "tone"

[pads]             # sounds put straight onto pads before power-on, as a computer writes them
A1 = "tone"        # (the pads crate, `four0four-next-pads`; needs an `sp404` card)

[build_files]      # the build's own files, put on the card before power-on: the file of that name
"/404NEXT/BROWSER.BIN" = "BROWSER.BIN"   # next to the update file (a script fails without it); plugins the same: "SIDECHN.PLG"

[patterns.A1]      # a pattern put on pad A1 in pattern mode before power-on, as a computer writes it
bars = 1           # (the pads crate's codec; needs an `sp404` card). Hits are a pad, `@`, then the bar,
hits = ["A1@1.1.1", "F1@1.3.1", "A2@96:12*100"]   # beat and sixteenth from 1, or a tick (96 to a beat);
                   # then `:length` in ticks (default 24) and `*velocity` (default 127)

[[step]]
until_display = "---"
within = "4s"
```

**Cards:**
- `sp404`: formatted by the build under test itself, as its owner would do it. The gate formats one and
  copies it for each session.
- `pc`: formatted on a computer. It has no SP-404 folders, so 1.07 refuses it with `EJC`.
- `none`: no card in the slot.

Files go on the card before power-on, because 1.07 reads the card's folders when it starts: a file added
while it runs goes unseen.

Durations are written `"100ms"` or `"1.5s"`. Button names are as printed on the panel, in any case: `"FUNC"`,
`"BANK C/H"`, `"SUB PAD"`, and pads `"1"` to `"12"`. Where a step takes buttons, a list presses them
together.

## Steps

Each `[[step]]` holds one action, with the keys that go with it. An unknown key is an error, so a misspelt
step cannot pass unnoticed.

| Step | What it does |
|---|---|
| `tap = "REC"` | Presses, waits 100 ms, releases, waits 100 ms. |
| `hold = "FUNC"` | Presses and waits 100 ms; the button stays down. |
| `release = "FUNC"` | Releases and waits 100 ms. |
| `turn = "CTRL 3"`, `to = 1023`, `over = "1s"` | Turns a knob to a position from 0 to 1023, at once or `over` a time as a hand does, and waits 100 ms. |
| `cue = "the seam"` | Names this time in the session's record (below). Without `--record`, it does nothing. |
| `wait = "1s"` | Lets the machine run. |
| `until_display = "EMP"`, `within = "1.5s"` | Waits until the display shows the text; fails after `within` (default 5 s), listing what it showed. |
| `until_empty = "/ROLAND/IMPORT"`, `within = "10s"` | Waits until the card's folder is empty, as after an import. |
| `expect_display = "---"` | The display shows the text now. |
| `expect_lit = ["REC", "1"]` | The LEDs are lit (or blinking) now. |
| `expect_dark = "SUB PAD"` | The LEDs are dark now. |
| `expect_blinking = ["1", "2"]` | Over the next 1.5 s, each LED is seen both lit and dark. |
| `expect_steady = "REC"` | Over the next 1.5 s, each LED stays lit. |
| `remove_card = true` | Takes the card out of the slot. |
| `insert_card = "removed"` | Puts a card in the slot: the one taken out, or a new `sp404` or `pc` card. |
| `put_on_pad = "A2"`, `holds = "tone"` | Puts the sound on the pad of the card taken out, as a computer would: 1.07 sees it after a power cycle. |
| `power_cycle = true`, `held = ["MARK"]` | Switches off and on: the flash and the card stay as they are; `held` are down at power-on. |
| `midi = [0x90, 47, 100]` | Sends bytes to MIDI IN (here a note-on, channel 1). |
| `line_in = "noise"`, `after = "100ms"` | Plays a sound into the line input, starting after `after` (default at once). A 44.1 kHz, 16-bit sound. |
| `screenshot = "varispeed-bpm"`, `mark = "CTRL 3"`, `crop = "display"` | With `script --shots <dir>`, saves the panel as `<dir>/varispeed-bpm.png`: the display, the LEDs (a blinking one with a dashed outline) and a blue frame on each control `mark` names. `crop` keeps a part of it: `panel` (default), `display` (knobs and display), `buttons`, `pads` or `lower` (buttons and pads). It lets the machine run about 1 s. Without `--shots`, it does nothing. |
| `capture = true` | Starts recording what the SP-404 plays. |
| `expect_plays = "tone"` | Since `capture`, the SP-404 played the sound exactly as a pad at level 127 plays it, its default. The first and last 128 frames are left out, where 1.07 fades. Any dropout fails. The sound must be at 44.1 kHz, of 16 or 24 bits. |
| `expect_silence = true` | Since `capture`, the SP-404 played nothing: every frame is zero. |
| `expect_sound = "500ms"` | Since `capture`, the SP-404 played sound for this long, from its first frame that isn't zero to its last, within 20 ms. Any dropout fails. For sounds `expect_plays` can't compare: other rates and 8 bits. |
| `expect_peak = ["-30 dB", "-20 dB"]` | Since `capture`, the loudest frame the SP-404 played, on either side, was between these levels, in dB of full scale. Any dropout fails. |
| `expect_sample = "C1"`, `holds = "noise"` | Pad C1's sample file on the card (WAV or AIFF) holds the sound exactly, as sampling records it. A 44.1 kHz, 16-bit sound. |
| `expect_sample = "A2"`, `holds = "tone"`, `as_played = true` | The same, but the sound as a pad at level 127 plays it, without its first and last 128 frames: what a resample records of it. |
| `expect_pattern = "A1"`, `bars = 1`, `hits = ["A1@1.1.1"]` | The pattern file of pad A1 in pattern mode holds that many bars and exactly those hits (written as in `[patterns]`; a hit's length is checked only where it is written). |

The display text is one character per digit, with a `.` after a character for its dot. Letters that 1.07
draws alike match either way: M and N, S and 5, O and 0. Text the three digits cannot show is an error.
Step entry's ratchets are drawn with circles: `°` is an upper circle, `ō` one over a bottom dash, `o` a lower circle, `=` a middle
and a bottom dash, `8` two circles, `-` a middle dash.

After power-on, 1.07 shows `---` about 2.8 s in, then lights the bank LED and reads the keys about 0.1 s
later. The scripts wait 300 ms after `---` before they press anything.

## Recording a session

`script --record <dir>` leaves two files for each script, named after it, whether it passed or not:

- `<name>.wav`: what the SP-404 played, from power-on. Frame n is at n / 44,100 s of machine time.
- `<name>.json`: the panel against machine time, looked at every 10 ms and written when it changes. `end` is the last time, in seconds;
  `cues` are `[time, name]`; `states` are `[time, lights, held, knobs, segments]`: the lit LEDs by button and how bright, 0 to 1; the
  buttons held; CTRL 1 to 3, 0 to 1; and each digit's segments, a to g on bits 0 to 6 and the dot on bit 7.

A session that is recorded can't have `power_cycle` or `capture`. `tutorials/` makes its videos from these files.

## Not modelled

Putting a card back while 1.07 runs: the display keeps blinking, and the card is used again only after a
power cycle. The real SP-404 may differ; `card-pulled.toml` stays with what the emulator shows.
