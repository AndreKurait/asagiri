//! The bytes a string of hexadecimal digit pairs spells (forge_mgr.rs's
//! `decode_hex`). Proved for every input by proofs/asagiri-forge-mgr-hex-bytes.rs.

/// Each pair of ASCII hex digits (either case) is one byte, high digit first.
/// None for an odd length or any other byte (a sign, a space, non-ASCII).
pub(super) fn hex_bytes(s: &[u8]) -> Option<Vec<u8>> {
    let mut out: Vec<u8> = Vec::new();
    let mut high = 0u8;
    let mut pending = false;
    let mut index = 0usize;
    while index < s.len() {
        let c = s[index];
        let digit = match c {
            b'0'..=b'9' => c - b'0',
            b'a'..=b'f' => c - b'a' + 10,
            b'A'..=b'F' => c - b'A' + 10,
            _ => return None,
        };
        if pending {
            out.push(high * 16 + digit);
        } else {
            high = digit;
        }
        pending = !pending;
        index += 1;
    }
    if pending {
        return None;
    }
    Some(out)
}
