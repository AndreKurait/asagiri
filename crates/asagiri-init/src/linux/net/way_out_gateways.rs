//! Which gateways a container's network gives it a default route through:
//! None for one that gives no default route (an internal network, a macvlan
//! or ipvlan link of its own, or a network with neither gateway). The IPv4
//! gateway counts only when the bridge has an IPv4 address and the gateway
//! is set (not 0.0.0.0); the IPv6 gateway is the network's, when it has IPv6.

pub(super) fn way_out_gateways(gateway: [u8; 4], gateway6: Option<[u8; 16]>, internal: bool, own_link: bool, bridge_has_ipv4: bool) -> Option<(Option<[u8; 4]>, Option<[u8; 16]>)> {
    let set = gateway[0] != 0 || gateway[1] != 0 || gateway[2] != 0 || gateway[3] != 0;
    let gateway = if bridge_has_ipv4 && set { Some(gateway) } else { None };
    if internal || own_link || (gateway.is_none() && gateway6.is_none()) {
        return None;
    }
    Some((gateway, gateway6))
}
