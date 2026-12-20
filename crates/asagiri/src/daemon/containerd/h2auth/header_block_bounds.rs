//! Where the HPACK header block of an HTTP/2 `HEADERS` frame lies: after the
//! 9-byte frame header, the pad-length byte (PADDED) and the 5 priority bytes
//! (PRIORITY), and before the padding. `None` for anything that is not a
//! complete, well-formed `HEADERS` frame.

/// HTTP/2 frame header size in bytes.
pub(super) const FRAME_HEADER_LEN: usize = 9;
/// HTTP/2 `HEADERS` frame type (RFC 9113 §6.2).
pub(super) const FRAME_TYPE_HEADERS: u8 = 0x01;
/// `HEADERS` frame flags.
pub(super) const FLAG_PADDED: u8 = 0x08;
pub(super) const FLAG_PRIORITY: u8 = 0x20;

pub(super) fn header_block_bounds(frame: &[u8]) -> Option<(usize, usize)> {
    if frame.len() < FRAME_HEADER_LEN || frame[3] != FRAME_TYPE_HEADERS {
        return None;
    }
    let payload_len = ((frame[0] as usize) << 16) | ((frame[1] as usize) << 8) | (frame[2] as usize);
    // The frame is its 9-byte header plus exactly the declared payload.
    if FRAME_HEADER_LEN + payload_len != frame.len() {
        return None;
    }
    let flags = frame[4];
    let mut hdr_start = FRAME_HEADER_LEN;
    let mut hdr_end = frame.len();
    if flags & FLAG_PADDED != 0 {
        if hdr_start >= hdr_end {
            return None;
        }
        let pad_len = frame[hdr_start] as usize;
        hdr_start += 1;
        if pad_len > hdr_end - hdr_start {
            return None;
        }
        hdr_end -= pad_len;
    }
    if flags & FLAG_PRIORITY != 0 {
        if hdr_end - hdr_start < 5 {
            return None;
        }
        hdr_start += 5;
    }
    Some((hdr_start, hdr_end))
}
