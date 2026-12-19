//! The port of the Mac's loopback a datagram to the host UDP listener was
//! sent to, from its destination `ip:port`. At the host address (tproxy) it
//! is the port the client dialled; at the listener's own port (the VM's
//! datagrams, redirected by the output chain) it is conntrack's to say
//! (`conntrack`, asked only then), and only when the original destination
//! was the host address. Anything else, a datagram sent straight to the
//! listener, would be a way past the rules to the Mac's loopback: refused,
//! as a direct TCP connection is.

pub(super) fn loopback_port_of(ip: [u8; 4], port: u16, host_addr: [u8; 4], relay_port: u16, conntrack: impl FnOnce() -> Option<([u8; 4], u16)>) -> Option<u16> {
    let port = if ip == host_addr {
        port
    } else if port == relay_port {
        match conntrack() {
            Some((was_ip, was_port)) if was_ip == host_addr => was_port,
            _ => return None,
        }
    } else {
        return None;
    };
    if port != relay_port { Some(port) } else { None }
}
