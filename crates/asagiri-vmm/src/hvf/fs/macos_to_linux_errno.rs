//! Translate a macOS (Darwin) errno into the Linux errno the guest expects.
//!
//! The `MACOS_*` values are Darwin's; `fs.rs` checks each against `libc` at compile time.

/// Darwin `EDEADLK`.
pub(super) const MACOS_EDEADLK: i32 = 11;
/// Darwin `EAGAIN` (and `EWOULDBLOCK`).
pub(super) const MACOS_EAGAIN: i32 = 35;
/// Darwin `ENOTSUP`.
pub(super) const MACOS_ENOTSUP: i32 = 45;
/// Darwin `ELOOP`.
pub(super) const MACOS_ELOOP: i32 = 62;
/// Darwin `ENAMETOOLONG`.
pub(super) const MACOS_ENAMETOOLONG: i32 = 63;
/// Darwin `ENOTEMPTY`.
pub(super) const MACOS_ENOTEMPTY: i32 = 66;
/// Darwin `EDQUOT`.
pub(super) const MACOS_EDQUOT: i32 = 69;
/// Darwin `ENOSYS`.
pub(super) const MACOS_ENOSYS: i32 = 78;
/// Darwin `EILSEQ`.
pub(super) const MACOS_EILSEQ: i32 = 92;
/// Darwin `ENOATTR`.
pub(super) const MACOS_ENOATTR: i32 = 93;
/// Darwin `EOPNOTSUPP`.
pub(super) const MACOS_EOPNOTSUPP: i32 = 102;

/// Linux `EIO`.
pub(super) const LINUX_EIO: i32 = 5;
/// Linux `EAGAIN`.
pub(super) const LINUX_EAGAIN: i32 = 11;
/// Linux `EDEADLK`.
pub(super) const LINUX_EDEADLK: i32 = 35;
/// Linux `ENAMETOOLONG`.
pub(super) const LINUX_ENAMETOOLONG: i32 = 36;
/// Linux `ENOSYS`.
pub(super) const LINUX_ENOSYS: i32 = 38;
/// Linux `ENOTEMPTY`.
pub(super) const LINUX_ENOTEMPTY: i32 = 39;
/// Linux `ELOOP`.
pub(super) const LINUX_ELOOP: i32 = 40;
/// Linux `ENODATA`.
pub(super) const LINUX_ENODATA: i32 = 61;
/// Linux `EILSEQ`.
pub(super) const LINUX_EILSEQ: i32 = 84;
/// Linux `EOPNOTSUPP`.
pub(super) const LINUX_EOPNOTSUPP: i32 = 95;
/// Linux `EDQUOT`.
pub(super) const LINUX_EDQUOT: i32 = 122;

/// Darwin and Linux agree on 1..=34 except 11 (Darwin `EDEADLK`, Linux `EAGAIN`).
pub(super) fn macos_to_linux_errno(e: i32) -> i32 {
    match e {
        MACOS_EAGAIN => LINUX_EAGAIN,
        MACOS_EDEADLK => LINUX_EDEADLK,
        MACOS_ENAMETOOLONG => LINUX_ENAMETOOLONG,
        MACOS_ENOTEMPTY => LINUX_ENOTEMPTY,
        MACOS_ENOSYS => LINUX_ENOSYS,
        MACOS_ENOTSUP | MACOS_EOPNOTSUPP => LINUX_EOPNOTSUPP,
        MACOS_ELOOP => LINUX_ELOOP,
        MACOS_EDQUOT => LINUX_EDQUOT,
        MACOS_ENOATTR => LINUX_ENODATA,
        MACOS_EILSEQ => LINUX_EILSEQ,
        other if other > 0 && other <= 34 => other,
        _ => LINUX_EIO,
    }
}
