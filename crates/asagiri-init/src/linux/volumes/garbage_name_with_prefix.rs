//! Recognises a volume reclamation directory left by an interrupted removal:
//! the reclamation prefix, then the remover's process id and a counter, both
//! decimal and separated by the first `-` after the prefix.

/// Whether `name` is `prefix`, a non-empty run of ASCII digits, `-`, and a
/// non-empty run of ASCII digits to the end.
pub(super) fn garbage_name_with_prefix(name: &str, prefix: &str) -> bool {
    let bytes = name.as_bytes();
    let head = prefix.as_bytes();
    if bytes.len() < head.len() {
        return false;
    }
    let mut index = 0;
    while index < head.len() {
        if bytes[index] != head[index] {
            return false;
        }
        index += 1;
    }
    let pid_start = index;
    while index < bytes.len() && bytes[index] != b'-' {
        match bytes[index] {
            b'0'..=b'9' => index += 1,
            _ => return false,
        }
    }
    if index == pid_start || index == bytes.len() {
        return false;
    }
    index += 1;
    let count_start = index;
    while index < bytes.len() {
        match bytes[index] {
            b'0'..=b'9' => index += 1,
            _ => return false,
        }
    }
    index > count_start
}
