//! The `fchown` errors runc lets a start through with.
//!
//! The values are Linux's; `container.rs` checks each against `libc` at compile time.

/// Linux `EPERM`.
pub(super) const EPERM: i32 = 1;
/// Linux `EINVAL`.
pub(super) const EINVAL: i32 = 22;
/// Linux `EROFS`.
pub(super) const EROFS: i32 = 30;

/// Whether a failed `fchown` with this errno lets the start go on: EINVAL (the
/// group isn't mapped), EPERM (the owner isn't mapped), EROFS (read-only). An
/// error with no errno, or any other, fails the start.
pub(super) fn chown_errno_refused(errno: Option<i32>) -> bool {
    match errno {
        Some(e) => e == EINVAL || e == EPERM || e == EROFS,
        None => false,
    }
}
