# Installing SP-404SX/A EXTRAfirmware

## What you need

- A Roland **SP-404SX** or **SP-404A** with its **AC adaptor** (don't update on batteries).
- An SD card formatted by the SP-404SX/A, with at least 2 MB free. **Back up the card first.**
- Roland's **SP-404SX System Update Version 1.07** from
  [Roland's support page](https://www.roland.com/us/support/by_product/sp-404sx/updates_drivers/39ba2f11-6740-46d0-9286-0229f3c71bf7/).
  Unzip it; you need `sp404sx_up.bin` from inside, unchanged
  (SHA-256 `be533c349cf248ed9bf7236c926b11bb58bafc7946e5314a8736391e7b71b13e`).

## 1. Make the firmware file

**Easiest: the web patcher.** Open the [web patcher](https://good-scoop-labs.github.io/sp-404sx-extrafirmware/), drop the official `sp404sx_up.bin`
onto it and click **Download sp404sx_up.bin**. The page checks the file and the result exactly like the
Python patcher, and nothing leaves your computer.

**Or with Python** (3.8 or newer, no packages): download this repository, open a terminal in its folder
and run

```
python3 patch.py path/to/sp404sx_up.bin
```

It prints

```
SP-404SX/A EXTRAfirmware v2.41 written to out/sp404sx_up.bin
SHA-256 cda27cfce5a5618bf2249c8e3dcb73a1442b263eb6b5994bec50c23620020fd5
```

Either way the file you get is named `sp404sx_up.bin` and has that SHA-256. The SP-404SX/A only installs
a file with exactly that name.

## 2. Install

1. Copy the new `sp404sx_up.bin` to the **root** of the SD card (not into a folder).
2. Power off the SP-404SX/A and insert the card.
3. Connect the AC adaptor and power on. The update starts by itself.
4. The display shows `UPd` (the dot blinks), then `Fin` after about ten seconds.
   **Never power off while it shows `UPd`.**
5. Power off, take out the card and delete `sp404sx_up.bin` from it on your computer (otherwise it
   updates again at every power-on), then put the card back in the SP-404SX/A.

## 3. Check it

Power off, then hold **MARK** while powering on: the display shows the version, **`2.41`**
(Roland's firmware shows `1.07`). You can also select a pad, press **TIME/BPM** and turn **CTRL 3**: the
display shows a BPM that changes as you turn it.

The firmware keeps its settings in `/ROLAND/SP-404SX/SMPL/` on the card, creating each file the first time you
use the feature: `VARISPD.BIN` (speeds), `CHROMA.BIN` (chromatic mode), `CHOP.BIN` (chop mode), `MUTEGRP.BIN` (mute
groups) and `PAN.BIN` (pans).

## Going back to stock or an older version

**First turn chop mode off on every chopped bank** (open the SHIFT + MARK menu on one of its slices, turn CTRL 2 to
`OFF` and press REC). While a bank is chopped, the speed, mute group and pan files hold the slices' values for its
pads; turning chop mode off puts the pads' own values back. EXTRAfirmware before v2.30 doesn't know about
`CHOP.BIN` and would play the bank's own samples with the slices' speeds, mute groups and pans. (Stock firmware
ignores all these files, but turning chop mode off first keeps the card clean for any other firmware.)
Patterns recorded with chromatic notes or chop slices on v2.40 or later play those notes silent on older versions
and stock; a `POL` bank plays as `MON` on v2.30 and earlier.

Then install Roland's original `sp404sx_up.bin` (straight from Roland's zip), or an older EXTRAfirmware file,
the same way. Your samples and patterns are not affected. `VARISPD.BIN`, `CHROMA.BIN`, `CHOP.BIN`, `MUTEGRP.BIN`
and `PAN.BIN` stay on the card; the stock firmware ignores them, and they are used again if you reinstall
EXTRAfirmware.

## SP-404A

The SP-404A is the same instrument as the SP-404SX in a different case and runs the same firmware. It
installs the same `sp404sx_up.bin` (Roland publishes the update on the SP-404SX page), and EXTRAfirmware
works on it in exactly the same way. Everything in these guides applies to both.
