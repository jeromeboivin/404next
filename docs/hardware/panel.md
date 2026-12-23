# Panel: keys, LEDs, display and knobs

What the emulator models for the SP-404SX's panel (milestone step E7), and the evidence for each part. The
wiring comes from what 1.07 does with the SH7263's I/O ports and A/D converter. The names of the buttons
come from what 1.07 does when each one is pressed. Code: `crates/four0four-next-machine/src/panel.rs` (the panel),
`illum.rs` (the illumination), `ports.rs` (the port registers), `adc.rs` (the A/D converter) and
`operate.rs` (pressing buttons, formatting a card). All addresses are in the 1.07 image. Their names are in `symbols/1.07.sym`.

## Keys

- **Matrix**: 8 rows × 6 columns. A 3-to-8 decoder with active-high outputs (a TC74VHC238 or similar) selects
  the row from PE14 (bit 0), PE15 (bit 1) and PB8 (bit 2). Columns PE8–PE13 read high while a key in the
  selected row is down.
- **PB1**: one more key, low while pressed.
- **Scan**: `key_scan` (0x0C0AF9FC) runs every 1 ms. It debounces each row and turns the matrix position
  into a button id through a table. Then it calls the current page's handler with (id, pressed).

## LEDs and display

- **Multiplex**: PF17–PF19 (PFDRH bits 3:1) select a row 0–5 through a second decoder. PFDRL bits 7:0 carry
  that row's data. Rows 0–2 are the three digits: segment a is bit 0, g is bit 6, the dot is bit 7. Rows
  3–5 are LEDs. `matrix_scan` (0x0C0AEBC4) moves to the next row about every 2 ms.
- **Chains**: two 12-bit serial LED chains share a clock on PB9, with data on PB10 (chain 0) and PB11
  (chain 1). A low data bit lights its LED. Bits shift on the rising clock, LSB first.
  `chain_send` (0x0C0ADA00) pulls the data lines low before the clock falls for every bit except
  the last. For the last bit it raises the data lines while the clock is high. The model latches a chain
  when the clock falls while that chain's data line is high.
- **Brightness**: the model gives each LED the share of the last 48 ms during which it was on, times 6
  for multiplexed LEDs, which are driven one row in six. Blinking LEDs come out part-lit. A display
  segment counts as on above half.
