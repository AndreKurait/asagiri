//! The close_range(2) arguments for `close_inherited`: every descriptor
//! from 3 up to `u32::MAX` except `keep`, as an optional range below `keep`
//! and one range above it. A `keep` below 3 (stdin, stdout, stderr or a
//! negative number) keeps nothing extra: one range from 3. Each range is
//! nonempty and no bound wraps.

pub(super) fn inherited_ranges(keep: Option<i32>) -> (Option<(u32, u32)>, (u32, u32)) {
    match keep {
        Some(fd) if fd >= 3 => {
            let fd = fd as u32;
            (if fd > 3 { Some((3, fd - 1)) } else { None }, (fd + 1, u32::MAX))
        }
        _ => (None, (3, u32::MAX)),
    }
}
