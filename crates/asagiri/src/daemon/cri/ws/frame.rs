//! A server frame (never masked): FIN and the opcode, the payload length in
//! the shortest of RFC 6455's three encodings, then the payload.

pub(super) fn frame(op: u8, data: &[u8]) -> Vec<u8> {
    let mut f = Vec::with_capacity(data.len().saturating_add(10));
    f.push(0x80 | op);
    match data.len() {
        n if n < 126 => f.push(n as u8),
        n if n <= 0xffff => {
            f.push(126);
            let n = n as u16;
            // Network byte order, as `u16::to_be_bytes`.
            f.extend_from_slice(&[(n >> 8) as u8, n as u8]);
        }
        n => {
            f.push(127);
            let n = n as u64;
            // Network byte order, as `u64::to_be_bytes`.
            f.extend_from_slice(&[(n >> 56) as u8, (n >> 48) as u8, (n >> 40) as u8, (n >> 32) as u8, (n >> 24) as u8, (n >> 16) as u8, (n >> 8) as u8, n as u8]);
        }
    }
    f.extend_from_slice(data);
    f
}
