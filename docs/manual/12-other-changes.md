# Other changes and limits

[Contents](README.md)

## Other changes from Roland's software 1.07

- **The factory test mode is removed** (technician screens), to make room. It is not used for music. Installing
  Roland's original update brings it back.
- **The version screen** (hold [MARK] at power-on) shows the 404Next version instead of `1.07`.
- Pads at their default settings (normal speed, no mute group, center pan, sidechain off) sound exactly as before.
- MIDI notes play pads while you resample.
- Turning [CTRL 3] changes the speed of the last pad on the TIME/BPM page, also in pattern mode.

## Settings saved on the card

| Setting | File |
|---|---|
| Speeds | `/ROLAND/SP-404SX/SMPL/VARISPD.BIN` |
| Chromatic banks | `/ROLAND/SP-404SX/SMPL/CHROMA.BIN` |
| Mute groups | `/ROLAND/SP-404SX/SMPL/MUTEGRP.BIN` |
| Chopped banks | `/ROLAND/SP-404SX/SMPL/CHOP.BIN` |
| Pans | `/ROLAND/SP-404SX/SMPL/PAN.BIN` |
| Sidechain | `/404NEXT/SIDECHN.BIN` |
| Drums | `/404NEXT/DRUMS.BIN` |

The settings go with the card. They are saved about a second after you change them.

## Backups

| | Version 3.00 | Version 3.10 (coming, not tried on the machine yet) |
|---|---|---|
| **Backup Save** | Leaves out all these files | Includes the first five |
| **Backup Load** | Erases the first five: speeds, chromatic banks, mute groups, chopped banks and pans go back to their defaults | Brings the first five back with the samples, at once |
| Sidechain and drums | Neither saved nor erased | Neither saved nor erased |

**NOTE:** In version 3.00, copy the whole card to a computer before a Backup Load. In both versions, copy the `404NEXT`
folder yourself to keep the sidechain settings and the drums.

**NOTE:** A backup made with version 3.00 or Roland's software holds no settings. After you load it, they are all at their
defaults.

## Limits

- Varispeed works on 12 voices, the most the sampler plays.
- With many `PTN` pads playing very fast at once, you may hear drop-outs.
- Speeds, mute groups and pans recognize a sample by its length and format. A sample replaced by another of exactly the
  same length and format keeps them.
- With a card from another unit, a newly recorded sample can very rarely take another pad's speed. Turn [CTRL 3] again.
- The sample browser shows up to 11,880 items per folder, fewer if the names are very long.

For problems, see [Troubleshooting](../../firmware/docs/TROUBLESHOOTING.md).
