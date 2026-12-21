use vstd::prelude::*;

verus! {

/// What conntrack's answer `was` (the datagram's destination before the
/// output chain redirected it) leaves: its port, when it was the host
/// address and not the listener's own port.
spec fn from_conntrack(was: Option<([u8; 4], u16)>, host_addr: [u8; 4], relay_port: u16) -> Option<u16> {
    match was {
        Some((was_ip, was_port)) => if was_ip@ =~= host_addr@ && was_port != relay_port { Some(was_port) } else { None },
        None => None,
    }
}

fn loopback_port_of(ip: [u8; 4], port: u16, host_addr: [u8; 4], relay_port: u16, conntrack: impl FnOnce() -> Option<([u8; 4], u16)>) -> (result: Option<u16>)
    requires
        conntrack.requires(()),
    ensures
        ip@ =~= host_addr@ ==> result == (if port != relay_port { Some(port) } else { None::<u16> }),
        !(ip@ =~= host_addr@) && port != relay_port ==> result == None::<u16>,
        !(ip@ =~= host_addr@) && port == relay_port ==> exists|was: Option<([u8; 4], u16)>|
            #[trigger] conntrack.ensures((), was) && result == from_conntrack(was, host_addr, relay_port),
        match result { Some(p) => p != relay_port, None => true },
{
/* EXECUTABLE_BODY */
}

fn main() {
    let host: [u8; 4] = [198, 19, 248, 254];
    let relay: u16 = 1026;
    let tproxy = loopback_port_of(host, 5353, host, relay, || -> (r: Option<([u8; 4], u16)>) ensures r == None::<([u8; 4], u16)> { None });
    assert(tproxy == Some(5353u16));
    let tproxy_relay_port = loopback_port_of(host, relay, host, relay, || -> (r: Option<([u8; 4], u16)>) ensures r == None::<([u8; 4], u16)> { None });
    assert(tproxy_relay_port == None::<u16>);
    let listener: [u8; 4] = [127, 0, 0, 1];
    let from_vm = loopback_port_of(listener, relay, host, relay, || -> (r: Option<([u8; 4], u16)>) ensures r == Some(([198u8, 19u8, 248u8, 254u8], 5353u16)) { Some(([198, 19, 248, 254], 5353)) });
    assert(from_vm == Some(5353u16));
    let vm_to_listener = loopback_port_of(listener, relay, host, relay, || -> (r: Option<([u8; 4], u16)>) ensures r == Some(([198u8, 19u8, 248u8, 254u8], 1026u16)) { Some(([198, 19, 248, 254], 1026)) });
    assert(vm_to_listener == None::<u16>);
    let elsewhere = loopback_port_of(listener, relay, host, relay, || -> (r: Option<([u8; 4], u16)>) ensures r == Some(([10u8, 0u8, 0u8, 1u8], 5353u16)) { Some(([10, 0, 0, 1], 5353)) });
    assert(elsewhere == None::<u16>);
    let unknown = loopback_port_of(listener, relay, host, relay, || -> (r: Option<([u8; 4], u16)>) ensures r == None::<([u8; 4], u16)> { None });
    assert(unknown == None::<u16>);
    let straight = loopback_port_of(listener, 5353, host, relay, || -> (r: Option<([u8; 4], u16)>) ensures r == Some(([198u8, 19u8, 248u8, 254u8], 5353u16)) { Some(([198, 19, 248, 254], 5353)) });
    assert(straight == None::<u16>);
}

}
