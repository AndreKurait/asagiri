//! Whether a client's ssh id may name an agent of a build session: 1 to
//! `max` bytes and no newline, carriage return or NUL, so that an id is
//! always one line of the session protocol.

pub(super) fn id_ok(id: &str, max: usize) -> bool {
    let bytes = id.as_bytes();
    if bytes.is_empty() || bytes.len() > max {
        return false;
    }
    let mut index = 0;
    while index < bytes.len() {
        if matches!(bytes[index], b'\n' | b'\r' | 0) {
            return false;
        }
        index += 1;
    }
    true
}
