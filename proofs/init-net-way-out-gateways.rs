use vstd::prelude::*;

verus! {

/// 0.0.0.0: no gateway.
spec fn unset(gateway: [u8; 4]) -> bool {
    gateway[0] == 0 && gateway[1] == 0 && gateway[2] == 0 && gateway[3] == 0
}

/// The IPv4 gateway a network offers: its gateway when the bridge has an
/// IPv4 address and the gateway is not 0.0.0.0.
spec fn ipv4_gateway(gateway: [u8; 4], bridge_has_ipv4: bool) -> Option<[u8; 4]> {
    if bridge_has_ipv4 && !unset(gateway) { Some(gateway) } else { None }
}

/// Whether the network gives the container a default route at all.
spec fn gives_way_out(gateway: [u8; 4], gateway6: Option<[u8; 16]>, internal: bool, own_link: bool, bridge_has_ipv4: bool) -> bool {
    !internal && !own_link && (ipv4_gateway(gateway, bridge_has_ipv4).is_some() || gateway6.is_some())
}

fn way_out_gateways(gateway: [u8; 4], gateway6: Option<[u8; 16]>, internal: bool, own_link: bool, bridge_has_ipv4: bool) -> (result: Option<(Option<[u8; 4]>, Option<[u8; 16]>)>)
    ensures
        result.is_some() == gives_way_out(gateway, gateway6, internal, own_link, bridge_has_ipv4),
        gives_way_out(gateway, gateway6, internal, own_link, bridge_has_ipv4) ==> result == Some((ipv4_gateway(gateway, bridge_has_ipv4), gateway6)),
        internal ==> result.is_none(),
        own_link ==> result.is_none(),
        !bridge_has_ipv4 ==> match result { Some((g4, _)) => g4.is_none(), None => true },
        match result { Some((Some(g4), _)) => g4 == gateway && !unset(g4), _ => true },
        match result { Some((g4, g6)) => g4.is_some() || g6.is_some(), None => true },
{
/* EXECUTABLE_BODY */
}

fn main() {
    let gw: [u8; 4] = [10, 5, 0, 1];
    let gw6: [u8; 16] = [0xfd, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1];
    let zero: [u8; 4] = [0, 0, 0, 0];
    let v4 = way_out_gateways(gw, None, false, false, true);
    assert(v4 == Some((Some(gw), None::<[u8; 16]>)));
    let both = way_out_gateways(gw, Some(gw6), false, false, true);
    assert(both == Some((Some(gw), Some(gw6))));
    let v6_only = way_out_gateways(gw, Some(gw6), false, false, false);
    assert(v6_only == Some((None::<[u8; 4]>, Some(gw6))));
    let unset4 = way_out_gateways(zero, Some(gw6), false, false, true);
    assert(unset4 == Some((None::<[u8; 4]>, Some(gw6))));
    let internal = way_out_gateways(gw, Some(gw6), true, false, true);
    assert(internal.is_none());
    let own_link = way_out_gateways(gw, Some(gw6), false, true, true);
    assert(own_link.is_none());
    let nothing = way_out_gateways(zero, None, false, false, true);
    assert(nothing.is_none());
    let isolated = way_out_gateways(gw, None, false, false, false);
    assert(isolated.is_none());
    let low_byte = way_out_gateways([0, 0, 0, 1], None, false, false, true);
    assert(low_byte == Some((Some([0u8, 0, 0, 1]), None::<[u8; 16]>)));
}

}
