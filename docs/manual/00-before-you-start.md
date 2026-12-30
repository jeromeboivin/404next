# Before you start

[Contents](README.md)

## Which machines

404Next runs on the **SP-404SX** and the **SP-404A**. Both behave the same way. It does not run on other models.

## Installing

You make the 404Next update file from Roland's system 1.07 file, then install it like a normal update. The steps are
in [the installation guide](../../firmware/docs/INSTALL.md).

**NOTE:** Never turn the power off while the display shows `UPd`.

## Files on the SD card

Some functions live in files on the SD card, in a folder named `404NEXT` at the top level of the card.

| File in `/404NEXT` | Gives you | Needed for |
|---|---|---|
| `BROWSER.BIN` | The [features menu](07-features-menu.md) and the [sample browser](08-sample-browser.md) | All the functions below |
| `STEPS.PLG` | [Step entry](09-step-entry.md) | Version 3.10 |
| `SIDECHN.PLG` | [Sidechain](10-sidechain.md) | Version 3.10 |
| `DRUMS.PLG` | [Drums](11-drums.md) and their [bass](15-bass.md) | Version 3.10; the bass: version 3.21 |
| `RENDER.PLG` | [Pattern render](12-pattern-render.md) | Version 3.10 |
| `TRIM.PLG` | [Loop trim](17-loop-trim.md) | Version 3.21 |
| `CONVERT.PLG` | [Drums turned into samples and a pattern](11-drums.md#turning-it-into-samples-and-a-pattern) | Version 3.20 |
| `GENERATE.PLG`, `GENDRUMS.MDL`, `GENPATS.MDL` | [Generator](14-generator.md) | Version 3.20 |

- Varispeed, chromatic mode, mute groups, chop mode, pan and live resample need no file.
- A file you leave out only takes its own function away.
- **NOTE:** The update file and **all** the `404NEXT` files must come from the same version. Files from 3.00, 3.10, 3.20 and 3.21
  do not work together. If [SHIFT] + [SUB PAD] does nothing, `BROWSER.BIN` is missing or from another version. If a function is not in the
  menu, its `.PLG` file is.

## Version 3.00 and version 3.10

In version 3.00, [SHIFT] + [SUB PAD] opens the sample browser directly, without a menu. From version 3.10 it opens the
[features menu](07-features-menu.md).

## Check your version

Hold [MARK] while you turn the power on. The display shows the version, such as `3.21`.

## Back up your card

Back up your SD card before you try a new version: copy the whole card to a computer.

**NOTE:** In version 3.00, do not rely on the sampler's own Backup Save and Backup Load: Backup Save leaves out the
404Next settings, and Backup Load erases the ones on the card. Version 3.10 and later keep them all: see
[Backups](13-other-changes.md#backups). Still copy the card to a computer before a Backup Load, in any version.

To go back to Roland's software, first turn chop mode off on every
bank (see [Chop mode](04-chop-mode.md)), then install Roland's original update file.
