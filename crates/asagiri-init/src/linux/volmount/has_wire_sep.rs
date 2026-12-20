//! Whether a volume option would forge a field or a line in the
//! tab-separated mount wire format: it holds a TAB, LF, CR or NUL byte.

pub(super) fn has_wire_sep(s: &[u8]) -> bool {
    let mut index = 0;
    while index < s.len() {
        if matches!(s[index], b'\t' | b'\n' | b'\r' | 0) {
            return true;
        }
        index += 1;
    }
    false
}
