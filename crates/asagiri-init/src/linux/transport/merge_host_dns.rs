//! `host_dns_from`'s choice between the two resolv.conf files: the servers of
//! `/etc/resolv.conf` (`resolv`) as they are when one of them is outside
//! 127/8; otherwise (none, or only loopback stubs) followed by each of
//! systemd-resolved's upstreams (`fallback`) not already listed, in order.
//! (Addresses are compared byte by byte, which is what `==` on them does.)

pub(super) fn merge_host_dns(resolv: Vec<[u8; 4]>, fallback: &[[u8; 4]]) -> Vec<[u8; 4]> {
    let mut out = resolv;
    let mut all_loopback = true;
    let mut i = 0usize;
    while i < out.len() {
        if out[i][0] != 127 {
            all_loopback = false;
        }
        i += 1;
    }
    if all_loopback {
        let mut j = 0usize;
        while j < fallback.len() {
            let ip = fallback[j];
            let mut listed = false;
            let mut k = 0usize;
            while k < out.len() && !listed {
                listed = out[k][0] == ip[0] && out[k][1] == ip[1] && out[k][2] == ip[2] && out[k][3] == ip[3];
                k += 1;
            }
            if !listed {
                out.push(ip);
            }
            j += 1;
        }
    }
    out
}
