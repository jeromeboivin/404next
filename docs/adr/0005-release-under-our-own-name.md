# Release under our own name, 404Next, not Roland's product names

The first release of the fork needed a name. The working name, "SP-404SX Plus", builds on Roland's product name.
The SP-404A owner's manual says Roland is Roland Corporation's trademark and that the product names in it belong to
their owners. So our own names avoid "SP-404" and "Roland": the project and the firmware are **404Next**, the GitHub
repository `404next`, the crates `four0four-next-*` (Rust package names can't start with a digit), and the card
folder for the browser `/404NEXT`. The first release is v3.00, apart from EXTRAfirmware's 2.x line and Roland's 1.xx.

Saying which machines it runs on stays: "custom firmware for the Roland SP-404SX and SP-404A", with a note that
these are Roland's trademarks, used only for that, and that Roland is not involved. Names the firmware has to use
stay as they are: Roland's update file `sp404sx_up.bin` and its card folder `/ROLAND/SP-404SX/`. We also stopped
releasing under upstream's name, EXTRAfirmware, which we keep only to credit it. This is not legal advice we were
given; it is the cautious reading of the manual.

## Considered Options

- **Keep "SP-404SX Plus":** no renaming work. Rejected: it uses Roland's product name as our brand.
- **Remove every mention of the SP-404:** rejected: owners couldn't tell which machine the firmware is for, and
  Roland's file and folder names are needed to work at all.

## Consequences

- The emulator's command is `four0four-next-emu`. Its windows are titled 404Next, and its panel art (laid out like the
  SP-404A, which it emulates) shows a `404NEXT` wordmark instead of Roland's model name.
- The card folder for the browser's file is `/404NEXT`, so the loader and the browser's scripts use that path.
- The web patcher moves to this repository's GitHub Pages (`firmware/docs`, published by a manual workflow).
