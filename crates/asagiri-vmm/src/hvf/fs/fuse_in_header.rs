//! The fixed 40-byte little-endian `fuse_in_header` at the start of every
//! FUSE request. Its own length field (bytes 0..4) and padding (32..40) are
//! not read: the descriptor chain gives the request's length.

/// Length of `fuse_in_header`; the request body starts here.
pub(super) const FUSE_IN_HEADER_LEN: usize = 40;

/// The header fields of one request.
pub(super) struct FuseInHeader {
    pub(super) opcode: u32,
    pub(super) unique: u64,
    pub(super) nodeid: u64,
    pub(super) uid: u32,
    pub(super) gid: u32,
}

pub(super) fn fuse_in_header(req: &[u8]) -> Option<FuseInHeader> {
    if req.len() < FUSE_IN_HEADER_LEN {
        return None;
    }
    Some(FuseInHeader {
        opcode: req[4] as u32 + req[5] as u32 * 0x100 + req[6] as u32 * 0x1_0000 + req[7] as u32 * 0x100_0000,
        unique: req[8] as u64
            + req[9] as u64 * 0x100
            + req[10] as u64 * 0x1_0000
            + req[11] as u64 * 0x100_0000
            + req[12] as u64 * 0x1_0000_0000
            + req[13] as u64 * 0x100_0000_0000
            + req[14] as u64 * 0x1_0000_0000_0000
            + req[15] as u64 * 0x100_0000_0000_0000,
        nodeid: req[16] as u64
            + req[17] as u64 * 0x100
            + req[18] as u64 * 0x1_0000
            + req[19] as u64 * 0x100_0000
            + req[20] as u64 * 0x1_0000_0000
            + req[21] as u64 * 0x100_0000_0000
            + req[22] as u64 * 0x1_0000_0000_0000
            + req[23] as u64 * 0x100_0000_0000_0000,
        uid: req[24] as u32 + req[25] as u32 * 0x100 + req[26] as u32 * 0x1_0000 + req[27] as u32 * 0x100_0000,
        gid: req[28] as u32 + req[29] as u32 * 0x100 + req[30] as u32 * 0x1_0000 + req[31] as u32 * 0x100_0000,
    })
}
