# Assets of the play window

- `sp-404a.svg`: the SP-404A as the play window shows it. The back panel is on top, seen from
  behind; then the top panel; then the front edge. It was drawn for this project from photos of
  the unit; it contains no Roland artwork and leaves out the Roland logo and the Loopmasters
  sticker. The SP-404A wordmark is its owner's trademark, set in Roboto Condensed to resemble the
  unit.
  - Ids name what the window wires: `btn-<button>` (see `button_id` in `src/panel_art.rs`),
    `knob-*`, `digit-0`–`digit-2`, `switch-power`, `slot-sd`, `jack-*`.
  - Lit states come from the same file: the window renders it a second time with the fills
    `url(#cap)`, `url(#capdark)`, `url(#round)`, `url(#pad)` and `url(#padrim)` replaced by their
    `-lit` gradients.
  - `cargo test -p four0four-next-emu` checks that every control is in the drawing and that no two buttons
    overlap.
- `fonts/`: Roboto Condensed Regular and Bold, © 2015 Google Inc., under the Apache License 2.0
  (`fonts/LICENSE-Apache-2.0.txt`). Embedded so the drawing looks the same on every host.
