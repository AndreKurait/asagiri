//! Check a FUSE name: it ends at the first NUL (or the end of the body) and
//! must be one path component, never empty, `.`, `..` or containing `/`.

/// Linux `EINVAL`.
pub(super) const LINUX_EINVAL: i32 = 22;

/// The length of the accepted name, or `LINUX_EINVAL`.
pub(super) fn valid_name_len(raw: &[u8]) -> Result<usize, i32> {
    let mut len = 0;
    while len < raw.len() && raw[len] != 0 {
        len += 1;
    }
    if len == 0 || (len == 1 && raw[0] == b'.') || (len == 2 && raw[0] == b'.' && raw[1] == b'.') {
        return Err(LINUX_EINVAL);
    }
    let mut index = 0;
    while index < len {
        if raw[index] == b'/' {
            return Err(LINUX_EINVAL);
        }
        index += 1;
    }
    Ok(len)
}
