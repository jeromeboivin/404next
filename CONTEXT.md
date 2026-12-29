# 404Next

Extensions to Roland's own firmware for the SP-404SX and SP-404A samplers, adding features the stock firmware lacks (first: loading samples from the SD card on the device itself).

## Language

### Firmware

**404Next**:
This project's firmware release: EXTRAfirmware's features plus ours, such as the sample browser. Its versions start at 3.00.
_Avoid_: SP-404SX Plus, EXTRAfirmware (that is upstream's release)

**Stock firmware**:
Roland's official, unmodified firmware for the SP-404SX or SP-404A, as shipped in Roland's update file.
_Avoid_: original firmware, OS, Roland OS

**Extension**:
Our code and data added to the stock firmware to provide a new feature, without replacing the stock firmware.
_Avoid_: mod, hack, custom firmware, replacement firmware

**Update file**:
Roland's `sp404sx_up.bin`, version 1.07, which both the SP-404SX and the SP-404A install from the card root at power-on.
_Avoid_: firmware file, image, ROM

**Patched build**:
An update file that contains the stock firmware plus our extensions, as produced by the patcher.
_Avoid_: custom firmware, release image

**Emulator**:
Our software model of the whole SP-404SX/A machine, which runs update files with dry audio and a virtual panel.
_Avoid_: simulator, virtual SP

**Bootloader**:
Roland's start-up program kept in the first part of the unit's flash, which an update file never contains or replaces.
_Avoid_: boot ROM, BIOS

**Direct boot**:
Starting the emulator straight into the unpacked application, standing in for the bootloader we don't have.
_Avoid_: fast boot, cold boot

**Unknown access**:
A read or write by the firmware to something the emulator neither models nor stands in for: a peripheral register, a device, or an area with nothing connected. The emulator logs every one and, by default, stops at the first.
_Avoid_: bus error, unmapped access (that is only one kind)

**Stand-in**:
A part of the emulated machine that imitates a real device only as far as the firmware needs, instead of modelling the device itself. Its accesses are logged but never stop a run. Some stand-ins hold a device's place until a later step models it, others stay because the firmware never uses the device (serial ports 1–3); the DSP stand-in is permanent.
_Avoid_: stub, mock, fake

**DSP stand-in**:
The emulator's replacement for the WSP, the sampler's audio DSP: it accepts what the firmware sends it, keeps its frame clock, plays the voice buses the firmware mixed, dry, with every effect bypassed, and returns the line input for sampling.
_Avoid_: DSP emulation, fake DSP

**Machine time**:
Time as the emulated SP-404 experiences it, counted from power-on in CPU clock cycles. It depends only on what the firmware does, never on how fast the host runs, so the same inputs always give the same timing.
_Avoid_: emulated time, real time (that is the host's clock)

**Flash gate**:
The checks a patched build must pass in the emulator before it may be installed on real hardware: it boots, it updates back to stock, and every scripted session goes as written.
_Avoid_: smoke test, CI

**Scripted session**:
A session with the SP-404 written down as its owner would go through it (switch on, press, play, sample, pull the card), with what each step must show or play. The flash gate replays each one on the build it checks.
_Avoid_: golden test, macro

**FUNC**:
The SP-404SX's shift button, held with another button or a pad for its second function, such as FUNC + pad 3 for the stock import.
_Avoid_: SHIFT (the label on the SP-404A and the SP-404MK2; the owner's guide says SHIFT, for both models)

**Power cycle**:
Turning the emulated machine off and on again: the flash and the card in the slot keep their contents, everything else starts over, and the bootloader's place is taken by booting whatever update file the flash holds.
_Avoid_: reset, reboot (the firmware has its own meanings for those)

**SP-404-formatted card**:
An SD card formatted by an SP-404 itself: the format marks the card's MBR and writes Roland's folders and pad data files. The stock firmware installs an update file from any card with the mark, but works with samples only on a card that also holds the folders and files; on any other card every card action says `EJC`. The emulator's blank cards carry the mark only; a fully SP-404-formatted card comes from letting the emulated firmware format one.
_Avoid_: initialized card, compatible card

**Extension file**:
The file `/404NEXT/BROWSER.BIN` on the card that the update file loads on first use: the sample browser, and the host that loads the plugins.
_Avoid_: module

**Plugin**:
A feature in a file of its own next to the extension file (`SIDECHN.PLG`, `STEPS.PLG`, `DRUMS.PLG`, `RENDER.PLG`), loaded by the host if it is there; without it only that feature is missing.
_Avoid_: extension (for one of these), module

**Host**:
The part of the extension file that loads the plugins and gives them their page, the audio and Roland's import. It has the features menu.

**Features menu**:
The host's own page, which FUNC + SUB PAD opens: CTRL 1 chooses the sample browser, step entry, the sidechain, the drums or the pattern render, REC enters, CANCEL closes. The only way into a feature on the card, and where each one's CANCEL ends up.
_Avoid_: launcher, home page

**Drums**:
The plugin with a drum synth and sequencer of its own, after the PO-32's. Its **keys** are the 12 pads and BANK A to D.
_Avoid_: PO-32, Tonic (Teenage Engineering's product)

**Bass**:
The drums' second synth, one voice, with a **line** of 16 steps for each of their patterns: notes, lengths, accents, slides and a chance per step. It plays with the drums and is rendered with them.
_Avoid_: TB-303, acid (one of its sounds)

**MIDI channels**:
The drums' and the bass's own, 10 and 11 at first, on which they are played while their page is open. The other channels stay 1.07's, for the pads.
_Avoid_: base channel (1.07's own setting)

**Side**:
Half of the drums' page: the drums', or the bass's, which LO-FI goes to. The same buttons do the same for one or the other.
_Avoid_: page, mode

**Generator**:
Makes new sounds and sets of 12 patterns for the drums on the sampler itself, from two small trained models on the card. What it makes becomes the drums' own sounds and patterns once kept (REC).
_Avoid_: AI, randomizer (its draws follow what the models learned)

**Conversion**:
A pattern of the drums, or their chain, made into a sample for each sound and a pattern of 1.07's that plays them.
_Avoid_: bounce (one sample of the whole pattern), export

**Bounce**:
A pattern of the drums, with its bass line, rendered straight to a pad, without being played; or played and recorded, through the sampler's effect that is on.
_Avoid_: resample (that is Roland's own, which records what plays)

**Transfer**:
The drums' sounds and patterns sent or received as sound, in the PO-32's format.

**Patcher**:
The tool a user runs on their own copy of Roland's update file to produce an update file containing the extensions.
_Avoid_: installer, builder

**Converter**:
The user's desktop tool (SP404SXWaveConverter) that turns audio into Roland's pad format and prepares the library.
_Avoid_: prep tool, Wave Converter (that is Roland's own program: say "Roland's Wave Converter")

### Replacing Roland's code

**Replacement**:
Our own C code that takes over from one part of the stock firmware and behaves the same. What isn't replaced yet still comes from the user's own update file.
_Avoid_: decompilation, matching build, port

**Part**:
A piece of the stock firmware that is replaced as a whole, such as a page or the MIDI input.
_Avoid_: module, component, plugin

**Same behaviour**:
Nothing a user can notice differs from the stock firmware: display, lights, buttons, the samples sent to the DSP, the files on the card, the MIDI response. Timing may differ by an amount too small to notice.
_Avoid_: byte-exact, identical firmware

**Reader**:
A session that studies Roland's code and writes only descriptions. It never writes a replacement.
_Avoid_: analyst, dirty team

**Writer**:
A session that writes a replacement from descriptions and never sees Roland's code.
_Avoid_: clean team

**Description**:
What a part does, in our own words, written by a reader and complete enough for a writer to work from alone.
_Avoid_: spec, disassembly notes

**Comparison**:
Running the stock firmware and a build with a replacement through the same scripted sessions in the emulator, to show that they have the same behaviour.
_Avoid_: byte compare, golden test

### Samples and pads

**Pad**:
One of the 120 sample slots, named by bank and number (A1 to J12).
_Avoid_: slot, key

**Empty pad**:
A pad with no sample. A load goes to an empty pad at once; any other pad needs a confirmation first.

**Pad settings**:
The values Roland keeps for each pad besides the audio: start/end, volume, loop, gate, reverse, tempo.
_Avoid_: metadata, pad info

**Trim**:
Moving a pad's start and end points so that only the wanted part plays. The audio outside them stays on the card, so a trim can always be redone. The features menu shows the loop trim as `CUT`.
_Avoid_: truncate, crop, cut

**Truncate**:
Roland's stock action (DEL, MARK, DEL) that deletes the audio outside a pad's start and end points for good.
_Avoid_: trim

**Seam**:
Where a looping pad jumps from its end point back to its start point. A loop is right when the seam can't be heard.
_Avoid_: loop point, splice

**Bar**:
A group of beats of a sample's music, 4 unless told 3; a loop is a whole number of them.
_Avoid_: measure (that is a pattern's length)

**Library file**:
A WAV or AIFF file in a library folder, in any format the stock import accepts. A load converts it onto the pad with Roland's own import conversion, so it takes about as long as the stock import (about half the file's playing time). It carries no pad settings yet: a load gives the pad the stock import's defaults. Other files, and hidden ones whose names start with a dot (as computers leave them), are not library files and the browser does not list them.
_Avoid_: library sample, raw file

**Library**:
The user's own folders of audio files on the SD card, under `/LIBRARY` at the card root, outside Roland's folders and never altered by loading. The sample browser creates an empty `/LIBRARY` when the card has none.
_Avoid_: import folder, sample pool

**Library folder**:
One folder of the library; folders do not nest.
_Avoid_: category, directory, kit

**Sample browser**:
The on-device feature for choosing a file in the library and loading it onto a pad, without a computer. It is entered from the features menu; it follows the stock import's rules (protected banks refused, the dot blinks while writing, a replaced pad loses its extension settings).
_Avoid_: file browser, importer

**Load**:
Putting one library file onto one pad, converted as the stock import converts; the library file stays where it is. On a pad that has a sample, the load replaces it, after a confirmation.
_Avoid_: import, assign

**Page**:
Twelve consecutive items (library folders or files) laid out on the 12 pads while browsing, chosen with a bank button. Items are in the order the stock import uses: digits, then letters (each capital just before its lowercase), then punctuation.
_Avoid_: screen, view

**Page group**:
Ten consecutive pages (120 items), one per bank button. CTRL 1 chooses the page group, which the display names `G 1` to `G99`: a folder can hold 99 groups.
_Avoid_: bank, section

**Preview**:
Playing a library file from the sample browser before it is loaded, without changing any pad. It plays the whole file once; pressing its pad again, CANCEL or a load stops it, and another file's pad plays that file instead.
_Avoid_: audition, prelisten

**Stock import**:
Roland's built-in FUNC + pad 3 action that moves every file in the IMPORT folder onto consecutive pads, deleting them from the folder.
_Avoid_: import (unqualified)

### Patterns

**Pattern**:
A recorded sequence of pad hits on one of the 120 pattern pads (A1 to J12), with its own tempo and a length of 1 to 99 measures, played by Roland's pattern sequencer.
_Avoid_: sequence, song, loop

**Pass**:
One play of a pattern from its start to its length; a looping pattern plays pass after pass.
_Avoid_: cycle, repeat, bar (a pass can be many measures)

**Resampling**:
Roland's stock RESAMPLE feature: recording what the unit plays, effects included, in real time onto an empty pad. Stock 1.07 stops the pattern and plays at most 4 mono or 2 stereo voices while it records.
_Avoid_: bounce, render (that is pattern render)

**Live resample**:
404Next's resampling: the stock gesture, with the pattern playing on and heard throughout, recording from the final REC wherever the pattern is, or from the top of a pattern pressed on the pattern page, with all 12 voices, the effects and the pads played meanwhile.
_Avoid_: pattern resample, bounce, render

**Pattern render**:
Writing 1, 2, 4 or 8 passes of a pattern onto an empty pad, dry (no effects, sidechain or drums), exactly as its pads sound when it plays, at the pattern's tempo or one chosen for the render. What rings past the last pass wraps onto the start, so the pad loops seamlessly.
_Avoid_: bounce, export, pattern resample, resampling, live resample (those record in real time)
