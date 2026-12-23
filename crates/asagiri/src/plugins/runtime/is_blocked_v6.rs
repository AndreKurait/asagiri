//! The outbound `http.fetch` verdict for an IPv6 address that is not
//! IPv4-mapped (`::ffff:a.b.c.d` takes the IPv4 verdict instead), from its
//! segments. Unspecified, loopback, multicast, link-local, deprecated
//! site-local, NAT64, 6to4, Teredo, discard, IPv4-compatible and
//! IPv4-translated addresses are always blocked; unique local addresses
//! (`fc00::/7`) are blocked unless `allow_private` is true. The first three
//! spell out the `std::net::Ipv6Addr` predicates of the same names.

pub(super) fn is_blocked_v6(seg: [u16; 8], allow_private: bool) -> bool {
    let is_unspecified_or_loopback = seg[0] == 0
        && seg[1] == 0
        && seg[2] == 0
        && seg[3] == 0
        && seg[4] == 0
        && seg[5] == 0
        && seg[6] == 0
        && seg[7] <= 1;
    let is_multicast = (seg[0] & 0xff00) == 0xff00;
    // IPv4-compatible (::a.b.c.d) & IPv4-translated (::ffff:0:0:0/96)
    let is_v4_compat = seg[0] == 0
        && seg[1] == 0
        && seg[2] == 0
        && seg[3] == 0
        && seg[4] == 0
        && seg[5] == 0
        && (seg[6] != 0 || seg[7] > 1);
    let is_v4_trans = seg[0] == 0 && seg[1] == 0 && seg[2] == 0 && seg[3] == 0 && seg[4] == 0xffff && seg[5] == 0;
    // NAT64 well-known (64:ff9b::/96) & local (64:ff9b:1::/48)
    let is_nat64 = seg[0] == 0x0064 && seg[1] == 0xff9b;
    // 6to4 (2002::/16), Teredo (2001::/32), discard (100::/64), deprecated site-local (fec0::/10)
    let is_6to4 = seg[0] == 0x2002;
    let is_teredo = seg[0] == 0x2001 && seg[1] == 0x0000;
    let is_discard = seg[0] == 0x0100 && seg[1] == 0 && seg[2] == 0 && seg[3] == 0;
    let is_site_local = (seg[0] & 0xffc0) == 0xfec0;
    let is_link_local = (seg[0] & 0xffc0) == 0xfe80;
    let is_ula = (seg[0] & 0xfe00) == 0xfc00;
    // The masks above test the leading bits of the first segment.
    if is_unspecified_or_loopback
        || is_multicast
        || is_link_local
        || is_site_local
        || is_nat64
        || is_6to4
        || is_teredo
        || is_discard
        || is_v4_compat
        || is_v4_trans
    {
        return true;
    }
    if !allow_private && is_ula {
        return true;
    }
    false
}
