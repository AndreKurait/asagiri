//! Where a guest TCP or UDP flow to `dst_ip:dst_port` goes on the Mac, or
//! `None` when it is refused. The gateway is this Mac's 127.0.0.1, only while
//! host loopback is on and never for a refused port; any other address is
//! dialled as it is unless `refused` says so.

pub(super) fn remote_for(dst_ip: [u8; 4], dst_port: u16, loopback_on: bool, port_refused: impl Fn(u16) -> bool, gateway: [u8; 4], refused: impl Fn([u8; 4]) -> bool) -> Option<[u8; 4]> {
    if dst_port == 0 {
        return None;
    }
    if dst_ip == gateway {
        return if loopback_on && !port_refused(dst_port) { Some([127, 0, 0, 1]) } else { None };
    }
    if refused(dst_ip) { None } else { Some(dst_ip) }
}
