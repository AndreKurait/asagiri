//! The frame kinds whose fields sit at fixed offsets, decoded without
//! touching a string.

/// Bytes before the payload: length plus kind.
pub(super) const FRAME_HEADER: usize = 6;

pub(super) const HELLO: u16 = 1;
pub(super) const WELCOME: u16 = 2;
pub(super) const REFUSED: u16 = 3;
pub(super) const OPEN: u16 = 4;
pub(super) const DATA: u16 = 5;
pub(super) const WINDOW: u16 = 6;
pub(super) const CLOSE: u16 = 7;
pub(super) const RESET: u16 = 8;
pub(super) const PING: u16 = 9;
pub(super) const PONG: u16 = 10;
pub(super) const NOTICE: u16 = 11;
pub(super) const GOODBYE: u16 = 12;
pub(super) const CHALLENGE: u16 = 13;
pub(super) const ATTEST: u16 = 14;
pub(super) const JOIN: u16 = 15;
pub(super) const JOINED: u16 = 16;
pub(super) const CHUNK: u16 = 17;

/// What [`decode_fixed`] makes of one frame.
pub(super) enum Fixed<'a> {
    Data { stream: u32, data: &'a [u8] },
    Window { stream: u32, credit: u32 },
    Close { stream: u32 },
    Reset { stream: u32 },
    Ping(u64),
    Pong(u64),
    Challenge { nonce: [u8; 32] },
    Joined,
    Chunk { stream: u32, seq: u32, fin: bool, data: &'a [u8] },
    /// The frame or its payload ends before a field does.
    Truncated,
    /// A kind the protocol does not define.
    UnknownKind(u16),
    /// A kind with string fields, which the caller decodes.
    Strings(u16),
}

pub(super) fn decode_fixed(frame: &[u8]) -> Fixed<'_> {
    if frame.len() < FRAME_HEADER {
        return Fixed::Truncated;
    }
    let kind = (frame[4] as u16) | ((frame[5] as u16) << 8);
    let p = &frame[FRAME_HEADER..frame.len()];
    let n = p.len();
    // The payload bytes the kind's fixed fields take.
    let need = match kind {
        DATA | CLOSE | RESET => 4,
        WINDOW | PING | PONG => 8,
        CHUNK => 9,
        CHALLENGE => 32,
        _ => 0,
    };
    if n < need {
        return Fixed::Truncated;
    }
    match kind {
        HELLO | WELCOME | REFUSED | OPEN | NOTICE | GOODBYE | ATTEST | JOIN => Fixed::Strings(kind),
        JOINED => Fixed::Joined,
        DATA | WINDOW | CLOSE | RESET | CHUNK => {
            let stream = (p[0] as u32) | ((p[1] as u32) << 8) | ((p[2] as u32) << 16) | ((p[3] as u32) << 24);
            if kind == DATA {
                Fixed::Data { stream, data: &p[4..n] }
            } else if kind == CLOSE {
                Fixed::Close { stream }
            } else if kind == RESET {
                Fixed::Reset { stream }
            } else {
                let second = (p[4] as u32) | ((p[5] as u32) << 8) | ((p[6] as u32) << 16) | ((p[7] as u32) << 24);
                if kind == WINDOW {
                    Fixed::Window { stream, credit: second }
                } else {
                    Fixed::Chunk { stream, seq: second, fin: p[8] != 0, data: &p[9..n] }
                }
            }
        }
        PING | PONG => {
            let low = (p[0] as u64) | ((p[1] as u64) << 8) | ((p[2] as u64) << 16) | ((p[3] as u64) << 24);
            let high = (p[4] as u64) | ((p[5] as u64) << 8) | ((p[6] as u64) << 16) | ((p[7] as u64) << 24);
            let value = low | (high << 32);
            if kind == PING { Fixed::Ping(value) } else { Fixed::Pong(value) }
        }
        CHALLENGE => {
            let mut nonce = [0u8; 32];
            let mut i = 0;
            while i < 32 {
                nonce[i] = p[i];
                i += 1;
            }
            Fixed::Challenge { nonce }
        }
        _ => Fixed::UnknownKind(kind),
    }
}
