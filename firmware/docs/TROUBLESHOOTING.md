# Troubleshooting

## Making the file

**"This is not the official SP-404SX System Update 1.07 file."**
Use `sp404sx_up.bin` straight from Roland's `sp404_sys_v107.zip`, not a renamed, re-saved or older/newer file.
Its SHA-256 is `be533c349cf248ed9bf7236c926b11bb58bafc7946e5314a8736391e7b71b13e`. A file made by an older
EXTRAfirmware release is refused with this message too: always start from Roland's file.

**"This file is already 404Next."**
You dropped a file the patcher already made. You can install it as it is.

**The web page does nothing.** Use a current browser with JavaScript enabled. Or use `python3 patch.py`,
which gives the identical file.

## Installing

**The update doesn't start.** The file must be named exactly `sp404sx_up.bin` and sit in the root of the
card. The card must be formatted by the SP-404SX/A and have at least 2 MB free. Some browsers add `(1)` to a
second download of the same name; rename it.

**The display shows an error instead of `Fin`.** Power off, re-make the file with the patcher, copy it
again and retry. The update checks what it wrote by reading it back after writing.

**Something misbehaves after installing.** Power off and on. If it persists, install Roland's original 1.07
`sp404sx_up.bin` the same way to return to stock, and please open an issue. Never power off while the
display shows `UPd`: an interrupted update may not be recoverable from the card.

**It updates again at every power-on.** Delete `sp404sx_up.bin` from the card after `Fin`.

**Going back to an older version or stock.** Turn chop mode off on every chopped bank first (CTRL 2 `OFF` and
REC in the SHIFT + MARK menu of one of its slices). EXTRAfirmware before v2.30 doesn't know about chop mode and would play
the bank's own samples with the slices' speeds, mute groups and pans. See [INSTALL.md](INSTALL.md).

## Using it

**SHIFT + SUB PAD does nothing.** The card in the slot needs `/404NEXT/BROWSER.BIN`, of the same version as the update file: one of
another version is ignored (see [INSTALL.md](INSTALL.md), "Add the files on the card"). It opens the features menu from the
main screen: with SELECT lit (pattern mode) only once it has been opened in sample mode since power-on, and on
another page not at all.

**The menu doesn't show a feature** (`StP`, `SdC`, `drU`, `rnd` or `CUt`, with CTRL 1). Its file is missing from `/404NEXT` on the card, or is of another release: `SIDECHN.PLG`, `STEPS.PLG`,
`DRUMS.PLG`, `RENDER.PLG`, `TRIM.PLG`. Copy them all from the same release as `BROWSER.BIN`, then switch the SP-404 off and on.

