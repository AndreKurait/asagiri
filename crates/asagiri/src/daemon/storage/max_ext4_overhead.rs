//! The largest ext4 static metadata overhead `data.img` may carry
//! (storage.rs's `effective_vm_in_use`). Proved for every input by
//! proofs/asagiri-storage-effective-vm-in-use.rs.

/// Upper bound on ext4's static metadata overhead (`logical_len - capacity`:
/// superblocks, group descriptors, bitmaps, journal, and inode tables), capped
/// to 1/16th of `capacity` + 512 MiB so an online-grown `data.img` whose guest
/// filesystem has not resized yet never treats the unmounted tail as overhead.
pub(super) fn max_ext4_overhead(logical_len: u64, capacity: u64) -> u64 {
    if capacity == 0 || logical_len <= capacity {
        return 0;
    }
    let cap = (capacity >> 4).saturating_add(512 << 20);
    logical_len.saturating_sub(capacity).min(cap)
}
