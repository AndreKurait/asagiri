//! Whether a name in Rosetta's folder is one of its `<name>.flu` files.

/// A file Rosetta leaves in its folder: `<name>.flu`, a nonempty name, and
/// no `/` anywhere.
pub fn is_flu(name: &[u8]) -> bool {
    let len = name.len();
    if len <= 4 || name[len - 4] != b'.' || name[len - 3] != b'f' || name[len - 2] != b'l' || name[len - 1] != b'u' {
        return false;
    }
    let mut index = 0usize;
    while index < len {
        if name[index] == b'/' {
            return false;
        }
        index += 1;
    }
    true
}
