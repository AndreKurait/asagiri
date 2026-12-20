//! A byte string as hex text, two lowercase digits to a byte, the high one
//! first: what `unhex_bytes` reads back, so a path of any bytes survives the
//! mount line unchanged.

/// The lowercase hex digits, by value.
const HEX: [char; 16] = ['0', '1', '2', '3', '4', '5', '6', '7', '8', '9', 'a', 'b', 'c', 'd', 'e', 'f'];

pub(super) fn hexs(b: &[u8]) -> String {
    let mut out = String::new();
    let mut index = 0usize;
    while index < b.len() {
        out.push(HEX[(b[index] / 16) as usize]);
        out.push(HEX[(b[index] % 16) as usize]);
        index += 1;
    }
    out
}
