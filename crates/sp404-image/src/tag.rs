//! The 48-byte version tag that ends an update file.

use std::fmt;

/// Length of the tag in bytes.
pub const TAG_LEN: usize = 48;

const PREFIX: &[u8] = b"Roland MI059";

/// What an update file installs, from its tag.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TagKind {
    /// The application (`MI059APLI…`), installed from `sp404sx_up.bin`.
    Application,
    /// The bootloader (`MI059BOOT…`), installed from `sp404sx_bup.bin`.
    Bootloader,
}

/// The version tag, for example `Roland MI059APLIVER.1.07-BLD.03712 0829 09 10 19`.
#[derive(Clone, PartialEq, Eq)]
pub struct Tag([u8; TAG_LEN]);

impl Tag {
    /// Reads a tag: 48 printable ASCII bytes starting with `Roland MI059`.
    pub fn parse(bytes: &[u8]) -> Result<Self, TagError> {
        let bytes: [u8; TAG_LEN] = bytes
            .try_into()
            .map_err(|_| TagError::Length(bytes.len()))?;
        if !bytes.iter().all(|b| (0x20..0x7F).contains(b)) {
            return Err(TagError::NotText);
        }
        if !bytes.starts_with(PREFIX) {
            return Err(TagError::NotRoland);
        }
        Ok(Self(bytes))
    }

    /// The raw 48 bytes.
    pub fn as_bytes(&self) -> &[u8; TAG_LEN] {
        &self.0
    }

    /// The tag as text.
    pub fn text(&self) -> &str {
        // `parse` admits printable ASCII only.
        std::str::from_utf8(&self.0).unwrap_or_default()
    }

    /// Application or bootloader, if the tag says which.
    pub fn kind(&self) -> Option<TagKind> {
        match &self.0[PREFIX.len()..PREFIX.len() + 4] {
            b"APLI" => Some(TagKind::Application),
            b"BOOT" => Some(TagKind::Bootloader),
            _ => None,
        }
    }

    /// The version after `VER.`, such as `1.07`.
    pub fn version(&self) -> Option<&str> {
        let text = self.text();
        let rest = &text[text.find("VER.")? + 4..];
        Some(&rest[..rest.find('-').unwrap_or(rest.len())])
    }
}

impl fmt::Debug for Tag {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Tag({:?})", self.text())
    }
}

impl fmt::Display for Tag {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.text())
    }
}

/// Why a tag was refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TagError {
    /// The tag is not 48 bytes long (the file ends early or has extra bytes).
    Length(usize),
    /// The tag holds bytes other than printable ASCII.
    NotText,
    /// The tag does not start with `Roland MI059`.
    NotRoland,
}

impl fmt::Display for TagError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Length(n) => write!(f, "the version tag is {n} bytes long, expected {TAG_LEN}"),
            Self::NotText => f.write_str("the version tag is not plain text"),
            Self::NotRoland => f.write_str("the version tag does not start with \"Roland MI059\""),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const STOCK: &[u8; 48] = b"Roland MI059APLIVER.1.07-BLD.03712 0829 09 10 19";

    #[test]
    fn reads_the_stock_tag() {
        let tag = Tag::parse(STOCK).unwrap();
        assert_eq!(tag.kind(), Some(TagKind::Application));
        assert_eq!(tag.version(), Some("1.07"));
        assert_eq!(tag.text(), std::str::from_utf8(STOCK).unwrap());
    }

    #[test]
    fn refuses_bad_tags() {
        assert_eq!(Tag::parse(&STOCK[..47]), Err(TagError::Length(47)));
        let mut t = *STOCK;
        t[47] = 0;
        assert_eq!(Tag::parse(&t), Err(TagError::NotText));
        let mut t = *STOCK;
        t[0] = b'r';
        assert_eq!(Tag::parse(&t), Err(TagError::NotRoland));
    }
}
