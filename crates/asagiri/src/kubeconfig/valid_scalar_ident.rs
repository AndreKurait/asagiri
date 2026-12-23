//! A plain scalar kubeconfig names may use (a cluster, user or context name
//! and the like): 1 to 253 bytes of ASCII letters, digits and `-` `_` `.` `:`.
//! Read over the bytes so the proof can see every step.

pub(super) fn valid_scalar_ident(s: &str) -> bool {
    let bytes = s.as_bytes();
    if bytes.is_empty() || bytes.len() > 253 {
        return false;
    }
    let mut index = 0;
    while index < bytes.len() {
        match bytes[index] {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b':' => index += 1,
            _ => return false,
        }
    }
    true
}
