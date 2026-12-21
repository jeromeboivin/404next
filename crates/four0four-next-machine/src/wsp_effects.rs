//! Effects on the mix: core 1's effect program run on the WSP core model ([`crate::wsp_core`]),
//! on a thread of its own, over the bus 1.07 sends through the effect.
//!
//! - **The send.** With an effect on, 1.07 puts the voices on the block's channels 0/1 instead of
//!   4/5 (seen with each of the five effects). Those frames go into the effect's input words, one
//!   sample of the program runs, and the output words come back in their place.
//! - **Input and output words** (found with `wsp-run`): 1.07 loads an effect in one of two places,
//!   alternating from one effect to the next (session 48). In the second, where Filter+Drive is
//!   at start-up, a program reads 0x205/0x207 and stores 0x214/0x216; in the first it reads
//!   0x201/0x203 and stores 0x210/0x212. A frame goes in as its 16-bit sample in the top half of the word, and comes out
//!   as the top half. These are in the small ring the two cores share (session 43): core 0
//!   stores a sample at 0x204 for core 1 to load at 0x205 the sample after, and loads what core 1
//!   stored at 0x214 at 0x215. So a frame is written at the input words before its sample, and
//!   the output is read after it one word up, where core 0 would load it.
//! - **The send's gain.** Core 1 gets the bus × 43/32, and its output comes back × 32/43
//!   against the dry sound. Core 0's program scales each bus it reads by 0x0AC0 at scale ×16
//!   (43/32) before anything else, and it passes the return at ×1 (its level at 0x387, × 2),
//!   while the dry sound keeps the 43/32, which the emulator's output gain takes back. Linear
//!   effects can't show it; those that depend on level do: without it COMP, OVERDRIVE, FUZZ,
//!   DISTORTION, FILTER+DRIVE and RADIO TUNING came out 1.4 to 2.6 dB loud, with 1.07's programs
//!   the same on the chip and in the emulator (session 52). With it they match the chip's
//!   resamples within 0.2 dB in every band (sessions 48, 50, 51). The levels core 0 gates the
//!   send and dry sound by (0x388, 0x389) are 0x4000 and 0 for every effect.
//! - **Keeping up with 1.07.** The model starts from core 1's memories as the emulator holds them,
//!   and every CPU write to core 1's program, data memory or working RAM after that is passed on, in
//!   order with the blocks. CPU reads still see the emulator's memories: what the program itself
//!   stores isn't read back.
//! - **No DC.** Filter+Drive, which is also the program core 1 runs with no effect on, puts out
//!   an offset with silence in (0.002 of full scale at 1.07's stored settings, nearly 0 with CTRL 3
//!   fully right), which the mixer's gain would turn into clipping. The unit's outputs are AC-coupled, so the
//!   return goes through a high-pass at 5 Hz, as through a coupling capacitor. The chip's program
//!   makes the same offset (session 39: within 16 in the 32-bit word).
//! - **One block late.** A block's output is taken when the next block is sent, so the thread
//!   works while the CPU makes the next block; what comes out depends only on what went in, as the
//!   emulator's runs must.
//!
//! Not the chip: the routing through core 0 isn't modelled (the frame core 0 would store goes
//! in the sample it is loaded, not the one before), and the core model still guesses at
//! fields the probe hasn't measured (`wsp_core`'s list).

use std::cell::RefCell;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;

use crate::wsp::{FRAMES, Memories};
use crate::wsp_core::{Core, RAM_WORDS, WORDS};

/// One block's frames on one stereo bus.
pub type Frames = [[i16; 2]; FRAMES];

/// The working RAM's first index.
const RAM: u16 = 0x3000;
/// What core 1 gets of the bus against the dry sound, and the reverse of what its return gets:
/// core 0's 0x0AC0 at scale ×16 (see the module's notes).
const SEND_GAIN: f64 = 43.0 / 32.0;
/// The DC blocker's pole: a high-pass at 5 Hz at 44.1 kHz.
const POLE: f64 = 1.0 - std::f64::consts::TAU * 5.0 / 44_100.0;

enum Job {
    /// Halfword `k` (0–2) of program step `step`.
    Half {
        step: usize,
        k: usize,
        v: u16,
    },
    /// The 32-bit word at index `index`.
    Word {
        index: u16,
        v: u32,
    },
    Block(Box<Frames>),
    Snapshot,
}

enum Done {
    Block(Box<Frames>),
    Snapshot(Box<Engine>),
}

