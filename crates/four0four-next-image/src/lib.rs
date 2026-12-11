//! Roland SP-404SX/A update file (`sp404sx_up.bin`): unpacking, packing, checksum and version tag.
//!
//! Layout, all big-endian:
//!
//! | Offset | Size | Content |
//! |---|---|---|
//! | 0 | 4 | `L`: offset of the tag |
//! | 4 | 4 | size of the unpacked image |
//! | 8 | … | LZSS stream ([`lzss`]) |
//! | … | … | zero padding, so that `L` is a multiple of 16 |
//! | `L` − 2 | 2 | checksum: 16-bit sum of bytes 4 to `L` − 2 |
//! | `L` | 48 | version tag ([`Tag`]) |
//!
//! Three ways to write a file:
//! - [`pack`] compresses an image from scratch with Okumura's encoder. On the stock 1.07 image it
//!   gives Roland's file byte for byte.
//! - [`repack`] keeps the token stream of an existing file and turns into literals only the tokens
//!   that produce or copy a changed byte. A small patch then changes few bytes of the file. This is
//!   how EXTRAfirmware builds its releases.
//! - [`UpdateFile::parse`] reads and checks a file.

pub mod lzss;
mod tag;

use std::fmt;

use lzss::Token;
pub use tag::{TAG_LEN, Tag, TagError, TagKind};

/// Bytes before the stream: `L` and the unpacked size.
const HEADER_LEN: usize = 8;
const CHECKSUM_LEN: usize = 2;

/// A checked update file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateFile {
    /// The unpacked application image, loaded at 0x0C080000.
    pub image: Vec<u8>,
    /// The version tag.
    pub tag: Tag,
    /// Offset of the tag (`L`).
    pub tag_offset: usize,
    /// Length of the LZSS stream, flag bytes included.
    pub stream_len: usize,
    /// The stored checksum, which matched.
    pub checksum: u16,
}

impl UpdateFile {
    /// Reads an application update file and checks its length field, checksum, stream, padding and tag.
    pub fn parse(file: &[u8]) -> Result<Self, Error> {
        let c = Container::read(file)?;
        let (_, image, stream_len) = lzss::decode(c.stream, c.size).map_err(Error::Stream)?;
        if c.stream[stream_len..].iter().any(|&b| b != 0) {
            return Err(Error::Padding {
                offset: HEADER_LEN + stream_len,
            });
        }
        Ok(Self {
            image,
            tag: c.tag,
            tag_offset: c.tag_offset,
            stream_len,
            checksum: c.checksum,
        })
    }
}

/// The fields of a file, checked except for the stream.
struct Container<'a> {
    size: usize,
    stream: &'a [u8],
    tag_offset: usize,
    checksum: u16,
    tag: Tag,
}

impl<'a> Container<'a> {
    fn read(file: &'a [u8]) -> Result<Self, Error> {
        let min = HEADER_LEN + CHECKSUM_LEN + TAG_LEN;
        if file.len() < min {
            return Err(Error::TooShort {
                len: file.len(),
                min,
            });
        }
        let tag_offset = be32(file, 0);
        let size = be32(file, 4);
        if tag_offset < HEADER_LEN + CHECKSUM_LEN || tag_offset + TAG_LEN != file.len() {
            return Err(Error::Length {
                tag_offset,
                file_len: file.len(),
            });
        }
        let stored = u16::from_be_bytes([file[tag_offset - 2], file[tag_offset - 1]]);
        let computed = checksum(&file[4..tag_offset - 2]);
        if stored != computed {
            return Err(Error::Checksum { stored, computed });
        }
        let tag = Tag::parse(&file[tag_offset..]).map_err(Error::Tag)?;
        match tag.kind() {
            Some(TagKind::Application) => {}
            Some(TagKind::Bootloader) => return Err(Error::Bootloader),
            None => return Err(Error::UnknownKind(tag)),
        }
        Ok(Self {
            size,
            stream: &file[HEADER_LEN..tag_offset - 2],
            tag_offset,
            checksum: stored,
            tag,
        })
    }
}

/// The 16-bit byte sum Roland's updater checks.
pub fn checksum(bytes: &[u8]) -> u16 {
    bytes
        .iter()
        .fold(0u16, |sum, &b| sum.wrapping_add(b as u16))
}

/// Compresses `image` from scratch and wraps it with `tag`.
pub fn pack(image: &[u8], tag: &Tag) -> Vec<u8> {
    assemble(image.len(), &lzss::encode(image), tag)
}

