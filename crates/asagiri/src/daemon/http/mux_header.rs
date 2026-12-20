//! The 8-byte header of one frame of Docker's multiplexed stream.

/// `[stream, 0, 0, 0, len u32 big endian]` for a frame of `len` bytes. Docker's
/// length field is 32 bits, so a longer frame keeps only the low 32 bits of
/// its length (what `len as u32` gives; the mask says so to the prover).
pub(super) fn mux_header(stream: u8, len: usize) -> [u8; 8] {
    let n = (len as u64 & 0xffff_ffff) as u32;
    [stream, 0, 0, 0, (n >> 24) as u8, (n >> 16) as u8, (n >> 8) as u8, n as u8]
}
