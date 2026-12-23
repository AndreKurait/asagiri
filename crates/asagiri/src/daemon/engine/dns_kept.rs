//! Which `--dns` servers the guest gets, in order: the first
//! `MAX_DNS_SERVERS` IPv4 ones (the embedded DNS asks them, as Docker's does)
//! and, apart from them, the first `MAX_DNS_SERVERS` others (IPv6, for
//! resolv.conf), so neither family takes the other's place. `v4[i]` says
//! whether server `i` is IPv4. Proved for every list by
//! proofs/asagiri-engine-dns-kept.rs.

/// The most `--dns` servers of each family a container uses, as with Docker.
pub(super) const MAX_DNS_SERVERS: usize = 3;

pub(super) fn dns_kept(v4: &[bool]) -> Vec<bool> {
    let mut kept = Vec::new();
    let mut kept4 = 0usize;
    let mut kept_other = 0usize;
    let mut index = 0;
    while index < v4.len() {
        if v4[index] {
            if kept4 < MAX_DNS_SERVERS {
                kept4 += 1;
                kept.push(true);
            } else {
                kept.push(false);
            }
        } else if kept_other < MAX_DNS_SERVERS {
            kept_other += 1;
            kept.push(true);
        } else {
            kept.push(false);
        }
        index += 1;
    }
    kept
}
