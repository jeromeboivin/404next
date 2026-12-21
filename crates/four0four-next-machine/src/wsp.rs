//! The WSP: Roland's mixing and effects DSP on CS4 (0x10000000, used uncached at 0x30000000),
//! with its own SDRAM and the audio converters behind it (`docs/hardware/wsp.md`).
//!
//! With effects switched on ([`Wsp::set_effects`]), the programs 1.07 uploads run on the core model:
//! its mixer and the effect that is on ([`crate::wsp_effects`]). Otherwise this is a stand-in that
//! does what 1.07 relies on, and mixes what it is sent with every effect bypassed.
//! - **Frame clock.** The rate comes from register 0x7E of the first core: 44.1 kHz with 1.07's
//!   setting 0x543F (48 and 96 kHz exist too). The clock starts when the rate is written.
//! - **Data requests.** Each frame, the WSP asks DMA channel 0 to read 16 bytes from it, if
//!   bit 13 of the interface word at 0x1800 is set, and channel 1 to write 16 bytes to it, if
//!   bit 14 is.
//! - **Blocks.** 1.07 moves 512-byte blocks: eight channels of 32 16-bit samples, one channel
//!   after another. Into the WSP (0x2400): four stereo buses (channels 0/1, 4/5, 2/3, 6/7), each
//!   voice on one of them. Out of the WSP (0x3000): channels 0/1 are what 1.07 records when
//!   sampling: the line input, or the mix while resampling.
//! - **Resample routing.** 1.07 starts and ends a recording by rewriting steps of the first
//!   core's program (index at 0x0C, then three 16-bit data writes at 0x0A). When the step at
//!   0x19DC gets scale bits 0 in its second halfword (0x9065: recording), the WSP records its own
//!   output if the coefficient of the step at 0x1004 is 0xFFE0, as resampling leaves it: each frame
//!   played is also captured. Line-in sampling sets that coefficient to the input level first, and
//!   the WSP records the line input, as it does when not recording.
//! - **Mix.** The four buses are summed and multiplied by [`OUTPUT_GAIN`], saturating at 16
//!   bits, so a voice at level 127 comes out at about its sample's own level. With effects on,
//!   1.07's own mixer makes the mix, which comes out one block later, and what the CPU records:
//!   the line input at the level 1.07 sets, or the mix.
//! - **Busy flags.** A write to register 0x1E of either core starts an operation that 1.07
//!   waits for (until the register reads 0); it completes at once.
//! - **Memories.** Each core's index register (0x0C) and data registers (0x08, 32-bit; 0x0A,
//!   16-bit) reach its memories: data memory, program, working RAM and tables. What is written
//!   is kept and read back ([`Memories`]); with effects on, the data words are read back as the
//!   programs leave them.
//! - **The 16-bit area's pair.** Register 0x04 takes an index into 0x380–0x3BF (less 0x380), and a
//!   32-bit write to 0x12C puts its low halfword there: how 1.07 sets the first core's levels
//!   (session 40).
//!
//! The other registers stay stand-ins on the bus.

use std::collections::VecDeque;

use crate::clock::{CPU_HZ, NEVER};
use crate::wsp_effects::{Effects, In, Played, Sent};

/// The frame rate 1.07 sets.
pub const RATE_1_07: u32 = 44_100;
/// Bytes in a block, either way.
pub const BLOCK: usize = 512;
/// Frames in a block.
pub const FRAMES: usize = 32;
/// The stand-in's gain from the buses to the output: 1.07 scales each voice by
/// level × 128 / 2¹⁷ (127/1024 at level 127), leaving room for 12 voices.
pub const OUTPUT_GAIN: i32 = 8;
/// With effects on, the gain from core 0's converter words to the output: core 0 scales the buses
/// by 43/32, so a voice comes out as loud as the stand-in plays it. The unit's converters get it
/// at 43/32, with room for six voices at full scale.
const CONVERTER_GAIN: f64 = OUTPUT_GAIN as f64 * 32.0 / 43.0;
/// Output frames kept for the host at most (ten seconds at 44.1 kHz); older ones are dropped.
const OUTPUT_LIMIT: usize = 441_000;

