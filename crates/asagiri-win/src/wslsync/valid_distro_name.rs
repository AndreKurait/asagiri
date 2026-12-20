//! Whether `name` is a valid single-component WSL distro name: not empty,
//! not `.` or `..`, not starting with `-` (an option), and with none of
//! / \ : * ? " < > | nor an ASCII control character (NUL included) in it.

pub(crate) fn valid_distro_name(name: &str) -> bool {
    let bytes = name.as_bytes();
    if bytes.is_empty() || name == "." || name == ".." || bytes[0] == b'-' {
        return false;
    }
    let mut index = 0;
    while index < bytes.len() {
        if matches!(bytes[index], 0..=0x1f | 0x7f | b'/' | b'\\' | b':' | b'*' | b'?' | b'"' | b'<' | b'>' | b'|') {
            return false;
        }
        index += 1;
    }
    true
}