/// What the thread keeps: the core, its input and output words, and the DC blocker's last input
/// and output per channel.
#[derive(Clone)]
struct Engine {
    core: Core,
    io: Option<([u16; 2], [u16; 2])>,
    blocker: [(f64, f64); 2],
}

/// The effect's input words and the words core 0 loads its output from (one up from where it is
/// stored), by where 1.07 loaded the program: the second place's store their output at 0x214
/// (session 48: each of the 34 effects stores at 0x214/0x216 or at 0x210/0x212).
fn ports(core: &Core) -> ([u16; 2], [u16; 2]) {
    let second = core
        .program
        .iter()
        .any(|&[_, hw1, _]| (1..=3).contains(&(hw1 >> 10 & 7)) && hw1 & 0x3FF == 0x214);
    if second {
        ([0x205, 0x207], [0x215, 0x217])
    } else {
        ([0x201, 0x203], [0x211, 0x213])
    }
}

/// The effect's input word for a frame's sample: the sample in the top half, × SEND_GAIN,
/// saturated.
fn send(sample: i16) -> u32 {
    (((sample as i64) << 16) * 43 / 32).clamp(i32::MIN as i64, i32::MAX as i64) as i32 as u32
}

fn work(mut e: Engine, jobs: Receiver<Job>, done: Sender<Done>) {
    while let Ok(job) = jobs.recv() {
        let reply = match job {
            Job::Half { step, k, v } => {
                e.core.program[step][k] = v;
                e.io = None;
                continue;
            }
            Job::Word { index, v } => {
                match index {
                    i if (i as usize) < WORDS => e.core.data[i as usize] = v,
                    i if (RAM..RAM + RAM_WORDS as u16).contains(&i) => {
                        e.core.ram[(i - RAM) as usize] = v
                    }
                    _ => {}
                }
                continue;
            }
            Job::Block(mut frames) => {
                let (input, output) = *e.io.get_or_insert_with(|| ports(&e.core));
                for f in frames.iter_mut() {
                    for c in 0..2 {
                        e.core.write(input[c], send(f[c]));
                    }
                    e.core.run_sample();
                    for c in 0..2 {
                        let x = (e.core.read(output[c]) as i32) as f64 / 65536.0 / SEND_GAIN;
                        let (x1, y1) = e.blocker[c];
                        let y = x - x1 + POLE * y1;
                        e.blocker[c] = (x, y);
                        f[c] = y.round().clamp(i16::MIN as f64, i16::MAX as f64) as i16;
                    }
                }
                Done::Block(frames)
            }
            Job::Snapshot => Done::Snapshot(Box::new(e.clone())),
        };
        if done.send(reply).is_err() {
            return;
        }
    }
}

/// The effects thread, and the block it is working on.
pub struct Effects {
    jobs: Sender<Job>,
    done: Receiver<Done>,
    /// Whether a block was sent whose output hasn't been taken.
    in_flight: bool,
    /// That output, when it was taken early (by a clone).
    ready: RefCell<Option<Box<Frames>>>,
}

impl Effects {
    /// Starts the thread on core 1's memories as they are.
    pub fn start(core_1: &Memories) -> Effects {
        Effects::spawn(Core::from_memories(core_1))
    }

    fn spawn(core: Core) -> Effects {
        Effects::spawn_engine(Engine {
            core,
            io: None,
            blocker: [(0.0, 0.0); 2],
        })
    }

    fn spawn_engine(engine: Engine) -> Effects {
        let (jobs, job_rx) = channel();
        let (done_tx, done) = channel();
        thread::Builder::new()
            .name("wsp effects".into())
            .spawn(move || work(engine, job_rx, done_tx))
            .expect("the effects thread starts");
        Effects {
            jobs,
            done,
            in_flight: false,
            ready: RefCell::new(None),
        }
    }

    fn send(&self, job: Job) {
        self.jobs.send(job).expect("the effects thread runs");
    }

    fn receive(&self) -> Done {
        self.done.recv().expect("the effects thread runs")
    }

    fn receive_block(&self) -> Box<Frames> {
        match self.receive() {
            Done::Block(f) => f,
            Done::Snapshot(_) => unreachable!("a snapshot is taken at once"),
        }
    }

    /// A CPU write of halfword `k` (0–2) of program step `step`.
    pub fn program_half(&self, step: usize, k: usize, v: u16) {
        self.send(Job::Half { step, k, v });
    }

    /// A CPU write of the 32-bit word at `index`.
    pub fn word(&self, index: u16, v: u32) {
        self.send(Job::Word { index, v });
    }

