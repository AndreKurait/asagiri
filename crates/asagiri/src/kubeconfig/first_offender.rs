//! The first byte of an untrusted k3s.yaml that it may not hold: a tab, a CR
//! not followed by LF, any other ASCII control byte but LF, or DEL; and only
//! when there is none of those, the first Unicode C1 control character
//! (U+0080..=U+009F, in UTF-8 the bytes C2 80..=C2 9F). Accepted text has only
//! LF or CRLF line ends and no control character at all.

/// What the offending byte is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Offender {
    Tab,
    BareCr,
    Control,
    UnicodeControl,
}

pub(super) fn first_offender(bytes: &[u8]) -> Option<(usize, Offender)> {
    let mut idx = 0;
    while idx < bytes.len() {
        let b = bytes[idx];
        if b == b'\t' {
            return Some((idx, Offender::Tab));
        }
        if b == b'\r' && (idx + 1 >= bytes.len() || bytes[idx + 1] != b'\n') {
            return Some((idx, Offender::BareCr));
        }
        if (b < 0x20 && b != b'\n' && b != b'\r') || b == 0x7f {
            return Some((idx, Offender::Control));
        }
        idx += 1;
    }
    let mut idx = 0;
    while idx < bytes.len() {
        if bytes[idx] == 0xc2 && idx + 1 < bytes.len() && matches!(bytes[idx + 1], 0x80..=0x9f) {
            return Some((idx, Offender::UnicodeControl));
        }
        idx += 1;
    }
    None
}
