//! Standard base64 as `base64.channel.k8s.io` clients send it: empty input
//! is empty; otherwise the length is a multiple of four, every digit is in
//! the alphabet, and `=` pads only the last group, as its fourth or as its
//! third and fourth digit. The unused bits before the padding are not
//! checked. `value` is the parent's base64_value. The Verus contract uses
//! this body.

pub(super) fn decode_base64(s: &[u8], value: impl Fn(u8) -> Option<u8>) -> Option<Vec<u8>> {
    if s.is_empty() {
        return Some(Vec::new());
    }
    if !s.len().is_multiple_of(4) {
        return None;
    }
    let mut out = Vec::with_capacity((s.len() / 4) * 3);
    let mut i = 0;
    while i < s.len() {
        let last = i + 4 == s.len();
        let a = value(s[i])?;
        let b = value(s[i + 1])?;
        let pad2 = s[i + 2] == b'=';
        let pad3 = s[i + 3] == b'=';
        if (pad2 || pad3) && !last {
            return None;
        }
        if pad2 && !pad3 {
            return None;
        }
        let c = if pad2 { 0 } else { value(s[i + 2])? };
        let d = if pad3 { 0 } else { value(s[i + 3])? };
        let n = ((a as u32) << 18) | ((b as u32) << 12) | ((c as u32) << 6) | (d as u32);
        out.push((n >> 16) as u8);
        if !pad2 {
            out.push((n >> 8) as u8);
        }
        if !pad3 {
            out.push(n as u8);
        }
        i += 4;
    }
    Some(out)
}
