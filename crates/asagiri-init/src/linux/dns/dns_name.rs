//! Whether the bytes `n` can be a name in the network's DNS: non-empty, at
//! most 253 bytes, labels of 1 to 63 ASCII letters, digits, `-` and `_`
//! joined by dots (no leading, trailing or doubled dot, so never the root).

pub(super) fn dns_name_bytes(n: &[u8]) -> bool {
    if n.len() > 253 {
        return false;
    }
    // Bytes of the label being read.
    let mut label = 0usize;
    let mut index = 0usize;
    while index < n.len() {
        let b = n[index];
        if b == b'.' {
            if label == 0 {
                return false;
            }
            label = 0;
        } else if matches!(b, b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_') {
            if label == 63 {
                // A label is at most 63 bytes.
                return false;
            }
            label += 1;
        } else {
            return false;
        }
        index += 1;
    }
    label != 0
}
