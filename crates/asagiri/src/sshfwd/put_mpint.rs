//! A non-negative big-endian number appended to `out` as an SSH `mpint`
//! (RFC 4251 section 5): a `string` of its bytes without leading zeros, with
//! one zero byte first when the high bit of the first is set (it would read
//! as negative), so zero is the empty string.

pub(super) fn put_mpint(out: &mut Vec<u8>, v: &[u8]) {
    let mut start = 0;
    while start < v.len() && v[start] == 0 {
        start += 1;
    }
    let v = &v[start..];
    let pad = !v.is_empty() && v[0] >= 0x80;
    let n = (if pad { v.len() + 1 } else { v.len() }) as u32;
    out.push((n >> 24) as u8);
    out.push((n >> 16) as u8);
    out.push((n >> 8) as u8);
    out.push(n as u8);
    if pad {
        out.push(0);
    }
    out.extend_from_slice(v);
}
