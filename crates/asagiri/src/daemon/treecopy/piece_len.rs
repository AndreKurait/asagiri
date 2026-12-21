//! How much of a read `copy_range` looks at in one go: up to the next
//! 64 KiB boundary of the file, so the zeros it leaves out line up with the
//! blocks of any filesystem with blocks up to 64 KiB. Proved for every input
//! by proofs/asagiri-treecopy-piece-len.rs.

/// Zeros are skipped in runs of this size, at this alignment: what is left
/// unwritten stays a hole on any filesystem with blocks up to 64 KiB.
const BLOCK: usize = 64 << 10;

pub(super) fn piece_len(file_off: u64, left: usize) -> usize {
    (BLOCK - (file_off % BLOCK as u64) as usize).min(left)
}
