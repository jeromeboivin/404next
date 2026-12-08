//! Okumura's LZSS (1989 `LZSS.C`), as Roland uses it.
//!
//! Parameters: a 4096-byte ring, matches of 3 to 18 bytes, ring zero-filled with writing starting
//! at 4096 − 18. Each flag byte covers the next 8 tokens, least significant bit first; a set bit is a
//! literal byte, a clear bit a 2-byte reference `lo, hi`: ring position `lo | (hi & 0xF0) << 4`,
//! length `(hi & 0x0F) + 3`.
//!
//! [`encode`] is a port of Okumura's binary-tree encoder. With the ring zero-filled (his original
//! fills it with spaces) it gives the exact stream of Roland's 1.07 update file.

/// Ring size.
pub const N: usize = 4096;
/// Longest match.
pub const F: usize = 18;
/// Matches of this length or shorter are sent as literals.
pub const THRESHOLD: usize = 2;

/// One token of the stream, with the position of its first output byte.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Token {
    /// A literal byte.
    Literal { out: usize, byte: u8 },
    /// A copy of `len` bytes from ring position `ring`.
    Reference { out: usize, ring: u16, len: u8 },
}

impl Token {
    /// Output position of the token's first byte.
    pub fn out(&self) -> usize {
        match *self {
            Token::Literal { out, .. } | Token::Reference { out, .. } => out,
        }
    }

    /// Number of output bytes.
    pub fn output_len(&self) -> usize {
        match *self {
            Token::Literal { .. } => 1,
            Token::Reference { len, .. } => len as usize,
        }
    }

    /// For a reference, the output positions it copies from: `start..start + len`, where a negative
    /// position is the ring's initial zero fill. Positions at or after `out` are bytes of the copy itself.
    pub fn source_start(&self) -> Option<isize> {
        match *self {
            Token::Literal { .. } => None,
            Token::Reference { out, ring, .. } => {
                let write_pos = (N - F + out) % N;
                let back = (write_pos + N - ring as usize) % N;
                let back = if back == 0 { N } else { back };
                Some(out as isize - back as isize)
            }
        }
    }
}

/// Why a stream could not be decoded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DecodeError {
    /// The stream ended after `produced` of `size` bytes.
    Truncated { produced: usize, size: usize },
    /// The last reference runs past the declared size.
    Overrun { size: usize },
}

/// Decodes `size` bytes from `stream`. Returns the tokens, the output and the number of stream
/// bytes used. Bytes after the last token are left to the caller.
pub fn decode(stream: &[u8], size: usize) -> Result<(Vec<Token>, Vec<u8>, usize), DecodeError> {
    let mut ring = [0u8; N];
    let mut r = N - F;
    let mut out = Vec::with_capacity(size);
    let mut tokens = Vec::new();
    let mut pos = 0;
    let truncated = |produced| DecodeError::Truncated { produced, size };
    while out.len() < size {
        let flags = *stream.get(pos).ok_or(truncated(out.len()))?;
        pos += 1;
        for bit in 0..8 {
            if out.len() >= size {
                break;
            }
            if flags >> bit & 1 == 1 {
                let byte = *stream.get(pos).ok_or(truncated(out.len()))?;
                pos += 1;
                tokens.push(Token::Literal {
                    out: out.len(),
                    byte,
                });
                out.push(byte);
                ring[r] = byte;
                r = (r + 1) % N;
            } else {
                let (lo, hi) = match stream.get(pos..pos + 2) {
                    Some(&[lo, hi]) => (lo, hi),
                    _ => return Err(truncated(out.len())),
                };
                pos += 2;
                let src = lo as usize | ((hi as usize & 0xF0) << 4);
                let len = (hi as usize & 0x0F) + THRESHOLD + 1;
                if out.len() + len > size {
                    return Err(DecodeError::Overrun { size });
                }
                tokens.push(Token::Reference {
                    out: out.len(),
                    ring: src as u16,
                    len: len as u8,
                });
                for k in 0..len {
                    let byte = ring[(src + k) % N];
                    out.push(byte);
                    ring[r] = byte;
                    r = (r + 1) % N;
                }
            }
        }
    }
    Ok((tokens, out, pos))
}

