//! Whether a host-bound session's `ip[4]` header asks for exactly the Mac's
//! `127.0.0.1`, on a port no container-domain router serves.

pub(super) fn host_bound_ip_allowed(ip: [u8; 4], port: u16, router: impl Fn(u16) -> bool) -> bool {
    ip == [127, 0, 0, 1] && !router(port)
}
