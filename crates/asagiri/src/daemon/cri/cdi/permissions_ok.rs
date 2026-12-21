//! The rule for a CDI `deviceNodes` entry's `permissions` that is not
//! empty: each of `r`, `w` and `m` at most once, in any order, and nothing
//! else. The Verus contract uses this body.

pub(super) fn permissions_ok(raw: &[u8]) -> bool {
    let mut r = false;
    let mut w = false;
    let mut m = false;
    let mut index = 0;
    while index < raw.len() {
        let byte = raw[index];
        if byte == b'r' && !r {
            r = true;
        } else if byte == b'w' && !w {
            w = true;
        } else if byte == b'm' && !m {
            m = true;
        } else {
            return false;
        }
        index += 1;
    }
    true
}
