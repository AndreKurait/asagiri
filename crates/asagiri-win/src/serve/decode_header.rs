//! A frame header as read_frame (serve.rs) reads it off the bridge, the
//! inverse of header.rs. Proved for every input by
//! proofs/win-serve-decode-header.rs.

/// The largest frame either side accepts. Both send at most 64 KiB of
/// data per frame; without a bound, a length of up to 4 GiB was allocated
/// as read.
pub(super) const MAX_FRAME: usize = 1 << 20;

/// The kind, connection id and data length of a 9-byte header, the id and
/// length big-endian as `u32::from_be_bytes` reads them. The length comes
/// off the wire, so one over MAX_FRAME is refused (`Err` with that length)
/// before anything that size is allocated.
pub(super) fn decode_header(h: [u8; 9]) -> Result<(u8, u32, usize), usize> {
    let id = h[1] as u32 * 0x100_0000 + h[2] as u32 * 0x1_0000 + h[3] as u32 * 0x100 + h[4] as u32;
    let len = (h[5] as u32 * 0x100_0000 + h[6] as u32 * 0x1_0000 + h[7] as u32 * 0x100 + h[8] as u32) as usize;
    if len > MAX_FRAME {
        return Err(len);
    }
    Ok((h[0], id, len))
}
