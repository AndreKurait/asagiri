//! `HTTP/1.1 200 OK` at the start of a response → 200.
//!
//! The minor version byte is not checked; the code is exactly three digits,
//! followed by the end of the input, a space, CR or LF.
//! proofs/asagiri-share-parse-status-line.rs verifies this exact function body with Verus.

/// The bytes every HTTP/1.x status line starts with.
#[allow(clippy::byte_char_slices)]
const HTTP_1: [u8; 7] = [b'H', b'T', b'T', b'P', b'/', b'1', b'.'];

pub fn parse_status_line(b: &[u8]) -> Option<u16> {
    if b.len() < 12 || b[..7] != HTTP_1 || b[8] != b' ' {
        return None;
    }
    if b.len() > 12 && !matches!(b[12], b' ' | b'\r' | b'\n') {
        return None;
    }
    // A byte below `0` wraps to above 9, so `> 9` refuses every non-digit.
    let (hundreds, tens, ones) = (b[9].wrapping_sub(b'0'), b[10].wrapping_sub(b'0'), b[11].wrapping_sub(b'0'));
    if hundreds > 9 || tens > 9 || ones > 9 {
        return None;
    }
    Some(u16::from(hundreds) * 100 + u16::from(tens) * 10 + u16::from(ones))
}
