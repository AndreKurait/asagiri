//! A big-endian number minus one, in as many bytes: the last nonzero byte
//! goes down by one and every zero byte after it borrows and becomes 0xff.
//! Zero (no nonzero byte) wraps to all 0xff bytes.

pub(super) fn decrement(v: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(v);
    let mut i = out.len();
    while i > 0 {
        i -= 1;
        let b = out[i];
        if b != 0 {
            out[i] = b - 1;
            break;
        }
        out[i] = 0xff;
    }
    out
}
