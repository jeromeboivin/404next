//! MIDI for the emulated MIDI IN: message helpers and a Standard MIDI File reader that turns a
//! file into timed bytes for SCIF0.
//!
//! The reader takes formats 0 and 1 (format 2's tracks are played together too), metrical and
//! SMPTE time division, tempo changes, running status, and SysEx (F0 events go out with their
//! F0; F7 "escape" events go out as they are). Meta events other than tempo are skipped. Times are
//! in microseconds from the start of the file.

use crate::bus::SystemBus;
use crate::clock::CPU_HZ;

pub const CLOCK: u8 = 0xF8;
pub const START: u8 = 0xFA;
pub const CONTINUE: u8 = 0xFB;
pub const STOP: u8 = 0xFC;

/// Note on, `channel` 1–16.
pub fn note_on(channel: u8, note: u8, velocity: u8) -> [u8; 3] {
    [0x90 | (channel - 1) & 15, note & 0x7F, velocity & 0x7F]
}

/// Note off, `channel` 1–16.
pub fn note_off(channel: u8, note: u8) -> [u8; 3] {
    [0x80 | (channel - 1) & 15, note & 0x7F, 0]
}

/// Machine time (Iφ cycles) for `micros` microseconds.
pub fn micros_to_cycles(micros: u64) -> u64 {
    (u128::from(micros) * u128::from(CPU_HZ) / 1_000_000) as u64
}

/// Queues `events` for MIDI IN, the file's start at machine time `start`.
pub fn schedule(bus: &mut SystemBus, events: &[Event], start: u64) {
    for e in events {
        bus.midi_in_at(start + micros_to_cycles(e.at), &e.bytes);
    }
}

/// One message from a file, `at` microseconds from its start.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Event {
    pub at: u64,
    pub bytes: Vec<u8>,
}

/// Reads a Standard MIDI File into its messages, in time order.
pub fn read_file(data: &[u8]) -> Result<Vec<Event>, String> {
    let mut r = Reader { data, pos: 0 };
    if r.take(4)? != b"MThd" {
        return Err("not a Standard MIDI File (no MThd)".into());
    }
    let len = r.u32()? as usize;
    let header = r.take(len)?;
    if header.len() < 6 {
        return Err("MThd is too short".into());
    }
    let tracks = u16::from_be_bytes([header[2], header[3]]);
    let division = u16::from_be_bytes([header[4], header[5]]);

    // Every track's events with their tick, and the tempo map (tick, µs per quarter note).
    let mut events: Vec<(u64, usize, Vec<u8>)> = Vec::new();
    let mut tempos: Vec<(u64, u64)> = Vec::new();
    let mut order = 0;
    for _ in 0..tracks {
        if r.pos >= r.data.len() {
            break;
        }
        let id = r.take(4)?;
        let len = r.u32()? as usize;
        let chunk = r.take(len)?;
        if id != b"MTrk" {
            continue;
        }
        read_track(chunk, &mut |tick, msg| match msg {
            Msg::Bytes(b) => {
                events.push((tick, order, b));
                order += 1;
            }
            Msg::Tempo(t) => tempos.push((tick, t)),
        })?;
    }
    events.sort_by_key(|&(tick, order, _)| (tick, order));
    tempos.sort_by_key(|&(tick, _)| tick);

    let to_micros = |tick: u64| -> u64 {
        if division & 0x8000 != 0 {
            // SMPTE: frames per second × ticks per frame.
            let fps = u64::from(256 - (division >> 8)).max(1);
            let per_frame = u64::from(division & 0xFF).max(1);
            return tick * 1_000_000 / (fps * per_frame);
        }
        let ppq = u64::from(division).max(1);
        let (mut micros, mut last_tick, mut tempo) = (0u64, 0u64, 500_000u64);
        for &(t, us) in tempos.iter().take_while(|&&(t, _)| t <= tick) {
            micros += (t - last_tick) * tempo / ppq;
            last_tick = t;
            tempo = us;
        }
        micros + (tick - last_tick) * tempo / ppq
    };
    Ok(events
        .into_iter()
        .map(|(tick, _, bytes)| Event {
            at: to_micros(tick),
            bytes,
        })
        .collect())
}

enum Msg {
    Bytes(Vec<u8>),
    Tempo(u64),
}

