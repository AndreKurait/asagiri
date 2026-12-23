//! The file size a `FUSE_FALLOCATE` with mode 0 asks for: `offset + length`
//! when an `off_t` can hold it, `None` (the guest gets `EFBIG`) otherwise.

pub(super) fn fallocate_target(offset: u64, length: u64) -> Option<i64> {
    match offset.checked_add(length) {
        Some(end) if end <= i64::MAX as u64 => Some(end as i64),
        _ => None,
    }
}