// Offsets in CS4 (16-bit registers, big-endian).
const BUSY_A: u32 = 0x001E;
const BUSY_A_LOW: u32 = BUSY_A + 1;
const BUSY_B: u32 = 0x021E;
const BUSY_B_LOW: u32 = BUSY_B + 1;
const RATE: u32 = 0x007E;
const RATE_LOW: u32 = RATE + 1;
const CONTROL: u32 = 0x1800;
const CONTROL_END: u32 = 0x1818;
const TO_WSP: u32 = 0x2400;
const FROM_WSP: u32 = 0x3000;
/// Data-request enables in the interface word (as a 32-bit word).
const REQUEST_FROM: u32 = 1 << 29;
const REQUEST_TO: u32 = 1 << 30;

/// Channel pairs of the four buses in a block sent to the WSP.
const BUSES: [usize; 4] = [0, 4, 2, 6];

/// The program index (16-bit) and data (16-bit, three writes per word) registers.
pub const PROG_INDEX: u32 = 0x000C;
pub const PROG_DATA: u32 = 0x000A;
/// The 32-bit data register.
pub const WORD_DATA: u32 = 0x0008;
/// The 16-bit area's index (less 0x380) and value registers (session 40).
pub const AREA_INDEX: u32 = 0x0004;
pub const AREA_VALUE: u32 = 0x012C;
/// The 16-bit area of the data memory: a halfword a word (session 2).
const AREA: u16 = 0x380;
const AREA_END: u16 = 0x3C0;
/// The second core's registers start here.
pub const CORE_1: u32 = 0x0200;
/// Indexes of the program: step n at 0x1000 + 4n, 1536 steps.
const PROGRAM: u32 = 0x1000;
const PROGRAM_END: u32 = 0x2800;
/// The step that starts a recording: 1.07 writes 0008 9065 1550 there to record, and 0008 B065
/// 4000 when the recording ends; the second halfword's scale bits tell them apart.
const ROUTE_INDEX: u32 = 0x19DC;
const SCALE_BITS: u16 = 0x6000;
/// The coefficient line-in sampling sets to the input level (0x0020 by default) before it records,
/// and the value it has otherwise, at power-on and while resampling.
const LINE_LEVEL_INDEX: u32 = 0x1007;
const LINE_OFF: u16 = 0xFFE0;

/// The CS4 offset of `a`, if `a` is in CS4 (cached or uncached).
pub fn offset(a: u32) -> Option<u32> {
    (a >> 26 & 7 == 4 && a >> 29 <= 1).then_some(a & 0x03FF_FFFF)
}

/// The core and port register of a memory port at CS4 offset `o`.
fn port(o: u32) -> Option<(usize, u32)> {
    let core = match o & !0x1FF {
        0 => 0,
        CORE_1 => 1,
        _ => return None,
    };
    let r = o & 0x1FF;
    ((WORD_DATA..PROG_INDEX + 2).contains(&r) || r == AREA_INDEX || r == AREA_VALUE)
        .then_some((core, r))
}

/// Whether the model handles the CS4 offset `o` (the rest is a stand-in).
pub fn handles(o: u32) -> bool {
    matches!(
        o,
        BUSY_A | BUSY_A_LOW | BUSY_B | BUSY_B_LOW | RATE | RATE_LOW
    ) || port(o).is_some()
        || (CONTROL..CONTROL_END).contains(&o)
        || (TO_WSP..TO_WSP + BLOCK as u32).contains(&o)
        || (FROM_WSP..FROM_WSP + BLOCK as u32).contains(&o)
}

/// Counts for the report.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Stats {
    /// Frames the clock has made.
    pub frames: u64,
    /// Blocks 1.07 sent and the WSP mixed.
    pub blocks_in: u64,
    /// Blocks 1.07 read from the WSP.
    pub blocks_out: u64,
    /// Output frames with no mixed audio to give since audio started (dropouts).
    pub underruns: u64,
    /// Line input frames taken from the host.
    pub line_in: u64,
    /// Output frames dropped because the host did not take them.
    pub dropped: u64,
}

