//! Which of Windows' verbatim path forms a path's text has, read over its
//! bytes: `\\?\UNC\` (UNC in any ASCII case), `\\?\` and a drive letter with
//! its colon, or neither. Each form is ASCII up to where [`super::plain_path`]
//! cuts the text, so the cut never falls inside a character.

/// How [`super::plain_path`] rewrites a path's text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Verbatim {
    /// `\\?\UNC\server\share\x`: `\\` and the text from byte 8.
    Unc,
    /// `\\?\C:\x`: the text from byte 4.
    Drive,
    /// Any other path, as it is.
    Plain,
}

// The prover reads byte ranges, not u8::is_ascii_alphabetic.
#[allow(clippy::manual_is_ascii_check)]
pub(super) fn verbatim_kind(s: &[u8]) -> Verbatim {
    if s.len() < 4 || s[0] != b'\\' || s[1] != b'\\' || s[2] != b'?' || s[3] != b'\\' {
        return Verbatim::Plain;
    }
    if s.len() >= 8 && matches!(s[4], b'U' | b'u') && matches!(s[5], b'N' | b'n') && matches!(s[6], b'C' | b'c') && s[7] == b'\\' {
        return Verbatim::Unc;
    }
    if s.len() >= 6 && s[5] == b':' && matches!(s[4], b'A'..=b'Z' | b'a'..=b'z') {
        return Verbatim::Drive;
    }
    Verbatim::Plain
}
