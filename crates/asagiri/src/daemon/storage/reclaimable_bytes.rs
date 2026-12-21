//! The space Settings → Storage reports as reclaimable from `data.img`
//! (storage.rs's `report`). Proved for every input by
//! proofs/asagiri-storage-reclaimable-bytes.rs.

/// Reclaimable bytes under this threshold (64 MiB) are reported as 0 so
/// filesystem metadata slack does not prompt pointless trims.
const RECLAIM_THRESHOLD: u64 = 64 << 20;

/// Reclaimable bytes from host-allocated disk size vs in-use bytes inside the
/// VM, applying [`RECLAIM_THRESHOLD`].
pub(super) fn reclaimable_bytes(disk_host: Option<u64>, disk_in_use: Option<u64>) -> Option<u64> {
    let diff = disk_host?.saturating_sub(disk_in_use?);
    Some(if diff > RECLAIM_THRESHOLD { diff } else { 0 })
}
