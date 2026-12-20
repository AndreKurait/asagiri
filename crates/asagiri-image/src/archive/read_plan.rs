//! How one `read` of a byte-capped archive stream proceeds: from the
//! caller's buffer length, the bytes delivered so far and the limit alone.

/// What one read of a capped stream does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ReadPlan {
    /// The caller's buffer is empty: return 0 without reading.
    Nothing,
    /// The limit is reached: read one byte to tell a clean end from a
    /// stream that is too long.
    Probe,
    /// Read at most this many bytes into the caller's buffer.
    Take(usize),
}

/// The plan for a buffer of `buf_len` bytes after `read` of at most `limit`
/// bytes were delivered.
pub(super) fn read_plan(buf_len: usize, read: u64, limit: u64) -> ReadPlan {
    if buf_len == 0 {
        return ReadPlan::Nothing;
    }
    let remaining = limit.saturating_sub(read);
    if remaining == 0 {
        return ReadPlan::Probe;
    }
    ReadPlan::Take((buf_len as u64).min(remaining) as usize)
}
