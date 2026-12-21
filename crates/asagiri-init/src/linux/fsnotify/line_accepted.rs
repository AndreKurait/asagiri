//! Whether the raiser accepts a line `OP<TAB>PATH`, given the bytes of `op`
//! and `path` and whether `path` is a WSL drive path (`wsl_drive`): the path
//! has fewer than 4096 bytes, no newline, carriage return or NUL and no `..`
//! component, and `C`, `M`, `A` or `D` names a path under `/mnt/mac/` or on a
//! WSL drive, `L` or `E` names `/mnt/mac` itself, and `P` or `U` a path on a
//! WSL drive. Every other op is refused.

pub(super) fn line_accepted(op: &[u8], path: &[u8], wsl_drive: bool) -> bool {
    if path.len() >= 4096 {
        return false;
    }
    let mut i = 0;
    while i < path.len() {
        let b = path[i];
        if b == b'\n' || b == b'\r' || b == 0 {
            return false;
        }
        // A `..` component: a dot at a component's start, a second dot, then
        // the component's end.
        if b == b'.'
            && (i == 0 || path[i - 1] == b'/')
            && i + 1 < path.len()
            && path[i + 1] == b'.'
            && (i + 2 == path.len() || path[i + 2] == b'/')
        {
            return false;
        }
        i += 1;
    }
    let mac = path.len() >= 8
        && path[0] == b'/'
        && path[1] == b'm'
        && path[2] == b'n'
        && path[3] == b't'
        && path[4] == b'/'
        && path[5] == b'm'
        && path[6] == b'a'
        && path[7] == b'c';
    let is_mac = mac && path.len() > 9 && path[8] == b'/';
    let is_mac_root = mac && path.len() == 8;
    if op.len() != 1 {
        return false;
    }
    match op[0] {
        b'C' | b'M' | b'A' | b'D' => is_mac || wsl_drive,
        b'L' | b'E' => is_mac_root,
        b'P' | b'U' => wsl_drive,
        _ => false,
    }
}
