//! A blob's modification time as the (seconds, nanoseconds) pair the diff-id
//! cache keeps: `secs` and `nanos` are its distance from the Unix epoch,
//! `before_epoch` says on which side. The seconds are rounded down, so the
//! nanoseconds are always in 0..1_000_000_000 and two different times never
//! give the same pair. None when the seconds do not fit an i64.

pub(super) fn mtime_stamp(secs: u64, nanos: u32, before_epoch: bool) -> Option<(i64, u32)> {
    if secs > i64::MAX as u64 {
        return None;
    }
    let whole = secs as i64;
    if !before_epoch {
        return Some((whole, nanos));
    }
    if nanos == 0 {
        return Some((-whole, 0));
    }
    if whole == i64::MAX {
        return None;
    }
    Some((-(whole + 1), 1_000_000_000 - nanos))
}
