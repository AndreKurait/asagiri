//! A SPDY/3.1 frame's 8-byte header, as a client sends it: a data frame
//! (top bit clear) names its 31-bit stream, a control frame (top bit set)
//! its 15-bit version and 16-bit type; then the flags byte and the 24-bit
//! body length. The Verus contract uses this body.

/// One frame header. A control frame's flags are not used here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Head {
    Data { stream: u32, flags: u8, len: usize },
    Control { version: u16, typ: u16, len: usize },
}

pub(super) fn decode_head(h: [u8; 8]) -> Head {
    // Bytes 5..8: the body length, big endian.
    let len = ((h[5] as usize) << 16) | ((h[6] as usize) << 8) | (h[7] as usize);
    if h[0] & 0x80 == 0 {
        // A data frame: bytes 0..4 are the stream id, big endian.
        let stream = ((h[0] as u32) << 24) | ((h[1] as u32) << 16) | ((h[2] as u32) << 8) | (h[3] as u32);
        return Head::Data { stream, flags: h[4], len };
    }
    // A control frame: the version without the control bit, then the type.
    let version = (((h[0] & 0x7f) as u16) << 8) | (h[1] as u16);
    let typ = ((h[2] as u16) << 8) | (h[3] as u16);
    Head::Control { version, typ, len }
}
