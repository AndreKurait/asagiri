//! A terminal size from a client's resize message: both numbers must fit
//! in `u16`, so a larger one is refused instead of being truncated.

pub(super) fn resize_dims(height: u64, width: u64) -> Option<(u16, u16)> {
    Some((u16::try_from(height).ok()?, u16::try_from(width).ok()?))
}
