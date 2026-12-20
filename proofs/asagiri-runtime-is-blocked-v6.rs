use vstd::prelude::*;

verus! {

// The first six segments are zero: :: (unspecified), ::1 (loopback) and the
// IPv4-compatible ::a.b.c.d block, together all of ::/96.
spec fn in_zero_96(s: Seq<u16>) -> bool {
    s[0] == 0 && s[1] == 0 && s[2] == 0 && s[3] == 0 && s[4] == 0 && s[5] == 0
}

// Addresses no plugin may reach: ::/96, IPv4-translated ::ffff:0:0:0/96,
// discard 100::/64, Teredo 2001::/32, 6to4 2002::/16, NAT64 64:ff9b::/32,
// link-local fe80::/10, deprecated site-local fec0::/10 and multicast ff00::/8.
spec fn always_blocked(seg: [u16; 8]) -> bool {
    let s = seg@;
    in_zero_96(s)
        || (s[0] == 0 && s[1] == 0 && s[2] == 0 && s[3] == 0 && s[4] == 0xffff && s[5] == 0)
        || (s[0] == 0x0100 && s[1] == 0 && s[2] == 0 && s[3] == 0)
        || (s[0] == 0x2001 && s[1] == 0)
        || s[0] == 0x2002
        || (s[0] == 0x0064 && s[1] == 0xff9b)
        || (0xfe80 <= s[0] && s[0] <= 0xfeff)
        || 0xff00 <= s[0]
}

// Unique local addresses fc00::/7, the IPv6 private LAN range.
spec fn unique_local(seg: [u16; 8]) -> bool {
    0xfc00 <= seg@[0] && seg@[0] <= 0xfdff
}

fn is_blocked_v6(seg: [u16; 8], allow_private: bool) -> (blocked: bool)
    ensures
        blocked == (always_blocked(seg) || (!allow_private && unique_local(seg))),
        always_blocked(seg) ==> blocked,
        allow_private ==> blocked == always_blocked(seg),
        !allow_private ==> blocked == (always_blocked(seg) || unique_local(seg)),
        (allow_private && blocked) ==> always_blocked(seg),
{
/* EXECUTABLE_BODY */
}

fn main() {
    // :: and ::1
    let r = is_blocked_v6([0, 0, 0, 0, 0, 0, 0, 0], true);
    assert(r);
    let r = is_blocked_v6([0, 0, 0, 0, 0, 0, 0, 1], true);
    assert(r);
    // ::2 and ::127.0.0.1 (IPv4-compatible)
    let r = is_blocked_v6([0, 0, 0, 0, 0, 0, 0, 2], true);
    assert(r);
    let r = is_blocked_v6([0, 0, 0, 0, 0, 0, 0x7f00, 1], true);
    assert(r);
    // ::1:0:0:1 lies outside ::/96
    let r = is_blocked_v6([0, 0, 0, 0, 0, 1, 0, 1], false);
    assert(!r);
    // ::ffff:0:127.0.0.1 (IPv4-translated)
    let r = is_blocked_v6([0, 0, 0, 0, 0xffff, 0, 0x7f00, 1], true);
    assert(r);
    // 100::1 discard, 100:0:0:1:: is outside 100::/64
    let r = is_blocked_v6([0x0100, 0, 0, 0, 0, 0, 0, 1], true);
    assert(r);
    let r = is_blocked_v6([0x0100, 0, 0, 1, 0, 0, 0, 0], false);
    assert(!r);
    // Teredo 2001::1, while 2001:1::1 is outside 2001::/32
    let r = is_blocked_v6([0x2001, 0, 0, 0, 0, 0, 0, 1], true);
    assert(r);
    let r = is_blocked_v6([0x2001, 1, 0, 0, 0, 0, 0, 1], false);
    assert(!r);
    // 6to4 2002:7f00:1::1
    let r = is_blocked_v6([0x2002, 0x7f00, 1, 0, 0, 0, 0, 1], true);
    assert(r);
    // NAT64 64:ff9b::7f00:1 and 64:ff9b:1::a9fe:a9fe
    let r = is_blocked_v6([0x0064, 0xff9b, 0, 0, 0, 0, 0x7f00, 1], true);
    assert(r);
    let r = is_blocked_v6([0x0064, 0xff9b, 1, 0, 0, 0, 0xa9fe, 0xa9fe], true);
    assert(r);
    let r = is_blocked_v6([0x0064, 0xff9a, 0, 0, 0, 0, 0, 1], false);
    assert(!r);
    // fe80::1, febf::1 link-local; fec0::1, feff::1 site-local
    let r = is_blocked_v6([0xfe80, 0, 0, 0, 0, 0, 0, 1], true);
    assert(r);
    let r = is_blocked_v6([0xfebf, 0, 0, 0, 0, 0, 0, 1], true);
    assert(r);
    let r = is_blocked_v6([0xfec0, 0, 0, 0, 0, 0, 0, 1], true);
    assert(r);
    let r = is_blocked_v6([0xfeff, 0, 0, 0, 0, 0, 0, 1], true);
    assert(r);
    let r = is_blocked_v6([0xfe7f, 0, 0, 0, 0, 0, 0, 1], false);
    assert(!r);
    // ff02::1 and ffff::1 multicast
    let r = is_blocked_v6([0xff02, 0, 0, 0, 0, 0, 0, 1], true);
    assert(r);
    let r = is_blocked_v6([0xffff, 0, 0, 0, 0, 0, 0, 1], true);
    assert(r);
    // fc00::1 and fd12::1 unique local: refused only for static sites
    let r = is_blocked_v6([0xfc00, 0, 0, 0, 0, 0, 0, 1], false);
    assert(r);
    let r = is_blocked_v6([0xfc00, 0, 0, 0, 0, 0, 0, 1], true);
    assert(!r);
    let r = is_blocked_v6([0xfdff, 0, 0, 0, 0, 0, 0, 1], false);
    assert(r);
    let r = is_blocked_v6([0xfd12, 0, 0, 0, 0, 0, 0, 1], true);
    assert(!r);
    let r = is_blocked_v6([0xfbff, 0, 0, 0, 0, 0, 0, 1], false);
    assert(!r);
    // 2606:4700:4700::1111 is public
    let r = is_blocked_v6([0x2606, 0x4700, 0x4700, 0, 0, 0, 0, 0x1111], false);
    assert(!r);
}

}
