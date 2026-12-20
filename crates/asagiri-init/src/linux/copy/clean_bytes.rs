//! `path` from the root, with "." and ".." resolved by name: its names
//! between slashes are kept in order, except that empty names and "." are
//! dropped and ".." drops the name before it (nothing at the root). A final
//! "." (a directory's contents) and a trailing "/" (a link's directory) are
//! kept. Proved for every byte string by proofs/init-copy-clean-bytes.rs.

pub(super) fn clean_bytes(path: &[u8]) -> Vec<u8> {
    let mut cleaned = Vec::new();
    cleaned.push(b'/');
    // Where each kept name starts in `cleaned`, with the `/` before it.
    let mut starts: Vec<usize> = Vec::new();
    let mut index = 0;
    while index < path.len() {
        let start = index;
        while index < path.len() && path[index] != b'/' {
            index += 1;
        }
        let length = index - start;
        // The name `path[start..index]` is resolved.
        if length == 2 && path[start] == b'.' && path[start + 1] == b'.' {
            if let Some(at) = starts.pop() {
                cleaned.truncate(at);
            }
        } else if length > 0 && (length != 1 || path[start] != b'.') {
            let at = cleaned.len();
            if !starts.is_empty() {
                cleaned.push(b'/');
            }
            starts.push(at);
            cleaned.extend_from_slice(&path[start..index]);
        }
        // The next name starts after the slash.
        if index < path.len() {
            index += 1;
        }
    }
    // Whether the last name, trailing slashes aside, is ".".
    let mut end = path.len();
    while end > 0 && path[end - 1] == b'/' {
        end -= 1;
    }
    if end > 0 && path[end - 1] == b'.' && (end == 1 || path[end - 2] == b'/') {
        if cleaned[cleaned.len() - 1] != b'/' {
            cleaned.push(b'/');
        }
        cleaned.push(b'.');
    }
    if !path.is_empty() && path[path.len() - 1] == b'/' && cleaned[cleaned.len() - 1] != b'/' {
        cleaned.push(b'/');
    }
    cleaned
}
