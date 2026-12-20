//! The body of a `FUSE_SETXATTR` request: `fuse_setxattr_in` (the value's
//! size, then the Linux flags, both little-endian u32), the NUL-terminated
//! attribute name, then the value.

/// Linux `XATTR_CREATE`.
pub(super) const LINUX_XATTR_CREATE: u32 = 0x1;
/// Linux `XATTR_REPLACE`.
pub(super) const LINUX_XATTR_REPLACE: u32 = 0x2;

/// Where the parts of an accepted body are: the name is `body[8..name_end]`
/// (nonempty, no NUL) and the value `body[name_end + 1..value_end]`.
pub(super) struct SetxattrIn {
    pub(super) flags: u32,
    pub(super) name_end: usize,
    pub(super) value_end: usize,
}

/// The parts of the body, or `None` (the guest gets `EINVAL`).
pub(super) fn setxattr_in(body: &[u8]) -> Option<SetxattrIn> {
    if body.len() < 9 {
        return None;
    }
    let size = (body[0] as u32 + body[1] as u32 * 0x100 + body[2] as u32 * 0x1_0000 + body[3] as u32 * 0x100_0000) as usize;
    let flags = body[4] as u32 + body[5] as u32 * 0x100 + body[6] as u32 * 0x1_0000 + body[7] as u32 * 0x100_0000;
    // Only XATTR_CREATE and XATTR_REPLACE are defined.
    if flags & !(LINUX_XATTR_CREATE | LINUX_XATTR_REPLACE) != 0 {
        return None;
    }
    let mut name_end = 8;
    while name_end < body.len() && body[name_end] != 0 {
        name_end += 1;
    }
    if name_end == body.len() || name_end == 8 {
        return None;
    }
    let value_start = name_end + 1;
    if body.len() - value_start < size {
        return None;
    }
    Some(SetxattrIn { flags, name_end, value_end: value_start + size })
}
