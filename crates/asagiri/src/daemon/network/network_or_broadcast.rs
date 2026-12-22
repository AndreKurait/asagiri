//! Whether an IPAM gateway or auxiliary address is the network or the
//! broadcast address of its subnet (what `check_ipam_host_addr` refuses):
//! `u32::from_be_bytes` of the old code written as shifts, so the proof sees
//! it. Proved for every address, subnet and prefix byte by
//! proofs/asagiri-network-network-or-broadcast.rs. Only for `prefix < 31`:
//! a /31 or /32 has neither, and the guard keeps the shift in range for every
//! prefix byte.

pub(super) fn network_or_broadcast(ip: [u8; 4], net: [u8; 4], prefix: u8) -> bool {
    if prefix < 31 {
        let address = ((ip[0] as u32) << 24) | ((ip[1] as u32) << 16) | ((ip[2] as u32) << 8) | (ip[3] as u32);
        let network = ((net[0] as u32) << 24) | ((net[1] as u32) << 16) | ((net[2] as u32) << 8) | (net[3] as u32);
        let host = address.wrapping_sub(network);
        return host == 0 || host == (u32::MAX >> (prefix as u32));
    }
    false
}
