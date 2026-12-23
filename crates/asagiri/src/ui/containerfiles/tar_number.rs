//! A tar header's number field: octal digits between NUL or space padding,
//! or base-256 (the top bit of the first byte set) past 8 GiB.

pub(super) fn tar_number(f: &[u8]) -> Option<u64> {
    if !f.is_empty() && f[0] & 0x80 != 0 {
        let mut n = (f[0] & 0x7f) as u64;
        let mut i = 1;
        while i < f.len() {
            // A base-256 value past u64 is no number.
            n = n.checked_mul(256)?.checked_add(f[i] as u64)?;
            i += 1;
        }
        return Some(n);
    }
    let mut start = 0;
    while start < f.len() && (f[start] == 0 || f[start] == b' ') {
        start += 1;
    }
    let mut end = f.len();
    while end > start && (f[end - 1] == 0 || f[end - 1] == b' ') {
        end -= 1;
    }
    let mut n: u64 = 0;
    let mut i = start;
    while i < end {
        let b = f[i];
        if !matches!(b, b'0'..=b'7') {
            // Only octal digits: no sign, no padding inside the number.
            return None;
        }
        // An octal value past u64 is no number.
        n = n.checked_mul(8)?.checked_add((b - b'0') as u64)?;
        i += 1;
    }
    Some(n)
}
