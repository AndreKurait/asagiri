//! One segment of a repository path, read over its bytes: Docker's
//! `pathComponent` (`distribution/reference`), `[a-z0-9]+((\.|_|__|-+)[a-z0-9]+)*`.
//! It keeps `..`, quotes, backslashes and every other byte out of the paths a
//! reference is written into.

pub(super) fn valid_path_component(s: &[u8]) -> bool {
    let mut index = 0usize;
    // Separator bytes since the last letter or digit, and the first of them.
    let mut run = 0usize;
    let mut sep = 0u8;
    while index < s.len() {
        let b = s[index];
        if matches!(b, b'a'..=b'z' | b'0'..=b'9') {
            run = 0;
        } else {
            if index == 0 || !matches!(b, b'.' | b'_' | b'-') {
                return false;
            }
            if run == 0 {
                sep = b;
            } else if b != sep || sep == b'.' || (sep == b'_' && run == 2) {
                return false;
            }
            run += 1;
        }
        index += 1;
    }
    !s.is_empty() && run == 0
}
