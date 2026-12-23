//! The verdict on one chunk-size line of a chunked request body (RFC 9112
//! §7.1), as `read_line` read it: up to and including its LF.

/// What a chunk-size line says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ChunkLine {
    /// The size of the next chunk; 0 for the last one.
    Size(u64),
    /// The line does not end in CR LF.
    Unterminated,
    /// A chunk extension, after the first `;`, holds a control character.
    BadExtension,
    /// The size, before the first `;`, is not a hexadecimal u64.
    BadSize,
}

/// The line ends in CR LF and nothing else: a lone LF, or space around the
/// size, would let two parsers disagree on the chunk. A chunk size may carry
/// extensions after a semicolon; none of them may hold a control character
/// (`is_ctl`, RFC 9112 §7.1.1). The size is what `parse_number` reads in hex
/// mode. `is_ctl` and `parse_number` are the parent's.
pub(super) fn chunk_size_line(line: &[u8], is_ctl: impl Fn(u8) -> bool, parse_number: impl Fn(&[u8], bool) -> Option<u64>) -> ChunkLine {
    let len = line.len();
    if len < 2 || line[len - 2] != b'\r' || line[len - 1] != b'\n' {
        return ChunkLine::Unterminated;
    }
    let end = len - 2;
    let mut size_end = 0usize;
    while size_end < end && line[size_end] != b';' {
        size_end += 1;
    }
    let mut index = size_end + 1;
    while index < end {
        if is_ctl(line[index]) {
            return ChunkLine::BadExtension;
        }
        index += 1;
    }
    match parse_number(&line[..size_end], true) {
        Some(size) => ChunkLine::Size(size),
        None => ChunkLine::BadSize,
    }
}
