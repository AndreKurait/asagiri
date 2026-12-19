use vstd::prelude::*;

verus! {

spec fn loopback() -> [u8; 4] {
    [127u8, 0, 0, 1]
}

/// The same IPv4 address, octet by octet.
spec fn same(a: [u8; 4], b: [u8; 4]) -> bool {
    a[0] == b[0] && a[1] == b[1] && a[2] == b[2] && a[3] == b[3]
}

fn remote_for(dst_ip: [u8; 4], dst_port: u16, loopback_on: bool, port_refused: impl Fn(u16) -> bool, gateway: [u8; 4], refused: impl Fn([u8; 4]) -> bool) -> (result: Option<[u8; 4]>)
    requires
        forall|port: u16| port_refused.requires((port,)),
        forall|ip: [u8; 4]| refused.requires((ip,)),
    ensures
        // Port 0 is never dialled.
        dst_port == 0 ==> result == None::<[u8; 4]>,
        // The gateway is this Mac's loopback, only while host loopback is on and
        // the port is not refused.
        dst_port != 0 && same(dst_ip, gateway) ==> (
            (result == Some(loopback()) && loopback_on && port_refused.ensures((dst_port,), false))
            || (result == None::<[u8; 4]> && (!loopback_on || port_refused.ensures((dst_port,), true)))),
        // While host loopback is off, the gateway reaches nothing.
        dst_port != 0 && same(dst_ip, gateway) && !loopback_on ==> result == None::<[u8; 4]>,
        // Any other address is dialled as it is exactly when it is not refused.
        dst_port != 0 && !same(dst_ip, gateway) ==> (
            (result == Some(dst_ip) && refused.ensures((dst_ip,), false))
            || (result == None::<[u8; 4]> && refused.ensures((dst_ip,), true))),
        // The only address ever produced besides the destination itself is the
        // loopback that stands for the gateway.
        result matches Some(ip) ==> (ip == dst_ip && !same(dst_ip, gateway)) || (ip == loopback() && same(dst_ip, gateway)),
{
/* EXECUTABLE_BODY */
}

fn main() {
    let gateway: [u8; 4] = [192, 168, 64, 1];
    let none = |port: u16| -> (r: bool) ensures !r { false };
    let only_8443 = |port: u16| -> (r: bool) ensures r == (port == 8443) { port == 8443 };
    let subnet = |ip: [u8; 4]| -> (r: bool) ensures r == (ip[0] == 192 && ip[1] == 168 && ip[2] == 64 && ip[3] != 1) {
        ip[0] == 192 && ip[1] == 168 && ip[2] == 64 && ip[3] != 1
    };
    let on = remote_for(gateway, 8080, true, none, gateway, subnet);
    assert(on == Some([127u8, 0, 0, 1]));
    let off = remote_for(gateway, 8080, false, none, gateway, subnet);
    assert(off == None::<[u8; 4]>);
    let refused_port = remote_for(gateway, 8443, true, only_8443, gateway, subnet);
    assert(refused_port == None::<[u8; 4]>);
    let other_port = remote_for(gateway, 8442, true, only_8443, gateway, subnet);
    assert(other_port == Some([127u8, 0, 0, 1]));
    let port_zero = remote_for(gateway, 0, true, none, gateway, subnet);
    assert(port_zero == None::<[u8; 4]>);
    let neighbour = remote_for([192, 168, 64, 7], 80, true, none, gateway, subnet);
    assert(neighbour == None::<[u8; 4]>);
    let public = remote_for([93, 184, 216, 34], 443, false, none, gateway, subnet);
    assert(public == Some([93u8, 184, 216, 34]));
    let public_zero = remote_for([93, 184, 216, 34], 0, false, none, gateway, subnet);
    assert(public_zero == None::<[u8; 4]>);
}

}
