//! Whether an IPv4 address lies in a subnet: `u32::from_be_bytes` of the
//! old code written as shifts, so the proof sees it. Proved for every
//! address, subnet and prefix byte by proofs/asagiri-network-in-subnet.rs.

pub fn in_subnet(ip: [u8; 4], subnet: [u8; 4], prefix: u8) -> bool {
    // `min(32)` because `networks.json` holds plain bytes; a prefix past /32
    // must not panic the shift (the request path already refuses one).
    let mask = if prefix == 0 { 0 } else { u32::MAX << (32 - prefix.min(32) as u32) };
    let address = ((ip[0] as u32) << 24) | ((ip[1] as u32) << 16) | ((ip[2] as u32) << 8) | (ip[3] as u32);
    let network = ((subnet[0] as u32) << 24) | ((subnet[1] as u32) << 16) | ((subnet[2] as u32) << 8) | (subnet[3] as u32);
    address & mask == network
}
