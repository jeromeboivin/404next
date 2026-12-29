# Fork EXTRAfirmware and extend the stock firmware instead of writing a Rust replacement

The project began as a "pure Rust open-source replacement firmware" for the SP-404SX/A. We instead fork EXTRAfirmware (github.com/good-scoop-labs/sp-404sx-extrafirmware, MIT, C) and add our features as extensions patched into Roland's stock 1.07 update file. We decided this because:

- upstream rustc and LLVM cannot target the SH-2A CPU, and no one has demonstrated Rust on SH-2A;
- the effects DSP runs undocumented microcode that a replacement would have to reproduce;
- the stock card updater lives inside the application, so a broken replacement cannot be recovered from the SD card;
- the first feature we want (choosing and loading samples on the device) only needs the CPU and Roland's file system code.

## Considered Options

- **Full Rust replacement:** rejected for the reasons above. (2026-12-23: we now plan to replace Roland's code in C,
  part by part, see [ADR 0011](0011-replace-rolands-code-part-by-part.md).)
- **Contribute directly to EXTRAfirmware:** not chosen. This is a hard fork: we take the code once and diverge freely, with no commitment to merge upstream changes. (2026-12-23: we move our base to their v2.41, once, see [ADR 0010](0010-move-our-base-to-extrafirmware-2.41.md); there is still no commitment to follow them. 2026-12-30: v2.42 too, see [ADR 0012](0012-move-our-base-to-extrafirmware-2.42.md).)
- **Independent patcher written from scratch:** rejected, as it would duplicate tested work on the image format, hooks and code space.

## Consequences

- On-device code is C and SH assembly.
- We distribute only our own code and the patcher, never Roland's binary.
- We are tied to firmware 1.07.
