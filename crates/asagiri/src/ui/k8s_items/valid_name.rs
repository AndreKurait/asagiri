//! A Kubernetes name the page may send back to kubectl (namespace, pod,
//! container), read over its bytes: DNS labels and subdomains.

/// A Kubernetes name (namespace, pod, container): DNS labels and subdomains.
pub(crate) fn valid(name: &str) -> bool {
    let bytes = name.as_bytes();
    if bytes.is_empty() || bytes.len() > 253 || !matches!(bytes[0], b'a'..=b'z' | b'0'..=b'9') {
        return false;
    }
    let mut index = 0;
    while index < bytes.len() {
        match bytes[index] {
            b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' => index += 1,
            _ => return false,
        }
    }
    true
}
