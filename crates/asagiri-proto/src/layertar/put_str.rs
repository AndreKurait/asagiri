//! Go's `formatString` for one tar header field.

/// Go's `formatString`: the bytes, NUL-terminated if shorter than the field.
/// A name too long for its field whose cut ends in `/` loses that slash, so
/// no reader takes a file for a directory.
pub(super) fn put_str(field: &mut [u8], s: &[u8]) {
    let n = s.len().min(field.len());
    field[..n].copy_from_slice(&s[..n]);
    if s.len() < field.len() {
        field[s.len()] = 0;
    }
    if s.len() > field.len() && field[field.len() - 1] == b'/' {
        // Go's `strings.TrimRight(s[:len(b)-1], "/")`: the cut also takes every slash before it.
        let mut kept = field.len() - 1;
        while kept > 0 && s[kept - 1] == b'/' {
            kept -= 1;
        }
        field[kept] = 0;
    }
}
