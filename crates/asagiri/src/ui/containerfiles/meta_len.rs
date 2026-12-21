//! The bytes a PAX or GNU long-name record takes in an archive: its size
//! and `pad` (the parent's `padding`) to the next 512-byte block, or `None`
//! for a size past [`MAX_META`], which is refused before anything that size
//! is allocated.

/// The largest PAX or GNU long-name record read, as a bad archive's size
/// field must not make one allocate without bound.
const MAX_META: u64 = 1 << 20;

pub(super) fn meta_len(size: u64, pad: impl Fn(u64) -> usize) -> Option<usize> {
    if size > MAX_META {
        return None;
    }
    Some(size as usize + pad(size))
}
