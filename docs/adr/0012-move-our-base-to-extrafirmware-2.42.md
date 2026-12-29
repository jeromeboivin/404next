# Move our base to EXTRAfirmware 2.42

[ADR 0010](0010-move-our-base-to-extrafirmware-2.41.md) took EXTRAfirmware v2.41 as our base, once. Their v2.42 fixes what our users
meet too: while recording a pattern, DEL and a held pad did not erase a chromatic key's notes or a slice's. It also shows and sets the
octave on the pattern record page. The owner asked for it. We put their changes since v2.41 onto our code, and keep every change of ours.

## Considered Options

- **Import v2.42 and move our changes onto it again,** as for v2.41: rejected. Between the two versions they changed little, and our
  code has moved much further from theirs.
- **The erase fix alone:** smaller, but an erase only reaches the octave set, so without the octave on that page one has to stop
  recording to erase another.

## Consequences

- Our fixes for notes that kept sounding stay ours: their pull request 9, which has them, is not merged in v2.42.
- Their code for it needs 644 bytes, 260 in one piece. We had 792, 160 in the largest. Their functions are cut into smaller ones, and the last large
  unused texts of Roland's image hold code now. What is left is 316 bytes in 39 pieces, 28 in the largest: the next feature in the update
  file has to free room first, or go to the card.
- The code sits elsewhere than in their release, so what they confirmed on hardware has to be confirmed on ours.
- As before, there is no commitment to follow them.
