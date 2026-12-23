# SoC: Renesas SH7263 with SD host interface

The SP-404SX/A main processor is a **Renesas SH7263** (SH-2A core with FPU, big-endian), in one of
the two variants that include the SD host interface (SDHI):

| Product code | IEBus | SDHI |
|---|---|---|
| R5S72631P200FP | no | **yes** |
| R5S72633P200FP | yes | **yes** |

The firmware never touches the IEBus controller (0xFFFEF000), so it cannot tell these two apart, and
the emulator doesn't need to.

Sources: Renesas *SH7263 Group User's Manual: Hardware*, R01UH0459EJ0400 Rev. 4.00 (2013), and
*SH7203 Group User's Manual: Hardware*, R01UH0458EJ0400 Rev. 4.00. These are kept locally in
`reference/renesas/`, which is gitignored. Section numbers below refer to the SH7263 manual.

Roland's *SP-404SX Service Notes* (Sep. 2009, last revised Apr. 2017), page 20, the block diagram, confirms it:
**IC4: CPU SH7263**, with crystal X1 at 16.665 MHz. The same diagram shows the rest of the main board: IC6 and IC7,
two 8 MB SDRAMs on CS3 (32-bit); IC5, a 4 MB NOR flash on CS0 (16-bit); the WSP on CS4 (`wsp.md`); the SD card slot
(CN3); and IC20, a PWM generator wired to the panel board. The firmware scan below came first and found the same
part.

## How we know

The evidence comes from a static scan of the 1.07 application image (`scripts/peripheral-fingerprint.py`;
see "Method" below). The candidates were the SH-2A FPU parts with on-chip I/O at 0xFFFC0000–0xFFFFFFFF
and no 0xE8xxxxxx peripherals: the SH7203 and the SH7263.

1. **SD card through an on-chip SD host at 0xFFFF3000.** The card driver (around 0x0C0D34C4–0x0C0D4400)
   writes SD command numbers to a 16-bit register at 0xFFFF3000: 55 (APP_CMD), then the application
   command. It also writes the argument to 0xFFFF3004/3006 and reads the response from 0xFFFF300C on.
   This layout matches the Renesas/Toshiba "TMIO" SD host (SD_CMD at +0x00, SD_ARG at +0x04/+0x06,
   SD_RSP at +0x0C, SD_INFO1/2 at +0x1C/+0x1E, their masks at +0x20/+0x22, SD_CLK_CTRL at +0x24,
   SD_SIZE at +0x26, SD_OPTION at +0x28, SOFT_RST at +0xE0). The SH7203 has nothing at 0xFFFF3000 and
   no SD pins. The SH7263 has an SDHI (section 28) and SD pins (on PF8–PF15 or PD8–PD15).
2. **The SD driver sets the SDHI interrupt priority.** It writes IPR16 = (IPR16 & 0xF0FF) | 0x0700.
   On the SH7263, IPR16 bits 11–8 are the SDHI interrupt priority (vectors 228–230, table 6.4). On the
   SH7203 those bits belong to no interrupt source.
3. **Every other on-chip register the scan found** has a name in the SH7263 register list (section 34).
   The unnamed addresses that remained all came from data tables decoded as code, which we checked by
   hand. The SH7203 explains the same set except points 1 and 2.

Renesas documents the SDHI only under NDA: section 28 of the public manual is a single page saying so.
So the emulator (E6) takes the SDHI register behaviour from public sources: the TMIO/Renesas SDHI
drivers in Linux and U-Boot, and the SD Physical Layer Simplified Specification (see `sd.md`). Each register the
firmware uses will be checked against what the firmware does with it.

## Clocks

| Clock | Value | Evidence | Confidence |
|---|---|---|---|
| Peripheral clock Pφ | **33.33 MHz** (200/6) | CMT0 runs on Pφ/8 (CMCSR0.CKS = 0) with CMCOR0 = 4166 − 1. That makes a 1.000 ms tick at 33.33 MHz; at 33.0 MHz it would be 4125. SCIF0 (MIDI) uses SCSMR = 0 and SCBRR = 32: 31,566 baud at 33.33 MHz, the usual nearest setting for 31,250 (+1.0%). | High |
| CPU clock Iφ | 33.33–200 MHz, most likely **200 MHz** | The application never writes FRQCR (0xFFFE0010), so the bootloader sets the clocks. The manual's reference setting is Iφ:Bφ:Pφ = 200:66.67:33.33. | Bounded |
| Bus clock Bφ (CKIO, SDRAM) | ≤ 66.67 MHz, most likely 66.67 MHz | Set by the bootloader, like Iφ | Bounded |

The emulator needs Pφ exactly, for timers and baud rates; it has it. Iφ only sets how many
instructions run per tick. Real-time speed (E9) should assume 200 MHz until a timing loop or the
bootloader says otherwise.

## Modules the application uses

How the emulator models INTC, CMT, MTU2, DMAC, IIC3, the flash and the latched modules, with what it leaves
out: [core.md](core.md).

"Clock-gated on" means the application clears the module's MSTP bit in STBCR2–5 (section 32, Power-Down Modes). Modules
the application uses without gating them on (SDHI, MTU2) must be left running by the bootloader. Direct
boot (E4) has to do the same.

