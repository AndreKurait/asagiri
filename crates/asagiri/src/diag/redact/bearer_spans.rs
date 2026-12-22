//! Where the tokens after `Bearer` (any ASCII case) lie, as (start, end)
//! byte ranges in order: the word must not follow a letter, digit or `_`,
//! one or more spaces or tabs must follow it, and the run of token bytes
//! (ASCII letters, digits and `-._~+/=`) after them must be at least 8
//! long. The scan goes on after that run (or after the word), so ranges
//! never overlap. The Verus contract uses this body.

pub(super) fn bearer_spans(b: &[u8]) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        // `bearer` in any ASCII case: setting bit 5 lowers a letter.
        if b.len() - i >= 6
            && (b[i] | 0x20) == b'b'
            && (b[i + 1] | 0x20) == b'e'
            && (b[i + 2] | 0x20) == b'a'
            && (b[i + 3] | 0x20) == b'r'
            && (b[i + 4] | 0x20) == b'e'
            && (b[i + 5] | 0x20) == b'r'
        {
            let mut j = i + 6;
            while j < b.len() && (b[j] == b' ' || b[j] == b'\t') {
                j += 1;
            }
            let start = j;
            while j < b.len() && matches!(b[j], b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' | b'+' | b'/' | b'=') {
                j += 1;
            }
            if (i == 0 || !matches!(b[i - 1], b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'_')) && start > i + 6 && j - start >= 8 {
                out.push((start, j));
            }
            i = j;
        } else {
            i += 1;
        }
    }
    out
}