fn read_track(chunk: &[u8], emit: &mut dyn FnMut(u64, Msg)) -> Result<(), String> {
    let mut r = Reader {
        data: chunk,
        pos: 0,
    };
    let mut tick = 0u64;
    let mut status = 0u8;
    while r.pos < chunk.len() {
        tick += u64::from(r.varlen()?);
        let mut first = r.byte()?;
        match first {
            0xFF => {
                let kind = r.byte()?;
                let len = r.varlen()? as usize;
                let body = r.take(len)?;
                if kind == 0x2F {
                    break;
                }
                if kind == 0x51 && len == 3 {
                    emit(
                        tick,
                        Msg::Tempo(
                            u64::from(body[0]) << 16 | u64::from(body[1]) << 8 | u64::from(body[2]),
                        ),
                    );
                }
            }
            0xF0 | 0xF7 => {
                let len = r.varlen()? as usize;
                let mut b = Vec::with_capacity(len + 1);
                if first == 0xF0 {
                    b.push(0xF0);
                }
                b.extend_from_slice(r.take(len)?);
                emit(tick, Msg::Bytes(b));
            }
            0xF1..=0xFE => {
                // System common and real-time messages (not standard in a file, but seen): no
                // running status, a fixed length.
                let data = match first {
                    0xF2 => 2,
                    0xF1 | 0xF3 => 1,
                    _ => 0,
                };
                let mut b = vec![first];
                b.extend_from_slice(r.take(data)?);
                emit(tick, Msg::Bytes(b));
            }
            _ => {
                let mut b = Vec::with_capacity(3);
                if first & 0x80 != 0 {
                    status = first;
                    b.push(first);
                    first = r.byte()?;
                } else if status == 0 {
                    return Err(format!(
                        "running status with no status at track byte {}",
                        r.pos
                    ));
                } else {
                    b.push(status);
                }
                b.push(first);
                if !matches!(status & 0xF0, 0xC0 | 0xD0) {
                    b.push(r.byte()?);
                }
                emit(tick, Msg::Bytes(b));
            }
        }
    }
    Ok(())
}

struct Reader<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], String> {
        let end = self.pos.checked_add(n).filter(|&e| e <= self.data.len());
        let end = end.ok_or_else(|| format!("the file ends early (byte {})", self.pos))?;
        let s = &self.data[self.pos..end];
        self.pos = end;
        Ok(s)
    }

    fn byte(&mut self) -> Result<u8, String> {
        Ok(self.take(1)?[0])
    }

    fn u32(&mut self) -> Result<u32, String> {
        let b = self.take(4)?;
        Ok(u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
    }

    fn varlen(&mut self) -> Result<u32, String> {
        let mut v = 0u32;
        for _ in 0..4 {
            let b = self.byte()?;
            v = v << 7 | u32::from(b & 0x7F);
            if b & 0x80 == 0 {
                return Ok(v);
            }
        }
        Err(format!(
            "a variable-length number is too long (byte {})",
            self.pos
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn smf(division: u16, tracks: &[&[u8]]) -> Vec<u8> {
        let mut f = b"MThd".to_vec();
        f.extend_from_slice(&6u32.to_be_bytes());
        f.extend_from_slice(&1u16.to_be_bytes());
        f.extend_from_slice(&(tracks.len() as u16).to_be_bytes());
        f.extend_from_slice(&division.to_be_bytes());
        for t in tracks {
            f.extend_from_slice(b"MTrk");
            f.extend_from_slice(&(t.len() as u32).to_be_bytes());
            f.extend_from_slice(t);
        }
        f
    }

    #[test]
    fn reads_notes_running_status_and_tempo() {
        // 96 ticks a quarter note; tempo 120 BPM, then 60 BPM after one beat.
        let conductor: &[u8] = &[
            0x00, 0xFF, 0x51, 3, 0x07, 0xA1, 0x20, // 500,000 µs
            0x60, 0xFF, 0x51, 3, 0x0F, 0x42, 0x40, // 1,000,000 µs at tick 96
            0x00, 0xFF, 0x2F, 0,
        ];
        let notes: &[u8] = &[
            0x00, 0x90, 47, 100, // note on at 0
            0x60, 47, 0, // running status at tick 96
            0x60, 0xC0, 5, // program change at tick 192 (two bytes)
            0x00, 0xF0, 2, 0x7E, 0xF7, // SysEx
            0x00, 0xFF, 0x2F, 0,
        ];
        let ev = read_file(&smf(96, &[conductor, notes])).unwrap();
        let got: Vec<_> = ev.iter().map(|e| (e.at, e.bytes.as_slice())).collect();
        assert_eq!(
            got,
            [
                (0, &[0x90, 47, 100][..]),
                (500_000, &[0x90, 47, 0][..]),
                (1_500_000, &[0xC0, 5][..]),
                (1_500_000, &[0xF0, 0x7E, 0xF7][..]),
            ]
        );
    }

    #[test]
    fn smpte_division_and_errors() {
        // 25 fps, 40 ticks a frame: one tick is a millisecond.
        let t: &[u8] = &[0x83, 0x60, 0xF8, 0x00, 0xFF, 0x2F, 0];
        let ev = read_file(&smf(0xE728, &[t])).unwrap();
        assert_eq!(
            ev,
            [Event {
                at: 480_000,
                bytes: vec![0xF8]
            }]
        );
        assert!(read_file(b"RIFF").is_err());
        assert!(
            read_file(&smf(96, &[&[0x00, 47, 0]])).is_err(),
            "running status with none"
        );
        assert!(read_file(&smf(96, &[&[0x00, 0x90]])).is_err(), "truncated");
    }

    #[test]
    fn helpers() {
        assert_eq!(note_on(1, 47, 100), [0x90, 47, 100]);
        assert_eq!(note_off(16, 60), [0x8F, 60, 0]);
        assert_eq!(micros_to_cycles(1_000_000), CPU_HZ);
    }
}
