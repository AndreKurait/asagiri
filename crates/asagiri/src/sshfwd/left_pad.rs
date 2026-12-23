//! A big-endian number, already without leading zero bytes, as exactly `n`
//! bytes: zero bytes in front up to that length, or nothing when it is
//! longer (the same number in `n` bytes, if it fits).

pub(super) fn left_pad(v: &[u8], n: usize) -> Option<Vec<u8>> {
    if v.len() > n {
        return None;
    }
    let mut out = Vec::new();
    while out.len() < n - v.len() {
        out.push(0);
    }
    out.extend_from_slice(v);
    Some(out)
}
