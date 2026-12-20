//! A base-256 tar number (its first byte has the high bit set) as tar-rs
//! reads it: an 8-byte field is that byte without its marker bit followed by
//! seven bytes, big-endian; a longer field (the 12-byte size) is its last
//! eight bytes, big-endian, the leading ones ignored. A field shorter than
//! eight bytes panics, as tar-rs's slice of its last eight does.

pub(super) fn base256(field: &[u8]) -> u64 {
    if field.len() < 8 {
        panic!("a base-256 tar number has at least 8 bytes");
    }
    let mut n: u64 = 0;
    let mut index = field.len() - 8;
    if field.len() == 8 {
        n = (field[0] ^ 0x80) as u64;
        index = 1;
    }
    while index < field.len() {
        n = (n << 8) | field[index] as u64;
        index += 1;
    }
    n
}