    /// A copy of the core as it stands after the blocks and writes sent so far.
    pub fn core(&self) -> Core {
        if self.in_flight && self.ready.borrow().is_none() {
            let f = self.receive_block();
            *self.ready.borrow_mut() = Some(f);
        }
        self.send(Job::Snapshot);
        match self.receive() {
            Done::Snapshot(e) => e.core,
            Done::Block(_) => unreachable!("no block is in flight now"),
        }
    }

    /// Sends a block of the effect's send and returns the effect's output for the block before,
    /// if one was sent.
    pub fn exchange(&mut self, send: Box<Frames>) -> Option<Box<Frames>> {
        self.send(Job::Block(send));
        let before = self.in_flight.then(|| {
            self.ready
                .get_mut()
                .take()
                .unwrap_or_else(|| self.receive_block())
        });
        self.in_flight = true;
        before
    }
}

/// A copy with its own thread, from the same model state and with the same block in flight.
impl Clone for Effects {
    fn clone(&self) -> Effects {
        if self.in_flight && self.ready.borrow().is_none() {
            let f = self.receive_block();
            *self.ready.borrow_mut() = Some(f);
        }
        self.send(Job::Snapshot);
        let engine = match self.receive() {
            Done::Snapshot(e) => e,
            Done::Block(_) => unreachable!("no block is in flight now"),
        };
        let copy = Effects::spawn_engine(*engine);
        Effects {
            in_flight: self.in_flight,
            ready: RefCell::new(self.ready.borrow().clone()),
            ..copy
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A program that copies 0x201 to 0x210 and 0x203 to 0x212: load X, X × 1.0 into the result,
    /// store the result (as it stood before the step).
    fn pass_through() -> Core {
        let load = |a: u16| [0, 4 << 10 | a, 0x4000];
        let unity = [0, 0x8000 | 1 << 13 | 0x2F0, 0x4000];
        let store = |a: u16| [0, 1 << 10 | a, 0x4000];
        let mut c = Core::new();
        let steps = [
            load(0x201),
            unity,
            store(0x210),
            load(0x203),
            unity,
            store(0x212),
            [0xC000, 0x0C00, 0],
        ];
        c.program[..steps.len()].copy_from_slice(&steps);
        c
    }

    fn block(f: [i16; 2]) -> Box<Frames> {
        Box::new([f; FRAMES])
    }

    #[test]
    fn a_block_comes_back_through_the_effect_one_block_later() {
        let mut e = Effects::spawn(pass_through());
        assert!(e.exchange(block([1000, -2000])).is_none());
        let out = e.exchange(block([0, 0])).unwrap();
        // The DC blocker passes the step and lets it fall by 0.07% a sample.
        assert_eq!(out[0], [1000, -2000]);
        assert_eq!(out[31], [978, -1956]);
    }

    #[test]
    fn writes_reach_the_model_in_order_with_the_blocks() {
        let mut e = Effects::spawn(pass_through());
        e.exchange(block([1000, 1000]));
        // A load of 0x205 makes the program Filter+Drive's: its input then goes in at 0x205 and
        // 0x207, and its output, stored at 0x214 and 0x216, is read at 0x215 and 0x217 after the
        // sample. The left channel now loads 0x2F8 (16 in the top half), the right one 0x207.
        e.program_half(10, 1, 4 << 10 | 0x205);
        e.program_half(0, 1, 4 << 10 | 0x2F8);
        e.program_half(2, 1, 1 << 10 | 0x214);
        e.program_half(3, 1, 4 << 10 | 0x207);
        e.program_half(5, 1, 1 << 10 | 0x216);
        e.word(0x2F8, 0x0010_0000);
        let out = e.exchange(block([0, 0])).unwrap();
        assert_eq!(out[0], [1000, 1000]);
        // Both channels had the same history; now the left one reads 0x2F8's 16, which comes back
        // × 32/43, and the right one the input's 0.
        let out = e.exchange(block([0, 0])).unwrap();
        assert_eq!(out[0][0] - out[0][1], 12);
    }

    #[test]
    fn a_copy_carries_on_as_the_original_does() {
        let mut a = Effects::spawn(pass_through());
        a.exchange(block([3000, 0]));
        let mut b = a.clone();
        for e in [&mut a, &mut b] {
            assert_eq!(e.exchange(block([0, 500])).unwrap()[0], [3000, 0]);
        }
        assert_eq!(a.exchange(block([0, 0])), b.exchange(block([0, 0])));
    }
}
