//! The `lo_file_name` field of `struct loop_info64` for a backing file: the
//! first `LO_NAME_SIZE - 1` bytes of its path at most and zeros after them,
//! so the kernel always finds a terminating NUL in the last byte.

/// `LO_NAME_SIZE` of Linux `<uapi/linux/loop.h>`.
pub(super) const LO_NAME_SIZE: usize = 64;

pub(super) fn loop_file_name(backing: &[u8]) -> [u8; LO_NAME_SIZE] {
    let mut name = [0u8; LO_NAME_SIZE];
    let n = std::cmp::min(backing.len(), LO_NAME_SIZE - 1);
    let mut index = 0;
    while index < n {
        name[index] = backing[index];
        index += 1;
    }
    name
}
