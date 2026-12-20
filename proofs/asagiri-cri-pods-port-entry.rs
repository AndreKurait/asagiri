use vstd::prelude::*;

verus! {

/* EXECUTABLE_ITEMS */

spec fn port(p: i32) -> bool {
    1 <= p <= 65535
}

// The protocol may be used here.
spec fn usable(protocol: Option<Transport>, allow_sctp: bool) -> bool {
    match protocol {
        Some(Transport::Tcp) => true,
        Some(Transport::Udp) => true,
        Some(Transport::Sctp) => allow_sctp,
        None => false,
    }
}

fn port_entry(container_port: i32, host_port: i32, protocol: Option<Transport>, allow_sctp: bool) -> (result: PortEntry)
    ensures
        host_port == 0 ==> result == PortEntry::Skip,
        host_port != 0 && !usable(protocol, allow_sctp) ==> result == PortEntry::BadProtocol,
        host_port != 0 && usable(protocol, allow_sctp) && !(port(container_port) && port(host_port)) ==> result == PortEntry::OutOfRange,
        host_port != 0 && usable(protocol, allow_sctp) && port(container_port) && port(host_port)
            ==> result == PortEntry::Keep(host_port as u16, container_port as u16, protocol.unwrap()),
        match result {
            PortEntry::Keep(h, c, t) => h as int == host_port as int && c as int == container_port as int && h >= 1 && c >= 1
                && Some(t) == protocol && (t == Transport::Sctp ==> allow_sctp),
            _ => true,
        },
{
/* EXECUTABLE_BODY */
}

fn main() {
    let r = port_entry(80, 8080, Some(Transport::Tcp), false);
    assert(r == PortEntry::Keep(8080u16, 80u16, Transport::Tcp));
    let r = port_entry(-5, 0, None, false);
    assert(r == PortEntry::Skip);
    let r = port_entry(53, 53, Some(Transport::Udp), false);
    assert(r == PortEntry::Keep(53u16, 53u16, Transport::Udp));
    let r = port_entry(9, 9, Some(Transport::Sctp), false);
    assert(r == PortEntry::BadProtocol);
    let r = port_entry(9, 9, Some(Transport::Sctp), true);
    assert(r == PortEntry::Keep(9u16, 9u16, Transport::Sctp));
    let r = port_entry(80, 8080, None, true);
    assert(r == PortEntry::BadProtocol);
    let r = port_entry(0, 8080, Some(Transport::Tcp), false);
    assert(r == PortEntry::OutOfRange);
    let r = port_entry(65535, 65535, Some(Transport::Tcp), false);
    assert(r == PortEntry::Keep(65535u16, 65535u16, Transport::Tcp));
    let r = port_entry(65536, 1, Some(Transport::Tcp), false);
    assert(r == PortEntry::OutOfRange);
    let r = port_entry(1, 65536, Some(Transport::Tcp), false);
    assert(r == PortEntry::OutOfRange);
    let r = port_entry(1, -1, Some(Transport::Udp), false);
    assert(r == PortEntry::OutOfRange);
    let r = port_entry(i32::MIN, i32::MAX, Some(Transport::Udp), false);
    assert(r == PortEntry::OutOfRange);
    let r = port_entry(1, 1, None, false);
    assert(r == PortEntry::BadProtocol);
    let r = port_entry(70000, 1, None, false);
    assert(r == PortEntry::BadProtocol);
}

}
