//! WAV files for the audio the emulator plays and listens to: 16-bit PCM written, 8-, 16- and
//! 24-bit PCM read (plain or WAVE_FORMAT_EXTENSIBLE), mono or stereo. Also 16-bit AIFF read, as
//! 1.07 records it when the card's settings ask for AIFF.

/// A sound as stereo 16-bit frames.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sound {
    pub rate: u32,
    pub frames: Vec<[i16; 2]>,
}

const PCM: u16 = 1;
const EXTENSIBLE: u16 = 0xFFFE;

fn u16_at(b: &[u8], i: usize) -> u16 {
    u16::from_le_bytes([b[i], b[i + 1]])
}

fn u32_at(b: &[u8], i: usize) -> u32 {
    u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]])
}

/// Reads a WAV file. Mono becomes the same sample on both sides; 8- and 24-bit samples are
/// brought to 16 bits (24-bit by dropping the low byte).
pub fn read(bytes: &[u8]) -> Result<Sound, String> {
    if bytes.len() < 12 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return Err("not a WAV file".into());
    }
    let mut format = None;
    let mut data = None;
    let mut i = 12;
    while i + 8 <= bytes.len() {
        let id = &bytes[i..i + 4];
        let len = u32_at(bytes, i + 4) as usize;
        let body = &bytes[i + 8..(i + 8 + len).min(bytes.len())];
        match id {
            b"fmt " if body.len() >= 16 => format = Some(body),
            b"data" => data = Some(body),
            _ => {}
        }
        i += 8 + len + (len & 1);
    }
    let fmt = format.ok_or("no fmt chunk")?;
    let data = data.ok_or("no data chunk")?;
    let mut tag = u16_at(fmt, 0);
    if tag == EXTENSIBLE && fmt.len() >= 26 {
        tag = u16_at(fmt, 24);
    }
    let channels = u16_at(fmt, 2) as usize;
    let rate = u32_at(fmt, 4);
    let bits = u16_at(fmt, 14) as usize;
    if tag != PCM {
        return Err(format!("format {tag:#x}: only PCM is supported"));
    }
    if !(1..=2).contains(&channels) {
        return Err(format!(
            "{channels} channels: only mono and stereo are supported"
        ));
    }
    let width = match bits {
        8 | 16 | 24 => bits / 8,
        _ => {
            return Err(format!(
                "{bits}-bit samples: only 8, 16 and 24 are supported"
            ));
        }
    };
    let sample = |s: &[u8]| match width {
        1 => ((s[0] as i16) - 128) << 8,
        2 => i16::from_le_bytes([s[0], s[1]]),
        _ => i16::from_le_bytes([s[1], s[2]]),
    };
    let frames = data
        .chunks_exact(width * channels)
        .map(|f| {
            let l = sample(&f[..width]);
            let r = if channels == 2 {
                sample(&f[width..])
            } else {
                l
            };
            [l, r]
        })
        .collect();
    Ok(Sound { rate, frames })
}

/// A 16-bit PCM WAV file of `samples`, interleaved over `channels`.
pub fn write(rate: u32, channels: u16, samples: &[i16]) -> Vec<u8> {
    write_bits(rate, channels, 16, samples)
}

/// A PCM WAV file of `samples` at 8, 16 or 24 bits: 24-bit samples are the 16-bit ones times 256, 8-bit ones
/// their top byte (unsigned, as WAV keeps 8-bit samples).
pub fn write_bits(rate: u32, channels: u16, bits: u16, samples: &[i16]) -> Vec<u8> {
    let size = u32::from(bits / 8);
    let data = size * samples.len() as u32;
    let mut w = Vec::with_capacity(44 + data as usize);
    w.extend_from_slice(b"RIFF");
    w.extend_from_slice(&(36 + data).to_le_bytes());
    w.extend_from_slice(b"WAVEfmt ");
    w.extend_from_slice(&16u32.to_le_bytes());
    w.extend_from_slice(&PCM.to_le_bytes());
    w.extend_from_slice(&channels.to_le_bytes());
    w.extend_from_slice(&rate.to_le_bytes());
    w.extend_from_slice(&(rate * size * channels as u32).to_le_bytes());
    w.extend_from_slice(&(size as u16 * channels).to_le_bytes());
    w.extend_from_slice(&bits.to_le_bytes());
    w.extend_from_slice(b"data");
    w.extend_from_slice(&data.to_le_bytes());
    for s in samples {
        match bits {
            8 => w.push(((s >> 8) + 128) as u8),
            24 => w.extend_from_slice(&(i32::from(*s) << 8).to_le_bytes()[..3]),
            _ => w.extend_from_slice(&s.to_le_bytes()),
        }
    }
    w
}