/// The result of [`repack`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Repack {
    /// The new update file.
    pub file: Vec<u8>,
    /// How many of the original file's references became literals.
    pub rewritten: usize,
}

/// Writes `new_image` by editing `original`'s token stream: every token that produces a changed
/// byte, or copies from one, becomes literals; the rest stay as they are. The tag is kept.
///
/// Output positions do not move, so every reference that stays still finds the same bytes in the ring.
pub fn repack(original: &[u8], new_image: &[u8]) -> Result<Repack, Error> {
    let c = Container::read(original)?;
    let (tokens, old_image, _) = lzss::decode(c.stream, c.size).map_err(Error::Stream)?;
    if new_image.len() != old_image.len() {
        return Err(Error::ImageSize {
            original: old_image.len(),
            new: new_image.len(),
        });
    }
    // changed_before[i]: number of changed bytes before position i.
    let mut changed_before = Vec::with_capacity(new_image.len() + 1);
    changed_before.push(0usize);
    for (a, b) in old_image.iter().zip(new_image) {
        changed_before.push(changed_before.last().unwrap() + usize::from(a != b));
    }
    let changed_in =
        |lo: usize, hi: usize| changed_before[hi.min(new_image.len())] > changed_before[lo];

    let mut out = Vec::with_capacity(tokens.len());
    let mut rewritten = 0;
    for token in tokens {
        match token {
            Token::Literal { out: pos, .. } => out.push(Token::Literal {
                out: pos,
                byte: new_image[pos],
            }),
            Token::Reference { out: pos, len, .. } => {
                let len = len as usize;
                let start = token.source_start().expect("a reference has a source");
                let src_lo = start.max(0) as usize;
                let src_hi = (start + len as isize).max(0) as usize;
                if changed_in(pos, pos + len) || changed_in(src_lo, src_hi) {
                    rewritten += 1;
                    out.extend((pos..pos + len).map(|p| Token::Literal {
                        out: p,
                        byte: new_image[p],
                    }));
                } else {
                    out.push(token);
                }
            }
        }
    }
    Ok(Repack {
        file: assemble(new_image.len(), &lzss::serialize(&out), &c.tag),
        rewritten,
    })
}

/// Header, stream, padding to a multiple of 16, checksum and tag.
fn assemble(size: usize, stream: &[u8], tag: &Tag) -> Vec<u8> {
    let tag_offset = (HEADER_LEN + stream.len() + CHECKSUM_LEN).next_multiple_of(16);
    let mut file = Vec::with_capacity(tag_offset + TAG_LEN);
    file.extend_from_slice(&(tag_offset as u32).to_be_bytes());
    file.extend_from_slice(&(size as u32).to_be_bytes());
    file.extend_from_slice(stream);
    file.resize(tag_offset - CHECKSUM_LEN, 0);
    let sum = checksum(&file[4..]);
    file.extend_from_slice(&sum.to_be_bytes());
    file.extend_from_slice(tag.as_bytes());
    file
}

fn be32(b: &[u8], at: usize) -> usize {
    u32::from_be_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]]) as usize
}

/// Why a file was refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// The file is shorter than an empty update file.
    TooShort { len: usize, min: usize },
    /// The length field does not put the tag at the end of the file.
    Length { tag_offset: usize, file_len: usize },
    /// The stored checksum differs from the sum of the bytes.
    Checksum { stored: u16, computed: u16 },
    /// The tag is not a Roland tag.
    Tag(TagError),
    /// The file is a bootloader update (`sp404sx_bup.bin`), not an application.
    Bootloader,
    /// The tag is neither an application nor a bootloader tag.
    UnknownKind(Tag),
    /// The LZSS stream is broken.
    Stream(lzss::DecodeError),
    /// Non-zero bytes after the stream.
    Padding { offset: usize },
    /// [`repack`] needs an image of the original size.
    ImageSize { original: usize, new: usize },
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooShort { len, min } => {
                write!(
                    f,
                    "the file is {len} bytes long; an update file has at least {min}"
                )
            }
            Self::Length {
                tag_offset,
                file_len,
            } => write!(
                f,
                "the length field says the tag starts at {tag_offset}, but the file is {file_len} bytes long \
                 (truncated, or not an update file)"
            ),
            Self::Checksum { stored, computed } => write!(
                f,
                "checksum mismatch: the file says {stored:#06x}, its bytes sum to {computed:#06x} (the file is damaged)"
            ),
            Self::Tag(e) => write!(f, "{e}"),
            Self::Bootloader => {
                f.write_str("this is a bootloader update (sp404sx_bup.bin), not the application")
            }
            Self::UnknownKind(tag) => write!(f, "unknown update kind in tag {:?}", tag.text()),
            Self::Stream(lzss::DecodeError::Truncated { produced, size }) => {
                write!(
                    f,
                    "the compressed data ends after {produced} of {size} bytes"
                )
            }
            Self::Stream(lzss::DecodeError::Overrun { size }) => {
                write!(
                    f,
                    "the compressed data runs past the declared size of {size} bytes"
                )
            }
            Self::Padding { offset } => write!(
                f,
                "unexpected data after the compressed stream, at offset {offset}"
            ),
            Self::ImageSize { original, new } => {
                write!(
                    f,
                    "the new image is {new} bytes; repacking needs the original size, {original}"
                )
            }
        }
    }
}

