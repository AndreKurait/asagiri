//! How many leading bytes of an image name are its repository: up to the
//! first `@` (a digest reference), else up to the last `:` when no `/`
//! follows it (a tag, not a registry port), else the whole name.

pub(super) fn repo_len(name: &[u8]) -> usize {
    let mut index = 0;
    while index < name.len() {
        if name[index] == b'@' {
            return index;
        }
        index += 1;
    }
    // From the end: the last ':' ends the repository unless a '/' follows it.
    let mut end = name.len();
    while end > 0 {
        end -= 1;
        if name[end] == b'/' {
            return name.len();
        }
        if name[end] == b':' {
            return end;
        }
    }
    name.len()
}