/// An AIFF file of `samples` at 8, 16 or 24 bits (big-endian; 24-bit samples are the 16-bit ones times 256, 8-bit
/// ones their top byte, signed).
pub fn write_aiff(rate: u32, channels: u16, bits: u16, samples: &[i16]) -> Vec<u8> {
    let size = u32::from(bits / 8);
    let data = size * samples.len() as u32;
    let frames = samples.len() as u32 / u32::from(channels);
    let mut w = Vec::with_capacity(54 + data as usize);
    w.extend_from_slice(b"FORM");
    w.extend_from_slice(&(46 + data).to_be_bytes());
    w.extend_from_slice(b"AIFFCOMM");
    w.extend_from_slice(&18u32.to_be_bytes());
    w.extend_from_slice(&channels.to_be_bytes());
    w.extend_from_slice(&frames.to_be_bytes());
    w.extend_from_slice(&bits.to_be_bytes());
    // The rate as an 80-bit float: exponent, then the integer shifted up to the mantissa's top bit.
    let shift = rate.leading_zeros();
    w.extend_from_slice(&((16383 + 31 - shift) as u16).to_be_bytes());
    w.extend_from_slice(&(u64::from(rate) << (32 + shift)).to_be_bytes());
    w.extend_from_slice(b"SSND");
    w.extend_from_slice(&(8 + data).to_be_bytes());
    w.extend_from_slice(&[0; 8]);
    for s in samples {
        match bits {
            8 => w.push((s >> 8) as u8),
            24 => w.extend_from_slice(&(i32::from(*s) << 8).to_be_bytes()[1..]),
            _ => w.extend_from_slice(&s.to_be_bytes()),
        }
    }
    w
}

/// A stereo 16-bit WAV file of `frames`.
pub fn write_frames(rate: u32, frames: &[[i16; 2]]) -> Vec<u8> {
    write(rate, 2, frames.as_flattened())
}

/// The frames of a 16-bit AIFF file, mono or stereo; mono becomes the same sample on both sides.
pub fn read_aiff(bytes: &[u8]) -> Result<Vec<[i16; 2]>, String> {
    if bytes.len() < 12 || &bytes[0..4] != b"FORM" || &bytes[8..12] != b"AIFF" {
        return Err("not an AIFF file".into());
    }
    let mut i = 12;
    let mut channels = None;
    while i + 8 <= bytes.len() {
        let len = u32::from_be_bytes([bytes[i + 4], bytes[i + 5], bytes[i + 6], bytes[i + 7]]);
        let body = bytes
            .get(i + 8..i + 8 + len as usize)
            .ok_or("a chunk runs past the end of the file")?;
        match &bytes[i..i + 4] {
            b"COMM" if body.len() >= 8 => {
                if u16::from_be_bytes([body[6], body[7]]) != 16 {
                    return Err("not 16-bit".into());
                }
                channels = Some(u16::from_be_bytes([body[0], body[1]]));
            }
            b"SSND" if body.len() >= 8 => {
                let s: Vec<i16> = body[8..]
                    .chunks_exact(2)
                    .map(|c| i16::from_be_bytes([c[0], c[1]]))
                    .collect();
                return match channels {
                    Some(1) => Ok(s.iter().map(|v| [*v; 2]).collect()),
                    Some(2) => Ok(s.chunks_exact(2).map(|c| [c[0], c[1]]).collect()),
                    Some(n) => Err(format!("{n} channels")),
                    None => Err("SSND before COMM".into()),
                };
            }
            _ => {}
        }
        i += 8 + len as usize + (len as usize & 1);
    }
    Err("no SSND chunk".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_and_mono() {
        let frames = vec![[1, -2], [i16::MAX, i16::MIN], [300, 0]];
        let s = read(&write_frames(44_100, &frames)).unwrap();
        assert_eq!(
            s,
            Sound {
                rate: 44_100,
                frames: frames.clone()
            }
        );
        let mono = read(&write(48_000, 1, &[5, -7])).unwrap();
        assert_eq!(mono.rate, 48_000);
        assert_eq!(mono.frames, vec![[5, 5], [-7, -7]]);
    }

    #[test]
    fn other_widths_and_errors() {
        // 24-bit stereo, one frame: 0x123456 and -1.
        let mut w = write(44_100, 2, &[0, 0]);
        w[34] = 24; // bits per sample
        w.truncate(44);
        w[40..44].copy_from_slice(&6u32.to_le_bytes());
        w.extend_from_slice(&[0x56, 0x34, 0x12, 0xFF, 0xFF, 0xFF]);
        assert_eq!(read(&w).unwrap().frames, vec![[0x1234, -1]]);
        assert!(read(b"RIFF....WAVX").is_err());
        let mut float = write(44_100, 1, &[0]);
        float[20] = 3;
        assert!(read(&float).unwrap_err().contains("PCM"));
    }

    #[test]
    fn written_at_other_widths_and_as_aiff() {
        let samples = [0x1234, -2, i16::MAX, i16::MIN];
        let pairs = vec![[0x1234, -2], [i16::MAX, i16::MIN]];
        assert_eq!(
            read(&write_bits(48_000, 2, 24, &samples)).unwrap().frames,
            pairs
        );
        assert_eq!(
            read(&write_bits(22_050, 1, 8, &samples)).unwrap().frames,
            vec![
                [0x1200, 0x1200],
                [-256, -256],
                [0x7F00, 0x7F00],
                [i16::MIN, i16::MIN]
            ]
        );
        let aiff = write_aiff(44_100, 2, 16, &samples);
        assert_eq!(read_aiff(&aiff).unwrap(), pairs);
        // 44.1 kHz as an 80-bit float, as every AIFF writer puts it.
        assert_eq!(aiff[28..38], [0x40, 0x0E, 0xAC, 0x44, 0, 0, 0, 0, 0, 0]);
        let at24 = write_aiff(48_000, 1, 24, &[0x1234]);
        assert_eq!(at24[54..57], [0x12, 0x34, 0x00]);
        assert_eq!(at24.len(), 57);
    }
}
