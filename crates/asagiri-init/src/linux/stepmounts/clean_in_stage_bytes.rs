//! `source=` as BuildKit takes it, as bytes: the names between slashes,
//! kept in order, except that empty names and "." are dropped and ".."
//! drops the name before it (nothing at the stage's root), joined by "/"
//! with no "/" before the first. This is what `Path::components`, with
//! `PathBuf::push` for a name and `PathBuf::pop` for "..", gives on Unix.

pub(super) fn clean_in_stage_bytes(src: &[u8]) -> Vec<u8> {
    let mut out: Vec<u8> = Vec::new();
    // Where each kept name starts in `out`, with the `/` before it.
    let mut starts: Vec<usize> = Vec::new();
    let mut index = 0;
    while index < src.len() {
        let start = index;
        while index < src.len() && src[index] != b'/' {
            index += 1;
        }
        let length = index - start;
        // The name `src[start..index]` is resolved.
        if length == 2 && src[start] == b'.' && src[start + 1] == b'.' {
            if let Some(at) = starts.pop() {
                out.truncate(at);
            }
        } else if length > 0 && (length != 1 || src[start] != b'.') {
            let at = out.len();
            if !starts.is_empty() {
                out.push(b'/');
            }
            starts.push(at);
            out.extend_from_slice(&src[start..index]);
        }
        // The next name starts after the slash.
        if index < src.len() {
            index += 1;
        }
    }
    out
}
