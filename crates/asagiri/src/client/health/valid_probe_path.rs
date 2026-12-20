//! Whether a health probe path may go into the request line as it is: it
//! starts with `/` and every byte is printable ASCII other than space, so it
//! cannot end the request line or add a header.

pub(super) fn valid_probe_path(path: &[u8]) -> bool {
    if path.is_empty() || path[0] != b'/' {
        return false;
    }
    let mut index = 0usize;
    while index < path.len() {
        if !matches!(path[index], b'!'..=b'~') {
            return false;
        }
        index += 1;
    }
    true
}