/// One core's memories, as the CPU reaches them through the index register and the two data
/// registers. Kept, not run: the probe (`docs/plans/wsp-probe-milestone.md`) and 1.07's own
/// read-backs see what was written.
///
/// - The 32-bit register reads and writes the word at the index: data memory (0x000–0x3FF),
///   working RAM (0x3000–0x30BF) and tables (0x4000–0x47FF). 1.07 sets the index before each
///   word, so the index is left as it is.
/// - The 16-bit register reads and writes one halfword at the index, then steps the index by
///   one. A program step n is written as three halfwords from 0x1000 + 4n; its third halfword,
///   the coefficient, is also written alone at 0x1003 + 4n, so that index is the same halfword.
/// - The two registers are kept apart outside the program: nothing seen shows how they overlap.
/// - 0x380–0x3BF keeps a halfword a word, the low one written, and reads it twice (session 2). The
///   area's own pair of registers writes there too (session 40).
#[derive(Clone)]
pub struct Memories {
    words: Vec<u32>,
    halves: Vec<u16>,
    /// The index register, and where the next 16-bit access goes.
    pub index: u16,
    cursor: u16,
    /// The 16-bit area's index register (less 0x380).
    area_index: u16,
}

impl Default for Memories {
    fn default() -> Self {
        Memories {
            words: vec![0; 0x1_0000],
            halves: vec![0; 0x1_0000],
            index: 0,
            cursor: 0,
            area_index: 0,
        }
    }
}

impl Memories {
    /// The 32-bit word at `index`.
    pub fn word(&self, index: u16) -> u32 {
        self.words[index as usize]
    }

    /// Program step `n`: its three halfwords.
    pub fn step(&self, n: u16) -> [u16; 3] {
        let i = (PROGRAM + 4 * n as u32) as usize;
        [self.halves[i], self.halves[i + 1], self.halves[i + 2]]
    }

    /// Writes the word at `index` as the 32-bit register does, and returns what it holds.
    fn set_word(&mut self, index: u16, v: u32) -> u32 {
        let v = if (AREA..AREA_END).contains(&index) {
            v & 0xFFFF | v << 16
        } else {
            v
        };
        self.words[index as usize] = v;
        v
    }

    fn set_index(&mut self, v: u16) {
        self.index = v;
        self.cursor = v;
    }

    /// The halfword an index reaches (the coefficient alone is the step's third halfword).
    fn half_at(i: u16) -> usize {
        let i = i as u32;
        if (PROGRAM..PROGRAM_END).contains(&i) && i % 4 == 3 {
            (i - 1) as usize
        } else {
            i as usize
        }
    }

    fn read_half(&mut self) -> u16 {
        let v = self.halves[Self::half_at(self.cursor)];
        self.cursor = self.cursor.wrapping_add(1);
        v
    }

    fn write_half(&mut self, v: u16) {
        self.halves[Self::half_at(self.cursor)] = v;
        self.cursor = self.cursor.wrapping_add(1);
    }
}

#[derive(Clone)]
pub struct Wsp {
    /// Register 0x7E of the first core.
    rate_setting: u16,
    /// Frames per second, 0 before the rate is set.
    pub rate: u32,
    origin: u64,
    /// Frames since `origin`.
    frame: u64,
    /// The interface words at 0x1800–0x1817.
    control: [u32; 6],
    to_wsp: [u8; BLOCK],
    from_wsp: [u8; BLOCK],
    /// Mixed frames waiting for their turn: what is played, and what the CPU gets back with it.
    mixed: VecDeque<([i16; 2], [i16; 2])>,
    /// Whether a block has arrived since the clock started.
    started: bool,
    /// What the WSP played, for the host to take ([`Wsp::take_output`]).
    output: VecDeque<[i16; 2]>,
    /// Line input from the host, one frame per clock frame from `line_in_from`; silence when
    /// empty.
    line_in: VecDeque<[i16; 2]>,
    line_in_from: u64,
    /// With effects on, line input frames for core 0 to take with the next block.
    line_heard: VecDeque<[i16; 2]>,
    /// Line input frames captured, for the next block 1.07 reads.
    captured: VecDeque<[i16; 2]>,
    /// Whether the program routes the mix, not the line input, to the recording.
    pub resampling: bool,
    /// The two cores' memories.
    pub cores: [Memories; 2],
    pub stats: Stats,
    /// The two cores' programs on the core model, when effects are on.
    effects: Option<Effects>,
}

