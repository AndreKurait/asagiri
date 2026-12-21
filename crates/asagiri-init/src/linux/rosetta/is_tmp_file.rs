//! Whether a layer path is the Rosetta runtime's file in /tmp.

/// `tmp/rosetta.`, the part before `<pid>.<uid>`.
const PREFIX: [u8; 12] = [b't', b'm', b'p', b'/', b'r', b'o', b's', b'e', b't', b't', b'a', b'.'];

/// `tmp/rosetta.<pid>.<uid>`, the runtime's file in /tmp: two nonempty runs
/// of ASCII digits split by the only dot after the prefix.
// Verus has no specification of u8::is_ascii_digit; the byte range says the same.
#[allow(clippy::manual_is_ascii_check)]
pub fn is_tmp_file(rel: &[u8]) -> bool {
    if rel.len() < 12 {
        return false;
    }
    let mut index = 0usize;
    while index < 12 {
        if rel[index] != PREFIX[index] {
            return false;
        }
        index += 1;
    }
    // The dot between <pid> and <uid>; 0 while none was seen.
    let mut dot = 0usize;
    while index < rel.len() {
        if rel[index] == b'.' {
            if dot != 0 || index == 12 {
                return false;
            }
            dot = index;
        } else if !matches!(rel[index], b'0'..=b'9') {
            return false;
        }
        index += 1;
    }
    dot != 0 && dot + 1 < rel.len()
}
