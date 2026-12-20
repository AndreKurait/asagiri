//! Convert a whole number of GiB to the data disk's size in bytes.

/// One GiB in bytes.
pub(super) const GIB: u64 = 1 << 30;

pub(super) fn gib_bytes(gb: u64) -> Option<u64> {
    if gb == 0 {
        return None;
    }
    match gb.checked_mul(GIB) {
        Some(bytes) if bytes <= i64::MAX as u64 => Some(bytes),
        _ => None,
    }
}
