//! Whether a path, already trimmed, is an absolute local Windows drive path
//! (storage.rs's `is_local_windows_path`). Proved for every byte string by
//! proofs/win-storage-local-drive-path.rs.

/// `C:\...` or `C:/...` with an ASCII drive letter, and no `..` segment
/// between separators (`\` or `/`). A UNC share (`\\...`, `//...`) and a
/// relative path never have a letter and `:` in front, so they are refused.
// The prover reads the byte ranges directly; `is_ascii_alphabetic` has no specification there.
#[allow(clippy::manual_is_ascii_check)]
pub(super) fn local_drive_path(s: &[u8]) -> bool {
    if s.len() < 3 || !matches!(s[0], b'A'..=b'Z' | b'a'..=b'z') || s[1] != b':' || (s[2] != b'\\' && s[2] != b'/') {
        return false;
    }
    let mut index = 0;
    while index + 1 < s.len() {
        let starts = index == 0 || s[index - 1] == b'\\' || s[index - 1] == b'/';
        let ends = index + 2 == s.len() || s[index + 2] == b'\\' || s[index + 2] == b'/';
        if s[index] == b'.' && s[index + 1] == b'.' && starts && ends {
            return false;
        }
        index += 1;
    }
    true
}
