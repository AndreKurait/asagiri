//! The IPv6 counterpart of `redirected_from`: the VM's `::1` loopback on a
//! published port (`loopback_published_rule6`), never `relay_port` itself or
//! any other IPv6 address.

/// The VM's IPv6 loopback address `::1`, `netlink::LOOPBACK6`.
const LOOPBACK6: [u8; 16] = [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1];

pub(super) fn redirected_from6(dst: [u8; 16], dst_port: u16, relay_port: u16) -> bool {
    dst == LOOPBACK6 && dst_port != relay_port
}
