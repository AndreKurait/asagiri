//! Whether a failed write to `cgroup.kill` lets the stop fall back to
//! signaling each process through a pidfd: only when the kernel has no such
//! control. Any other error (permission, read-only, I/O) fails the stop.
//! Linux's errno values are written out so the proof sees them; they are
//! the same on every Linux target Asagiri builds.

/// `ENOENT`: the kernel has no `cgroup.kill` (before Linux 5.14).
const ENOENT: i32 = 2;
/// `EOPNOTSUPP`: the control exists but is not supported here.
const EOPNOTSUPP: i32 = 95;

pub(super) fn fallback_errno(errno: Option<i32>) -> bool {
    matches!(errno, Some(ENOENT | EOPNOTSUPP))
}
