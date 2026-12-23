//! Where a `-v` spec (HostConfig.Binds) splits: `(i, j)` with the source
//! before the `:` at `i`, the target between it and `j`, and the options
//! after the `:` at `j` (none when `j` is the spec's length). `drive` is
//! the length of a drive prefix (`C:`, `\\?\C:`) that may hold the
//! source's own colon, or 0: the drive's colon is the source's only when
//! an absolute target follows it (`C:\src:/app`); `c:/app` is the volume
//! `c` at /app, as in moby's Windows parser. No `:` after the source, or
//! more than two after it, is not a spec.

pub(super) fn split_points(spec: &[u8], drive: usize) -> Option<(usize, usize)> {
    // The first `:` after the drive's.
    let mut colon = drive;
    while colon < spec.len() && spec[colon] != b':' {
        colon += 1;
    }
    let skip = if drive > 0 && colon < spec.len() && colon + 1 < spec.len() && spec[colon + 1] == b'/' { drive } else { 0 };
    let mut source_end = skip;
    while source_end < spec.len() && spec[source_end] != b':' {
        source_end += 1;
    }
    if source_end >= spec.len() {
        return None;
    }
    let mut target_end = source_end + 1;
    while target_end < spec.len() && spec[target_end] != b':' {
        target_end += 1;
    }
    if target_end < spec.len() {
        let mut rest = target_end + 1;
        while rest < spec.len() {
            if spec[rest] == b':' {
                return None;
            }
            rest += 1;
        }
    }
    Some((source_end, target_end))
}
