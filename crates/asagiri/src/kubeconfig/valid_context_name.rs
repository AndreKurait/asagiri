//! A kubeconfig context name or namespace: a DNS label, 1 to 63 bytes of
//! lowercase ASCII letters, digits and `-`, neither starting nor ending with
//! `-`. Read over the bytes so the proof can see every step.

pub(super) fn valid_context_name(s: &str) -> bool {
    let bytes = s.as_bytes();
    if bytes.is_empty() || bytes.len() > 63 || bytes[0] == b'-' || bytes[bytes.len() - 1] == b'-' {
        return false;
    }
    let mut index = 0;
    while index < bytes.len() {
        match bytes[index] {
            b'a'..=b'z' | b'0'..=b'9' | b'-' => index += 1,
            _ => return false,
        }
    }
    true
}
