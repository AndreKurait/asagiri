//! One step of the netlink attribute walk (`attrs`): whether an attribute
//! whose header says `len` bytes fits in the `remaining` bytes, and where
//! the next one starts. The caller reads the header; this decides on it.

pub(super) fn attr_next(len: u16, remaining: usize) -> Option<usize> {
    let len = len as usize;
    if len < 4 || len > remaining {
        return None;
    }
    // Attributes are padded to four bytes; the last one may end unpadded.
    Some(std::cmp::min((len + 3) & !3, remaining))
}
