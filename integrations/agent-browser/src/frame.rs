//! Native messaging framing: each message is a 32-bit length in the
//! machine's byte order (little endian on every machine this runs on), then
//! that many bytes of UTF-8 JSON.

use std::io::{self, Read, Write};

/// The browser refuses a message from the host larger than 1 MiB.
pub const MAX_TO_BROWSER: usize = 1024 * 1024;
/// What we accept from the browser: screenshots and PDFs can be large.
pub const MAX_FROM_BROWSER: usize = 64 * 1024 * 1024;

#[derive(Debug, thiserror::Error)]
pub enum FrameError {
    #[error("reading or writing the browser's pipe: {0}")]
    Io(#[from] io::Error),
    #[error("a message of {0} bytes is over the limit of {1}")]
    TooLarge(usize, usize),
    #[error("the pipe closed in the middle of a message")]
    Truncated,
}

/// Reads one message. `Ok(None)` is a clean end: the browser closed the pipe.
///
/// # Errors
/// On a read failure, a message over `max`, or a pipe closed mid-message.
pub fn read_frame<R: Read>(r: &mut R, max: usize) -> Result<Option<Vec<u8>>, FrameError> {
    let mut len = [0u8; 4];
    let mut got = 0usize;
    // At most four reads of at least one byte each fill the length.
    for _ in 0..4 {
        if got >= 4 {
            break;
        }
        let rest = len.get_mut(got..).ok_or(FrameError::Truncated)?;
        let n = r.read(rest)?;
        if n == 0 {
            return if got == 0 {
                Ok(None)
            } else {
                Err(FrameError::Truncated)
            };
        }
        got = got.saturating_add(n);
    }
    if got < 4 {
        return Err(FrameError::Truncated);
    }
    let size = usize::try_from(u32::from_le_bytes(len)).map_err(|_| FrameError::TooLarge(usize::MAX, max))?;
    if size > max {
        return Err(FrameError::TooLarge(size, max));
    }
    let mut buf = Vec::new();
    buf.try_reserve_exact(size)
        .map_err(|_| FrameError::TooLarge(size, max))?;
    buf.resize(size, 0);
    r.read_exact(&mut buf).map_err(|e| {
        if e.kind() == io::ErrorKind::UnexpectedEof {
            FrameError::Truncated
        } else {
            FrameError::Io(e)
        }
    })?;
    Ok(Some(buf))
}

/// Writes one message and flushes it.
///
/// # Errors
/// On a write failure, or a message over the browser's limit.
pub fn write_frame<W: Write>(w: &mut W, payload: &[u8]) -> Result<(), FrameError> {
    if payload.len() > MAX_TO_BROWSER {
        return Err(FrameError::TooLarge(payload.len(), MAX_TO_BROWSER));
    }
    let len =
        u32::try_from(payload.len()).map_err(|_| FrameError::TooLarge(payload.len(), MAX_TO_BROWSER))?;
    w.write_all(&len.to_le_bytes())?;
    w.write_all(payload)?;
    w.flush()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A reader that hands out one byte per read, as a pipe may.
    struct Trickle(Vec<u8>, usize);
    impl Read for Trickle {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            match (self.0.get(self.1), buf.first_mut()) {
                (Some(b), Some(slot)) => {
                    *slot = *b;
                    self.1 = self.1.saturating_add(1);
                    Ok(1)
                }
                _ => Ok(0),
            }
        }
    }

    #[test]
    fn round_trip() -> Result<(), FrameError> {
        let mut out = Vec::new();
        write_frame(&mut out, br#"{"a":1}"#)?;
        assert_eq!(out.get(..4), Some(&[7u8, 0, 0, 0][..]));
        let mut r = out.as_slice();
        assert_eq!(read_frame(&mut r, 100)?, Some(br#"{"a":1}"#.to_vec()));
        assert_eq!(read_frame(&mut r, 100)?, None);
        Ok(())
    }

    #[test]
    fn one_byte_at_a_time() -> Result<(), FrameError> {
        let mut out = Vec::new();
        write_frame(&mut out, b"hello")?;
        write_frame(&mut out, b"")?;
        let mut r = Trickle(out, 0);
        assert_eq!(read_frame(&mut r, 100)?, Some(b"hello".to_vec()));
        assert_eq!(read_frame(&mut r, 100)?, Some(Vec::new()));
        assert_eq!(read_frame(&mut r, 100)?, None);
        Ok(())
    }

    #[test]
    fn limits_and_truncation() {
        let big = 200u32.to_le_bytes();
        assert!(matches!(
            read_frame(&mut big.as_slice(), 100),
            Err(FrameError::TooLarge(200, 100))
        ));
        let short = [5u8, 0, 0, 0, b'a'];
        assert!(matches!(
            read_frame(&mut short.as_slice(), 100),
            Err(FrameError::Truncated)
        ));
        let half = [5u8, 0];
        assert!(matches!(
            read_frame(&mut half.as_slice(), 100),
            Err(FrameError::Truncated)
        ));
        let huge = vec![b'x'; MAX_TO_BROWSER.saturating_add(1)];
        assert!(matches!(
            write_frame(&mut Vec::new(), &huge),
            Err(FrameError::TooLarge(..))
        ));
    }
}
