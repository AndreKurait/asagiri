//! The IPv4 network an interface's address and netmask (both in host order)
//! stand for, as (network, prefix length): none unless the netmask is a
//! nonzero run of leading ones, and none for a loopback (127.0.0.0/8) or
//! link-local (169.254.0.0/16) address.

pub(super) fn interface_net(addr: u32, mask: u32) -> Option<(u32, u8)> {
    let mut bits: u8 = 0;
    while bits < 32 && ((mask >> (31 - bits)) & 1) == 1 {
        bits += 1;
    }
    if bits == 0 || mask != u32::MAX << (32 - bits) {
        return None;
    }
    if addr >> 24 == 127 || addr >> 16 == 0xa9fe {
        return None;
    }
    Some((addr & mask, bits))
}
