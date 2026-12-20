//! An SSH `string` (RFC 4251 section 5) appended to `out`: its length as a
//! big-endian `uint32`, then its bytes.

pub(super) fn put_string(out: &mut Vec<u8>, s: &[u8]) {
    let n = s.len() as u32;
    out.push((n >> 24) as u8);
    out.push((n >> 16) as u8);
    out.push((n >> 8) as u8);
    out.push(n as u8);
    out.extend_from_slice(s);
}
