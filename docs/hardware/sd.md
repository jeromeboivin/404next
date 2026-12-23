# SD card: host interface, driver and card format

What the emulator models for the SD card slot (milestone step E6), and the evidence for each part. The SH7263's
SD host interface (SDHI, 0xFFFF3000) is documented by Renesas only under NDA, so its behaviour comes from
the public TMIO drivers (Linux `tmio_mmc`, U-Boot `sh_sdhi`) and from what 1.07's driver does with it. Code:
`crates/four0four-next-machine/src/sdhi.rs` (host), `sd.rs` (card protocol), `card.rs` (card contents).

## 1.07's driver

All addresses are in the 1.07 image; names are in `symbols/1.07.sym`.

| What | Where | Notes |
|---|---|---|
| SD task | 0x0C0D43E8 | Sets the host up (0x0C0D4318), then waits on event flag 3 for card insert (bit 6) or remove (bit 7), and for read, write and erase requests |
| Card detect handler | 0x0C0D3320 | Vector 228 (SDHI3). SD_INFO1 bit 4 (insert) sets flag bit 6, bit 3 (remove) flag bit 7 |
| Access handler | 0x0C0D3360 | Vector 229 (SDHI0). SD_INFO2 errors (0x807F) → flag bit 2 (and SD_INFO2 saved); SD_INFO1.ACCESS_END → bit 4; RSPEND → bit 8; SD_INFO2.BWE → bit 16; BRE → bit 32. Each bit is cleared by writing 0 to it |
| Wait for flag bits | 0x0C0EE6E0 | Clears only the bits it waited for, so a command may finish (response and first block together) before the driver waits |
| Card init | 0x0C0D373C | CMD0, CMD8 (0x1AA), CMD55 + ACMD41 (0x40FF8000, HCS) until ready, CMD2, CMD3, CMD9 (clock divider from TRAN_SPEED, capacity from the CSD, version 1 or 2), CMD7, ACMD42, ACMD6 (4-bit), CMD16 (512), ACMD13 (64 bytes), CMD6 check then switch to high speed if function group 1 offers it |
| Block read | 0x0C0D3D30, 0x0C0D3DF4 | CMD17, or CMD18 with SD_STOP.SEC and SD_SECCNT (automatic CMD12). The CPU reads SD_BUF0 16 bits at a time; no DMA |
| Block write | 0x0C0D404C | CMD25 with SD_STOP.SEC, SD_BUF0 written by the CPU |
| Erase | 0x0C0D41B8 | CMD32, CMD33, CMD38, then polls SD_INFO2 bit 7 (DAT0) every 100 ms |
| Clock-change wait | 0x0C0D3484 | Waits up to 100 ms for SD_INFO2 bit 14 (CBSY) to clear before touching SD_CLK_CTRL |
| Host set-up | 0x0C0D4318 | SOFT_RST bit 0 set, SD_OPTION bit 15 (1-bit bus), EXT_SWAP (0xF0) bits 7 and 6, SD_INFO1_MASK = 0x0300, SD_INFO2_MASK = 0, IPR16 SDHI level 7 |

## The host model

- **Registers**: the TMIO layout (`data/sh7263-registers.tsv`), plus EXT_SWAP at 0xF0 from U-Boot's `sh_sdhi.h`.
  Any other offset in the block is an unknown access.
- **Commands finish at once**, but for a test that sets `Sdhi::latency`: each block read, and the end of each write, then comes that
  much later, as from a slow card. Writing SD_CMD runs the command on the card: the response goes to SD_RSP
  (a 48-bit response's 32-bit field in RSP0–1; an R2's bits 127:8 in bits 119:0, CRC dropped, which is how
  1.07 reads the CID and CSD) and sets SD_INFO1.RSPEND. A read sets SD_INFO2.BRE for each block, a write
  SD_INFO2.BWE, and the end of the data SD_INFO1.ACCESS_END. No answer sets SD_INFO2.RSPTO. The command type
  bits of SD_CMD are ignored: the card model knows each command's response and data.
- **Byte order**: with EXT_SWAP bit 7 set, a 16-bit read of SD_BUF0 has the first byte in its upper half, which
  a big-endian CPU stores in order. 1.07 sets it and reads the MBR and FAT correctly; the opposite order would
  not parse. Bit 6 does the same for writes.
- **Status bits**: SD_INFO1 bit 5 and 10 read 1 while a card is in the slot, bit 7 while it is writable.
  The host is never busy: SD_INFO2 bit 14 (CBSY) reads 0, bits 7 (DAT0 high) and 13 (SCLKDIVEN) read 1.
  A CBSY stuck at 1 costs 1.07 a 100 ms timeout at each clock change, which shows as a late first task.
- **Interrupts**: insert and remove (SD_INFO1 bits 3, 4, 8, 9) request vector 228 (SDHI3); the other SD_INFO1
  events and SD_INFO2 request 229 (SDHI0), each unless masked. 1.07 installs its handlers on exactly these.
- **The card is there at power-on**: a card in the slot at reset raises the insert bit, which 1.07 unmasks during
  host set-up; its handler then starts the card init. No real-world delays: insertion debounce, command and
  data timing, and busy periods are all zero.

Unknown: the VERSION register's value (1.07 never reads it; the model returns 0), SD_OPTION's and SD_CLK_CTRL's reset values (taken from TMIO), and how the real controller
paces multi-block transfers.

## The card

- **Protocol**: version 2 card, standard capacity (CSD version 1, byte addresses) up to 2 GB and SDHC (CSD
  version 2, block addresses) above. ACMD41 reports power-up done at once. CMD6 offers high speed in function
  group 1. Illegal commands get no answer.
- **Contents**: a sparse store of 512-byte sectors, so a 4 GB card costs only what is on it. Formatting follows
  the SD Association's layout: an MBR with one partition at 4 MB, FAT32 with 32 KB clusters above 2 GB, FAT16
  below. Files get the date 1980-01-01, so the same steps give the same card.
- **The SP-404's mark**: the SP-404's own formatter (0x0C0D4F78) writes an MBR with 0xFA in byte 0, the FAT
  library's name `Fugue FAT File System 2004-03-03 00:00` at byte 32 and 55 AA at the end. When the file system
  is mounted, 0x0C0E26D0 compares the MBR with that text, and the update check runs the update only if it
  matches. EXTRAfirmware's instructions say the same: copy the update file to "an SD card formatted by the
  SP-404SX/A". The emulator's cards carry the mark (`Card::formatted`); `Card::formatted_on_pc` doesn't.
  The SP-404's own partition layout and cluster size are not known yet.
- **From a folder**: `--card <dir>` makes a formatted card holding a copy of the folder, for example a copy of
  a real card, or a folder with `sp404sx_up.bin` to update from.

## What 1.07 does with a card (E6)

With a 4 GB SDHC card and nothing else on it, the card init runs at power-on, the file system is mounted (MBR,
boot sector, FSInfo, the whole FAT for the free-space count, the root directory), and the start task's card
wait finds the card on its first pass: the update check runs at 0.303 s of machine time instead of after the 3 s
wait. The Play page is set (`set_page`, slot 1) at 2.82 s.

With Roland's file as `/sp404sx_up.bin`, the updater (0x0C0F0F64) reads it, erases 9 flash sectors, programs
262,144 words (512 KB from 0x20080000) and shows FIN at 2.79 s, then loops until the power goes off. The flash
then holds the file byte for byte. Its failures show E 1 to E 6 (0x0C0F0F78), not explored yet.
