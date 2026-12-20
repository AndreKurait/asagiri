//! Where a guest physical range lies in the guest RAM allocation:
//! `gpa_offset` is the single bounds gate behind every guest memory read,
//! write and reclaim, so `off..off + len` always lies inside the `size` bytes.

/// Guest physical address of the first byte of guest RAM.
pub const RAM_BASE: u64 = 0x8000_0000;

pub(super) fn gpa_offset(gpa: u64, len: usize, size: usize) -> Option<usize> {
    let off = gpa.checked_sub(RAM_BASE)?;
    let off = usize::try_from(off).ok()?;
    let end = off.checked_add(len)?;
    if end > size {
        return None;
    }
    Some(off)
}
