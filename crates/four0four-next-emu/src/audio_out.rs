//! What the SP-404 plays, to the host's audio output the settings name, or its default one (through
//! cpal: ALSA on Linux, CoreAudio on macOS, WASAPI on Windows).
//!
//! The window hands over the WSP's frames once per frame of its own; they are brought to the
//! device's rate (linear interpolation) and wait in a queue that the device's thread drains.
//!
//! The emulator runs close to real time, in bursts of one window frame, so the queue keeps a
//! cushion: the device starts playing once the settings' latency of sound waits, and when the emulator
//! falls behind and the queue runs dry, it plays silence until the cushion is back. Without
//! it, every short hold-up would cut a few milliseconds out of the sound, and many small cuts
//! sound like distortion; with it, falling behind gives a few clean pauses. A queue longer than
//! that and [`SPARE`] loses its oldest frames, so the sound never lags far behind the panel.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{
    BufferSize, FromSample, SampleFormat, SizedSample, Stream, StreamConfig, SupportedBufferSize,
    SupportedStreamConfig, SupportedStreamConfigRange,
};

use crate::settings::AudioSettings;

/// The most audio kept waiting for the device beyond the cushion, in seconds.
const SPARE: f64 = 0.15;
/// The sample formats the output can fill, the best first.
const FORMATS: [SampleFormat; 3] = [SampleFormat::F32, SampleFormat::I32, SampleFormat::I16];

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
    /// Frames needed before playing, at the start and after the queue ran dry (the cushion, in
    /// device frames).
    cushion: usize,
    /// The most frames kept.
    max: usize,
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
    /// Why there is no sound, or not on the device asked for.
    pub error: Option<String>,
}

impl Device {
    /// No device: closes the one it replaces.
    pub fn none() -> Device {
        Device {
            stream: None,
            description: String::new(),
            error: None,
        }
    }
}

/// An output the host has.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Output {
    /// What the settings keep.
    pub id: String,
    pub name: String,
}

/// The host's outputs, but for its default one.
pub fn outputs() -> Result<Vec<Output>, String> {
    let devices = cpal::default_host()
        .output_devices()
        .map_err(|e| e.to_string())?;
    let mut all: Vec<Output> = Vec::new();
    for d in devices {
        let (Ok(id), Ok(description)) = (d.id(), d.description()) else {
            continue;
        };
        let id = id.to_string();
        let Some(name) = shown(&id, description.name()) else {
            continue;
        };
        if all.iter().all(|o| o.id != id) {
            all.push(Output { id, name });
        }
    }
    Ok(all)
}

/// How the output `id` is listed; `None` for what is no output of its own. ALSA lists its converters
/// and several ways to each card: of those, only the sound servers and the two ways to a card that
/// differ are kept.
fn shown(id: &str, name: &str) -> Option<String> {
    let Some(pcm) = id.strip_prefix("alsa:") else {
        return Some(name.to_string());
    };
    let way = match pcm {
        "pipewire" | "pulse" | "jack" => return Some(name.to_string()),
        _ if pcm.starts_with("plughw:") => "converted",
        _ if pcm.starts_with("hw:") => "direct",
        _ => return None,
    };
    Some(format!("{name} ({way})"))
}

