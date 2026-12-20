use vstd::prelude::*;

verus! {

// Addresses no plugin may reach: this network 0/8 (with 0.0.0.0), loopback
// 127/8, link-local 169.254/16 (cloud metadata), IETF assignments 192.0.0/24,
// 6to4 relay 192.88.99/24, benchmarking 198.18/15, and everything from
// 224.0.0.0 up (multicast 224/4, reserved 240/4, broadcast).
spec fn always_blocked(o: [u8; 4]) -> bool {
    let a = o@[0];
    let b = o@[1];
    let c = o@[2];
    a == 0 || a == 127 || a >= 224
        || (a == 169 && b == 254)
        || (a == 192 && b == 0 && c == 0)
        || (a == 192 && b == 88 && c == 99)
        || (a == 198 && (b == 18 || b == 19))
}

// Private LAN ranges: 10/8, 172.16/12, 192.168/16 (RFC 1918) and CGNAT 100.64/10.
spec fn private_lan(o: [u8; 4]) -> bool {
    let a = o@[0];
    let b = o@[1];
    a == 10 || (a == 172 && 16 <= b <= 31) || (a == 192 && b == 168) || (a == 100 && 64 <= b <= 127)
}

fn is_blocked_v4(o: [u8; 4], allow_private: bool) -> (blocked: bool)
    ensures
        blocked == (always_blocked(o) || (!allow_private && private_lan(o))),
        always_blocked(o) ==> blocked,
        allow_private ==> blocked == always_blocked(o),
        !allow_private ==> blocked == (always_blocked(o) || private_lan(o)),
        (allow_private && blocked) ==> always_blocked(o),
{
/* EXECUTABLE_BODY */
}

fn main() {
    let r = is_blocked_v4([127, 0, 0, 1], true);
    assert(r);
    let r = is_blocked_v4([127, 255, 255, 255], true);
    assert(r);
    let r = is_blocked_v4([0, 0, 0, 0], true);
    assert(r);
    let r = is_blocked_v4([0, 1, 2, 3], true);
    assert(r);
    let r = is_blocked_v4([169, 254, 169, 254], true);
    assert(r);
    let r = is_blocked_v4([169, 253, 0, 1], false);
    assert(!r);
    let r = is_blocked_v4([192, 0, 0, 1], true);
    assert(r);
    let r = is_blocked_v4([192, 0, 1, 1], false);
    assert(!r);
    let r = is_blocked_v4([192, 88, 99, 1], true);
    assert(r);
    let r = is_blocked_v4([198, 18, 0, 1], true);
    assert(r);
    let r = is_blocked_v4([198, 19, 255, 255], true);
    assert(r);
    let r = is_blocked_v4([198, 20, 0, 1], false);
    assert(!r);
    let r = is_blocked_v4([198, 17, 255, 255], false);
    assert(!r);
    let r = is_blocked_v4([223, 255, 255, 255], false);
    assert(!r);
    let r = is_blocked_v4([224, 0, 0, 1], true);
    assert(r);
    let r = is_blocked_v4([239, 255, 255, 255], true);
    assert(r);
    let r = is_blocked_v4([240, 0, 0, 1], true);
    assert(r);
    let r = is_blocked_v4([255, 255, 255, 255], true);
    assert(r);
    let r = is_blocked_v4([10, 0, 0, 5], false);
    assert(r);
    let r = is_blocked_v4([10, 0, 0, 5], true);
    assert(!r);
    let r = is_blocked_v4([172, 16, 0, 1], false);
    assert(r);
    let r = is_blocked_v4([172, 31, 255, 255], false);
    assert(r);
    let r = is_blocked_v4([172, 32, 0, 1], false);
    assert(!r);
    let r = is_blocked_v4([172, 15, 255, 255], false);
    assert(!r);
    let r = is_blocked_v4([172, 16, 0, 1], true);
    assert(!r);
    let r = is_blocked_v4([192, 168, 1, 10], false);
    assert(r);
    let r = is_blocked_v4([192, 168, 1, 10], true);
    assert(!r);
    let r = is_blocked_v4([100, 64, 0, 1], false);
    assert(r);
    let r = is_blocked_v4([100, 127, 255, 255], false);
    assert(r);
    let r = is_blocked_v4([100, 128, 0, 1], false);
    assert(!r);
    let r = is_blocked_v4([100, 63, 255, 255], false);
    assert(!r);
    let r = is_blocked_v4([100, 64, 0, 1], true);
    assert(!r);
    let r = is_blocked_v4([1, 1, 1, 1], false);
    assert(!r);
    let r = is_blocked_v4([93, 184, 216, 34], false);
    assert(!r);
}

}
