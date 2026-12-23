# 10. Sidechain

[Contents](README.md)

> **Coming in 3.01.** Not in a released version yet. It works in the emulator but **has not been tried on the machine**.

One or more **key** pads turn the other pads down while they sound, and let them come back as they fade. This gives the
"pumping" of a kick under a loop. You choose pads, not buses.

The card needs `BROWSER.BIN` and `SIDECHN.PLG` in `/404NEXT`.

## Opening it

1. Press **[SHIFT] + [SUB PAD]**, turn [CTRL 1] to `SdC` and press [REC].

   ![Choose SdC](images/sidechain-menu.png)

2. The display shows `S.oF` (off) or `S.on`.

   ![Sidechain off](images/sidechain-off.png)

## Choosing each pad's role

Press a pad to change its role: **target**, then **key**, then **left alone**, then target again.

| Light | Role |
|---|---|
| Off | **Target**: turned down by the keys (every pad at first) |
| On | **Key**: turns the targets down |
| Blinking | **Left alone**: neither |

![Pad 1 is a key](images/sidechain-key.png)

![Pad 3 is left alone](images/sidechain-alone.png)

On this screen the pads set roles and make no sound. Patterns and MIDI still play. Choose other banks with the bank
buttons.

## Turning it on

Press **[REC]**. Lit means on.

![Sidechain on](images/sidechain-on.png)

## The settings

Each value shows for a second as you turn its knob.

| Knob | Setting | Range |
|---|---|---|
| [CTRL 1] | **Threshold**: how loud the key must be. Higher reacts to quieter keys. | 0 to 255 |
| [CTRL 2] | **Ratio**: how far the targets go down | 0 to 255 (255: silent) |
| [CTRL 3] | **Release**: how fast the targets come back | 0 to 255 (10 ms to 2.5 s) |
| [SHIFT] + [CTRL 3] | **Gain**: makes the targets louder | 0.0 to 6.0 dB |

![Threshold](images/sidechain-threshold.png)

![Ratio](images/sidechain-ratio.png)

![Release](images/sidechain-release.png)

![Gain](images/sidechain-gain.png)

> **NOTE: leave Gain at 0.0.** In the emulator, any higher value makes the target pads silent. This looks like a fault
> in the software. It has not been tried on the machine.

**MEMO:** To start, try threshold about 150, ratio about 60 and release about 150 with a kick on a key pad. A release
that fits the tempo gives the classic pump.

While the targets are turned down, the display shows by how many dB.

![The targets are 30 dB down](images/sidechain-ducking.png)

## Good to know

- The settings and roles are saved on the card.
- **NOTE:** After power-on, the sidechain starts only once you have opened the features menu.
- It works before the effects: the tail of a delay or reverb is not turned down.
- The line input cannot be a key or a target.
- Resampling records the effect of the sidechain.
