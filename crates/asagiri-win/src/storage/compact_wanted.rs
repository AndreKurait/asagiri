//! Whether `reclaim_with` compacts `ext4.vhdx` offline after `fstrim`
//! (storage.rs's `should_compact_vhdx`, which passes reclaimable_bytes.rs's
//! `reclaimable_bytes`). Proved for every input by
//! proofs/win-storage-compact-wanted.rs.

/// Whether offline VHDX compaction (`Optimize-VHD` / `diskpart`) should run
/// after guest `fstrim`. Sparse VHDX files must never invoke `compact_vhdx`
/// (which fails on sparse VHDX files and would needlessly trigger UAC).
pub(super) fn compact_wanted(vhdx_sparse: bool, before: u64, mid: u64, effective_in_use: Option<u64>, reclaimable_bytes: impl Fn(Option<u64>, Option<u64>) -> Option<u64>) -> bool {
    if vhdx_sparse {
        return false;
    }
    match reclaimable_bytes(Some(mid), effective_in_use) {
        Some(reclaimable) => reclaimable > 0,
        None => mid >= before,
    }
}
