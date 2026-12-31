//! Bounded staging for one console response. No allocations or device access.
use core::fmt::{self, Write};

pub struct Response {
    buf: [u8; 192],
    cursor: usize,
    len: usize,
}
impl Default for Response {
    fn default() -> Self {
        Self {
            buf: [0; 192],
            cursor: 0,
            len: 0,
        }
    }
}
impl Write for Response {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        self.append(text.as_bytes())
    }
}
impl Response {
    pub fn append(&mut self, bytes: &[u8]) -> fmt::Result {
        if self.cursor != 0 || bytes.len() > self.buf.len() - self.len {
            return Err(fmt::Error);
        }
        let end = self.len + bytes.len();
        self.buf[self.len..end].copy_from_slice(bytes);
        self.len = end;
        Ok(())
    }
    /// None is idle, Some(empty) awaits the final endpoint flush.
    pub fn pending(&self) -> Option<&[u8]> {
        (self.len != 0).then_some(&self.buf[self.cursor..self.len])
    }
    pub fn advance(&mut self, n: usize) -> fmt::Result {
        if n == 0 || n > self.len - self.cursor {
            return Err(fmt::Error);
        }
        self.cursor += n;
        Ok(())
    }
    /// Call only after the endpoint acknowledges all bytes.
    pub fn finish(&mut self) -> fmt::Result {
        if self.cursor != self.len || self.len == 0 {
            return Err(fmt::Error);
        }
        self.buf[..self.len].fill(0);
        self.len = 0;
        self.cursor = 0;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fragmented_delivery_waits_for_flush() {
        for size in 1..=64 {
            let mut r = Response::default();
            assert!(r.pending().is_none());
            writeln!(r, "BLOCK {}", 168).unwrap();
            r.append(&[0xa5; 168]).unwrap();
            assert_eq!(r.len, 178);
            let expected = r.buf;
            let mut cursor = 0;
            while cursor < 178 {
                assert!(r.finish().is_err());
                let n = size.min(178 - cursor);
                for _ in 0..15 {
                    assert_eq!(r.pending().unwrap(), &expected[cursor..178]);
                }
                r.advance(n).unwrap();
                cursor += n;
                assert!(r.append(b"interleave").is_err());
            }
            assert_eq!(r.pending(), Some(&[][..]));
            r.finish().unwrap();
            assert!(r.pending().is_none() && r.buf == [0; 192]);
        }
    }
    #[test]
    fn bad_lengths_never_advance() {
        let mut r = Response::default();
        assert!(r.finish().is_err());
        r.append(&[7; 192]).unwrap();
        assert!(r.append(b"x").is_err());
        for n in [0, 193, usize::MAX] {
            assert!(r.advance(n).is_err());
        }
        assert_eq!(r.pending().unwrap(), &[7; 192]);
    }
}