/// Writes tokens as a stream: a flag byte before each group of 8.
pub fn serialize(tokens: &[Token]) -> Vec<u8> {
    let mut stream = Vec::with_capacity(tokens.len() * 2);
    for group in tokens.chunks(8) {
        let flag_pos = stream.len();
        stream.push(0);
        for (bit, token) in group.iter().enumerate() {
            match *token {
                Token::Literal { byte, .. } => {
                    stream[flag_pos] |= 1 << bit;
                    stream.push(byte);
                }
                Token::Reference { ring, len, .. } => {
                    let len = len as usize - THRESHOLD - 1;
                    stream.push(ring as u8);
                    stream.push(((ring >> 4) as u8 & 0xF0) | len as u8);
                }
            }
        }
    }
    stream
}

/// Compresses `data` exactly as Okumura's `Encode()` does, with a zero-filled ring.
pub fn encode(data: &[u8]) -> Vec<u8> {
    Encoder::new().run(data)
}

const NIL: usize = N;

struct Encoder {
    text: Vec<u8>,
    lson: Vec<usize>,
    rson: Vec<usize>,
    dad: Vec<usize>,
    match_pos: usize,
    match_len: usize,
}

impl Encoder {
    fn new() -> Self {
        Self {
            text: vec![0; N + F - 1],
            lson: vec![NIL; N + 1],
            rson: vec![NIL; N + 257],
            dad: vec![NIL; N + 1],
            match_pos: 0,
            match_len: 0,
        }
    }

    /// Inserts the string at `r` into the tree and records the longest match.
    fn insert(&mut self, r: usize) {
        let mut cmp: i32 = 1;
        let mut p = N + 1 + self.text[r] as usize;
        self.rson[r] = NIL;
        self.lson[r] = NIL;
        self.match_len = 0;
        loop {
            if cmp >= 0 {
                if self.rson[p] != NIL {
                    p = self.rson[p];
                } else {
                    self.rson[p] = r;
                    self.dad[r] = p;
                    return;
                }
            } else if self.lson[p] != NIL {
                p = self.lson[p];
            } else {
                self.lson[p] = r;
                self.dad[r] = p;
                return;
            }
            let mut i = 1;
            while i < F {
                cmp = self.text[r + i] as i32 - self.text[p + i] as i32;
                if cmp != 0 {
                    break;
                }
                i += 1;
            }
            if i > self.match_len {
                self.match_pos = p;
                self.match_len = i;
                if i >= F {
                    break;
                }
            }
        }
        // Full match: `r` replaces `p` in the tree.
        self.dad[r] = self.dad[p];
        self.lson[r] = self.lson[p];
        self.rson[r] = self.rson[p];
        let (l, rs) = (self.lson[p], self.rson[p]);
        self.dad[l] = r;
        self.dad[rs] = r;
        let d = self.dad[p];
        if self.rson[d] == p {
            self.rson[d] = r;
        } else {
            self.lson[d] = r;
        }
        self.dad[p] = NIL;
    }

    fn delete(&mut self, p: usize) {
        if self.dad[p] == NIL {
            return;
        }
        let q = if self.rson[p] == NIL {
            self.lson[p]
        } else if self.lson[p] == NIL {
            self.rson[p]
        } else {
            let mut q = self.lson[p];
            if self.rson[q] != NIL {
                while self.rson[q] != NIL {
                    q = self.rson[q];
                }
                let (dq, lq) = (self.dad[q], self.lson[q]);
                self.rson[dq] = lq;
                self.dad[lq] = dq;
                self.lson[q] = self.lson[p];
                let lp = self.lson[p];
                self.dad[lp] = q;
            }
            self.rson[q] = self.rson[p];
            let rp = self.rson[p];
            self.dad[rp] = q;
            q
        };
        self.dad[q] = self.dad[p];
        let d = self.dad[p];
        if self.rson[d] == p {
            self.rson[d] = q;
        } else {
            self.lson[d] = q;
        }
        self.dad[p] = NIL;
    }

