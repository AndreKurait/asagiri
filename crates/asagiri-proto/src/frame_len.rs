//! The total size of a plain frame, read from its 4-byte length prefix.

/// Largest frame either side will accept. Anything bigger is a protocol error,
/// which keeps a misbehaving peer from making us allocate without bound.
pub const MAX_FRAME: usize = 1 << 20;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DecodeError {
    TooLarge(usize),
    UnknownKind(u16),
    Truncated,
    BadUtf8,
}

/// Returns the total size of the frame at the start of `buf` once its header
/// is available, so readers can size exactly one read for the body.
// The prover reads the two comparisons; `RangeInclusive::contains` has no specification there.
#[allow(clippy::manual_range_contains)]
pub fn frame_len(header: &[u8; 4]) -> Result<usize, DecodeError> {
    let len = ((header[0] as u32) | ((header[1] as u32) << 8) | ((header[2] as u32) << 16) | ((header[3] as u32) << 24)) as usize;
    if len < 2 || len > MAX_FRAME - 4 {
        return Err(DecodeError::TooLarge(len));
    }
    Ok(len + 4)
}
