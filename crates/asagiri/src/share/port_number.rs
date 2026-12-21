//! The port of a share target (`3000`, or the part after the last `:` of
//! `host:3000`): what `str::parse::<u16>` reads (decimal digits, leading
//! zeroes and one leading `+` allowed), when it is not 0. Read over the bytes
//! so the proof can see every step. proofs/asagiri-share-port-number.rs
//! verifies this exact function with Verus.

pub(super) fn port_number(p: &str) -> Option<u16> {
    let bytes = p.as_bytes();
    let mut index = if bytes.len() > 1 && bytes[0] == b'+' { 1 } else { 0 };
    let mut value = 0u32;
    while index < bytes.len() {
        let digit = match bytes[index] {
            b'0'..=b'9' => bytes[index] - b'0',
            _ => return None,
        };
        value = value * 10 + digit as u32;
        if value > 65535 {
            // More digits cannot bring the value back under u16::MAX.
            return None;
        }
        index += 1;
    }
    if value > 0 { Some(value as u16) } else { None }
}
