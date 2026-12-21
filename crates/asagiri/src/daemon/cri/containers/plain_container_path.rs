//! The check that keeps a CRI mount destination from re-shaping the guest's
//! tab-separated mount lines.

/// The longest container path taken, in bytes.
const MAX_PATH: usize = 4096;

/// A mount's destination: absolute, and nothing that re-shapes the guest's
/// tab-separated mount lines.
pub(super) fn plain_container_path(p: &str) -> bool {
    let bytes = p.as_bytes();
    if bytes.is_empty() || bytes[0] != b'/' || bytes.len() > MAX_PATH {
        return false;
    }
    let mut index = 0;
    while index < bytes.len() {
        if matches!(bytes[index], b'\t' | b'\n' | b'\r' | 0) {
            return false;
        }
        index += 1;
    }
    true
}