**A render shows `noP`.** There is no pattern on the card. **It has no effect, sidechain or drums in it:** a pattern render is dry; use
[live resample](USER_GUIDE.md#live-resample) for those.

**The browser shows `ENP`.** The library is empty: put folders of WAV or AIFF files inside `/LIBRARY` at the root of
the card. Files directly in `/LIBRARY`, folders inside folders, hidden files and other file types are not listed.

**A loaded file shows `UnS`.** The SP-404SX/A can't read its format (the same files its import refuses), or its
folder and file names are longer than 117 characters together: shorten them.

**Turning CTRL 3 does nothing.** Make sure you are on the TIME/BPM page with a pad selected, and check
that 404Next is installed (see [INSTALL.md](INSTALL.md), "Check it").

**A pad's speed was reset.** Moving CTRL 2 resets varispeed (as it resets Time Modify). Deleting,
recording, resampling or importing onto a pad also resets it.

**PTN speed changed after I moved the marks.** The SP-404SX/A recalculates the sample's BPM from the marked
length, and PTN follows that BPM. See the [user guide](USER_GUIDE.md#ptn-follow-the-pattern-tempo).

**Speeds are not restored after power-off.** Wait a second after the last change before powering off, and
make sure the card isn't write-protected or full.

**Chromatic mode turned off when I turned CTRL 2.** Since v2.30 `OFF` is on CTRL 2 (its left third) and
takes effect at once; turn CTRL 2 right (`MON` or `POL`) to turn the bank back on. CTRL 1 only picks the MIDI channel.

**A MIDI channel isn't offered in the chromatic menu.** CTRL 1 skips channels already in use: the
SP-404SX/A's own MIDI channel and the next one (it uses that for banks F–J), and channels of other
chromatic banks.

**A bank stopped being chromatic.** A bank turns off when its source pad's sample is deleted, replaced,
recorded over, or swapped away by copy / exchange. Play the pad you want and press SHIFT + TIME/BPM again.

**Chromatic notes play at the wrong octave from MIDI.** The octave setting (CTRL 3 in the menu) applies to
the pads only; over MIDI, note 60 (middle C) is always the sample's own pitch.

**SHIFT + MARK does nothing.** The mute group menu opens from the main screen only, for the last pad played.
Leave the TIME/BPM or START/END/LEVEL page first.

**REC opened sampling instead of chopping.** REC confirms a chop only while it blinks, that is when the menu's
CTRL 2 / CTRL 3 setting would change something. To re-chop at the same count, touch CTRL 3 first.

**CTRL 3 stops before `C12`, or shows `C--`.** Each slice needs about a twentieth of a second (a tenth for a mono
sample), so CTRL 3 stops at the most slices the sample has room for; `C--` means it is too short for two.

**REC doesn't blink for a new chop.** Only one sample per bank can be chopped (turn chop mode off first to chop
another), and at most three banks at once (turn one off first).

**Some pads of a chopped bank are silent.** Only the slices play while a bank is chopped; the samples on the other
pads come back when chop mode is turned off. Right after a COPY from a chopped bank, the bank is silent for about
a second while its slices are loaded again.

**Delete, exchange or copy does nothing on a slice.** Slices and the chopped sample can't be deleted, exchanged or
copied onto. Turn chop mode off first. Copying *from* a slice to an empty pad works.

**The other pads of a `POL` bank are silent.** A `POL` bank uses its other 11 pads' memory as a cache for its
source. Turn CTRL 2 to `MON` or `OFF`: about a second later they play their own samples again.

**The chop menu offers nothing on a bank.** The bank is chromatic at `POL`; chop mode and `POL` exclude each other.
Set the bank to `MON` or `OFF` first.

**A note of a `POL` bank keeps sounding.** Open the chromatic menu (SHIFT + TIME/BPM) and turn CTRL 2 to `OFF`; please open
an issue with what was playing, and on which page. Two causes of it are fixed in 3.10.

**`POL` notes play on and nothing answers any more**, neither the pads nor REC nor the menus. The card can't keep up with that many notes
two octaves up on a long stereo sample. Switch the SP-404 off and on. Play fewer notes at once or a lower octave, or use a
shorter sample or a faster card.

**A pattern's chromatic notes or slices are silent.** They play only while the bank is chromatic (or chopped).
Turn chromatic mode or chop mode back on. On an older version or stock they are always silent.

**A pattern (or a chord) loses notes when I resample it.** All 12 voices play while resampling, as in plain playback; a
further note takes the place of an older one. A stereo sample, or a panned mono one in a chord, takes two.

**EXT SOURCE was on, then resampling switched it off.** Starting resampling switches the input off. Turn EXT SOURCE on
again once the destination pad is chosen.

**PATTERN SELECT does nothing while resampling.** It works once the destination pad is chosen (its pad lit, REC blinking), and while
it records. It does nothing before that, or while sampling from the inputs.

**Settings came back at their defaults after a Backup Load.** The backup was made with 3.00 or Roland's
firmware, which leave the settings files out, or it was loaded on 3.00, which erases them. Backups saved and loaded with 3.10
keep them, the sidechain's and the drums too if `BROWSER.BIN` was in `/404NEXT` when saving.

**Pads in a mute group don't cut each other.** Both pads must show the same group (`M 1` … `M10`) in their
SHIFT + MARK menu; `OFF` is no group.

**SHIFT + START/END/LEVEL doesn't open the pan menu.** In FWD mode that combination stays Roland's BWD.
Leave FWD mode first.

**A mono pad's pan didn't change while it was playing.** A mono pad's pan applies from its next start. Stereo
pads follow the pan straight away.

**Mute groups or pans are not restored after power-off.** As with speeds: wait a second after the last change
before powering off, and make sure the card isn't write-protected or full.

**Dropouts with several fast pads.** Very high speeds read samples faster. Please open an issue with what
was playing.

## Reporting a problem

Open an issue with: SP-404SX or SP-404A, release (such as v3.21, shown at power-on with MARK held), what you did, what you expected and what happened.
