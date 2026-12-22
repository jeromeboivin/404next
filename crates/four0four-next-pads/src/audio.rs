//! Audio for a pad: reading WAV and AIFF files, converting them as a pad import does, and the
//! pad sample file itself.
//!
//! A pad holds PCM at up to 44.1 kHz, mono or stereo, 16-bit (or 8-bit, kept when the source is
//! 8-bit). A 16-bit or 8-bit source at 44.1 kHz or less with one or two channels is kept bit for
//! bit; anything else is decoded, mixed down to stereo, resampled to 44.1 kHz if faster, and
//! rounded to 16 bits.

use std::io;

/// The rate a pad plays at, and the fastest a pad sample may be.
pub const PAD_RATE: u32 = 44_100;

/// Where the audio starts in a pad sample: after Roland's 512-byte header.
pub const DATA_OFFSET: u32 = 512;

fn invalid(message: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message.into())
}

/// PCM as a pad stores it: little-endian, interleaved; 8-bit is unsigned, 16-bit signed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Audio {
    pub rate: u32,
    pub channels: u16,
    pub bits: u16,
    pub data: Vec<u8>,
}

impl Audio {
    /// 16-bit audio from interleaved samples.
    pub fn from_samples(rate: u32, channels: u16, samples: &[i16]) -> Audio {
        Audio {
            rate,
            channels,
            bits: 16,
            data: samples.iter().flat_map(|s| s.to_le_bytes()).collect(),
        }
    }

    /// A WAV or AIFF file, converted for a pad (see the module notes).
    pub fn from_file_bytes(bytes: &[u8]) -> io::Result<Audio> {
        let decoded = if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WAVE" {
            read_wav(bytes)?
        } else if bytes.len() >= 12
            && &bytes[0..4] == b"FORM"
            && matches!(&bytes[8..12], b"AIFF" | b"AIFC")
        {
            read_aiff(bytes)?
        } else {
            return Err(invalid("not a WAV or AIFF file"));
        };
        decoded.for_pad()
    }

    /// The number of frames.
    pub fn frames(&self) -> usize {
        let align = usize::from(self.channels) * usize::from(self.bits / 8);
        if align == 0 {
            0
        } else {
            self.data.len() / align
        }
    }

    /// The samples as 16-bit, interleaved (8-bit scaled up).
    pub fn samples(&self) -> Vec<i16> {
        match self.bits {
            8 => self
                .data
                .iter()
                .map(|&b| (i16::from(b) - 128) << 8)
                .collect(),
            _ => self
                .data
                .chunks_exact(2)
                .map(|c| i16::from_le_bytes([c[0], c[1]]))
                .collect(),
        }
    }

    /// The pad sample file for pad `index` (0 for A1 … 119 for J12): Roland's 512-byte header,
    /// then the audio, then a pad byte if its length is odd.
    pub fn pad_file(&self, index: usize) -> io::Result<Vec<u8>> {
        let length = u32::try_from(self.data.len()).map_err(|_| invalid("sample is too large"))?;
        if length == 0 {
            return Err(invalid("the sample has no audio"));
        }
        let end = DATA_OFFSET
            .checked_add(length)
            .ok_or_else(|| invalid("sample is too large"))?;
        let size = end + length % 2;
        let align = self.channels * (self.bits / 8);
        let mut out = vec![0u8; DATA_OFFSET as usize];
        out[0..4].copy_from_slice(b"RIFF");
        out[4..8].copy_from_slice(&(size - 8).to_le_bytes());
        out[8..16].copy_from_slice(b"WAVEfmt ");
        out[16..20].copy_from_slice(&18u32.to_le_bytes());
        out[20..22].copy_from_slice(&1u16.to_le_bytes());
        out[22..24].copy_from_slice(&self.channels.to_le_bytes());
        out[24..28].copy_from_slice(&self.rate.to_le_bytes());
        out[28..32].copy_from_slice(&(self.rate * u32::from(align)).to_le_bytes());
        out[32..34].copy_from_slice(&align.to_le_bytes());
        out[34..36].copy_from_slice(&self.bits.to_le_bytes());
        out[38..42].copy_from_slice(b"RLND");
        out[42..46].copy_from_slice(&458u32.to_le_bytes());
        out[46..54].copy_from_slice(b"roifspsx");
        out[54..58].copy_from_slice(&4u32.to_le_bytes());
        out[58..62].copy_from_slice(&(index as u32).to_le_bytes());
        out[504..508].copy_from_slice(b"data");
        out[508..512].copy_from_slice(&length.to_le_bytes());
        out.extend_from_slice(&self.data);
        if length % 2 != 0 {
            out.push(0);
        }
        Ok(out)
    }

    /// A pad sample file (or any PCM WAV) as it is stored, without converting it.
    pub fn from_pad_file(bytes: &[u8]) -> io::Result<Audio> {
        match read_wav(bytes)? {
            Decoded::Pcm(a) => Ok(a),
            Decoded::Wide { .. } => Err(invalid("a pad sample is 8- or 16-bit PCM")),
        }
    }
}

