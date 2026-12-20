//! The outbound `http.fetch` verdict for an IPv4 address, from its octets.
//! Loopback, unspecified, `0.0.0.0/8`, link-local (cloud metadata
//! `169.254.169.254`), IETF protocol assignments `192.0.0.0/24`, 6to4 relay
//! anycast `192.88.99.0/24`, benchmarking `198.18.0.0/15`, multicast, reserved
//! and broadcast are always blocked; RFC 1918 and CGNAT (`100.64.0.0/10`)
//! private LAN ranges are blocked unless `allow_private` is true. The
//! comparisons spell out the `std::net::Ipv4Addr` predicates of the same names.

pub(super) fn is_blocked_v4(o: [u8; 4], allow_private: bool) -> bool {
    let is_loopback = o[0] == 127;
    let is_unspecified = o[0] == 0 && o[1] == 0 && o[2] == 0 && o[3] == 0;
    let is_link_local = o[0] == 169 && o[1] == 254;
    let is_broadcast = o[0] == 255 && o[1] == 255 && o[2] == 255 && o[3] == 255;
    let is_multicast = (224..=239).contains(&o[0]);
    let always_blocked = is_loopback
        || is_unspecified
        || is_link_local
        || is_broadcast
        || is_multicast
        || o[0] == 0
        || (o[0] == 192 && o[1] == 0 && o[2] == 0)
        || (o[0] == 192 && o[1] == 88 && o[2] == 99)
        || (o[0] == 198 && (18..=19).contains(&o[1]))
        || o[0] >= 240;
    if always_blocked {
        return true;
    }
    if !allow_private {
        let is_private = o[0] == 10 || (o[0] == 172 && (16..=31).contains(&o[1])) || (o[0] == 192 && o[1] == 168);
        let is_cgnat = o[0] == 100 && (64..=127).contains(&o[1]);
        if is_private || is_cgnat {
            return true;
        }
    }
    false
}
