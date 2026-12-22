//! The nameservers `dns_servers` keeps of those a resolv.conf lists
//! (`found`, in file order): each one once, at its first appearance, and a
//! loopback one (`127.0.0.0/8`) only when `allow_loopback` is set.
//! (Addresses are compared byte by byte, which is what `==` on them does.)

pub(super) fn distinct_servers(found: &[[u8; 4]], allow_loopback: bool) -> Vec<[u8; 4]> {
    let mut out: Vec<[u8; 4]> = Vec::new();
    let mut j = 0usize;
    while j < found.len() {
        let ip = found[j];
        // A loopback server when it is not allowed, or one already kept.
        let mut skip = !allow_loopback && ip[0] == 127;
        let mut k = 0usize;
        while k < out.len() && !skip {
            skip = out[k][0] == ip[0] && out[k][1] == ip[1] && out[k][2] == ip[2] && out[k][3] == ip[3];
            k += 1;
        }
        if !skip {
            out.push(ip);
        }
        j += 1;
    }
    out
}
