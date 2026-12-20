//! The bytes `ext4.vhdx` counts as occupied once the measured metadata floor
//! is added (storage.rs's `compute_disk_metrics` and `reclaim_with`). Proved
//! for every input by proofs/win-storage-effective-vhdx-in-use.rs.

/// Effective bytes occupied inside `ext4.vhdx`, adding the measured post-compact
/// metadata floor (`recorded_overhead`, clamped downward if blocks were reused)
/// without guessing from WSL's 1 TB virtual capacity on an uncompacted dynamic VHDX.
pub(super) fn effective_vhdx_in_use(disk_host: Option<u64>, raw_in_use: Option<u64>, recorded_overhead: Option<u64>) -> (Option<u64>, Option<u64>) {
    let Some(raw) = raw_in_use else {
        return (None, None);
    };
    let Some(saved) = recorded_overhead else {
        return (Some(raw), None);
    };
    let overhead = match disk_host {
        Some(host) => saved.min(host.saturating_sub(raw)),
        None => saved,
    };
    let clamped = if overhead < saved { Some(overhead) } else { None };
    (Some(raw.saturating_add(overhead)), clamped)
}
