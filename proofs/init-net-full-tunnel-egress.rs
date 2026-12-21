use vstd::prelude::*;

verus! {

/// A rule that redirects (is not a bypass) with this prefix length.
spec fn active(rule: ([u8; 4], u8, bool), prefix: u8) -> bool {
    !rule.2 && rule.1 == prefix
}

/// The network is `first.0.0.0`.
spec fn net_is(net: [u8; 4], first: u8) -> bool {
    net[0] == first && net[1] == 0 && net[2] == 0 && net[3] == 0
}

spec fn has_default(rules: Seq<([u8; 4], u8, bool)>, n: int) -> bool {
    exists|i: int| 0 <= i < n && active(#[trigger] rules[i], 0)
}

spec fn has_half(rules: Seq<([u8; 4], u8, bool)>, n: int, first: u8) -> bool {
    exists|i: int| 0 <= i < n && active(#[trigger] rules[i], 1) && net_is(rules[i].0, first)
}

fn full_tunnel_egress(rules: &[([u8; 4], u8, bool)]) -> (result: bool)
    ensures
        // A redirecting 0.0.0.0/0 (any network with prefix 0) is full egress.
        has_default(rules@, rules@.len() as int) ==> result,
        // Both redirecting halves 0.0.0.0/1 and 128.0.0.0/1 are full egress.
        has_half(rules@, rules@.len() as int, 0) && has_half(rules@, rules@.len() as int, 128) ==> result,
        // Nothing else is: one half alone, a bypassed half or default, or narrower rules.
        result ==> has_default(rules@, rules@.len() as int)
            || (has_half(rules@, rules@.len() as int, 0) && has_half(rules@, rules@.len() as int, 128)),
{
/* EXECUTABLE_BODY */
}

fn main() {
    let none: Vec<([u8; 4], u8, bool)> = Vec::new();
    let r = full_tunnel_egress(none.as_slice());
    assert(!r);

    // The test's VPN list: narrower rules only.
    let mut vpn: Vec<([u8; 4], u8, bool)> = Vec::new();
    vpn.push(([10, 0, 1, 200], 32, false));
    vpn.push(([10, 0, 1, 0], 24, true));
    vpn.push(([198, 18, 0, 0], 15, false));
    vpn.push(([10, 0, 0, 0], 12, false));
    let r = full_tunnel_egress(vpn.as_slice());
    assert(!active(vpn@[0], 0) && !active(vpn@[1], 0) && !active(vpn@[2], 0) && !active(vpn@[3], 0));
    assert(!active(vpn@[0], 1) && !active(vpn@[1], 1) && !active(vpn@[2], 1) && !active(vpn@[3], 1));
    assert(!r);

    // A bypassed default does not count; a redirecting one does.
    let mut bypass: Vec<([u8; 4], u8, bool)> = Vec::new();
    bypass.push(([0, 0, 0, 0], 0, true));
    let r = full_tunnel_egress(bypass.as_slice());
    assert(!active(bypass@[0], 0) && !active(bypass@[0], 1));
    assert(!r);
    let mut full: Vec<([u8; 4], u8, bool)> = Vec::new();
    full.push(([10, 0, 1, 0], 24, true));
    full.push(([0, 0, 0, 0], 0, false));
    let r = full_tunnel_egress(full.as_slice());
    assert(active(full@[1], 0));
    assert(r);

    // def1: both halves, in either order, with a bypass beside them.
    let mut def1: Vec<([u8; 4], u8, bool)> = Vec::new();
    def1.push(([192, 168, 64, 0], 24, true));
    def1.push(([128, 0, 0, 0], 1, false));
    def1.push(([0, 0, 0, 0], 1, false));
    let r = full_tunnel_egress(def1.as_slice());
    assert(active(def1@[2], 1) && net_is(def1@[2].0, 0));
    assert(active(def1@[1], 1) && net_is(def1@[1].0, 128));
    assert(r);

    // One half alone, or the other half bypassed, is not full egress.
    let mut half: Vec<([u8; 4], u8, bool)> = Vec::new();
    half.push(([0, 0, 0, 0], 1, false));
    half.push(([128, 0, 0, 0], 1, true));
    let r = full_tunnel_egress(half.as_slice());
    assert(!active(half@[0], 0) && !active(half@[1], 0) && !active(half@[1], 1) && !net_is(half@[0].0, 128));
    assert(!r);
}

}
