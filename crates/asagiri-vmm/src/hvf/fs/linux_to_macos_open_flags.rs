//! Translate the open flags of a Linux arm64 guest into Darwin open flags.
//!
//! The `MACOS_O_*` values are Darwin's; `fs.rs` checks each against `libc` at compile time.

/// Linux `O_ACCMODE`.
pub(super) const LINUX_O_ACCMODE: u32 = 0o3;
/// Linux arm64 `O_CREAT`.
pub(super) const LINUX_O_CREAT: u32 = 0o100;
/// Linux arm64 `O_EXCL`.
pub(super) const LINUX_O_EXCL: u32 = 0o200;
/// Linux arm64 `O_TRUNC`.
pub(super) const LINUX_O_TRUNC: u32 = 0o1000;
/// Linux arm64 `O_APPEND`.
pub(super) const LINUX_O_APPEND: u32 = 0o2000;
/// Linux arm64 `O_NONBLOCK`.
pub(super) const LINUX_O_NONBLOCK: u32 = 0o4000;
/// Linux arm64 `O_DIRECTORY`.
pub(super) const LINUX_O_DIRECTORY: u32 = 0o40000;
/// Linux arm64 `O_NOFOLLOW`.
pub(super) const LINUX_O_NOFOLLOW: u32 = 0o100000;

/// Darwin `O_RDONLY`.
pub(super) const MACOS_O_RDONLY: i32 = 0x0;
/// Darwin `O_WRONLY`.
pub(super) const MACOS_O_WRONLY: i32 = 0x1;
/// Darwin `O_RDWR`.
pub(super) const MACOS_O_RDWR: i32 = 0x2;
/// Darwin `O_NONBLOCK`.
pub(super) const MACOS_O_NONBLOCK: i32 = 0x4;
/// Darwin `O_APPEND`.
pub(super) const MACOS_O_APPEND: i32 = 0x8;
/// Darwin `O_NOFOLLOW`.
pub(super) const MACOS_O_NOFOLLOW: i32 = 0x100;
/// Darwin `O_CREAT`.
pub(super) const MACOS_O_CREAT: i32 = 0x200;
/// Darwin `O_TRUNC`.
pub(super) const MACOS_O_TRUNC: i32 = 0x400;
/// Darwin `O_EXCL`.
pub(super) const MACOS_O_EXCL: i32 = 0x800;
/// Darwin `O_DIRECTORY`.
pub(super) const MACOS_O_DIRECTORY: i32 = 0x100000;

/// The access mode (3, which Linux reserves, opens read-only) and each of the
/// seven flags below, carried over bit for bit.
pub fn linux_to_macos_open_flags(lf: u32) -> i32 {
    let access = match lf & LINUX_O_ACCMODE {
        1 => MACOS_O_WRONLY,
        2 => MACOS_O_RDWR,
        _ => MACOS_O_RDONLY,
    };
    let creat = if lf & LINUX_O_CREAT != 0 { MACOS_O_CREAT } else { 0 };
    let excl = if lf & LINUX_O_EXCL != 0 { MACOS_O_EXCL } else { 0 };
    let trunc = if lf & LINUX_O_TRUNC != 0 { MACOS_O_TRUNC } else { 0 };
    let append = if lf & LINUX_O_APPEND != 0 { MACOS_O_APPEND } else { 0 };
    let nonblock = if lf & LINUX_O_NONBLOCK != 0 { MACOS_O_NONBLOCK } else { 0 };
    let directory = if lf & LINUX_O_DIRECTORY != 0 { MACOS_O_DIRECTORY } else { 0 };
    let nofollow = if lf & LINUX_O_NOFOLLOW != 0 { MACOS_O_NOFOLLOW } else { 0 };
    // Every other Linux bit (O_SYNC, O_DSYNC, O_DIRECT, O_LARGEFILE, O_CLOEXEC, O_PATH) is dropped.
    access | creat | excl | trunc | append | nonblock | directory | nofollow
}
