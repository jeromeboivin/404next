# 14. Generator

[Contents](README.md)

> **New in 3.20.** Its first functions passed a test on one SP-404A. Redoing one pattern and the three knobs
> have only been tried there briefly, by hand.

Makes new sounds and patterns for the [drums](11-drums.md), on the sampler itself. You try them, and nothing changes
until you press [REC]. What you keep becomes the drums' own sounds and patterns.

The card needs `BROWSER.BIN`, `DRUMS.PLG`, `GENERATE.PLG`, `GENDRUMS.MDL` and `GENPATS.MDL` in `/404NEXT`.

## Opening it

1. Open the [drums](11-drums.md#opening-it).
2. Press **[MARK]**. The display shows `Lod` for a moment, then the pattern. [MARK] is lit.

   ![The generator](images/generator-page.png)

[CANCEL] goes back to the drums, as they were at the last [REC].

## Making

| Do this | To |
|---|---|
| Press **[SELECT]** and let go | Make 12 new patterns, for the sounds there are |
| **[SHIFT] + [SELECT]** | Make 8 new sounds, then 12 patterns for them |
| Press a key | Make a new sound there |
| Press **[MARK]** | Make only the pattern you hear again, in the style of the other 11 |

The display shows `GEn` while it works, less than a second. If the drums play, they go on with what is new.

![New patterns: REC blinks, as they are not kept yet](images/generator-made.png)

- The patterns play keys 1 to 8. Keys 9 to 16 get new sounds only when you press them.
- [MARK] shows `Set` if you have not made patterns yet: press [SELECT] first.

## Listening

| Do this | To |
|---|---|
| **[SUB PAD]** | Play, and stop |
| Hold **[SELECT]** + a key from 1 to 12 | Hear another pattern |

Some patterns follow each other: they play one after the other, and the display moves with them. Hold [SELECT] to see
which: their keys are lit.

## The three knobs

| Knob | Display | Does |
|---|---|---|
| **[CTRL 1]** | `bd`, `Sd`... | The type of sound for the last key you pressed. Its light blinks. Press the key again to make one |
| **[CTRL 2]** | `d 0` to `100` | Daring. In the middle: as usual. Left: safe. Right: wild. For what you make next |
| **[CTRL 3]** | `H 0` to `100` | Hits. Left takes some away, right adds more, at once, in all 12 patterns. The middle gives them back as they were made |

![CTRL 3: fewer hits](images/generator-hits.png)

The knobs' settings stay until you turn the power off.

| Display | Type | Display | Type | Display | Type |
|---|---|---|---|---|---|
| `bd` | Kick | `toM` | Tom | `SYn` | Synth |
| `Sd` | Snare | `PEr` | Percussion | `bLP` | Blip |
| `CLP` | Clap | `bEL` | Cowbell | `2AP` | Zap |
| `CH` | Closed hat | `SHA` | Shaker | `EFF` | Effect |
| `oH` | Open hat | `bAS` | Bass | `FU2` | Fuzz |
| `CY` | Cymbal | | | `rEU` | Reverse |

## Keeping

- **[REC]** blinks while something is not kept. Press it: the display shows `don`.
- It replaces the drums' patterns 1 to 12 and the sounds you made. **Patterns 13 to 16 never change**: copy a pattern there
  to protect it.
- **[DEL]** takes the last [REC] back, even after you turned the power off. The display shows `Und`.

**NOTE:** Only the last [REC] can be taken back.

## Good to know

- To put a kept pattern on pads, see [Turning it into samples and a pattern](11-drums.md#turning-it-into-samples-and-a-pattern).
- A sound can come out very quiet now and then. Press its key again.

| Display | Means |
|---|---|
| `Err` | One of the two `.MDL` files is missing or damaged |
| `FUL` | There isn't enough memory, or room on the card |
| `EJC` | The card is missing |
