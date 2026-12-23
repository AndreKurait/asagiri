//! Whether `len` bytes from offset `start` lie inside a linear memory of
//! `mem_size` bytes, without overflowing the end offset.

pub(super) fn span_fits(start: usize, len: usize, mem_size: usize) -> bool {
    match start.checked_add(len) {
        Some(end) => end <= mem_size,
        None => false,
    }
}
