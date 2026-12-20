//! Netmask bytes for an IPv4 CIDR prefix length: the top `min(prefix, 32)`
//! bits of the big-endian address set and the rest clear, so `/0` is
//! 0.0.0.0 and `/32` (or any longer prefix) is 255.255.255.255.

pub(super) fn ipv4_mask(prefix: u8) -> [u8; 4] {
    let p = prefix.min(32);
    let m = if p == 0 { 0 } else { u32::MAX << (32 - p) };
    [(m >> 24) as u8, (m >> 16) as u8, (m >> 8) as u8, m as u8]
}
