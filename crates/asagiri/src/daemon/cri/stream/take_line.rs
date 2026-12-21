//! How much of the buffered input one request-head line takes: up to and
//! including the first newline, or all of it when there is none, and only
//! while the line (`have` bytes so far) stays within `room`.

pub(super) fn take_line(buf: &[u8], have: usize, room: usize) -> Option<(usize, bool)> {
    let mut i = 0;
    while i < buf.len() && buf[i] != b'\n' {
        i += 1;
    }
    let (n, done) = if i < buf.len() { (i + 1, true) } else { (buf.len(), false) };
    // The line may not grow past `room`.
    match have.checked_add(n) {
        Some(total) if total <= room => Some((n, done)),
        _ => None,
    }
}
