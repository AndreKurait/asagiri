//! The API server port `asagiri k8s set --port` takes: what `str::parse::<u16>`
//! reads (decimal digits, leading zeroes and one leading `+` allowed), when it
//! is 1024 or more. Read over the bytes so the proof can see every step.

pub(super) fn valid_port(p: &str) -> Option<u16> {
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
    if value >= 1024 { Some(value as u16) } else { None }
}
