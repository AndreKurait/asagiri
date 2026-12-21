//! A safe filename in `~/.asagiri/k8s-manifests`: 1 to 128 bytes of ASCII
//! letters, digits, `.`, `_` or `-`, not starting with `.` or `-`, without
//! `..`, and ending in `.yaml`, `.yml` or `.json` in any ASCII case. So no
//! path separator, space, NUL or hidden file passes. Read over the bytes so
//! the proof can see every step.

pub(super) fn valid_manifest_name(name: &str) -> bool {
    let bytes = name.as_bytes();
    let len = bytes.len();
    if len == 0 || len > 128 || bytes[0] == b'.' || bytes[0] == b'-' {
        return false;
    }
    let mut index = 0;
    while index < len {
        if !matches!(bytes[index], b'0'..=b'9' | b'A'..=b'Z' | b'a'..=b'z' | b'.' | b'_' | b'-') {
            return false;
        }
        if bytes[index] == b'.' && index + 1 < len && bytes[index + 1] == b'.' {
            return false;
        }
        index += 1;
    }
    (len >= 5
        && bytes[len - 5] == b'.'
        && matches!(bytes[len - 4], b'y' | b'Y')
        && matches!(bytes[len - 3], b'a' | b'A')
        && matches!(bytes[len - 2], b'm' | b'M')
        && matches!(bytes[len - 1], b'l' | b'L'))
        || (len >= 4
            && bytes[len - 4] == b'.'
            && matches!(bytes[len - 3], b'y' | b'Y')
            && matches!(bytes[len - 2], b'm' | b'M')
            && matches!(bytes[len - 1], b'l' | b'L'))
        || (len >= 5
            && bytes[len - 5] == b'.'
            && matches!(bytes[len - 4], b'j' | b'J')
            && matches!(bytes[len - 3], b's' | b'S')
            && matches!(bytes[len - 2], b'o' | b'O')
            && matches!(bytes[len - 1], b'n' | b'N'))
}
