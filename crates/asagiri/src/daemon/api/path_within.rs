//! Whether a normalized path is a directory or lies beneath it, compared as
//! bytes, component by component: `/Users/me` is within `/Users`, and so is
//! `/Users` itself, but `/Users2` is not.

pub(super) fn path_within(path: &[u8], dir: &[u8]) -> bool {
    if path.len() < dir.len() {
        return false;
    }
    let mut index = 0usize;
    while index < dir.len() {
        if path[index] != dir[index] {
            return false;
        }
        index += 1;
    }
    // Every byte of dir matched: what follows decides.
    path.len() == dir.len() || path[dir.len()] == b'/'
}
