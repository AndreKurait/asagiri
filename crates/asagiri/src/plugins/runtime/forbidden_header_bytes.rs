//! Whether a plugin-supplied request header name is one Asagiri drops: a
//! hop-by-hop or framing header (compared without regard to ASCII case), any
//! `Proxy-*` header, or a name holding CR or LF (header injection).

pub(super) fn forbidden_header_bytes(name: &[u8]) -> bool {
    let mut low: Vec<u8> = Vec::new();
    let mut index = 0usize;
    while index < name.len() {
        let byte = name[index];
        if byte == b'\r' || byte == b'\n' {
            return true;
        }
        let lowered = match byte {
            b'A'..=b'Z' => byte + 32,
            _ => byte,
        };
        low.push(lowered);
        index += 1;
    }
    matches!(
        low.as_slice(),
        [b'h', b'o', b's', b't']
            | [b'c', b'o', b'n', b'n', b'e', b'c', b't', b'i', b'o', b'n']
            | [b'k', b'e', b'e', b'p', b'-', b'a', b'l', b'i', b'v', b'e']
            | [b't', b'r', b'a', b'n', b's', b'f', b'e', b'r', b'-', b'e', b'n', b'c', b'o', b'd', b'i', b'n', b'g']
            | [b'c', b'o', b'n', b't', b'e', b'n', b't', b'-', b'l', b'e', b'n', b'g', b't', b'h']
            | [b'u', b'p', b'g', b'r', b'a', b'd', b'e']
            | [b't', b'e']
            | [b't', b'r', b'a', b'i', b'l', b'e', b'r']
    ) || (low.len() >= 6
        && low[0] == b'p'
        && low[1] == b'r'
        && low[2] == b'o'
        && low[3] == b'x'
        && low[4] == b'y'
        && low[5] == b'-')
}
