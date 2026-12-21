//! Extracts the IPv4 octets (`sin_addr`, bytes `4..8` of BSD `sockaddr_in`)
//! from a raw BSD `sockaddr` slice (`raw[0] == sa_len`), zero-padding
//! truncated netmasks (`sa_len` 5..8 on macOS) without reading past `sa_len`.

pub(super) fn parse_bsd_sockaddr_ipv4(raw: &[u8], min_len: usize) -> Option<[u8; 4]> {
    if raw.is_empty() {
        return None;
    }
    let len = std::cmp::min(usize::from(raw[0]), raw.len());
    if len < min_len || len <= 4 {
        return None;
    }
    let mut out = [0u8; 4];
    let n = std::cmp::min(len - 4, 4);
    let mut i = 0;
    while i < n {
        out[i] = raw[4 + i];
        i += 1;
    }
    Some(out)
}