- **Font**: 1.07 draws J as `0E` and X as `0F`, and draws M and N alike (`37`). So `EMP` and `ENP` show the same.
- **Not modelled**: LED 67 (output type 2 in 1.07's LED table) and PF bits 5, 10, 12 and 13. They are
  written but their purpose is unknown.

## Illumination around the display

- **Wiring**: not on port F or the chains. A PWM generator on I²C drives it: IIC3 channel 1, address byte 0x40
  (7-bit 0x20), written with a 16-bit register address then data. It is most likely IC20, the PWM generator the
  Service Notes' block diagram wires to the panel board.
- **Registers**: 5 is the red level and 6 the blue one, 0–255. Bits 0 and 1 of register 9 put red and blue fully
  on (a page that steps through the lights uses them; read from the code, not seen running). 1.07 keeps a copy of
  registers 0–9 at 0x0CDAA4C8 and sends what changed (0x0C0AF664), every 20 ms while it animates.
- **Two colours**: 1.07 drives no third channel. The red LEDs look orange-red on the unit (the owner's report).
- **Setting** (FUNC + pad 7, CTRL 3), measured in the emulator: `oFF`; `r b` (red and blue in turn, the default);
  `b`; `r`; `SLP` (off).
- **Tempo**, measured: on the Play page the light goes from one colour to the other in one bar of four beats, at
  the pattern's tempo (`---` behaves as about 102 BPM). The fade is a 384-step curve (0x0C12CB0C).
- **Pattern recording**, measured: a flash on each beat, red on the first of the bar and blue on the others.
- **Sampling**, read from the code (0x0C0BD600): the blue level follows the input level, −48 to 0 dB, and red
  alone means clipping, as the manual says of red. Not seen in the emulator: its level meter stays at −60 dB
  whatever comes in.
- **Low batteries**, measured: both off.
- **Model**: `illum.rs` keeps the registers. The play window paints the light over the disc around the display.
  The debugger window and the script screenshots don't show it.

## Knobs and supply voltage (A/D)

1.07 writes ADCSR = 0x6063: interrupt enabled, Pφ/4 conversions (274 Pφ per channel), multi mode on
AN0–AN3. It starts a conversion every 10 ms (0x0C0AD44C). `adc_isr` (0x0C0AD278, ADI, vector 171) reads:

| Input | Use |
|---|---|
| AN0 | CTRL 3 |
| AN1 | CTRL 2 |
| AN2 | CTRL 1 |
| AN3 | supply voltage. The battery gauge thresholds are 504–744 for alkaline cells and 608–720 for NiMH. `power_check` (0x0C0F1370) takes readings above 1016 as the AC adaptor. |

The emulator holds AN3 at 1023 (AC adaptor) and starts the knobs at 512.

## Buttons

A button's **input** is its matrix row and column pin. Its **LED** is a multiplex row and bit, or a chain
and bit. **Evidence** says why it has its name. A name marked *provisional* is the best fit, not a proven
one.

| Button | Input | LED | Evidence |
|---|---|---|---|
| 1 | row 3, PE9 | multiplex row 3, bit 3 | REC blinks all 12 pads. FUNC + this pad runs the stock import, which is pad 3's job |
| 2 | row 3, PE10 | multiplex row 4, bit 3 | as pad 1 |
| 3 | row 3, PE11 | multiplex row 3, bit 0 | as pad 1 |
| 4 | row 2, PE12 | multiplex row 4, bit 0 | as pad 1 |
| 5 | row 2, PE9 | multiplex row 3, bit 6 | as pad 1 |
| 6 | row 2, PE10 | multiplex row 4, bit 6 | as pad 1 |
| 7 | row 2, PE11 | multiplex row 3, bit 5 | as pad 1 |
| 8 | row 1, PE12 | multiplex row 4, bit 5 | as pad 1 |
| 9 | row 1, PE9 | multiplex row 3, bit 2 | as pad 1 |
| 10 | row 1, PE10 | multiplex row 4, bit 2 | as pad 1 |
| 11 | row 1, PE11 | multiplex row 3, bit 7 | as pad 1 |
| 12 | row 0, PE12 | multiplex row 4, bit 7 | as pad 1 |
| HOLD | row 3, PE13 | multiplex row 3, bit 1 | *provisional*, by elimination (E8) |
| SUB PAD | row 0, PE13 | multiplex row 4, bit 4 | lit while held; it plays the pad played last again (E8) |
| EXT SOURCE | row 2, PE13 | multiplex row 4, bit 1 | its LED toggles on each press, and MIDI note 46 (the external source, in the manual) switches it on (E8) |
| BANK A/F … E/J | row 4 PE10, row 4 PE11, row 3 PE12, row 4 PE12, row 4 PE13 | chain 0 bits 10, 11; chain 1 bits 2, 1, 0 | REMAIN shows the battery gauge on these LEDs (the manual puts it on the bank buttons). The format page blinks all five. The current bank stays lit |
| FUNC | row 5, PE13 | chain 1, bit 11 | FUNC + pad 3 imports (Roland's support article) |
| MIC | row 1, PE13 | multiplex row 5, bit 3 | *provisional*, by elimination: a toggle with an LED |
| PATTERN SELECT | row 1, PE8 | chain 0, bit 3 | toggles `Ptn` on the display; the pads then play patterns (E10) |
| LENGTH | row 7, PE10 | chain 0, bit 2 | while a pattern is armed for recording, shows the length in measures (`  2`) and lights; QUANTIZE puts it out, as the manual says (p. 32) (E10) |
| QUANTIZE | row 7, PE11 | chain 0, bit 7 | while a pattern is armed for recording, shows the quantize setting (`oFF`) and toggles its LED (E10) |
| FX 1 … FX 5 | row 2, 3, 4, 7, 6, all PE8 | chain 0 bits 6, 5, 4; chain 1 bits 7, 8 | each one toggles its LED, as effects do. Their order on the panel is *provisional* |
| MFX | row 5, PE8 | chain 1, bit 9 | *provisional*: 1.07 handles it as a sixth effect. It lights the pad of the chosen effect |
| DEL | row 7, PE9 | multiplex row 5, bit 5 | on the format page it blinks to ask for confirmation, and pressing it formats |
| REC | row 6, PE9 | multiplex row 5, bit 4 | blinks the pads ready to sample |
| RESAMPLE | row 6, PE10 | chain 0, bit 1 | *provisional*: lights and opens a page that shows `LEU` |
| CANCEL | row 5, PE9 | – | at power-on it turns protection off (`P.oF`). It leaves the format page |
| REMAIN | row 4, PE9 | – | shows the time left and the battery gauge |
| MARK | row 5, PE10 | chain 0, bit 0 | at power-on it shows the version |
| LO-FI | row 5, PE11 | chain 0, bit 8 | toggles the pad's byte 0x11 in PAD_INFO.BIN (lo-fi), or the sampling setting |
| STEREO | row 6, PE11 | chain 0, bit 9 | toggles a sampling setting that is on by default. A pad's channel count (byte 0x16) cannot be toggled |
| START/END/LEVEL | row 6, PE12 | chain 1, bit 6 | shows `Edt`. Its order with TIME/BPM is *provisional* |
| TIME/BPM | row 7, PE12 | chain 1, bit 5 | shows `Edt` |
| GATE | row 5, PE12 | chain 1, bit 4 | toggles the pad's byte 0x13 (gate) |
| LOOP | row 6, PE13 | chain 1, bit 3 | toggles the pad's byte 0x12 (loop) |
| REVERSE | row 7, PE13 | chain 1, bit 10 | toggles the pad's byte 0x14 (reverse) |
| TAP TEMPO | PB1 | multiplex row 5, bit 2 | *provisional*: on the Play page it stores a measured value as a pad parameter |

PAD_INFO.BIN holds 120 records of 32 bytes, one per pad. Its layout (byte 0x10 volume, 0x11 lo-fi, 0x12
loop, 0x13 gate, 0x14 reverse, 0x16 channels) comes from public descriptions of the file. It matches the
getters 1.07 uses for these buttons. The words at 0x18 and 0x1C hold the pad's tempo as BPM × 10 (800 for 80.0; 1200, 120.0,
on an empty pad); the Delay effect's TIME follows the tempo ([wsp.md](wsp.md), probe session 31).

## Power-on combinations

The emulator holds a button down from power-on (`operate::power_on`, or a right-click in the debugger
window).

| Held | Shows |
|---|---|
| MARK | the version: `1.07`, or `2.30` with EXTRAfirmware |
| CANCEL | `P.oF`: protection off |
| FUNC + TAP TEMPO | a factory test page, not explored |

## Cards and the import message

1.07 uses a card for samples only if 0x0C0F0438 accepts it. That check needs more than the MBR mark
(`sd.md`). It also needs the folders and pad data files that the SP-404's own format writes:
`/ROLAND/SP-404SX/SMPL/PAD_INFO.BIN` (3,840 bytes), `STPINFO.BIN` (124 bytes), the `PTN`, `IMPORT` and `/BKUP`
folders. On any other card, FUNC + pad 3 and the other card actions show `EJC`.

A card that 1.07 cannot use opens the format page `FMt` at the first bank press. A second bank press makes
DEL blink, and DEL formats. `operate::format_card` does exactly that, so the emulator never imitates Roland's
files. On a card formatted that way, FUNC + pad 3 with an empty IMPORT folder shows `EMP`.

On a fresh card the Play page shows `---`, not a BPM.

## Tests

`crates/four0four-next-machine/tests/panel.rs` covers the power-on display, the illumination setting, MARK (1.07 and v2.30), CANCEL, the bank
LEDs, REC and the pads, SUB PAD and EXT SOURCE, and the import message on an SP-404-formatted card and on a PC-formatted
one. The tests are skipped without `official/`.
