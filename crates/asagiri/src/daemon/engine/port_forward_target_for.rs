//! The guest IPv4 address that host-side port forwards for a running container
//! target, or `None` when the container's network mode publishes no host forwards.
//!
//! On macOS (`!host_shares_netns`), a `--network host` container runs inside the
//! Linux VM's network namespace rather than macOS's own kernel, so Mac-side `-p`
//! listeners still bind on the Mac and forward to `127.0.0.1` in the guest (#732).
//! On Linux (`host_shares_netns`), `--network host` is the daemon's own network
//! namespace, so published `PortBindings` are discarded at runtime as Docker does
//! and the container binds its ports directly without `EADDRINUSE` (#764).
//! Endpoints on `--internal` networks (`internal == true`) never publish host ports.
//! The `container:` test is `str::starts_with("container:")`, byte by byte.
//! Proved for every input by proofs/asagiri-engine-port-forward-target-for.rs.

pub(super) fn port_forward_target_for(network_mode: &str, ip: Option<[u8; 4]>, internal: bool, host_shares_netns: bool) -> Option<[u8; 4]> {
    let m = network_mode.as_bytes();
    let container = m.len() >= 10
        && m[0] == b'c'
        && m[1] == b'o'
        && m[2] == b'n'
        && m[3] == b't'
        && m[4] == b'a'
        && m[5] == b'i'
        && m[6] == b'n'
        && m[7] == b'e'
        && m[8] == b'r'
        && m[9] == b':';
    if network_mode == "none" || container {
        None
    } else if network_mode == "host" {
        if host_shares_netns { None } else { Some([127, 0, 0, 1]) }
    } else if internal {
        None
    } else {
        match ip {
            Some([0, 0, 0, 0]) | None => None,
            given => given,
        }
    }
}
