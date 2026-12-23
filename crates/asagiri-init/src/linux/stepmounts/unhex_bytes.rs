//! The bytes a hex text spells, or none if it is not hex: an even number of
//! digits `0-9`, `a-f` or `A-F`, two to a byte, the high one first. Any
//! other byte, each byte of a multi-byte character included, is refused.

pub(super) fn unhex_bytes(b: &[u8]) -> Option<Vec<u8>> {
    if !b.len().is_multiple_of(2) {
        return None;
    }
    let mut out = Vec::with_capacity(b.len() / 2);
    let mut high = 0u8;
    let mut index = 0usize;
    while index < b.len() {
        let c = b[index];
        let digit = match c {
            b'0'..=b'9' => c - b'0',
            b'a'..=b'f' => c - b'a' + 10,
            b'A'..=b'F' => c - b'A' + 10,
            _ => return None,
        };
        if index.is_multiple_of(2) {
            high = digit;
        } else {
            out.push(high * 16 + digit);
        }
        index += 1;
    }
    Some(out)
}
