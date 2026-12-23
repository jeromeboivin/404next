# Core: time, boot, interrupts, timers, DMA, I²C and flash

The on-chip modules and the flash that every other device relies on. For each: what 1.07 does with it (the
evidence), what the emulator models, and what it leaves out. [soc.md](soc.md) lists the registers 1.07 uses
and [memory-map.md](memory-map.md) where they are. The section numbers are the SH7263 hardware manual's.

## Machine time

**Model** (`clock.rs`): time counts CPU clock cycles from power-on, with Iφ = 200 MHz and Pφ = Iφ / 6 =
33.33 MHz. Each instruction costs one cycle. Devices work out their state from the time when the CPU reads or
writes them, and tell the bus when they next change on their own. The machine services them at that moment,
and checks for an interrupt before each instruction. While the CPU sleeps, time jumps to the next device
event.

**Evidence**: Pφ is exact. It comes from two settings that give round numbers only at 33.33 MHz: CMT0's 1 ms tick
and SCIF0's MIDI baud rate (soc.md, "Clocks"). Iφ is bounded at 33.33–200 MHz, because the bootloader sets it and
the application never reads it. 200 MHz is the manual's reference setting. The board's crystal: the service notes'
block diagram gives X1 at 16.665 MHz, so Pφ is twice the crystal and 200 MHz would be 12 times it.

**Not modelled**: cycle counts. The real CPU's timing depends on the cache and the bus. The emulator promises
a fixed, repeatable order of instructions and device events, not cycle accuracy: the trace hash covers
interrupts too, and the same inputs give the same hash (`tests/boot.rs`).

## Boot: standing in for Roland's bootloader

We don't have the bootloader (NOR flash 0x20000000–0x2007FFFF is not in the update file), so `Machine::boot`
does what the application needs it to have done:
- It checks the update file stored at 0x20080000 and unpacks its image into SDRAM at 0x0C080000. With
  `direct_boot`, the update file is put there first, as the updater writes it, and the rest of the flash is
  erased.
- It leaves MTU2 and SDHI0 clocked: STBCR3.MSTP35 and MSTP34 are cleared. 1.07 uses both modules without
  ever enabling their clocks, so the bootloader must leave them running.
- It starts the CPU at the image's reset vector, with its stack pointer and IMASK = 15.

**Evidence**: 1.07 sets SR, SP and VBR itself, and never reads FRQCR or the BSC/SDRAM registers. Those stay at
their reset values. A wrong guess here would show as a hang, not a crash. Every gate run reaches the Play page
with no unknown access, through an update that 1.07 flashes itself and a power cycle into the flashed
firmware.

**Unknown**: what the real bootloader does with a damaged update file. Here it is an error.

## Configuration modules: latches

BSC, CPG, power-down (STBCR2–5), PFC and cache control hold what is written, and start at the reset values in
section 34. Writes to the cache address arrays (0xF0000000, 0xF0800000) are accepted, and nothing is cached.

**Evidence**: 1.07 only configures these modules. It never writes FRQCR, so the clocks are the bootloader's.
STBCR bits gate clocks on, and the emulator's modules run whatever STBCR says. Cache purges change nothing
for an emulator that caches no data.

**Not modelled**: the watchdog (WDT). 1.07 has WTCSR and WRCSR in its code (soc.md), but no run in the gate
or the tests touches them: every run would stop at an unknown access if one did.

## INTC: interrupts (section 6)

**What 1.07 does**: it sets every source it uses to level 7 (IPR05, 06, 08, 10, 12, 13, 16), and sets
IBNR.BE = 01 so that every interrupt saves its registers in a register bank. Vector table entries point to
small stubs in SDRAM that call the kernel's prologue (0x0C0E5BCC) and epilogue (0x0C0E5C9E).

**Model** (`intc.rs`): devices raise requests by vector number. The INTC gives each request the level of its
IPR field. It picks the highest level, and ties go to the lower vector: that is the manual's default order,
and also the order inside an IPR field. IBNR and IBCR decide whether the CPU banks the registers. The sources,
vectors and IPR fields come from tables 6.3 and 6.4. Table 6.4 gives TCI4V the wrong IPR11 field, and the
emulator follows table 6.3.

**Not modelled**: the IRQ and PINT pins and NMI, since nothing on this board is known to drive them. 1.07
writes PINTER, but no run has needed a pin interrupt.

**Tests**: `intc.rs` (sources and fields, choosing by level then vector, banking modes).

## CMT: the 1 ms system tick (section 12)

**What 1.07 does**: channel 0 counts Pφ/8 with an interrupt at level 7. Its handler (0x0C0E6210) reloads
CMCOR0 on every tick: 4166 twice, then 4165. That averages 4,166.67 counts, exactly 1 ms at 33.333 MHz. This is
the kernel's tick.

**Model** (`cmt.rs`): both channels, at Pφ/8, /32, /128 or /512. Counters are worked out from the time, so a
channel only does work when it is read or written, or when its next compare match is due.