impl Default for Wsp {
    fn default() -> Self {
        Wsp::new()
    }
}

impl Wsp {
    pub fn new() -> Wsp {
        Wsp {
            rate_setting: 0,
            rate: 0,
            origin: 0,
            frame: 0,
            control: [0; 6],
            to_wsp: [0; BLOCK],
            from_wsp: [0; BLOCK],
            mixed: VecDeque::new(),
            started: false,
            output: VecDeque::new(),
            line_in: VecDeque::new(),
            line_in_from: 0,
            line_heard: VecDeque::new(),
            captured: VecDeque::new(),
            resampling: false,
            cores: Default::default(),
            stats: Stats::default(),
            effects: None,
        }
    }

    /// Switches effects on or off: on, the two cores' programs run on the core model, from their
    /// memories as they are now. Off (the default), the stand-in mixes and every effect is
    /// bypassed.
    pub fn set_effects(&mut self, on: bool) {
        if on != self.effects.is_some() {
            self.effects = on.then(|| Effects::start(&self.cores));
        }
    }

    /// Whether effects are on.
    pub fn effects(&self) -> bool {
        self.effects.is_some()
    }

    /// With effects on, a copy of the core model running core 1's effect program.
    pub fn effect_core(&self) -> Option<crate::wsp_core::Core> {
        self.effects.as_ref().map(|e| e.cores()[1].clone())
    }

    /// With effects on, a copy of the core model running core 0's mixer program.
    pub fn mixer_core(&self) -> Option<crate::wsp_core::Core> {
        self.effects.as_ref().map(|e| e.cores()[0].clone())
    }

    /// A read of `size` bytes at CS4 offset `o`, which [`handles`] accepts.
    pub fn read(&mut self, o: u32, size: u8) -> u32 {
        if let Some((core, r)) = port(o) {
            return self.port_read(core, r, size);
        }
        (0..size as u32).fold(0, |v, i| v << 8 | self.read8(o + i) as u32)
    }

    fn read8(&mut self, o: u32) -> u8 {
        match o {
            BUSY_A | BUSY_A_LOW | BUSY_B | BUSY_B_LOW => 0,
            RATE => (self.rate_setting >> 8) as u8,
            RATE_LOW => self.rate_setting as u8,
            CONTROL..CONTROL_END => {
                let i = (o - CONTROL) as usize;
                (self.control[i / 4] >> (8 * (3 - i % 4))) as u8
            }
            _ if o >= FROM_WSP => {
                let i = (o - FROM_WSP) as usize;
                if i == 0 {
                    self.next_block_from_wsp();
                }
                self.from_wsp[i]
            }
            _ => self.to_wsp[(o - TO_WSP) as usize],
        }
    }

    /// A write of `size` bytes at CS4 offset `o`, which [`handles`] accepts, at machine time
    /// `now`.
    pub fn write(&mut self, o: u32, size: u8, v: u32, now: u64) {
        if let Some((core, r)) = port(o) {
            return self.port_write(core, r, size, v);
        }
        for i in 0..size as u32 {
            self.write8(o + i, (v >> (8 * (size as u32 - 1 - i))) as u8, now);
        }
    }

    fn write8(&mut self, o: u32, v: u8, now: u64) {
        match o {
            // The operation started here completes at once.
            BUSY_A | BUSY_A_LOW | BUSY_B | BUSY_B_LOW => {}
            RATE => self.rate_setting = self.rate_setting & 0x00FF | (v as u16) << 8,
            RATE_LOW => {
                self.rate_setting = self.rate_setting & 0xFF00 | v as u16;
                self.set_rate(now);
            }
            CONTROL..CONTROL_END => {
                let i = (o - CONTROL) as usize;
                let shift = 8 * (3 - i % 4);
                let w = &mut self.control[i / 4];
                *w = *w & !(0xFF << shift) | (v as u32) << shift;
            }
            _ if o >= FROM_WSP => {}
            _ => {
                let i = (o - TO_WSP) as usize;
                self.to_wsp[i] = v;
                if i == BLOCK - 1 {
                    self.mix_block();
                }
            }
        }
    }

