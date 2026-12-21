//! Where the comment of one k3s.yaml line starts: the first `#` outside
//! quotes at the start of the line or right after a space, or the line's
//! length when it has none. Inside double quotes a backslash is refused
//! (no escapes); inside single quotes `''` is an escaped quote; a quote still
//! open at the end of the line is refused. The cut is always at a `#` byte or
//! at the end, so slicing the line there stays on a character boundary.

pub(super) fn k3s_comment_start(bytes: &[u8]) -> Result<usize, &'static str> {
    let mut quote: Option<u8> = None;
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if let Some(q) = quote {
            if b == b'\\' && q == b'"' {
                return Err("backslash escapes in double-quoted strings are not allowed");
            }
            if b == q {
                if q == b'\'' && i + 1 < bytes.len() && bytes[i + 1] == b'\'' {
                    i += 2;
                    continue;
                }
                quote = None;
            }
        } else if b == b'\'' || b == b'"' {
            quote = Some(b);
        } else if b == b'#' && (i == 0 || bytes[i - 1] == b' ') {
            return Ok(i);
        }
        i += 1;
    }
    if quote.is_some() {
        return Err("unclosed quote");
    }
    Ok(bytes.len())
}
