//! Effective bytes in use inside `data.img` (storage.rs's
//! `effective_vm_in_use`, which passes max_ext4_overhead.rs's
//! `max_ext4_overhead`). Proved for every input by
//! proofs/asagiri-storage-effective-vm-in-use.rs.

/// Effective bytes in use inside `data.img`, combining occupied filesystem
/// data blocks (`raw_in_use`) with allocated non-trimmable ext4 metadata so
/// `reclaimable_bytes(disk_host, effective_in_use)` matches what `FITRIM` can
/// actually return to macOS.
pub(super) fn effective_vm_in_use(disk_host: Option<u64>, logical_len: Option<u64>, raw_in_use: Option<u64>, capacity: Option<u64>, recorded_overhead: Option<u64>, max_ext4_overhead: impl Fn(u64, u64) -> u64) -> (Option<u64>, Option<u64>) {
    let Some(raw) = raw_in_use else {
        return (None, None);
    };
    let ext4_meta = match (logical_len, capacity) {
        (Some(len), Some(cap)) => max_ext4_overhead(len, cap),
        _ => 0,
    };
    let overhead = match recorded_overhead {
        Some(saved) => match disk_host {
            // If host allocation minus used data shrank below the saved floor
            // (e.g. newly written files reused previously-allocated blocks),
            // clamp downward and update the saved floor.
            Some(host) => saved.min(host.saturating_sub(raw)),
            None => saved,
        },
        None => {
            // Before the first explicit reclaim records an exact post-FITRIM
            // floor: a fresh disk (< 1 GiB of files) has near-zero initialized
            // inode tables, whereas a mature populated disk (>= 1 GiB of files)
            // has already completed `ext4lazyinit` across its block groups.
            if raw >= (1 << 30) {
                match disk_host {
                    Some(host) => ext4_meta.min(host.saturating_sub(raw)),
                    None => ext4_meta,
                }
            } else {
                0
            }
        }
    };
    let clamped_update = match recorded_overhead {
        Some(saved) if overhead < saved => Some(overhead),
        _ => None,
    };
    (Some(raw.saturating_add(overhead)), clamped_update)
}
