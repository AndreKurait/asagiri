//! Whether a write leaves enough of the data disk free (ingest.rs `room_for`).
//! Proved for every input by proofs/asagiri-ingest-room-left.rs.

/// Free space a write must leave on the data disk.
pub const FREE_FLOOR: u64 = 1 << 30;

/// `free` is what the disk has free (`None`: unknown, which does not refuse);
/// a write of `more` bytes must leave `FREE_FLOOR` of it.
pub(super) fn room_left(free: Option<u64>, more: u64) -> bool {
    match free {
        Some(free) => free >= more.saturating_add(FREE_FLOOR),
        None => true,
    }
}