impl std::error::Error for Error {}

#[cfg(test)]
mod tests {
    use super::*;

    const STOCK_TAG: &[u8; 48] = b"Roland MI059APLIVER.1.07-BLD.03712 0829 09 10 19";

    fn tag() -> Tag {
        Tag::parse(STOCK_TAG).unwrap()
    }

    fn image() -> Vec<u8> {
        (0..30_000u32)
            .map(|i| ((i * 7) ^ (i >> 5)) as u8 & if i % 900 < 300 { 0 } else { 0xFF })
            .collect()
    }

    fn fix_checksum(file: &mut [u8]) {
        let l = be32(file, 0);
        let sum = checksum(&file[4..l - 2]);
        file[l - 2..l].copy_from_slice(&sum.to_be_bytes());
    }

    #[test]
    fn pack_then_parse() {
        let file = pack(&image(), &tag());
        assert_eq!(be32(&file, 0) % 16, 0);
        let parsed = UpdateFile::parse(&file).unwrap();
        assert_eq!(parsed.image, image());
        assert_eq!(parsed.tag, tag());
    }

    #[test]
    fn rejects_a_bad_checksum() {
        let mut file = pack(&image(), &tag());
        file[100] ^= 1;
        assert!(matches!(
            UpdateFile::parse(&file),
            Err(Error::Checksum { .. })
        ));
    }

    #[test]
    fn rejects_truncated_files() {
        let file = pack(&image(), &tag());
        assert!(matches!(
            UpdateFile::parse(&file[..file.len() - 1]),
            Err(Error::Length { .. })
        ));
        assert!(matches!(
            UpdateFile::parse(&file[..20]),
            Err(Error::TooShort { .. })
        ));
    }

    #[test]
    fn rejects_a_stream_shorter_than_the_size() {
        let mut file = pack(&image(), &tag());
        file[4..8].copy_from_slice(&40_000u32.to_be_bytes());
        fix_checksum(&mut file);
        assert!(matches!(
            UpdateFile::parse(&file),
            Err(Error::Stream(lzss::DecodeError::Truncated { .. }))
        ));
    }

    #[test]
    fn rejects_data_after_the_stream() {
        let mut file = pack(&image(), &tag());
        file[4..8].copy_from_slice(&29_000u32.to_be_bytes());
        fix_checksum(&mut file);
        // Either the last reference overruns, or bytes are left over.
        assert!(matches!(
            UpdateFile::parse(&file),
            Err(Error::Padding { .. } | Error::Stream(_))
        ));
    }

    #[test]
    fn rejects_wrong_tags() {
        let mut file = pack(&image(), &tag());
        let l = be32(&file, 0);
        file[l + 12..l + 16].copy_from_slice(b"BOOT");
        assert_eq!(UpdateFile::parse(&file), Err(Error::Bootloader));
        file[l..l + 6].copy_from_slice(b"Yamaha");
        assert_eq!(
            UpdateFile::parse(&file),
            Err(Error::Tag(TagError::NotRoland))
        );
    }

    #[test]
    fn repack_without_changes_is_the_same_file() {
        let file = pack(&image(), &tag());
        let r = repack(&file, &image()).unwrap();
        assert_eq!(r.rewritten, 0);
        assert_eq!(r.file, file);
    }

    #[test]
    fn repack_changes_only_what_it_must() {
        let file = pack(&image(), &tag());
        let mut new = image();
        for b in &mut new[5000..5010] {
            *b = !*b;
        }
        new[0] = 0x55;
        let r = repack(&file, &new).unwrap();
        assert!(r.rewritten > 0);
        assert_eq!(UpdateFile::parse(&r.file).unwrap().image, new);
        assert!(matches!(
            repack(&file, &new[1..]),
            Err(Error::ImageSize { .. })
        ));
    }
}