/// Audio as read from a file: kept as it is if a pad can hold it, or decoded to floats.
enum Decoded {
    Pcm(Audio),
    Wide {
        rate: u32,
        channels: u16,
        samples: Vec<f64>,
    },
}

impl Decoded {
    fn for_pad(self) -> io::Result<Audio> {
        let (rate, channels, samples) = match self {
            Decoded::Pcm(a) if a.rate <= PAD_RATE && (1..=2).contains(&a.channels) => {
                if a.data.is_empty() {
                    return Err(invalid("the file has no audio"));
                }
                return Ok(a);
            }
            Decoded::Pcm(a) => {
                let s = a
                    .samples()
                    .iter()
                    .map(|&s| f64::from(s) / 32768.0)
                    .collect();
                (a.rate, a.channels, s)
            }
            Decoded::Wide {
                rate,
                channels,
                samples,
            } => (rate, channels, samples),
        };
        if channels == 0 || rate == 0 || samples.len() < usize::from(channels) {
            return Err(invalid("the file has no audio"));
        }
        let (channels, samples) = mix_down(channels, samples);
        let (rate, samples) = if rate > PAD_RATE {
            (PAD_RATE, resample(&samples, channels, rate, PAD_RATE))
        } else {
            (rate, samples)
        };
        let samples: Vec<i16> = samples
            .iter()
            .map(|&s| (s * 32768.0).round().clamp(-32768.0, 32767.0) as i16)
            .collect();
        Ok(Audio::from_samples(rate, channels, &samples))
    }
}

/// More than two channels become stereo: the even channels' mean on the left, the odd on the
/// right.
fn mix_down(channels: u16, samples: Vec<f64>) -> (u16, Vec<f64>) {
    if channels <= 2 {
        return (channels, samples);
    }
    let c = usize::from(channels);
    let (left, right) = (c.div_ceil(2), c / 2);
    let out = samples
        .chunks_exact(c)
        .flat_map(|f| {
            let l = f.iter().step_by(2).sum::<f64>() / left as f64;
            let r = f.iter().skip(1).step_by(2).sum::<f64>() / right as f64;
            [l, r]
        })
        .collect();
    (2, out)
}

/// Windowed-sinc resampling to a lower rate, each channel on its own.
fn resample(samples: &[f64], channels: u16, from: u32, to: u32) -> Vec<f64> {
    const HALF: isize = 32;
    let c = usize::from(channels);
    let frames = samples.len() / c;
    let ratio = f64::from(from) / f64::from(to);
    let cutoff = f64::from(to) / f64::from(from) * 0.97;
    let out_frames = (frames as u64 * u64::from(to) / u64::from(from)) as usize;
    let mut out = vec![0.0; out_frames * c];
    for n in 0..out_frames {
        let t = n as f64 * ratio;
        let centre = t.floor() as isize;
        let mut acc = vec![0.0; c];
        let mut weight = 0.0;
        for k in centre - HALF + 1..=centre + HALF {
            if k < 0 || k as usize >= frames {
                continue;
            }
            let x = t - k as f64;
            let sinc = if x == 0.0 {
                1.0
            } else {
                (std::f64::consts::PI * cutoff * x).sin() / (std::f64::consts::PI * cutoff * x)
            };
            let window = 0.5 + 0.5 * (std::f64::consts::PI * x / HALF as f64).cos();
            let w = sinc * window;
            weight += w;
            for (ch, a) in acc.iter_mut().enumerate() {
                *a += samples[k as usize * c + ch] * w;
            }
        }
        for (ch, a) in acc.iter().enumerate() {
            out[n * c + ch] = if weight != 0.0 { a / weight } else { 0.0 };
        }
    }
    out
}

