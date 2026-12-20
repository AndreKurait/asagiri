//! Whether an IPv6 address lies in a subnet, given the netmask of a prefix
//! byte (`mask6`, passed in because a proved file holds one function):
//! `u128::from_be_bytes` of the old code written as a byte loop, so the
//! proof sees it. Proved for every address, subnet and prefix byte by
//! proofs/asagiri-network-in-subnet6.rs.

pub(super) fn in_subnet6_with(ip: [u8; 16], subnet: [u8; 16], prefix: u8, mask6: impl Fn(u8) -> u128) -> bool {
    let mut address = 0u128;
    let mut network = 0u128;
    let mut index = 0;
    while index < 16 {
        address = (address << 8) | ip[index] as u128;
        network = (network << 8) | subnet[index] as u128;
        index += 1;
    }
    let mask = mask6(prefix);
    address & mask == network
}
