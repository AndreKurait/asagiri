//! The fixed 44-byte little-endian header of a virtio-vsock packet that the
//! guest put in a TX descriptor chain, and whether the payload length it
//! announces is all there. The type field (bytes 28..30) is not read.

/// Length of a virtio-vsock packet header.
pub(super) const HDR_LEN: usize = 44;

/// The header fields of one packet, and the length of the payload that
/// follows it at `raw[HDR_LEN..HDR_LEN + len]`.
pub(super) struct VsockHeader {
    pub(super) src_cid: u64,
    pub(super) dst_cid: u64,
    pub(super) src_port: u32,
    pub(super) dst_port: u32,
    pub(super) op: u16,
    pub(super) flags: u32,
    pub(super) buf_alloc: u32,
    pub(super) fwd_cnt: u32,
    pub(super) len: usize,
}

pub(super) fn decode_header(raw: &[u8]) -> Option<VsockHeader> {
    if raw.len() < HDR_LEN {
        return None;
    }
    let len = (raw[24] as u32 + raw[25] as u32 * 0x100 + raw[26] as u32 * 0x1_0000 + raw[27] as u32 * 0x100_0000) as usize;
    if raw.len() - HDR_LEN < len {
        return None;
    }
    Some(VsockHeader {
        src_cid: raw[0] as u64
            + raw[1] as u64 * 0x100
            + raw[2] as u64 * 0x1_0000
            + raw[3] as u64 * 0x100_0000
            + raw[4] as u64 * 0x1_0000_0000
            + raw[5] as u64 * 0x100_0000_0000
            + raw[6] as u64 * 0x1_0000_0000_0000
            + raw[7] as u64 * 0x100_0000_0000_0000,
        dst_cid: raw[8] as u64
            + raw[9] as u64 * 0x100
            + raw[10] as u64 * 0x1_0000
            + raw[11] as u64 * 0x100_0000
            + raw[12] as u64 * 0x1_0000_0000
            + raw[13] as u64 * 0x100_0000_0000
            + raw[14] as u64 * 0x1_0000_0000_0000
            + raw[15] as u64 * 0x100_0000_0000_0000,
        src_port: raw[16] as u32 + raw[17] as u32 * 0x100 + raw[18] as u32 * 0x1_0000 + raw[19] as u32 * 0x100_0000,
        dst_port: raw[20] as u32 + raw[21] as u32 * 0x100 + raw[22] as u32 * 0x1_0000 + raw[23] as u32 * 0x100_0000,
        op: raw[30] as u16 + raw[31] as u16 * 0x100,
        flags: raw[32] as u32 + raw[33] as u32 * 0x100 + raw[34] as u32 * 0x1_0000 + raw[35] as u32 * 0x100_0000,
        buf_alloc: raw[36] as u32 + raw[37] as u32 * 0x100 + raw[38] as u32 * 0x1_0000 + raw[39] as u32 * 0x100_0000,
        fwd_cnt: raw[40] as u32 + raw[41] as u32 * 0x100 + raw[42] as u32 * 0x1_0000 + raw[43] as u32 * 0x100_0000,
        len,
    })
}