    /// Register 0x7E: bit 13 picks the 48 kHz family, and bit 5 clear doubles the rate
    /// (1.07's 0x0C0EED9C: 0x543F for 44.1 kHz, 0x743F for 48 kHz, 0x741F for 96 kHz).
    fn set_rate(&mut self, now: u64) {
        let s = self.rate_setting;
        let base = if s & 0x2000 != 0 { 48_000 } else { 44_100 };
        let rate = if s & 0x0020 != 0 { base } else { 2 * base };
        if rate != self.rate {
            self.rate = rate;
            self.origin = now;
            self.frame = 0;
        }
    }

    /// When the next frame starts.
    pub fn next_event(&self) -> u64 {
        if self.rate == 0 {
            NEVER
        } else {
            self.frame_time(self.frame + 1)
        }
    }

    fn frame_time(&self, frame: u64) -> u64 {
        self.origin + frame * CPU_HZ / self.rate as u64
    }

    /// Makes the next frame if it is due at `now`: plays one mixed frame, captures one line
    /// input frame, and returns the DMA channels it requests data from (bit 0: channel 0,
    /// reading from the WSP; bit 1: channel 1, writing to it).
    pub fn tick(&mut self, now: u64) -> Option<u8> {
        if self.rate == 0 || self.frame_time(self.frame + 1) > now {
            return None;
        }
        self.frame += 1;
        self.stats.frames += 1;
        let (out, returned) = match self.mixed.pop_front() {
            Some(f) => f,
            None => {
                if self.started {
                    self.stats.underruns += 1;
                }
                ([0, 0], [0, 0])
            }
        };
        if self.output.len() == OUTPUT_LIMIT {
            self.output.pop_front();
            self.stats.dropped += 1;
        }
        self.output.push_back(out);
        let input = if self.frame_time(self.frame) >= self.line_in_from {
            self.line_in.pop_front()
        } else {
            None
        };
        self.stats.line_in += input.is_some() as u64;
        let input = input.unwrap_or([0, 0]);
        self.captured.push_back(if self.effects.is_some() {
            // Core 0 gets the line input with the next block, and gives the CPU what it makes of it.
            self.line_heard.push_back(input);
            if self.line_heard.len() > FRAMES {
                self.line_heard.pop_front();
            }
            returned
        } else if self.resampling {
            returned
        } else {
            input
        });
        if self.captured.len() > 2 * FRAMES {
            self.captured.pop_front();
        }
        let c = self.control[0];
        Some((c & REQUEST_FROM != 0) as u8 | ((c & REQUEST_TO != 0) as u8) << 1)
    }

    /// A whole block has arrived: mixes its buses into frames.
    fn mix_block(&mut self) {
        self.stats.blocks_in += 1;
        self.started = true;
        let sample = |c: usize, f: usize| {
            let i = 2 * (c * FRAMES + f);
            i16::from_be_bytes([self.to_wsp[i], self.to_wsp[i + 1]]) as i32
        };
        let Some(effects) = &mut self.effects else {
            let out = |sum: i32| (sum * OUTPUT_GAIN).clamp(i16::MIN as i32, i16::MAX as i32) as i16;
            for f in 0..FRAMES {
                let side = |s: usize| out(BUSES.iter().map(|&c| sample(c + s, f)).sum());
                let frame = [side(0), side(1)];
                self.mixed.push_back((frame, frame));
            }
            return;
        };
        let sent: Box<Sent> = Box::new(std::array::from_fn(|f| In {
            bus: std::array::from_fn(|c| sample(c, f) as i16),
            line: self.line_heard.pop_front().unwrap_or([0, 0]),
        }));
        let play = |v: i32| {
            (f64::from(v) / 65536.0 * CONVERTER_GAIN)
                .round()
                .clamp(i16::MIN as f64, i16::MAX as f64) as i16
        };
        if let Some(frames) = effects.exchange(sent) {
            self.mixed.extend(frames.iter().map(
                |&Played {
                     converter,
                     returned,
                 }| { (converter.map(play), returned.map(|v| (v >> 8) as i16)) },
            ));
        }
    }

