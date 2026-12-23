//! The first port from `want` to `want + tries` (stopping at 65535, never
//! wrapping) that `available` says is free, asked in increasing order and
//! not beyond the first free one; none when every port of the window is taken.

pub(super) fn first_available(want: u16, tries: u16, available: impl Fn(u16) -> bool) -> Option<u16> {
    let last = want.saturating_add(tries);
    let mut port = want;
    loop {
        if available(port) {
            return Some(port);
        }
        if port == last {
            return None;
        }
        port += 1;
    }
}
