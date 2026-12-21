//! Whether a peer's cgroup v2 path is a registered cgroup or below it:
//! equal, or the registered path followed by `/`, so a sibling that only
//! shares a string prefix (`/a/b2` for `/a/b`) is not covered.

pub(super) fn cgroup_covers(peer: &[u8], cg: &[u8]) -> bool {
    if peer.len() < cg.len() {
        return false;
    }
    let mut i = 0usize;
    while i < cg.len() {
        if peer[i] != cg[i] {
            return false;
        }
        i += 1;
    }
    peer.len() == cg.len() || peer[cg.len()] == b'/'
}
