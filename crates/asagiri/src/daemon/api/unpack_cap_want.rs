//! How many bytes the import's unpack cap (`UnpackCap`) asks its reader for
//! in one read: as many as the buffer holds, but never more than is left of
//! the limit, so the bytes handed on never add up to more than the limit.

pub(super) fn unpack_cap_want(buf_len: usize, left: u64) -> usize {
    std::cmp::min(buf_len as u64, left) as usize
}
