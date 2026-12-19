//! Whether an extended attribute is one overlayfs reads in an upper dir,
//! other than the opaque mark: `name.starts_with(b"trusted.overlay.") &&
//! name != b"trusted.overlay.opaque"`, byte by byte. Proved for every name
//! by proofs/init-copy-overlay-own.rs.

/// `trusted.overlay.`, where overlayfs keeps its own attributes.
const OVERLAY_PREFIX: [u8; 16] = [b't', b'r', b'u', b's', b't', b'e', b'd', b'.', b'o', b'v', b'e', b'r', b'l', b'a', b'y', b'.'];

/// The rest of `trusted.overlay.opaque`, the one such attribute that is kept.
const OPAQUE: [u8; 6] = [b'o', b'p', b'a', b'q', b'u', b'e'];

pub(super) fn overlay_own(name: &[u8]) -> bool {
    if name.len() < OVERLAY_PREFIX.len() {
        return false;
    }
    let mut index = 0;
    while index < OVERLAY_PREFIX.len() {
        if name[index] != OVERLAY_PREFIX[index] {
            return false;
        }
        index += 1;
    }
    if name.len() != OVERLAY_PREFIX.len() + OPAQUE.len() {
        return true;
    }
    while index < name.len() {
        if name[index] != OPAQUE[index - OVERLAY_PREFIX.len()] {
            return true;
        }
        index += 1;
    }
    false
}
