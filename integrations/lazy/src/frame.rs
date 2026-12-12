//! Newline-delimited framing with a hard size limit.

use std::io::{self, BufRead, ErrorKind};

/// Largest message the shim will hold in memory.
pub const MAX_MESSAGE: usize = 64 * 1024 * 1024;
/// How many bytes of an oversized line are skipped before the stream is
/// given up on.
const MAX_SKIP: usize = 1024 * 1024 * 1024;

/// One read from a stream.
#[derive(Debug, PartialEq, Eq)]
pub enum Frame {
    /// A line without its newline (and without a trailing carriage return).
    Line(Vec<u8>),
    /// A line longer than the limit; its bytes were dropped.
    TooLong,
    /// The stream ended.
    Eof,
}

fn finish(mut line: Vec<u8>, too_long: bool, at_eof: bool) -> Frame {
    if too_long {
        return Frame::TooLong;
    }
    if at_eof && line.is_empty() {
        return Frame::Eof;
    }
    if line.last() == Some(&b'\r') {
        line.pop();
    }
    Frame::Line(line)
}

/// Reads one newline-terminated frame of at most `max` bytes.
///
/// # Errors
///
/// Returns the reader's error, `OutOfMemory` when the line cannot be
/// buffered, or `InvalidData` when an oversized line runs past the skip limit.
pub fn read_frame<R: BufRead>(reader: &mut R, max: usize) -> io::Result<Frame> {
    let mut line = Vec::new();
    let mut too_long = false;
    let limit = max.saturating_add(MAX_SKIP);
    let mut seen: usize = 0;
    // Every pass consumes at least one byte or returns, so `limit` bounds it.
    for _ in 0..=limit {
        let chunk = match reader.fill_buf() {
            Ok(chunk) => chunk,
            Err(e) if e.kind() == ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        };
        if chunk.is_empty() {
            return Ok(finish(line, too_long, true));
        }
        let newline = chunk.iter().position(|b| *b == b'\n');
        let part = newline.and_then(|i| chunk.get(..i)).unwrap_or(chunk);
        let used = if newline.is_some() {
            part.len().saturating_add(1)
        } else {
            part.len()
        };
        if !too_long {
            if line.len().saturating_add(part.len()) > max {
                too_long = true;
                line = Vec::new();
            } else {
                line.try_reserve(part.len())
                    .map_err(|_| io::Error::from(ErrorKind::OutOfMemory))?;
                line.extend_from_slice(part);
            }
        }
        reader.consume(used);
        if newline.is_some() {
            return Ok(finish(line, too_long, false));
        }
        seen = seen.saturating_add(used);
        if seen > limit {
            break;
        }
    }
    Err(io::Error::new(ErrorKind::InvalidData, "line never ended"))
}

#[cfg(test)]
mod tests {
    use super::{Frame, read_frame};
    use std::io::{BufReader, Cursor};

    #[test]
    fn splits_lines_and_drops_oversized_ones() {
        let data = b"{\"a\":1}\r\n0123456789abc\nok\nlast".to_vec();
        let mut reader = BufReader::with_capacity(4, Cursor::new(data));
        let frames: Vec<Frame> = (0..6)
            .filter_map(|_| read_frame(&mut reader, 10).ok())
            .collect();
        assert_eq!(
            frames,
            vec![
                Frame::Line(b"{\"a\":1}".to_vec()),
                Frame::TooLong,
                Frame::Line(b"ok".to_vec()),
                Frame::Line(b"last".to_vec()),
                Frame::Eof,
                Frame::Eof,
            ]
        );
    }
}
