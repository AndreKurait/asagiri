//! The space Settings → Storage reports as reclaimable from `ext4.vhdx`
//! (storage.rs's `compute_disk_metrics`, and `should_compact_vhdx` through
//! compact_wanted.rs). Proved for every input by
//! proofs/win-storage-reclaimable-bytes.rs.

/// Reclaimable bytes below 64 MiB are reported as 0 to avoid prompting
/// pointless VHDX compaction over filesystem slack.
const RECLAIM_THRESHOLD: u64 = 64 << 20;

/// Reclaimable bytes from host `ext4.vhdx` allocated size vs in-use bytes
/// inside WSL, applying [`RECLAIM_THRESHOLD`].
pub(super) fn reclaimable_bytes(disk_host: Option<u64>, disk_in_use: Option<u64>) -> Option<u64> {
    let diff = disk_host?.saturating_sub(disk_in_use?);
    Some(if diff > RECLAIM_THRESHOLD { diff } else { 0 })
}
