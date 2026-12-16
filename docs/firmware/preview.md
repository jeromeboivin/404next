# Preview: playing a file that isn't on a pad (1.07)

How the sample browser plays a library file without using a pad. Step B5 of
[the sample browser plan](../plans/sample-browser-milestone.md). Names are in `symbols/1.07.sym`; the audio path
is described in [`docs/hardware/wsp.md`](../hardware/wsp.md).

## Why not a voice

1.07's 12 voices play pads only. A voice is started for a pad, reads the pad's settings and its preloaded head
(a buffer for each of the 120 pads), then streams the rest of the pad's file through a feeder object made for the
pad's format. There is no spare pad, and no way to point a voice at another file without changing the pad.
Library files also come in formats pads never hold (other rates, 24 bits). So preview doesn't use a voice.

## Where it joins the audio

Each audio block, the DMA end handler of channel 1 (`audio_out_block`) calls a function through a pointer in
on-chip RAM, at 0xFFF80F94, with the voices' state and 32 frames. 1.07 sets that pointer to `mixer` (0x0C093000)
when the audio starts, from a two-word table at 0x0C0F6524. Another table, at 0x0C0F651C, puts another function
there; the browser never touches the pointer unless it holds `mixer`.

`mixer` adds up the 12 voices into the block of the stream object at 0x0C17931C: the block's address is the
object's word at +4 plus 1024 times its byte at +0. The block holds 8 channels of 32 16-bit samples, one channel
after another. The four stereo buses are channels 0/1, 4/5, 2/3 and 6/7; the mixer picks each voice's bus from
a word of the voice's state (0 to 3). Each voice is added as sample × level × gain >> 17, which is
(sample × 127) >> 10 at a pad's default level 127.

## What the browser does

- **The hook.** While a preview plays, the pointer holds `pv_stub`, in `BROWSER.BIN`. It saves MACH and MACL (the
  interrupted code expects them kept), calls `mixer` with the same arguments, then adds the preview's next 32
  frames to channels 0 and 1 of the block `mixer` just wrote, saturating. When the preview ends or stops, the
  pointer goes back to `mixer`.
- **The ring.** 16,384 stereo frames (370 ms) taken from Roland's `malloc` at the first preview, given back when
  the browser closes. The audio interrupt reads it; the browser's 100 ms tick fills it.
- **The tick** opens the file (under lock 14), reads its header up to the audio, and keeps the ring full: it
  reads the file 8 KB at a time, takes the top 16 bits of each sample, makes mono into both sides, brings the rate
  to 44.1 kHz by linear interpolation, and scales by 127/1024 as `mixer` does for a pad at level 127. At 44.1 kHz
  the samples go through unchanged, so a 16-bit file previews exactly as the same sound plays from a pad.
- **Formats.** WAV (PCM, including WAVE_FORMAT_EXTENSIBLE) and AIFF (and AIFC `NONE` or `sowt`), 8, 16, 24 or
  32 bits, 1 or 2 channels, 1 kHz to 192 kHz. Anything else shows `UnS`, as does a file whose content doesn't match
  its extension (the load refuses those too).
- **Stopping.** The UI task clears a flag the interrupt checks, so the sound stops at the next block; the tick
  then closes the file and puts the pointer back. A preview plays only from a folder's files, and CANCEL goes from
  there to the folders through the tick, so the file is always closed before the browser can close.

## Not known yet

- **Which bus is dry on the real unit.** The preview goes on bus 0/1, where 1.07 puts a voice whose bus is 0.
  With an effect on, 1.07 moves the voices to bus 0/1, and the emulator (effects on) sends that bus through the
  effect, preview included; only the SP-404SX/A can show whether the real effect colours the preview.
- **Card speed.** A 48 kHz 24-bit stereo file needs about 290 KB/s from the card, read once every 100 ms in the
  background task, while pads stream too. The emulator's card is instant.
