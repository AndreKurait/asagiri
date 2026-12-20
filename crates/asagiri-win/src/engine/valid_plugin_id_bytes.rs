//! Whether a plugin id may name a plugin in the paths and addresses of
//! `/asagiri/plugins` requests: 2 to 32 bytes of small ASCII letters,
//! digits and `-`, starting with a letter and not ending with `-`.

// The prover reads the byte ranges directly; `is_ascii_lowercase` has no specification there.
#[allow(clippy::manual_is_ascii_check)]
pub(super) fn valid_plugin_id_bytes(b: &[u8]) -> bool {
    if !matches!(b.len(), 2..=32) {
        return false;
    }
    if !matches!(b[0], b'a'..=b'z') || b[b.len() - 1] == b'-' {
        return false;
    }
    let mut i = 0usize;
    while i < b.len() {
        if !matches!(b[i], b'a'..=b'z' | b'0'..=b'9' | b'-') {
            return false;
        }
        i += 1;
    }
    true
}
