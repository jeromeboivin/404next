//! The WSP's two programs run on the core model ([`crate::wsp_core`]), on a thread of their own:
//! core 0's, 1.07's mixer, and core 1's, the effect that is on.
//!
//! - **What goes in.** Each frame, core 0 finds the block's eight channels at 0x3F0-0x3F7, a 16-bit
//!   sample in the top half of each word, and the line input at 0x2C2 and 0x2C3.
//! - **What comes out.** Core 0 stores what the converters play at 0x2C4 and 0x2C5, and what the CPU
//!   gets back at 0x3E0 and 0x3E1, 24 bits: the line input, or the mix while resampling. The dry
//!   sound resampled through it is the chip's own recording, bit for bit (session 48).
//! - **Between the two.** The cores share the ring of 64 words at 0x200 (session 43). 1.07 loads an
//!   effect in one of two places, alternating from one effect to the next (session 48): core 0 sends
//!   to both, at 0x200/0x202 and 0x204/0x206, and takes them back at 0x211/0x213 and 0x215/0x217,
//!   each times a level that ramps up for the place in use and down to 0 for the other. It scales
//!   the buses by 43/32 first, so effects that depend on level get what they get on the chip.
//! - **Keeping up with 1.07.** The model starts from the cores' memories as the emulator holds them,
//!   and every CPU write to a program, the data memory or the working RAM after that is passed on, in
//!   order with the blocks. The CPU reads core 0's and core 1's data words from the model: 1.07 polls
//!   core 0's meters at 0x240-0x243.
//! - **One block late.** A block's output is taken when the next block is sent, so the thread
//!   works while the CPU makes the next block; what comes out depends only on what went in, as the
//!   emulator's runs must.
//!
//! Not the chip: the line input's level through core 0 hasn't been compared with a recording made
//! on the unit, and the core model still guesses at fields the probe hasn't measured (`wsp_core`'s
//! list), none of which 1.07's mixer or effects use.

use std::cell::RefCell;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;

use crate::wsp::{FRAMES, Memories};
use crate::wsp_core::{Core, RAM_WORDS, WORDS};

/// One frame into core 0: the eight channels the CPU sends, and the line input.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct In {
    pub bus: [i16; 8],
    pub line: [i16; 2],
}

/// One frame as core 0 leaves it, left and right: what it gives the converters, a sample in the
/// top half, and what it gives the CPU, 24 bits.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Played {
    pub converter: [i32; 2],
    pub returned: [i32; 2],
}

/// One block as it goes into core 0.
pub type Sent = [In; FRAMES];

/// One block's frames as core 0 leaves them.
pub type Frames = [Played; FRAMES];

/// The working RAM's first index.
const RAM: u16 = 0x3000;
/// The ring of 64 data words the two cores share (session 43).
const SHARED: std::ops::Range<usize> = 0x200..0x240;
/// The words core 0 loads the line input from, left and right, and stores what the converters
/// play at.
const LINE: [usize; 2] = [0x2C2, 0x2C3];
const CONVERTER: [usize; 2] = [0x2C4, 0x2C5];

enum Job {
    /// Halfword `k` (0–2) of program step `step` of core `core`.
    Half {
        core: usize,
        step: usize,
        k: usize,
        v: u16,
    },
    /// The 32-bit word at index `index` of core `core`.
    Word {
        core: usize,
        index: u16,
        v: u32,
    },
    Block(Box<Sent>),
    /// The data word at `index` of core `core`, for the CPU.
    Read {
        core: usize,
        index: u16,
    },
    Snapshot,
}

enum Done {
    Block(Box<Frames>),
    Word(u32),
    Snapshot(Box<[Core; 2]>),
}

/// Runs both cores for one frame: core 0 first, then core 1, over the ring they share. What one
/// stores there the other loads the sample after, so the order makes no difference.
fn frame(cores: &mut [Core; 2], sent: &In) -> Played {
    let [mixer, effect] = cores;
    let top = |s: i16| (s as u16 as u32) << 16;
    mixer.bus = sent.bus.map(top);
    for (a, s) in LINE.into_iter().zip(sent.line) {
        mixer.data[a] = top(s);
    }
    mixer.run_sample();
    effect.data[SHARED].copy_from_slice(&mixer.data[SHARED]);
    effect.run_sample();
    mixer.data[SHARED].copy_from_slice(&effect.data[SHARED]);
    Played {
        converter: CONVERTER.map(|a| mixer.data[a] as i32),
        // 24 bits, signed.
        returned: mixer.returned.map(|v| (v << 8) as i32 >> 8),
    }
}

