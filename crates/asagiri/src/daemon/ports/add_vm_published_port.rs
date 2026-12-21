//! Adds one TCP binding `(host_ip, container_port, port)` to the ports
//! published into the macOS VM: a host port already there keeps its first
//! container port and is widened to `0.0.0.0` by a wildcard binding;
//! otherwise the binding is appended.

pub(super) fn add_vm_published_port(out: &mut Vec<([u8; 4], u16, u16)>, host_ip: [u8; 4], container_port: u16, port: u16) {
    let mut i = 0;
    while i < out.len() {
        if out[i].2 == port {
            if host_ip == [0, 0, 0, 0] {
                out[i].0 = [0, 0, 0, 0];
            }
            return;
        }
        i += 1;
    }
    out.push((host_ip, container_port, port));
}
