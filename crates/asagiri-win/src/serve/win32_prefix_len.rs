//! How much of a path is a `\\?\` extended-length prefix in front of a
//! drive path (serve.rs's strip_win32_prefix). Proved for every input by
//! proofs/win-serve-win32-prefix-len.rs.

/// 4 when `path` is `\\?\` followed by an ASCII drive letter, `:` and `\`
/// or `/`; otherwise 0, so `\\?\UNC\...` and `\\?\Volume{...}` stay whole.
// The prover reads the byte ranges directly; `is_ascii_alphabetic` has no specification there.
#[allow(clippy::manual_is_ascii_check)]
pub(super) fn win32_prefix_len(path: &[u8]) -> usize {
    if path.len() >= 7
        && path[0] == b'\\'
        && path[1] == b'\\'
        && path[2] == b'?'
        && path[3] == b'\\'
        && matches!(path[4], b'A'..=b'Z' | b'a'..=b'z')
        && path[5] == b':'
        && (path[6] == b'\\' || path[6] == b'/')
    {
        4
    } else {
        0
    }
}
