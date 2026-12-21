//! The close_range(2) arguments for `close_fds_from`: every descriptor number
//! from `min_fd` (at least 0) up to `u32::MAX` except `keep`, as an optional
//! range below `keep` and one range above it (or one range from the start
//! when `keep` is below it, which includes every negative `keep`). Each range
//! is nonempty, and no bound wraps.

pub(super) fn close_fds_ranges(min_fd: i32, keep: i32) -> (Option<(u32, u32)>, (u32, u32)) {
    let first = if min_fd < 0 { 0 } else { min_fd };
    if keep >= first {
        let below = if keep > first { Some((first as u32, (keep - 1) as u32)) } else { None };
        (below, (keep as u32 + 1, u32::MAX))
    } else {
        (None, (first as u32, u32::MAX))
    }
}