| Module | Registers seen (base) | Use | Clock-gated on by the app |
|---|---|---|---|
| CPG | none: FRQCR is never written | clocks set by the bootloader | – |
| WDT | WTCSR, WRCSR (0xFFFE0000) | watchdog / reset | – |
| Power-down | STBCR2–5 (0xFFFE0018, 0xFFFE0408–0410) | module clock gating | – |
| INTC | PINTER (0xFFFE0808); IPR05, 06, 08, 10, 12, 13, 16 | PINT pins, DMAC, CMT, MTU2, ADC, IIC3, SCIF0, SDHI priorities | – |
| DMAC | CHCR0, CHCR1, CHCR4, CHCR5, DMAOR (0xFFFE1000) | block transfers. Channels 0 and 1 (E5): external request (DREQ, falling edge), 16-byte units, 32 per block, interrupt at the end; channel 0 reads WSP 0x30003000 into on-chip RAM 0xFFF8153C, channel 1 writes on-chip RAM 0xFFF81D3C to WSP 0x30002400 (each alternates between two buffers). The WSP paces both, one request per audio frame ([wsp.md](wsp.md)). | yes (MSTP8) |
| PFC / I/O ports | ports B, C, E, F (0xFFFE3880–3A8E) | panel: key matrix, LED chains, display and LED multiplex, one key on PB1 (E7, `panel.md`) | – |
| MTU2 | TIER_2, TSR_2, TCNT_2, TGRA_2, TSTR (0xFFFE4000, 0xFFFE4280) | channel 2: Pφ/64, cleared on TGRA, TGI2A interrupt; started about 3.2 s into boot, after the card wait (E5). The handler (0x0C0B244C) reloads TGRA with 520 five times, then 519, which averages exactly 1 ms. Each tick it adds 24 to a counter, probably a 24-ppqn sequencer clock | no: the bootloader enables it |
| ADC | ADDRA–ADDRD, ADCSR (0xFFFE5800) | multi mode on AN0–AN3 every 10 ms, ADI interrupt (vector 171): CTRL 3, CTRL 2, CTRL 1 and the supply voltage (E7, `panel.md`) | yes (MSTP32) |
| SCIF0 | SCSMR, SCBRR, SCSCR, SCFSR, SCFCR, SCFDR, SCLSR, SCEMR (0xFFFE8000) | MIDI IN only (31,566 baud, receiver and RXI0/ERI0/BRI0; the transmitter is never enabled) (E8, `midi.md`) | yes (MSTP47) |
| CMT0 | CMSTR, CMCSR0, CMCNT0, CMCOR0 (0xFFFEC000) | 1 ms system tick, interrupt level 7. The handler (0x0C0E6210) reloads CMCOR0 on every tick: 4166 twice, then 4165, a 4,166.67-count average, which is exactly 1 ms at Pφ = 33.333 MHz. | yes (MSTP42) |
| IIC3 channel 1 | ICCR1, ICCR2, ICMR, ICIER, ICSR, ICDRT (0xFFFEE400) | one device, 7-bit address 0x20, written with a 16-bit register address then data, by polling (no interrupts). Boot writes 10 bytes at register 0x0000; then registers 0x0005 and 0x0006 carry the red and blue levels of the illumination around the display: a PWM generator ([panel.md](panel.md)). | yes (MSTP56) |
| SDHI | 0xFFFF3000–0xFFFF30F0 | SD card: TMIO layout plus EXT_SWAP (0xF0); card detect on SDHI3 (228), access on SDHI0 (229), level 7; PIO through SD_BUF0, no DMA (E6, `sd.md`) | no: the bootloader enables it |
| Cache | address arrays 0xF0000000 (instruction), 0xF0800000 (operand) | cache purge | – |

Interrupts (E5): every source the application enables runs at level 7 (IPR05, 06, 08, 10, 12, 16), and IBNR.BE = 01 puts every
interrupt's registers in a register bank. The kernel's interrupt prologue and epilogue are at
0x0C0E5BCC and 0x0C0E5C9E; vector table entries point to small stubs in SDRAM that call them.

The scan saw no use of SSI, USB, SRC, LCDC, the CD-ROM decoder, RCAN or IEBus. A static scan misses
registers reached through pointers kept in objects (it misses the WSP DSP the same way), so these
modules are "not seen", not "unused". E4's access log settles this.

## Method

`scripts/peripheral-fingerprint.py` disassembles the unpacked image with binutils (`objdump -m sh2a`).
It follows constants through registers in straight-line code (`mov.l`/`mov.w` PC-relative,
`movi20`/`movi20s`, `mov #imm`, `add`) and lists each load or store whose address is known and lies
in an I/O area. Given `--registers <manual.txt>`, it names each address from a hardware manual's register list.

```sh
cargo run -p four0four-next-emu -- image unpack official/sp404sx_sys_v107/sp404sx_up.bin official/image-1.07.bin
pdftotext -layout reference/renesas/REN_r01uh0459ej0400_sh7263_MAH_20130924_1.pdf reference/renesas/sh7263.txt
scripts/peripheral-fingerprint.py official/image-1.07.bin --min 2 --registers reference/renesas/sh7263.txt
```

Its limits:
- A linear sweep also decodes data, which makes noise. Each address it reports that the manual does not
  name has to be checked in the disassembly.
- Addresses built from object fields are invisible to it (the WSP, DMA descriptors).

The runtime access log of E4 replaces this scan as the authority.
