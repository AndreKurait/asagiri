//! Recognize the first bytes of a zstd stream.

/// The magic number a zstd data frame begins with.
pub(super) const FRAME_MAGIC: u32 = 0xFD2F_B528;
/// Skippable frames: `0x184D2A50` through `0x184D2A5F`.
pub(super) const SKIPPABLE_MAGIC: u32 = 0x184D_2A50;

/// Whether `head`, the first bytes of a stream, begins a zstd stream: a data
/// frame or a skippable frame (`zstd:chunked` and seekable streams may begin
/// with one).
pub fn is_zstd(head: &[u8]) -> bool {
    if head.len() < 4 {
        return false;
    }
    // The first four bytes, little-endian.
    let magic = head[0] as u32
        | (head[1] as u32) << 8
        | (head[2] as u32) << 16
        | (head[3] as u32) << 24;
    magic == FRAME_MAGIC || magic & 0xFFFF_FFF0 == SKIPPABLE_MAGIC
}
