//! What a layer entry's file name says as an OCI whiteout.

/// The four kinds of entry name `untar_in` tells apart.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Whiteout {
    /// No `.wh.` prefix: an ordinary entry.
    Plain,
    /// `.wh.`, `.wh..` and `.wh...` would hide the directory itself or its parent.
    Escapes,
    /// `.wh..wh..opq`: the directory is opaque.
    Opaque,
    /// `.wh.<name>`: hides `<name>`, the bytes after the first four.
    Hide,
}

/// `name.strip_prefix(b".wh.")` and the matches on what follows, written
/// out byte by byte so the proof sees them.
pub(super) fn whiteout_kind(name: &[u8]) -> Whiteout {
    if name.len() < 4 || name[0] != b'.' || name[1] != b'w' || name[2] != b'h' || name[3] != b'.' {
        return Whiteout::Plain;
    }
    let rest = name.len() - 4;
    if rest == 0 || (rest == 1 && name[4] == b'.') || (rest == 2 && name[4] == b'.' && name[5] == b'.') {
        return Whiteout::Escapes;
    }
    if rest == 8
        && name[4] == b'.'
        && name[5] == b'w'
        && name[6] == b'h'
        && name[7] == b'.'
        && name[8] == b'.'
        && name[9] == b'o'
        && name[10] == b'p'
        && name[11] == b'q'
    {
        return Whiteout::Opaque;
    }
    Whiteout::Hide
}
