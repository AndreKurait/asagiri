//! The bytes as lowercase hex digits, two a byte, high nibble first (what
//! `format!("{x:02x}")` writes for each): the text carries secrets, seed
//! paths and cache keys through a tab- and comma-separated mount line, so
//! it must hold nothing but `0-9a-f` and must decode back to the bytes.

pub(super) fn hex_digits(b: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(b.len());
    let mut index = 0;
    while index < b.len() {
        let high = b[index] / 16;
        let low = b[index] % 16;
        out.push(if high < 10 { b'0' + high } else { b'a' + (high - 10) });
        out.push(if low < 10 { b'0' + low } else { b'a' + (low - 10) });
        index += 1;
    }
    out
}
