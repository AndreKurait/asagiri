//! The length an agent message's four-byte header announces
//! (draft-miller-ssh-agent: `uint32 length`, big-endian), when it is one a
//! frame may have: at least one byte (the type) and at most
//! [`MAX_MESSAGE`]. Anything else closes the connection before a byte of
//! the frame is read or allocated.

/// A request larger than this is not an agent request (OpenSSH's own
/// agent takes at most 256 KiB).
pub(super) const MAX_MESSAGE: usize = 256 << 10;

pub(super) fn frame_len(header: [u8; 4]) -> Option<usize> {
    let len = header[0] as usize * 0x100_0000 + header[1] as usize * 0x1_0000 + header[2] as usize * 0x100 + header[3] as usize;
    if len == 0 || len > MAX_MESSAGE {
        return None;
    }
    Some(len)
}
