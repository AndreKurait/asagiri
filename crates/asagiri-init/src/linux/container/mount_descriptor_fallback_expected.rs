//! Which `open_tree`/`move_mount` errors fall back to `mount(2)` silently.
//!
//! The values are Linux's; `container.rs` checks each against `libc` at compile time.

/// Linux `EPERM`.
pub(super) const EPERM: i32 = 1;
/// Linux `EACCES`.
pub(super) const EACCES: i32 = 13;
/// Linux `ENOTDIR`.
pub(super) const ENOTDIR: i32 = 20;
/// Linux `EISDIR`.
pub(super) const EISDIR: i32 = 21;
/// Linux `ENOSYS`.
pub(super) const ENOSYS: i32 = 38;
/// Linux `EOPNOTSUPP`.
pub(super) const EOPNOTSUPP: i32 = 95;

/// Whether `errno` from `open_tree`/`move_mount` is an expected reason to fall
/// back to legacy `mount(2)` silently (pre-5.2 kernel, restricted seccomp or
/// user namespace, unsupported filesystem, or file/dir type mismatch).
pub(super) fn mount_descriptor_fallback_expected(errno: i32) -> bool {
    errno == ENOSYS || errno == EPERM || errno == EACCES || errno == EOPNOTSUPP || errno == ENOTDIR || errno == EISDIR
}
