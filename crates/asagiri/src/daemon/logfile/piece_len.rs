//! Where the next record cut from a chunk of container output ends.

/// Docker splits lines longer than this into several messages.
pub(super) const MAX_LINE: usize = 16 * 1024;

/// The length of the first record in `rest`: through its first newline, or
/// all of it when it has none, but never more than `MAX_LINE` bytes.
pub(super) fn piece_len(rest: &[u8]) -> usize {
    let mut index = 0usize;
    while index < rest.len() && index < MAX_LINE && (index == 0 || rest[index - 1] != b'\n') {
        index += 1;
    }
    index
}
