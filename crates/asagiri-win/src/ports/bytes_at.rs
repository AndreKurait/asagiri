//! Whether `pat` occurs in `s` at byte position `at`: the parent's search
//! for a word of a request path, handed to affects_ports.rs.

pub(super) fn bytes_at(s: &[u8], at: usize, pat: &[u8]) -> bool {
    if at > s.len() || s.len() - at < pat.len() {
        return false;
    }
    let mut k = 0usize;
    while k < pat.len() {
        if s[at + k] != pat[k] {
            return false;
        }
        k += 1;
    }
    true
}
