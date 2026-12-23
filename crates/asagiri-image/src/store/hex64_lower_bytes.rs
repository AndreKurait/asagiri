//! A store file name that is a blob's hex digest: exactly 64 hex digits of
//! either case, given back in lowercase.

pub(super) fn hex64_lower_bytes(name: &[u8]) -> Option<Vec<u8>> {
    if name.len() != 64 {
        return None;
    }
    let mut out = Vec::with_capacity(64);
    let mut index = 0usize;
    while index < name.len() {
        let b = name[index];
        match b {
            b'0'..=b'9' | b'a'..=b'f' => out.push(b),
            b'A'..=b'F' => out.push(b + 32),
            _ => return None,
        }
        index += 1;
    }
    Some(out)
}