    /// 1.07 starts reading a block: fill it with the oldest captured line input.
    fn next_block_from_wsp(&mut self) {
        self.stats.blocks_out += 1;
        self.from_wsp = [0; BLOCK];
        for f in 0..FRAMES {
            let [l, r] = self.captured.pop_front().unwrap_or([0, 0]);
            self.from_wsp[2 * f..2 * f + 2].copy_from_slice(&l.to_be_bytes());
            let ri = 2 * (FRAMES + f);
            self.from_wsp[ri..ri + 2].copy_from_slice(&r.to_be_bytes());
        }
    }

    /// A read of a memory port register `r` of `core`. Other sizes and the index's low byte
    /// read the index.
    fn port_read(&mut self, core: usize, r: u32, size: u8) -> u32 {
        let m = &mut self.cores[core];
        match (r, size) {
            (WORD_DATA, 4) => match &self.effects {
                Some(e) if m.index < AREA => e.read(core, m.index),
                _ => m.words[m.index as usize],
            },
            (PROG_DATA, 2) => m.read_half() as u32,
            (AREA_INDEX, 2) => m.area_index as u32,
            _ => m.index as u32,
        }
    }

    /// A write to a memory port register `r` of `core`; other sizes are ignored. The second
    /// halfword of the first core's routing step sets the routing.
    fn port_write(&mut self, core: usize, r: u32, size: u8, v: u32) {
        let m = &mut self.cores[core];
        match (r, size) {
            (WORD_DATA, 4) => {
                let v = m.set_word(m.index, v);
                if let Some(e) = &self.effects {
                    e.word(core, m.index, v);
                }
            }
            (AREA_INDEX, 2) => m.area_index = v as u16,
            // 1.07 also writes 0x40 and 0x6000 to the index, with no value after them.
            (AREA_VALUE, 4) if m.area_index < AREA_END - AREA => {
                let index = AREA + m.area_index;
                let v = m.set_word(index, v);
                if let Some(e) = &self.effects {
                    e.word(core, index, v);
                }
            }
            (PROG_DATA, 2) => {
                let cell = Memories::half_at(m.cursor);
                if let Some(e) = &self.effects
                    && (PROGRAM as usize..PROGRAM_END as usize).contains(&cell)
                {
                    let i = cell - PROGRAM as usize;
                    e.program_half(core, i / 4, i % 4, v as u16);
                }
                m.write_half(v as u16);
                if core == 0 && cell == ROUTE_INDEX as usize + 1 {
                    let line = m.halves[Memories::half_at(LINE_LEVEL_INDEX as u16)];
                    self.resampling = v as u16 & SCALE_BITS == 0 && line == LINE_OFF;
                }
            }
            (PROG_INDEX, 2) => m.set_index(v as u16),
            _ => {}
        }
    }

    /// Queues line input frames, played into the WSP one per frame after those queued.
    pub fn line_in(&mut self, frames: impl IntoIterator<Item = [i16; 2]>) {
        self.line_in.extend(frames);
    }

    /// Queues line input frames to start no earlier than machine time `at`.
    pub fn line_in_at(&mut self, at: u64, frames: impl IntoIterator<Item = [i16; 2]>) {
        self.line_in_from = at;
        self.line_in.extend(frames);
    }

    /// Line input frames still waiting.
    pub fn line_in_pending(&self) -> usize {
        self.line_in.len()
    }

