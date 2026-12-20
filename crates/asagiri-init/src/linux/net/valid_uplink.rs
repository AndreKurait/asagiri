//! Whether static uplink settings (an address, its prefix length and a
//! gateway, from SetUplink) can be configured: a prefix of 1 to 30, two
//! different addresses on the same network, neither of them 0.0.0.0,
//! loopback (127/8), multicast or reserved (224.0.0.0 and up), the network's
//! own address or its broadcast address.

pub(super) fn valid_uplink(ip: [u8; 4], prefix: u8, gateway: [u8; 4]) -> bool {
    if !(1..=30).contains(&prefix) || ip == [0; 4] || gateway == [0; 4] || ip == gateway {
        return false;
    }
    if ip[0] == 127 || gateway[0] == 127 || ip[0] >= 224 || gateway[0] >= 224 {
        return false;
    }
    let mask = u32::MAX << (32 - u32::from(prefix));
    // u32::from_be_bytes, written out so the proof reads it.
    let ip_u = (u32::from(ip[0]) << 24) | (u32::from(ip[1]) << 16) | (u32::from(ip[2]) << 8) | u32::from(ip[3]);
    let gw_u = (u32::from(gateway[0]) << 24) | (u32::from(gateway[1]) << 16) | (u32::from(gateway[2]) << 8) | u32::from(gateway[3]);
    (ip_u & mask) == (gw_u & mask) && (ip_u & !mask) != 0 && (ip_u & !mask) != !mask && (gw_u & !mask) != 0 && (gw_u & !mask) != !mask
}
