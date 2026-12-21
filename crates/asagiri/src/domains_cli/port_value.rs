//! A router port `asagiri domains set --http/--https` takes: what
//! `str::parse::<u16>` reads (decimal digits, leading zeroes and one leading
//! `+` allowed), when it is not 0. Read over the bytes so the proof can see
//! every step; proved for every text by
//! proofs/asagiri-domains-cli-port-value.rs.

pub(super) fn port_value(v: &str) -> Option<u16> {
    let bytes = v.as_bytes();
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
    if value != 0 { Some(value as u16) } else { None }
}
