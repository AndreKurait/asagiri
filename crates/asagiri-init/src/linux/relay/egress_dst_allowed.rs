//! Whether a redirected container connection's original destination may be
//! sent to the host egress dialer: never loopback, unspecified, link-local,
//! multicast/reserved, port 0, or `host.docker.internal` (which has its own
//! listener).

pub(super) fn egress_dst_allowed(ip: [u8; 4], port: u16, host_addr: [u8; 4]) -> bool {
    port != 0
        && ip[0] != 0
        && ip[0] != 127
        && !(ip[0] == 169 && ip[1] == 254)
        && ip[0] < 224
        && ip != host_addr
}
