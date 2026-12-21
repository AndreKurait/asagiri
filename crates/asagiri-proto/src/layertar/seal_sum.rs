//! The checksum of a tar header block, as Go's `setFormat` sums it.

/// Writes the USTAR magic and version into a header block (`BLOCK` bytes),
/// fills the checksum field with spaces and returns the sum of every byte of
/// the block: what Go's `setFormat` computes before it writes the checksum.
// The prover reads the bytes of an array literal but not of a byte string.
#[allow(clippy::byte_char_slices)]
pub(super) fn seal_sum(b: &mut [u8; 512]) -> u32 {
    b[257..263].copy_from_slice(&[b'u', b's', b't', b'a', b'r', 0]);
    b[263..265].copy_from_slice(&[b'0', b'0']);
    b[148..156].copy_from_slice(&[b' '; 8]);
    let mut sum: u32 = 0;
    let mut i = 0;
    while i < b.len() {
        sum += u32::from(b[i]);
        i += 1;
    }
    sum
}
