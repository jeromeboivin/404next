//! What the SP-404 plays, to the host's default audio output (through cpal: ALSA on Linux,
//! CoreAudio on macOS, WASAPI on Windows).
//!
//! The window hands over the WSP's frames once per frame of its own; they are brought to the
//! device's rate (linear interpolation) and wait in a queue that the device's thread drains.
//!
//! The emulator runs close to real time, in bursts of one window frame, so the queue keeps a
//! cushion: the device starts playing once [`CUSHION`] of sound waits, and when the emulator
//! falls behind and the queue runs dry, it plays silence until the cushion is back. Without
//! it, every short hold-up would cut a few milliseconds out of the sound, and many small cuts
//! sound like distortion; with it, falling behind gives a few clean pauses. A queue longer than
//! [`MAX_LATENCY`] loses its oldest frames, so the sound never lags far behind the panel.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, SampleFormat, SizedSample, Stream, StreamConfig};

/// The most audio kept waiting for the device, in seconds.
const MAX_LATENCY: f64 = 0.25;
/// The audio that must wait before the device plays it, at the start and after the queue ran
/// dry, in seconds.
const CUSHION: f64 = 0.1;

/// Errors of the device closer together than this are one hold-up, reported once.
const HOLD_UP: Duration = Duration::from_secs(1);

/// When the device last reported an error. A computer too busy to fill the device's buffer in
/// time makes ALSA repeat the same error hundreds of times before the sound comes back.
#[derive(Default)]
struct Errors(Option<Instant>);

impl Errors {
    /// Whether an error at `now` begins a hold-up.
    fn first(&mut self, now: Instant) -> bool {
        self.0
            .replace(now)
            .is_none_or(|last| now.duration_since(last) >= HOLD_UP)
    }
}

/// The frames waiting for the device.
#[derive(Default)]
struct Queue {
    frames: VecDeque<[f32; 2]>,
    /// Whether the device is playing from the queue (false: waiting for the cushion).
    playing: bool,
    /// Frames needed before playing (the cushion, in device frames).
    cushion: usize,
}

impl Queue {
    /// The device's next frame.
    fn next(&mut self) -> [f32; 2] {
        if !self.playing && self.frames.len() >= self.cushion.max(1) {
            self.playing = true;
        }
        if !self.playing {
            return [0.0; 2];
        }
        self.frames.pop_front().unwrap_or_else(|| {
            self.playing = false;
            [0.0; 2]
        })
    }
}

pub struct AudioOut {
    pub device: Device,
    pub feed: AudioFeed,
}

/// The output device playing from the queue: it stops when this is dropped.
pub struct Device {
    stream: Option<Stream>,
    pub description: String,
}

/// Where the emulator's frames go into the queue: it can move to the thread that runs the
/// machine, while the [`Device`] stays where it was opened.
pub struct AudioFeed {
    queue: Arc<Mutex<Queue>>,
    /// The device's frames per second (0: no device).
    rate: u32,
    /// Linear interpolation: where the next device frame falls between `last` and the next
    /// source frame (0–1, in source frames).
    phase: f64,
    last: [f32; 2],
    pub muted: bool,
    /// Output level, 0 to 1 (the play window's VOLUME knob).
    pub volume: f32,
}

impl AudioOut {
    /// Opens the default output device; without one, the audio is only counted.
    pub fn open() -> AudioOut {
        let mut out = AudioOut {
            device: Device {
                stream: None,
                description: String::new(),
            },
            feed: AudioFeed {
                queue: Arc::default(),
                rate: 0,
                phase: 0.0,
                last: [0.0; 2],
                muted: false,
                volume: 1.0,
            },
        };
        match out.start() {
            Ok(d) => out.device.description = d,
            Err(e) => {
                out.feed.rate = 0;
                out.device.description = format!("no audio output: {e}");
            }
        }
        out
    }

    /// Queues `frames`, played at `rate` frames per second.
    pub fn push(&mut self, frames: &[[i16; 2]], rate: u32) {
        self.feed.push(frames, rate);
    }

