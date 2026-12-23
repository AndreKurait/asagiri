//! Where the drives' folder ends in `wslpath -a C:/` (already trimmed of
//! whitespace): with the trailing slashes dropped, the text must end in
//! `/c` or `/C`, and what is before that slash is the folder: it must start
//! with `/`, be longer than `/` alone, and hold no `\` or `:` (a `:` would
//! change the bind's syntax). The folder is the bytes before the returned
//! index, which is always the position of a `/`.

pub(super) fn drives_root_len(c: &[u8]) -> Option<usize> {
    let mut end = c.len();
    while end > 0 && c[end - 1] == b'/' {
        end -= 1;
    }
    if end < 4 || !matches!(c[end - 1], b'c' | b'C') || c[end - 2] != b'/' || c[0] != b'/' {
        return None;
    }
    let root = end - 2;
    let mut index = 0;
    while index < root {
        if c[index] == b'\\' || c[index] == b':' {
            return None;
        }
        index += 1;
    }
    Some(root)
}
