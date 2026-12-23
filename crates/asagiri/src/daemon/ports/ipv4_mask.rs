//! The IPv4 netmask of a prefix length: its top `min(prefix, 32)` bits set.

pub fn ipv4_mask(prefix: u8) -> u32 {
    let p = prefix.min(32);
    if p == 0 { 0 } else { u32::MAX << (32 - p) }
}
