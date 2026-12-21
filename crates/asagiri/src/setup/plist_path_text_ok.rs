//! Whether the text of a path may be written into the Docker socket plist and
//! the admin shell script: nonempty, starting with `/` (an absolute path on
//! macOS), and free of NUL, line feed, carriage return, `'` and `"`.

pub(super) fn plist_path_text_ok(s: &[u8]) -> bool {
    if s.is_empty() || s[0] != b'/' {
        return false;
    }
    let mut i = 0;
    while i < s.len() {
        if matches!(s[i], 0 | b'\n' | b'\r' | b'\'' | b'"') {
            return false;
        }
        i += 1;
    }
    true
}
