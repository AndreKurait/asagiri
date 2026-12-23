use vstd::prelude::*;

verus! {

/// 0.0.0.0/8 (unspecified, "this network").
spec fn unspecified(ip: [u8; 4]) -> bool {
    ip[0] == 0
}

/// 127.0.0.0/8, the VM's own loopback.
spec fn loopback(ip: [u8; 4]) -> bool {
    ip[0] == 127
}

/// 169.254.0.0/16, link-local (cloud metadata services live here).
spec fn link_local(ip: [u8; 4]) -> bool {
    ip[0] == 169 && ip[1] == 254
}

/// 224.0.0.0/4 multicast and 240.0.0.0/4 reserved, broadcast included.
spec fn multicast_or_reserved(ip: [u8; 4]) -> bool {
    ip[0] >= 224
}

fn egress_dst_allowed(ip: [u8; 4], port: u16, host_addr: [u8; 4]) -> (result: bool)
    ensures
        result == (port != 0 && !unspecified(ip) && !loopback(ip) && !link_local(ip)
            && !multicast_or_reserved(ip) && !(ip@ =~= host_addr@)),
        port == 0 ==> !result,
        ip@ =~= host_addr@ ==> !result,
        loopback(ip) || unspecified(ip) || link_local(ip) || multicast_or_reserved(ip) ==> !result,
{
/* EXECUTABLE_BODY */
}

fn main() {
    let host: [u8; 4] = [198, 19, 248, 254];
    let lo = egress_dst_allowed([127, 0, 0, 1], 443, host);
    assert(!lo);
    let any = egress_dst_allowed([0, 0, 0, 0], 443, host);
    assert(!any);
    let metadata = egress_dst_allowed([169, 254, 169, 254], 80, host);
    assert(!metadata);
    let link_edge = egress_dst_allowed([169, 253, 0, 1], 80, host);
    assert(link_edge);
    let multicast = egress_dst_allowed([224, 0, 0, 1], 80, host);
    assert(!multicast);
    let below_multicast = egress_dst_allowed([223, 255, 255, 255], 80, host);
    assert(below_multicast);
    let broadcast = egress_dst_allowed([255, 255, 255, 255], 80, host);
    assert(!broadcast);
    let itself = egress_dst_allowed(host, 80, host);
    assert(!itself);
    let port_zero = egress_dst_allowed([10, 0, 5, 10], 0, host);
    assert(!port_zero);
    let vpn = egress_dst_allowed([10, 0, 5, 10], 443, host);
    assert(vpn);
    let max_port = egress_dst_allowed([10, 254, 99, 10], 65535, host);
    assert(max_port);
    let benchmark = egress_dst_allowed([198, 18, 2, 3], 443, host);
    assert(benchmark);
    let neighbour = egress_dst_allowed([198, 19, 248, 253], 443, host);
    assert(neighbour);
}

}
