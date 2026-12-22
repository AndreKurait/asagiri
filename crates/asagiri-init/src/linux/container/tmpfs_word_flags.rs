//! A tmpfs's mount flags from its flag words.
//!
//! The values are Linux's; `container.rs` checks each against `libc` at compile time.

/// Linux `MS_RDONLY`.
pub(super) const MS_RDONLY: u64 = 1;
/// Linux `MS_NOSUID`.
pub(super) const MS_NOSUID: u64 = 2;
/// Linux `MS_NODEV`.
pub(super) const MS_NODEV: u64 = 4;
/// Linux `MS_NOEXEC`.
pub(super) const MS_NOEXEC: u64 = 8;
/// Linux `MS_NOATIME`.
pub(super) const MS_NOATIME: u64 = 1024;

/// The flags of `words`, taken in order so that a later word wins: `exec`
/// after Docker's default `noexec` clears it. `ro`, `noexec`, `nosuid`,
/// `nodev` and `noatime` set their flag, `rw`, `exec`, `suid`, `dev` and
/// `atime` clear it, and every other word changes nothing.
pub(super) fn tmpfs_word_flags(words: &[&str]) -> u64 {
    let mut f = 0;
    let mut index = 0;
    while index < words.len() {
        let w = words[index];
        if w == "ro" {
            f |= MS_RDONLY;
        } else if w == "rw" {
            f &= !MS_RDONLY;
        } else if w == "noexec" {
            f |= MS_NOEXEC;
        } else if w == "exec" {
            f &= !MS_NOEXEC;
        } else if w == "nosuid" {
            f |= MS_NOSUID;
        } else if w == "suid" {
            f &= !MS_NOSUID;
        } else if w == "nodev" {
            f |= MS_NODEV;
        } else if w == "dev" {
            f &= !MS_NODEV;
        } else if w == "noatime" {
            f |= MS_NOATIME;
        } else if w == "atime" {
            f &= !MS_NOATIME;
        }
        index += 1;
    }
    f
}