    /// Takes what the WSP has played since the last call.
    pub fn take_output(&mut self) -> Vec<[i16; 2]> {
        self.output.drain(..).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A WSP at 44.1 kHz from time 0, with both data requests on.
    fn running() -> Wsp {
        let mut w = Wsp::new();
        w.write(RATE, 2, 0x543F, 0);
        w.write(CONTROL, 4, REQUEST_FROM | REQUEST_TO, 0);
        w
    }

    #[test]
    fn the_rate_register_sets_the_frame_clock() {
        let mut w = Wsp::new();
        assert_eq!(w.next_event(), NEVER);
        assert_eq!(w.tick(1 << 40), None);
        for (setting, rate) in [(0x543F, 44_100), (0x743F, 48_000), (0x741F, 96_000)] {
            w.write(RATE, 2, setting, 1000);
            assert_eq!((w.rate, w.read(RATE, 2)), (rate, setting));
        }
        let w = running();
        // Frame k starts at k × CPU_HZ / rate cycles.
        assert_eq!(w.next_event(), CPU_HZ / 44_100);
        // 1.07 waits for register 0x1E to read 0 after starting an operation.
        let mut w = running();
        w.write(BUSY_A, 2, 0x0400, 0);
        assert_eq!(w.read(BUSY_A, 2), 0);
    }

    #[test]
    fn each_frame_requests_the_enabled_channels() {
        let mut w = running();
        let t = w.next_event();
        assert_eq!(w.tick(t - 1), None);
        assert_eq!(w.tick(t), Some(0b11));
        w.write(CONTROL, 2, REQUEST_TO >> 16, t);
        assert_eq!(w.tick(w.next_event()), Some(0b10));
        w.write(CONTROL, 4, 0, t);
        assert_eq!(w.tick(w.next_event()), Some(0));
        assert_eq!(w.stats.frames, 3);
    }

    #[test]
    fn blocks_sent_are_summed_over_the_buses_and_played_in_order() {
        let mut w = running();
        // Frame f of channel c holds c + 1 (left) or 10 × (c + 1) (right): the buses add up to
        // 1 + 5 + 3 + 7 = 16 on the left and 20 + 60 + 40 + 80 = 200 on the right.
        for c in 0..8 {
            for f in 0..FRAMES {
                let v = if c % 2 == 0 {
                    c / 2 * 2 + 1
                } else {
                    10 * (c + 1)
                };
                w.write(TO_WSP + 2 * (c * FRAMES + f) as u32, 2, v as u32, 0);
            }
        }
        assert_eq!(w.stats.blocks_in, 1);
        let t = w.next_event();
        w.tick(t);
        assert_eq!(w.take_output(), vec![[16 * 8, 200 * 8]]);
        // Loud blocks saturate; when the mixed frames run out, the output is silent and counted.
        for f in 0..FRAMES {
            w.write(TO_WSP + 2 * f as u32, 2, 0x7000, 0);
        }
        for o in (2 * FRAMES as u32..BLOCK as u32).step_by(2) {
            w.write(TO_WSP + o, 2, 0, 0);
        }
        while w.mixed.len() > FRAMES {
            w.tick(w.next_event());
        }
        w.tick(w.next_event());
        assert_eq!(w.take_output().last(), Some(&[i16::MAX, 0]));
        for _ in 0..FRAMES {
            w.tick(w.next_event());
        }
        assert_eq!(w.stats.underruns, 1);
    }

    #[test]
    fn resampling_records_what_is_played() {
        let mut w = running();
        let write = |w: &mut Wsp, index: u32, halves: &[u32]| {
            w.write(PROG_INDEX, 2, index, 0);
            for &v in halves {
                w.write(PROG_DATA, 2, v, 0);
            }
        };
        // Recording on, with the line input's coefficient at 0xFFE0: resampling.
        write(&mut w, LINE_LEVEL_INDEX, &[LINE_OFF as u32]);
        write(&mut w, ROUTE_INDEX, &[0x0008, 0x9065, 0x1550]);
        assert!(w.resampling);
        w.line_in((0..40).map(|i| [i, -i]));
        for i in 0..32 {
            w.mixed.push_back(([0, 0], [100 + i, 7]));
        }
        for f in 1..=32 {
            w.tick(w.frame_time(f));
        }
        let _ = w.read(FROM_WSP, 2);
        let left =
            |w: &Wsp, f: usize| i16::from_be_bytes([w.from_wsp[2 * f], w.from_wsp[2 * f + 1]]);
        assert_eq!((left(&w, 0), left(&w, 31)), (100, 131));
        // Recording off.
        write(&mut w, ROUTE_INDEX, &[0x0008, 0xB065, 0x4000]);
        assert!(!w.resampling);
        // Line-in sampling: the input level first, then recording on.
        write(&mut w, LINE_LEVEL_INDEX, &[0x0020]);
        write(&mut w, ROUTE_INDEX, &[0x0008, 0x9065, 0x1550]);
        assert!(!w.resampling);
        // Another step's writes leave the routing alone.
        write(&mut w, LINE_LEVEL_INDEX, &[LINE_OFF as u32]);
        write(&mut w, 0x19E0, &[0x0008, 0x9065, 0x1550]);
        assert!(!w.resampling);
    }

    #[test]
    fn each_core_keeps_what_is_written_to_its_memories() {
        let mut w = Wsp::new();
        // A data-memory word on each core, through the 32-bit register.
        for (core, v) in [(0, 0x1234_5678), (CORE_1, 0x9ABC_DEF0)] {
            w.write(core + PROG_INDEX, 2, 0x0240, 0);
            w.write(core + WORD_DATA, 4, v, 0);
        }
        assert_eq!(
            (w.cores[0].word(0x240), w.cores[1].word(0x240)),
            (0x1234_5678, 0x9ABC_DEF0)
        );
        w.write(PROG_INDEX, 2, 0x0240, 0);
        assert_eq!(w.read(WORD_DATA, 4), 0x1234_5678);
        // A step on core 1: three halfwords from 0x1000 + 4n, read back the same way.
        w.write(CORE_1 + PROG_INDEX, 2, 0x1000 + 4 * 5, 0);
        for v in [0x1111, 0x2222, 0x3333] {
            w.write(CORE_1 + PROG_DATA, 2, v, 0);
        }
        assert_eq!(w.cores[1].step(5), [0x1111, 0x2222, 0x3333]);
        assert_eq!(w.cores[0].step(5), [0, 0, 0]);
        // The coefficient alone, at 0x1003 + 4n, is the third halfword.
        w.write(CORE_1 + PROG_INDEX, 2, 0x1003 + 4 * 5, 0);
        w.write(CORE_1 + PROG_DATA, 2, 0x4444, 0);
        w.write(CORE_1 + PROG_INDEX, 2, 0x1000 + 4 * 5, 0);
        let back: Vec<u32> = (0..3).map(|_| w.read(CORE_1 + PROG_DATA, 2)).collect();
        assert_eq!(back, [0x1111, 0x2222, 0x4444]);
        // Core 1's program writes leave the routing alone.
        for core in [CORE_1, 0] {
            w.write(core + PROG_INDEX, 2, LINE_LEVEL_INDEX, 0);
            w.write(core + PROG_DATA, 2, LINE_OFF as u32, 0);
            w.write(core + PROG_INDEX, 2, ROUTE_INDEX, 0);
            for v in [0x0008, 0x9065, 0x1550] {
                w.write(core + PROG_DATA, 2, v, 0);
            }
            assert_eq!(w.resampling, core == 0);
        }
    }

    #[test]
    fn blocks_read_carry_the_line_input_on_channels_0_and_1() {
        let mut w = running();
        w.line_in((0..40).map(|i| [i, -i]));
        for _ in 0..40 {
            w.tick(w.next_event());
        }
        let block: Vec<u8> = (0..BLOCK as u32)
            .map(|o| w.read(FROM_WSP + o, 1) as u8)
            .collect();
        let at = |c: usize, f: usize| {
            i16::from_be_bytes([block[2 * (c * FRAMES + f)], block[2 * (c * FRAMES + f) + 1]])
        };
        assert_eq!((at(0, 0), at(1, 0)), (0, 0));
        assert_eq!((at(0, 31), at(1, 31)), (31, -31));
        assert!((2 * FRAMES..BLOCK / 2).all(|i| block[2 * i] == 0 && block[2 * i + 1] == 0));
        assert_eq!((w.stats.line_in, w.stats.blocks_out), (40, 1));
        // The next block starts where this one ended.
        assert_eq!(w.read(FROM_WSP, 2), 32);
    }
}
