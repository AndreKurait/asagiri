//! Whether an image name lacks a tag, so that RepoTags must spell it with
//! `:latest`: only the last path component can carry a tag, so a registry
//! port (`localhost:5000/app`) is not one.

/// True when no `:` follows the last `/` of `name` (the whole name when it
/// has no `/`).
pub(super) fn needs_latest_tag(name: &[u8]) -> bool {
    let mut index = name.len();
    while index > 0 {
        index -= 1;
        if name[index] == b'/' {
            return true;
        }
        if name[index] == b':' {
            return false;
        }
    }
    true
}