fn work(mut cores: Box<[Core; 2]>, jobs: Receiver<Job>, done: Sender<Done>) {
    while let Ok(job) = jobs.recv() {
        let reply = match job {
            Job::Half { core, step, k, v } => {
                cores[core].program[step][k] = v;
                continue;
            }
            Job::Word { core, index, v } => {
                match index {
                    i if SHARED.contains(&(i as usize)) => {
                        for c in cores.iter_mut() {
                            c.data[i as usize] = v;
                        }
                    }
                    i if (i as usize) < WORDS => cores[core].data[i as usize] = v,
                    i if (RAM..RAM + RAM_WORDS as u16).contains(&i) => {
                        cores[core].ram[(i - RAM) as usize] = v
                    }
                    _ => {}
                }
                continue;
            }
            Job::Block(sent) => {
                let mut out = Box::new([Played::default(); FRAMES]);
                for (f, s) in out.iter_mut().zip(sent.iter()) {
                    *f = frame(&mut cores, s);
                }
                Done::Block(out)
            }
            Job::Read { core, index } => Done::Word(cores[core].data[index as usize]),
            Job::Snapshot => Done::Snapshot(cores.clone()),
        };
        if done.send(reply).is_err() {
            return;
        }
    }
}

/// The thread that runs the two cores, and the block it is working on.
pub struct Effects {
    jobs: Sender<Job>,
    done: Receiver<Done>,
    /// Whether a block was sent whose output hasn't been taken.
    in_flight: bool,
    /// That output, when it was taken early (by a read or a clone).
    ready: RefCell<Option<Box<Frames>>>,
}

impl Effects {
    /// Starts the thread on the two cores' memories as they are.
    pub fn start(cores: &[Memories; 2]) -> Effects {
        Effects::spawn(Box::new([0, 1].map(|c| Core::from_memories(&cores[c]))))
    }

    fn spawn(cores: Box<[Core; 2]>) -> Effects {
        let (jobs, job_rx) = channel();
        let (done_tx, done) = channel();
        thread::Builder::new()
            .name("wsp".into())
            .spawn(move || work(cores, job_rx, done_tx))
            .expect("the WSP's thread starts");
        Effects {
            jobs,
            done,
            in_flight: false,
            ready: RefCell::new(None),
        }
    }

    fn send(&self, job: Job) {
        self.jobs.send(job).expect("the WSP's thread runs");
    }

    fn receive_block(&self) -> Box<Frames> {
        match self.done.recv().expect("the WSP's thread runs") {
            Done::Block(f) => f,
            _ => unreachable!("only a block is in flight"),
        }
    }

    /// Asks for something other than a block, after the blocks and writes sent so far.
    fn ask(&self, job: Job) -> Done {
        if self.in_flight && self.ready.borrow().is_none() {
            let f = self.receive_block();
            *self.ready.borrow_mut() = Some(f);
        }
        self.send(job);
        self.done.recv().expect("the WSP's thread runs")
    }

    /// A CPU write of halfword `k` (0–2) of program step `step` of core `core`.
    pub fn program_half(&self, core: usize, step: usize, k: usize, v: u16) {
        self.send(Job::Half { core, step, k, v });
    }

    /// A CPU write of the 32-bit word at `index` of core `core`.
    pub fn word(&self, core: usize, index: u16, v: u32) {
        self.send(Job::Word { core, index, v });
    }

    /// A CPU read of the data word at `index` (below 0x400) of core `core`, as the programs left
    /// it after the blocks and writes sent so far.
    pub fn read(&self, core: usize, index: u16) -> u32 {
        match self.ask(Job::Read { core, index }) {
            Done::Word(v) => v,
            _ => unreachable!("no block is in flight now"),
        }
    }

    /// Copies of the two cores as they stand after the blocks and writes sent so far.
    pub fn cores(&self) -> Box<[Core; 2]> {
        match self.ask(Job::Snapshot) {
            Done::Snapshot(c) => c,
            _ => unreachable!("no block is in flight now"),
        }
    }