/// The stream the settings ask for, of those the device takes: its own (`default`) where they say
/// nothing, or in the closest form the output can fill.
fn choose(
    default: SupportedStreamConfig,
    all: &[SupportedStreamConfigRange],
    rate: Option<u32>,
) -> Result<SupportedStreamConfig, String> {
    let want = rate.unwrap_or(default.sample_rate());
    if FORMATS.contains(&default.sample_format()) && want == default.sample_rate() {
        return Ok(default);
    }
    let rank = |c: &SupportedStreamConfigRange| {
        let format = FORMATS.iter().position(|f| *f == c.sample_format());
        // As many channels as its own, else two, else what there is.
        let channels = if c.channels() == default.channels() {
            0
        } else if c.channels() == 2 {
            1
        } else {
            2
        };
        (channels, format)
    };
    all.iter()
        .filter(|c| FORMATS.contains(&c.sample_format()) && c.contains_rate(want))
        .min_by_key(|c| rank(c))
        .map(|c| c.with_sample_rate(want))
        .ok_or(format!("the device does not take {want} Hz"))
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
    /// Opens the output the settings name. Without it, the host's default one plays, and without
    /// any, the audio is only counted; [`Device::error`] says so.
    pub fn open(settings: &AudioSettings) -> AudioOut {
        let mut out = AudioOut {
            device: Device::none(),
            feed: AudioFeed {
                queue: Arc::default(),
                rate: 0,
                phase: 0.0,
                last: [0.0; 2],
                muted: false,
                volume: 1.0,
            },
        };
        let mut result = out.start(settings);
        if let (Err(e), Some(_)) = (&result, &settings.device) {
            // The one asked for is gone, or in use: the host's own, as it likes to be used.
            let why = format!("{e}; using the default output");
            let own = AudioSettings {
                latency: settings.latency,
                ..AudioSettings::default()
            };
            result = out.start(&own);
            out.device.error = Some(why);
        }
        match result {
            Ok(d) => out.device.description = d,
            Err(e) => {
                out.feed.rate = 0;
                out.device.error = Some(format!("no audio output: {e}"));
            }
        }
        out
    }

    /// Queues `frames`, played at `rate` frames per second.
    pub fn push(&mut self, frames: &[[i16; 2]], rate: u32) {
        self.feed.push(frames, rate);
    }

    fn start(&mut self, settings: &AudioSettings) -> Result<String, String> {
        let host = cpal::default_host();
        let device = match &settings.device {
            None => host
                .default_output_device()
                .ok_or("no default output device")?,
            Some(id) => {
                let id = id.parse().map_err(|e| format!("{id}: {e}"))?;
                host.device_by_id(&id)
                    .ok_or(format!("{id} is not connected"))?
            }
        };
        let own = device.default_output_config().map_err(|e| e.to_string())?;
        let all: Vec<_> = device
            .supported_output_configs()
            .map_err(|e| e.to_string())?
            .collect();
        let config = choose(own, &all, settings.rate)?;
        let format = config.sample_format();
        let range = *config.buffer_size();
        let mut config: StreamConfig = config.into();
        if let Some(n) = settings.buffer {
            config.buffer_size = BufferSize::Fixed(match range {
                SupportedBufferSize::Range { min, max } => n.clamp(min, max.max(min)),
                SupportedBufferSize::Unknown => n,
            });
        }
        let rate = config.sample_rate;
        let frames = |seconds: f64| (seconds * f64::from(rate)) as usize;
        {
            let mut q = self.feed.queue.lock().unwrap();
            q.cushion = frames(f64::from(settings.latency) / 1000.0);
            q.max = q.cushion + frames(SPARE);
        }
        let stream = match format {
            SampleFormat::F32 => self.build::<f32>(&device, &config),
            SampleFormat::I16 => self.build::<i16>(&device, &config),
            SampleFormat::I32 => self.build::<i32>(&device, &config),
            other => return Err(format!("sample format {other} not supported")),
        }?;
        stream.play().map_err(|e| e.to_string())?;
        let buffer = stream
            .buffer_size()
            .map_or(String::new(), |n| format!(", {n} frames at a time"));
        self.device.stream = Some(stream);
        self.feed.rate = rate;
        Ok(format!(
            "{device}: {rate} Hz, {} channels{buffer}",
            config.channels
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
        if q.frames.len() > q.max {
            let n = q.frames.len() - q.max;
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
    fn the_stream_is_the_one_asked_for() {
        let any = SupportedBufferSize::Unknown;
        let range = |channels, format| {
            SupportedStreamConfigRange::new(channels, 44_100, 96_000, any, format)
        };
        let all = [
            range(6, SampleFormat::F32),
            range(2, SampleFormat::I16),
            range(2, SampleFormat::I32),
            range(2, SampleFormat::U8),
        ];
        let own = |format| SupportedStreamConfig::new(2, 48_000, any, format);
        let got = |format, rate| {
            choose(own(format), &all, rate)
                .map(|c| (c.channels(), c.sample_rate(), c.sample_format()))
        };
        // Its own; another rate; a form of its own that can't be filled; a rate it has not.
        let (f32, i32, u8) = (SampleFormat::F32, SampleFormat::I32, SampleFormat::U8);
        assert_eq!(got(f32, None), Ok((2, 48_000, f32)));
        assert_eq!(got(f32, Some(44_100)), Ok((2, 44_100, i32)));
        assert_eq!(got(u8, None), Ok((2, 48_000, i32)));
        assert!(got(f32, Some(192_000)).is_err());
    }

    #[test]
    fn alsas_converters_are_not_listed() {
        let name = |id: &str| shown(id, "Card X, USB Audio");
        assert_eq!(
            name("alsa:hw:CARD=X,DEV=0").unwrap(),
            "Card X, USB Audio (direct)"
        );
        assert_eq!(
            name("alsa:plughw:CARD=X,DEV=0").unwrap(),
            "Card X, USB Audio (converted)"
        );
        assert!(name("alsa:pulse").is_some() && name("coreaudio:12").is_some());
        for id in ["null", "speexrate", "dmix:CARD=X,DEV=0", "default"] {
            assert_eq!(name(&format!("alsa:{id}")), None, "{id}");
        }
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
        let mut out = AudioOut::open(&AudioSettings::default());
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