    fn start(&mut self) -> Result<String, String> {
        let host = cpal::default_host();
        let device = host
            .default_output_device()
            .ok_or("no default output device")?;
        let config = device.default_output_config().map_err(|e| e.to_string())?;
        let format = config.sample_format();
        let config: StreamConfig = config.into();
        self.feed.rate = config.sample_rate;
        self.feed.queue.lock().unwrap().cushion = (CUSHION * config.sample_rate as f64) as usize;
        let stream = match format {
            SampleFormat::F32 => self.build::<f32>(&device, &config),
            SampleFormat::I16 => self.build::<i16>(&device, &config),
            SampleFormat::I32 => self.build::<i32>(&device, &config),
            other => return Err(format!("sample format {other} not supported")),
        }?;
        stream.play().map_err(|e| e.to_string())?;
        self.device.stream = Some(stream);
        Ok(format!(
            "{device}, {} Hz, {} channels",
            config.sample_rate, config.channels
        ))
    }

    fn build<T: SizedSample + FromSample<f32>>(
        &self,
        device: &cpal::Device,
        config: &StreamConfig,
    ) -> Result<Stream, String> {
        let queue = self.feed.queue.clone();
        let channels = config.channels as usize;
        let mut errors = Errors::default();
        device
            .build_output_stream(
                *config,
                move |data: &mut [T], _| {
                    let mut q = queue.lock().unwrap();
                    for frame in data.chunks_mut(channels) {
                        let f = q.next();
                        for (i, out) in frame.iter_mut().enumerate() {
                            *out = T::from_sample(f[i.min(1)]);
                        }
                    }
                },
                move |e| {
                    if errors.first(Instant::now()) {
                        eprintln!("audio output: interrupted, the computer may be too busy ({e})");
                    }
                },
                None,
            )
            .map_err(|e| e.to_string())
    }
}

impl AudioFeed {
    /// Queues `frames`, played at `rate` frames per second.
    pub fn push(&mut self, frames: &[[i16; 2]], rate: u32) {
        if self.rate == 0 || rate == 0 {
            return;
        }
        let step = rate as f64 / self.rate as f64;
        let scale = if self.muted {
            0.0
        } else {
            self.volume / 32768.0
        };
        let mut out = Vec::with_capacity(frames.len() * self.rate as usize / rate as usize + 2);
        for f in frames {
            let next = [f[0] as f32 * scale, f[1] as f32 * scale];
            while self.phase < 1.0 {
                let t = self.phase as f32;
                out.push([
                    self.last[0] + (next[0] - self.last[0]) * t,
                    self.last[1] + (next[1] - self.last[1]) * t,
                ]);
                self.phase += step;
            }
            self.phase -= 1.0;
            self.last = next;
        }
        let mut q = self.queue.lock().unwrap();
        q.frames.extend(out);
        let max = (MAX_LATENCY * self.rate as f64) as usize;
        if q.frames.len() > max {
            let n = q.frames.len() - max;
            q.frames.drain(..n);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plays_once_the_cushion_waits_and_again_after_running_dry() {
        let mut q = Queue {
            cushion: 3,
            ..Queue::default()
        };
        let one = [0.5; 2];
        q.frames.extend([one; 2]);
        assert_eq!(q.next(), [0.0; 2], "two frames are not a cushion");
        q.frames.push_back(one);
        assert_eq!([q.next(), q.next(), q.next()], [one; 3]);
        assert_eq!(q.next(), [0.0; 2], "dry");
        q.frames.extend([one; 2]);
        assert_eq!(q.next(), [0.0; 2], "waits for the cushion again");
        assert_eq!(q.frames.len(), 2, "nothing taken while waiting");
        q.frames.push_back(one);
        assert_eq!(q.next(), one);
    }

    #[test]
    fn a_hold_up_is_reported_once() {
        let (mut e, t) = (Errors::default(), Instant::now());
        let at = |ms| t + Duration::from_millis(ms);
        assert!(e.first(at(0)));
        assert!(!e.first(at(1)) && !e.first(at(900)) && !e.first(at(1800)));
        assert!(e.first(at(2800)), "a second of quiet: another one");
    }

    /// Plays a 440 Hz tone on the host's output for 3 s: run by hand with `--ignored`, listening.
    #[test]
    #[ignore = "plays on the host's speakers"]
    fn plays_a_tone() {
        let mut out = AudioOut::open();
        eprintln!("{}", out.device.description);
        let rate = 32000;
        for chunk in 0..150 {
            let frames: Vec<[i16; 2]> = (0..rate / 50)
                .map(|i| {
                    let t = (chunk * rate / 50 + i) as f64 / rate as f64;
                    let s = (8000.0 * (2.0 * std::f64::consts::PI * 440.0 * t).sin()) as i16;
                    [s, s]
                })
                .collect();
            out.push(&frames, rate as u32);
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
    }
}
