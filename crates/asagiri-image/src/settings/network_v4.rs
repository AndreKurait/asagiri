//! The IPv4 network of an address for a CIDR prefix length: the address with
//! its low `32 - bits` bits cleared, or none for a prefix longer than 32.

pub(super) fn network_v4(ip: u32, bits: u8) -> Option<u32> {
    if bits > 32 {
        return None;
    }
    let mask = if bits == 0 { 0 } else { u32::MAX << (32 - u32::from(bits)) };
    Some(ip & mask)
}