**Tests**: `cmt.rs` (a 1 ms tick; stopping clears the counter) and `tests/boot.rs` (the timer wakes a
sleeping CPU; in 1.07's card wait, the 1 ms task runs 95–105 times in each 100 ms task delay).

## MTU2: the second 1 ms timer (section 11)

**What 1.07 does**: channel 2 counts Pφ/64 and is cleared on TGRA, with the TGI2A interrupt. It starts about
3.2 s into boot, after the card wait. Its handler (0x0C0B244C) reloads TGRA with 520 five times, then 519,
which averages exactly 1 ms. Each tick it adds 24 to a counter, probably a 24-ppqn sequencer clock.

**Model** (`mtu2.rs`): channels 0–4. Counting on the internal clocks, compare matches against TGRA–TGRD
(flags and interrupts), clearing on a compare match, overflow, start and stop. The compare-match flag is set
on the count that *leaves* TGRA, as the counter clears. A first model set it on reaching TGRA. Then 1.07's
handler, by writing TGRA = 519 while TCNT still read 520, made the counter miss the match and wrap: one tick
in 126 ms instead of one per ms.

**Not modelled**: external clocks (the counter stands still), input capture, buffer operation, synchronous
clearing, phase counting, complementary PWM and pin output. Their registers hold what is written.

**Tests**: `mtu2.rs` (overflow; other registers) and `tests/boot.rs` (once 1.07 starts it at about 3.2 s,
one TGI2A interrupt per ms).

## DMAC (section 10)

**What 1.07 does**: channels 0 and 1 move the audio between on-chip RAM and the WSP. They run on external
requests (DREQ, falling edge), 16-byte units, 32 per block, with an interrupt at the end of each block. The
WSP paces both: one request per audio frame ([wsp.md](wsp.md)).

**Model** (`dmac.rs`): all eight channels. The DMAC holds the registers and decides when a channel may move
data, and the bus does the moving, through the same address map as the CPU. Auto-request channels move
their whole count as soon as they are enabled. External-request channels move one unit per DREQ, which the
WSP model asserts.

**Not modelled**: peripheral requests (DMARS) and the reload function. 1.07 uses neither.

**Tests**: `dmac.rs` (registers and auto request; external requests wait for DREQ) and `tests/audio.rs` (the
audio path, end to end).

## IIC3: one I²C device (section 15)

**What 1.07 does**: channel 1 only, master mode, by polling (no interrupts). It writes to one device, 7-bit
address 0x20: a 16-bit register address, then data. Boot writes 10 bytes at register 0x0000. Later, register
0x0005 counts down from 0xFE: the red light fading. The device is the PWM generator of the illumination around
the display ([panel.md](panel.md)).

**Model** (`iic3.rs`): master mode, four channels. Bytes go out or come in at once, and every byte is
acknowledged. Nothing answers, so received bytes are 0xFF, as on an idle bus. Each transfer between a
start and a stop condition is kept in a log, which the run report prints. Writes to 0x20 on channel 1 also set
the illumination (`illum.rs`).

**Evidence**: before this model, 1.07 waited forever on ICSR at 0x0C0AEE00 (E4). With it, boot goes on. 1.07
never reads the device back, so what the device would answer is not known.

**Tests**: `iic3.rs` (master transmit; interrupt requests).

## NOR flash on CS0

**What 1.07 does**: it reads the geometry through a CFI query (0x0C0D21AC: 0x98 at word 0x55, then the
erase-region table at words 0x2C–0x34). It programs and erases with the AMD/Spansion 16-bit command set:
unlock 0xAA at word 0x555 and 0x55 at word 0x2AA, then 0xA0 to program, 0x80/0x30 to erase a sector, and
0xF0 to reset. It checks the update file stored at 0x20080000 with its 16-bit sum (0x0C0EFE88).

**Model** (`flash.rs`): 4 MB, 16-bit, with that command set and CFI. It reports 64 uniform 64 KB sectors,
which fits everything 1.07 touches: the bootloader's 512 KB, the application at 0x80000, and data in the top
three 64 KB sectors. Program and erase complete at once. A status read afterwards returns the array data,
which both the DQ7 data-polling and the DQ6 toggle algorithms take as "done".

**Unknown**: the real part and its sector layout. 1.07 adapts to whatever CFI reports.

**Evidence**: the gate's update check. With the stock file on the card, 1.07 flashes it (262,144 words
programmed, 9 sectors erased), the flash then holds the stock file, and a power cycle boots it.

**Tests**: `flash.rs` (the CFI geometry; program and erase; autoselect and reset) and the gate (checks 3–5).

## Stand-ins

These hold what is written so that 1.07 can get past them. Their accesses go in the access log, marked as
stand-ins, and never stop a run:
- SCIF channels 1–3: unused on this board;
- the WSP's registers beyond its audio path: programs, tables and effect settings ([wsp.md](wsp.md)).

Every other unmodelled register or area is an *unknown access*, which stops a run (or is latched and logged
with `--latch`). No gate run, test or script meets one.
