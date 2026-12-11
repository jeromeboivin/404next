# Assets of the play window

- `panel.svg`: the panel as the play window shows it, laid out like the SP-404A. The back panel is on
  top, seen from behind; then the top panel; then the front edge. It was drawn for this project from
  photos of the unit; it contains no Roland artwork, and leaves out the Roland logo, the Loopmasters
  sticker and Roland's model wordmark: the wordmarks read `404NEXT`, set in Roboto Condensed.
  - Ids name what the window wires: `btn-<button>` (see `button_id` in `src/panel_art.rs`),
    `knob-*`, `digit-0`–`digit-2`, `switch-power`, `slot-sd`, `jack-*`.
  - Lit states come from the same file: the window renders it a second time with the fills
    `url(#cap)`, `url(#capdark)`, `url(#round)`, `url(#pad)` and `url(#padrim)` replaced by their
    `-lit` gradients.
  - `cargo test -p four0four-next-emu` checks that every control is in the drawing and that no two buttons
    overlap.
- `fonts/`: Roboto Condensed Regular and Bold, © 2015 Google Inc., under the Apache License 2.0
  (`fonts/LICENSE-Apache-2.0.txt`). Embedded so the drawing looks the same on every host.
