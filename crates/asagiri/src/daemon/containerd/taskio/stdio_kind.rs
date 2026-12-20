//! What one containerd stdio string names, read over its bytes: nothing,
//! a refused `binary://` logger, a refused NUL, a `file://` log, a
//! Windows named pipe (either separator, ASCII case ignored, as
//! `to_ascii_lowercase` read it), or an absolute FIFO path after an
//! optional `fifo://`. A path is given as the offset where it starts.

/// The kind of one stdio string.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum StdioKind {
    /// Empty: no stream.
    Absent,
    /// A `binary://` or `binary-v2://` logger.
    Binary,
    /// The string holds a NUL byte.
    Nul,
    /// `file://` with a path that does not start with '/'.
    RelativeLog,
    /// `file://` and the absolute path that starts at this offset.
    Log(usize),
    /// A Windows named pipe, `\\.\pipe\` or `//./pipe/`.
    Pipe,
    /// Not an absolute path, with or without `fifo://`.
    RelativeFifo,
    /// The absolute FIFO path that starts at this offset.
    Fifo(usize),
}

pub(super) fn stdio_kind(s: &[u8]) -> StdioKind {
    let n = s.len();
    if n == 0 {
        return StdioKind::Absent;
    }
    if (n >= 9
        && s[0] == b'b'
        && s[1] == b'i'
        && s[2] == b'n'
        && s[3] == b'a'
        && s[4] == b'r'
        && s[5] == b'y'
        && s[6] == b':'
        && s[7] == b'/'
        && s[8] == b'/')
        || (n >= 12
            && s[0] == b'b'
            && s[1] == b'i'
            && s[2] == b'n'
            && s[3] == b'a'
            && s[4] == b'r'
            && s[5] == b'y'
            && s[6] == b'-'
            && s[7] == b'v'
            && s[8] == b'2'
            && s[9] == b':'
            && s[10] == b'/'
            && s[11] == b'/')
    {
        return StdioKind::Binary;
    }
    let mut index = 0usize;
    while index < n {
        if s[index] == 0 {
            return StdioKind::Nul;
        }
        index += 1;
    }
    if n >= 7 && s[0] == b'f' && s[1] == b'i' && s[2] == b'l' && s[3] == b'e' && s[4] == b':' && s[5] == b'/' && s[6] == b'/' {
        if n > 7 && s[7] == b'/' {
            return StdioKind::Log(7);
        }
        return StdioKind::RelativeLog;
    }
    if n >= 9
        && ((s[0] == b'\\' && s[1] == b'\\' && s[2] == b'.' && s[3] == b'\\' && s[8] == b'\\')
            || (s[0] == b'/' && s[1] == b'/' && s[2] == b'.' && s[3] == b'/' && s[8] == b'/'))
        && (s[4] == b'p' || s[4] == b'P')
        && (s[5] == b'i' || s[5] == b'I')
        && (s[6] == b'p' || s[6] == b'P')
        && (s[7] == b'e' || s[7] == b'E')
    {
        return StdioKind::Pipe;
    }
    let at = if n >= 7 && s[0] == b'f' && s[1] == b'i' && s[2] == b'f' && s[3] == b'o' && s[4] == b':' && s[5] == b'/' && s[6] == b'/' {
        7
    } else {
        0
    };
    if at < n && s[at] == b'/' {
        return StdioKind::Fifo(at);
    }
    StdioKind::RelativeFifo
}