    fn run(mut self, data: &[u8]) -> Vec<u8> {
        let mut out = Vec::with_capacity(data.len());
        let mut code = vec![0u8];
        let mut mask: u8 = 1;
        let mut s = 0;
        let mut r = N - F;
        let mut input = data.iter().copied();
        let mut len = 0;
        while len < F {
            let Some(c) = input.next() else { break };
            self.text[r + len] = c;
            len += 1;
        }
        if len == 0 {
            return out;
        }
        for i in 1..=F {
            self.insert(r - i);
        }
        self.insert(r);
        loop {
            if self.match_len > len {
                self.match_len = len;
            }
            if self.match_len <= THRESHOLD {
                self.match_len = 1;
                code[0] |= mask;
                code.push(self.text[r]);
            } else {
                code.push(self.match_pos as u8);
                code.push(
                    ((self.match_pos >> 4) as u8 & 0xF0) | (self.match_len - THRESHOLD - 1) as u8,
                );
            }
            mask = mask.wrapping_shl(1);
            if mask == 0 {
                out.extend_from_slice(&code);
                code.clear();
                code.push(0);
                mask = 1;
            }
            let last = self.match_len;
            let mut i = 0;
            while i < last {
                let Some(c) = input.next() else { break };
                self.delete(s);
                self.text[s] = c;
                if s < F - 1 {
                    self.text[s + N] = c;
                }
                s = (s + 1) % N;
                r = (r + 1) % N;
                self.insert(r);
                i += 1;
            }
            while i < last {
                i += 1;
                self.delete(s);
                s = (s + 1) % N;
                r = (r + 1) % N;
                len -= 1;
                if len > 0 {
                    self.insert(r);
                }
            }
            if len == 0 {
                break;
            }
        }
        if code.len() > 1 {
            out.extend_from_slice(&code);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Deterministic test data: runs, repeats and noise.
    fn sample(n: usize) -> Vec<u8> {
        let mut x: u32 = 0x1234_5678;
        let mut v = Vec::with_capacity(n);
        while v.len() < n {
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            match x % 4 {
                0 => v.extend(std::iter::repeat_n((x >> 8) as u8, (x >> 16) as usize % 40)),
                1 if v.len() > 50 => {
                    let start = v.len() - 1 - (x >> 8) as usize % v.len().min(5000);
                    let len = (x >> 20) as usize % 30;
                    for k in 0..len {
                        v.push(v[start + k]);
                    }
                }
                _ => v.push((x >> 8) as u8),
            }
        }
        v.truncate(n);
        v
    }

    #[test]
    fn round_trips() {
        for n in [0, 1, 2, 3, 17, 18, 19, 100, 4096, 4114, 70_000] {
            let data = sample(n);
            let stream = encode(&data);
            let (tokens, out, used) = decode(&stream, data.len()).unwrap();
            assert_eq!(out, data, "size {n}");
            assert_eq!(used, stream.len(), "size {n}");
            assert_eq!(serialize(&tokens), stream, "size {n}");
        }
    }

    #[test]
    fn matches_the_zero_fill() {
        // Leading zeros come from the initial ring, so 18 of them are one reference.
        let stream = encode(&[0; 18]);
        assert_eq!(stream.len(), 3);
        assert_eq!(stream[0] & 1, 0);
    }

    #[test]
    fn sources_point_back_into_the_output() {
        let data = sample(20_000);
        let (tokens, out, _) = decode(&encode(&data), data.len()).unwrap();
        for t in tokens {
            if let Some(start) = t.source_start() {
                for k in 0..t.output_len() {
                    let src = start + k as isize;
                    let byte = if src < 0 { 0 } else { out[src as usize] };
                    assert_eq!(byte, out[t.out() + k]);
                }
            }
        }
    }

    #[test]
    fn reports_truncation_and_overrun() {
        let data = sample(1000);
        let stream = encode(&data);
        assert!(matches!(
            decode(&stream[..stream.len() - 1], 1000),
            Err(DecodeError::Truncated { .. })
        ));
        assert!(matches!(
            decode(&encode(&[0; 18]), 10),
            Err(DecodeError::Overrun { size: 10 })
        ));
    }
}
