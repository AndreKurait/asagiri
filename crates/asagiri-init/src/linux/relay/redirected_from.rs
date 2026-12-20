//! Whether a host-bound connection's original destination is one the
//! redirect rules send to the relay: the host's reserved address, or the
//! VM's loopback on another port (published ports only, see
//! `loopback_published_rule`; `relay_port` itself on 127.0.0.1 is
//! indistinguishable from a direct, non-redirected connection).

/// The VM's IPv4 loopback address, `netlink::LOOPBACK`.
const LOOPBACK: [u8; 4] = [127, 0, 0, 1];

pub(super) fn redirected_from(dst: [u8; 4], dst_port: u16, host_addr: [u8; 4], relay_port: u16) -> bool {
    dst == host_addr || (dst == LOOPBACK && dst_port != relay_port)
}
