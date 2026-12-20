//! The section name a launch's `--view` may carry to the window, read over
//! its bytes: at most 64 ASCII letters, digits, `-` and `_`, not led by `-`.

/// The longest view name a launch may pass.
const MAX_VIEW_LEN: usize = 64;

/// The section names `--view` takes: short, plain words.
pub(super) fn valid_view(v: &str) -> bool {
    let bytes = v.as_bytes();
    if bytes.len() > MAX_VIEW_LEN || (!bytes.is_empty() && bytes[0] == b'-') {
        return false;
    }
    let mut index = 0;
    while index < bytes.len() {
        match bytes[index] {
            b'0'..=b'9' | b'A'..=b'Z' | b'a'..=b'z' | b'-' | b'_' => index += 1,
            _ => return false,
        }
    }
    true
}
