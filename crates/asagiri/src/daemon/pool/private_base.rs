//! The first address of a container address pool: `ip` (big-endian) with its
//! low `32 - bits` bits cleared, for a pool from /8 to /24 that lies inside a
//! private range (RFC 1918): 10.0.0.0/8, 172.16.0.0/12 or 192.168.0.0/16,
//! and at least as long as that range's prefix.

pub(super) fn private_base(ip: u32, bits: u8) -> Option<u32> {
    if !matches!(bits, 8..=24) {
        return None;
    }
    let base = ip & (u32::MAX << (32 - u32::from(bits)));
    let private = base >> 24 == 10 || (bits >= 12 && base >> 20 == 0xac1) || (bits >= 16 && base >> 16 == 0xc0a8);
    if private { Some(base) } else { None }
}
