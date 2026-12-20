//! Whether a pinned peer holds a group: as its primary gid or as one of the
//! supplementary gids read from its `/proc/<pid>/status`.

pub(super) fn peer_holds_gid(gid: u32, groups: &[u32], want_gid: u32) -> bool {
    if gid == want_gid {
        return true;
    }
    let mut index = 0usize;
    while index < groups.len() {
        if groups[index] == want_gid {
            return true;
        }
        index += 1;
    }
    false
}
