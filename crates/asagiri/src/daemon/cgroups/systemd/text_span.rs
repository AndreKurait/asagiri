//! Where a D-Bus string or signature lies in a message buffer.

/// Why a string or signature cannot be read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ReadFault {
    /// The buffer ends before the length, the text or its NUL.
    Truncated,
    /// The byte after the text is not NUL.
    Unterminated,
}

/// The text bytes `buf[start..end]` of the string (`wide`: a 4-aligned
/// 32-bit length in the message's byte order, little-endian when `le`) or
/// signature (a one-byte length) at `pos`; the NUL that ends it is at `end`.
pub(super) fn text_span(buf: &[u8], pos: usize, le: bool, wide: bool) -> Result<(usize, usize), ReadFault> {
    let len = buf.len();
    let (start, size) = if wide {
        let mut at = pos;
        let rem = at % 4;
        if rem != 0 {
            if len.saturating_sub(at) < 4 - rem {
                return Err(ReadFault::Truncated);
            }
            at += 4 - rem;
        }
        if len.saturating_sub(at) < 4 {
            return Err(ReadFault::Truncated);
        }
        let word = if le {
            (buf[at] as u32) | ((buf[at + 1] as u32) << 8) | ((buf[at + 2] as u32) << 16) | ((buf[at + 3] as u32) << 24)
        } else {
            ((buf[at] as u32) << 24) | ((buf[at + 1] as u32) << 16) | ((buf[at + 2] as u32) << 8) | (buf[at + 3] as u32)
        };
        (at + 4, word as usize)
    } else {
        if len.saturating_sub(pos) < 1 {
            return Err(ReadFault::Truncated);
        }
        (pos + 1, buf[pos] as usize)
    };
    if len.saturating_sub(start) < size {
        return Err(ReadFault::Truncated);
    }
    let end = start + size;
    if len.saturating_sub(end) < 1 {
        return Err(ReadFault::Truncated);
    }
    if buf[end] != 0 {
        return Err(ReadFault::Unterminated);
    }
    Ok((start, end))
}