fn chunks(bytes: &[u8], start: usize, big_endian: bool) -> impl Iterator<Item = (&[u8], &[u8])> {
    let mut at = start;
    std::iter::from_fn(move || {
        if at + 8 > bytes.len() {
            return None;
        }
        let id = &bytes[at..at + 4];
        let raw = [bytes[at + 4], bytes[at + 5], bytes[at + 6], bytes[at + 7]];
        let size = if big_endian {
            u32::from_be_bytes(raw)
        } else {
            u32::from_le_bytes(raw)
        } as usize;
        let body = &bytes[at + 8..(at + 8 + size).min(bytes.len())];
        at += 8 + size + size % 2;
        Some((id, body))
    })
}

fn read_wav(bytes: &[u8]) -> io::Result<Decoded> {
    let mut format = None;
    let mut data = None;
    for (id, body) in chunks(bytes, 12, false) {
        match id {
            b"fmt " if body.len() >= 16 => format = Some(body),
            b"data" => data = Some(body),
            _ => {}
        }
    }
    let format = format.ok_or_else(|| invalid("the WAV file has no fmt chunk"))?;
    let data = data.ok_or_else(|| invalid("the WAV file has no data chunk"))?;
    let u16_at = |o: usize| u16::from_le_bytes([format[o], format[o + 1]]);
    let mut tag = u16_at(0);
    let channels = u16_at(2);
    let rate = u32::from_le_bytes([format[4], format[5], format[6], format[7]]);
    let bits = u16_at(14);
    if tag == 0xFFFE && format.len() >= 26 {
        tag = u16_at(24); // WAVE_FORMAT_EXTENSIBLE: the sub-format's first two bytes
    }
    if channels == 0 {
        return Err(invalid("the WAV file has no channels"));
    }
    let width = usize::from(bits.div_ceil(8));
    let data = &data[..data.len() - data.len() % (width * usize::from(channels)).max(1)];
    match (tag, bits) {
        (1, 8) | (1, 16) => Ok(Decoded::Pcm(Audio {
            rate,
            channels,
            bits,
            data: data.to_vec(),
        })),
        (1, 24) | (1, 32) => {
            let scale = 2f64.powi(i32::from(bits) - 1);
            let samples = data
                .chunks_exact(width)
                .map(|c| {
                    let mut v = [0u8; 4];
                    v[4 - width..].copy_from_slice(c);
                    f64::from(i32::from_le_bytes([v[0], v[1], v[2], v[3]]) >> (32 - bits)) / scale
                })
                .collect();
            Ok(Decoded::Wide {
                rate,
                channels,
                samples,
            })
        }
        (3, 32) => Ok(Decoded::Wide {
            rate,
            channels,
            samples: data
                .chunks_exact(4)
                .map(|c| f64::from(f32::from_le_bytes([c[0], c[1], c[2], c[3]])))
                .collect(),
        }),
        (3, 64) => Ok(Decoded::Wide {
            rate,
            channels,
            samples: data
                .chunks_exact(8)
                .map(|c| f64::from_le_bytes(c.try_into().unwrap()))
                .collect(),
        }),
        _ => Err(invalid(format!(
            "unsupported WAV encoding (format {tag}, {bits} bits)"
        ))),
    }
}

/// An 80-bit IEEE extended number, as AIFF gives its sample rate.
fn extended(b: &[u8]) -> f64 {
    let exponent = i32::from(u16::from_be_bytes([b[0], b[1]]) & 0x7FFF);
    let mantissa = u64::from_be_bytes(b[2..10].try_into().unwrap());
    if exponent == 0 && mantissa == 0 {
        return 0.0;
    }
    let v = mantissa as f64 * 2f64.powi(exponent - 16383 - 63);
    if b[0] & 0x80 != 0 { -v } else { v }
}

