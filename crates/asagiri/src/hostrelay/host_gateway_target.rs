//! Whether `SO_ORIGINAL_DST` returned a valid host-gateway target: the port,
//! when the connection was destined to `host_addr` on a port that is neither
//! zero nor TCP port 53 (DNS stays with the distro).

pub(super) fn host_gateway_target(dst_ip: [u8; 4], dst_port: u16, host_addr: [u8; 4]) -> Option<u16> {
    let same_addr = dst_ip[0] == host_addr[0] && dst_ip[1] == host_addr[1] && dst_ip[2] == host_addr[2] && dst_ip[3] == host_addr[3];
    if same_addr && dst_port != 0 && dst_port != 53 { Some(dst_port) } else { None }
}
