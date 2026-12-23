//! Whether a recursive watch of the Windows directory `parent` already sees
//! `path`: `path` is `parent` itself (unless `exclude_self`) or lies below it,
//! the first bytes equal up to ASCII case and the next one a `\` (or `parent`
//! ends in one), so `C:\app` does not cover `C:\application`.

pub(super) fn under_dir(parent: &[u8], path: &[u8], exclude_self: bool) -> bool {
    let plen = parent.len();
    if path.len() < plen {
        return false;
    }
    let mut index = 0usize;
    while index < plen {
        let a = match path[index] {
            c @ b'A'..=b'Z' => c + 32,
            c => c,
        };
        let b = match parent[index] {
            c @ b'A'..=b'Z' => c + 32,
            c => c,
        };
        if a != b {
            return false;
        }
        index += 1;
    }
    if exclude_self && path.len() == plen {
        return false;
    }
    (plen > 0 && parent[plen - 1] == b'\\') || path.len() == plen || path[plen] == b'\\'
}
