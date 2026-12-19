//! The key storage.rs compares Windows paths by (`same_path`, `is_within`).
//! Proved for every byte string by proofs/win-storage-path-key.rs.

/// The bytes of a path with `\` and `/` alike: its leading separators (a UNC
/// `\\server` or a rooted `\x` keeps them, as `/`), then its segments with
/// ASCII letters lowercased, joined by one `/`. Empty segments (`a\\b`, a
/// trailing separator) and `.` segments are dropped, as Windows does, so
/// `C:\A\.\b\` and `c:/a/b` have one key. A drive alone keeps its root:
/// `C:` and `C:\` are `c:/`. A path with no segment left is the empty key.
// The prover reads the byte range directly; `is_ascii_uppercase` has no specification there.
#[allow(clippy::manual_is_ascii_check)]
pub(super) fn path_key(s: &[u8]) -> Vec<u8> {
    let mut key: Vec<u8> = Vec::new();
    let mut index = 0;
    while index < s.len() && (s[index] == b'\\' || s[index] == b'/') {
        key.push(b'/');
        index += 1;
    }
    let lead = index;
    while index < s.len() {
        let start = index;
        while index < s.len() && s[index] != b'\\' && s[index] != b'/' {
            index += 1;
        }
        if index - start > 1 || (index - start == 1 && s[start] != b'.') {
            if key.len() > lead {
                key.push(b'/');
            }
            let mut at = start;
            while at < index {
                let b = s[at];
                key.push(if matches!(b, b'A'..=b'Z') { b + 32 } else { b });
                at += 1;
            }
        }
        if index < s.len() {
            index += 1;
        }
    }
    if key.len() == lead {
        return Vec::new();
    }
    if key.len() == 2 && key[1] == b':' {
        key.push(b'/');
    }
    key
}
