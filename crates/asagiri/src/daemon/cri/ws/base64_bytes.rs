//! Standard base64 with padding (RFC 4648 section 4), as ASCII bytes, for
//! the WebSocket handshake and `base64.channel.k8s.io`: each group of three
//! input bytes becomes four digits, and a last group of one or two bytes is
//! padded with `=` to four. The Verus contract uses this body.

/// The 64 digits, in the order of their values.
#[allow(clippy::byte_char_slices)]
const A: [u8; 64] = [
    b'A', b'B', b'C', b'D', b'E', b'F', b'G', b'H', b'I', b'J', b'K', b'L', b'M', b'N', b'O', b'P',
    b'Q', b'R', b'S', b'T', b'U', b'V', b'W', b'X', b'Y', b'Z', b'a', b'b', b'c', b'd', b'e', b'f',
    b'g', b'h', b'i', b'j', b'k', b'l', b'm', b'n', b'o', b'p', b'q', b'r', b's', b't', b'u', b'v',
    b'w', b'x', b'y', b'z', b'0', b'1', b'2', b'3', b'4', b'5', b'6', b'7', b'8', b'9', b'+', b'/',
];

pub(super) fn base64_bytes(bytes: &[u8]) -> Vec<u8> {
    let mut out: Vec<u8> = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        let rest = bytes.len() - i;
        let n = ((bytes[i] as u32) << 16)
            | (if rest > 1 { (bytes[i + 1] as u32) << 8 } else { 0 })
            | (if rest > 2 { bytes[i + 2] as u32 } else { 0 });
        out.push(A[(n >> 18) as usize & 63]);
        out.push(A[(n >> 12) as usize & 63]);
        out.push(if rest > 1 { A[(n >> 6) as usize & 63] } else { b'=' });
        out.push(if rest > 2 { A[n as usize & 63] } else { b'=' });
        i += std::cmp::min(rest, 3);
    }
    out
}
