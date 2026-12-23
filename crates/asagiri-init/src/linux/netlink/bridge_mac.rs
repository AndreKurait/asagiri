//! A bridge's own MAC address, made from random bytes: `b` as a locally
//! administered unicast MAC address.

pub(super) fn bridge_mac(mut b: [u8; 6]) -> [u8; 6] {
    b[0] = (b[0] & 0xfc) | 0x02;
    b
}
