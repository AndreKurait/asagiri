//! The next datagram in a UDP session's stream from the host: frames of a
//! big-endian `u16` length and that many bytes. A frame that could never fit
//! a buffer of `limit` bytes is refused rather than waited for, since it
//! would stop the relay for good.

/// What the head of the host's stream holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Frame {
    /// Not all of the next frame has arrived yet.
    Partial,
    /// The next frame is longer than `limit` with its length.
    TooLong,
    /// A whole datagram of this many bytes follows the 2-byte length.
    Datagram(usize),
}

pub(super) fn next_frame(buf: &[u8], limit: usize) -> Frame {
    if buf.len() < 2 {
        return Frame::Partial;
    }
    let len = buf[0] as usize * 256 + buf[1] as usize;
    if 2 + len > limit {
        return Frame::TooLong;
    }
    if buf.len() < 2 + len {
        return Frame::Partial;
    }
    Frame::Datagram(len)
}
