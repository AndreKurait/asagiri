//! A big-endian number without its leading zero bytes (empty for zero).

pub(super) fn trim_zeros(v: &[u8]) -> &[u8] {
    let mut i = 0;
    while i < v.len() && v[i] == 0 {
        i += 1;
    }
    &v[i..]
}
