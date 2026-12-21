//! Where the container ID or name in a tool argument starts, if it is one a
//! tool may splice into an engine API path: at most 128 bytes in all, one
//! optional leading `/`, then an ASCII letter or digit followed by ASCII
//! letters, digits, `_`, `.` and `-` only. So no `/`, `?`, `%`, space,
//! control or non-ASCII byte can reach the path.

pub(super) fn container_start(value: &[u8]) -> Option<usize> {
    if value.len() > 128 {
        return None;
    }
    let start = if !value.is_empty() && value[0] == b'/' { 1 } else { 0 };
    if start >= value.len() || !matches!(value[start], b'0'..=b'9' | b'A'..=b'Z' | b'a'..=b'z') {
        return None;
    }
    let mut index = start;
    while index < value.len() {
        if !matches!(value[index], b'0'..=b'9' | b'A'..=b'Z' | b'a'..=b'z' | b'_' | b'.' | b'-') {
            return None;
        }
        index += 1;
    }
    Some(start)
}
