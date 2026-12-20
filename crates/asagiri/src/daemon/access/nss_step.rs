//! What one reentrant NSS lookup call (getpwuid_r and the like) means: a
//! record, no record, a buffer too small (grown by doubling up to 256 MiB),
//! or a failure. A directory outage must never read as a missing record.

/// Linux `ERANGE`: the buffer is too small for the record.
pub(super) const ERANGE: i32 = 34;
/// Linux `ENOENT`.
pub(super) const ENOENT: i32 = 2;
/// Linux `ESRCH`.
pub(super) const ESRCH: i32 = 3;
/// The buffer is doubled only while it is smaller than this (256 MiB, 1 << 28).
pub(super) const MAX_GROW_FROM: usize = 0x1000_0000;

/// The outcome of one lookup call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum NssStep {
    /// No such account or group.
    Absent,
    /// The record was filled in.
    Found,
    /// Call again with a buffer of this size.
    Grow(usize),
    /// The lookup failed with this error code.
    Fail(i32),
}

pub(super) fn nss_step(ret: i32, out_is_null: bool, size: usize, missing_is_absent: bool) -> NssStep {
    if ret == 0 {
        return if out_is_null { NssStep::Absent } else { NssStep::Found };
    }
    if ret == ERANGE && size < MAX_GROW_FROM {
        return NssStep::Grow(size * 2);
    }
    if missing_is_absent && (ret == ENOENT || ret == ESRCH) {
        return NssStep::Absent;
    }
    NssStep::Fail(ret)
}
