//! Where the home folder `home` is written in `s` as a whole path, as the
//! start of each occurrence in order: an occurrence (ignoring ASCII case
//! when `any_case`) counts when the byte after it is absent or not an ASCII
//! letter, digit, `_`, `-` or `.` (so `/Users/ada` is not found in
//! `/Users/adam`). The scan goes on after each occurrence, taken or not, so
//! occurrences never overlap. An empty `home` is found nowhere. The Verus
//! contract uses this body.

// The letter range stays a pattern: the pinned Verus has no is_ascii_lowercase.
#[allow(clippy::manual_is_ascii_check)]
pub(super) fn home_spans(s: &[u8], home: &[u8], any_case: bool) -> Vec<usize> {
    let mut out = Vec::new();
    if home.is_empty() {
        return out;
    }
    let mut i = 0;
    while home.len() <= s.len() - i {
        // Equal, or (ignoring case) the same letter: setting bit 5 lowers one.
        let mut k = 0;
        while k < home.len()
            && (s[i + k] == home[k]
                || (any_case && (s[i + k] | 0x20) == (home[k] | 0x20) && matches!(home[k] | 0x20, b'a'..=b'z')))
        {
            k += 1;
        }
        if k == home.len() {
            let end = i + home.len();
            if end == s.len() || !matches!(s[end], b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'_' | b'-' | b'.') {
                out.push(i);
            }
            i = end;
        } else {
            i += 1;
        }
    }
    out
}
