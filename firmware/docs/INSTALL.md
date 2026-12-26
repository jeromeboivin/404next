# Installing 404Next

> The update file and the files in `/404NEXT` must be of the same version: those of 3.00 and 3.10 don't work together.

404Next is custom firmware for the Roland SP-404SX and SP-404A. It is not made or endorsed by Roland.

## What you need

- A Roland **SP-404SX** or **SP-404A** with its **AC adaptor** (don't update on batteries).
- An SD card formatted by the SP-404SX/A, with at least 2 MB free. **Back up the card first.**
- Roland's **SP-404SX System Update Version 1.07** from
  [Roland's support page](https://www.roland.com/us/support/by_product/sp-404sx/updates_drivers/39ba2f11-6740-46d0-9286-0229f3c71bf7/).
  Unzip it; you need `sp404sx_up.bin` from inside, unchanged
  (SHA-256 `be533c349cf248ed9bf7236c926b11bb58bafc7946e5314a8736391e7b71b13e`).

## 1. Make the firmware file

**Easiest: the web patcher.** Open the [web patcher](https://jeromeboivin.github.io/404next/), drop the official `sp404sx_up.bin`
onto it and click **Download sp404sx_up.bin**. The page checks the file and the result exactly like the
Python patcher, and nothing leaves your computer.

**Or with Python** (3.8 or newer, no packages): download this release's source, open a terminal in its `firmware` folder
and run

```
python3 patch.py path/to/sp404sx_up.bin
```

It prints

```
404Next v3.10 written to out/sp404sx_up.bin
SHA-256 0d782a37092566ca6c4e1f7f8388b6233c2f6c8bed782571619de096e164b627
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

Power off, then hold **MARK** while powering on: the display shows the version, **`3.10`**
(Roland's firmware shows `1.07`). You can also select a pad, press **TIME/BPM** and turn **CTRL 3**: the
display shows a BPM that changes as you turn it.

The firmware keeps its settings in `/ROLAND/SP-404SX/SMPL/` on the card, creating each file the first time you
use the feature: `VARISPD.BIN` (speeds), `CHROMA.BIN` (chromatic mode), `CHOP.BIN` (chop mode), `MUTEGRP.BIN` (mute
groups), `PAN.BIN` (pans) and `SIDECHN.BIN` (the sidechain). The drums keep theirs in `/404NEXT/DRUMS.BIN`.

## 4. Add the files on the card

The features of the [menu](USER_GUIDE.md#the-features-menu) are files of their own on the card, so the update file stays the size it was:

| File | Gives you | SHA-256 in 3.10 |
|---|---|---|
| `BROWSER.BIN` | The menu and the sample browser. The others need it | `be90e192c2b1a14e439a02860e83772cbaf249b22666c8ea4521ef24b74efa20` |
| `STEPS.PLG` | Step entry | `b0d4f7f2775268f59b140d964493759639224f575b437f04a38585164a0a0c84` |
| `SIDECHN.PLG` | The sidechain | `99553cfd69838dec7506acbcac317870e3aaf62a2048c210acb429d31d43ee92` |
| `DRUMS.PLG` | The drums | `492c6b2410ff0e8845cf1cb9a84a0da9eb4909029808156ddc7cb0050737a181` |
| `RENDER.PLG` | The pattern render | `16453533db5e38e5afe9cfd3f1b25293b71b8add289b42407f04aad1b919bca6` |

**All of them must be of the same version as the update file.** Copy the update file, `BROWSER.BIN` and **every** `.PLG` together, each
time you change version.

1. Download these files from the [release page](https://github.com/jeromeboivin/404next/releases), of the same version
   as your update file. (3.00 has `BROWSER.BIN` only, with the SHA-256 `e2db8683308b52f2b02a1fdf036278aa0ef0ee3fc953275b8aca52fd796131b7`.)
2. On your computer, make a folder named `404NEXT` at the root of the card and copy them into it, over any that are there:
   `/404NEXT/BROWSER.BIN` and so on. Do this on every card you use. One left out takes only its feature away.
3. Put your WAV and AIFF files in folders inside a `LIBRARY` folder at the root of the card, such as
   `/LIBRARY/DRUMS/`.

On the SP-404SX/A, press **SHIFT + SUB PAD** (FUNC + SUB PAD on the SP-404SX) on the main screen: the display shows
`Lib` and REC blinks. Press **REC**: `F 1`, and the pads show your folders. See the [user guide](USER_GUIDE.md#sample-browser). Without `BROWSER.BIN`,
SHIFT + SUB PAD does nothing.

Files that don't go together do no harm, but they are ignored:

| What you see | What it means |
|---|---|
| SHIFT + SUB PAD does nothing, the display stays at `---` | `BROWSER.BIN` is missing, or not of the update file's version |
| The menu opens, but a feature isn't in it | Its `.PLG` is missing, or not of `BROWSER.BIN`'s version |

Without a matching `BROWSER.BIN` a Backup Save also leaves the sidechain and the drums out.

## Coming from 3.00

1. Copy the whole card to a computer.
2. Install the 3.10 update file (section 2).
3. Copy 3.10's `BROWSER.BIN`, over 3.00's, and all the `.PLG` files into `/404NEXT` (section 4).

Your samples, patterns, settings and library stay as they are. SHIFT + SUB PAD now opens a menu: turn CTRL 1 to `Lib` and press REC for
the browser.

**Copy the card before a Backup Load, always.** It deletes all the samples and patterns on the card, then brings the backup's back. A
backup made with 3.00 holds no settings: they go back to their defaults.

## Going back to 3.00

1. Turn chop mode off on every chopped bank (below).
2. Install 3.00's update file the same way: `sp404sx_up.bin` with the SHA-256 `49642c1c92e6d146dd0e5b0179ede40a3b93255fc1eff999f7ac48faa124cad4`,
   made by the [`patch.py` of 3.00](https://github.com/jeromeboivin/404next/tree/v3.00/firmware).
3. Put 3.00's `BROWSER.BIN` back in `/404NEXT`: 3.00 ignores 3.10's. The `.PLG` files may stay, 3.00 doesn't read them.

On 3.00, a `POL` bank plays as `MON`, chromatic notes and slices in patterns are silent, and a Backup Load erases the settings on the card.

## Going back to stock or an older version

**First turn chop mode off on every chopped bank** (open the SHIFT + MARK menu on one of its slices, turn CTRL 2 to
`OFF` and press REC). While a bank is chopped, the speed, mute group and pan files hold the slices' values for its
pads; turning chop mode off puts the pads' own values back. EXTRAfirmware before v2.30 doesn't know about
`CHOP.BIN` and would play the bank's own samples with the slices' speeds, mute groups and pans. (Stock firmware
ignores all these files, but turning chop mode off first keeps the card clean for any other firmware.)
Patterns recorded with chromatic notes or chop slices on v2.40 or later play those notes silent on older versions
and stock; a `POL` bank plays as `MON` on v2.30 and earlier.

Then install Roland's original `sp404sx_up.bin` (straight from Roland's zip), or an EXTRAfirmware file,
the same way. Your samples and patterns are not affected. `VARISPD.BIN`, `CHROMA.BIN`, `CHOP.BIN`, `MUTEGRP.BIN`
and `PAN.BIN` stay on the card, and so do `/404NEXT` and `/LIBRARY`; the stock firmware ignores them, and they are
used again if you reinstall 404Next.

## SP-404A

The SP-404A is the same instrument as the SP-404SX in a different case and runs the same firmware. It
installs the same `sp404sx_up.bin` (Roland publishes the update on the SP-404SX page), and 404Next
works on it in exactly the same way. Everything in these guides applies to both.
