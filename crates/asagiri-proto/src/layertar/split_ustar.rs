//! Go's `splitUSTARPath`: where a long ASCII name splits into a USTAR prefix
//! and name.

/// Go's `splitUSTARPath`.
pub(super) fn split_ustar(name: &[u8]) -> Option<(&[u8], &[u8])> {
    let mut len = name.len();
    if len <= 100 {
        return None;
    }
    let mut index = 0;
    while index < name.len() {
        if name[index] >= 0x80 {
            return None;
        }
        index += 1;
    }
    if len > 156 {
        len = 156;
    } else if name[len - 1] == b'/' {
        len -= 1;
    }
    // The last '/' in name[..len], as `rposition` finds it.
    let mut slash = len;
    while slash > 0 && name[slash - 1] != b'/' {
        slash -= 1;
    }
    if slash == 0 {
        return None;
    }
    let i = slash - 1;
    let (nlen, plen) = (name.len() - i - 1, i);
    if i == 0 || nlen > 100 || nlen == 0 || plen > 155 {
        return None;
    }
    // name[i] is the '/' between the two parts.
    Some((&name[..i], &name[i + 1..]))
}