fn read_aiff(bytes: &[u8]) -> io::Result<Decoded> {
    let compressed = &bytes[8..12] == b"AIFC";
    let mut comm = None;
    let mut sound = None;
    for (id, body) in chunks(bytes, 12, true) {
        match id {
            b"COMM" if body.len() >= 18 => comm = Some(body),
            b"SSND" if body.len() >= 8 => sound = Some(body),
            _ => {}
        }
    }
    let comm = comm.ok_or_else(|| invalid("the AIFF file has no COMM chunk"))?;
    let sound = sound.ok_or_else(|| invalid("the AIFF file has no SSND chunk"))?;
    if compressed && comm.len() >= 22 && !matches!(&comm[18..22], b"NONE" | b"twos") {
        return Err(invalid("compressed AIFF-C is not supported"));
    }
    let channels = u16::from_be_bytes([comm[0], comm[1]]);
    let bits = u16::from_be_bytes([comm[6], comm[7]]);
    let rate = extended(&comm[8..18]).round() as u32;
    let offset = u32::from_be_bytes([sound[0], sound[1], sound[2], sound[3]]) as usize;
    let data = sound.get(8 + offset..).unwrap_or(&[]);
    let width = usize::from(bits.div_ceil(8));
    if channels == 0 || !(1..=4).contains(&width) {
        return Err(invalid("unsupported AIFF encoding"));
    }
    let data = &data[..data.len() - data.len() % (width * usize::from(channels))];
    match bits {
        8 => Ok(Decoded::Pcm(Audio {
            rate,
            channels,
            bits: 8,
            data: data.iter().map(|&b| b.wrapping_add(128)).collect(),
        })),
        16 => Ok(Decoded::Pcm(Audio {
            rate,
            channels,
            bits: 16,
            data: data.chunks_exact(2).flat_map(|c| [c[1], c[0]]).collect(),
        })),
        _ => {
            let scale = 2f64.powi(i32::from(bits) - 1);
            let samples = data
                .chunks_exact(width)
                .map(|c| {
                    let mut v = [0u8; 4];
                    v[..width].copy_from_slice(c);
                    f64::from(i32::from_be_bytes(v) >> (32 - bits)) / scale
                })
                .collect();
            Ok(Decoded::Wide {
                rate,
                channels,
                samples,
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(crate) fn wav(rate: u32, channels: u16, bits: u16, tag: u16, data: &[u8]) -> Vec<u8> {
        let align = channels * bits.div_ceil(8);
        let mut v = Vec::new();
        v.extend_from_slice(b"RIFF");
        v.extend_from_slice(&(36 + data.len() as u32).to_le_bytes());
        v.extend_from_slice(b"WAVEfmt ");
        v.extend_from_slice(&16u32.to_le_bytes());
        v.extend_from_slice(&tag.to_le_bytes());
        v.extend_from_slice(&channels.to_le_bytes());
        v.extend_from_slice(&rate.to_le_bytes());
        v.extend_from_slice(&(rate * u32::from(align)).to_le_bytes());
        v.extend_from_slice(&align.to_le_bytes());
        v.extend_from_slice(&bits.to_le_bytes());
        v.extend_from_slice(b"data");
        v.extend_from_slice(&(data.len() as u32).to_le_bytes());
        v.extend_from_slice(data);
        v
    }

    #[test]
    fn a_16_bit_wav_at_44_1_khz_is_kept_bit_for_bit() {
        let pcm: Vec<u8> = (0..40i16)
            .flat_map(|s| (s * 800 - 7).to_le_bytes())
            .collect();
        let a = Audio::from_file_bytes(&wav(44_100, 2, 16, 1, &pcm)).unwrap();
        assert_eq!((a.rate, a.channels, a.bits), (44_100, 2, 16));
        assert_eq!(a.data, pcm);
        assert_eq!(a.frames(), 20);
    }

    #[test]
    fn eight_bit_is_kept_and_slower_rates_too() {
        let a = Audio::from_file_bytes(&wav(22_050, 1, 8, 1, &[0, 128, 255, 7])).unwrap();
        assert_eq!(
            (a.rate, a.channels, a.bits, a.data.clone()),
            (22_050, 1, 8, vec![0, 128, 255, 7])
        );
        assert_eq!(a.samples(), [-32768, 0, 32512, -30976]);
    }

    #[test]
    fn wide_samples_round_to_16_bits() {
        // 24-bit: 0x400000 is 0.5, 0x7FFFFF just under 1.0.
        let data = [0x00, 0x00, 0x40, 0xFF, 0xFF, 0x7F, 0x00, 0x00, 0x80];
        let a = Audio::from_file_bytes(&wav(44_100, 1, 24, 1, &data)).unwrap();
        assert_eq!(a.samples(), [16384, 32767, -32768]);
        let float: Vec<u8> = [0.25f32, -1.5]
            .iter()
            .flat_map(|f| f.to_le_bytes())
            .collect();
        let a = Audio::from_file_bytes(&wav(44_100, 1, 32, 3, &float)).unwrap();
        assert_eq!(a.samples(), [8192, -32768]);
    }

    #[test]
    fn more_than_two_channels_mix_to_stereo() {
        let s = |v: [i16; 4]| v.iter().flat_map(|x| x.to_le_bytes()).collect::<Vec<_>>();
        let a =
            Audio::from_file_bytes(&wav(44_100, 4, 16, 1, &s([1000, -1000, 3000, 5000]))).unwrap();
        assert_eq!((a.channels, a.samples()), (2, vec![2000, 2000]));
    }

    #[test]
    fn faster_rates_resample_to_44_1_khz() {
        // One second of a 1 kHz sine at 48 kHz: 44100 frames out, still a 1 kHz sine.
        let pcm: Vec<u8> = (0..48_000)
            .flat_map(|n| {
                let v = (f64::from(n) * 1000.0 / 48_000.0 * std::f64::consts::TAU).sin() * 16000.0;
                (v.round() as i16).to_le_bytes()
            })
            .collect();
        let a = Audio::from_file_bytes(&wav(48_000, 1, 16, 1, &pcm)).unwrap();
        assert_eq!((a.rate, a.frames()), (44_100, 44_100));
        let s = a.samples();
        for n in [4410, 10_000, 30_000] {
            let want = (n as f64 * 1000.0 / 44_100.0 * std::f64::consts::TAU).sin() * 16000.0;
            assert!(
                (f64::from(s[n]) - want).abs() < 40.0,
                "{n}: {} vs {want}",
                s[n]
            );
        }
    }

    #[test]
    fn aiff_16_bit_reads_as_little_endian() {
        let mut comm = Vec::new();
        comm.extend_from_slice(&1u16.to_be_bytes());
        comm.extend_from_slice(&2u32.to_be_bytes());
        comm.extend_from_slice(&16u16.to_be_bytes());
        comm.extend_from_slice(&[0x40, 0x0E, 0xAC, 0x44, 0, 0, 0, 0, 0, 0]); // 44100
        let mut v = b"FORM\0\0\0\0AIFF".to_vec();
        v.extend_from_slice(b"COMM");
        v.extend_from_slice(&(comm.len() as u32).to_be_bytes());
        v.extend_from_slice(&comm);
        v.extend_from_slice(b"SSND");
        v.extend_from_slice(&12u32.to_be_bytes());
        v.extend_from_slice(&[0; 8]);
        v.extend_from_slice(&[0x12, 0x34, 0xFF, 0xFE]);
        let a = Audio::from_file_bytes(&v).unwrap();
        assert_eq!(
            (a.rate, a.channels, a.samples()),
            (44_100, 1, vec![0x1234, -2])
        );
    }

    #[test]
    fn the_pad_file_has_roland_s_header_and_reads_back() {
        let a = Audio::from_samples(44_100, 1, &[1, -2, 3]);
        let f = a.pad_file(27).unwrap();
        assert_eq!(&f[46..54], b"roifspsx");
        assert_eq!(u32::from_le_bytes(f[58..62].try_into().unwrap()), 27);
        assert_eq!(&f[504..508], b"data");
        assert_eq!(f.len(), 512 + 6);
        assert_eq!(Audio::from_pad_file(&f).unwrap(), a);
        // An odd length gets a pad byte, outside the data chunk.
        let odd = Audio {
            rate: 44_100,
            channels: 1,
            bits: 8,
            data: vec![1, 2, 3],
        };
        let f = odd.pad_file(0).unwrap();
        assert_eq!(f.len(), 512 + 4);
        assert_eq!(Audio::from_pad_file(&f).unwrap(), odd);
    }

    #[test]
    fn other_files_are_refused() {
        assert!(Audio::from_file_bytes(b"ID3\x04 not audio").is_err());
        assert!(Audio::from_file_bytes(&wav(44_100, 1, 16, 1, &[])).is_err());
    }
}
