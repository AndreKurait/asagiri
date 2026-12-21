//! The body of an SSH `string` (RFC 4251 section 5) whose length `n` was
//! just read, and what follows it; None when fewer than `n` bytes are left,
//! whatever `n` is.

pub(super) fn split_string(n: u32, b: &[u8]) -> Option<(&[u8], &[u8])> {
    let n = n as usize;
    if n > b.len() {
        return None;
    }
    Some((&b[..n], &b[n..]))
}
