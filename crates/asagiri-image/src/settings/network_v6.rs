//! The IPv6 network of an address for a CIDR prefix length: the address with
//! its low `128 - bits` bits cleared, or none for a prefix longer than 128.

pub(super) fn network_v6(ip: u128, bits: u8) -> Option<u128> {
    if bits > 128 {
        return None;
    }
    let mask = if bits == 0 { 0 } else { u128::MAX << (128 - u32::from(bits)) };
    Some(ip & mask)
}
