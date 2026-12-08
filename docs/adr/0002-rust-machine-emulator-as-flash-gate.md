# A Rust emulator of the whole SP-404SX/A is the gate before flashing hardware

The only development unit is an SP-404A that will not be opened. A patched firmware that faults before the stock card updater runs cannot be recovered. EXTRAfirmware relies on host tests and staged flashing on a unit its maintainer can afford to risk; we cannot. We therefore build, in Rust and in this repository, an emulator of the whole machine: SH-2A CPU, memory map, panel (pads, buttons, LEDs, 7-segment display), SD card, and audio. The audio DSPs are emulated by a stand-in, not by their instruction set: it accepts the effect programs the firmware uploads, answers what boot needs, and mixes the sample voices dry, with every effect bypassed. A virtual panel (egui) is built from the start. It runs stock and patched update images. A build is flashed only after it reaches the card updater in emulation and passes scripted sample-browser sessions there.

## Considered Options

- **Host tests only (EXTRAfirmware's approach):** rejected, because the residual brick risk falls on our only unit.
- **Buy a spare unit:** not chosen as the main safeguard.
- **Emulator limited to the boot check:** rejected. We want to script and hear browser sessions too, including preview.

## Consequences

- The emulator, including audio, is completed before work on the sample browser begins.
- Undocumented peripherals and the effects DSP's microcode now sit on the critical path for the audio stage.
- The emulator models what the SX image expects, so it cannot prove that the SP-404A hardware matches the SX.
