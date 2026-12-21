//! How setup.rs's `normalize_final_path` rewrites the path Windows gives
//! back for an open file (`GetFinalPathNameByHandleW`). Proved for every
//! byte string by proofs/win-setup-final-path-form.rs.

/// The forms of such a path, and what normalize_final_path does with each.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum FinalPath {
    /// `\\?\UNC\server\share...`: becomes `\\server\share...`.
    Unc,
    /// `\\?\X:\...` with an ASCII drive letter: loses its `\\?\`.
    Drive,
    /// Anything else (a volume GUID path `\\?\Volume{...}`, `\\?\C:` with no
    /// backslash after it, a plain path): kept as it is.
    Keep,
}

/// Which form `raw` has, from its first bytes alone (so a path with
/// multibyte characters after them is read the same).
// The prover reads the byte ranges directly; `is_ascii_alphabetic` has no specification there.
#[allow(clippy::manual_is_ascii_check)]
pub(super) fn final_path_form(raw: &[u8]) -> FinalPath {
    if raw.len() < 4 || raw[0] != b'\\' || raw[1] != b'\\' || raw[2] != b'?' || raw[3] != b'\\' {
        return FinalPath::Keep;
    }
    if raw.len() >= 8 && raw[4] == b'U' && raw[5] == b'N' && raw[6] == b'C' && raw[7] == b'\\' {
        return FinalPath::Unc;
    }
    if raw.len() >= 7 && matches!(raw[4], b'A'..=b'Z' | b'a'..=b'z') && raw[5] == b':' && raw[6] == b'\\' {
        return FinalPath::Drive;
    }
    FinalPath::Keep
}
