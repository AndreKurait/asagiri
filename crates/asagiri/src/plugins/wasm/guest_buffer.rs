//! A guest buffer named by an `i32` pointer and length, as host offsets: the
//! pointer must be positive and the length between zero and `MAX_FRAME_BYTES`.

/// The largest JSON frame passed between the host and a wasm plugin (16 MiB).
pub(super) const MAX_FRAME_BYTES: usize = 16 << 20;

pub(super) fn guest_buffer(ptr: i32, len: i32) -> Option<(usize, usize)> {
    if ptr <= 0 || len < 0 || (len as usize) > MAX_FRAME_BYTES {
        return None;
    }
    Some((ptr as usize, len as usize))
}
