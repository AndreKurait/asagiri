//! Reads a bridge frame's 9-byte header: the kind, the connection id and the
//! data length (each big-endian u32, as `u32::from_be_bytes` reads them). A
//! length above `MAX_FRAME` is returned as the error, before anything is
//! allocated for the data. Proved with `header` by
//! proofs/asagiri-bridge-frame-header.rs.

/// The largest frame either side accepts. Both send at most 64 KiB of
/// data per frame; without a bound, a length of up to 4 GiB was allocated
/// as read.
pub(super) const MAX_FRAME: usize = 1 << 20;

pub(super) fn decode_header(h: [u8; 9]) -> Result<(u8, u32, usize), usize> {
    let id = h[1] as u32 * 0x100_0000 + h[2] as u32 * 0x1_0000 + h[3] as u32 * 0x100 + h[4] as u32;
    let len = (h[5] as u32 * 0x100_0000 + h[6] as u32 * 0x1_0000 + h[7] as u32 * 0x100 + h[8] as u32) as usize;
    if len > MAX_FRAME {
        return Err(len);
    }
    Ok((h[0], id, len))
}
