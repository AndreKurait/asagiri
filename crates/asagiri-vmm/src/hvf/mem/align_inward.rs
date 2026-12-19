//! The whole host pages inside a guest range that host page reclaim may free:
//! `align_inward` trims `[off, off + len)` inward to multiples of
//! `HOST_PAGE_SIZE` so reclaim never touches adjacent live guest pages.

/// The macOS arm64 host page size: guest RAM is allocated, mapped and
/// reclaimed in whole pages of this many bytes.
pub const HOST_PAGE_SIZE: usize = 16384;

pub(super) fn align_inward(off: usize, len: usize) -> Option<(usize, usize)> {
    let end = off.checked_add(len)?;
    let start = (off.checked_add(HOST_PAGE_SIZE - 1)?) & !(HOST_PAGE_SIZE - 1);
    let end = end & !(HOST_PAGE_SIZE - 1);
    if end > start { Some((start, end - start)) } else { None }
}
