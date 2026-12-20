//! The budget of a `.kpkg` extraction after one more regular file: at most
//! `MAX_KPKG_FILES` files and `MAX_KPKG_EXTRACTED_BYTES` bytes in all, for
//! every size an archive header can claim.

/// The most bytes a `.kpkg` may extract to (64 MiB).
pub(super) const MAX_KPKG_EXTRACTED_BYTES: u64 = 64 * 1024 * 1024;
/// The most regular files a `.kpkg` may hold.
pub(super) const MAX_KPKG_FILES: usize = 500;

/// The limit one more file would break.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum KpkgLimit {
    Files,
    Bytes,
}

/// After `file_count` files of `total_bytes` bytes, one more of `size` bytes:
/// the new count, the new total and how many bytes to read from the entry
/// (the bytes left in the budget plus one, so a longer entry is noticed).
pub(super) fn kpkg_entry_budget(file_count: usize, total_bytes: u64, size: u64) -> Result<(usize, u64, u64), KpkgLimit> {
    if file_count >= MAX_KPKG_FILES {
        return Err(KpkgLimit::Files);
    }
    let total = total_bytes.saturating_add(size);
    if total > MAX_KPKG_EXTRACTED_BYTES {
        return Err(KpkgLimit::Bytes);
    }
    Ok((file_count + 1, total, MAX_KPKG_EXTRACTED_BYTES - (total - size) + 1))
}
