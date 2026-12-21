//! The `mount(2)` flags a mountinfo option string names.
//!
//! The values are Linux's; `container.rs` checks each against `libc` at compile time.

/// Linux `MS_NOSUID`.
pub(super) const MS_NOSUID: u64 = 0x2;
/// Linux `MS_NODEV`.
pub(super) const MS_NODEV: u64 = 0x4;
/// Linux `MS_NOEXEC`.
pub(super) const MS_NOEXEC: u64 = 0x8;
/// Linux `MS_NOATIME`.
pub(super) const MS_NOATIME: u64 = 0x400;
/// Linux `MS_NODIRATIME`.
pub(super) const MS_NODIRATIME: u64 = 0x800;
/// Linux `MS_RELATIME`.
pub(super) const MS_RELATIME: u64 = 0x20_0000;
/// Linux `MS_STRICTATIME`.
pub(super) const MS_STRICTATIME: u64 = 0x100_0000;

/// The OR of the flags of the comma-separated words of `opts` (as
/// `str::split(',')` cuts them) that are exactly `nosuid`, `nodev`,
/// `noexec`, `noatime`, `nodiratime`, `relatime` or `strictatime`; every
/// other word (`rw`, `ro`, `mode=755`) adds nothing.
// The words stay byte arrays, the form the proof reads.
#[allow(clippy::byte_char_slices)]
pub(super) fn mount_opts_bits(opts: &[u8]) -> u64 {
    let mut f = 0;
    let mut start = 0usize;
    loop {
        // The word from `start` to the next `,` or the end.
        let mut end = start;
        while end < opts.len() && opts[end] != b',' {
            end += 1;
        }
        let w = &opts[start..end];
        if w == [b'n', b'o', b's', b'u', b'i', b'd'] {
            f |= MS_NOSUID;
        } else if w == [b'n', b'o', b'd', b'e', b'v'] {
            f |= MS_NODEV;
        } else if w == [b'n', b'o', b'e', b'x', b'e', b'c'] {
            f |= MS_NOEXEC;
        } else if w == [b'n', b'o', b'a', b't', b'i', b'm', b'e'] {
            f |= MS_NOATIME;
        } else if w == [b'n', b'o', b'd', b'i', b'r', b'a', b't', b'i', b'm', b'e'] {
            f |= MS_NODIRATIME;
        } else if w == [b'r', b'e', b'l', b'a', b't', b'i', b'm', b'e'] {
            f |= MS_RELATIME;
        } else if w == [b's', b't', b'r', b'i', b'c', b't', b'a', b't', b'i', b'm', b'e'] {
            f |= MS_STRICTATIME;
        }
        if end == opts.len() {
            return f;
        }
        start = end + 1;
    }
}
