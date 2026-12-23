//! The fixed part of the host egress dialer's denylist: port 0, unspecified
//! (`0.0.0.0/8`), loopback (`127.0.0.0/8`), link-local (`169.254.0.0/16`),
//! multicast and reserved (`224.0.0.0/4`, `240.0.0.0/4`, broadcast) and
//! `host.docker.internal` (`198.19.248.254`).

pub(super) fn egress_fixed_refused(o: [u8; 4], port: u16) -> bool {
    port == 0
        || o[0] == 0
        || o[0] == 127
        || (o[0] == 169 && o[1] == 254)
        || o[0] >= 224
        || o == [198, 19, 248, 254]
}
