//! The bytes of `clean`: every run of `/` becomes one `/`, and a final `/` is
//! dropped unless it is all that is left. Only `/` bytes are removed, and
//! they are never part of a multibyte character, so UTF-8 text stays UTF-8.

pub(super) fn clean_bytes(path: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(path.len());
    let mut index = 0usize;
    while index < path.len() {
        let byte = path[index];
        let repeated = byte == b'/' && !out.is_empty() && out[out.len() - 1] == b'/';
        if !repeated {
            out.push(byte);
        }
        index += 1;
    }
    if out.len() > 1 && out[out.len() - 1] == b'/' {
        out.pop();
    }
    out
}
