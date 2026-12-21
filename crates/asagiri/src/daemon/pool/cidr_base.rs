//! The network address of an IPv4 CIDR from /1 to /32: `ip` (big-endian)
//! with its low `32 - bits` bits cleared. Any other length has none.

pub(super) fn cidr_base(ip: u32, bits: u8) -> Option<u32> {
    if !matches!(bits, 1..=32) {
        return None;
    }
    Some(ip & (u32::MAX << (32 - bits)))
}
