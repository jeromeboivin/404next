//! What the SP-404 plays, to the host's default audio output (through cpal: ALSA on Linux,
//! CoreAudio on macOS, WASAPI on Windows).
//!
//! The window hands over the WSP's frames once per frame of its own; they are brought to the
//! device's rate (linear interpolation) and wait in a queue that the device's thread drains.
//! When the emulator falls behind real time, the queue runs dry and the device plays silence. A
//! queue longer than [`MAX_LATENCY`] loses its oldest frames, so the sound never lags far
//! behind the panel.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, SampleFormat, SizedSample, Stream, StreamConfig};

/// The most audio kept waiting for the device, in seconds.
const MAX_LATENCY: f64 = 0.25;

pub struct AudioOut {
    stream: Option<Stream>,
    queue: Arc<Mutex<VecDeque<[f32; 2]>>>,
    pub description: String,
    /// The device's frames per second.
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
            stream: None,
            queue: Arc::default(),
            description: String::new(),
            rate: 0,
            phase: 0.0,
            last: [0.0; 2],
            muted: false,
            volume: 1.0,
        };
        match out.start() {
            Ok(d) => out.description = d,
            Err(e) => out.description = format!("no audio output: {e}"),
        }
        out
    }

    fn start(&mut self) -> Result<String, String> {
        let host = cpal::default_host();
        let device = host
            .default_output_device()
            .ok_or("no default output device")?;
        let config = device.default_output_config().map_err(|e| e.to_string())?;
        let format = config.sample_format();
        let config: StreamConfig = config.into();
        self.rate = config.sample_rate;
        let stream = match format {
            SampleFormat::F32 => self.build::<f32>(&device, &config),
            SampleFormat::I16 => self.build::<i16>(&device, &config),
            SampleFormat::I32 => self.build::<i32>(&device, &config),
            other => return Err(format!("sample format {other} not supported")),
        }?;
        stream.play().map_err(|e| e.to_string())?;
        self.stream = Some(stream);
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
        let queue = self.queue.clone();
        let channels = config.channels as usize;
        device
            .build_output_stream(
                *config,
                move |data: &mut [T], _| {
                    let mut q = queue.lock().unwrap();
                    for frame in data.chunks_mut(channels) {
                        let f = q.pop_front().unwrap_or([0.0; 2]);
                        for (i, out) in frame.iter_mut().enumerate() {
                            *out = T::from_sample(f[i.min(1)]);
                        }
                    }
                },
                |e| eprintln!("audio output: {e}"),
                None,
            )
            .map_err(|e| e.to_string())
    }

    /// Queues `frames`, played at `rate` frames per second.
    pub fn push(&mut self, frames: &[[i16; 2]], rate: u32) {
        if self.stream.is_none() || rate == 0 {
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
        q.extend(out);
        let max = (MAX_LATENCY * self.rate as f64) as usize;
        if q.len() > max {
            let n = q.len() - max;
            q.drain(..n);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Plays a 440 Hz tone on the host's output for 3 s: run by hand with `--ignored`, listening.
    #[test]
    #[ignore = "plays on the host's speakers"]
    fn plays_a_tone() {
        let mut out = AudioOut::open();
        eprintln!("{}", out.description);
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
