//! Whether a local API request may be written: GET or POST, and a path that
//! starts with `/` and holds only visible ASCII (0x21 to 0x7e), so no space,
//! CR, LF, NUL, DEL or non-ASCII byte reaches the request line. Read over the
//! bytes so the proof can see every step.

pub(super) fn request_ok(method: &str, path: &str) -> bool {
    if method != "GET" && method != "POST" {
        return false;
    }
    let bytes = path.as_bytes();
    if bytes.is_empty() || bytes[0] != b'/' {
        return false;
    }
    let mut index = 0;
    while index < bytes.len() {
        if !matches!(bytes[index], 0x21..=0x7e) {
            return false;
        }
        index += 1;
    }
    true
}