    /// Sends a block and returns what came of the block before, if one was sent.
    pub fn exchange(&mut self, sent: Box<Sent>) -> Option<Box<Frames>> {
        self.send(Job::Block(sent));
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
        let copy = Effects::spawn(self.cores());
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

    const END: [u16; 3] = [0xC000, 0x0C00, 0];

    fn load(a: u16) -> [u16; 3] {
        [0, 4 << 10 | a, 0x4000]
    }

    /// X x 1.0 into the result.
    const UNITY: [u16; 3] = [0, 0x8000 | 1 << 13 | 0x2F0, 0x4000];

    fn store(a: u16) -> [u16; 3] {
        [0, 1 << 10 | a, 0x4000]
    }

    /// Copies each word to the one beside it: load X, X x 1.0, store the result.
    fn copies(words: &[(u16, u16)]) -> Core {
        let mut c = Core::new();
        let steps = words
            .iter()
            .flat_map(|&(from, to)| [load(from), UNITY, store(to)])
            .chain([END]);
        for (n, s) in steps.enumerate() {
            c.program[n] = s;
        }
        c
    }

    /// Core 0 sending the first bus to core 1 at 0x200 and 0x202 and giving the converters what
    /// comes back at 0x211 and 0x213, and the CPU the line input; core 1 passing its input on.
    fn there_and_back() -> Box<[Core; 2]> {
        Box::new([
            copies(&[
                (0x3F0, 0x200),
                (0x3F1, 0x202),
                (0x211, 0x2C4),
                (0x213, 0x2C5),
                (0x2C2, 0x3E0),
                (0x2C3, 0x3E1),
            ]),
            copies(&[(0x201, 0x210), (0x203, 0x212)]),
        ])
    }

    fn block(left: i16, right: i16) -> Box<Sent> {
        let mut bus = [0; 8];
        (bus[0], bus[1]) = (left, right);
        Box::new(
            [In {
                bus,
                line: [left, 0],
            }; FRAMES],
        )
    }

    #[test]
    fn a_block_goes_through_both_cores_and_comes_back_one_block_later() {
        let mut e = Effects::spawn(there_and_back());
        assert!(e.exchange(block(1000, -2000)).is_none());
        let out = e.exchange(block(0, 0)).unwrap();
        // One sample from core 0 to core 1 and one back.
        assert_eq!(out[1].converter, [0, 0]);
        assert_eq!(out[2].converter, [1000 << 16, -2000 << 16]);
        // The CPU gets 24 bits: here the low ones of the word.
        assert_eq!(out[0].returned, [(1000 << 24) >> 8, 0]);
        let out = e.exchange(block(0, 0)).unwrap();
        assert_eq!(out[1].converter, [1000 << 16, -2000 << 16]);
        assert_eq!(out[2].converter, [0, 0]);
    }

    #[test]
    fn writes_reach_the_cores_in_order_with_the_blocks() {
        let mut e = Effects::spawn(there_and_back());
        e.exchange(block(1000, 1000));
        // Core 1's left output now comes from 0x2F8, set by the CPU.
        e.program_half(1, 0, 1, 4 << 10 | 0x2F8);
        e.word(1, 0x2F8, 0x0010_0000);
        assert_eq!((e.read(1, 0x2F8), e.read(0, 0x2F8)), (0x0010_0000, 0));
        let out = e.exchange(block(1000, 1000)).unwrap();
        assert_eq!(out[31].converter, [1000 << 16; 2]);
        let out = e.exchange(block(0, 0)).unwrap();
        assert_eq!(out[31].converter, [16 << 16, 1000 << 16]);
        // What the programs store is read back.
        assert_eq!(e.read(0, 0x2C4), 16 << 16);
    }

    #[test]
    fn a_copy_carries_on_as_the_original_does() {
        let mut a = Effects::spawn(there_and_back());
        a.exchange(block(3000, 0));
        let mut b = a.clone();
        for e in [&mut a, &mut b] {
            assert_eq!(
                e.exchange(block(0, 500)).unwrap()[2].converter,
                [3000 << 16, 0]
            );
        }
        assert_eq!(a.exchange(block(0, 0)), b.exchange(block(0, 0)));
    }
}
