//! How many `fuse_forget_one` entries of a `FUSE_BATCH_FORGET` body to visit.

/// Bytes of `fuse_batch_forget_in` (count and padding) before the entries.
pub(super) const BATCH_FORGET_HEADER: usize = 8;
/// Bytes of one `fuse_forget_one` (nodeid and nlookup).
pub(super) const FORGET_ONE_BYTES: usize = 16;

/// The declared count, cut to the entries the body really holds.
pub(super) fn batch_forget_count(body_len: usize, count: u32) -> usize {
    if body_len < BATCH_FORGET_HEADER {
        return 0;
    }
    let held = (body_len - BATCH_FORGET_HEADER) / FORGET_ONE_BYTES;
    let declared = count as usize;
    if declared < held { declared } else { held }
}
