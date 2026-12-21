use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

/// The recorded bridge has the IPv4 gateway, prefix and internal setting asked for.
spec fn same_ipv4(e: (i32, Option<[u8; 4]>, u8, Option<([u8; 16], u8)>, bool), gateway: Option<[u8; 4]>, prefix: u8, internal: bool) -> bool {
    e.1 == gateway && e.2 == prefix && e.4 == internal
}

fn bridge_plan(existing: Option<(i32, Option<[u8; 4]>, u8, Option<([u8; 16], u8)>, bool)>, gateway: Option<[u8; 4]>, prefix: u8, want6: Option<([u8; 16], u8)>, internal: bool) -> (result: BridgePlan)
    ensures
        // A name with no bridge recorded is created.
        existing is None ==> result == BridgePlan::Create,
        // Another IPv4 gateway, prefix or internal setting recreates the bridge.
        existing matches Some(e) ==> (!same_ipv4(e, gateway, prefix, internal) ==> result == BridgePlan::Recreate),
        // Same IPv4 side, no IPv6 on either side: reuse the recorded index.
        existing matches Some(e) ==> (same_ipv4(e, gateway, prefix, internal) && e.3 is None && want6 is None
            ==> result == BridgePlan::Reuse(e.0)),
        // Same IPv4 side, IPv6 asked for and missing: add it in place on the recorded index.
        existing matches Some(e) ==> (same_ipv4(e, gateway, prefix, internal) && e.3 is None && want6 is Some
            ==> result == BridgePlan::AddV6(e.0)),
        // Same IPv4 side, IPv6 present and not asked for: keep it and reuse.
        existing matches Some(e) ==> (same_ipv4(e, gateway, prefix, internal) && e.3 is Some && want6 is None
            ==> result == BridgePlan::Reuse(e.0)),
        // Same IPv4 side and the same IPv6 subnet: reuse.
        existing matches Some(e) ==> (same_ipv4(e, gateway, prefix, internal) && e.3 is Some && e.3 == want6
            ==> result == BridgePlan::Reuse(e.0)),
        // Same IPv4 side and another IPv6 subnet: recreate.
        existing matches Some(e) ==> (same_ipv4(e, gateway, prefix, internal) && e.3 is Some && want6 is Some && e.3 != want6
            ==> result == BridgePlan::Recreate),
        // Reuse and AddV6 always carry the recorded index, never another.
        result matches BridgePlan::Reuse(i) ==> (existing matches Some(e) && e.0 == i),
        result matches BridgePlan::AddV6(i) ==> (existing matches Some(e) && e.0 == i && want6 is Some),
{
/* EXECUTABLE_BODY */
}

fn main() {
    let gw4: [u8; 4] = [172, 17, 0, 1];
    let gw6: [u8; 16] = [0xfd, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 1];
    let other6: [u8; 16] = [0xfd, 0, 0, 0, 0, 0, 0, 2, 0, 0, 0, 0, 0, 0, 0, 1];
    let v4_only = Some((42i32, Some(gw4), 16u8, None::<([u8; 16], u8)>, false));
    let dual = Some((42i32, Some(gw4), 16u8, Some((gw6, 64u8)), false));

    let r = bridge_plan(None, Some(gw4), 16, None, false);
    assert(r == BridgePlan::Create);
    let r = bridge_plan(v4_only, Some(gw4), 16, None, false);
    assert(r == BridgePlan::Reuse(42));
    let r = bridge_plan(v4_only, Some(gw4), 16, Some((gw6, 64)), false);
    assert(r == BridgePlan::AddV6(42));
    let r = bridge_plan(v4_only, Some([172, 18, 0, 1]), 16, None, false);
    assert(r == BridgePlan::Recreate);
    let r = bridge_plan(v4_only, Some(gw4), 24, None, false);
    assert(r == BridgePlan::Recreate);
    let r = bridge_plan(v4_only, None, 16, Some((gw6, 64)), false);
    assert(r == BridgePlan::Recreate);
    let r = bridge_plan(v4_only, Some(gw4), 16, None, true);
    assert(r == BridgePlan::Recreate);
    let r = bridge_plan(dual, Some(gw4), 16, Some((gw6, 64)), false);
    assert(r == BridgePlan::Reuse(42));
    let r = bridge_plan(dual, Some(gw4), 16, None, false);
    assert(r == BridgePlan::Reuse(42));
    let r = bridge_plan(dual, Some(gw4), 16, Some((other6, 64)), false);
    assert(r == BridgePlan::Recreate);
    let r = bridge_plan(dual, Some(gw4), 16, Some((gw6, 48)), false);
    assert(r == BridgePlan::Recreate);
}

}
